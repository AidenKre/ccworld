//! The made-up JSON lines the bench times the parser on: one huge line and many small ones.
//!
//! Must not know: how the parsing is timed, the budgets.

/// Size the big JSON line must reach, in bytes.
const BIG_BYTES: usize = 4 * 1024 * 1024;
/// Number of lines in the many-small-lines parse test.
const SMALL_LINES: usize = 10_000;
/// Target length of one small line, in bytes.
const SMALL_LEN: usize = 320;

/// One JSON line of about 4 MiB, mostly escaped string content.
pub fn big_json_line() -> String {
    let chunk = "line one\\nline \\\"two\\\" caf\\u00e9 tab\\there \\\\ end ";
    let mut s = String::with_capacity(BIG_BYTES + 64);
    s.push_str("{\"type\":\"user\",\"text\":\"");
    while s.len() < BIG_BYTES {
        s.push_str(chunk);
    }
    s.push_str("\"}");
    s
}

/// 10,000 assistant-like JSON lines of about 320 bytes each.
pub fn small_json_lines() -> Vec<String> {
    (0..SMALL_LINES)
        .map(|i| {
            let head = format!(
                "{{\"type\":\"assistant\",\"uuid\":\"u-{i}\",\"message\":{{\"role\":\"assistant\",\"model\":\"opus\",\"usage\":{{\"input_tokens\":{i},\"output_tokens\":7}},\"content\":[{{\"type\":\"text\",\"text\":\""
            );
            let tail = "\"}]}}";
            let pad = SMALL_LEN.saturating_sub(head.len() + tail.len());
            format!("{head}{}{tail}", "x".repeat(pad))
        })
        .collect()
}
