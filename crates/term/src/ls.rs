//! Kitty's `ls` call and its answer.
//!
//! The answer is read leniently: an entry whose `id` is missing or of the wrong type is
//! skipped, any other missing field takes its empty value, and unknown fields are ignored.
//!
//! Must not know: the app's types.

use ccworld_json::{Value, parse_pruned};
use std::collections::BTreeMap;

/// One kitty window: a pane holding one shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// Kitty's id for the window, as `focus_window` takes it.
    pub id: u64,
    /// Whether this is the active window of its tab.
    pub is_focused: bool,
    /// The pid of the shell kitty started in the window.
    pub pid: Option<u32>,
    /// The pids of the processes in the window's foreground process group.
    pub foreground_pids: Vec<u32>,
    /// Whether the window shows the alternate screen; `None` where kitty does not say.
    pub in_alternate_screen: Option<bool>,
    /// The window's size as (columns, lines); `None` where kitty does not say both.
    pub cells: Option<(u16, u16)>,
    /// The user variables set on the window; one whose value is not text is left out.
    pub user_vars: BTreeMap<String, String>,
}

/// One tab of an OS window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    /// Kitty's id for the tab.
    pub id: u64,
    /// Whether this is the active tab of the OS window that has keyboard focus.
    pub is_focused: bool,
    /// Whether this is the tab showing in its OS window, focused or not.
    pub is_active: bool,
    /// The tab's windows, in kitty's order.
    pub windows: Vec<Window>,
}

/// One top-level window on the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsWindow {
    /// Kitty's id for the OS window.
    pub id: u64,
    /// Whether this OS window has keyboard focus.
    pub is_focused: bool,
    /// The OS window's tabs, in kitty's order.
    pub tabs: Vec<Tab>,
}

/// Reads the `data` of kitty's `ls` reply: the list itself, or the list written as a JSON
/// string (as kitty sends it), decoded with the depth-capped parser. Anything that is not a
/// list gives an empty one. A string is decoded without the members this module never reads,
/// which is most of kitty's answer (environments, command lines, titles).
pub fn parse_ls(data: &Value) -> Vec<OsWindow> {
    let decoded;
    let list = match data {
        Value::String(text) => match parse_pruned(text, &read_by_us) {
            Ok(v) => {
                decoded = v;
                &decoded
            }
            Err(_) => return Vec::new(),
        },
        other => other,
    };
    items(list).filter_map(os_window).collect()
}

/// Whether the member `key` of an object `depth` levels down is one of those read below. In
/// kitty's shape depth 1 is an OS window, 3 a tab, 5 a window, 6 its user variables (every
/// name is read) and 7 one of its foreground processes; an object anywhere else is reached only
/// through a member that is itself not read, or read as the wrong type and so ignored.
fn read_by_us(depth: usize, key: &str) -> bool {
    match depth {
        1 => matches!(key, "id" | "is_focused" | "tabs"),
        3 => matches!(key, "id" | "is_focused" | "is_active" | "windows"),
        5 => matches!(
            key,
            "id" | "is_focused"
                | "pid"
                | "foreground_processes"
                | "user_vars"
                | "in_alternate_screen"
                | "columns"
                | "lines"
        ),
        6 => true,
        7 => key == "pid",
        _ => false,
    }
}

/// The elements of `v` if it is an array, else none.
fn items(v: &Value) -> std::slice::Iter<'_, Value> {
    v.as_array().unwrap_or_default().iter()
}

/// The elements of the array member `key` of `v`, or none.
fn member_items<'a>(v: &'a Value, key: &str) -> std::slice::Iter<'a, Value> {
    v.get(key).map_or([].iter(), items)
}

/// The member `key`, false unless it is `true`.
fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The `pid` member, if it is a number that fits a pid.
fn pid(v: &Value) -> Option<u32> {
    u32::try_from(v.get("pid")?.as_u64()?).ok()
}

/// The `columns` and `lines` members, if both are numbers that fit a screen's size.
fn size(v: &Value) -> Option<(u16, u16)> {
    let cells = |key| u16::try_from(v.get(key)?.as_u64()?).ok();
    Some((cells("columns")?, cells("lines")?))
}

/// The `id` member, if it is a whole number.
fn id(v: &Value) -> Option<u64> {
    v.get("id")?.as_u64()
}

fn os_window(v: &Value) -> Option<OsWindow> {
    Some(OsWindow {
        id: id(v)?,
        is_focused: flag(v, "is_focused"),
        tabs: member_items(v, "tabs").filter_map(tab).collect(),
    })
}

fn tab(v: &Value) -> Option<Tab> {
    Some(Tab {
        id: id(v)?,
        is_focused: flag(v, "is_focused"),
        is_active: flag(v, "is_active"),
        windows: member_items(v, "windows").filter_map(window).collect(),
    })
}

fn window(v: &Value) -> Option<Window> {
    Some(Window {
        id: id(v)?,
        is_focused: flag(v, "is_focused"),
        pid: pid(v),
        foreground_pids: member_items(v, "foreground_processes")
            .filter_map(pid)
            .collect(),
        in_alternate_screen: v.get("in_alternate_screen").and_then(Value::as_bool),
        cells: size(v),
        user_vars: v
            .get("user_vars")
            .and_then(Value::as_object)
            .unwrap_or_default()
            .iter()
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::{OsWindow, Tab, Window, parse_ls};
    use ccworld_json::{Value, parse, write::quote};
    use std::collections::BTreeMap;

    const TWO: &str = r#"[
      {"id": 1, "is_focused": true, "platform_window_id": 99, "tabs": [
        {"id": 2, "is_focused": true, "is_active": true, "title": "a", "windows": [
          {"id": 3, "is_focused": true, "pid": 100, "cwd": "/x",
           "foreground_processes": [{"pid": 101, "cmdline": ["claude"]}, {"pid": 102}]},
          {"id": 4, "is_focused": false, "pid": 200}
        ]}
      ]},
      {"id": 5, "is_focused": false, "tabs": []}
    ]"#;

    fn expected() -> Vec<OsWindow> {
        let w3 = Window {
            id: 3,
            is_focused: true,
            pid: Some(100),
            foreground_pids: vec![101, 102],
            in_alternate_screen: None,
            cells: None,
            user_vars: BTreeMap::new(),
        };
        let w4 = Window {
            id: 4,
            is_focused: false,
            pid: Some(200),
            foreground_pids: vec![],
            in_alternate_screen: None,
            cells: None,
            user_vars: BTreeMap::new(),
        };
        let tab = Tab {
            id: 2,
            is_focused: true,
            is_active: true,
            windows: vec![w3, w4],
        };
        vec![
            OsWindow {
                id: 1,
                is_focused: true,
                tabs: vec![tab],
            },
            OsWindow {
                id: 5,
                is_focused: false,
                tabs: vec![],
            },
        ]
    }

    #[test]
    fn which_screen_a_window_shows_is_read_and_unsaid_stays_unknown() {
        let list = r#"[{"id":1,"tabs":[{"id":2,"windows":[
            {"id":3,"in_alternate_screen":true},
            {"id":4,"in_alternate_screen":false},
            {"id":5},
            {"id":6,"in_alternate_screen":1}]}]}]"#;
        for data in [parse(list).unwrap(), Value::from(list)] {
            let windows = &parse_ls(&data)[0].tabs[0].windows;
            let said: Vec<_> = windows.iter().map(|w| w.in_alternate_screen).collect();
            assert_eq!(said, [Some(true), Some(false), None, None]);
        }
    }

    #[test]
    fn a_list_is_read_with_unknown_fields_ignored() {
        assert_eq!(parse_ls(&parse(TWO).unwrap()), expected());
    }

    #[test]
    fn a_list_written_as_a_json_string_is_decoded_first() {
        let data = parse(&quote(TWO)).unwrap();
        assert!(matches!(data, Value::String(_)));
        assert_eq!(parse_ls(&data), expected());
    }

    #[test]
    fn a_string_that_is_not_json_or_not_a_list_gives_nothing() {
        assert_eq!(parse_ls(&Value::from("[{")), vec![]);
        assert_eq!(parse_ls(&Value::from(quote(TWO))), vec![]);
        assert_eq!(parse_ls(&parse(r#"{"id": 1}"#).unwrap()), vec![]);
        assert_eq!(parse_ls(&Value::Null), vec![]);
    }

    #[test]
    fn entries_with_a_missing_or_wrong_id_are_skipped() {
        let text = r#"[{"tabs": []}, {"id": "1"}, {"id": -1}, {"id": 1.5}, {"id": 7,
            "tabs": [{"id": null}, {"id": 8, "windows": [{"pid": 1}, {"id": 9}, "w"]}, 3]}]"#;
        let w9 = Window {
            id: 9,
            is_focused: false,
            pid: None,
            foreground_pids: vec![],
            in_alternate_screen: None,
            cells: None,
            user_vars: BTreeMap::new(),
        };
        let tab = Tab {
            id: 8,
            is_focused: false,
            is_active: false,
            windows: vec![w9],
        };
        let want = vec![OsWindow {
            id: 7,
            is_focused: false,
            tabs: vec![tab],
        }];
        assert_eq!(parse_ls(&parse(text).unwrap()), want);
    }

    #[test]
    fn fields_of_the_wrong_type_take_their_empty_value() {
        let text = r#"[{"id": 1, "is_focused": "yes", "tabs": {"id": 2}}, {"id": 3, "tabs": [
            {"id": 4, "is_focused": 1, "windows": [{"id": 5, "is_focused": true,
              "pid": 4294967296, "foreground_processes": [{"pid": "6"}, {"pid": -7}, 8, {"pid": 9}]},
              {"id": 6, "pid": "10", "foreground_processes": "11"}]}]}]"#;
        let w5 = Window {
            id: 5,
            is_focused: true,
            pid: None,
            foreground_pids: vec![9],
            in_alternate_screen: None,
            cells: None,
            user_vars: BTreeMap::new(),
        };
        let w6 = Window {
            id: 6,
            is_focused: false,
            pid: None,
            foreground_pids: vec![],
            in_alternate_screen: None,
            cells: None,
            user_vars: BTreeMap::new(),
        };
        let tab = Tab {
            id: 4,
            is_focused: false,
            is_active: false,
            windows: vec![w5, w6],
        };
        let want = vec![
            OsWindow {
                id: 1,
                is_focused: false,
                tabs: vec![],
            },
            OsWindow {
                id: 3,
                is_focused: false,
                tabs: vec![tab],
            },
        ];
        assert_eq!(parse_ls(&parse(text).unwrap()), want);
    }

    #[test]
    fn user_variables_are_read_and_those_without_text_are_left_out() {
        let text = r#"[{"id": 1, "tabs": [{"id": 2, "windows": [
            {"id": 3, "user_vars": {"mark": "a-b", "count": 1, "other": ""}},
            {"id": 4, "user_vars": ["mark"]}]}]}]"#;
        let got = parse_ls(&parse(text).unwrap());
        let windows = &got[0].tabs[0].windows;
        let want = BTreeMap::from([
            ("mark".to_string(), "a-b".to_string()),
            ("other".to_string(), String::new()),
        ]);
        assert_eq!(windows[0].user_vars, want);
        assert_eq!(windows[1].user_vars, BTreeMap::new());
    }

    #[test]
    fn the_largest_pid_is_kept() {
        let text = r#"[{"id": 1, "tabs": [{"id": 2, "windows": [{"id": 3, "pid": 4294967295}]}]}]"#;
        let got = parse_ls(&parse(text).unwrap());
        assert_eq!(got[0].tabs[0].windows[0].pid, Some(u32::MAX));
    }

    /// What kitty's `ls` sends for one window, with fields this module never reads, one of
    /// them holding the names it does read.
    const NOISY: &str = r#"[{"id": 1, "is_focused": true, "wm_class": "kitty",
        "tabs": [{"id": 2, "title": "t\u00e9 \"q\"", "layout_state": {"id": 99, "tabs": [{"id": 1}]},
          "enabled_layouts": ["tall", "fat"], "is_active": true, "is_focused": true, "windows": [
          {"id": 3, "is_focused": true, "pid": 100, "title": "x", "cmdline": ["/bin/zsh", "-l"],
           "env": {"HOME": "/h", "pid": "1", "id": 5, "PATH": "a\\b\n"},
           "last_reported_cmdline": [], "lines": 50, "columns": 80, "scale": 1.5e0,
           "id": 3, "at_prompt": false, "created_at": 1.7e18,
           "user_vars": {"mark": "m", "n": 1},
           "foreground_processes": [{"pid": 101, "cwd": "/x", "cmdline": ["claude"], "id": 7}, {"pid": 102}]}
        ]}]},
        {"id": 5, "is_focused": false, "tabs": []}]"#;

    /// The list read from `text` written as a JSON string equals the list read from the
    /// parsed text, whatever the text holds.
    fn same_as_full_parse(text: &str) {
        let full = parse_ls(&parse(text).unwrap());
        assert_eq!(parse_ls(&Value::from(text)), full, "{text}");
    }

    #[test]
    fn a_string_reply_reads_as_the_full_parse_does() {
        same_as_full_parse(TWO);
        same_as_full_parse(NOISY);
        same_as_full_parse(
            r#"[{"id": 1, "id": 2, "is_focused": false, "is_focused": true, "tabs": [{"id": 3}], "tabs": []}]"#,
        );
        same_as_full_parse(r#"[{"i\u0064": 4, "is_f\u006fcused": true}]"#);
        same_as_full_parse(
            r#"[{"tabs": {"id": 2}, "id": 1}, {"id": 3, "tabs": [{"id": 4, "windows": [{"id": 5, "foreground_processes": {"pid": 6}, "user_vars": [["a"]]}]}]}]"#,
        );
        same_as_full_parse(r#"{"id": 1, "tabs": [{"id": 2}]}"#);
        same_as_full_parse(r#"[[{"id": 1}], 1, "a", null, [[{"id": 2, "tabs": []}]]]"#);
    }

    #[test]
    fn a_string_reply_keeps_what_locate_reads() {
        let got = parse_ls(&Value::from(NOISY));
        let window = &got[0].tabs[0].windows[0];
        assert_eq!(got.len(), 2);
        assert_eq!((window.id, window.pid), (3, Some(100)));
        assert_eq!(window.foreground_pids, vec![101, 102]);
        assert_eq!(window.user_vars.get("mark").map(String::as_str), Some("m"));
        assert!(got[0].is_focused && got[0].tabs[0].is_active && window.is_focused);
    }

    #[test]
    fn a_string_reply_that_parse_refuses_gives_nothing() {
        for text in [
            "[{\"id\": 1, \"env\": {\"a\": \"\\q\"}}]",
            "[{\"id\": 1, \"env\": [1,]}]",
            "[{\"id\": 1}] x",
            "[{\"id\": 1, \"cwd\": 01}]",
        ] {
            assert!(parse(text).is_err(), "{text}");
            assert_eq!(parse_ls(&Value::from(text)), vec![], "{text}");
        }
    }
}
