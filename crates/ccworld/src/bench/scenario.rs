//! The bench's matrix: one named scenario for each window size, fleet and sea state at a
//! frame rate, which of them a run takes, and what each measured (docs/decisions/0105).
//!
//! Must not know: terminal bytes beyond their count, or what a budget is.

use std::io::{self, Write};

use super::figure::{Figure, share_x100};
use super::full::full_fleet;
use super::schedule::{Cost, Schedule};
use super::sizes::SIZES;
use super::snow;
use super::{
    NOW_MS, Profile, STARTUP_FRAMES, count, frame_count, measure_at, split_startup, synthetic_fleet,
};
use crate::model::types::{FleetView, Usage, UsageWindow};
use crate::world::snowfall::Snow;

/// The windows `--all` adds: the largest with every flake, and the supported maximum.
const LARGE: [(u16, u16); 2] = [(680, 200), (4000, 1000)];

/// The ships a scenario paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fleet {
    /// No ships.
    Empty,
    /// The first ship of the basic fleet.
    One,
    /// The first four ships of the basic fleet.
    Four,
    /// The 12 ships of [`synthetic_fleet`].
    Basic,
    /// The `full` fleet, at the plan limit.
    Full,
}

impl Fleet {
    /// What a scenario's name calls it.
    fn word(self) -> &'static str {
        match self {
            Fleet::Empty => "empty",
            Fleet::One => "one",
            Fleet::Four => "four",
            Fleet::Basic => "basic",
            Fleet::Full => "full",
        }
    }
}

/// How much sea ice a scenario has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sea {
    /// No ice.
    Open,
    /// An ice share of 500.
    Half,
    /// Full ice.
    Frozen,
}

impl Sea {
    /// What a scenario's name calls it.
    fn word(self) -> &'static str {
        match self {
            Sea::Open => "open",
            Sea::Half => "half",
            Sea::Frozen => "frozen",
        }
    }

    /// The plan usage that gives this ice when the ice starts at 0% used.
    fn usage(self) -> Option<Usage> {
        let used_pct = match self {
            Sea::Open => return None,
            Sea::Half => 50,
            Sea::Frozen => 100,
        };
        Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct,
                resets_at_s: NOW_MS / 1000 + 3_600,
            }),
            seven_day: None,
        })
    }
}

/// One thing the bench paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenario {
    /// Window width in cells.
    pub cols: u16,
    /// Window height in cells.
    pub rows: u16,
    /// The ships.
    pub fleet: Fleet,
    /// The sea ice; always [`Sea::Frozen`] for the full fleet, whose plan limit freezes it.
    pub sea: Sea,
    /// How often frames are painted.
    pub schedule: Schedule,
    /// Which snow falls.
    pub snow: Snow,
}

impl Scenario {
    /// The scenario of `profile` in a window of `cols` x `rows` cells.
    pub fn of(profile: Profile, cols: u16, rows: u16, schedule: Schedule) -> Scenario {
        let (fleet, sea) = match profile {
            Profile::Basic => (Fleet::Basic, Sea::Open),
            Profile::Full => (Fleet::Full, Sea::Frozen),
        };
        Scenario {
            cols,
            rows,
            fleet,
            sea,
            schedule,
            snow: Snow::Today,
        }
    }

    /// `<cols>x<rows>/<fleet>/<sea>/<fps>fps`, with the snow before the rate when it is not
    /// today's.
    pub fn name(self) -> String {
        let snow = match self.snow {
            Snow::Today => String::new(),
            other => format!("{}/", other.word()),
        };
        format!(
            "{}x{}/{}/{}/{snow}{}fps",
            self.cols,
            self.rows,
            self.fleet.word(),
            self.sea.word(),
            self.schedule.fps()
        )
    }

    /// The fleet to paint. Until `arrived`, the full fleet's last ship has yet to sail in.
    pub fn view(self, arrived: bool) -> FleetView {
        if self.fleet == Fleet::Full {
            return full_fleet(NOW_MS, arrived);
        }
        let mut view = synthetic_fleet(NOW_MS);
        let ships = match self.fleet {
            Fleet::Empty => 0,
            Fleet::One => 1,
            Fleet::Four => 4,
            Fleet::Basic | Fleet::Full => view.ships.len(),
        };
        view.ships.truncate(ships);
        view.total = ships;
        view.usage = self.sea.usage();
        view
    }
}

/// Every window size the bench takes: those of [`SIZES`] and the two large ones.
pub fn windows() -> impl Iterator<Item = (u16, u16)> {
    SIZES.into_iter().chain(LARGE)
}

/// Which scenarios a run takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matrix {
    /// Every fleet and sea at the sizes of [`SIZES`].
    #[default]
    Standard,
    /// [`Matrix::Standard`] and the two large windows.
    All,
    /// The few that tests and CI run.
    Quick,
    /// Every snow over the harbours of the snow axis.
    Snow,
    /// One scenario, by name.
    One(Scenario),
}

impl Matrix {
    /// True when the run also takes the bench's other sections; a narrowed run does not.
    pub fn with_sections(self) -> bool {
        matches!(self, Matrix::Standard | Matrix::All)
    }

    /// The scenarios of the run, in the order printed. A single one keeps the rate of its
    /// name; the others are at `schedule`.
    pub fn scenarios(self, schedule: Schedule) -> Vec<Scenario> {
        match self {
            Matrix::Standard => every(&SIZES, schedule),
            Matrix::All => {
                let mut all = every(&SIZES, schedule);
                all.extend(every(&LARGE, schedule));
                all
            }
            Matrix::Quick => quick(schedule),
            Matrix::Snow => snow::scenarios(),
            Matrix::One(scenario) => vec![scenario],
        }
    }
}

/// Every fleet and sea at each window of `windows`.
fn every(windows: &[(u16, u16)], schedule: Schedule) -> Vec<Scenario> {
    let mut all = Vec::new();
    for &(cols, rows) in windows {
        for fleet in [Fleet::Empty, Fleet::One, Fleet::Four, Fleet::Basic] {
            for sea in [Sea::Open, Sea::Half, Sea::Frozen] {
                all.push(Scenario {
                    cols,
                    rows,
                    fleet,
                    sea,
                    schedule,
                    snow: Snow::Today,
                });
            }
        }
        all.push(Scenario::of(Profile::Full, cols, rows, schedule));
    }
    all
}

/// The scenarios of [`Matrix::Quick`].
fn quick(schedule: Schedule) -> Vec<Scenario> {
    let basic = |cols, rows| Scenario::of(Profile::Basic, cols, rows, schedule);
    let full = |cols, rows| Scenario::of(Profile::Full, cols, rows, schedule);
    let frozen = Scenario {
        sea: Sea::Frozen,
        ..basic(136, 40)
    };
    let drifting = |of: Scenario| Scenario {
        schedule: Schedule::Fps10,
        snow: Snow::Medium,
        ..of
    };
    vec![
        basic(136, 40),
        frozen,
        full(136, 40),
        basic(272, 80),
        full(272, 80),
        drifting(basic(136, 40)),
        drifting(frozen),
    ]
}

/// The scenario called `name`; the error lists the names.
pub fn find(name: &str) -> Result<Scenario, String> {
    let all = |schedule| Matrix::All.scenarios(schedule);
    let known = all(Schedule::Fps5).into_iter().chain(all(Schedule::Fps10));
    let mut snowed = known.flat_map(|s| Snow::ALL.map(|snow| Scenario { snow, ..s }));
    snowed.find(|s| s.name() == name).ok_or_else(|| {
        let names: Vec<String> = all(Schedule::Fps5).iter().map(|s| s.name()).collect();
        format!(
            "unknown scenario '{name}'; the scenarios, each also at 10fps, are: {}; and any of them \
             with off, light, medium, heavy or extra before the rate",
            names.join(" ")
        )
    })
}

/// Measures `scenario` for `frames` recorded ticks after the start-up ones, writes its line
/// and returns its figures, all under its name.
pub fn run(scenario: Scenario, frames: u32, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    let all = measure_at(STARTUP_FRAMES + frames, scenario);
    let (_, recorded) = split_startup(&all, scenario.schedule);
    let cost = Cost::of(scenario.schedule, recorded);
    let name = scenario.name();
    let window = u64::from(scenario.cols) * u64::from(scenario.rows);
    let share = share_x100(cost.cells, cost.periods, window);
    writeln!(
        out,
        "scenario {name} · bytes {}/{}/{} · changed cells {}.{:02}% · work µs {} · frame µs p99 {} · bytes a second {}",
        cost.period_bytes.mean,
        cost.period_bytes.p95,
        cost.period_bytes.max,
        share / 100,
        share % 100,
        cost.period_us.mean,
        cost.frame_p99_us,
        cost.second_bytes,
    )?;
    let mut figures = vec![frame_count(&name, count(recorded))];
    figures.extend(cost.figures(&name, window));
    snow::judge(scenario.snow, &mut figures);
    Ok(figures)
}

#[cfg(test)]
mod tests;
