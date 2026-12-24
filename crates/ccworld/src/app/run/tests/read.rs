//! What the loop's tests read off a frame or an app, and the notice they hold back.
//!
//! Must not know: what a test asserts.

use ccworld_term::Frame;

use crate::app::state::App;
use crate::model::notify::{Notice, NoticeKind};
use crate::model::types::{Activity, BlockReason};

pub(super) fn row0(frame: &Frame) -> String {
    let text: String = (0..frame.cols())
        .filter_map(|c| match frame.get(c, 0)? {
            // The picture's own cells (blocks and octants) read as blanks.
            ccworld_term::Cell::Glyph { ch, .. } | ccworld_term::Cell::Scaled { ch, .. } => {
                let picture = matches!(ch, '\u{2580}'..='\u{259F}' | '\u{1CD00}'..='\u{1CDE5}');
                Some(if picture { ' ' } else { ch })
            }
            ccworld_term::Cell::Covered => None,
        })
        .collect();
    text.trim().to_owned()
}

pub(super) fn activity(app: &App, id: &str, now: u64) -> Activity {
    let ships = app.fleet.view(now).ships;
    ships.into_iter().find(|s| s.id == id).unwrap().activity
}

pub(super) fn held(pid: Option<u32>, n: u32, at: u64) -> (Notice, u64) {
    let notice = Notice {
        id: format!("ccw-{n}"),
        kind: NoticeKind::Blocked(BlockReason::Question),
        session_id: None,
        pid,
        since_ms: at,
    };
    (notice, at)
}
