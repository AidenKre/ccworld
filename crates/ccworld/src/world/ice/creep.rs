//! How the ice comes in when the program opens: it grows from nothing to the share the usage
//! asked for when it first showed, in the same ten steps and four seconds a thaw takes to melt
//! it, then follows the share as it always did.
//!
//! Must not know: where the share comes from, the scene or the screen. It is a function of the
//! share asked for and the clock it is handed, whole numbers only.

#[cfg(test)]
mod tests;

use super::{THAW_MS, THAW_STEP_MS};

/// How long the ice takes to grow from nothing to the share asked for, in milliseconds,
/// whatever that share is: as long as a thaw.
pub const GROW_MS: u64 = THAW_MS;
/// How often the growth moves on, in milliseconds: the steps of a thaw, run the other way. Each
/// step rebuilds the ice layer, which costs most of the frame time of a big window.
pub const GROW_STEP_MS: u64 = THAW_STEP_MS;
/// Steps of a growth.
const GROW_STEPS: u64 = GROW_MS / GROW_STEP_MS;
/// How long after the clock began the first ice may still grow in, in milliseconds. A usage
/// reading that comes later than start-up is news, not an opening, and its ice snaps in.
const OPENING_MS: u64 = 10_000;

/// Where the growth of the ice has got to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Creep {
    /// No growth: the share asked for is the share shown, as in a test or a tool.
    #[default]
    Off,
    /// Growth is to play once, when the ice first appears in the opening.
    Waiting,
    /// Growing towards `to` since `from` on the clock, in milliseconds.
    Growing {
        /// When the first ice showed.
        from: u64,
        /// The largest share asked for since, which the growth reaches in `GROW_MS`.
        to: u16,
    },
    /// Played, or past its chance: the share asked for is the share shown for good.
    Done,
}

impl Creep {
    /// The share to show at `t_ms` on the clock when the share asked for is `asked`. While
    /// growing it is `asked`, held back to a ramp that rises in steps of `GROW_STEP_MS` from
    /// nothing to the largest share asked for since the growth began, so it never exceeds
    /// `asked` and a share asked for later is reached by the end and not in a jump after it.
    /// Once the ramp is full the growth is over and it is `asked` from then on.
    pub fn share(&mut self, asked: u16, t_ms: u64) -> u16 {
        if *self == Creep::Waiting {
            *self = match asked {
                _ if t_ms > OPENING_MS => Creep::Done,
                0 => Creep::Waiting,
                to => Creep::Growing { from: t_ms, to },
            };
        }
        let Creep::Growing { from, to } = *self else {
            return asked;
        };
        let to = to.max(asked);
        *self = Creep::Growing { from, to };
        let step = t_ms.saturating_sub(from) / GROW_STEP_MS;
        if step >= GROW_STEPS {
            *self = Creep::Done;
            return asked;
        }
        let ramp = u64::from(to) * step / GROW_STEPS;
        asked.min(u16::try_from(ramp).unwrap_or(to))
    }
}
