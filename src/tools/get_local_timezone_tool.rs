use jiff::ZonedDateTime;
use super::tool::{Tool, ToolError};

/// Tool that returns the local time zone offset as a string.
/// Example output: "+02:00" or "-04:00".
pub struct GetLocalTimeZoneTool;

impl Tool for GetLocalTimeZoneTool {
    fn name(&self) -> &'static str {
        "get_local_timezone"
    }

    fn description(&self) -> &'static str {
        "Return the local time zone offset as ISO 8601 string."
    }

    fn run(&self, _input: &str, _params: &str) -> Result<String, ToolError> {
        let offset = ZonedDateTime::now().offset();
        // Render as ±HH:MM, the same shape as the previous chrono
        // implementation (jiff's own `Offset` Display would print "+03"
        // for whole-hour zones instead of "+03:00").
        let total_seconds = offset.seconds();
        let sign = if total_seconds < 0 { '-' } else { '+' };
        let abs = total_seconds.unsigned_abs();
        let hours = abs / 3600;
        let minutes = (abs % 3600) / 60;
        Ok(format!("{sign}{hours:02}:{minutes:02}"))
    }
}

unsafe impl Sync for GetLocalTimeZoneTool {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_returns_signed_hh_colon_mm() {
        let out = GetLocalTimeZoneTool.run("", "").unwrap();
        assert!(
            out.starts_with('+') || out.starts_with('-'),
            "expected a sign prefix, got {out}"
        );
        assert_eq!(out.len(), 6, "expected ±HH:MM, got {out}");
        assert_eq!(out.as_bytes()[3], b':', "expected colon separator");
        out[1..3].parse::<u8>().unwrap();
        out[4..6].parse::<u8>().unwrap();
    }
}