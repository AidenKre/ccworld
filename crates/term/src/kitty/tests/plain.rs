//! Tests for what `Kitty` does in a terminal that is not kitty.

use super::{Out, PROBE_TIMEOUT, Stty};
use crate::host::Host;
use crate::kitty::{Incoming, Kitty, Parts};
use crate::porthole::{Porthole, PortholeParts};
use crate::{Cell, Frame, Input, Rgb, Style, Terminal};
use signal_hook::consts::SIGWINCH;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

const PLAIN: Host = Host {
    kitty: false,
    octants: false,
};
const KITTY: Host = Host {
    kitty: true,
    octants: true,
};

/// A `Kitty` as `open` makes it for `host`, or with no host, as `start` alone makes it.
fn start(stty: Stty, host: impl Into<Option<Host>>) -> (Kitty, Out, Sender<Incoming>) {
    let out = Out::default();
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(out.clone()),
        incoming,
        runner: Box::new(stty),
        probe_timeout: PROBE_TIMEOUT,
        signalled: std::sync::Arc::default(),
    };
    let mut kitty = Kitty::start(parts).unwrap();
    if let Some(host) = host.into() {
        kitty = kitty.with_host(host).unwrap();
    }
    (kitty, out, tx)
}

/// The bytes `host` is sent for a frame with an octant in it, then for one cell of it changed
/// through `present_touched`, start-up excluded.
fn drawn(host: impl Into<Option<Host>>) -> Vec<u8> {
    let (mut kitty, out, _tx) = start(Stty::new(), host);
    let style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(4, 5, 6),
        bold: false,
    };
    let octant = |ch| Cell::Glyph { ch, style };
    let mut frame = Frame::new(80, 24, octant('\u{1CD00}'));
    let start = out.len();
    kitty.wait_for_writes();
    kitty.present(&frame).unwrap();
    frame.set(3, 2, octant('\u{1CDE5}'));
    kitty.present_touched(&frame, &[(3, 2)]).unwrap();
    out.bytes().split_off(start)
}

#[test]
fn octants_are_sent_as_quadrants_only_where_the_host_lacks_them() {
    let text = String::from_utf8(drawn(PLAIN)).unwrap();
    assert!(text.contains('▘') && text.contains('▟'), "{text:?}");
    assert!(
        !text
            .chars()
            .any(|c| ('\u{1CD00}'..='\u{1CDFF}').contains(&c))
    );
    let ghostty = Host {
        kitty: false,
        octants: true,
    };
    assert_eq!(drawn(ghostty), drawn(KITTY));
}

#[test]
fn kitty_is_sent_the_bytes_it_was_sent_without_a_host() {
    let bytes = drawn(KITTY);
    assert_eq!(bytes, drawn(None));
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains('\u{1CD00}') && text.contains('\u{1CDE5}'));
    assert!(!text.contains('▘'));
}

fn resizes(kitty: &mut Kitty) -> Vec<Input> {
    let mut all = kitty.poll_input(Duration::ZERO);
    all.retain(|i| matches!(i, Input::Resize { .. }));
    all
}

#[test]
fn a_size_change_is_followed_from_the_signal_outside_kitty() {
    let mut stty = Stty::new();
    let (mut kitty, ..) = start(stty.clone(), PLAIN);
    stty.size = Some("50 150\n");
    kitty.runner = Box::new(stty);
    signal_hook::low_level::raise(SIGWINCH).unwrap();
    let want = Input::Resize {
        cols: 150,
        rows: 50,
    };
    assert_eq!(resizes(&mut kitty), vec![want]);
    assert_eq!(kitty.size(), (150, 50));
    assert!(!kitty.switches_windows());
    signal_hook::low_level::raise(SIGWINCH).unwrap();
    assert_eq!(
        resizes(&mut kitty),
        Vec::new(),
        "the same size is no change"
    );
}

#[test]
fn kitty_is_left_to_its_own_size_reports() {
    let mut stty = Stty::new();
    let (mut kitty, ..) = start(stty.clone(), KITTY);
    stty.size = Some("50 150\n");
    kitty.runner = Box::new(stty);
    signal_hook::low_level::raise(SIGWINCH).unwrap();
    assert_eq!(resizes(&mut kitty), Vec::new());
    assert_eq!(kitty.size(), (80, 24));
    assert!(kitty.switches_windows());
}

#[test]
fn the_porthole_is_offered_in_kitty_only() {
    for (host, offered) in [(KITTY, true), (PLAIN, false)] {
        let (reply, _replies) = mpsc::channel();
        let porthole = Porthole::new(PortholeParts {
            remote: None,
            tmpdir: std::path::PathBuf::new(),
            procs: Box::new(crate::locate::SystemProcesses::new(false, None)),
            own_uid: 0,
            reply,
            deadline: Duration::ZERO,
            settle: Duration::ZERO,
        });
        let (kitty, ..) = start(Stty::new(), host);
        let kitty = kitty.with_porthole(porthole);
        assert_eq!(kitty.reaches_screens(), offered, "{host:?}");
    }
}
