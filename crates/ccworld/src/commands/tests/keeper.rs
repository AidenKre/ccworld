//! Tests for the built-in keeper in a run of the fleet: its files and what the settings screen
//! shows of it.

use super::*;
use crate::sys::read_capped;

#[test]
fn default_profile_files_are_written_at_the_first_start_and_never_over_an_edit() {
    let w = World::new();
    let claude = w.dir.path().join(".config/ccworld/keeper/CLAUDE.md");
    let read = || read_capped(&claude, 64 * 1024).unwrap().unwrap();
    run_on_terminal(&w, &script(quit_after_one_tick()));
    let shipped = read();
    assert!(shipped.starts_with("# Lighthouse keeper"), "{shipped}");
    fs::write(&claude, "mine").unwrap();
    run_on_terminal(&w, &script(quit_after_one_tick()));
    assert_eq!(read(), "mine");
}

#[test]
fn default_profile_files_are_not_written_when_the_settings_name_another_directory() {
    let w = World::new();
    w.dir.write(
        ".config/ccworld/settings.json",
        r#"{"keeper":{"dir":"/srv/agent"}}"#,
    );
    run_on_terminal(&w, &script(quit_after_one_tick()));
    assert!(!w.dir.path().join(".config/ccworld/keeper").exists());
}

#[test]
fn default_profile_directory_is_what_the_settings_screen_of_a_run_shows() {
    let w = World::new();
    // Eight quiet reads between opening the screen and closing it, so that frames are drawn
    // with it open; the last `q` quits.
    let key = |c| vec![Input::Key(Key::Char(c))];
    let mut inputs = vec![key('s')];
    inputs.extend(std::iter::repeat_n(vec![], 8));
    inputs.extend([key('q'), key('q')]);
    let shared = script(inputs);
    // The smallest window the settings screen is drawn in.
    shared.term.borrow_mut().size = (136, 40);
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
    // A clock that moves on at every reading, so that more than one frame is drawn.
    let time = Cell::new(1_700_000_000_000);
    let clock = || {
        time.set(time.get() + 100);
        time.get()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
        env: w.env(),
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    assert_eq!(run_args(&[], &mut ctx), 0);
    let term = shared.term.borrow();
    let shown = term.frames.iter().any(|frame| {
        let line = |row| -> String {
            (0..frame.cols())
                .filter_map(|col| match frame.get(col, row) {
                    Some(ccworld_term::Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect()
        };
        let want = "dir             ~/.config/ccworld/keeper";
        (0..frame.rows()).any(|row| line(row).contains(want))
    });
    assert!(shown);
}

/// The scripted terminal, which presses `o` and then Enter, and `q` only once a frame says what
/// became of them: shows one of `answers`.
#[derive(Clone)]
struct Waits {
    shared: Shared,
    polls: Rc<Cell<u32>>,
    answers: Vec<String>,
}

pub(super) fn shows(frame: &ccworld_term::Frame, want: &str) -> bool {
    (0..frame.rows()).any(|row| {
        let line: String = (0..frame.cols())
            .filter_map(|col| match frame.get(col, row) {
                Some(ccworld_term::Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .collect();
        line.contains(want)
    })
}

impl Terminal for Waits {
    fn size(&self) -> (u16, u16) {
        self.shared.size()
    }

    fn caps(&self) -> ccworld_term::Caps {
        self.shared.caps()
    }

    fn poll_input(&mut self, _: std::time::Duration) -> Vec<Input> {
        let polls = self.polls.get() + 1;
        self.polls.set(polls);
        let answered = self
            .shared
            .term
            .borrow()
            .frames
            .last()
            .is_some_and(|f| self.answers.iter().any(|want| shows(f, want)));
        // The cap ends a run that never answers, and the assertion then fails it.
        if answered || polls > 5_000 {
            return vec![Input::Key(Key::Char('q'))];
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        match polls {
            2 => vec![Input::Key(Key::Char('o'))],
            3 => vec![Input::Key(Key::Enter)],
            _ => vec![],
        }
    }

    fn present(&mut self, frame: &ccworld_term::Frame) -> io::Result<()> {
        self.shared.present(frame)
    }

    fn notify(&mut self, n: &ccworld_term::Notification) -> io::Result<()> {
        self.shared.notify(n)
    }

    fn focus_session(&mut self, pid: u32) {
        self.shared.focus_session(pid);
    }

    fn request_focused(&mut self, pids: &[u32]) {
        self.shared.request_focused(pids);
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        None
    }
}

/// A run of the fleet in which `o` and then Enter are pressed once and the run ends when a frame shows one of
/// `answers`; returns the terminal, with every frame drawn.
pub(super) fn open_keeper_until(w: &World, answers: &[&str]) -> Shared {
    let waits = Waits {
        shared: script(vec![]),
        polls: Rc::default(),
        answers: answers.iter().map(ToString::to_string).collect(),
    };
    waits.shared.term.borrow_mut().size = (136, 40);
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(waits.clone())) };
    // A clock that moves on at every reading, so that ticks keep coming.
    let time = Cell::new(1_700_000_000_000);
    let clock = || {
        time.set(time.get() + 100);
        time.get()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
        // No terminal to command is named here, so no tab can be opened.
        env: w.env(),
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::from("/opt/bin/ccworld"),
        uid: w.uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    assert_eq!(run_args(&[], &mut ctx), 0);
    assert!(waits.polls.get() <= 5_000, "no answer was shown");
    waits.shared.clone()
}

#[test]
fn the_keeper_key_in_a_run_of_the_fleet_says_why_it_cannot_open_a_tab_here() {
    let w = World::new();
    let want = format!("keeper not opened: {}", ccworld_term::Reason::Unsupported);
    let shared = open_keeper_until(&w, &[&want]);
    let term = shared.term.borrow();
    assert!(term.frames.last().is_some_and(|f| shows(f, &want)));
}
