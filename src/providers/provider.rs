use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder, Response};
use serde_json::Value;

/// How many times a chat request is attempted before giving up.
const CHAT_ATTEMPTS: u32 = 7;

/// Provider-agnostic error from an LLM API call.
#[derive(Debug)]
pub enum ProviderError {
    Http(reqwest::StatusCode),
    Transport(String),
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProviderError::Http(status) => write!(f, "API Error: {}", status),
            ProviderError::Transport(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for ProviderError {}

/// One tool invocation requested by the model.
#[derive(Debug, Clone)]
pub struct ToolCallInfo {
    /// Provider-assigned call id (OpenAI); `None` for protocols without ids (Ollama).
    pub id: Option<String>,
    pub name: String,
    /// Raw JSON arguments as a string.
    pub arguments: String,
}

/// One parsed assistant reply.
#[derive(Debug)]
pub struct ChatResponse {
    /// Text content, when the reply is not just a tool call.
    pub content: Option<String>,
    /// Tool calls requested by the model (possibly empty).
    pub tool_calls: Vec<ToolCallInfo>,
    /// The assistant message exactly as the API returned it (role ensured),
    /// ready to be appended to the history.
    pub raw_message: Value,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
}

impl ChatResponse {
    /// Total tokens occupied by the conversation after this reply;
    /// `0` when the provider reported no usage.
    pub fn used_tokens(&self) -> usize {
        if self.prompt_tokens > 0 {
            self.prompt_tokens + self.completion_tokens
        } else {
            0
        }
    }
}

/// A chat backend (Ollama, OpenAI-compatible, ...).
pub trait ChatProvider: Send + Sync {
    /// Short provider name for logs/UI.
    fn name(&self) -> &'static str;

    /// Model ids available on the backend.
    fn list_models(&self) -> Result<Vec<String>, ProviderError>;

    /// Fallback model list used when the backend is unreachable.
    fn default_models(&self) -> Vec<String>;

    /// Context window of a model in tokens, when the backend reports it.
    fn context_limit(&self, model: &str) -> Option<usize>;

    /// One chat turn with the given history and tools.
    fn chat(&self, model: &str, messages: &[Value], tools: &[Value]) -> Result<ChatResponse, ProviderError>;

    /// A single-turn completion used for history compaction (no tools).
    fn summarize(&self, model: &str, messages: &[Value]) -> Result<ChatResponse, ProviderError>;

    /// History entry carrying a tool result back to the model.
    fn tool_result_message(&self, call: &ToolCallInfo, result: String) -> Value;
}

/// POST a JSON body with retry on timeout (exponential backoff: 1, 2, 4, 8, ... seconds).
pub fn send_with_retry(builder: RequestBuilder) -> Result<Response, reqwest::Error> {
    let mut delay = Duration::from_secs(1);
    let mut attempt = 1;

    loop {
        let Some(request) = builder.try_clone() else {
            return builder.send();
        };

        match request.send() {
            Ok(resp) => return Ok(resp),
            Err(e) if e.is_timeout() && attempt < CHAT_ATTEMPTS => {
                eprintln!(
                    "⏳ таймаут, повтор через {} с (попытка {}/{})",
                    delay.as_secs(),
                    attempt + 1,
                    CHAT_ATTEMPTS
                );
                std::thread::sleep(delay);
                delay *= 2;
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// POST a JSON body (with timeout retries) and require a successful status.
pub fn post_json(client: &Client, url: &str, body: &Value) -> Result<String, ProviderError> {
    let resp = send_with_retry(client.post(url).json(body))
        .map_err(|e| ProviderError::Transport(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ProviderError::Http(resp.status()));
    }
    Ok(resp.text().unwrap_or_default())
}

/// Extract `tool_calls` from an assistant message, tolerating both
/// string and object JSON arguments.
pub fn parse_tool_calls(msg: &Value) -> Vec<ToolCallInfo> {
    msg.get("tool_calls")
        .and_then(|c| c.as_array())
        .map(|calls| {
            calls
                .iter()
                .filter_map(|call| {
                    let f = call.get("function")?;
                    let name = f.get("name")?.as_str()?.to_string();
                    let arguments = match f.get("arguments") {
                        Some(Value::String(s)) => s.clone(),
                        Some(other) => other.to_string(),
                        None => "{}".to_string(),
                    };
                    Some(ToolCallInfo {
                        id: call.get("id").and_then(|i| i.as_str()).map(str::to_string),
                        name,
                        arguments,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}