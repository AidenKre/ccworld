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
    /// The share of the limit, in percent, at which the sea ice starts to form.
    pub(super) ice_start: u8,
    /// Whether notifications are sent.
    pub(super) notifications: bool,
    /// Whether the keeper's safety is on.
    pub(super) safety: bool,
}

/// Rule 9: `names` are the renames on disk and `disk` the settings on disk, as the app reads
/// them back. Any rename on disk, or a setting that is not the last the
/// person chose, is a break: the model follows the files only until a rename is saved.
pub(super) fn kept(
    names: &BTreeMap<String, String>,
    disk: Expected,
    want: Expected,
) -> Result<(), String> {
    if !names.is_empty() {
        return Err(format!(
            "rule 9: the names file holds {} rename(s) that were never saved by a key",
            names.len()
        ));
    }
    if disk != want {
        return Err(format!(
            "rule 9: the settings file says {disk:?}; the person chose {want:?}"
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

    fn want() -> Expected {
        Expected {
            sea_ice: SeaIce::FiveHour,
            ice_start: 75,
            notifications: false,
            safety: true,
        }
    }

    #[test]
    fn a_rename_on_disk_that_no_key_saved_breaks_rule_9() {
        let names = BTreeMap::from([("sid".to_string(), "lost".to_string())]);
        let got = kept(&names, want(), want());
        assert!(got.unwrap_err().starts_with("rule 9:"));
        assert_eq!(kept(&BTreeMap::new(), want(), want()), Ok(()));
    }

    #[test]
    fn a_setting_that_is_not_the_last_chosen_breaks_rule_9() {
        let none = BTreeMap::new();
        for (sea_ice, ice_start, notifications, safety) in [
            (SeaIce::Auto, 75, false, true),
            (SeaIce::SevenDay, 75, false, true),
            (SeaIce::FiveHour, 75, true, true),
            (SeaIce::FiveHour, 75, false, false),
            (SeaIce::FiveHour, 80, false, true),
        ] {
            let disk = Expected {
                sea_ice,
                ice_start,
                notifications,
                safety,
            };
            let got = kept(&none, disk, want());
            assert!(got.unwrap_err().starts_with("rule 9:"), "{disk:?}");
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
