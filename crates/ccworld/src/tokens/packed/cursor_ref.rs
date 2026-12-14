//! A cursor read where it is settled, without copying its ids.
//!
//! Must not know: how the blocks it points into are laid out.

use std::borrow::Cow;

use crate::tokens::{Cursor, IdSet, Position, Starter, StreamState};

/// A cursor read where it is held, without copying its ids when they are in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorRef<'a> {
    /// [`Position::ino`].
    pub ino: u64,
    /// [`Position::len`].
    pub len: u64,
    /// [`Position::mtime_ms`].
    pub mtime_ms: u64,
    /// [`Position::offset`].
    pub offset: u64,
    /// [`Position::stream`].
    pub stream: StreamState,
    /// [`Position::started`].
    pub started: [Starter; 2],
    /// [`Position::session`].
    pub session: &'a str,
    /// [`Cursor::ids`], in ascending order.
    pub ids: Cow<'a, [u64]>,
    /// [`Cursor::last_counted`].
    pub last_counted: Option<u64>,
}

impl<'a> From<&'a Cursor> for CursorRef<'a> {
    fn from(c: &'a Cursor) -> CursorRef<'a> {
        let at = &c.at;
        CursorRef {
            ino: at.ino,
            len: at.len,
            mtime_ms: at.mtime_ms,
            offset: at.offset,
            stream: at.stream,
            started: at.started,
            session: &at.session,
            ids: Cow::Borrowed(&c.ids),
            last_counted: c.last_counted,
        }
    }
}

impl CursorRef<'_> {
    /// The cursor, with a block of its own for its ids.
    pub fn to_cursor(&self) -> Cursor {
        Cursor {
            at: Position {
                ino: self.ino,
                len: self.len,
                mtime_ms: self.mtime_ms,
                offset: self.offset,
                stream: self.stream,
                started: self.started,
                session: self.session.to_string(),
            },
            ids: self.ids.iter().copied().collect::<IdSet>(),
            last_counted: self.last_counted,
        }
    }
}
