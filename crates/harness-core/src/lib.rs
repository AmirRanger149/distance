//! Provider-neutral agent harness. This crate does not depend on GPUI.

pub mod config;
pub mod error;
pub mod json;
pub mod model;
pub mod provider;

#[cfg(feature = "provider")]
pub mod genai_provider;

pub use config::{Config, PermissionMode, Secret};
pub use error::{HarnessError, Result};
pub use json::Json;
pub use model::{
    Message, ProviderRequest, ProviderResponse, Role, ToolCall, ToolDefinition, Usage,
};
pub use provider::{MockProvider, Provider};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn reports_package_version() {
        assert_eq!(VERSION, "0.1.0");
    }
}
