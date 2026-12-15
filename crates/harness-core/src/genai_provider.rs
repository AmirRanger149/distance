use crate::error::redact;
use crate::provider::BoxFuture;
use crate::{
    Config, HarnessError, Json, Message, Provider, ProviderRequest, ProviderResponse, Result, Role,
    ToolCall, Usage,
};
use genai::adapter::AdapterKind;
use genai::chat::{
    ChatMessage, ChatOptions, ChatRequest, ContentPart, MessageContent, ReasoningEffort, Tool,
    ToolResponse,
};
use genai::resolver::{AuthData, Endpoint, ServiceTargetResolver};
use genai::{Client, ModelIden, ServiceTarget};

pub struct GenaiProvider {
    client: Client,
    model: ModelIden,
    provider: String,
    debug: bool,
    secret: Option<String>,
    secret_env: Option<String>,
}

impl GenaiProvider {
    pub fn new(config: &Config) -> Result<Self> {
        config.validate()?;
        let provider = config.provider.to_ascii_lowercase();
        let kind = adapter_kind(&provider)?;
        let model = ModelIden::new(kind, config.model.clone());
        let endpoint = config
            .endpoint
            .clone()
            .or_else(|| {
                if provider == "nvidia" {
                    Some("https://integrate.api.nvidia.com/v1/".to_string())
                } else {
                    None
                }
            })
            .map(|endpoint| normalize_endpoint(&endpoint));
        if provider == "custom" && endpoint.is_none() {
            return Err(HarnessError::Config(
                "custom provider requires endpoint".to_string(),
            ));
        }
        let key = config.resolved_key();
        let env = config.effective_key_env().map(str::to_string);
        let auth = if let Some(key) = key.clone() {
            AuthData::from_single(key)
        } else if let Some(env) = &env {
            AuthData::from_env(env.clone())
        } else if provider == "custom" {
            // genai's OpenAI adapter otherwise requires a key even for local servers.
            AuthData::RequestOverride {
                url: endpoint.as_deref().map(chat_url).unwrap_or_default(),
                headers: genai::Headers::default(),
            }
        } else {
            AuthData::None
        };
        let resolver = ServiceTargetResolver::from_resolver_fn(
            move |mut target: ServiceTarget| -> genai::resolver::Result<ServiceTarget> {
                if let Some(endpoint) = &endpoint {
                    target.endpoint = Endpoint::from_owned(endpoint.clone());
                }
                target.auth = auth.clone();
                Ok(target)
            },
        );
        let client = Client::builder()
            .with_adapter_kind(kind)
            .with_service_target_resolver(resolver)
            .build()
            .map_err(|error| safe_error(error, key.as_deref()))?;
        Ok(Self {
            client,
            model,
            provider,
            debug: config.debug,
            secret: key,
            secret_env: env,
        })
    }

    pub fn debug_request(&self, request: &ProviderRequest) -> Result<Json> {
        let chat = to_chat_request(request)?;
        let options = to_options(request)?;
        let mut value = Json::object();
        value.insert("provider", self.provider.clone());
        value.insert("model", self.model.model_name.to_string());
        value.insert(
            "request",
            from_genai_json(
                &serde_json::to_value(chat).map_err(|_| {
                    HarnessError::Provider("could not serialize request".to_string())
                })?,
            )?,
        );
        value.insert(
            "options",
            from_genai_json(
                &serde_json::to_value(options).map_err(|_| {
                    HarnessError::Provider("could not serialize options".to_string())
                })?,
            )?,
        );
        let secret = self.current_secret();
        Json::parse(&redact(
            &value.to_string(),
            &[secret.as_deref().unwrap_or_default()],
        ))
    }

    fn current_secret(&self) -> Option<String> {
        self.secret.clone().or_else(|| {
            self.secret_env
                .as_deref()
                .and_then(|name| std::env::var(name).ok())
        })
    }
}

impl Provider for GenaiProvider {
    fn name(&self) -> &str {
        &self.provider
    }

    fn chat(&self, request: ProviderRequest) -> BoxFuture<'_, Result<ProviderResponse>> {
        let client = self.client.clone();
        let model = self.model.clone();
        let debug = self.debug;
        let secret = self.current_secret();
        Box::pin(async move {
            let chat = to_chat_request(&request)?;
            let options = to_options(&request)?;
            if debug {
                let dump = serde_json::to_string(&chat).map_err(|_| {
                    HarnessError::Provider("could not serialize request".to_string())
                })?;
                eprintln!(
                    "distance debug request: {}",
                    redact(&dump, &[secret.as_deref().unwrap_or_default()])
                );
            }
            let response = client
                .exec_chat(model, chat, Some(&options))
                .await
                .map_err(|error| safe_error(error, secret.as_deref()))?;
            let mut tool_calls = Vec::new();
            for call in response.tool_calls() {
                tool_calls.push(from_tool_call(call)?);
            }
            Ok(ProviderResponse {
                text: response.texts().into_iter().collect::<Vec<_>>().join(""),
                reasoning: response.reasoning_content,
                tool_calls,
                usage: Some(from_usage(&response.usage)),
            })
        })
    }
}

pub fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(HarnessError::from)
}

fn normalize_endpoint(endpoint: &str) -> String {
    let (path, query) = endpoint.split_once('?').unwrap_or((endpoint, ""));
    let path = path.strip_suffix("/chat/completions").unwrap_or(path);
    let path = if path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    };
    if endpoint.contains('?') {
        format!("{path}?{query}")
    } else {
        path
    }
}

fn chat_url(endpoint: &str) -> String {
    let (path, query) = endpoint.split_once('?').unwrap_or((endpoint, ""));
    let path = format!("{}/chat/completions", path.trim_end_matches('/'));
    if endpoint.contains('?') {
        format!("{path}?{query}")
    } else {
        path
    }
}

fn adapter_kind(provider: &str) -> Result<AdapterKind> {
    match provider.to_ascii_lowercase().as_str() {
        "openai" => Ok(AdapterKind::OpenAI),
        "anthropic" => Ok(AdapterKind::Anthropic),
        "gemini" => Ok(AdapterKind::Gemini),
        "ollama" => Ok(AdapterKind::Ollama),
        "openrouter" => Ok(AdapterKind::OpenRouter),
        "nvidia" | "custom" => Ok(AdapterKind::OpenAI),
        _ => Err(HarnessError::Config(format!(
            "unknown provider: {provider}"
        ))),
    }
}

fn to_chat_request(request: &ProviderRequest) -> Result<ChatRequest> {
    let mut chat = ChatRequest::default();
    if let Some(system) = &request.system {
        chat = chat.with_system(system.clone());
    }
    for message in &request.messages {
        chat = chat.append_message(to_message(message)?);
    }
    for tool in &request.tools {
        let schema = to_genai_json(&tool.schema)?;
        chat = chat.append_tool(
            Tool::new(tool.name.clone())
                .with_description(tool.description.clone())
                .with_schema(schema),
        );
    }
    Ok(chat)
}

fn to_message(message: &Message) -> Result<ChatMessage> {
    match message.role {
        Role::System => Ok(ChatMessage::system(message.text.clone())),
        Role::User => Ok(ChatMessage::user(message.text.clone())),
        Role::Assistant => {
            let mut parts = Vec::new();
            if let Some(reasoning) = &message.reasoning {
                parts.push(ContentPart::ReasoningContent(reasoning.clone()));
            }
            if !message.text.is_empty() {
                parts.push(ContentPart::Text(message.text.clone()));
            }
            for call in &message.tool_calls {
                parts.push(ContentPart::ToolCall(to_tool_call(call)?));
            }
            Ok(ChatMessage::assistant(MessageContent::from_parts(parts)))
        }
        Role::Tool => {
            let id = message.tool_call_id.clone().ok_or_else(|| {
                HarnessError::InvalidInput("tool response is missing call id".to_string())
            })?;
            let mut response = ToolResponse::new(id, message.text.clone());
            if let Some(name) = &message.tool_name {
                response = response.with_fn_name(name.clone());
            }
            Ok(ChatMessage::from(response))
        }
    }
}

fn to_tool_call(call: &ToolCall) -> Result<genai::chat::ToolCall> {
    Ok(genai::chat::ToolCall {
        call_id: call.id.clone(),
        fn_name: call.name.clone(),
        fn_arguments: to_genai_json(&call.arguments)?,
        thought_signatures: if call.thought_signatures.is_empty() {
            None
        } else {
            Some(call.thought_signatures.clone())
        },
    })
}

fn from_tool_call(call: &genai::chat::ToolCall) -> Result<ToolCall> {
    Ok(ToolCall {
        id: call.call_id.clone(),
        name: call.fn_name.clone(),
        arguments: from_genai_json(&call.fn_arguments)?,
        thought_signatures: call.thought_signatures.clone().unwrap_or_default(),
    })
}

fn to_options(request: &ProviderRequest) -> Result<ChatOptions> {
    let mut options = ChatOptions::default()
        .with_capture_usage(true)
        .with_capture_content(true)
        .with_capture_reasoning_content(true)
        .with_capture_tool_calls(true)
        .with_normalize_reasoning_content(true);
    if let Some(effort) = &request.reasoning_effort {
        let effort = if let Some(budget) = effort.strip_prefix("budget:") {
            ReasoningEffort::Budget(budget.parse().map_err(|_| {
                HarnessError::Config("reasoning budget must be an integer".to_string())
            })?)
        } else {
            ReasoningEffort::from_keyword(effort).ok_or_else(|| {
                HarnessError::Config(format!("unknown reasoning effort: {effort}"))
            })?
        };
        options = options.with_reasoning_effort(effort);
    }
    Ok(options)
}

fn to_genai_json(value: &Json) -> Result<serde_json::Value> {
    serde_json::from_str(&value.to_string())
        .map_err(|_| HarnessError::InvalidInput("invalid JSON value".to_string()))
}

fn from_genai_json(value: &serde_json::Value) -> Result<Json> {
    Json::parse(
        &serde_json::to_string(value).map_err(|_| {
            HarnessError::Provider("could not serialize provider value".to_string())
        })?,
    )
}

fn from_usage(usage: &genai::chat::Usage) -> Usage {
    Usage {
        input_tokens: usage
            .prompt_tokens
            .and_then(|value| usize::try_from(value).ok()),
        output_tokens: usage
            .completion_tokens
            .and_then(|value| usize::try_from(value).ok()),
        total_tokens: usage
            .total_tokens
            .and_then(|value| usize::try_from(value).ok()),
        reasoning_tokens: usage
            .completion_tokens_details
            .as_ref()
            .and_then(|details| details.reasoning_tokens)
            .and_then(|value| usize::try_from(value).ok()),
        estimated: false,
    }
}

fn safe_error(error: genai::Error, secret: Option<&str>) -> HarnessError {
    match &error {
        genai::Error::RequiresApiKey { .. }
        | genai::Error::NoAuthData { .. }
        | genai::Error::NoAuthResolver { .. }
        | genai::Error::Resolver {
            resolver_error: genai::resolver::Error::ApiKeyEnvNotFound { .. },
            ..
        } => HarnessError::Provider(
            "API key is not configured; set the provider environment variable or api_key in config"
                .to_string(),
        ),
        genai::Error::Resolver { .. } => HarnessError::Provider(
            "provider authentication or endpoint resolution failed; check configuration"
                .to_string(),
        ),
        genai::Error::WebModelCall { webc_error, .. }
        | genai::Error::WebAdapterCall { webc_error, .. } => {
            if let Some(status) = webc_error.status() {
                HarnessError::Provider(format!("provider returned HTTP {status}"))
            } else {
                HarnessError::Provider("provider connection failed".to_string())
            }
        }
        genai::Error::HttpError { status, .. } => {
            HarnessError::Provider(format!("provider returned HTTP {status}"))
        }
        genai::Error::Internal(_) => HarnessError::Provider(
            "provider endpoint or request configuration is invalid".to_string(),
        ),
        genai::Error::ChatResponseGeneration { .. } => {
            HarnessError::Provider("provider response could not be parsed".to_string())
        }
        genai::Error::ChatResponse { .. } => {
            HarnessError::Provider("provider returned a streaming error".to_string())
        }
        genai::Error::StreamParse { .. } => {
            HarnessError::Provider("provider stream could not be parsed".to_string())
        }
        genai::Error::WebStream { .. } => {
            HarnessError::Provider("provider stream interrupted".to_string())
        }
        _ => HarnessError::Provider(redact(&error.to_string(), &[secret.unwrap_or_default()])),
    }
}

#[cfg(test)]
mod tests {
    use super::{GenaiProvider, adapter_kind, chat_url, normalize_endpoint, runtime, to_options};
    use crate::{Config, Message, Provider, ProviderRequest, Secret};
    use genai::adapter::AdapterKind;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    #[test]
    fn maps_custom_endpoint_to_openai_adapter() {
        assert_eq!(
            adapter_kind("nvidia").expect("adapter"),
            AdapterKind::OpenAI
        );
    }

    #[test]
    fn normalizes_custom_base_and_preserves_query() {
        let base = normalize_endpoint("http://example.test/v1/chat/completions?key=public");
        assert_eq!(base, "http://example.test/v1/?key=public");
        assert_eq!(
            chat_url(&base),
            "http://example.test/v1/chat/completions?key=public"
        );
    }

    #[test]
    fn reasoning_effort_is_set_in_options() {
        let options = to_options(&ProviderRequest {
            reasoning_effort: Some("high".to_string()),
            ..ProviderRequest::default()
        })
        .expect("options");
        assert!(options.reasoning_effort.is_some());
    }

    fn fake_openai() -> (String, JoinHandle<(String, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let address = listener.local_addr().expect("address");
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("connection");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut request = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("header");
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<usize>().expect("content length");
                }
                request.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).expect("body");
            let body = String::from_utf8(body).expect("UTF-8");
            let response = r#"{"id":"test","object":"chat.completion","model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content":"hello from fake","reasoning_content":"reasoned"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}}"#;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).expect("write response");
            (request, body)
        });
        (format!("http://{address}/v1"), worker)
    }

    fn run_fake(key: Option<&str>) -> (crate::ProviderResponse, String, String) {
        let (endpoint, worker) = fake_openai();
        let config = Config {
            provider: "custom".to_string(),
            model: "test-model".to_string(),
            endpoint: Some(endpoint),
            api_key: key.map(Secret::new),
            ..Config::default()
        };
        let provider = GenaiProvider::new(&config).expect("provider");
        let request = ProviderRequest {
            messages: vec![Message::user("hello")],
            ..ProviderRequest::default()
        };
        let response = runtime()
            .expect("runtime")
            .block_on(provider.chat(request))
            .expect("response");
        let (headers, body) = worker.join().expect("server thread");
        (response, headers, body)
    }

    #[test]
    fn non_streaming_custom_endpoint_maps_response_and_auth() {
        let (response, headers, body) = run_fake(Some("test-secret"));
        assert_eq!(response.text, "hello from fake");
        assert_eq!(response.reasoning.as_deref(), Some("reasoned"));
        assert_eq!(
            response.usage.as_ref().and_then(|usage| usage.total_tokens),
            Some(7)
        );
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("authorization: bearer test-secret")
        );
        assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1"));
        assert!(body.contains("test-model"));
    }

    #[test]
    fn anonymous_custom_endpoint_omits_authorization() {
        let (response, headers, _) = run_fake(None);
        assert_eq!(response.text, "hello from fake");
        assert!(!headers.to_ascii_lowercase().contains("authorization:"));
    }
}
