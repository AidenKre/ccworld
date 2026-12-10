//! Every registry entry's frames, rendered once for the whole test process. Rendering them
//! costs more than anything else the gallery's tests do, and three of those tests need them
//! all.
//!
//! Must not know: what any test checks about the frames.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{RgbFrame, registry};

/// The registry's entry names with their frames, in registry order, once rendered.
static RENDERED: OnceLock<Vec<(&'static str, Vec<RgbFrame>)>> = OnceLock::new();

/// Renders every entry on up to four threads, each taking the next entry not yet taken.
fn render_all() -> Vec<(&'static str, Vec<RgbFrame>)> {
    let entries = registry();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut done: Vec<(usize, Vec<RgbFrame>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(e) = entries.get(at) else {
                            break mine;
                        };
                        mine.push((at, (e.frames)()));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter()
        .zip(&entries)
        .map(|((_, frames), e)| (e.name, frames))
        .collect()
}

/// The frames of the registry entry called `name`, rendered by the first caller and shared
/// after that. Empty for a name the registry does not hold.
pub(super) fn frames_of(name: &str) -> &'static [RgbFrame] {
    RENDERED
        .get_or_init(render_all)
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(&[], |(_, frames)| frames.as_slice())
}

#[cfg(test)]
mod tests {
    use super::{frames_of, registry};

    #[test]
    fn every_entry_has_the_frames_its_own_render_gives() {
        // The cheapest entries: the point is that the pairing of name and frames is right.
        let cheap = [
            "test-pattern",
            "ship-rigs",
            "ship-gunports",
            "compaction-sweep",
        ];
        for e in registry().iter().filter(|e| cheap.contains(&e.name)) {
            let own = (e.frames)();
            assert!(!own.is_empty(), "{}", e.name);
            assert_eq!(frames_of(e.name), own.as_slice(), "{}", e.name);
        }
    }

    #[test]
    fn a_name_the_registry_does_not_hold_has_no_frames() {
        assert_eq!(frames_of("no-such-entry"), []);
    }
}
