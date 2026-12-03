//! Session renames on disk, in `$STATE/names.json`: read as untrusted, kept for 30 days after
//! a session was last seen, written whole and privately.
//!
//! Must not know: display rules.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;

use ccworld_json::write::quote;
use ccworld_json::{Value, parse};

use crate::model::names::MAX_NAME;
use crate::sys::{read_capped, write_atomic};
use crate::text::{clean, truncate};

/// The largest `names.json` that is read; a bigger file is treated as empty.
pub const MAX_FILE: u64 = 256 * 1024;

/// How long a rename is kept after its session was last seen, in milliseconds.
pub const KEEP_MS: u64 = 30 * 24 * 3600 * 1000;

/// The most characters in a session id.
const MAX_ID: usize = 128;

/// Rename and last-seen time by session id.
type Entries = BTreeMap<String, (String, u64)>;

/// The renames, each with the time its session was last seen.
pub struct NamesFile {
    path: PathBuf,
    entries: Entries,
}

/// Whether `id` is a safe session id: 1 to 128 of `A-Za-z0-9_-`.
fn valid_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A name as kept: cleaned and cut; `None` when nothing is left.
fn tidy(name: &str) -> Option<String> {
    let c = truncate(clean(name).trim(), MAX_NAME);
    (!c.is_empty()).then_some(c)
}

/// The valid renames in `text`; `None` when it is not JSON at all.
fn parse_entries(text: &str) -> Option<Entries> {
    let mut entries = BTreeMap::new();
    let root = parse(text).ok()?;
    for (id, v) in root
        .get("names")
        .and_then(Value::as_object)
        .unwrap_or_default()
    {
        let name = v.get("name").and_then(Value::as_str).and_then(tidy);
        if let (true, Some(name)) = (valid_id(id), name) {
            let seen = v.get("seen").and_then(Value::as_u64).unwrap_or(0);
            entries.insert(id.clone(), (name, seen));
        }
    }
    Some(entries)
}

fn render(entries: &Entries) -> String {
    let body: Vec<String> = entries
        .iter()
        .map(|(id, (name, seen))| {
            format!("{}:{{\"name\":{},\"seen\":{seen}}}", quote(id), quote(name))
        })
        .collect();
    format!("{{\"v\":1,\"names\":{{{}}}}}", body.join(","))
}

impl NamesFile {
    /// Reads `path`; a missing, unreadable, invalid or oversized file gives no names.
    pub fn load(path: PathBuf) -> NamesFile {
        let entries = match read_capped(&path, MAX_FILE) {
            Ok(Some(text)) => parse_entries(&text).unwrap_or_default(),
            _ => BTreeMap::new(),
        };
        NamesFile { path, entries }
    }

    /// The rename of session `id`.
    pub fn get(&self, id: &str) -> Option<&str> {
        self.entries.get(id).map(|(n, _)| n.as_str())
    }

    /// Every rename by session id.
    pub fn all(&self) -> BTreeMap<String, String> {
        self.entries
            .iter()
            .map(|(id, (n, _))| (id.clone(), n.clone()))
            .collect()
    }

    /// Renames `id` (`None`, or a name with nothing left after cleaning, removes the rename)
    /// and saves. If the save fails the names in memory stay as they were.
    pub fn set(&mut self, id: &str, name: Option<&str>, now_ms: u64) -> io::Result<()> {
        if !valid_id(id) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let name = name.and_then(tidy);
        self.merge(|next| {
            match name {
                Some(n) => next.insert(id.to_string(), (n, now_ms)),
                None => next.remove(id),
            };
            true
        })
    }

    /// Moves the rename of `from` to `to`, as when `/clear` gives a session a new id, and
    /// saves. Nothing happens if `from` has none.
    pub fn carry(&mut self, from: &str, to: &str, now_ms: u64) -> io::Result<()> {
        if !valid_id(to) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // The disk copy decides; ours only covers a rename the file has not got yet.
        let ours = self.entries.get(from).cloned();
        self.merge(|next| {
            let Some((name, _)) = next.remove(from).or(ours) else {
                return false;
            };
            next.insert(to.to_string(), (name, now_ms));
            true
        })
    }

    /// Marks the `live` sessions as seen now, drops renames unseen for [`KEEP_MS`] or more,
    /// and saves.
    pub fn touch_and_save(&mut self, live: &[String], now_ms: u64) -> io::Result<()> {
        self.merge(|next| {
            for (id, (_, seen)) in &mut *next {
                // A stamp in the future (a hand edit) would never age out; it starts aging now.
                if live.contains(id) || *seen > now_ms {
                    *seen = now_ms;
                }
            }
            next.retain(|_, (_, seen)| now_ms - *seen < KEEP_MS);
            true
        })
    }

    /// Applies `change` to what is on disk now, not to this process's copy, so that another
    /// instance's renames survive, and saves. A file that is there but is not JSON is left
    /// alone and the call fails, as it does for a file that is too big, not UTF-8 or not a
    /// regular file; only a missing file starts empty. `change` says whether it changed anything;
    /// if not, nothing is written.
    fn merge(&mut self, change: impl FnOnce(&mut Entries) -> bool) -> io::Result<()> {
        let mut next = match read_capped(&self.path, MAX_FILE)? {
            Some(text) => parse_entries(&text).ok_or(io::ErrorKind::InvalidData)?,
            None => match fs::metadata(&self.path) {
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                    BTreeMap::new()
                }
                Err(e) => return Err(e),
                Ok(_) => return Err(ErrorKind::InvalidData.into()),
            },
        };
        if !change(&mut next) {
            return Ok(());
        }
        self.commit(next)
    }

    /// Writes `next` and, only if that worked, makes it the current names.
    fn commit(&mut self, next: Entries) -> io::Result<()> {
        write_atomic(&self.path, render(&next).as_bytes(), 0o600)?;
        self.entries = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
