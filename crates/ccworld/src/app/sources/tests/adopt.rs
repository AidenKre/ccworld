//! Which session is the keeper when the settings name a file holding its id: that live
//! session, read afresh at each refresh, in front of the launch record's.

use super::subagents::line;
use super::*;
use crate::model::fleet::Fleet;

/// Writes `id` as the whole content of the file the keeper is named in, and returns its path.
fn names(r: &Rig, id: &str) -> PathBuf {
    r.dir.write("ids/keeper", &format!("{id}\n"))
}

#[test]
fn the_live_session_the_file_names_is_the_keeper_and_flagged_adopted() {
    let r = rig();
    r.session(11, "s1", true);
    r.session(12, "mine", true);
    let file = names(&r, "mine");
    let mut s = r.sources(false);
    s.adopt_from(Some(&file));
    let snap = s.poll(NOW);
    assert_eq!(snap.keeper, Some(12));
    assert!(snap.adopted);
}

#[test]
fn without_a_file_or_a_live_named_session_there_is_no_adopted_keeper() {
    let r = rig();
    r.session(11, "s1", true);
    r.session(12, "mine", false);
    let file = names(&r, "mine");
    let mut s = r.sources(false);
    let snap = s.poll(NOW);
    assert_eq!((snap.keeper, snap.adopted), (None, false), "no file named");
    s.adopt_from(Some(&file));
    let snap = s.poll(NOW + 1000);
    assert_eq!((snap.keeper, snap.adopted), (None, false), "not alive");
    s.adopt_from(Some(&r.dir.path().join("ids/missing")));
    let snap = s.poll(NOW + 2000);
    assert_eq!((snap.keeper, snap.adopted), (None, false), "no such file");
}

#[test]
fn the_file_is_read_again_at_each_refresh() {
    let r = rig();
    r.session(11, "one", true);
    r.session(12, "two", true);
    let file = names(&r, "one");
    let mut s = r.sources(false);
    s.adopt_from(Some(&file));
    assert_eq!(s.poll(NOW).keeper, Some(11));
    names(&r, "two");
    assert_eq!(s.poll(NOW + 1000).keeper, Some(12));
    names(&r, "");
    assert_eq!(s.poll(NOW + 2000).keeper, None);
}

#[test]
fn a_file_named_later_is_read_at_the_next_poll() {
    let r = rig();
    r.session(11, "one", true);
    let file = names(&r, "one");
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).keeper, None);
    s.adopt_from(Some(&file));
    // Less than a refresh later: naming the file is what makes the read due.
    assert_eq!(s.poll(NOW + 1).keeper, Some(11));
    s.adopt_from(None);
    assert_eq!(s.poll(NOW + 2).keeper, None);
}

#[test]
fn the_keepers_rate_and_share_of_usage_follow_its_transcript_as_it_grows() {
    for adopted in [true, false] {
        let r = rig();
        r.session(11, "s1", true);
        r.session(12, "mine", true);
        let mut s = r.sources(false);
        if adopted {
            s.adopt_from(Some(&names(&r, "mine")));
        } else {
            r.dir
                .write("state/ccworld_keeper.tab", "mine\n12\nat noon\n");
        }
        // Ten seconds before NOW, so inside the rate's span.
        let reply = |id: &str, message: &str, output| {
            let at = "2023-11-14T22:14:50.000Z";
            let text = line(false, message, at, "main-model", 5, output);
            Rig::append(&r.derived_transcript(id), &text);
        };
        reply("s1", "ship", 300);
        reply("mine", "first", 100);
        let mut fleet = Fleet::new(BTreeMap::new(), STARTED_MS);
        let mut figures = |now| {
            fleet.update(&s.poll(now));
            let keeper = fleet.view(now).keeper.expect("a keeper");
            (keeper.tokens_per_min, keeper.usage_share_pct)
        };
        assert_eq!(figures(NOW), (100, Some(25)), "adopted: {adopted}");
        reply("mine", "second", 500);
        assert_eq!(figures(NOW + 1000), (600, Some(66)), "adopted: {adopted}");
    }
}

#[test]
fn the_adopted_session_takes_the_keepers_place_before_the_launched_one() {
    let r = rig();
    r.session(11, "launched", true);
    r.session(12, "mine", true);
    let file = names(&r, "mine");
    r.dir
        .write("state/ccworld_keeper.tab", "launched\n11\nat noon\n");
    let mut s = r.sources(false);
    let alone = s.poll(NOW);
    assert_eq!((alone.keeper, alone.adopted), (Some(11), false));
    s.adopt_from(Some(&file));
    let snap = s.poll(NOW + 1000);
    assert_eq!((snap.keeper, snap.adopted), (Some(12), true));
}
