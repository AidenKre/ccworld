//! Tests for the panic hook `install_panic_hook` sets: a panic on another thread must not put
//! text on the screen the loop is drawing, must make the next frame repaint it all once, and
//! must still be reported; a panic on the owning thread puts the terminal back first.

use super::{LEAVE, Out, SAVED, Stty, UNMARK, glyph, parts};
use crate::diff::diff;
use crate::kitty::Kitty;
use crate::{Caps, Frame, Terminal};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

/// The hook is process-wide, so tests that replace it take turns.
static HOOK: Mutex<()> = Mutex::new(());

type Hook = Box<dyn Fn(&panic::PanicHookInfo<'_>) + Sync + Send + 'static>;

/// Stands in for the default hook, which writes the message to standard error, the screen.
/// It only notes panics carrying `marker`, so a failing test elsewhere cannot confuse it.
struct Standin {
    seen: Arc<AtomicBool>,
    original: Option<Hook>,
    _turn: MutexGuard<'static, ()>,
}

impl Standin {
    fn set(marker: &'static str) -> Standin {
        let turn = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&seen);
        let original = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if info.to_string().contains(marker) {
                flag.store(true, Ordering::SeqCst);
            }
        }));
        Standin {
            seen,
            original: Some(original),
            _turn: turn,
        }
    }

    fn seen(&self) -> bool {
        self.seen.load(Ordering::SeqCst)
    }
}

impl Drop for Standin {
    fn drop(&mut self) {
        drop(panic::take_hook());
        if let Some(original) = self.original.take() {
            panic::set_hook(original);
        }
    }
}

#[test]
fn a_panic_on_another_thread_stays_off_the_screen_and_the_next_frame_repaints_it_all_once() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let mut kitty = Kitty::start(parts).unwrap();
    let frame = Frame::new(3, 1, glyph('o'));
    kitty.present(&frame).unwrap();

    let standin = Standin::set("worker broke");
    kitty.install_panic_hook(Stty::new());
    let joined = thread::spawn(|| panic!("worker broke")).join();
    assert!(joined.is_err());
    assert!(!standin.seen());
    let before = out.len();
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes().get(before..).unwrap(), want);

    let before = out.len();
    kitty.present(&frame).unwrap();
    assert_eq!(out.len(), before);
}

#[test]
fn a_panic_on_another_thread_is_written_out_once_the_terminal_is_put_back() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let kitty = Kitty::start(parts).unwrap();
    let _standin = Standin::set("lost worker");
    kitty.install_panic_hook(Stty::new());
    assert!(thread::spawn(|| panic!("lost worker")).join().is_err());
    let before = out.len();
    drop(kitty);
    let tail = String::from_utf8(out.bytes().get(before..).unwrap().to_vec()).unwrap();
    let (leave, message) = tail.split_at(LEAVE.len() + UNMARK.len());
    assert_eq!(leave.as_bytes(), [LEAVE, UNMARK].concat());
    assert!(message.contains("lost worker"), "{message:?}");
}

#[test]
fn a_panic_on_another_thread_after_the_terminal_was_put_back_goes_to_the_earlier_hook() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let kitty = Kitty::start(parts).unwrap();
    let standin = Standin::set("late worker");
    kitty.install_panic_hook(Stty::new());
    drop(kitty);
    assert!(thread::spawn(|| panic!("late worker")).join().is_err());
    assert!(standin.seen());
}

#[test]
fn a_panic_on_the_owning_thread_puts_the_terminal_back_then_goes_to_the_earlier_hook() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let kitty = Kitty::start(parts).unwrap();
    let standin = Standin::set("owner broke");
    let hook_stty = Stty::new();
    kitty.install_panic_hook(hook_stty.clone());
    let caught = panic::catch_unwind(AssertUnwindSafe(|| panic!("owner broke")));
    assert!(caught.is_err());
    assert!(standin.seen());
    assert_eq!(hook_stty.calls(), [SAVED]);
    let before = out.len();
    drop(kitty);
    assert_eq!(out.len(), before);
}
