//! The drifting snow: far, middle and near flakes that fall slowly, are pushed about by
//! eddies and big gusts, and, but for the near ones, fade out where they meet the sea. Where
//! a flake is depends on the picture, the level and the time alone; what is kept between
//! frames only saves working the same wind out again (docs/decisions/0112).
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::backdrop::FULL_DENSITY_PIXELS;
use super::canvas::Canvas;
use super::geo::View;
use track::{Marks, Seen};
use wind::{BigGusts, ONE, Wind, draw, milli, times};

mod repaint;
mod track;
mod wind;

#[cfg(test)]
mod tests;

/// Milliseconds a picture of the drifting snow holds: it changes 10 times a second.
pub const FRAME_MS: u64 = 100;
/// Rows kept clear of flakes at the top.
const TOP: i32 = 4;
/// The clock wraps here, about 34 years, so that no instant overflows the fall.
const WRAP_MS: u64 = 1 << 40;
/// Frames either side of the one shown whose offsets are read: a flake stands at the middle
/// of the five, so a lean that would last a moment and go back never shows.
const SPREAD: i64 = 2;
/// Of those five.
const WINDOW: usize = 5;

/// Which snow the harbour has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Snow {
    /// No snow.
    Off,
    /// A third of [`Snow::Normal`].
    Light,
    /// The drifting snow; what a harbour has unless it is told otherwise.
    #[default]
    Normal,
    /// Twice [`Snow::Normal`].
    Heavy,
    /// The most there is.
    ExtraHeavy,
}

impl Snow {
    /// Every snow, from the least.
    pub const ALL: [Snow; 5] = [
        Snow::Off,
        Snow::Light,
        Snow::Normal,
        Snow::Heavy,
        Snow::ExtraHeavy,
    ];

    /// What the bench, the gallery and the settings file call it.
    pub fn word(self) -> &'static str {
        match self {
            Snow::Off => "off",
            Snow::Light => "light",
            Snow::Normal => "normal",
            Snow::Heavy => "heavy",
            Snow::ExtraHeavy => "extra",
        }
    }

    /// The snow called `word`, if any.
    pub fn from_word(word: &str) -> Option<Snow> {
        Snow::ALL.into_iter().find(|s| s.word() == word)
    }

    /// Whether the snow has a layer that moves every 100 ms and so wants a frame between
    /// two ticks: normal, heavy and extra heavy. Off and light move with the ticks, 200 ms
    /// apart (docs/decisions/0123).
    pub fn is_fast(self) -> bool {
        matches!(self, Snow::Normal | Snow::Heavy | Snow::ExtraHeavy)
    }

    /// Flakes in a picture of 272 x 160 pixels and the most in any picture; both 0 for no
    /// snow. Measured with `ccworld bench --snow` (docs/decisions/0112):
    /// the first number of normal is what keeps the busiest harbour at 136 x 40 within 15%
    /// changed cells, and the second keeps its output within half the byte budget at every
    /// larger window of the matrix. Extra heavy's keep the output within the budget itself at
    /// 204 x 60 and at 680 x 200.
    fn flakes(self) -> (u64, u64) {
        match self {
            Snow::Off => (0, 0),
            Snow::Light => (485, 1100),
            Snow::Normal => (1400, 3300),
            Snow::Heavy => (2910, 6600),
            Snow::ExtraHeavy => (4000, 7800),
        }
    }

    /// The flakes of a picture of `view`: in proportion to its area up to the swell's
    /// full-density area, and never more than the level's most.
    pub fn count(self, view: &View) -> u64 {
        let (per_k2, most) = self.flakes();
        let area = u64::try_from(view.w).unwrap_or(0) * u64::try_from(view.h).unwrap_or(0);
        (per_k2 * area.min(FULL_DENSITY_PIXELS) / (272 * 160)).min(most)
    }
}

/// What one depth has in common.
struct Depth {
    /// Share of flakes below the end of this depth.
    upto: i64,
    /// Slowest fall and how much quicker the nearest of the depth falls, pixels a second.
    fall: (i64, i64),
    /// Faintest strength and how much stronger the nearest of the depth is (256 opaque).
    alpha: (i64, i64),
    /// Flake colour.
    colour: Rgb,
    /// Share of the wind's push its furthest flake takes, and how much more its nearest.
    carry: (i64, i64),
    /// Two pixels tall, and never landing.
    tall: bool,
}

/// Far, middle, near.
const DEPTHS: [Depth; 3] = [
    // A cool blue haze, pushed least.
    Depth {
        upto: milli(700),
        fall: (milli(550), milli(250)),
        alpha: (100, 55),
        colour: Rgb::new(186, 204, 238),
        carry: (milli(340), milli(180)),
        tall: false,
    },
    // Pale, nearly white.
    Depth {
        upto: milli(940),
        fall: (milli(1100), milli(300)),
        alpha: (180, 40),
        colour: Rgb::new(226, 234, 250),
        carry: (milli(620), milli(160)),
        tall: false,
    },
    // Few, clear white, opaque so they are never a grey block.
    Depth {
        upto: ONE,
        fall: (milli(1850), milli(450)),
        alpha: (256, 0),
        colour: Rgb::new(248, 250, 255),
        carry: (milli(900), milli(100)),
        tall: true,
    },
];

/// The wind a flake may take per pixel of its fall before it shifts across between rows too:
/// the gusts' strength times how fast their front moves a near flake.
const HURRY: i64 = milli(3120);
/// Instants a row at most at which a flake may shift across.
const MOST_INSTANTS: i64 = 3;
/// Where the furthest flakes land, as a share of the sea from the horizon down; those at the
/// near end of the middle depth land at the bottom.
const LAND_FIRST: i64 = milli(300);
/// Rows over which a flake fades before it lands.
const LAND_FADE: i64 = 7;
/// The golden ratio's fraction in 32 bits: flakes are dealt to columns along it, so there are
/// no lasting clumps or bare bands.
const GOLDEN: u32 = 0x9E37_79B9;
/// Columns each depth's deal is shifted by, 0.37 of the width, in 32 bits.
const DEPTH_SHIFT: u32 = 1_589_137_899;

/// One flake: what never changes about it, and what was last worked out.
#[derive(Clone, Copy, Debug)]
struct Flake {
    /// Its own column.
    x0: i32,
    /// The row it was at at time 0, below the top rows, in fixed point.
    y0: i32,
    /// Rows a second, in fixed point.
    fall: i32,
    /// Share of the wind it takes, in fixed point.
    carry: i32,
    /// The picture row it lands at, in fixed point; past the bottom for a near flake.
    land: i32,
    /// Strength before it lands.
    alpha: u16,
    /// Instants a row at which it may shift across.
    instants: u8,
    /// Its depth, an index into [`DEPTHS`].
    depth: u8,
    /// The frame `offsets` are around.
    frame: i64,
    /// Columns off its own in the frames around `frame`, by frame number modulo 5.
    offsets: [i8; WINDOW],
    /// The instant the middle one of `leans` is of.
    step: i64,
    /// The eddies' hold at the instants `step - 1`, `step` and `step + 1`.
    leans: [i32; 3],
    /// What the last logged paint drew of it.
    seen: Seen,
}

impl Flake {
    /// Pixels tall it is drawn.
    fn rows(&self) -> i32 {
        if DEPTHS[usize::from(self.depth)].tall {
            2
        } else {
            1
        }
    }
}

/// A frame number no flake has been worked out for.
const NEVER: i64 = i64::MIN / 2;

/// Where a flake is in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// Column.
    pub x: i32,
    /// Row; the flake covers the one below too when `tall`.
    pub y: i32,
    /// Colour.
    pub colour: Rgb,
    /// Strength, 256 opaque.
    pub alpha: u16,
    /// Two pixels tall.
    pub tall: bool,
}

/// The drifting snow of one picture at one level.
#[derive(Debug)]
pub struct Snowfall {
    /// Picture width in pixels.
    w: i64,
    /// Rows the flakes fall through, below the top ones.
    rows: i64,
    /// Picture width and height in pixels.
    size: (i32, i32),
    /// The flakes, far ones first, so that nearer ones are painted over them.
    flakes: Vec<Flake>,
    /// The eddies.
    wind: Wind,
    /// Whether every flake's `seen` is what the last logged paint left on a canvas. Never for a
    /// picture whose places do not fit in a `Seen`.
    known: bool,
    /// Whether a place in this picture fits in a `Seen`.
    fits: bool,
    /// The pixels the last repaint marked, kept so the next one reuses its memory.
    marks: Marks,
}

impl Snowfall {
    /// The snow of `view` at `level`; nothing falls for a level that does not drift.
    pub fn new(view: &View, level: Snow) -> Snowfall {
        let w = i64::from(view.w.max(1));
        let rows = i64::from((view.bottom - TOP).max(1));
        let count = level.count(view);
        let mut flakes = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
        let mut from = 0;
        for (di, depth) in (0u8..).zip(&DEPTHS) {
            for i in 0..count {
                let d = draw(i, 3);
                if d >= from && d < depth.upto {
                    let z = (d - from) * ONE / (depth.upto - from);
                    flakes.push(flake(view, (w, rows), (i, di), (d, z)));
                }
            }
            from = depth.upto;
        }
        Snowfall {
            w,
            rows,
            size: (view.w, view.h),
            flakes,
            wind: Wind::new(w, rows),
            known: false,
            fits: w < i64::from(u16::MAX) && rows < i64::from(u16::MAX) - i64::from(TOP) - 1,
            marks: Marks::default(),
        }
    }

    /// Paints the snow at `t_ms` onto `canvas`.
    pub fn paint(&mut self, canvas: &mut Canvas, t_ms: u64) {
        self.known = false;
        self.each(t_ms, |f| {
            canvas.blend(f.x, f.y, f.colour, f.alpha);
            if f.tall {
                canvas.blend(f.x, f.y + 1, f.colour, f.alpha);
            }
        });
    }

    /// Paints the snow at `t_ms` onto `canvas` as [`Snowfall::paint`] does, and appends to
    /// `undo` each pixel it blends as (x, y, colour before), in order: writing them back in
    /// reverse takes the snow off again.
    pub fn paint_logged(
        &mut self,
        canvas: &mut Canvas,
        t_ms: u64,
        undo: &mut Vec<(i32, i32, Rgb)>,
    ) {
        self.lay::<false>(canvas, t_ms, undo);
    }

    /// The logged paint of the whole snow: notes in each flake where it is drawn.
    fn lay<const SPARSE: bool>(
        &mut self,
        canvas: &mut Canvas,
        t_ms: u64,
        undo: &mut Vec<(i32, i32, Rgb)>,
    ) {
        let known = self.known;
        self.walk(t_ms, |flake, drawn| {
            let now = Seen::of(drawn);
            if SPARSE && (!known || now != flake.seen) {
                let rows = flake.rows();
                for (col, row) in flake.seen.pixels(rows).chain(now.pixels(rows)) {
                    canvas.mark_changed(col, row);
                }
            }
            flake.seen = now;
            let Some(f) = drawn else {
                return;
            };
            let rows = if f.tall { 2 } else { 1 };
            for y in f.y..f.y + rows {
                if let Some(was) = canvas.get(f.x, y) {
                    undo.push((f.x, y, was));
                    if SPARSE {
                        canvas.blend_untracked(f.x, y, f.colour, f.alpha);
                    } else {
                        canvas.blend(f.x, y, f.colour, f.alpha);
                    }
                }
            }
        });
        self.known = self.fits;
    }

    /// Hands `see` every flake in the air at `t_ms`, far ones first.
    pub fn each(&mut self, t_ms: u64, mut see: impl FnMut(Drawn)) {
        self.walk(t_ms, |_, drawn| {
            if let Some(drawn) = drawn {
                see(drawn);
            }
        });
    }

    /// Hands `see` every flake, far ones first, with where it is drawn at `t_ms`: `None` for
    /// one that has landed and faded.
    fn walk(&mut self, t_ms: u64, mut see: impl FnMut(&mut Flake, Option<Drawn>)) {
        let frame = i64::try_from(t_ms % WRAP_MS / FRAME_MS).unwrap_or(0);
        let mut big = [BigGusts::default(); WINDOW];
        for at in frame - SPREAD..=frame + SPREAD {
            big[slot(at)] = BigGusts::at(self.w, self.rows, at * FRAME_MS.cast_signed());
        }
        let Snowfall {
            w,
            rows,
            flakes,
            wind,
            ..
        } = self;
        for f in flakes {
            let row = rows_fallen(f, frame).div_euclid(i64::from(f.instants));
            let y = TOP + i32::try_from(row.rem_euclid(*rows)).unwrap_or(0);
            let depth = &DEPTHS[usize::from(f.depth)];
            let mut alpha = i64::from(f.alpha);
            if !depth.tall {
                let left = i64::from(f.land) - i64::from(y) * ONE;
                if left <= 0 {
                    see(f, None);
                    continue;
                }
                alpha = (alpha * left / (LAND_FADE * ONE)).min(alpha);
            }
            for at in frame - SPREAD..=frame + SPREAD {
                if (at - f.frame).abs() > SPREAD {
                    f.offsets[slot(at)] = offset(f, wind, *rows, at, &big[slot(at)]);
                }
            }
            f.frame = frame;
            let mut near = f.offsets;
            near.sort_unstable();
            let x = (i64::from(f.x0) + i64::from(near[WINDOW / 2])).rem_euclid(*w);
            let drawn = Drawn {
                x: i32::try_from(x).unwrap_or(0),
                y,
                colour: depth.colour,
                alpha: u16::try_from(alpha).unwrap_or(0),
                tall: depth.tall,
            };
            see(f, Some(drawn));
        }
    }
}

/// Flake `i` of depth `di`, drawn at depth `d` and `z` of the way to that depth's near end:
/// the nearer flake is the quicker, the brighter and the more pushed, so depth is a slope and
/// not three flat sheets.
fn flake(view: &View, (w, rows): (i64, i64), (i, di): (u64, u8), (d, z): (i64, i64)) -> Flake {
    let depth = &DEPTHS[usize::from(di)];
    let fall = depth.fall.0 + times(depth.fall.1, z);
    let carry = depth.carry.0 + times(depth.carry.1, z);
    // The count of instants is the push over the fall, rounded up.
    let instants = (times(carry, HURRY) * ONE / fall + ONE - 1) / ONE;
    let low = u32::try_from(i & u64::from(u32::MAX)).unwrap_or(0);
    let deal = low
        .wrapping_mul(GOLDEN)
        .wrapping_add(DEPTH_SHIFT.wrapping_mul(u32::from(di)));
    let sea = i64::from(view.bottom - view.hz);
    let reach = LAND_FIRST + (ONE - LAND_FIRST) * d / DEPTHS[1].upto;
    let land = if depth.tall {
        i64::from(view.bottom) * ONE
    } else {
        i64::from(view.hz) * ONE + sea * reach
    };
    let narrow = |v: i64| i32::try_from(v).unwrap_or(0);
    Flake {
        x0: narrow(i64::try_from((u64::from(deal) * w.unsigned_abs()) >> 32).unwrap_or(0)),
        y0: narrow(draw(i, 2) * rows),
        fall: narrow(fall),
        carry: narrow(carry),
        land: narrow(land),
        alpha: u16::try_from(depth.alpha.0 + times(depth.alpha.1 * ONE, z) / ONE).unwrap_or(0),
        instants: u8::try_from(instants.clamp(1, MOST_INSTANTS)).unwrap_or(1),
        depth: di,
        frame: NEVER,
        offsets: [0; WINDOW],
        step: NEVER,
        leans: [0; 3],
        seen: Seen::default(),
    }
}

/// Where frame `at` is kept.
fn slot(at: i64) -> usize {
    usize::try_from(at.rem_euclid(2 * SPREAD + 1)).unwrap_or(0)
}

/// Rows `f` is below its start at frame `at`, in fixed point.
fn height(f: &Flake, at: i64) -> i64 {
    i64::from(f.y0) + i64::from(f.fall) * at * FRAME_MS.cast_signed() / 1000
}

/// The instant of its fall `f` is at in frame `at`: `instants` of them to a row.
fn rows_fallen(f: &Flake, at: i64) -> i64 {
    (height(f, at) * i64::from(f.instants)) >> 16
}

/// The eddies' hold on `f` at the instant `step` of its fall, read where and when it was
/// there.
fn lean(f: &Flake, wind: &mut Wind, rows: i64, step: i64) -> i32 {
    let reached = step * ONE / i64::from(f.instants);
    let t_ms = (reached - i64::from(f.y0)) * 1000 / i64::from(f.fall);
    let y = reached.rem_euclid(rows * ONE);
    let held = wind.held(i64::from(f.x0) * ONE, y, t_ms);
    i32::try_from(times(i64::from(f.carry), held)).unwrap_or(0)
}

/// Columns `f` is off its own in frame `at`. The eddies' lean is the middle one of those at
/// its last, this and next instant, and it is rounded with the big gust's, so that the two
/// never tick in one frame and make a two-pixel step.
fn offset(f: &mut Flake, wind: &mut Wind, rows: i64, at: i64, big: &BigGusts) -> i8 {
    let step = rows_fallen(f, at);
    if step != f.step {
        f.leans = if step == f.step + 1 {
            [f.leans[1], f.leans[2], lean(f, wind, rows, step + 1)]
        } else {
            [-1, 0, 1].map(|d| lean(f, wind, rows, step + d))
        };
        f.step = step;
    }
    let [a, b, c] = f.leans;
    let eddy = i64::from(a.max(b).min(a.min(b).max(c)));
    // The height wraps exactly when the drawn flake does.
    let wraps = step.div_euclid(i64::from(f.instants)).div_euclid(rows);
    let high = height(f, at) - wraps * rows * ONE;
    let held = eddy + times(i64::from(f.carry), big.held(i64::from(f.x0) * ONE, high));
    let columns = (held.abs() + ONE / 2) / ONE * held.signum();
    i8::try_from(columns.clamp(-127, 127)).unwrap_or(0)
}
