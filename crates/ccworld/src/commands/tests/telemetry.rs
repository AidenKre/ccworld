//! Tests for `telemetry serve`: what it prints, where it writes and when it refuses to start.
//! Every listener is on an ephemeral port or on one the test holds itself.

use super::*;
use crate::claude::telemetry::fixtures::api_request_body;
use crate::testutil::{PATIENCE, watched};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};

fn ephemeral() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

/// Runs `telemetry_cmd::run` on `listener` for `connections` connections.
///
/// The run is on a thread of its own, so a server that waits for a connection nobody makes
/// fails the test at the deadline instead of holding it.
fn serve_on(
    env: BTreeMap<String, String>,
    uid: u32,
    listener: &TcpListener,
    connections: usize,
) -> Done {
    let listener = listener.try_clone().unwrap();
    watched(move || {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut ctx = Ctx {
            env,
            stdin: &mut io::empty(),
            stdout: &mut out,
            stderr: &mut err,
            now_ms: &|| 1_700_000_000_000,
            exe: PathBuf::new(),
            uid,
            stdin_tty: false,
            stdout_tty: false,
            proc_exists: false,
            open: &no_terminal,
            end_by_signal: &|_| {},
        };
        let code = telemetry_cmd::run(&mut ctx, &listener, connections);
        Done {
            code,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
            ended: None,
        }
    })
    .finish(PATIENCE)
}

fn post(addr: SocketAddr, body: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    // A server that never answers leaves the connection in the listener's backlog, where an
    // unbounded read would wait for ever.
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let request = format!(
        "POST /v1/logs HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn serve_prints_the_settings_for_its_port_and_files_what_arrives() {
    let w = World::new();
    let (listener, addr) = ephemeral();
    let client = thread::spawn(move || post(addr, &api_request_body("req-1")));
    let done = serve_on(w.env(), w.uid, &listener, 1);
    assert!(client.join().unwrap().starts_with("HTTP/1.1 200 OK"));
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    let port = addr.port();
    for line in [
        "CLAUDE_CODE_ENABLE_TELEMETRY=1",
        "OTEL_LOGS_EXPORTER=otlp",
        "OTEL_METRICS_EXPORTER=none",
        "OTEL_EXPORTER_OTLP_PROTOCOL=http/json",
        &format!("OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:{port}"),
    ] {
        assert!(
            done.out.lines().any(|l| l == line),
            "{line} in {}",
            done.out
        );
    }
    let dir = w.state().join("telemetry");
    let file = dir.join("api_requests.jsonl");
    assert!(
        done.out.contains(&format!("127.0.0.1:{port}")),
        "{}",
        done.out
    );
    assert!(
        done.out.contains(&file.display().to_string()),
        "{}",
        done.out
    );
    assert_eq!(crate::testutil::read(&file).unwrap().lines().count(), 1);
    assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
    // Nothing of the user's own settings is touched or made.
    assert!(!w.dir.path().join(".claude").exists());
}

#[test]
fn serve_refuses_a_port_that_is_taken_and_says_which() {
    let w = World::new();
    let (held, addr) = ephemeral();
    let port = addr.port().to_string();
    let done = run(&w, "", &["telemetry", "serve", "--port", &port]);
    assert_eq!(done.code, 1);
    assert_eq!(done.out, "");
    assert!(
        done.err.contains(&format!("127.0.0.1:{port}")),
        "{}",
        done.err
    );
    assert!(!w.state().join("telemetry").exists());
    drop(held);
}

#[test]
fn serve_without_a_home_or_with_a_telemetry_directory_others_can_write_does_not_start() {
    let (listener, _) = ephemeral();
    let done = serve_on(BTreeMap::new(), 1, &listener, 1);
    assert_eq!(done.code, 1);
    assert!(done.err.contains("HOME"), "{}", done.err);
    assert_eq!(done.out, "");

    let w = World::new();
    let dir = w.state().join("telemetry");
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
    let done = serve_on(w.env(), w.uid, &listener, 1);
    assert_eq!(done.code, 1);
    assert!(done.err.contains("telemetry directory"), "{}", done.err);
    assert_eq!(done.out, "");
}

#[test]
fn telemetry_arguments_that_make_no_sense_print_the_usage_and_exit_2() {
    let w = World::new();
    for args in [
        &["telemetry"][..],
        &["telemetry", "stop"],
        &["telemetry", "serve", "--port", "0"],
        &["telemetry", "serve", "--port", "70000"],
        &["telemetry", "serve", "extra"],
    ] {
        let done = run(&w, "", args);
        assert_eq!(done.code, 2, "{args:?}");
        assert!(
            done.err.contains("telemetry serve [--port N]"),
            "{args:?}: {}",
            done.err
        );
        assert_eq!(done.out, "");
    }
    assert!(!w.state().exists());
}
