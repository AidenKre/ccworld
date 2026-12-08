//! The keeper's lines on the settings screen: why its safety setting matters now, and the
//! fields that are changed in the settings file.
//!
//! Must not know: files, how the keeper is started, or which extra arguments a safe keeper
//! takes.

use ccworld_term::Frame;

use super::{INNER, LABEL_W, cells, left_truncate, put, shown_path};
use crate::claude::settings_gen::{Profile, refused_argument, refused_notes};
use crate::text::{clean, truncate, width};
use crate::ui::text::Tone;

/// Rows [`draw`] takes: the note under the safety row, a blank line, the heading and four
/// fields.
pub(super) const LINES: u16 = 7;

/// The note while safety is off.
const OFF: &str = "safety off: the keeper's sends are not asked about";
/// What starts the note on a profile that is not launched while safety is on.
const REFUSED: &str = "refused while safety is on: ";
/// What follows [`REFUSED`] when the notes path is why.
const NOTES: &str = "the notes file's path";
/// The heading over the fields.
const HEADING: &str = "keeper profile (change it in the file)";

/// Draws the lines from (`col`, `row`), which is under the safety row.
pub(super) fn draw(frame: &mut Frame, (col, row): (u16, u16), profile: &Profile, home: &str) {
    let note = if profile.safety {
        refused_argument(profile)
            .map(|arg| clean(arg))
            .or_else(|| refused_notes(profile).map(|_| NOTES.to_string()))
            .map(|why| format!("{REFUSED}{why}"))
    } else {
        Some(OFF.to_string())
    };
    if let Some(note) = note {
        let note = truncate(&note, INNER - 2);
        put(frame, col + 2, row, &note, Tone::Danger);
    }
    put(frame, col, row + 2, HEADING, Tone::Quiet);

    // The values line up with those of the rows above.
    let room = INNER - LABEL_W - 2;
    let directory = if profile.directory.as_os_str().is_empty() {
        "built-in".to_string()
    } else {
        let path = profile.directory.to_string_lossy();
        left_truncate(&clean(&shown_path(&path, home)), room)
    };
    let all = clean(&profile.extra_args.join(" "));
    let args = match profile.extra_args.len() {
        0 => "none".to_string(),
        // A flag cut off the end must not go unnoticed, so the count comes first.
        count if width(&all) > room => {
            let noun = if count == 1 { "arg" } else { "args" };
            format!("{count} {noun}: {all}")
        }
        _ => all,
    };
    let fields = [
        ("dir", directory),
        ("model", profile.model.clone()),
        ("name", profile.name.clone()),
        ("args", args),
    ];
    for (line, (label, value)) in (row + 3..).zip(fields) {
        let label = format!("  {label:<LABEL_W$}");
        put(frame, col, line, &label, Tone::Text);
        let value = truncate(&clean(&value), room);
        put(frame, col + cells(&label), line, &value, Tone::Bright);
    }
}
