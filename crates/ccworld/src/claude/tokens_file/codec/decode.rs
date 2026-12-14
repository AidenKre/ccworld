//! Reads the file through a small window, a session and a file at a time: as one text and one
//! tree, a history of 9 MB took 69 MB to load, and the text alone stays mapped after it is
//! freed. A member that is there twice counts the last time, as `Value::get` has it, while
//! every entry of the `sessions` and `files` that count must be of the right shape.
//!
//! Must not know: where the file is, locks, what is counted.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::PathBuf;

use ccworld_json::{Next, StreamError, Value, parse_stream};

use super::{VERSION, read_cursor, read_session};
use crate::tokens::{Cursor, History, Ledger, Packer, Scratch, SessionHistory};

/// The history and ledger in `reader`, of at most `max` bytes, read `window` bytes at a time;
/// `None` if it is not a version 1 file in every part. `Err` if the reader fails. The
/// ledger's ids go to room that `scratch` makes as they are read, and stay in memory when it
/// makes none.
pub(in super::super) fn decode_into(
    reader: &mut dyn Read,
    max: u64,
    window: usize,
    scratch: &dyn Fn() -> Option<Box<dyn Scratch>>,
) -> io::Result<Option<(History, Ledger)>> {
    let packer = || scratch().map_or_else(Packer::default, Packer::filed);
    Ok(read(reader, max, window, &packer)?
        .map(|(history, cursors)| (history, Ledger::settled(cursors.finish()))))
}

/// [`decode_into`] with the ids in memory.
#[cfg(test)]
pub(in super::super) fn decode_stream(
    reader: &mut dyn Read,
    max: u64,
    window: usize,
) -> io::Result<Option<(History, Ledger)>> {
    decode_into(reader, max, window, &|| None)
}

/// The history of [`decode_into`], refusing the same files. Each file's cursor is checked and then
/// dropped, as a reader that counts nothing needs no ledger.
pub(in super::super) fn history_stream(
    reader: &mut dyn Read,
    max: u64,
    window: usize,
) -> io::Result<Option<History>> {
    Ok(read(reader, max, window, &|| Unkept)?.map(|(history, _)| history))
}

/// The history and ledger in `text`, read as a file is.
#[cfg(test)]
pub(in super::super) fn decode(text: &str) -> Option<(History, Ledger)> {
    let (max, window) = (super::super::MAX_FILE, super::super::WINDOW);
    decode_stream(&mut text.as_bytes(), max, window).unwrap()
}

/// Where cursors go that nobody wants.
struct Unkept;

impl Extend<(PathBuf, Cursor)> for Unkept {
    fn extend<I: IntoIterator<Item = (PathBuf, Cursor)>>(&mut self, _: I) {}
}

fn read<C: Extend<(PathBuf, Cursor)>>(
    reader: &mut dyn Read,
    max: u64,
    window: usize,
    keeper: &dyn Fn() -> C,
) -> io::Result<Option<(History, C)>> {
    let (mut version, mut backfill_done) = (None, None);
    let (mut sessions, mut cursors) = (None, None);
    let parsed = parse_stream(reader, max, window, |top| {
        top.members(|key, next| {
            match key.as_str() {
                "version" => version = Some(next.value()?),
                "backfill_done" => backfill_done = Some(next.value()?),
                "sessions" => sessions = entries(next, |id| id, read_session, &BTreeMap::new)?,
                "files" => cursors = entries(next, PathBuf::from, read_cursor, keeper)?,
                _ => {}
            }
            Ok(())
        })
    });
    let not_object = match parsed {
        Ok(not_object) => not_object,
        Err(StreamError::Io(e)) => return Err(e),
        Err(StreamError::Text(_)) => return Ok(None),
    };
    Ok(shaped(
        not_object.is_some(),
        version,
        backfill_done,
        sessions,
        cursors,
    ))
}

fn shaped<C>(
    not_object: bool,
    version: Option<Value>,
    backfill_done: Option<Value>,
    sessions: Option<BTreeMap<String, SessionHistory>>,
    cursors: Option<C>,
) -> Option<(History, C)> {
    if not_object || version?.as_u64()? != VERSION {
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
fn entries<K, T, C: Extend<(K, T)>>(
    next: Next<'_, '_>,
    key: fn(String) -> K,
    read: fn(&Value) -> Option<T>,
    keeper: &dyn Fn() -> C,
) -> Result<Option<C>, StreamError> {
    let mut kept = keeper();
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
