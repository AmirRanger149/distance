use crate::{Config, HarnessError, ProviderRequest, ProviderResponse, Result};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// A boxed future keeps the trait object-safe without an async-trait macro.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn chat(&self, request: ProviderRequest) -> BoxFuture<'_, Result<ProviderResponse>>;
}

#[derive(Clone, Default)]
pub struct MockProvider {
    replies: Arc<Mutex<Vec<ProviderResponse>>>,
}

impl MockProvider {
    pub fn new(replies: Vec<ProviderResponse>) -> Self {
        Self {
            replies: Arc::new(Mutex::new(replies)),
        }
    }
}

impl Provider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }

    fn chat(&self, request: ProviderRequest) -> BoxFuture<'_, Result<ProviderResponse>> {
        Box::pin(async move {
            let scripted = {
                let mut replies = self
                    .replies
                    .lock()
                    .map_err(|_| HarnessError::Provider("mock state poisoned".to_string()))?;
                if replies.is_empty() {
                    None
                } else {
                    Some(replies.remove(0))
                }
            };
            if let Some(reply) = scripted {
                return Ok(reply);
            }
            let prompt = request
                .messages
                .iter()
                .rev()
                .find(|message| message.role == crate::Role::User)
                .map(|message| message.text.as_str())
                .unwrap_or_default();
            Ok(ProviderResponse {
                text: if prompt.is_empty() {
                    "Mock provider ready.".to_string()
                } else {
                    format!("Mock reply: {prompt}")
                },
                ..ProviderResponse::default()
            })
        })
    }
}

pub fn build_provider(config: &Config) -> Result<Box<dyn Provider>> {
    if config.provider.eq_ignore_ascii_case("mock") {
        return Ok(Box::new(MockProvider::default()));
    }
    #[cfg(feature = "provider")]
    {
        Ok(Box::new(crate::genai_provider::GenaiProvider::new(config)?))
    }
    #[cfg(not(feature = "provider"))]
    {
        Err(HarnessError::Config(
            "real providers require the `provider` feature; run with --features provider"
                .to_string(),
        ))
    }
}

/// Runs a future on a tiny standard-library executor for synchronous CLI/tests.
/// Real network work uses Tokio; this helper is only for immediately-ready futures.
pub fn block_on_ready<T>(future: impl Future<Output = T>) -> Result<T> {
    let mut future = std::pin::pin!(future);
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    match future.as_mut().poll(&mut context) {
        std::task::Poll::Ready(value) => Ok(value),
        std::task::Poll::Pending => Err(HarnessError::Provider(
            "a pending future requires the Tokio runtime".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{MockProvider, Provider, block_on_ready};
    use crate::{Message, ProviderRequest, ProviderResponse};

    #[test]
    fn mock_provider_returns_scripted_reply() {
        let provider = MockProvider::new(vec![ProviderResponse {
            text: "hello".to_string(),
            ..ProviderResponse::default()
        }]);
        let response = block_on_ready(provider.chat(ProviderRequest {
            messages: vec![Message::user("test")],
            ..ProviderRequest::default()
        }))
        .expect("ready future")
        .expect("reply");
        assert_eq!(response.text, "hello");
        let fallback = block_on_ready(provider.chat(ProviderRequest {
            messages: vec![Message::user("fallback")],
            ..ProviderRequest::default()
        }))
        .expect("ready future")
        .expect("fallback reply");
        assert_eq!(fallback.text, "Mock reply: fallback");
    }
}
