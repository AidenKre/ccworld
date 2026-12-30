//! The fake kitty the porthole is tested against: a socket in a temporary directory, served by
//! a thread, with windows a test changes and every command kept.

use super::*;

/// What the fake kitty has: windows by id with their foreground pids, and what it was sent.
#[derive(Default)]
pub(super) struct Has {
    pub(super) windows: BTreeMap<u64, Vec<u32>>,
    pub(super) screen: String,
    /// Every command as (name, payload).
    pub(super) calls: Vec<(String, Value)>,
    /// A command of this name gets no answer.
    pub(super) mute: Option<&'static str>,
    /// What `ls` says of every window's screen; `None` leaves it unsaid.
    pub(super) alternate: Option<bool>,
    /// What `ls` says of every window's size; `None` leaves it unsaid.
    pub(super) size: Option<(u16, u16)>,
    /// How long each answer takes.
    pub(super) slow: Duration,
    pub(super) held: Vec<UnixStream>,
}

#[derive(Clone)]
pub(super) struct Kitty(pub(super) Arc<Mutex<Has>>);

impl Kitty {
    pub(super) fn serve(path: &PathBuf) -> Kitty {
        let listener = UnixListener::bind(path).unwrap();
        let has = Arc::new(Mutex::new(Has::default()));
        let shared = Arc::clone(&has);
        thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.unwrap(), &shared);
            }
        });
        Kitty(has)
    }

    pub(super) fn window(&self, id: u64, pids: &[u32]) {
        self.0.lock().unwrap().windows.insert(id, pids.to_vec());
    }

    pub(super) fn close(&self, id: u64) {
        self.0.lock().unwrap().windows.remove(&id);
    }

    pub(super) fn shows(&self, text: &str) {
        self.0.lock().unwrap().screen = text.to_string();
    }

    pub(super) fn mute(&self, cmd: &'static str) {
        self.0.lock().unwrap().mute = Some(cmd);
    }

    pub(super) fn calls(&self) -> Vec<(String, Value)> {
        self.0.lock().unwrap().calls.clone()
    }

    pub(super) fn names(&self) -> Vec<String> {
        self.calls().into_iter().map(|c| c.0).collect()
    }

    /// The commands that put something into a window, as `cmd match what`.
    pub(super) fn sent(&self) -> Vec<String> {
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap().to_string();
        self.calls()
            .into_iter()
            .filter_map(|(cmd, p)| match cmd.as_str() {
                "send-text" => Some(format!(
                    "text {} {} {}",
                    text(&p, "match"),
                    text(&p, "bracketed_paste"),
                    text(&p, "data")
                )),
                "send-key" => {
                    let keys = p.get("keys").and_then(Value::as_array).unwrap();
                    let keys: Vec<&str> = keys.iter().map(|k| k.as_str().unwrap()).collect();
                    let key = keys.join(" ");
                    Some(format!("key {} {key}", text(&p, "match")))
                }
                _ => None,
            })
            .collect()
    }
}

fn answer(mut stream: UnixStream, has: &Arc<Mutex<Has>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while !buf.ends_with(b"\x1b\\") {
        let n = stream.read(&mut chunk).unwrap();
        assert!(n > 0);
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = &buf["\x1bP@kitty-cmd".len()..buf.len() - 2];
    let command = parse(std::str::from_utf8(body).unwrap()).unwrap();
    let cmd = command
        .get("cmd")
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    let payload = command.get("payload").unwrap().clone();
    let slow = has.lock().unwrap().slow;
    thread::sleep(slow);
    let mut has = has.lock().unwrap();
    has.calls.push((cmd.clone(), payload.clone()));
    if has.mute == Some(cmd.as_str()) {
        has.held.push(stream);
        return;
    }
    let id = payload.get("match").and_then(Value::as_str);
    let id: Option<u64> = id.map(|m| m.strip_prefix("id:").unwrap().parse().unwrap());
    let reply = if id.is_some_and(|id| !has.windows.contains_key(&id)) {
        r#"{"ok":false,"error":"No matching windows"}"#.to_string()
    } else {
        match cmd.as_str() {
            "ls" => {
                let windows: Vec<String> = has
                    .windows
                    .iter()
                    .filter(|(w, _)| id.is_none_or(|id| id == **w))
                    .map(|(w, pids)| {
                        let pids: Vec<String> =
                            pids.iter().map(|p| format!(r#"{{"pid":{p}}}"#)).collect();
                        let size = has.size.map_or_else(String::new, |(c, r)| {
                            format!(r#""columns":{c},"lines":{r},"#)
                        });
                        format!(
                            r#"{{"id":{w},"pid":{SHELL},{size}{}"foreground_processes":[{}]}}"#,
                            has.alternate.map_or_else(String::new, |on| format!(
                                r#""in_alternate_screen":{on},"#
                            )),
                            pids.join(",")
                        )
                    })
                    .collect();
                let windows = windows.join(",");
                format!(
                    r#"{{"ok":true,"data":[{{"id":1,"tabs":[{{"id":2,"windows":[{windows}]}}]}}]}}"#
                )
            }
            "get-text" => {
                let text = Value::from(has.screen.as_str()).to_compact();
                format!(r#"{{"ok":true,"data":{text}}}"#)
            }
            _ => r#"{"ok":true}"#.to_string(),
        }
    };
    write!(stream, "\x1bP@kitty-cmd{reply}\x1b\\").ok();
}
