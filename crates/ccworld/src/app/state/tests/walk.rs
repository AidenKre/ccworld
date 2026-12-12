//! The walk keys over a harbour as a window of 167 x 54 cells draws it, through the real
//! composer and key handling.

use super::*;
use crate::ui::text::LocalTime;

/// An app whose composer has drawn a working ship east of the island, done ones north and
/// south of it, and working ships west and south-west, all arrived.
fn ring_app(names: &Path) -> App {
    let ids = ["east", "south-west", "west", "north", "south"];
    let files: Vec<SessionFile> = ids
        .iter()
        .zip(1..)
        .map(|(id, n)| file(id, 20 + n, u64::from(n)))
        .collect();
    let snap = Snapshot {
        now_ms: START + 3,
        sessions: files.clone(),
        events: vec![
            ev("north", START + 1, "Stop"),
            ev("south", START + 2, "Stop"),
        ],
        alive: files.iter().map(|f| f.pid).collect(),
        ..Snapshot::default()
    };
    let mut app = app(names);
    app.fleet = Fleet::new(BTreeMap::new(), START);
    app.fleet.update(&snap);
    app.composer = Composer::new();
    let view = app.fleet.view(NOW);
    for t_ms in [0, 200, 6_000] {
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        app.composer.compose(&input, 167, 54);
    }
    assert_eq!(app.composer.positions().len(), ids.len());
    app
}

/// The ship selected after each of `keys`, pressed in turn from the east ship.
fn from_east(app: &mut App, keys: &str) -> Vec<String> {
    let mut only = app.fleet.view(NOW);
    only.ships.retain(|s| s.id == "east");
    app.selection = Selection::default();
    app.selection.ensure(&only);
    let mut term = FakeTerminal {
        size: (167, 54),
        ..FakeTerminal::default()
    };
    keys.chars()
        .map(|key| {
            press(app, &mut term, &[Key::Char(key)]);
            app.selection.get().unwrap_or("lighthouse").to_owned()
        })
        .collect()
}

#[test]
fn each_key_goes_by_where_the_ships_are_drawn_whatever_was_pressed_before() {
    let dir = TempDir::new("app-walk");
    let mut app = ring_app(&dir.path().join("names.json"));
    let drawn = app.composer.positions().to_vec();
    assert_eq!(from_east(&mut app, "h"), ["north"], "{drawn:?}");
    assert_eq!(
        from_east(&mut app, "jlh"),
        ["south", "east", "north"],
        "{drawn:?}"
    );
    assert_eq!(from_east(&mut app, "jk"), ["south", "north"], "{drawn:?}");
}

#[test]
fn off_the_lighthouse_each_key_goes_that_way_and_l_goes_back_to_the_ship_that_was() {
    let dir = TempDir::new("app-walk-lamp");
    let mut app = ring_app(&dir.path().join("names.json"));
    let drawn = app.composer.positions().to_vec();
    for (keys, want) in [
        ("Lh", "west"),
        ("Lj", "south"),
        ("Lk", "north"),
        ("Ll", "east"),
    ] {
        let walked = from_east(&mut app, keys);
        assert_eq!(walked, ["lighthouse", want], "{keys}: {drawn:?}");
    }
    assert_eq!(from_east(&mut app, "LL"), ["lighthouse", "east"]);
}
