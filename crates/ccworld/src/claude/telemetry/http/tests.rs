//! Tests for the HTTP side over an in-memory stream: what is answered, what is written and
//! how much of the request is read.

use super::Limits;
use crate::claude::telemetry::fixtures::{
    KEPT_LINE, api_request_body, handle_within, lines_of, open_store, record, text,
};
use crate::testutil::TempDir;
use std::fmt::Write as _;
use std::io::{self, ErrorKind, Read, Write};
use std::time::Duration;

mod guard;

/// What a stream does once its input is used up.
#[derive(Clone, Copy)]
enum After {
    /// The peer closes.
    Close,
    /// The peer says nothing and the read times out.
    Idle,
}

/// A stream that serves `input` in pieces of at most `step` bytes and keeps what is written.
struct Fake {
    input: Vec<u8>,
    at: usize,
    step: usize,
    after: After,
    interrupt_first: bool,
    output: Vec<u8>,
    write_fails: bool,
}

impl Fake {
    fn new(input: impl Into<Vec<u8>>) -> Fake {
        Fake {
            input: input.into(),
            at: 0,
            step: usize::MAX,
            after: After::Close,
            interrupt_first: false,
            output: Vec::new(),
            write_fails: false,
        }
    }
}

impl Read for Fake {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if std::mem::take(&mut self.interrupt_first) {
            return Err(ErrorKind::Interrupted.into());
        }
        if self.at >= self.input.len() {
            return match self.after {
                After::Close => Ok(0),
                After::Idle => Err(ErrorKind::WouldBlock.into()),
            };
        }
        let n = buf.len().min(self.step).min(self.input.len() - self.at);
        buf[..n].copy_from_slice(&self.input[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Write for Fake {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.write_fails {
            return Err(ErrorKind::BrokenPipe.into());
        }
        self.output.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// No line written to the file.
const NO_LINES: [String; 0] = [];

/// What came back and what was written to the file.
struct Done {
    answer: String,
    lines: Vec<String>,
    read: usize,
}

impl Done {
    fn status(&self) -> &str {
        self.answer.lines().next().unwrap_or("")
    }
}

fn exchange(stream: Fake, limits: &Limits) -> Done {
    let dir = TempDir::new("telemetry-http");
    let (store, file) = open_store(&dir);
    let (stream, _store) = handle_within(stream, limits, store);
    Done {
        answer: String::from_utf8(stream.output).unwrap(),
        lines: lines_of(&file),
        read: stream.at,
    }
}

fn post_with(headers: &str, body: &[u8]) -> Vec<u8> {
    let mut request =
        format!("POST /v1/logs HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n{headers}\r\n")
            .into_bytes();
    request.extend_from_slice(body);
    request
}

fn post(body: &str) -> Vec<u8> {
    post_with(
        &format!("Content-Length: {}\r\n", body.len()),
        body.as_bytes(),
    )
}

fn standard(request: Vec<u8>) -> Done {
    exchange(Fake::new(request), &Limits::STANDARD)
}

fn small(request: Vec<u8>, body: usize) -> Done {
    exchange(
        Fake::new(request),
        &Limits {
            body,
            ..Limits::STANDARD
        },
    )
}

fn chunks(parts: &[&str]) -> Vec<u8> {
    let mut data = String::new();
    for part in parts {
        write!(data, "{:x}\r\n{part}\r\n", part.len()).unwrap();
    }
    data += "0\r\n\r\n";
    post_with("Transfer-Encoding: chunked\r\n", data.as_bytes())
}

#[test]
fn the_limits_are_one_mebibyte_sixteen_kibibytes_and_five_seconds() {
    let limits = Limits::STANDARD;
    assert_eq!(limits.body, 1_048_576);
    assert_eq!(limits.head, 16_384);
    assert_eq!(limits.idle, Duration::from_secs(5));
}

#[test]
fn a_post_to_the_logs_path_is_answered_200_with_an_empty_object_and_written() {
    let done = standard(post(&api_request_body("req-1")));
    assert_eq!(
        done.answer,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
    );
    assert_eq!(done.lines.len(), 1);
    assert!(
        done.lines[0].starts_with(KEPT_LINE.trim_end_matches('}')),
        "{}",
        done.lines[0]
    );
}

#[test]
fn a_query_string_and_the_case_of_header_names_do_not_matter() {
    let text = api_request_body("req-1");
    let request = format!(
        "POST /v1/logs?x=1 HTTP/1.1\r\nHOST: localhost\r\nCONTENT-length: {}\r\ncontent-TYPE: application/json\r\n\r\n{text}",
        text.len()
    );
    let done = standard(request.into_bytes());
    assert_eq!(done.status(), "HTTP/1.1 200 OK");
    assert_eq!(done.lines.len(), 1);
}

#[test]
fn any_other_method_or_path_is_answered_404_and_writes_nothing() {
    let text = api_request_body("req-1");
    let length = text.len();
    for (method, path) in [
        ("GET", "/v1/logs"),
        ("PUT", "/v1/logs"),
        ("DELETE", "/v1/logs"),
        ("POST", "/v1/metrics"),
        ("POST", "/v1/traces"),
        ("POST", "/v1/logs/"),
        ("POST", "/"),
        ("POST", "/v1/Logs"),
        ("get", "/v1/logs"),
    ] {
        let request = format!("{method} {path} HTTP/1.1\r\nContent-Length: {length}\r\n\r\n{text}");
        let done = standard(request.into_bytes());
        assert_eq!(done.status(), "HTTP/1.1 404 Not Found", "{method} {path}");
        assert_eq!(done.lines, NO_LINES, "{method} {path}");
    }
    let bare = standard(b"GET / HTTP/1.1\r\n\r\n".to_vec());
    assert_eq!(bare.status(), "HTTP/1.1 404 Not Found");
}

#[test]
fn a_malformed_body_is_answered_400_and_writes_nothing() {
    let half = format!(
        r#"{{"resourceLogs":[{{"scopeLogs":[{{"logRecords":[{}"#,
        record(&[text("event.name", "api_request")])
    );
    for bad in ["", "not json", "[]", &half, r#"{"resourceLogs":"x"}"#] {
        let done = standard(post(bad));
        assert_eq!(done.status(), "HTTP/1.1 400 Bad Request", "{bad}");
        assert_eq!(done.lines, NO_LINES, "{bad}");
    }
    let not_utf8 = standard(post_with("Content-Length: 2\r\n", &[0xff, 0xfe]));
    assert_eq!(not_utf8.status(), "HTTP/1.1 400 Bad Request");
}

#[test]
fn a_body_of_exactly_one_mebibyte_is_taken_and_one_byte_more_is_413_unread() {
    let pad = |total: usize| {
        let open = r#"{"resourceLogs":[],"pad":""#;
        format!("{open}{}\"}}", "x".repeat(total - open.len() - 2))
    };
    let exact = pad(1_048_576);
    assert_eq!(exact.len(), 1_048_576);
    assert_eq!(standard(post(&exact)).status(), "HTTP/1.1 200 OK");

    let over = pad(1_048_577);
    let done = standard(post(&over));
    assert_eq!(done.status(), "HTTP/1.1 413 Payload Too Large");
    assert_eq!(done.lines, NO_LINES);
    // Only the first read of the headers was taken, not the megabyte behind it.
    assert!(done.read <= 8192, "{}", done.read);

    let declared_only = post_with("Content-Length: 1048577\r\n", b"");
    assert_eq!(
        standard(declared_only).status(),
        "HTTP/1.1 413 Payload Too Large"
    );
}

#[test]
fn an_over_limit_request_with_an_event_in_it_writes_no_line() {
    let text = api_request_body("req-1");
    let done = small(post(&text), text.len() - 1);
    assert_eq!(done.status(), "HTTP/1.1 413 Payload Too Large");
    assert_eq!(done.lines, NO_LINES);
    assert_eq!(small(post(&text), text.len()).lines.len(), 1);
}

#[test]
fn a_chunked_body_is_joined_and_its_size_is_held_to_the_same_limit() {
    let text = api_request_body("req-1");
    let (first, second) = text.split_at(text.len() / 2);
    let done = standard(chunks(&[first, second]));
    assert_eq!(done.status(), "HTTP/1.1 200 OK");
    assert_eq!(done.lines.len(), 1);

    let with_extension = format!(
        "{:x};name=value\r\n{text}\r\n0\r\nTrailer: x\r\n\r\n",
        text.len()
    );
    let done = standard(post_with(
        "Transfer-Encoding: Chunked\r\n",
        with_extension.as_bytes(),
    ));
    assert_eq!(done.status(), "HTTP/1.1 200 OK");

    // Ten bytes are not a body, but they are within the limit; eleven are over it.
    assert_eq!(
        small(chunks(&["12345", "12345"]), 10).status(),
        "HTTP/1.1 400 Bad Request"
    );
    assert_eq!(
        small(chunks(&["12345", "123456"]), 10).status(),
        "HTTP/1.1 413 Payload Too Large"
    );
    assert_eq!(
        small(chunks(&["12345678901"]), 10).status(),
        "HTTP/1.1 413 Payload Too Large"
    );
    // The size line alone is enough to refuse: no data follows it.
    let announced = post_with("Transfer-Encoding: chunked\r\n", b"100001\r\n");
    assert_eq!(
        standard(announced).status(),
        "HTTP/1.1 413 Payload Too Large"
    );
}

#[test]
fn a_broken_chunked_body_is_400() {
    for data in [
        &b"zz\r\nabc\r\n0\r\n\r\n"[..],
        b"3\r\nabcXX0\r\n\r\n",
        b"3\r\nabc\r\n\xff\r\n",
        &[b'1'; 400],
    ] {
        let request = post_with("Transfer-Encoding: chunked\r\n", data);
        let done = standard(request);
        assert_eq!(done.status(), "HTTP/1.1 400 Bad Request", "{data:?}");
        assert_eq!(done.lines, NO_LINES);
    }
}

#[test]
fn a_body_with_no_length_is_411_and_an_encoded_one_is_415() {
    let text = api_request_body("req-1");
    let done = standard(post_with("", text.as_bytes()));
    assert_eq!(done.status(), "HTTP/1.1 411 Length Required");
    assert_eq!(done.lines, NO_LINES);
    for coding in ["gzip", "br", ""] {
        let headers = format!(
            "Content-Length: {}\r\nContent-Encoding: {coding}\r\n",
            text.len()
        );
        let done = standard(post_with(&headers, text.as_bytes()));
        assert_eq!(
            done.status(),
            "HTTP/1.1 415 Unsupported Media Type",
            "{coding}"
        );
        assert_eq!(done.lines, NO_LINES);
    }
    let headers = format!(
        "Content-Length: {}\r\nContent-Encoding: Identity\r\n",
        text.len()
    );
    assert_eq!(
        standard(post_with(&headers, text.as_bytes())).status(),
        "HTTP/1.1 200 OK"
    );
}

#[test]
fn a_request_that_cannot_be_read_is_400() {
    for request in [
        &b"\r\n\r\n"[..],
        b"POST\r\n\r\n",
        b"POST /v1/logs\r\n\r\n",
        b"POST /v1/logs HTTP/2\r\n\r\n",
        b"POST /v1/logs HTTP/1.1\r\nno colon here\r\n\r\n",
        b"POST /v1/logs HTTP/1.1\r\nContent-Length: many\r\n\r\n",
        b"POST /v1/logs HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
        b"POST /v1/logs HTTP/1.1\r\nX: \xff\r\n\r\n",
    ] {
        let done = standard(request.to_vec());
        assert_eq!(
            done.status(),
            "HTTP/1.1 400 Bad Request",
            "{}",
            String::from_utf8_lossy(request)
        );
        assert_eq!(done.lines, NO_LINES);
    }
}

#[test]
fn headers_are_held_to_their_limit_and_a_head_at_the_limit_is_read() {
    let limits = Limits {
        head: 40,
        ..Limits::STANDARD
    };
    let head_of = |len: usize| {
        let base = "GET / HTTP/1.1\r\nX: ";
        format!("{base}{}\r\n\r\n", "a".repeat(len - base.len()))
    };
    let at = exchange(Fake::new(head_of(40)), &limits);
    assert_eq!(at.status(), "HTTP/1.1 404 Not Found");
    let over = exchange(Fake::new(head_of(41)), &limits);
    assert_eq!(over.status(), "HTTP/1.1 400 Bad Request");
    // No end of headers in sight: refused once past the limit, without waiting for more.
    let mut endless = Fake::new(vec![b'a'; 200]);
    endless.after = After::Idle;
    let endless = exchange(endless, &limits);
    assert_eq!(endless.status(), "HTTP/1.1 400 Bad Request");
    let huge = standard(vec![b'a'; 1 << 20]);
    assert_eq!(huge.status(), "HTTP/1.1 400 Bad Request");
    assert!(huge.read <= 16_384 + 8192, "{}", huge.read);
}

#[test]
fn a_stream_that_ends_or_goes_idle_before_the_request_is_whole_gets_no_answer() {
    let text = api_request_body("req-1");
    let whole = post(&text);
    for cut in [0, 5, 30, whole.len() - 1] {
        for after in [After::Close, After::Idle] {
            let mut stream = Fake::new(whole[..cut].to_vec());
            stream.after = after;
            let done = exchange(stream, &Limits::STANDARD);
            assert_eq!(done.answer, "", "cut {cut}");
            assert_eq!(done.lines, NO_LINES, "cut {cut}");
        }
    }
    let mut chunked = Fake::new(post_with("Transfer-Encoding: chunked\r\n", b"a\r\nabc"));
    chunked.after = After::Idle;
    assert_eq!(exchange(chunked, &Limits::STANDARD).answer, "");
}

#[test]
fn a_request_arriving_in_single_bytes_after_an_interrupted_read_is_taken() {
    let mut stream = Fake::new(post(&api_request_body("req-1")));
    stream.step = 1;
    stream.interrupt_first = true;
    let done = exchange(stream, &Limits::STANDARD);
    assert_eq!(done.status(), "HTTP/1.1 200 OK");
    assert_eq!(done.lines.len(), 1);
    let mut chunked = Fake::new(chunks(&["{}", "{}"]));
    chunked.step = 1;
    assert_eq!(
        exchange(chunked, &Limits::STANDARD).status(),
        "HTTP/1.1 400 Bad Request"
    );
}

#[test]
fn bytes_after_the_body_are_not_part_of_it() {
    let text = api_request_body("req-1");
    let mut request = post(&text);
    request.extend_from_slice(b"GET / HTTP/1.1\r\n\r\n");
    let done = standard(request);
    assert_eq!(done.status(), "HTTP/1.1 200 OK");
    assert_eq!(done.lines.len(), 1);
}

#[test]
fn the_same_request_id_twice_writes_one_line() {
    let dir = TempDir::new("telemetry-http");
    let (mut store, file) = open_store(&dir);
    let text = api_request_body("req-1");
    for _ in 0..2 {
        let stream = Fake::new(post(&text));
        let (stream, back) = handle_within(stream, &Limits::STANDARD, store);
        store = back;
        assert!(
            String::from_utf8(stream.output)
                .unwrap()
                .starts_with("HTTP/1.1 200 OK")
        );
    }
    let other = api_request_body("req-2");
    handle_within(Fake::new(post(&other)), &Limits::STANDARD, store);
    let lines = lines_of(&file);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains(r#""request_id":"req-1""#));
    assert!(lines[1].contains(r#""request_id":"req-2""#));
}

#[test]
fn a_file_that_cannot_be_written_is_answered_500() {
    let dir = TempDir::new("telemetry-http");
    let (store, file) = open_store(&dir);
    let store = store.unwritable(&file);
    let stream = Fake::new(post(&api_request_body("req-1")));
    let (stream, _store) = handle_within(stream, &Limits::STANDARD, store);
    assert!(
        String::from_utf8(stream.output)
            .unwrap()
            .starts_with("HTTP/1.1 500 Internal Server Error")
    );
}

#[test]
fn a_client_that_has_gone_does_not_stop_the_line_being_kept() {
    let mut stream = Fake::new(post(&api_request_body("req-1")));
    stream.write_fails = true;
    let dir = TempDir::new("telemetry-http");
    let (store, file) = open_store(&dir);
    let (stream, _store) = handle_within(stream, &Limits::STANDARD, store);
    assert_eq!(stream.output, b"");
    assert_eq!(lines_of(&file).len(), 1);
}

#[test]
fn a_chunk_size_line_may_be_256_bytes_and_not_257() {
    let request = |line_len: usize| {
        let line = format!("2;{}", "x".repeat(line_len - 2));
        post_with(
            "Transfer-Encoding: chunked\r\n",
            format!("{line}\r\n{{}}\r\n0\r\n\r\n").as_bytes(),
        )
    };
    for (len, status) in [(256, "HTTP/1.1 200 OK"), (257, "HTTP/1.1 400 Bad Request")] {
        // One byte at a time, so the line is only partly in the buffer when its length is judged.
        let mut stream = Fake::new(request(len));
        stream.step = 1;
        assert_eq!(
            exchange(stream, &Limits::STANDARD).status(),
            status,
            "{len}"
        );
    }
}
