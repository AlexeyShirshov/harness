use jiff::Timestamp;
use super::tool::{Tool, ToolError};

/// Tool that returns the current UTC time as an ISO‑8601 string.
pub struct GetTimeTool;

impl Tool for GetTimeTool {
    fn name(&self) -> &'static str {
        "get_time"
    }

    fn description(&self) -> &'static str {
        "Return the current UTC time as ISO 8601 string."
    }

    fn run(&self, _input: &str, _params: &str) -> Result<String, ToolError> {
        // A `Timestamp` is always UTC; its `Display` impl emits an
        // RFC 3339 string (e.g. "2026-12-07T07:42:33.123456789Z").
        let now = Timestamp::now().to_string();
        Ok(now)
    }
}

unsafe impl Sync for GetTimeTool {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_returns_rfc3339_utc_string() {
        let out = GetTimeTool.run("", "").unwrap();
        assert!(out.ends_with('Z'), "expected Zulu suffix, got {out}");
        // The output must round-trip: parse back as a jiff Timestamp.
        let parsed: jiff::Timestamp = out.parse().unwrap();
        assert_eq!(parsed.to_string(), out);
    }
}