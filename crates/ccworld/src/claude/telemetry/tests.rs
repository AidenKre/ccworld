//! Tests for the collector over real sockets on an ephemeral port, in a scratch directory.

use super::{Limits, env_lines, serve};
use crate::claude::telemetry::fixtures::{api_request_body, lines_of, open_store};
use crate::testutil::TempDir;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

/// Sends `request` and reads the answer to the end of the connection.
fn send(addr: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

fn post(body: &str) -> String {
    format!(
        "POST /v1/logs HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn the_settings_name_the_five_variables_and_the_port() {
    assert_eq!(
        env_lines(4318),
        [
            "CLAUDE_CODE_ENABLE_TELEMETRY=1",
            "OTEL_LOGS_EXPORTER=otlp",
            "OTEL_METRICS_EXPORTER=none",
            "OTEL_EXPORTER_OTLP_PROTOCOL=http/json",
            "OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318",
        ]
    );
    assert_eq!(
        env_lines(4400)[4],
        "OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4400"
    );
}

#[test]
fn connections_are_served_one_after_another_and_the_file_holds_what_was_allowed() {
    let dir = TempDir::new("telemetry-serve");
    let (mut store, file) = open_store(&dir);
    let (listener, addr) = listener();
    let server = thread::spawn(move || {
        serve(&listener, &mut store, &Limits::STANDARD, 3);
        store
    });
    let first = send(addr, &post(&api_request_body("req-1")));
    assert!(first.starts_with("HTTP/1.1 200 OK"), "{first}");
    assert!(first.ends_with("\r\n\r\n{}"), "{first}");
    let repeated = send(addr, &post(&api_request_body("req-1")));
    assert!(repeated.starts_with("HTTP/1.1 200 OK"));
    let missing = send(addr, "GET /v1/logs HTTP/1.1\r\n\r\n");
    assert!(missing.starts_with("HTTP/1.1 404 Not Found"), "{missing}");
    server.join().unwrap();

    assert_eq!(lines_of(&file).len(), 1);
    let text = std::fs::read_to_string(&file).unwrap();
    for gone in [
        "user.email",
        "fake-email-value",
        "user.id",
        "user.account_uuid",
        "user.account_id",
        "organization.id",
        "host.name",
        "host.arch",
        "workspace.host_paths",
        "prompt",
        "tool_input",
        "uid-fake",
        "org-fake",
    ] {
        assert!(!text.contains(gone), "{gone} in {text}");
    }
    assert!(text.contains(r#""session.id":"sess-1""#));
}

#[test]
fn a_connection_that_says_nothing_is_closed_after_the_idle_time_and_the_next_is_served() {
    let dir = TempDir::new("telemetry-serve");
    let (mut store, _file) = open_store(&dir);
    let (listener, addr) = listener();
    let limits = Limits {
        idle: Duration::from_millis(100),
        ..Limits::STANDARD
    };
    let server = thread::spawn(move || serve(&listener, &mut store, &limits, 2));
    let mut silent = TcpStream::connect(addr).unwrap();
    silent
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = [0u8; 16];
    // The server closes the connection: the read ends with no bytes, not with a timeout.
    assert_eq!(silent.read(&mut buf).unwrap(), 0);
    let answer = send(addr, "GET / HTTP/1.1\r\n\r\n");
    assert!(answer.starts_with("HTTP/1.1 404 Not Found"), "{answer}");
    server.join().unwrap();
}

#[test]
fn a_body_over_the_limit_is_refused_over_a_socket_and_no_line_is_written() {
    let dir = TempDir::new("telemetry-serve");
    let (mut store, file) = open_store(&dir);
    let (listener, addr) = listener();
    let server = thread::spawn(move || serve(&listener, &mut store, &Limits::STANDARD, 1));
    let request = "POST /v1/logs HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 1048577\r\n\r\n";
    let answer = send(addr, request);
    assert!(
        answer.starts_with("HTTP/1.1 413 Payload Too Large"),
        "{answer}"
    );
    server.join().unwrap();
    assert_eq!(lines_of(&file), Vec::<String>::new());
}
