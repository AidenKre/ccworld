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
