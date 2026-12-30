//! Maps model sessions to world ships: how each looks, where each lies, and which one the
//! spotlight rests on.
//!
//! Index spaces stay explicit: a `Placed` carries its index into `FleetView::ships`, so a ship
//! without a slot never shifts the others.
//!
//! Must not know: files, terminal bytes, pixels.

mod hang;
mod slack;
#[cfg(test)]
mod tests;
mod trace;

pub use hang::{Hang, WHOLE};
pub use slack::slacken;

use crate::debug::{self, Level};
use crate::model::cap;
use crate::model::types::{Activity, Context, FleetView, Session, Zone};
use crate::ui::cold::Bands;
use crate::ui::fx::FxClock;
use crate::world::dory::Crews;
use crate::world::fixed::Fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::geo::View;
use crate::world::layout::{Area, FISHING_PITCH, Layout, PITCH};
use crate::world::motion::Motion;
use crate::world::ship::{FLAG_BLOCKED, FLAG_ERROR, LANTERN_DONE, Rig, Sails, ShipLook};

/// A ship that has a slot, with where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Index into `FleetView::ships`.
    pub ship_idx: usize,
    /// What to draw, where the ship is on its voyage to the slot.
    pub draw: ShipDraw,
    /// World units from the middle of its slot to the next one along the row, for a ship that
    /// holds a slot of the gray dock, the anchorage or the fishing grounds, where ships lie side
    /// by side: how wide its label may be. `None` for any other ship.
    pub pitch: Option<i32>,
    /// World x and y of the slot it holds, where it is or is sailing to.
    pub berth: (Fx, Fx),
    /// The rule its label is hung by while a voyage is on; `None` for a moored ship, whose
    /// label is hung as `pitch` says.
    pub hang: Option<Hang>,
}

/// The vessel for a model name: opus and fable are ships, haiku a sloop, anything else a brig.
/// The match ignores case and looks for the word anywhere in the name.
#[must_use]
pub fn rig_for_model(model: Option<&str>) -> Rig {
    let name = model.unwrap_or_default().to_lowercase();
    if name.contains("opus") || name.contains("fable") {
        Rig::Ship
    } else if name.contains("haiku") {
        Rig::Sloop
    } else {
        Rig::Brig
    }
}

/// The area of the scene a ship in `zone` is sent to: a stopped ship to the gray dock, a
/// blocked one to the wooden docks. The layout keeps it in the anchorage while its dock is
/// full.
#[must_use]
pub fn area_for(zone: Zone) -> Area {
    match zone {
        Zone::Fishing => Area::Fishing,
        Zone::Anchorage => Area::Calm,
        Zone::Pier => Area::Pier,
    }
}

/// FNV-1a 64 of the id's bytes: the same id looks and bobs the same on every run.
#[must_use]
pub fn seed_for(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// How a session's ship looks: sails, flag, lantern and gun ports.
#[must_use]
pub fn ship_look(s: &Session) -> ShipLook {
    let (sails, flag, masthead) = match s.activity {
        Activity::Working => (Sails::Set, None, None),
        Activity::Blocked { .. } => (Sails::Half, Some(FLAG_BLOCKED), None),
        Activity::Done { .. }
        | Activity::Background {
            agents: 0,
            seen: false,
            ..
        } => (Sails::Furled, None, Some(LANTERN_DONE)),
        Activity::Anchored { .. }
        | Activity::CutOff { .. }
        | Activity::Limited { .. }
        | Activity::Background { .. } => (Sails::Furled, None, None),
        Activity::Error { .. } => (Sails::Half, Some(FLAG_ERROR), None),
    };
    let percent = s.context.as_ref().and_then(Context::percent);
    let lit = percent.map_or(0, |p| p.min(100) * 256 / 100);
    ShipLook {
        rig: rig_for_model(s.model.as_deref()),
        sails,
        ports_lit: u16::try_from(lit).unwrap_or(256),
        ports_red: percent.is_some_and(|p| p >= 90),
        flag,
        masthead,
        seed: seed_for(&s.id),
    }
}

/// What `ship_draws` keeps from one frame to the next.
#[derive(Debug, Default)]
pub struct Harbour {
    /// Which slot each session holds.
    pub layout: Layout,
    /// When each session's effects began.
    pub fx: FxClock,
    /// Each ship's voyage between slots.
    pub motion: Motion,
    /// The dories each ship has out.
    pub crews: Crews,
    /// The rule each sailing ship's label goes from and to.
    hangs: hang::Hangs,
    /// The cold band each ship was in, for the debug log.
    pub bands: Bands,
    /// The selected session, which is drawn even when the cap hides it.
    selected: Option<String>,
    /// The hidden ship drawn last time for being selected, and the one that stood down for it.
    guest: Option<(String, String)>,
}

impl Harbour {
    /// Tells the harbour the view its ships are drawn in: the fishing slots lie out as far as
    /// the view's extra water allows, and a changed view snaps every ship to its slot.
    pub fn resize(&mut self, view: &View) {
        self.layout.set_view(view);
        self.motion.resize(view);
    }

    /// Tells the harbour which session is selected: one the cap hides is drawn in place of the
    /// least important ship of its zone while it stays selected (docs/decisions/0200).
    pub fn select(&mut self, selected: Option<&str>) {
        if self.selected.as_deref() != selected {
            self.selected = selected.map(str::to_owned);
        }
    }

    /// The guest of this frame of `view`. A ship that becomes or stops being a guest, or stands
    /// down for one, changes places with no voyage, so that walking past hidden ships does not
    /// fill the sea with ships under way.
    fn seat(&mut self, view: &FleetView) -> Option<(String, String)> {
        let guest = self.selected.as_deref().and_then(|id| {
            let goes = cap::stand_down(&view.ships, &view.hidden, id)?;
            Some((id.to_owned(), goes.to_owned()))
        });
        if guest != self.guest {
            let changed = [&self.guest, &guest];
            let ids = changed.into_iter().flatten().flat_map(|(a, b)| [a, b]);
            let keys = ids
                .filter_map(|id| view.ships.iter().find(|s| s.id == *id))
                .map(|s| ship_look(s).seed)
                .collect();
            self.motion.jump(keys);
            self.guest.clone_from(&guest);
        }
        guest
    }

    /// Forgets all that is kept only to save work, leaving what the next picture depends on,
    /// for tests that judge what is kept (docs/decisions/0152).
    #[cfg(test)]
    pub(crate) fn cool(&mut self) {
        // Every field is named, so that a new one has to be looked at here.
        let Harbour {
            layout,
            fx: _,
            motion,
            crews: _,
            hangs: _,
            bands: _,
            selected: _,
            guest: _,
        } = self;
        layout.cool();
        motion.cool();
    }

    /// Has the next frame show the harbour as it is: every ship at its slot, none sailing,
    /// and no effect that began unseen played as new.
    pub fn settle(&mut self) {
        self.motion.settle();
        self.fx.settle();
    }
}

/// The ships of one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// The ships that have a slot, in `view.ships` order.
    pub placed: Vec<Placed>,
    /// Ships whose sessions are gone, sailing off: drawn after `placed`, with no label, no
    /// selection and no spotlight.
    pub ghosts: Vec<ShipDraw>,
}

/// The drawn ships that have a slot, in `view.ships` order, with their effects at `t_ms` (the
/// animation clock) and moved along their voyages, and the ghosts sailing off. A ship in
/// `Error` keeps the area it held.
pub fn ship_draws(view: &FleetView, harbour: &mut Harbour, t_ms: u64) -> Drawn {
    harbour.fx.observe(view, t_ms);
    // A ship past the cap (R35) is left out of the call, so it holds no slot and, if it had
    // one, sails off like a session that ended.
    let guest = harbour.seat(view);
    let in_sight = |id: &str| match &guest {
        Some((comes, goes)) if comes == id || goes == id => comes == id,
        _ => !view.hidden.contains(id),
    };
    let shown: Vec<usize> = (0..view.ships.len())
        .filter(|&i| in_sight(&view.ships[i].id))
        .collect();
    let wanted: Vec<(&str, Option<Area>)> = shown
        .iter()
        .map(|&i| &view.ships[i])
        .map(|s| (s.id.as_str(), s.activity.zone().map(area_for)))
        .collect();
    let before = debug::enabled(Level::Debug).then(|| trace::held(&harbour.layout, &wanted));
    let slots = harbour.layout.place(&wanted);
    if let Some(before) = before {
        trace::report(&wanted, &before, &trace::held(&harbour.layout, &wanted));
    }
    let mut placed: Vec<Placed> = shown
        .iter()
        .zip(slots)
        .filter_map(|(&ship_idx, slot)| {
            let s = &view.ships[ship_idx];
            let slot = slot?;
            let look = ship_look(s);
            let area = harbour.layout.held(&s.id).map(|(area, _)| area);
            let waiting = area == Some(Area::Anchorage);
            Some(Placed {
                ship_idx,
                draw: ShipDraw {
                    // 1608 is one turn in 1/256 radians, so the phase is a point on the bob.
                    phase: Fx::try_from(look.seed % 1608).unwrap_or(0),
                    key: look.seed,
                    fx: harbour.fx.ship_fx(s, view, t_ms),
                    look,
                    x: slot.x,
                    y: slot.y,
                    mirror: slot.mirror,
                    wake: matches!(s.activity, Activity::Working),
                    cable: waiting,
                },
                pitch: match area {
                    Some(Area::Calm | Area::Anchorage) => Some(PITCH),
                    Some(Area::Fishing) => Some(FISHING_PITCH),
                    _ => None,
                },
                berth: (slot.x, slot.y),
                hang: None,
            })
        })
        .collect();
    let mut draws: Vec<ShipDraw> = placed.iter().map(|p| p.draw.clone()).collect();
    let ghosts = harbour.motion.advance(&mut draws, t_ms);
    for (p, d) in placed.iter_mut().zip(draws) {
        p.draw = d;
        let done = harbour.motion.voyage(p.draw.key, t_ms);
        let to = Hang::of(p.pitch);
        p.hang = harbour.hangs.sail(p.draw.key, p.berth, to, done);
    }
    harbour
        .hangs
        .retain(|key| placed.iter().any(|p| p.draw.key == key));
    Drawn { placed, ghosts }
}

/// The ship the spotlight rests on, as an index into `view.ships`, among those `seen` holds
/// to be in the picture: the selected one if it is blocked, else the longest-waiting blocked
/// ship; `None` when no ship seen is blocked.
#[must_use]
pub fn spotlight_target(
    view: &FleetView,
    selected: Option<&str>,
    seen: impl Fn(usize) -> bool,
) -> Option<usize> {
    let since = |i: usize, s: &Session| match s.activity {
        Activity::Blocked { since_ms, .. } if seen(i) => Some(since_ms),
        _ => None,
    };
    let chosen = view
        .ships
        .iter()
        .enumerate()
        .position(|(i, s)| Some(s.id.as_str()) == selected && since(i, s).is_some());
    chosen.or_else(|| {
        view.ships
            .iter()
            .enumerate()
            .filter_map(|(i, s)| since(i, s).map(|t| (t, i)))
            .min()
            .map(|(_, i)| i)
    })
}
