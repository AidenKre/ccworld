//! Tests for the panic hook `install_panic_hook` sets: a panic on another thread must not put
//! text on the screen the loop is drawing, and must make the next frame repaint it all.

use super::{Out, Stty, glyph, parts};
use crate::diff::diff;
use crate::kitty::Kitty;
use crate::{Caps, Frame, Terminal};
use std::panic;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

#[test]
fn a_panic_on_another_thread_stays_off_the_screen_and_the_next_frame_repaints_it_all() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let mut kitty = Kitty::start(parts).unwrap();
    let frame = Frame::new(3, 1, glyph('o'));
    kitty.present(&frame).unwrap();

    // Stands in for the default hook, which writes the message to standard error, the screen.
    let printed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&printed);
    let original = panic::take_hook();
    panic::set_hook(Box::new(move |_| flag.store(true, Ordering::SeqCst)));
    kitty.install_panic_hook(Stty::new());
    let joined = thread::spawn(|| panic!("worker broke")).join();
    drop(panic::take_hook());
    panic::set_hook(original);

    assert!(joined.is_err());
    assert!(!printed.load(Ordering::SeqCst));
    let before = out.len();
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes().get(before..).unwrap(), want);
}
