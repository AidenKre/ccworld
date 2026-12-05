//! Tests of the terminal a run drives: bytes read in cuts, sizes, faults and clicks.

use super::*;
use ccworld_term::Key;

#[test]
fn a_resize_gives_a_fresh_screen_and_tells_the_app() {
    let mut t = HuntTerm::new(30, 10);
    t.write(b"\x1b[1;1H");
    assert_eq!(t.writes.len(), 2);
    assert!(t.resize(50, 12));
    assert_eq!(t.size(), (50, 12));
    assert_eq!(t.writes, [ENTER.to_vec()]);
    assert!(t.screen.alt_screen());
    assert_eq!(
        t.poll_input(Duration::ZERO),
        [Input::Resize { cols: 50, rows: 12 }]
    );
}

#[test]
fn a_resize_to_the_same_size_leaves_the_screen_alone() {
    let mut t = HuntTerm::new(30, 10);
    t.write(b"\x1b[1;1H");
    assert!(!t.resize(30, 10));
    assert_eq!(t.writes.len(), 2);
    assert_eq!(
        t.poll_input(Duration::ZERO),
        [Input::Resize { cols: 30, rows: 10 }]
    );
}

#[test]
fn switches_and_focus_checks_are_answered_on_the_next_poll() {
    let mut t = HuntTerm::new(30, 10);
    t.focus_session(7);
    t.request_focused(&[7]);
    t.inputs.push_back(Input::FocusGained);
    assert_eq!(
        t.poll_input(Duration::ZERO),
        [
            Input::Switched {
                pid: 7,
                result: Ok(())
            },
            Input::Focused { pids: vec![] },
            Input::FocusGained
        ]
    );
    assert_eq!(t.poll_input(Duration::ZERO), []);
}

#[test]
fn closing_leaves_the_alternate_screen() {
    let mut t = HuntTerm::new(30, 10);
    t.close();
    assert!(!t.screen.alt_screen());
    assert_eq!(t.writes.last().map(Vec::as_slice), Some(LEAVE));
}

fn polled(t: &mut HuntTerm) -> Vec<Input> {
    t.poll_input(Duration::ZERO)
}

fn chars(text: &str) -> Vec<Input> {
    text.chars().map(|c| Input::Key(Key::Char(c))).collect()
}

#[test]
fn a_lone_escape_becomes_escape_only_when_a_poll_brings_nothing() {
    let mut t = HuntTerm::new(30, 10);
    t.queue.push_back(vec![vec![0x1b]]);
    assert_eq!(polled(&mut t), []);
    assert_eq!(polled(&mut t), [Input::Key(Key::Esc)]);
    assert_eq!(polled(&mut t), []);
}

#[test]
fn an_escape_sequence_split_across_polls_is_one_key() {
    let mut t = HuntTerm::new(30, 10);
    t.queue.push_back(vec![b"\x1b[".to_vec()]);
    t.queue.push_back(vec![b"A".to_vec()]);
    assert_eq!(polled(&mut t), []);
    assert_eq!(polled(&mut t), [Input::Key(Key::Up)]);
}

#[test]
fn an_escape_given_up_on_between_polls_leaves_its_tail_as_keys() {
    let mut t = HuntTerm::new(30, 10);
    t.queue.push_back(vec![b"\x1b".to_vec()]);
    t.queue.push_back(Vec::new());
    t.queue.push_back(vec![b"[A".to_vec()]);
    let mut all = polled(&mut t);
    all.extend(polled(&mut t));
    all.extend(polled(&mut t));
    let mut want = vec![Input::Key(Key::Esc)];
    want.extend(chars("[A"));
    assert_eq!(all, want);
}

#[test]
fn a_paste_is_one_key_per_character_and_wide_text_split_inside_a_character_is_whole() {
    let mut t = HuntTerm::new(30, 10);
    let text = "qrs港🚢x";
    t.feed(text.as_bytes(), 7);
    let mut got = Vec::new();
    for _ in 0..12 {
        got.extend(polled(&mut t));
    }
    assert_eq!(got, chars(text));
}

#[test]
fn reads_are_cut_where_the_seed_says_and_lose_no_byte() {
    let bytes: Vec<u8> = (0..200).collect();
    let a = polls(&bytes, 3);
    assert_eq!(a, polls(&bytes, 3));
    assert_ne!(a, polls(&bytes, 4));
    let flat: Vec<u8> = a.iter().flatten().flatten().copied().collect();
    assert_eq!(flat, bytes);
    assert!(a.iter().flatten().all(|read| !read.is_empty()));
    assert!(a.iter().flatten().count() <= 5);
    let seen: std::collections::BTreeSet<usize> = (0..60).map(|s| polls(&bytes, s).len()).collect();
    assert!(seen.len() >= 3, "{seen:?}");
    assert!((0..60).any(|s| polls(&bytes, s).iter().any(Vec::is_empty)));
    assert_eq!(polls(&[], 1).len(), 1);
    assert_eq!(polls(b"x", 1), [vec![b"x".to_vec()]]);
}

#[test]
fn a_storm_that_ends_at_the_size_it_began_still_blanks_the_screen() {
    let mut t = HuntTerm::new(30, 10);
    t.write(b"\x1b[1;1H\x1b[22;38;2;1;2;3;48;2;0;0;0mhello");
    assert!(t.resize(40, 12));
    assert!(t.resize(30, 10));
    assert_eq!(t.size(), (30, 10));
    assert!(t.screen.find("hello").is_none());
    assert_eq!(
        polled(&mut t),
        [
            Input::Resize { cols: 40, rows: 12 },
            Input::Resize { cols: 30, rows: 10 }
        ]
    );
}

#[test]
fn caps_come_from_the_run() {
    let mut t = HuntTerm::new(30, 10);
    assert!(!t.caps().text_scale);
    t.set_caps(Caps { text_scale: true });
    assert!(t.caps().text_scale);
}

#[test]
fn faults_turn_the_knobs_and_a_refused_frame_is_remembered() {
    let mut t = HuntTerm::new(30, 10);
    let note = Notification {
        id: "ccw-1".into(),
        title: "t".into(),
        body: "b".into(),
    };
    t.fault(&Fault::SwitchFails(true));
    t.focus_session(5);
    assert_eq!(
        polled(&mut t),
        [Input::Switched {
            pid: 5,
            result: Err("no window answers".into())
        }]
    );
    t.fault(&Fault::NotifyFails(true));
    assert!(t.notify(&note).is_err());
    assert_eq!(t.sent, Vec::<String>::new());
    t.fault(&Fault::NotifyFails(false));
    t.notify(&note).unwrap();
    assert_eq!(t.sent, ["ccw-1"]);
    t.fault(&Fault::Remote("no socket".into()));
    assert_eq!(t.remote_status().as_deref(), Some("no socket"));
    t.fault(&Fault::Remote(String::new()));
    assert_eq!(t.remote_status(), None);
    let style = ccworld_term::Style {
        fg: ccworld_term::Rgb::default(),
        bg: ccworld_term::Rgb::default(),
        bold: false,
    };
    let frame = Frame::new(30, 10, ccworld_term::Cell::Glyph { ch: ' ', style });
    t.fault(&Fault::PresentFails);
    assert!(t.present(&frame).is_err());
    assert!(t.refused());
    t.present(&frame).unwrap();
}

#[test]
fn focus_checks_are_answered_empty_fully_or_never() {
    let mut t = HuntTerm::new(30, 10);
    t.request_focused(&[1, 2]);
    assert_eq!(polled(&mut t), [Input::Focused { pids: vec![] }]);
    t.fault(&Fault::Focus(FocusMode::Own));
    t.request_focused(&[1, 2]);
    assert_eq!(polled(&mut t), [Input::Focused { pids: vec![1, 2] }]);
    t.fault(&Fault::Focus(FocusMode::Never));
    t.request_focused(&[1]);
    t.request_focused(&[2]);
    assert_eq!(polled(&mut t), []);
    t.fault(&Fault::Focus(FocusMode::Own));
    t.request_focused(&[3]);
    assert_eq!(polled(&mut t), [Input::Focused { pids: vec![3] }]);
}

#[test]
fn a_click_names_a_sent_notice_counting_round_or_one_never_sent() {
    let mut t = HuntTerm::new(30, 10);
    t.click(0);
    assert_eq!(
        polled(&mut t),
        [Input::NotificationClicked {
            id: "ccw-999999".into()
        }]
    );
    for id in ["ccw-1", "ccw-2"] {
        let note = Notification {
            id: id.into(),
            title: "t".into(),
            body: "b".into(),
        };
        t.notify(&note).unwrap();
    }
    t.click(3);
    assert_eq!(
        polled(&mut t),
        [Input::NotificationClicked { id: "ccw-2".into() }]
    );
}

#[test]
fn a_resize_report_of_the_same_size_makes_the_next_frame_paint_whole() {
    let style = ccworld_term::Style {
        fg: ccworld_term::Rgb::default(),
        bg: ccworld_term::Rgb::default(),
        bold: false,
    };
    let frame = Frame::new(6, 3, ccworld_term::Cell::Glyph { ch: 'x', style });
    for by_bytes in [false, true] {
        let mut t = HuntTerm::new(6, 3);
        t.present(&frame).unwrap();
        let first = t.writes.len();
        t.present(&frame).unwrap();
        assert_eq!(t.writes.len(), first, "an unchanged frame writes nothing");
        if by_bytes {
            t.feed(b"\x1b[48;3;6;0;0t", 0);
        } else {
            t.resize(6, 3);
        }
        let _ = t.poll_input(Duration::ZERO);
        t.present(&frame).unwrap();
        assert_eq!(t.writes.len(), first + 1, "bytes={by_bytes}");
    }
}
