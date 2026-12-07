use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{json, Value};

use super::provider::{
    parse_tool_calls, send_with_retry, ChatProvider, ChatResponse, ProviderError, ToolCallInfo,
};

const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

pub struct OpenAiProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl OpenAiProvider {
    /// Base URL comes from `OPENAI_BASE_URL` (default `https://api.openai.com/v1`),
    /// key from `OPENAI_API_KEY`. Any OpenAI-compatible server (vLLM, LM Studio,
    /// llama.cpp server, ...) works as long as it speaks the chat-completions protocol.
    pub fn from_env() -> Self {
        let base_url = std::env::var("OPENAI_BASE_URL")
            .unwrap_or_else(|_| DEFAULT_BASE_URL.to_string());
        let api_key = std::env::var("OPENAI_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty());
        Self {
            client: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn authorize(&self, builder: RequestBuilder) -> RequestBuilder {
        match &self.api_key {
            Some(key) => builder.bearer_auth(key),
            None => builder,
        }
    }

    /// POST with timeout retries, Bearer auth when a key is set, success required.
    fn post_json(&self, url: &str, body: &Value) -> Result<String, ProviderError> {
        let resp = send_with_retry(self.authorize(self.client.post(url)).json(body))
            .map_err(|e| ProviderError::Transport(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(ProviderError::Http(resp.status()));
        }
        Ok(resp.text().unwrap_or_default())
    }
}

impl ChatProvider for OpenAiProvider {
    fn name(&self) -> &'static str {
        "openai"
    }

    fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        let resp = self
            .authorize(self.client.get(self.url("/models")))
            .send()
            .map_err(|e| ProviderError::Transport(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(ProviderError::Http(resp.status()));
        }

        let v: Value = serde_json::from_str(&resp.text().unwrap_or_default())
            .map_err(|e| ProviderError::Transport(e.to_string()))?;
        let ids: Vec<String> = v
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("id").and_then(|i| i.as_str()))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return Err(ProviderError::Transport("пустой список моделей".into()));
        }
        Ok(ids)
    }

    fn default_models(&self) -> Vec<String> {
        vec![std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string())]
    }

    /// The OpenAI protocol has no endpoint reporting the context window.
    fn context_limit(&self, _model: &str) -> Option<usize> {
        None
    }

    fn chat(&self, model: &str, messages: &[Value], tools: &[Value]) -> Result<ChatResponse, ProviderError> {
        let mut body = json!({
            "model": model,
            "messages": messages,
            "stream": false,
        });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }

        let text = self.post_json(&self.url("/chat/completions"), &body)?;
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        Ok(parse_chat_response(&v))
    }

    fn summarize(&self, model: &str, messages: &[Value]) -> Result<ChatResponse, ProviderError> {
        let body = json!({
            "model": model,
            "messages": messages,
            "stream": false,
            "temperature": 0.2,
            "max_tokens": 700,
        });

        let text = self.post_json(&self.url("/chat/completions"), &body)?;
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        Ok(parse_chat_response(&v))
    }

    fn tool_result_message(&self, call: &ToolCallInfo, result: String) -> Value {
        json!({
            "role": "tool",
            "tool_call_id": call.id.clone().unwrap_or_default(),
            "content": result,
        })
    }
}

fn parse_chat_response(v: &Value) -> ChatResponse {
    let usage = v.get("usage");
    let prompt_tokens = usage
        .and_then(|u| u.get("prompt_tokens"))
        .and_then(|n| n.as_u64())
        .unwrap_or(0) as usize;
    let completion_tokens = usage
        .and_then(|u| u.get("completion_tokens"))
        .and_then(|n| n.as_u64())
        .unwrap_or(0) as usize;

    let msg = v
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ch| ch.get("message"))
        .cloned()
        .unwrap_or_default();

    ChatResponse {
        content: msg.get("content").and_then(|c| c.as_str()).map(str::to_string),
        tool_calls: parse_tool_calls(&msg),
        raw_message: msg,
        prompt_tokens,
        completion_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> OpenAiProvider {
        OpenAiProvider {
            client: Client::new(),
            base_url: DEFAULT_BASE_URL.into(),
            api_key: None,
        }
    }

    #[test]
    fn parses_plain_reply() {
        let v = json!({
            "choices": [{ "message": { "role": "assistant", "content": "привет" } }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 4 },
        });
        let r = parse_chat_response(&v);
        assert_eq!(r.content.as_deref(), Some("привет"));
        assert!(r.tool_calls.is_empty());
        assert_eq!(r.used_tokens(), 16);
    }

    #[test]
    fn parses_tool_call_reply() {
        let v = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_abc123",
                        "type": "function",
                        "function": { "name": "get_env", "arguments": "{\"name\":\"PATH\"}" }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 9 },
        });
        let r = parse_chat_response(&v);
        assert_eq!(r.content, None);
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].id.as_deref(), Some("call_abc123"));
        assert_eq!(r.tool_calls[0].name, "get_env");
        assert_eq!(r.tool_calls[0].arguments, "{\"name\":\"PATH\"}");
        assert_eq!(r.used_tokens(), 39);
    }

    #[test]
    fn tool_result_uses_tool_call_id() {
        let call = ToolCallInfo {
            id: Some("call_abc123".into()),
            name: "get_env".into(),
            arguments: "{}".into(),
        };
        let msg = provider().tool_result_message(&call, "/bin".into());
        assert_eq!(msg["role"], "tool");
        assert_eq!(msg["tool_call_id"], "call_abc123");
        assert_eq!(msg["content"], "/bin");
    }

    #[test]
    fn empty_choices_yield_empty_response() {
        let r = parse_chat_response(&json!({ "choices": [] }));
        assert_eq!(r.content, None);
        assert!(r.tool_calls.is_empty());
        assert_eq!(r.used_tokens(), 0);
    }
}