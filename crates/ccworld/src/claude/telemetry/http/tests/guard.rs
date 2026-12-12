//! Tests for what a web page or a slow client could do to the collector: forged posts from a
//! browser, hostile chunk streams and connections that never end.

use super::{After, Fake, Limits, NO_LINES, exchange, post_with, standard};
use crate::claude::telemetry::fixtures::{api_request_body, handle_within, lines_of, open_store};
use crate::claude::telemetry::http::FRAMING;
use crate::testutil::TempDir;
use std::io::{self, Read, Write};
use std::thread::sleep;
use std::time::Duration;

/// A `POST /v1/logs` with exactly these headers and this body.
fn raw(headers: &str, body: &str) -> Vec<u8> {
    format!(
        "POST /v1/logs HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn status_of(headers: &str) -> (String, Vec<String>) {
    let done = standard(raw(headers, &api_request_body("req-1")));
    (done.status().to_string(), done.lines)
}

#[test]
fn a_post_that_is_not_json_is_415_and_writes_nothing() {
    // What a page can make a browser send without asking leave: a form or plain-text post.
    for kind in [
        "text/plain",
        "text/plain;charset=UTF-8",
        "application/x-www-form-urlencoded",
        "multipart/form-data; boundary=x",
        "application/jsonx",
        "application/json-seq",
        "application/x-protobuf",
    ] {
        let (status, lines) = status_of(&format!("Host: 127.0.0.1\r\nContent-Type: {kind}\r\n"));
        assert_eq!(status, "HTTP/1.1 415 Unsupported Media Type", "{kind}");
        assert_eq!(lines, NO_LINES, "{kind}");
    }
    let (status, lines) = status_of("Host: 127.0.0.1\r\n");
    assert_eq!(status, "HTTP/1.1 415 Unsupported Media Type", "no type");
    assert_eq!(lines, NO_LINES);
}

#[test]
fn json_is_accepted_with_parameters_and_in_any_case() {
    for kind in [
        "application/json",
        "application/json; charset=utf-8",
        "application/json;charset=UTF-8",
        "Application/JSON",
        "  application/json  ",
    ] {
        let (status, lines) = status_of(&format!("Host: 127.0.0.1\r\nContent-Type: {kind}\r\n"));
        assert_eq!(status, "HTTP/1.1 200 OK", "{kind}");
        assert_eq!(lines.len(), 1, "{kind}");
    }
}

#[test]
fn a_request_with_an_origin_is_400_even_when_it_looks_right() {
    for origin in ["http://evil.example", "null", ""] {
        let (status, lines) = status_of(&format!(
            "Host: 127.0.0.1\r\nContent-Type: application/json\r\nOrigin: {origin}\r\n"
        ));
        assert_eq!(status, "HTTP/1.1 400 Bad Request", "{origin}");
        assert_eq!(lines, NO_LINES, "{origin}");
    }
    // A cross-origin text/plain post carries an Origin too: it never reaches the type check.
    let (status, lines) =
        status_of("Host: 127.0.0.1\r\nContent-Type: text/plain\r\nOrigin: null\r\n");
    assert_eq!(status, "HTTP/1.1 400 Bad Request");
    assert_eq!(lines, NO_LINES);
}

#[test]
fn only_this_machine_may_be_named_in_host() {
    for host in [
        "127.0.0.1",
        "127.0.0.1:4318",
        "localhost",
        "localhost:4318",
        "LocalHost:80",
    ] {
        let (status, lines) = status_of(&format!(
            "Host: {host}\r\nContent-Type: application/json\r\n"
        ));
        assert_eq!(status, "HTTP/1.1 200 OK", "{host}");
        assert_eq!(lines.len(), 1, "{host}");
    }
    for host in [
        "evil.example",
        "evil.example:4318",
        "127.0.0.1.evil.example",
        "localhost.evil.example:80",
        "127.0.0.1:",
        "127.0.0.1:port",
        "127.0.0.1:80:80",
        "[::1]:4318",
        "",
    ] {
        let (status, lines) = status_of(&format!(
            "Host: {host}\r\nContent-Type: application/json\r\n"
        ));
        assert_eq!(status, "HTTP/1.1 400 Bad Request", "{host}");
        assert_eq!(lines, NO_LINES, "{host}");
    }
    let (status, lines) = status_of("Content-Type: application/json\r\n");
    assert_eq!(status, "HTTP/1.1 400 Bad Request", "no host");
    assert_eq!(lines, NO_LINES);
}

#[test]
fn other_paths_stay_404_whatever_their_headers() {
    let done = standard(b"GET / HTTP/1.1\r\nOrigin: http://evil.example\r\n\r\n".to_vec());
    assert_eq!(done.status(), "HTTP/1.1 404 Not Found");
}

/// Chunks of one byte, each with a 248-byte extension: 250 bytes of framing for one of body.
fn hostile_chunks(count: usize) -> Vec<u8> {
    let mut data = Vec::new();
    for _ in 0..count {
        data.extend_from_slice(format!("1;{}\r\nx\r\n", "e".repeat(248)).as_bytes());
    }
    post_with("Transfer-Encoding: chunked\r\n", &data)
}

#[test]
fn a_stream_of_chunks_that_is_mostly_framing_is_stopped_at_the_total_cap() {
    let limits = Limits {
        head: 200,
        body: 1000,
        ..Limits::STANDARD
    };
    let mut stream = Fake::new(hostile_chunks(4000));
    // One byte at a time: the byte that crosses the cap is the last one read.
    stream.step = 1;
    let done = exchange(stream, &limits);
    assert_eq!(done.status(), "HTTP/1.1 413 Payload Too Large");
    assert_eq!(done.lines, NO_LINES);
    assert_eq!(done.read, 200 + 1000 + FRAMING + 1);
}

#[test]
fn a_chunked_body_with_plenty_of_framing_but_within_the_cap_is_taken() {
    // Chunks of 4 bytes carry more framing than body, yet stay far inside the cap.
    let text = api_request_body("req-1");
    let parts: Vec<String> = text
        .as_bytes()
        .chunks(4)
        .map(|part| String::from_utf8(part.to_vec()).unwrap())
        .collect();
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    let done = standard(super::chunks(&refs));
    assert_eq!(done.status(), "HTTP/1.1 200 OK");
    assert_eq!(done.lines.len(), 1);
}

/// A stream that takes `delay` to deliver every read, as a client that drips its request.
struct Drip {
    inner: Fake,
    delay: Duration,
}

impl Read for Drip {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        sleep(self.delay);
        self.inner.read(buf)
    }
}

impl Write for Drip {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.inner.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn dripped(delay: Duration, total: Duration) -> (String, Vec<String>) {
    let mut inner = Fake::new(super::post(&api_request_body("req-1")));
    inner.step = 1;
    inner.after = After::Idle;
    let stream = Drip { inner, delay };
    let dir = TempDir::new("telemetry-drip");
    let (store, file) = open_store(&dir);
    let limits = Limits {
        total,
        ..Limits::STANDARD
    };
    let (stream, _store) = handle_within(stream, &limits, store);
    (
        String::from_utf8(stream.inner.output).unwrap(),
        lines_of(&file),
    )
}

#[test]
fn a_client_that_drips_its_request_past_the_total_time_is_dropped_unanswered() {
    // Every read is within the idle time, so only the total deadline can end this.
    let (answer, lines) = dripped(Duration::from_millis(5), Duration::from_millis(100));
    assert_eq!(answer, "");
    assert_eq!(lines, NO_LINES);
}

#[test]
fn a_request_that_arrives_within_the_total_time_is_served() {
    let (answer, lines) = dripped(Duration::ZERO, Limits::STANDARD.total);
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
    assert_eq!(lines.len(), 1);
    let (answer, _) = dripped(Duration::ZERO, Duration::ZERO);
    assert_eq!(answer, "", "a connection with no time at all is not read");
}
