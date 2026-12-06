//! The label each corpus name must carry on the screen, written by hand from the spec: a
//! session shows the last part of its working directory (R21), cleaned of anything a terminal
//! must not be given and of anything not known to be one or two cells wide (R22), cut to 24
//! cells with `…`, and numbered ` 2`, ` 3` in start order when two sessions would show the same.
//!
//! Must not know: files, the app or the screen. The table below does not call the app's own
//! `clean` or `truncate`: a test compares the two.

/// Most cells a label takes (R21).
pub(super) const MAX_CELLS: usize = 24;

/// The cleaned stem of each name of the corpus, in the order of `NAMES`, as far as it matters
/// for the cut. The working directory is `/srv/<name>` with the name cleaned, so a name with a slash shows its last
/// part and an empty name shows `srv`; a name that cleans to nothing shows `?`.
const STEMS: [&str; 22] = [
    "harbour",
    "dockside",
    "lantern",
    "srv",
    "?",
    "?????",
    "港口の船と灯台守りの記録",
    "bellring[31mred2J",
    "tab here new line",
    "eertl",
    "wide-name-that-goes-on-and-on-and-on-and-on",
    "passwd",
    "abcdefghijklmnopqrstuvw港",
    "港口港口港口港口港口港口",
    "港口港口港口港口港口港口港",
    "한국어이름을붙인배",
    "ＦＵＬＬＷＩＤＴＨ",
    "?????????",
    "ab",
    "srv",
    "e",
    "???? ????",
];

/// The first name index that stands for a stray session's label, not a corpus name.
pub(super) const STRAY_NAME: u8 = 200;

/// The labels of the stray sessions: their working directories are `/srv/stray<n>`.
const STRAY_STEMS: [&str; 4] = ["stray0", "stray1", "stray2", "stray3"];

/// Whether the app can find the transcript of a session called `name`: Claude Code names the
/// transcript's folder from the raw working directory, and the app from the cleaned one, so a
/// name that cleaning changes (it drops controls, zero-width marks, combining marks, joiners and
/// variation selectors, and turns letters outside its width tables into `?`) has a folder the app
/// does not look in. That is an app defect (the folder is built from the display-cleaned cwd; a
/// fix is queued), so this list goes when it lands. Hand-listed from the corpus.
pub(super) fn transcript_found(name: u8) -> bool {
    !matches!(name, 7 | 9 | 17 | 18 | 19 | 20 | 21)
}

/// The stem of the name, or `None` for a name off the table.
pub(super) fn stem(name: u8) -> Option<&'static str> {
    match name.checked_sub(STRAY_NAME) {
        Some(n) => STRAY_STEMS.get(usize::from(n)).copied(),
        None => STEMS.get(usize::from(name)).copied(),
    }
}

/// The label of the name alone, cut but not numbered.
pub(super) fn base(name: u8) -> Option<String> {
    stem(name).map(|s| cut(s, MAX_CELLS))
}

/// Cells of one char of a stem: the corpus holds only ASCII, `?`, `…` and wide letters, and every
/// wide letter is at or past U+1100.
fn cells(c: char) -> usize {
    if u32::from(c) >= 0x1100 && c != '…' {
        2
    } else {
        1
    }
}

/// Cells of a stem.
fn width(s: &str) -> usize {
    s.chars().map(cells).sum()
}

/// `s` cut to at most `max` cells, ending in `…` when anything was cut; a wide char is never split.
pub(super) fn cut(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let mut used = 0;
    let mut out = String::new();
    for c in s.chars() {
        used += cells(c);
        if used + 1 > max {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// What the sessions' labels must be, given the name of each (`None` for a session not there),
/// in start order, which is slot order here: the first of a clash keeps its label and the
/// later ones are numbered from 2. A label is `None` when its name is off the table.
pub(super) fn labels(names: &[Option<u8>]) -> Vec<Option<String>> {
    let mut taken: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for name in names {
        let Some(s) = name.and_then(stem) else {
            out.push(None);
            continue;
        };
        let mut label = cut(s, MAX_CELLS);
        let mut n = 2;
        while taken.contains(&label) {
            let suffix = format!(" {n}");
            label = format!("{}{suffix}", cut(s, MAX_CELLS - suffix.len()));
            n += 1;
        }
        taken.push(label.clone());
        out.push(Some(label));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::NAMES;
    use ccworld::model::names::{NameInput, display_names};
    use std::path::PathBuf;

    /// What the app itself says for sessions called `names`, started together in this order.
    fn app_labels(names: &[u8]) -> Vec<String> {
        let cwds: Vec<PathBuf> = names
            .iter()
            .map(|n| {
                PathBuf::from(ccworld::text::clean(&format!(
                    "/srv/{}",
                    NAMES[usize::from(*n)]
                )))
            })
            .collect();
        let ids: Vec<String> = (0..names.len()).map(|i| format!("id{i:02}")).collect();
        let inputs: Vec<NameInput> = (0..names.len())
            .map(|i| NameInput {
                id: &ids[i],
                cwd: &cwds[i],
                claude_name: Some(NAMES[usize::from(names[i])]),
                name_source: Some("derived"),
                branch: None,
                custom: None,
                started_ms: 1,
            })
            .collect();
        let got = display_names(&inputs);
        ids.iter().map(|i| got[i].clone()).collect()
    }

    #[test]
    fn every_corpus_name_has_the_label_the_app_gives() {
        for n in 0..u8::try_from(NAMES.len()).unwrap() {
            let mine = labels(&[Some(n)]);
            assert_eq!(
                mine[0].as_deref(),
                Some(app_labels(&[n])[0].as_str()),
                "{n}"
            );
        }
    }

    #[test]
    fn clashing_names_are_numbered_in_start_order_as_the_app_does() {
        for set in [
            vec![0u8, 0, 0],
            vec![4, 19, 4],
            vec![10, 10],
            vec![12, 12, 12],
            vec![14, 14],
            vec![9, 20, 18],
            vec![5, 17],
        ] {
            let mine: Vec<Option<u8>> = set.iter().map(|n| Some(*n)).collect();
            let want: Vec<String> = labels(&mine).into_iter().flatten().collect();
            assert_eq!(want, app_labels(&set), "{set:?}");
        }
    }

    #[test]
    fn a_name_off_the_table_has_no_label_and_a_gap_does_not_clash() {
        assert_eq!(
            labels(&[None, Some(0), Some(250)]),
            vec![None, Some("harbour".to_string()), None]
        );
    }

    #[test]
    fn a_cut_label_ends_in_an_ellipsis_within_the_cells_and_never_splits_a_wide_char() {
        assert_eq!(
            cut("abcdefghijklmnopqrstuvw港", 24),
            "abcdefghijklmnopqrstuvw…"
        );
        assert_eq!(cut("港口港", 4), "港…");
        assert_eq!(cut("港口", 4), "港口");
        assert_eq!(cut("ab", 24), "ab");
    }
}
