//! Every registry entry's frames, rendered once for the whole test process. Rendering them
//! costs more than anything else the gallery's tests do, and three of those tests need them
//! all.
//!
//! Must not know: what any test checks about the frames.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Entry, RgbFrame, registry};

/// The registry's entry names with their frames, in registry order, once rendered.
static RENDERED: OnceLock<Vec<(&'static str, Vec<RgbFrame>)>> = OnceLock::new();

/// Renders every registry entry.
fn render_all() -> Vec<(&'static str, Vec<RgbFrame>)> {
    render_entries(&registry())
}

/// Each of `entries` paired with the frames its own render gives, in the order given.
fn render_entries(entries: &[Entry]) -> Vec<(&'static str, Vec<RgbFrame>)> {
    let frames = render_each(entries.len(), |at| {
        entries.get(at).map_or_else(Vec::new, |e| (e.frames)())
    });
    entries.iter().map(|e| e.name).zip(frames).collect()
}

/// The frames `render` gives for each index below `count`, in index order, rendered on up to
/// four threads that each take the next index not yet taken. A panic in `render` is raised
/// again here, so no index is ever paired with another index's frames.
fn render_each(count: usize, render: impl Fn(usize) -> Vec<RgbFrame> + Sync) -> Vec<Vec<RgbFrame>> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let done: Vec<(usize, Vec<RgbFrame>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        if at >= count {
                            break mine;
                        }
                        mine.push((at, render(at)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .collect()
    });
    let mut slots: Vec<Vec<RgbFrame>> = (0..count).map(|_| Vec::new()).collect();
    for (at, frames) in done {
        if let Some(slot) = slots.get_mut(at) {
            *slot = frames;
        }
    }
    slots
}

/// The frames of the registry entry called `name`, rendered by the first caller and shared
/// after that. Empty for a name the registry does not hold.
pub(super) fn frames_of(name: &str) -> &'static [RgbFrame] {
    // Asked first, because under nextest each test is a process that would otherwise draw every
    // entry only to find the name is none of them.
    if !registry().iter().any(|e| e.name == name) {
        return &[];
    }
    RENDERED
        .get_or_init(render_all)
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(&[], |(_, frames)| frames.as_slice())
}

#[cfg(test)]
mod tests {
    use super::{RgbFrame, frames_of, registry, render_each, render_entries};

    #[test]
    fn every_entry_has_the_frames_its_own_render_gives() {
        // The cheapest entries: the point is that the pairing of name and frames is right.
        let cheap = [
            "test-pattern",
            "ship-rigs",
            "ship-gunports",
            "compaction-sweep",
        ];
        let chosen: Vec<_> = registry()
            .into_iter()
            .filter(|e| cheap.contains(&e.name))
            .collect();
        assert_eq!(chosen.len(), cheap.len());
        let paired = render_entries(&chosen);
        assert_eq!(paired.len(), chosen.len());
        for (e, (name, frames)) in chosen.iter().zip(&paired) {
            let own = (e.frames)();
            assert!(!own.is_empty(), "{}", e.name);
            assert_eq!(*name, e.name);
            assert_eq!(frames, &own, "{}", e.name);
        }
    }

    #[test]
    fn a_name_the_registry_does_not_hold_has_no_frames() {
        assert_eq!(frames_of("no-such-entry"), []);
    }

    /// A frame whose width says which index made it.
    fn marked(at: usize) -> Vec<RgbFrame> {
        let width = u16::try_from(at).unwrap_or(0);
        vec![RgbFrame {
            width,
            height: 1,
            px: Vec::new(),
        }]
    }

    #[test]
    fn each_index_gets_its_own_frames() {
        let out = render_each(11, marked);
        assert_eq!(out.len(), 11);
        for (at, frames) in out.iter().enumerate() {
            assert_eq!(frames, &marked(at), "index {at}");
        }
    }

    #[test]
    fn a_panic_in_one_render_is_raised_with_its_message() {
        let caught = std::panic::catch_unwind(|| {
            render_each(11, |at| {
                assert_ne!(at, 7, "entry seven cannot render");
                marked(at)
            })
        });
        let payload = caught.err().map(|p| {
            p.downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_string()))
                .unwrap_or_default()
        });
        assert!(
            payload.is_some_and(|m| m.contains("entry seven cannot render")),
            "the panic was swallowed or changed"
        );
    }
}
