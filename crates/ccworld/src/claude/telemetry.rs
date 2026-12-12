//! The local collector for Claude Code's OpenTelemetry log events: an HTTP listener on
//! `127.0.0.1`, the OTLP JSON it receives, and the file that keeps one allowlisted line per
//! `claude_code.api_request` event (docs/decisions/0121).
//!
//! Nothing here reads that file back.
//!
//! Must not know: ships, pixels, the token ledger or the transcript reader.

pub mod http;
pub mod otlp;
pub mod store;

pub use http::{Limits, serve};
pub use store::Store;

/// The port OpenTelemetry's HTTP exporters use unless told otherwise.
pub const DEFAULT_PORT: u16 = 4318;

/// The settings that point Claude Code's exporter at a collector on `port`, one `NAME=value`
/// per line, for the `env` block of the user's settings or for the launch environment.
pub fn env_lines(port: u16) -> [String; 5] {
    [
        "CLAUDE_CODE_ENABLE_TELEMETRY=1".to_string(),
        "OTEL_LOGS_EXPORTER=otlp".to_string(),
        "OTEL_METRICS_EXPORTER=none".to_string(),
        "OTEL_EXPORTER_OTLP_PROTOCOL=http/json".to_string(),
        format!("OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:{port}"),
    ]
}

#[cfg(test)]
pub mod fixtures;
#[cfg(test)]
mod tests;
