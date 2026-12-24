//! Tests for what `Kitty` does in a terminal that is not kitty.

use super::{Out, PROBE_TIMEOUT, Stty};
use crate::host::Host;
use crate::kitty::{Incoming, Kitty, Parts};
use crate::{Input, Terminal};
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

fn start(stty: Stty, host: Host) -> (Kitty, Out, Sender<Incoming>) {
    let out = Out::default();
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(out.clone()),
        incoming,
        runner: Box::new(stty),
        probe_timeout: PROBE_TIMEOUT,
        signalled: std::sync::Arc::default(),
    };
    let kitty = Kitty::start(parts).unwrap().with_host(host).unwrap();
    (kitty, out, tx)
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
}
