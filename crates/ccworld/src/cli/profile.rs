//! Parses what follows `profile`: `report` with the runs to read, and `clear`
//! (docs/decisions/0093).
//!
//! Must not know: the run files or the clock.

use super::{Command, Select, number};

/// The most runs `--last` takes: far more than the sampler keeps.
const MAX_LAST: u32 = 100_000;

/// `profile report ...` or `profile clear ...`.
pub fn parse_profile(rest: &[String]) -> Result<Command, String> {
    match rest.split_first() {
        Some((word, more)) if word == "report" => parse_report(more),
        Some((word, more)) if word == "clear" => parse_clear(more),
        Some((other, _)) => Err(format!("unknown argument '{other}' for 'profile'")),
        None => Err("'profile' needs 'report' or 'clear'".to_string()),
    }
}

/// Reads `--last N`, `--since AGE` and `--json`, each once; the two windows never together.
fn parse_report(rest: &[String]) -> Result<Command, String> {
    let (mut json, mut last, mut since) = (false, None, None);
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let fresh = match arg.as_str() {
            "--json" => !std::mem::replace(&mut json, true),
            "--last" => last
                .replace(number(it.next(), "--last", MAX_LAST)?)
                .is_none(),
            "--since" => since.replace(age(it.next())?).is_none(),
            other => return Err(format!("unknown argument '{other}' for 'profile report'")),
        };
        if !fresh {
            return Err(format!("'{arg}' given twice"));
        }
    }
    let select = match (last, since) {
        (Some(_), Some(_)) => return Err("--last and --since cannot be given together".into()),
        (Some(n), None) => Select::Last(n),
        (None, Some(secs)) => Select::Since(secs),
        (None, None) => Select::All,
    };
    Ok(Command::ProfileReport { select, json })
}

/// An age such as `36h`, `7d` or `2w`, in seconds.
fn age(value: Option<&String>) -> Result<u64, String> {
    let text = value.ok_or("--since needs an age such as 7d")?;
    let bad = || format!("--since needs a whole number and h, d or w, such as 7d, got '{text}'");
    let (digits, unit) = [("h", 3600), ("d", 86_400), ("w", 604_800)]
        .iter()
        .find_map(|(suffix, secs)| text.strip_suffix(suffix).map(|d| (d, *secs)))
        .ok_or_else(bad)?;
    match digits.parse::<u64>().ok().and_then(|n| n.checked_mul(unit)) {
        Some(secs) if secs > 0 => Ok(secs),
        _ => Err(bad()),
    }
}

/// Reads `--yes`.
fn parse_clear(rest: &[String]) -> Result<Command, String> {
    let mut yes = false;
    for arg in rest {
        match arg.as_str() {
            "--yes" => yes = true,
            other => return Err(format!("unknown argument '{other}' for 'profile clear'")),
        }
    }
    Ok(Command::ProfileClear { yes })
}

#[cfg(test)]
mod tests;
