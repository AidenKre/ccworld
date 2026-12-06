//! Two rules about what the person's keys do, kept beside the run that feeds them because they
//! read the files the app wrote and the app's own answer to a key (spec R43): rule 9, what is
//! kept on disk is what the model says was saved, and rule 10, a key quits the app exactly
//! when the open screen says it does.
//!
//! Must not know: paths, the app's types beyond the settings it saves, or how steps are drawn.

use std::collections::BTreeMap;

use ccworld::prefs::SeaIce;

/// What the model says the person chose and saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Expected {
    /// Which limit the sea ice follows.
    pub(super) sea_ice: SeaIce,
    /// Whether notifications are sent.
    pub(super) notifications: bool,
    /// Whether a rename may have been saved; when not, the names file holds none.
    pub(super) renames: bool,
}

/// Rule 9: `names` are the renames on disk and `sea_ice` and `notifications` the settings on
/// disk, as the app reads them back. A rename the model never saved, or a setting that is not
/// the last the person chose, is a break (a rename saved after its session ended is the first
/// kind).
pub(super) fn kept(
    names: &BTreeMap<String, String>,
    sea_ice: SeaIce,
    notifications: bool,
    want: Expected,
) -> Result<(), String> {
    if !want.renames && !names.is_empty() {
        return Err(format!(
            "rule 9: the names file holds {} rename(s) that were never saved by a key",
            names.len()
        ));
    }
    if (sea_ice, notifications) != (want.sea_ice, want.notifications) {
        return Err(format!(
            "rule 9: the settings file says {sea_ice:?}, notifications {notifications}; the person chose {:?}, {}",
            want.sea_ice, want.notifications
        ));
    }
    Ok(())
}

/// Rule 10: the key just handled quit the app (`quit`) exactly when the model said it must.
pub(super) fn quits_agree(expected: Option<bool>, quit: bool) -> Result<(), String> {
    match expected {
        Some(want) if want != quit => Err(format!(
            "rule 10: the key {} the app to quit, the screen it was pressed on says {}",
            if quit { "asked" } else { "did not ask" },
            if want { "it must" } else { "it must not" }
        )),
        _ => Ok(()),
    }
}

/// The most sessions live over the span each structure of `Sources` takes to let go of one that
/// ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Most {
    /// For transcript readers and hook paths.
    pub(super) readers: usize,
    /// For compaction points, which are recomputed on a slower job.
    pub(super) points: usize,
}

/// Rule 7 on what `Sources` holds (R60: every per-session structure is bounded by live
/// sessions): transcript readers, hook paths and compaction points are each bounded by the
/// sessions live over their own span, with the room the soak test allows (a point is
/// recomputed before the session that ends is dropped). Event tails are left out: a run lays
/// event files for sessions that never lived (events for a session that is not there, strays),
/// and the tail of each is held, so they are not bounded by live sessions here.
pub(super) fn sources_bounded(
    most: Most,
    (_tails, readers): (usize, usize),
    (hook_paths, points): (usize, usize),
) -> Result<(), String> {
    let checks = [
        ("transcript readers", readers, most.readers),
        ("hook paths", hook_paths, most.readers),
        ("compaction points", points, most.points + 1),
    ];
    match checks.iter().find(|(_, size, cap)| size > cap) {
        Some((what, size, cap)) => Err(format!(
            "rule 7: {size} {what} held for at most {cap} live sessions"
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(renames: bool) -> Expected {
        Expected {
            sea_ice: SeaIce::FiveHour,
            notifications: false,
            renames,
        }
    }

    #[test]
    fn a_rename_on_disk_that_no_key_saved_breaks_rule_9() {
        let names = BTreeMap::from([("sid".to_string(), "lost".to_string())]);
        let got = kept(&names, SeaIce::FiveHour, false, want(false));
        assert!(got.unwrap_err().starts_with("rule 9:"));
        assert_eq!(kept(&names, SeaIce::FiveHour, false, want(true)), Ok(()));
        assert_eq!(
            kept(&BTreeMap::new(), SeaIce::FiveHour, false, want(false)),
            Ok(())
        );
    }

    #[test]
    fn a_setting_that_is_not_the_last_chosen_breaks_rule_9() {
        let none = BTreeMap::new();
        for (sea, on) in [
            (SeaIce::Auto, false),
            (SeaIce::SevenDay, false),
            (SeaIce::FiveHour, true),
        ] {
            let got = kept(&none, sea, on, want(false));
            assert!(got.unwrap_err().starts_with("rule 9:"), "{sea:?} {on}");
        }
    }

    #[test]
    fn a_key_quits_the_app_only_when_the_screen_says_so() {
        assert_eq!(quits_agree(Some(true), true), Ok(()));
        assert_eq!(quits_agree(Some(false), false), Ok(()));
        assert_eq!(quits_agree(None, true), Ok(()));
        for (want, quit) in [(true, false), (false, true)] {
            let got = quits_agree(Some(want), quit);
            assert!(got.unwrap_err().starts_with("rule 10:"));
        }
    }

    #[test]
    fn what_the_sources_hold_is_bounded_by_the_live_sessions() {
        let most = Most {
            readers: 2,
            points: 2,
        };
        assert_eq!(sources_bounded(most, (5, 2), (2, 3)), Ok(()));
        let none = Most {
            readers: 0,
            points: 0,
        };
        assert_eq!(sources_bounded(none, (3, 0), (0, 1)), Ok(()));
        for (tails, readers, paths, points, what) in [
            (5, 3, 2, 3, "transcript readers"),
            (5, 2, 3, 3, "hook paths"),
            (5, 2, 2, 4, "compaction points"),
        ] {
            let got = sources_bounded(most, (tails, readers), (paths, points));
            let err = got.unwrap_err();
            assert!(err.starts_with("rule 7:") && err.contains(what), "{err}");
        }
    }
}
