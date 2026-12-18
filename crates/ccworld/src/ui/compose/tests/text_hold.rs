//! Tests that a frame whose text is the last frame's, drawn into the frame shown last, is what
//! a frame that writes all its text over the picture again is, and that it leaves the text
//! alone where the picture did not change.

use ccworld_term::Style;

use super::*;
use crate::world::snowfall::Snow;

/// A window below the size from which a scene notes what it writes, and one above it.
const SIZES: [(u16, u16); 2] = [(136, 40), (300, 100)];

/// A cell no compose gives.
const SENTINEL: Cell = Cell::Glyph {
    ch: '#',
    style: Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    },
};

/// Two composers with one history, each composing into the frame it showed last and drawing a
/// snow frame between ticks; the second writes all its text each time.
struct Lock {
    composer: [Composer; 2],
    shown: [Option<Frame>; 2],
    size: (u16, u16),
    t_ms: u64,
}

impl Lock {
    fn at(size: (u16, u16)) -> Lock {
        let held = Composer::new().creeping();
        let mut full = Composer::new().creeping();
        full.text_kept.full = true;
        Lock {
            composer: [held, full],
            shown: [None, None],
            size,
            t_ms: T0,
        }
    }

    /// Ticks of `v` from the start, until its ships lie in their slots.
    fn warm(&mut self, v: &FleetView) {
        self.t_ms = 0;
        for _ in 0..3 {
            self.tick(v, None);
        }
        self.t_ms = T0 - 200;
    }

    fn both(&mut self, what: impl Fn(&mut Composer)) {
        for composer in &mut self.composer {
            what(composer);
        }
    }

    /// One tick of `v` and the snow frame after it, which must come out alike.
    fn tick(&mut self, v: &FleetView, selected: Option<&str>) {
        self.compose(v, selected);
        self.assert_alike(&format!("tick {} at {:?}", self.t_ms, self.size));
        self.snow_frame();
    }

    /// The whole frame of one tick of `v`, composed into the frame shown last.
    fn compose(&mut self, v: &FleetView, selected: Option<&str>) {
        self.t_ms += 200;
        let input = ComposeInput {
            t_ms: self.t_ms,
            now_ms: NOW_MS + self.t_ms,
            ..input(v, selected)
        };
        let (cols, rows) = self.size;
        for i in 0..2 {
            let held = self.shown[i].take();
            let frame = self.composer[i].compose_snowed_into(&input, self.t_ms, cols, rows, held);
            self.shown[i] = Some(frame);
        }
    }

    /// The snow frame after the tick, which must come out alike.
    fn snow_frame(&mut self) {
        let at = self.t_ms + 100;
        let cells: Vec<_> = (0..2)
            .map(|i| {
                let frame = self.shown[i].as_mut().expect("a frame");
                self.composer[i].snow_frame(at, frame)
            })
            .collect();
        assert_eq!(cells[0], cells[1]);
        self.assert_alike(&format!("snow frame {at} at {:?}", self.size));
    }

    fn assert_alike(&self, at: &str) {
        let [a, b] = &self.shown;
        assert!(a == b, "{at}: the frames differ");
    }
}

/// Four ships and the keeper, none of whose labels counts a time.
fn busy() -> FleetView {
    let mut v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "ウェブ", Activity::Working),
        session("s3", "港の船", Activity::Working),
        session("s4", "docs", Activity::Working),
    ]);
    v.keeper = Some(session("k", "keeper", Activity::Working));
    v
}

#[test]
fn text_left_alone_where_the_picture_did_not_change_draws_what_all_of_it_written_does() {
    for size in SIZES {
        let mut lock = Lock::at(size);
        let v = busy();
        lock.warm(&v);
        for _ in 0..8 {
            lock.tick(&v, None);
        }
        // What the text shows changes, and the marker and the ice shade it.
        lock.tick(&v, Some("s1"));
        lock.tick(&v, Some("s2"));
        lock.both(|c| c.say_keeper(Some("pick a ship".to_owned())));
        lock.tick(&v, Some("s2"));
        lock.both(|c| c.select_lighthouse(true));
        lock.tick(&v, None);
        lock.tick(&v, None);
        lock.both(|c| c.select_lighthouse(false));
        for snow in [Snow::Off, Snow::Heavy] {
            lock.both(|c| c.set_snow(snow));
            lock.tick(&v, None);
            lock.tick(&v, None);
        }
        let quiet = view(vec![session("s1", "api", blocked(40))]);
        lock.tick(&quiet, None);
        lock.tick(&quiet, None);
    }
}

#[test]
fn text_over_a_picture_that_stayed_is_not_written_again() {
    for size in SIZES {
        let mut lock = Lock::at(size);
        let v = busy();
        lock.warm(&v);
        for _ in 0..8 {
            lock.tick(&v, None);
        }
        let text: Vec<_> = lock.composer[0].snowing.text().to_vec();
        let glyphs: Vec<_> = text.iter().filter(|t| !t.ch.is_control()).collect();
        assert!(glyphs.len() > 100, "{size:?}");
        for frame in lock.shown.iter_mut().flatten() {
            for t in &glyphs {
                frame.set(t.col, t.row, SENTINEL);
            }
        }
        lock.compose(&v, None);
        assert!(lock.composer[0].text_kept(), "{size:?}: the text is kept");
        let [held, full] = &lock.shown;
        let (held, full) = (
            held.as_ref().expect("a frame"),
            full.as_ref().expect("a frame"),
        );
        let mut left = 0;
        for t in &glyphs {
            let cell = held.get(t.col, t.row);
            assert_ne!(
                full.get(t.col, t.row),
                Some(SENTINEL),
                "{size:?}: written in full"
            );
            left += usize::from(cell == Some(SENTINEL));
            if cell != Some(SENTINEL) {
                assert_eq!(cell, full.get(t.col, t.row), "{size:?} {},{}", t.col, t.row);
            }
        }
        // Most of the picture under the text is the same from one tick to the next.
        assert!(
            left * 2 > glyphs.len(),
            "{size:?}: {left} of {} left",
            glyphs.len()
        );
    }
}
