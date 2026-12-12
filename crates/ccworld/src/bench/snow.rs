//! The snow axis of the matrix: which scenarios `--snow` takes, and what each snow costs by
//! itself, a scenario less its twin with the snow off (docs/decisions/0112).
//!
//! Must not know: how a scenario is measured.

use std::io::{self, Write};

use super::budget::{BYTES_PER_FRAME, CHANGED_CELLS, CHANGED_CELLS_SNOW, FRAME_MEAN};
use super::figure::Figure;
use super::scenario::{Fleet, Scenario, Sea};
use super::schedule::Schedule;
use super::sizes::SIZES;
use crate::world::snowfall::Snow;

/// Periods in a second: the budgets are per period, the snow's own cost is per second.
const PERIODS_A_SECOND: u64 = 5;

/// Every snow at each window of [`SIZES`] over open sea, frozen sea and the full fleet, at 5
/// and at 10 frames a second.
pub(super) fn scenarios() -> Vec<Scenario> {
    let harbours = [
        (Fleet::Basic, Sea::Open),
        (Fleet::Basic, Sea::Frozen),
        (Fleet::Full, Sea::Frozen),
    ];
    let mut all = Vec::new();
    for (cols, rows) in SIZES {
        for (fleet, sea) in harbours {
            for snow in Snow::ALL {
                for schedule in [Schedule::Fps5, Schedule::Fps10] {
                    all.push(Scenario {
                        cols,
                        rows,
                        fleet,
                        sea,
                        schedule,
                        snow,
                    });
                }
            }
        }
    }
    all
}

/// Judges the changed cells of a scenario with `snow` by the budget that snow has: the
/// harbour's own for none, the snow's for light and normal, none for the rest.
pub(super) fn judge(snow: Snow, figures: &mut [Figure]) {
    let budget = match snow {
        Snow::Off => Some(CHANGED_CELLS.key),
        Snow::Light | Snow::Normal => Some(CHANGED_CELLS_SNOW.key),
        Snow::Heavy | Snow::ExtraHeavy => None,
    };
    for figure in figures.iter_mut().filter(|f| f.key == CHANGED_CELLS.key) {
        figure.budget = budget;
    }
}

/// The name of the scenario `name` with the snow off; `None` for a scenario with the snow
/// off already. A name with no snow word in it is of normal snow.
fn off_twin(name: &str) -> Option<String> {
    let (head, fps) = name.rsplit_once('/')?;
    let (head, snow) = head.rsplit_once('/')?;
    if ["light", "heavy", "extra"].contains(&snow) {
        return Some(format!("{head}/off/{fps}"));
    }
    ["open", "half", "frozen"]
        .contains(&snow)
        .then(|| format!("{head}/{snow}/off/{fps}"))
}

/// `value` as a share of `allowance`, in whole percent, rounded up.
fn share(value: u64, allowance: u64) -> u64 {
    (value * 100).div_ceil(allowance)
}

/// Writes a line for each snow of `figures` whose twin with the snow off is there too: the
/// bytes, changed cells and work a second the snow adds, and each as a share of what the
/// budgets allow in a second. A twin that costs more counts as nothing added.
pub fn write_alone(figures: &[Figure], out: &mut dyn Write) -> io::Result<()> {
    let of = |scenario: &str, key: &str| {
        figures
            .iter()
            .find(|f| f.scenario == scenario && f.key == key)
            .map(|f| f.value)
    };
    for figure in figures.iter().filter(|f| f.key == "bytes_per_second") {
        let name = &figure.scenario;
        let Some(off) = off_twin(name) else {
            continue;
        };
        let alone = |key| Some(of(name, key)?.saturating_sub(of(&off, key)?));
        let (Some(bytes), Some(cells), Some(work)) = (
            alone("bytes_per_second"),
            alone("cells_per_second"),
            alone("work_us_per_second"),
        ) else {
            continue;
        };
        writeln!(
            out,
            "snow alone · {name} · bytes a second {bytes} ({}%) · changed cells a second {}.{:02}% ({}%) · work µs a second {work} ({}%)",
            share(bytes, BYTES_PER_FRAME.limit * PERIODS_A_SECOND),
            cells / 100,
            cells % 100,
            share(cells, CHANGED_CELLS.limit * PERIODS_A_SECOND),
            share(work, FRAME_MEAN.limit * PERIODS_A_SECOND),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
