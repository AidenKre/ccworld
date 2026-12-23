//! How much CPU time and memory this process has used. The standard library offers neither, and
//! the crate takes no `libc`, so the numbers come from `/proc` where there is one and from the
//! system's `ps` where there is not.
//!
//! Must not know: what the numbers are for.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::sys;

/// Seconds between two readings through `ps`: each one starts a process, which costs more than
/// reading a file, so it is asked for less often.
pub const PS_EVERY_S: u64 = 10;
/// Longest wait for one `ps`.
const PS_DEADLINE: Duration = Duration::from_secs(2);
/// Most bytes read from a `/proc` file of this process.
const MAX_PROC_FILE: u64 = 64 * 1024;
/// Kernel clock ticks a second in `/proc/<pid>/stat`.
const CLK_TCK: u64 = 100;
/// Microseconds in a second.
const MICROS: u64 = 1_000_000;

/// One look at the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// CPU time used since the process began, user and system, in microseconds.
    pub cpu_us: u64,
    /// Resident memory, in bytes.
    pub rss: u64,
}

/// Where readings come from.
#[derive(Clone, Debug)]
enum Kind {
    /// A `/proc`-shaped tree.
    Proc(PathBuf),
    /// The `ps` at this path, asked about this pid.
    Ps(PathBuf, u32),
}

/// Reads this process's CPU time and memory.
#[derive(Clone, Debug)]
pub struct Reader {
    /// The source.
    kind: Kind,
}

impl Reader {
    /// A reader of the `/proc` tree under `root`.
    pub fn proc(root: &Path) -> Reader {
        Reader {
            kind: Kind::Proc(root.to_path_buf()),
        }
    }

    /// A reader asking the `ps` at `program` about process `pid`.
    pub fn ps(program: &Path, pid: u32) -> Reader {
        Reader {
            kind: Kind::Ps(program.to_path_buf(), pid),
        }
    }

    /// The reader for this machine: `/proc` when `proc_exists`, else `ps` when one was found,
    /// else none.
    pub fn system(proc_exists: bool, ps: Option<&Path>) -> Option<Reader> {
        if proc_exists {
            Some(Reader::proc(Path::new("/proc")))
        } else {
            ps.map(|program| Reader::ps(program, std::process::id()))
        }
    }

    /// What the readings come from, as written in the run file.
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Proc(_) => "proc",
            Kind::Ps(..) => "ps",
        }
    }

    /// Whether a reading starts another process, whose time is not the process's own.
    pub fn spawns(&self) -> bool {
        matches!(self.kind, Kind::Ps(..))
    }

    /// Seconds between readings.
    pub fn every_s(&self) -> u64 {
        if self.spawns() { PS_EVERY_S } else { 1 }
    }

    /// Looks at the process now; `None` when the source cannot say.
    pub fn read(&self) -> Option<Reading> {
        match &self.kind {
            Kind::Proc(root) => {
                let stat = sys::read_capped(&root.join("self/stat"), MAX_PROC_FILE).ok()??;
                let status = sys::read_capped(&root.join("self/status"), MAX_PROC_FILE).ok()??;
                Some(Reading {
                    cpu_us: parse_proc_cpu(&stat)?,
                    rss: parse_proc_rss(&status)?,
                })
            }
            Kind::Ps(program, pid) => {
                let pid = pid.to_string();
                let args = ["-o", "cputime=,rss=", "-p", &pid];
                let out =
                    sys::run_with_deadline(&program.to_string_lossy(), &args, None, PS_DEADLINE)
                        .ok()?;
                parse_ps(&String::from_utf8_lossy(&out.stdout))
            }
        }
    }
}

/// User plus system CPU time in microseconds from the text of `/proc/<pid>/stat`.
///
/// The command name in field 2 may hold spaces and parentheses, so fields are counted from after
/// the last `)`; `utime` and `stime` are fields 14 and 15.
pub fn parse_proc_cpu(stat: &str) -> Option<u64> {
    let after = stat.get(stat.rfind(')')? + 1..)?;
    let mut fields = after.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    user.checked_add(system)?.checked_mul(MICROS / CLK_TCK)
}

/// Resident memory in bytes from the text of `/proc/<pid>/status`, whose `VmRSS` is in kB.
pub fn parse_proc_rss(status: &str) -> Option<u64> {
    status_kb(status, "VmRSS")?.checked_mul(1024)
}

/// The number of the first `<key>: <number> kB` line in the text of `/proc/<pid>/status`, if
/// that line reads so.
pub fn status_kb(status: &str, key: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse()
        .ok()
}

/// The output of `ps -o cputime=,rss=`: the CPU time as `[[dd-]hh:]mm:ss[.cc]` and the resident
/// memory in kB.
pub fn parse_ps(out: &str) -> Option<Reading> {
    let mut fields = out.split_whitespace();
    let cpu_us = parse_cputime(fields.next()?)?;
    let kb: u64 = fields.next()?.parse().ok()?;
    if fields.next().is_some() {
        return None;
    }
    Some(Reading {
        cpu_us,
        rss: kb.checked_mul(1024)?,
    })
}

/// `[[dd-]hh:]mm:ss[.cc]` in microseconds. `mm` may pass 59, as macOS's does.
fn parse_cputime(text: &str) -> Option<u64> {
    let (days, clock) = match text.split_once('-') {
        Some((d, rest)) => (digits(d)?, rest),
        None => (0, text),
    };
    let (whole, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut secs = 0u64;
    let parts: Vec<&str> = whole.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for part in parts {
        secs = secs.checked_mul(60)?.checked_add(digits(part)?)?;
    }
    secs = secs.checked_add(days.checked_mul(86_400)?)?;
    // The fraction is decimal digits of a second: pad or cut it to six.
    let mut micros = 0u64;
    if !fraction.is_empty() && !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut digits_of = fraction.bytes().chain(std::iter::repeat(b'0'));
    for _ in 0..6 {
        micros = micros * 10 + u64::from(digits_of.next()? - b'0');
    }
    secs.checked_mul(MICROS)?.checked_add(micros)
}

/// `text` as a number if it is only digits.
fn digits(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests;
