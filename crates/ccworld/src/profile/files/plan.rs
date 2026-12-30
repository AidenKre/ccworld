//! Which lines of a run file thinning keeps.
//!
//! Plain samples go first, every second one from the oldest, pass after pass, then old
//! summaries the same way, since only the last one is read. A sample that carries a CPU or
//! footprint reading goes only when neither is left to take, and then by time rather than by count: at most one of each sort is kept in each stretch of a width that
//! doubles until the file fits, the oldest stretches first. So readings stay about evenly
//! spread from the first hour of a run to its last, where dropping every second one again and
//! again would leave the old hours with none.
//!
//! Must not know: files, or what a line says beyond its kind, its time and whether it carries
//! a reading.

/// The newest lines thinning leaves alone while there are older ones to take; in a short file
/// a quarter of its lines.
pub(super) const RECENT_LINES: usize = 300;
/// What a sample line begins with.
pub(super) const SAMPLE: &str = r#"{"kind":"sample""#;
/// What a summary line begins with.
const SUMMARY: &str = r#"{"kind":"summary""#;
/// What comes before a line's time in milliseconds.
const TIME: &str = r#""t_ms":"#;
/// The member of a sample that read the process's CPU time.
const CPU: &str = r#""cpu_us":"#;
/// The member of a sample that read the footprint.
const FOOTPRINT: &str = r#""footprint":"#;
/// The narrowest stretch, in seconds, that readings are spaced out to.
const FIRST_WIDTH_S: u32 = 2;

/// What thinning knows of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A sample with no reading of the process.
    Sample,
    /// A sample with a CPU reading, with or without a footprint.
    Cpu,
    /// A sample with a footprint reading and no CPU reading.
    Footprint,
    /// A summary.
    Summary,
    /// Anything else, the first line included.
    Other,
}

/// One line as thinning sees it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Meta {
    /// What it is.
    kind: Kind,
    /// Bytes, newline not counted.
    pub(super) len: u32,
    /// Seconds since the run began; 0 for a line that does not say.
    t_s: u32,
}

impl Meta {
    /// What `line`, without its newline, is.
    pub(super) fn of(line: &[u8]) -> Meta {
        let text = String::from_utf8_lossy(line);
        let kind = if text.starts_with(SUMMARY) {
            Kind::Summary
        } else if !text.starts_with(SAMPLE) {
            Kind::Other
        } else if text.contains(CPU) {
            Kind::Cpu
        } else if text.contains(FOOTPRINT) {
            Kind::Footprint
        } else {
            Kind::Sample
        };
        let t_ms: u64 = text
            .split_once(TIME)
            .and_then(|(_, rest)| {
                let end = rest.find(|c: char| !c.is_ascii_digit());
                rest.get(..end.unwrap_or(rest.len()))?.parse().ok()
            })
            .unwrap_or(0);
        Meta {
            kind,
            len: u32::try_from(line.len()).unwrap_or(u32::MAX),
            t_s: u32::try_from(t_ms / 1000).unwrap_or(u32::MAX),
        }
    }

    /// The bytes the line takes in the file.
    fn bytes(self) -> usize {
        self.len as usize + 1
    }
}

/// The lines being chosen from and what is kept of them so far.
struct Choice<'a> {
    /// Every line of the file.
    lines: &'a [Meta],
    /// Whether each is kept.
    keep: Vec<bool>,
    /// Bytes of the lines kept.
    size: usize,
    /// The last summary, which stays.
    last_summary: Option<usize>,
    /// Where the newest lines begin, which go last.
    recent_from: usize,
}

impl Choice<'_> {
    /// Drops line `i`.
    fn drop(&mut self, i: usize) {
        self.keep[i] = false;
        self.size -= self.lines[i].bytes();
    }

    /// Drops every second old line of `kind`, the oldest first, again and again until what is
    /// kept is at most `target` or none is left.
    fn halve(&mut self, kind: Kind, target: usize) {
        while self.size > target {
            let eligible: Vec<usize> = (1..self.recent_from)
                .filter(|&i| self.keep[i] && Some(i) != self.last_summary)
                .filter(|&i| self.lines[i].kind == kind)
                .collect();
            if eligible.is_empty() {
                return;
            }
            let step = if eligible.len() == 1 { 1 } else { 2 };
            for i in eligible.into_iter().step_by(step) {
                self.drop(i);
            }
        }
    }

    /// Spaces the old readings out in time until what is kept is at most `target`, or one of
    /// each sort is left.
    fn space_out(&mut self, target: usize) {
        let newest = self.lines.iter().map(|l| l.t_s).max().unwrap_or(0);
        let mut width = FIRST_WIDTH_S;
        while self.size > target {
            // The stretch of the last CPU reading and of the last footprint reading kept.
            let mut last = [None, None];
            for i in 1..self.recent_from {
                let sort = match self.lines[i].kind {
                    Kind::Cpu => 0,
                    Kind::Footprint => 1,
                    _ => continue,
                };
                if !self.keep[i] {
                    continue;
                }
                let stretch = Some(self.lines[i].t_s / width);
                if last[sort] != stretch {
                    last[sort] = stretch;
                    continue;
                }
                self.drop(i);
                if self.size <= target {
                    return;
                }
            }
            if width > newest {
                return;
            }
            width = width.saturating_mul(2);
        }
    }
}

/// Which lines to keep, so that what is kept is at most `target` bytes: the first line and the
/// last summary stay, and the newest [`RECENT_LINES`] go last. Plain samples go first, then
/// old summaries, then readings, then whatever else is oldest.
pub(super) fn plan(lines: &[Meta], target: usize) -> Vec<bool> {
    let mut choice = Choice {
        lines,
        keep: vec![true; lines.len()],
        size: lines.iter().map(|l| l.bytes()).sum(),
        last_summary: lines.iter().rposition(|l| l.kind == Kind::Summary),
        recent_from: lines.len() - RECENT_LINES.min(lines.len() / 4),
    };
    choice.halve(Kind::Sample, target);
    choice.halve(Kind::Summary, target);
    choice.space_out(target);
    for i in 1..lines.len() {
        if choice.size <= target {
            break;
        }
        if choice.keep[i] && Some(i) != choice.last_summary {
            choice.drop(i);
        }
    }
    choice.keep
}

/// `text` thinned as [`plan`] says.
#[cfg(test)]
pub(super) fn thinned(text: &str, target: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let metas: Vec<Meta> = lines.iter().map(|l| Meta::of(l.as_bytes())).collect();
    let keep = plan(&metas, target);
    let mut out = String::new();
    for (line, _) in lines.iter().zip(&keep).filter(|(_, k)| **k) {
        out.push_str(line);
        out.push('\n');
    }
    out
}
