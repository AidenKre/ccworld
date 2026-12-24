//! Carries out one step against a case's world: the files, hooks, keys, resizes and clock jumps
//! a step stands for, and the tick that follows it.
//!
//! Must not know: how steps are drawn or shrunk, or what the rules mean.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use ccworld::app::run::TICK_MS;
use ccworld::claude::sessions::{SessionStatus, parse_session};
use ccworld_term::Input;

use super::Case;
use crate::entry::note_step;
use crate::payload;
use crate::steps::{DirMode, Ev, FileKind, Step};

impl Case {
    /// Carries out `step`, then one tick unless the step was itself a stretch of ticks.
    pub(super) fn apply(&mut self, step: &Step) -> Result<(), String> {
        let ships = self.oracle.ships_moved(step);
        self.sailing |= ships > 0 && self.moves.note(ships, self.ticks);
        // A lost oracle cannot see a state change, which the watch counts as an event for
        // itself, so a step that may cause one is taken for one.
        self.sailing |= self.oracle.lost_because().is_some()
            && matches!(
                step,
                Step::Hook { .. } | Step::Transcript { .. } | Step::File { .. }
            );
        self.expect_quit = self.oracle.expects_quit(step);
        let arriving = self.oracle.arriving();
        note_step(&mut self.oracle, &mut self.watch, step);
        // The watch takes a state change for a one-shot event only in a session it is sure of;
        // one still sailing in after its start changes state unseen.
        self.sailing |= (arriving.iter().zip(self.oracle.arriving()))
            .any(|(was, now)| was.is_some() && now.is_some() && *was != now);
        match *step {
            Step::Wait(ms) => {
                let end = self.now + u64::from(ms);
                while self.now + TICK_MS < end {
                    self.tick(self.now + TICK_MS)?;
                }
                return self.tick(end);
            }
            Step::Jump(secs) => {
                let at = i64::try_from(self.now).unwrap_or(0) + i64::from(secs) * 1_000;
                return self.tick(u64::try_from(at).unwrap_or(0).max(1_000));
            }
            Step::Start { slot, name } => self.start_session(slot, name),
            Step::Hook { slot, ev } => self.hook_event(slot, ev),
            Step::File { slot, kind } => self.rewrite_file(slot, kind),
            Step::Transcript { slot, line } => {
                let path = self
                    .paths
                    .projects_dir()
                    .join(payload::transcript_rel(slot, self.name_of(slot)));
                let bytes =
                    payload::transcript(slot, line, &payload::iso(self.now), self.name_of(slot));
                Case::put(&path, &bytes, true);
            }
            Step::Gone { slot, crash } => {
                if crash {
                    self.dead.borrow_mut().insert(payload::pid(slot));
                } else {
                    match fs::remove_file(self.session_path(slot)) {
                        Ok(()) | Err(_) => {}
                    }
                }
            }
            Step::Tear { slot } => {
                let file = self
                    .paths
                    .events_dir()
                    .join(format!("{}.jsonl", payload::sid(slot)));
                let torn = format!(
                    r#"{{"ts":{},"sid":"{}","ev":"Sto"#,
                    self.now,
                    payload::sid(slot)
                );
                Case::put(&file, torn.as_bytes(), true);
            }
            Step::Press(key) => self.term.inputs.push_back(Input::Key(key)),
            Step::Focus(on) => {
                let input = if on {
                    Input::FocusGained
                } else {
                    Input::FocusLost
                };
                self.term.inputs.push_back(input);
            }
            Step::Resize(cols, rows) => {
                if self.term.resize(cols, rows) {
                    self.watch.resize(cols, rows);
                    self.fed = 0;
                }
            }
            Step::Hooks(on) => self.set_hooks(on),
            Step::Dir(mode) => self.set_dir(mode),
            Step::Bytes { ref bytes, cut } => self.term.feed(bytes, cut),
            Step::Storm(ref sizes) => {
                for &(cols, rows) in sizes {
                    if self.term.resize(cols, rows) {
                        self.watch.resize(cols, rows);
                        self.fed = 0;
                    }
                }
            }
            Step::Fault(ref fault) => self.term.fault(fault),
            Step::FocusSession(n) => self.term.click(usize::from(n)),
            Step::Stray { n, shape } => self.stray(n, shape),
            Step::Events { slot, ref shape } => self.events(slot, shape),
            Step::Age { slot, secs } => self.age(slot, secs),
            Step::Snapshot { slot, ref text } => self.snapshot(slot, text),
            Step::Zone(n) => self.zone.set(n),
            Step::Restart => self.restart()?,
            Step::Clear { slot } => self.clear_session(slot),
        }
        self.tick(self.now + TICK_MS)
    }

    fn start_session(&mut self, slot: u8, name: u8) {
        self.names[usize::from(slot)] = Some(name);
        self.dead.borrow_mut().remove(&payload::pid(slot));
        let text = self.session_text(slot, "idle", self.now.saturating_sub(5_000));
        Case::put(&self.session_path(slot), text.as_bytes(), false);
        self.hook_event(slot, Ev::Start);
    }

    /// `/clear` in the session of `slot`: the process stays, its session file takes a new id and
    /// that session starts with source `clear`. A slot nothing was started in has no session.
    fn clear_session(&mut self, slot: u8) {
        if self.names[usize::from(slot)].is_none() {
            return;
        }
        payload::clear_id(slot);
        let text = self.session_text(slot, "idle", self.now.saturating_sub(5_000));
        Case::put(&self.session_path(slot), text.as_bytes(), false);
        self.hook_event(slot, Ev::Clear);
    }

    fn hook_event(&mut self, slot: u8, ev: Ev) {
        match ev {
            Ev::Permission => self.tool[usize::from(slot)] = "Bash",
            Ev::Question => {
                self.tool[usize::from(slot)] = "AskUserQuestion";
                self.asked += 1;
                self.asking[usize::from(slot)] = self.asked;
            }
            Ev::Plan => self.tool[usize::from(slot)] = "ExitPlanMode",
            _ => {}
        }
        if ev == Ev::Prompt && self.names[usize::from(slot)].is_some() {
            let text = self.session_text(slot, "busy", self.now);
            Case::put(&self.session_path(slot), text.as_bytes(), false);
        }
        if ev == Ev::Stop && self.names[usize::from(slot)].is_some() {
            self.stop_file(slot);
        }
        let transcript = self
            .paths
            .projects_dir()
            .join(payload::transcript_rel(slot, self.name_of(slot)));
        let bytes = payload::hook(
            slot,
            ev,
            &transcript.display().to_string(),
            self.tool[usize::from(slot)],
            self.name_of(slot),
            &format!("toolu_{slot}_{}", self.asking[usize::from(slot)]),
        );
        self.hook(&bytes);
    }

    /// Claude Code turns a session file from busy to idle once a turn's `Stop` hooks are done.
    /// A file that is gone, damaged or not busy is left alone.
    fn stop_file(&self, slot: u8) {
        let path = self.session_path(slot);
        let busy = fs::read_to_string(&path)
            .ok()
            .and_then(|text| parse_session(&text))
            .is_some_and(|f| f.status == Some(SessionStatus::Busy));
        if busy {
            let text = self.session_text(slot, "idle", self.now);
            Case::put(&path, text.as_bytes(), false);
        }
    }

    fn rewrite_file(&self, slot: u8, kind: FileKind) {
        let bytes = match kind {
            FileKind::Busy => self.session_text(slot, "busy", self.now).into_bytes(),
            FileKind::Idle => self.session_text(slot, "idle", self.now).into_bytes(),
            FileKind::Torn(seed) => {
                let text = self.session_text(slot, "busy", self.now);
                payload::torn(&text, seed).into_bytes()
            }
            FileKind::Garbage(seed) => payload::noise(seed, 120),
        };
        Case::put(&self.session_path(slot), &bytes, false);
    }

    pub(super) fn set_dir(&self, mode: DirMode) {
        let state = &self.paths.state_dir;
        if state.is_file() {
            match fs::remove_file(state) {
                Ok(()) | Err(_) => {}
            }
        }
        match mode {
            DirMode::IsFile => {
                match fs::remove_dir_all(state) {
                    Ok(()) | Err(_) => {}
                }
                match fs::write(state, b"not a directory") {
                    Ok(()) | Err(_) => {}
                }
            }
            DirMode::Normal | DirMode::ReadOnly => {
                match fs::create_dir_all(state) {
                    Ok(()) | Err(_) => {}
                }
                let bits = if mode == DirMode::Normal {
                    0o700
                } else {
                    0o500
                };
                match fs::set_permissions(state, fs::Permissions::from_mode(bits)) {
                    Ok(()) | Err(_) => {}
                }
            }
        }
    }
}
