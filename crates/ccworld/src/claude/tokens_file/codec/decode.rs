//! Reads the file's text a session and a file at a time: as one tree, a history of 9 MB took
//! 69 MB to load. A member that is there twice counts the last time, as `Value::get` has it,
//! while every entry of the `sessions` and `files` that count must be of the right shape.
//!
//! Must not know: where the file is, locks, what is counted.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ccworld_json::{Next, ParseError, Value, parse_with};

use super::{VERSION, read_cursor, read_session};
use crate::tokens::{Cursor, History, Ledger};

/// The history and ledger in `text`; `None` if it is not a version 1 file in every part.
pub(in super::super) fn decode(text: &str) -> Option<(History, Ledger)> {
    let (history, cursors) = read::<BTreeMap<PathBuf, Cursor>>(text)?;
    Some((history, Ledger::from_cursors(cursors)))
}

/// The history of [`decode`], refusing the same texts. Each file's cursor is checked and then
/// dropped, as a reader that counts nothing needs no ledger.
pub(in super::super) fn decode_history(text: &str) -> Option<History> {
    read::<Unkept>(text).map(|(history, _)| history)
}

/// Where cursors go that nobody wants.
#[derive(Default)]
struct Unkept;

impl Extend<(PathBuf, Cursor)> for Unkept {
    fn extend<I: IntoIterator<Item = (PathBuf, Cursor)>>(&mut self, _: I) {}
}

fn read<C: Default + Extend<(PathBuf, Cursor)>>(text: &str) -> Option<(History, C)> {
    let (mut version, mut backfill_done) = (None, None);
    let (mut sessions, mut cursors) = (None, None);
    let not_object = parse_with(text, |top| {
        top.members(|key, next| {
            match key.as_str() {
                "version" => version = Some(next.value()?),
                "backfill_done" => backfill_done = Some(next.value()?),
                "sessions" => sessions = entries(next, |id| id, read_session)?,
                "files" => cursors = entries(next, PathBuf::from, read_cursor)?,
                _ => {}
            }
            Ok(())
        })
    })
    .ok()?;
    if not_object.is_some() || version?.as_u64()? != VERSION {
        return None;
    }
    let history = History {
        backfill_done: backfill_done?.as_bool()?,
        sessions: sessions?,
    };
    Some((history, cursors?))
}

/// The entries of the object `next` is, each read by `read` and kept under `key` of its name;
/// `None` if it is no object or `read` refuses any. Refusing is not an error of the text,
/// since a later member of the same name may take this one's place.
fn entries<K, T, C: Default + Extend<(K, T)>>(
    next: Next<'_, '_>,
    key: fn(String) -> K,
    read: fn(&Value) -> Option<T>,
) -> Result<Option<C>, ParseError> {
    let mut kept = C::default();
    let mut good = true;
    let not_object = next.members(|name, value| {
        match read(&value.value()?) {
            Some(entry) => kept.extend([(key(name), entry)]),
            None => good = false,
        }
        Ok(())
    })?;
    Ok((not_object.is_none() && good).then_some(kept))
}

#[cfg(test)]
mod tests;
