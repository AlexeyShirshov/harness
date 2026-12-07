use reqwest::blocking::Client;
use serde_json::{json, Value};

use super::provider::{
    parse_tool_calls, post_json, ChatProvider, ChatResponse, ProviderError, ToolCallInfo,
};

const DEFAULT_BASE_URL: &str = "http://localhost:11434";

pub struct OllamaProvider {
    client: Client,
    base_url: String,
}

impl OllamaProvider {
    /// Base URL comes from `OLLAMA_BASE_URL`, default `http://localhost:11434`.
    pub fn from_env() -> Self {
        let base_url = std::env::var("OLLAMA_BASE_URL")
            .unwrap_or_else(|_| DEFAULT_BASE_URL.to_string());
        Self {
            client: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }
}

impl ChatProvider for OllamaProvider {
    fn name(&self) -> &'static str {
        "ollama"
    }

    fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        let resp = self
            .client
            .get(self.url("/api/tags"))
            .send()
            .map_err(|e| ProviderError::Transport(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(ProviderError::Http(resp.status()));
        }

        let v: Value = serde_json::from_str(&resp.text().unwrap_or_default())
            .map_err(|e| ProviderError::Transport(e.to_string()))?;
        let names: Vec<String> = v
            .get("models")
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if names.is_empty() {
            return Err(ProviderError::Transport("пустой список моделей".into()));
        }
        Ok(names)
    }

    fn default_models(&self) -> Vec<String> {
        vec![
            "qwen2.5-coder:14b-24k".into(),
            "gpt-oss:20b-48k".into(),
            "qwen3.5:9b-128k".into(),
        ]
    }

    /// Read `num_ctx` from the model's parameters (`/api/show`).
    /// Returns `None` when the model does not set it explicitly.
    fn context_limit(&self, model: &str) -> Option<usize> {
        let resp = self
            .client
            .post(self.url("/api/show"))
            .json(&json!({ "model": model }))
            .send()
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }

        let v: Value = serde_json::from_str(&resp.text().ok()?).ok()?;
        v.get("parameters")?
            .as_str()?
            .lines()
            .find(|line| line.trim_start().starts_with("num_ctx"))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|n| n.parse().ok())
    }

    fn chat(&self, model: &str, messages: &[Value], tools: &[Value]) -> Result<ChatResponse, ProviderError> {
        let body = json!({
            "model": model,
            "messages": messages,
            "tools": tools,
            "stream": false,
        });
        let text = post_json(&self.client, &self.url("/api/chat"), &body)?;
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        Ok(parse_chat_response(&v))
    }

    fn summarize(&self, model: &str, messages: &[Value]) -> Result<ChatResponse, ProviderError> {
        let mut body = json!({
            "model": model,
            "messages": messages,
            "stream": false,
            "think": false,
            "options": { "temperature": 0.2, "num_predict": 700 },
        });

        let resp = match post_json(&self.client, &self.url("/api/chat"), &body) {
            Ok(text) => text,
            // Some models reject the `think` flag: retry without it
            Err(ProviderError::Http(_)) => {
                if let Value::Object(map) = &mut body {
                    map.remove("think");
                }
                post_json(&self.client, &self.url("/api/chat"), &body)?
            }
            Err(e) => return Err(e),
        };

        let v: Value = serde_json::from_str(&resp).unwrap_or_default();
        Ok(parse_chat_response(&v))
    }

    fn tool_result_message(&self, call: &ToolCallInfo, result: String) -> Value {
        json!({
            "role": "tool",
            "tool_name": call.name,
            "content": result,
        })
    }
}

fn parse_chat_response(v: &Value) -> ChatResponse {
    let prompt_tokens = v
        .get("prompt_eval_count")
        .and_then(|n| n.as_u64())
        .unwrap_or(0) as usize;
    let eval_tokens = v.get("eval_count").and_then(|n| n.as_u64()).unwrap_or(0) as usize;

    let mut msg = v.get("message").cloned().unwrap_or_default();
    if msg.get("role").is_none() {
        msg["role"] = json!("assistant");
    }

    ChatResponse {
        content: msg.get("content").and_then(|c| c.as_str()).map(str::to_string),
        tool_calls: parse_tool_calls(&msg),
        raw_message: msg,
        prompt_tokens,
        completion_tokens: eval_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_reply() {
        let v = json!({
            "message": { "role": "assistant", "content": "привет" },
            "prompt_eval_count": 10,
            "eval_count": 5,
        });
        let r = parse_chat_response(&v);
        assert_eq!(r.content.as_deref(), Some("привет"));
        assert!(r.tool_calls.is_empty());
        assert_eq!(r.used_tokens(), 15);
        assert_eq!(r.raw_message["role"], "assistant");
    }

    #[test]
    fn parses_tool_call_reply() {
        let v = json!({
            "message": {
                "role": "assistant",
                "tool_calls": [{
                    "function": { "name": "get_time", "arguments": {} }
                }]
            },
            "prompt_eval_count": 20,
            "eval_count": 7,
        });
        let r = parse_chat_response(&v);
        assert_eq!(r.content, None);
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].name, "get_time");
        assert_eq!(r.tool_calls[0].arguments, "{}");
        assert_eq!(r.tool_calls[0].id, None);
        assert_eq!(r.used_tokens(), 27);
    }

    #[test]
    fn tool_result_uses_tool_name() {
        let p = OllamaProvider { client: Client::new(), base_url: DEFAULT_BASE_URL.into() };
        let call = ToolCallInfo {
            id: None,
            name: "get_time".into(),
            arguments: "{}".into(),
        };
        let msg = p.tool_result_message(&call, "2026-01-01T00:00:00Z".into());
        assert_eq!(msg["role"], "tool");
        assert_eq!(msg["tool_name"], "get_time");
        assert_eq!(msg["content"], "2026-01-01T00:00:00Z");
    }
}