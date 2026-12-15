use crate::{HarnessError, Json, Result};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PermissionMode {
    ReadOnly,
    #[default]
    AskBeforeWrite,
    Auto,
}

impl PermissionMode {
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "read-only" | "read_only" => Ok(Self::ReadOnly),
            "ask-before-write" | "ask_before_write" | "ask" => Ok(Self::AskBeforeWrite),
            "auto" => Ok(Self::Auto),
            _ => Err(HarnessError::Config(format!(
                "unknown permission mode: {value}"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::AskBeforeWrite => "ask-before-write",
            Self::Auto => "auto",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub provider: String,
    pub model: String,
    pub endpoint: Option<String>,
    pub api_key_env: Option<String>,
    pub api_key: Option<Secret>,
    pub workspace: PathBuf,
    pub sessions_dir: PathBuf,
    pub permission_mode: PermissionMode,
    pub reasoning_effort: Option<String>,
    pub debug: bool,
    pub max_iterations: usize,
    pub max_retries: usize,
    pub context_limit: usize,
    pub tool_output_limit: usize,
    pub shell_timeout_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            provider: "mock".to_string(),
            model: "mock".to_string(),
            endpoint: None,
            api_key_env: None,
            api_key: None,
            workspace: PathBuf::from("."),
            sessions_dir: PathBuf::from(".distance/sessions"),
            permission_mode: PermissionMode::AskBeforeWrite,
            reasoning_effort: None,
            debug: false,
            max_iterations: 8,
            max_retries: 2,
            context_limit: 32_000,
            tool_output_limit: 12_000,
            shell_timeout_secs: 30,
        }
    }
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        if let Some(path) = path {
            return Self::from_file(path);
        }
        if let Some(path) = std::env::var_os("DISTANCE_CONFIG") {
            return Self::from_file(Path::new(&path));
        }
        let local = Path::new(".distance/config.toml");
        if local.exists() {
            return Self::from_file(local);
        }
        if let Some(home) = std::env::var_os("HOME") {
            let global = PathBuf::from(home).join(".config/distance/config.toml");
            if global.exists() {
                return Self::from_file(&global);
            }
        }
        Ok(Self::default())
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::parse(&content)
    }

    /// The config is intentionally a flat TOML subset: scalar strings, booleans and integers.
    pub fn parse(content: &str) -> Result<Self> {
        let mut config = Self::default();
        for (line_number, raw) in content.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or_else(|| {
                HarnessError::Config(format!("line {}: expected key = value", line_number + 1))
            })?;
            let key = key.trim();
            let value = parse_value(value.trim())?;
            match key {
                "provider" => config.provider = string_value(value, key)?,
                "model" => config.model = string_value(value, key)?,
                "endpoint" => config.endpoint = Some(string_value(value, key)?),
                "api_key_env" => config.api_key_env = Some(string_value(value, key)?),
                "api_key" => config.api_key = Some(Secret::new(string_value(value, key)?)),
                "workspace" => config.workspace = PathBuf::from(string_value(value, key)?),
                "sessions_dir" => config.sessions_dir = PathBuf::from(string_value(value, key)?),
                "permission_mode" => {
                    config.permission_mode = PermissionMode::parse(&string_value(value, key)?)?
                }
                "reasoning_effort" => config.reasoning_effort = Some(string_value(value, key)?),
                "debug" => config.debug = bool_value(value, key)?,
                "max_iterations" => config.max_iterations = usize_value(value, key)?,
                "max_retries" => config.max_retries = usize_value(value, key)?,
                "context_limit" => config.context_limit = usize_value(value, key)?,
                "tool_output_limit" => config.tool_output_limit = usize_value(value, key)?,
                "shell_timeout_secs" => config.shell_timeout_secs = usize_value(value, key)? as u64,
                _ => return Err(HarnessError::Config(format!("unknown config key: {key}"))),
            }
        }
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.provider.trim().is_empty() || self.model.trim().is_empty() {
            return Err(HarnessError::Config(
                "provider and model must not be empty".to_string(),
            ));
        }
        if self.max_iterations == 0 || self.context_limit == 0 || self.tool_output_limit == 0 {
            return Err(HarnessError::Config(
                "limits must be greater than zero".to_string(),
            ));
        }
        if let Some(endpoint) = &self.endpoint {
            let authority = endpoint
                .strip_prefix("https://")
                .or_else(|| endpoint.strip_prefix("http://"))
                .ok_or_else(|| {
                    HarnessError::Config("endpoint must start with http:// or https://".to_string())
                })?;
            if authority.is_empty() || authority.starts_with(['/', '?', '#']) {
                return Err(HarnessError::Config("endpoint host is missing".to_string()));
            }
            if authority
                .split(['/', '?', '#'])
                .next()
                .is_some_and(|host| host.contains('@'))
            {
                return Err(HarnessError::Config(
                    "endpoint must not contain credentials; use api_key_env".to_string(),
                ));
            }
        }
        Ok(())
    }

    pub fn resolved_key(&self) -> Option<String> {
        if let Some(name) = self.effective_key_env()
            && let Ok(value) = std::env::var(name)
            && !value.trim().is_empty()
        {
            return Some(value);
        }
        self.api_key.as_ref().map(|key| key.expose().to_string())
    }

    pub fn effective_key_env(&self) -> Option<&str> {
        self.api_key_env
            .as_deref()
            .or(match self.provider.to_ascii_lowercase().as_str() {
                "openai" => Some("OPENAI_API_KEY"),
                "anthropic" => Some("ANTHROPIC_API_KEY"),
                "gemini" => Some("GEMINI_API_KEY"),
                "openrouter" => Some("OPEN_ROUTER_API_KEY"),
                "nvidia" => Some("NVIDIA_API_KEY"),
                _ => None,
            })
    }

    pub fn to_safe_json(&self) -> Json {
        let mut value = Json::object();
        value.insert("provider", self.provider.clone());
        value.insert("model", self.model.clone());
        value.insert("workspace", self.workspace.display().to_string());
        value.insert("permission_mode", self.permission_mode.as_str());
        value.insert(
            "reasoning_effort",
            self.reasoning_effort.clone().unwrap_or_default(),
        );
        value.insert("debug", self.debug);
        value
    }
}

fn parse_value(value: &str) -> Result<Json> {
    if value.starts_with('"') || value.starts_with('\'') {
        let quote = value.chars().next().unwrap_or('"');
        let mut escaped = false;
        let mut end = None;
        for (index, ch) in value.char_indices().skip(1) {
            if escaped {
                escaped = false;
            } else if ch == '\\' && quote == '"' {
                escaped = true;
            } else if ch == quote {
                end = Some(index + ch.len_utf8());
                break;
            }
        }
        let end = end.ok_or_else(|| HarnessError::Config("unterminated string".to_string()))?;
        let tail = value[end..].trim();
        if !tail.is_empty() && !tail.starts_with('#') {
            return Err(HarnessError::Config(
                "unexpected text after string".to_string(),
            ));
        }
        let inner = &value[1..end - 1];
        if quote == '\'' {
            return Ok(Json::String(inner.to_string()));
        }
        return Json::parse(&format!("\"{inner}\""));
    }
    let value = value.split('#').next().unwrap_or_default().trim();
    match value {
        "true" => Ok(Json::Bool(true)),
        "false" => Ok(Json::Bool(false)),
        _ => value.parse::<i64>().map(Json::from).map_err(|_| {
            HarnessError::Config("expected a quoted string, boolean or integer".to_string())
        }),
    }
}

fn string_value(value: Json, key: &str) -> Result<String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| HarnessError::Config(format!("{key} must be a string")))
}

fn bool_value(value: Json, key: &str) -> Result<bool> {
    value
        .as_bool()
        .ok_or_else(|| HarnessError::Config(format!("{key} must be a boolean")))
}

fn usize_value(value: Json, key: &str) -> Result<usize> {
    value
        .as_i64()
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| HarnessError::Config(format!("{key} must be a positive integer")))
}

#[cfg(test)]
mod tests {
    use super::{Config, PermissionMode, Secret};

    #[test]
    fn parses_flat_toml_and_redacts_keys() {
        let config = Config::parse("provider = 'openai'\nmodel = \"gpt-4o\"\npermission_mode = 'read-only'\napi_key = 'private'\ndebug = true # enabled\n")
            .expect("config");
        assert_eq!(config.permission_mode, PermissionMode::ReadOnly);
        assert_eq!(config.api_key, Some(Secret::new("private")));
        assert!(!format!("{config:?}").contains("private"));
        assert!(!config.to_safe_json().to_string().contains("private"));
    }

    #[test]
    fn rejects_endpoint_credentials_without_echoing_them() {
        let error = Config::parse("endpoint = 'https://user:private-value@example.com'")
            .expect_err("credentials must be rejected");
        assert!(!error.to_string().contains("private-value"));
        assert!(error.to_string().contains("api_key_env"));
    }

    #[test]
    fn uses_genai_openrouter_environment_name() {
        let config = Config::parse("provider = 'openrouter'").expect("config");
        assert_eq!(config.effective_key_env(), Some("OPEN_ROUTER_API_KEY"));
    }

    #[test]
    fn rejects_invalid_limits_and_unknown_keys() {
        assert!(Config::parse("max_iterations = 0").is_err());
        assert!(Config::parse("unknown = true").is_err());
    }
}
