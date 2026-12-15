// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The places a reader has read: each chapter and verse shown, with the work it was shown in, most recent first.
//!
//! ```json
//! { "entries" : [ { "date" : "2027-01-15T08:00:00Z", "module" : "KJV", "ref" : "John.3.16" } ], "version" : 1 }
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::date;
use crate::saving::{self, Error, Found, ReadError};
use crate::Reference;

/// The version of the file this library reads and writes.
pub const CURRENT_VERSION: i64 = 1;
/// The most places the history keeps.
pub const MAX_ENTRIES: usize = 100;

/// One place in the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub reference: Reference,
    /// The work it was read in, by its name; none in an entry an earlier app wrote without one.
    pub module: Option<String>,
    /// When it was read, in seconds since 1970; none when it is not known.
    pub date: Option<i64>,
}

impl Entry {
    pub fn new(reference: Reference, module: Option<&str>, date: Option<i64>) -> Entry {
        Entry { reference, module: module.filter(|m| !m.is_empty()).map(Into::into), date }
    }

    /// Whether this is the place `reference` in `module`: an entry without a work is the place in any.
    fn is(&self, reference: &Reference, module: Option<&str>) -> bool {
        self.reference == *reference && (self.module.is_none() || module.is_none() || self.module.as_deref() == module)
    }
}

/// An entry as the file has it. Each field is read on its own, so that an entry that cannot be read is all that is lost.
#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module: Option<String>,
    #[serde(rename = "ref")]
    place: String,
}

#[derive(Serialize, Deserialize)]
struct Contents {
    entries: Vec<Stored>,
    version: i64,
}

/// The entries in a file, mended (`mend`).
pub fn read(bytes: &[u8]) -> Result<Vec<Entry>, ReadError> {
    let contents: Contents = saving::read(bytes, CURRENT_VERSION)?;
    let entries = contents.entries.into_iter().filter_map(|stored| {
        let reference = Reference::parse(&stored.place)?;
        Some(Entry::new(reference, stored.module.as_deref(), stored.date.as_deref().and_then(date::read)))
    });
    Ok(mend(entries.collect()))
}

pub fn write(entries: &[Entry]) -> Vec<u8> {
    let entries = entries.iter().map(|entry| Stored {
        date: entry.date.map(date::write),
        module: entry.module.clone(),
        place: entry.reference.to_string(),
    });
    saving::write(&Contents { entries: entries.collect(), version: CURRENT_VERSION })
}

/// Puts right what a list may hold that the history would not: a place a second time (the first stays), and more than
/// `MAX_ENTRIES` (the oldest go).
fn mend(entries: Vec<Entry>) -> Vec<Entry> {
    let mut kept: Vec<Entry> = Vec::with_capacity(entries.len().min(MAX_ENTRIES));
    for entry in entries {
        if kept.len() == MAX_ENTRIES {
            break;
        }
        if !kept.iter().any(|k| k.is(&entry.reference, entry.module.as_deref())) {
            kept.push(entry);
        }
    }
    kept
}

/// A reader's history, kept in a file. Every change is written before it counts.
pub struct History {
    path: PathBuf,
    entries: Vec<Entry>,
    read_only: bool,
}

impl History {
    /// Opens the history in `path`; none there, it starts empty. A file that is not a history is kept beside its place
    /// (`<name>-unreadable.json`) and it starts again; a newer app's file is left as it is (`read_only`). A file that is
    /// there but cannot be read just now (a device still locked) is an error, so that nothing is written over it.
    pub fn open(path: &Path) -> Result<History, Error> {
        let mut history = History { path: path.into(), entries: Vec::new(), read_only: false };
        match saving::open(path, read)? {
            Found::Read(entries) => history.entries = entries,
            Found::Nothing => {}
            Found::Newer => history.read_only = true,
        }
        Ok(history)
    }

    /// Whether the file came from a newer app: it is not read, and nothing is saved over it.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// Most recent first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn save(&mut self, entries: Vec<Entry>) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        saving::save(&self.path, &write(&entries))?;
        self.entries = entries;
        Ok(())
    }

    /// The reader is at `reference` in `module`, at `now`: it goes to the top. The same place in the same work moves up and
    /// is not repeated (an entry without a work is the place in any); past `MAX_ENTRIES`, the oldest goes.
    pub fn add(&mut self, reference: Reference, module: Option<&str>, now: i64) -> Result<(), Error> {
        if !reference.is_valid() {
            return Err(Error::Argument(format!("not a place: {reference}")));
        }
        let mut entries = self.entries.clone();
        entries.retain(|entry| !entry.is(&reference, module));
        entries.insert(0, Entry::new(reference, module, Some(now)));
        entries.truncate(MAX_ENTRIES);
        self.save(entries)
    }

    /// Removes the entry at `index` (0 the most recent).
    pub fn remove(&mut self, index: usize) -> Result<(), Error> {
        if index >= self.entries.len() {
            return Err(Error::Argument(format!("no entry {index}")));
        }
        let mut entries = self.entries.clone();
        entries.remove(index);
        self.save(entries)
    }

    pub fn clear(&mut self) -> Result<(), Error> {
        self.save(Vec::new())
    }
}
