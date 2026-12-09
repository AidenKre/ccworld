//! The settings of the user's own that a safe keeper is given: its status line and voice mode.
//! A safe keeper loads no settings source, so Claude Code would not see them otherwise.
//!
//! Must not know: where the user's settings are, or how they are read.

use ccworld_json::Value;

/// Whether a value has the shape Claude Code reads for its key.
type Fits = fn(&Value) -> bool;

/// The only keys that are taken.
const KEYS: [(&str, Fits); 3] = [
    ("statusLine", status_line),
    ("voice", voice),
    ("voiceEnabled", boolean),
];

/// The members of `user` a safe keeper is given: `statusLine`, `voice` and `voiceEnabled`, each
/// as it stands, where present and of the shape Claude Code reads. Nothing else is taken.
///
/// Claude Code skips a whole settings file over a value it cannot read, and the keeper's ask
/// rule is in the same file, so a doubtful value is left out (docs/decisions/0044).
pub(super) fn carried(user: &Value) -> Vec<(&'static str, Value)> {
    KEYS.into_iter()
        .filter_map(|(key, fits)| {
            let value = user.get(key).filter(|value| fits(value))?;
            Some((key, value.clone()))
        })
        .collect()
}

fn status_line(line: &Value) -> bool {
    line.get("type").and_then(Value::as_str) == Some("command")
        && line.get("command").and_then(Value::as_str).is_some()
        && absent_or(line, "padding", |v| v.as_f64().is_some())
        && absent_or(line, "refreshInterval", |v| {
            v.as_f64().is_some_and(|s| s >= 1.0)
        })
        && absent_or(line, "hideVimModeIndicator", boolean)
}

fn voice(voice: &Value) -> bool {
    voice.as_object().is_some()
        && absent_or(voice, "enabled", boolean)
        && absent_or(voice, "autoSubmit", boolean)
        && absent_or(voice, "mode", |v| {
            matches!(v.as_str(), Some("hold" | "tap"))
        })
}

fn boolean(value: &Value) -> bool {
    value.as_bool().is_some()
}

/// Whether `object` has no member `key`, or one that fits.
fn absent_or(object: &Value, key: &str, fits: Fits) -> bool {
    object.get(key).is_none_or(fits)
}
