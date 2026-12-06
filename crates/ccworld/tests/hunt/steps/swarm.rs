//! A case's swarm: which kinds of step are on, how heavy each is, and the themes its names,
//! window sizes and clock take. Turning kinds off finds bugs that need one kind to be absent.
//!
//! Must not know: how a step is drawn from the table or carried out.

use ccworld::world::rng::Rng;

use super::r#gen::{KINDS, Kind};
use super::pick;

/// What names a swarm gives its sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Names {
    /// The plain name of the slot mostly, any name now and then.
    Mixed,
    /// Only plain names.
    Plain,
    /// Names of wide characters.
    Cjk,
    /// Names with control characters, emoji sequences and nothing visible.
    Hostile,
}

/// What window sizes a swarm draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sizes {
    /// Small and large windows alike.
    Mixed,
    /// Always the size the run opens with.
    Fixed,
    /// Wide windows whose spare columns cannot be split evenly.
    Odd,
    /// Only the edges where the picture changes.
    Boundary,
    /// Windows of the fine picture's size.
    Fine,
}

/// How a swarm moves the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Clock {
    /// Jumps of a minute or less.
    Steady,
    /// Jumps of hours and days, back and forth.
    Jumpy,
}

/// One case's swarm: which kinds are on, how heavy, and its themes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    /// Whether each kind may be drawn; `Start` and `Wait` always are.
    pub(crate) on: [bool; KINDS],
    /// Each kind's weight is doubled this many times.
    pub(crate) scale: [u8; KINDS],
    /// What names sessions get.
    pub(crate) names: Names,
    /// What sizes windows get.
    pub(crate) sizes: Sizes,
    /// How the clock moves.
    pub(crate) clock: Clock,
    /// Whether the terminal enlarges text, which the fine picture needs.
    pub(crate) text_scale: bool,
}

impl Config {
    /// The swarm `r` stands for.
    pub(crate) fn draw(r: &mut Rng) -> Config {
        let mut on = [true; KINDS];
        let mut scale = [0; KINDS];
        for k in 0..KINDS {
            let always = k == Kind::Start as usize || k == Kind::Wait as usize;
            on[k] = always || r.below(2) == 0;
            scale[k] = u8::try_from(r.below(5)).unwrap_or(0);
        }
        let names = [
            Names::Mixed,
            Names::Mixed,
            Names::Plain,
            Names::Cjk,
            Names::Hostile,
        ][pick(r, 5)];
        let sizes = [
            Sizes::Mixed,
            Sizes::Fixed,
            Sizes::Odd,
            Sizes::Boundary,
            Sizes::Fine,
        ][pick(r, 5)];
        let clock = if r.below(2) == 0 {
            Clock::Steady
        } else {
            Clock::Jumpy
        };
        let text_scale = sizes == Sizes::Fine || r.below(3) == 0;
        Config {
            on,
            scale,
            names,
            sizes,
            clock,
            text_scale,
        }
    }

    /// How many kinds of step are off.
    pub(crate) fn kinds_off(&self) -> usize {
        self.on.iter().filter(|on| !**on).count()
    }

    /// The weight of a kind whose base weight is `base`, in this swarm.
    pub(crate) fn weight(&self, kind: Kind, base: u32) -> u32 {
        let k = kind as usize;
        if self.on[k] { base << self.scale[k] } else { 0 }
    }
}
