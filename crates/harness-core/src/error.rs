#[cfg(not(feature = "provider"))]
use std::fmt;

/// Errors exposed by the core. Messages must never include authentication values.
#[derive(Debug)]
#[cfg_attr(feature = "provider", derive(thiserror::Error))]
pub enum HarnessError {
    #[cfg_attr(feature = "provider", error("invalid configuration: {0}"))]
    Config(String),
    #[cfg_attr(feature = "provider", error("invalid input: {0}"))]
    InvalidInput(String),
    #[cfg_attr(feature = "provider", error("I/O error: {0}"))]
    Io(String),
    #[cfg_attr(feature = "provider", error("permission denied: {0}"))]
    Permission(String),
    #[cfg_attr(feature = "provider", error("tool failed: {0}"))]
    Tool(String),
    #[cfg_attr(feature = "provider", error("provider error: {0}"))]
    Provider(String),
    #[cfg_attr(feature = "provider", error("operation cancelled"))]
    Cancelled,
    #[cfg_attr(feature = "provider", error("maximum iterations reached ({0})"))]
    IterationLimit(usize),
}

pub type Result<T> = std::result::Result<T, HarnessError>;

impl HarnessError {
    pub fn safe_provider(message: &str) -> Self {
        Self::Provider(redact(message, &[]))
    }
}

impl From<std::io::Error> for HarnessError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[cfg(not(feature = "provider"))]
impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(value) => write!(f, "invalid configuration: {value}"),
            Self::InvalidInput(value) => write!(f, "invalid input: {value}"),
            Self::Io(value) => write!(f, "I/O error: {value}"),
            Self::Permission(value) => write!(f, "permission denied: {value}"),
            Self::Tool(value) => write!(f, "tool failed: {value}"),
            Self::Provider(value) => write!(f, "provider error: {value}"),
            Self::Cancelled => write!(f, "operation cancelled"),
            Self::IterationLimit(value) => write!(f, "maximum iterations reached ({value})"),
        }
    }
}

#[cfg(not(feature = "provider"))]
impl std::error::Error for HarnessError {}

/// Redacts known secrets and common authentication patterns before logs or dumps.
pub fn redact(input: &str, secrets: &[&str]) -> String {
    let mut output = input.to_string();
    for secret in secrets.iter().filter(|value| !value.is_empty()) {
        output = output.replace(secret, "[REDACTED]");
    }
    if let Ok(mut value) = crate::Json::parse(&output) {
        redact_json(&mut value, secrets);
        return value.to_string();
    }
    for line in output.clone().lines() {
        let mut replacement = line.to_string();
        if let Some(index) = line.find([':', '=']) {
            let key = line[..index].trim().trim_matches(['"', '\'']);
            if sensitive_key(key) {
                let separator = line.as_bytes().get(index).copied().unwrap_or(b':') as char;
                replacement = format!("{key}{separator} [REDACTED]");
            }
        }
        replacement = redact_bearer(&replacement);
        output = output.replace(line, &replacement);
    }
    output
}

fn sensitive_key(key: &str) -> bool {
    let key = key.trim().to_ascii_lowercase().replace(['-', '_'], "");
    matches!(
        key.as_str(),
        "authorization"
            | "proxyauthorization"
            | "apikey"
            | "key"
            | "token"
            | "accesstoken"
            | "refreshtoken"
            | "authtoken"
            | "secret"
            | "clientsecret"
            | "password"
            | "credential"
            | "credentials"
            | "cookie"
            | "setcookie"
    ) || key.ends_with("apikey")
        || key.ends_with("accesstoken")
        || key.ends_with("clientsecret")
        || key.ends_with("password")
}

fn redact_bearer(input: &str) -> String {
    let mut output = input.to_string();
    let mut offset = 0;
    loop {
        let lower = output.to_ascii_lowercase();
        let Some(relative) = lower[offset..].find("bearer ") else {
            break;
        };
        let index = offset + relative;
        if output[index + 7..].starts_with("[REDACTED]") {
            offset = index + 7 + "[REDACTED]".len();
            continue;
        }
        let end = output[index + 7..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '}' | ']'))
            .map(|position| index + 7 + position)
            .unwrap_or(output.len());
        output.replace_range(index..end, "Bearer [REDACTED]");
        offset = index + "Bearer [REDACTED]".len();
    }
    output
}

fn redact_json(value: &mut crate::Json, secrets: &[&str]) {
    match value {
        crate::Json::Object(values) => {
            for (key, value) in values {
                if sensitive_key(key) {
                    *value = crate::Json::String("[REDACTED]".to_string());
                } else {
                    redact_json(value, secrets);
                }
            }
        }
        crate::Json::Array(values) => values
            .iter_mut()
            .for_each(|value| redact_json(value, secrets)),
        crate::Json::String(value) => {
            for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
                *value = value.replace(secret, "[REDACTED]");
            }
            *value = redact_bearer(value);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn redacts_known_values_and_auth_headers() {
        let input = "Authorization: Bearer private-value\napi_key: private-value";
        let output = redact(input, &["private-value"]);
        assert!(!output.contains("private-value"));
        assert!(output.contains("[REDACTED]"));
    }

    #[test]
    fn redacts_nested_json_without_hiding_token_counts() {
        let input = r#"{"messages":[{"api_key":"private","content":"Bearer second"}],"usage":{"input_tokens":3}}"#;
        let output = redact(input, &[]);
        assert!(!output.contains("private"));
        assert!(!output.contains("second"));
        assert!(output.contains("input_tokens"));
        assert!(output.contains("3"));
    }
}
