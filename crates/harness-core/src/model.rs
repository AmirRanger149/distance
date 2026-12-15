use crate::Json;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub reasoning: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
}

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Self::new(Role::User, text)
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self::new(Role::Assistant, text)
    }

    pub fn system(text: impl Into<String>) -> Self {
        Self::new(Role::System, text)
    }

    pub fn tool(call: &ToolCall, text: impl Into<String>) -> Self {
        let mut message = Self::new(Role::Tool, text);
        message.tool_call_id = Some(call.id.clone());
        message.tool_name = Some(call.name.clone());
        message
    }

    fn new(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
        }
    }

    pub fn to_json(&self) -> Json {
        let mut value = Json::object();
        value.insert("role", self.role.as_str());
        value.insert("text", self.text.clone());
        if let Some(reasoning) = &self.reasoning {
            value.insert("reasoning", reasoning.clone());
        }
        if let Some(id) = &self.tool_call_id {
            value.insert("tool_call_id", id.clone());
        }
        if let Some(name) = &self.tool_name {
            value.insert("tool_name", name.clone());
        }
        if !self.tool_calls.is_empty() {
            value.insert(
                "tool_calls",
                self.tool_calls
                    .iter()
                    .map(ToolCall::to_json)
                    .collect::<Vec<_>>(),
            );
        }
        value
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Json,
    pub thought_signatures: Vec<String>,
}

impl ToolCall {
    pub fn new(id: impl Into<String>, name: impl Into<String>, arguments: Json) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            arguments,
            thought_signatures: Vec::new(),
        }
    }

    pub fn to_json(&self) -> Json {
        let mut value = Json::object();
        value.insert("id", self.id.clone());
        value.insert("name", self.name.clone());
        value.insert("arguments", self.arguments.clone());
        if !self.thought_signatures.is_empty() {
            value.insert(
                "thought_signatures",
                self.thought_signatures
                    .iter()
                    .map(|s| Json::from(s.as_str()))
                    .collect::<Vec<_>>(),
            );
        }
        value
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub schema: Json,
}

impl ToolDefinition {
    pub fn new(name: impl Into<String>, description: impl Into<String>, schema: Json) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            schema,
        }
    }

    pub fn to_json(&self) -> Json {
        let mut value = Json::object();
        value.insert("name", self.name.clone());
        value.insert("description", self.description.clone());
        value.insert("schema", self.schema.clone());
        value
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub input_tokens: Option<usize>,
    pub output_tokens: Option<usize>,
    pub total_tokens: Option<usize>,
    pub reasoning_tokens: Option<usize>,
    pub estimated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ProviderRequest {
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDefinition>,
    pub reasoning_effort: Option<String>,
}

impl ProviderRequest {
    pub fn to_json(&self) -> Json {
        let mut value = Json::object();
        if let Some(system) = &self.system {
            value.insert("system", system.clone());
        }
        value.insert(
            "messages",
            self.messages
                .iter()
                .map(Message::to_json)
                .collect::<Vec<_>>(),
        );
        if !self.tools.is_empty() {
            value.insert(
                "tools",
                self.tools
                    .iter()
                    .map(ToolDefinition::to_json)
                    .collect::<Vec<_>>(),
            );
        }
        if let Some(effort) = &self.reasoning_effort {
            value.insert("reasoning_effort", effort.clone());
        }
        value
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderResponse {
    pub text: String,
    pub reasoning: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
}

pub fn object(fields: impl IntoIterator<Item = (&'static str, Json)>) -> Json {
    Json::Object(BTreeMap::from_iter(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
    ))
}
