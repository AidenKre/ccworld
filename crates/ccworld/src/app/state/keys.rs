//! What a key does on the map, with no box open and no text being typed.
//!
//! Must not know: file formats, escape bytes.

use ccworld_term::{Key, Terminal};

use super::App;
use crate::model::types::FleetView;
use crate::ui::legend;
use crate::ui::rename::RenameState;
use crate::ui::select::Dir;
use crate::ui::settings::SettingsScreen;

/// The direction a map key moves the selection: vim keys and arrows.
pub(super) fn dir_of(key: Key) -> Option<Dir> {
    match key {
        Key::Char('h') | Key::Left => Some(Dir::Left),
        Key::Char('j') | Key::Down => Some(Dir::Down),
        Key::Char('k') | Key::Up => Some(Dir::Up),
        Key::Char('l') | Key::Right => Some(Dir::Right),
        _ => None,
    }
}

impl App {
    /// A key while no rename is open.
    pub(super) fn handle_key(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        if let Some(dir) = dir_of(key) {
            let ships = self.composer.positions();
            let (ghost, lamp) = (self.composer.unberthed(), self.composer.lighthouse());
            self.selection.step_dir(dir, ships, ghost, lamp);
            return;
        }
        let selected = self.selection.get().map(str::to_owned);
        match key {
            Key::Char('q') | Key::CtrlC => self.quit = true,
            Key::Tab | Key::BackTab => {
                let view = self.fleet.view(now_ms);
                self.selection.step_queue(key == Key::Tab, &view);
            }
            Key::Char('n') => self.jump(term, now_ms),
            Key::Char('L') => self.selection.toggle_lighthouse(),
            Key::Enter => self.enter(term, now_ms),
            Key::Char('s') => self.settings = Some(SettingsScreen::open(&self.prefs)),
            Key::Char('u') => self.open_usage(now_ms),
            Key::Char('w') => self.open_watch(now_ms),
            Key::Char('p') => self.open_porthole(selected, term, now_ms),
            Key::Char('?') => {
                let porthole = term.reaches_screens();
                self.legend = Some(legend::Open { porthole });
            }
            Key::Char('r') => {
                if let Some(id) = selected
                    && let Some(name) = self.fleet.edit_name_of(&id)
                {
                    self.rename = Some(RenameState::new(&id, &name));
                }
            }
            _ => {}
        }
    }

    /// Switches to the selected session, or opens the keeper from its lighthouse, and notes
    /// which wait was gone to.
    fn enter(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        let view = self.fleet.view(now_ms);
        self.forget_ended_waits(&view);
        if let Some((id, since_ms)) = self.selected_wait(&view) {
            self.gone_to.insert(id, since_ms);
        }
        if self.selection.on_lighthouse() {
            self.open_keeper(now_ms);
        } else if let Some(id) = self.selection.get().map(str::to_owned)
            && let Some(pid) = self.fleet.pid_of(&id)
        {
            self.switch(id, pid, term);
        }
    }

    /// Keeps of `gone_to` only the waits that still go on, so that it cannot outgrow the
    /// sessions that wait and a session that waits anew is not in it.
    fn forget_ended_waits(&mut self, view: &FleetView) {
        self.gone_to.retain(|id, since_ms| {
            view.session(id).is_some_and(|s| {
                s.activity.needs_attention() && s.activity.since_ms() == Some(*since_ms)
            })
        });
    }

    /// The selected session, the keeper's on its lighthouse, and since when it has needed the
    /// person; `None` while it does not.
    fn selected_wait(&self, view: &FleetView) -> Option<(String, u64)> {
        let session = if self.selection.on_lighthouse() {
            view.keeper.as_ref()
        } else {
            self.selection.get().and_then(|id| view.session(id))
        };
        let waits = session.filter(|s| s.activity.needs_attention())?;
        Some((waits.id.clone(), waits.activity.since_ms()?))
    }

    /// Goes to the selected one if it needs the person and has not been gone to since it began
    /// to, else to the next in the order Tab walks them. A tick selects the head of the queue
    /// when nothing is, and stepping from it would pass over it.
    fn jump(&mut self, term: &mut dyn Terminal, now_ms: u64) {
        let view = self.fleet.view(now_ms);
        self.forget_ended_waits(&view);
        let here = self.selected_wait(&view);
        let fresh = here.is_some_and(|(id, _)| !self.gone_to.contains_key(&id));
        if fresh || self.selection.step_waiting(&view) {
            self.enter(term, now_ms);
        } else {
            self.raise("no session needs you".to_owned(), now_ms);
        }
    }
}
