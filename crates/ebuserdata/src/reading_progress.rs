// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The days of a devotional or reading plan that a reader has read, for each work. A day is a date of the Gregorian
//! calendar with its year, so each year is read afresh; the app turns its own calendar's dates into it. The file is the one
//! PocketSword kept before (`EBReadingProgress.json`):
//!
//! ```json
//! { "modules" : { "MCheyne" : [ "2026-11-10", "2026-11-11" ] }, "version" : 1 }
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::date;
use crate::saving::{self, Error, Found, ReadError};

/// The version of the file this library reads and writes.
pub const CURRENT_VERSION: i64 = 1;

/// A date of the Gregorian calendar, in the years 1 to 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// The day, when there is one of that year, month and day.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Day> {
        let (y, m, d) = (i64::from(year), i64::from(month), i64::from(day));
        let real = (1..=9999).contains(&year) && (1..=12).contains(&month) && day >= 1;
        (real && date::civil(date::days(y, m, d)) == (y, m, d)).then_some(Day { year, month, day })
    }

    /// Reads `2026-11-10`.
    pub fn parse(text: &str) -> Option<Day> {
        let field = |from: usize, to: usize| -> Option<u32> {
            let digits = text.get(from..to)?;
            digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok())?
        };
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        Day::new(field(0, 4)? as i32, field(5, 7)?, field(8, 10)?)
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The file's contents. Each day is read on its own, so that a day that cannot be read is all that is lost.
#[derive(Serialize, Deserialize)]
struct Contents {
    modules: BTreeMap<String, Vec<String>>,
    version: i64,
}

/// The days read of each work, in a file. A work with no day read is not in it.
pub fn read(bytes: &[u8]) -> Result<BTreeMap<String, BTreeSet<Day>>, ReadError> {
    let contents: Contents = saving::read(bytes, CURRENT_VERSION)?;
    let modules = contents.modules.into_iter().filter_map(|(module, days)| {
        let days: BTreeSet<Day> = days.iter().filter_map(|text| Day::parse(text)).collect();
        (!days.is_empty()).then_some((module, days))
    });
    Ok(modules.collect())
}

/// The file, each work's days in order.
pub fn write(modules: &BTreeMap<String, BTreeSet<Day>>) -> Vec<u8> {
    let modules = modules.iter().filter(|(_, days)| !days.is_empty());
    let modules = modules.map(|(module, days)| (module.clone(), days.iter().map(Day::to_string).collect()));
    saving::write(&Contents { modules: modules.collect(), version: CURRENT_VERSION })
}

/// The reading progress: the days read of each work, kept in a file. Every change is written before it counts.
pub struct ReadingProgress {
    path: PathBuf,
    modules: BTreeMap<String, BTreeSet<Day>>,
    read_only: bool,
}

impl ReadingProgress {
    /// Opens the reading progress in `path`; none there, none are read. A file that is not one of reading progress is kept beside its place
    /// (`<name>-unreadable.json`) and they start again; a newer app's file is left as it is (`read_only`). A file that is
    /// there but cannot be read just now (a device still locked) is an error, so that nothing is written over it.
    pub fn open(path: &Path) -> Result<ReadingProgress, Error> {
        let mut reading_progress = ReadingProgress { path: path.into(), modules: BTreeMap::new(), read_only: false };
        match saving::open(path, read)? {
            Found::Read(modules) => reading_progress.modules = modules,
            Found::Nothing => {}
            Found::Newer => reading_progress.read_only = true,
        }
        Ok(reading_progress)
    }

    /// Whether the file came from a newer app: it is not read, and nothing is saved over it.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn is_read(&self, module: &str, day: Day) -> bool {
        self.modules.get(module).is_some_and(|days| days.contains(&day))
    }

    /// The days of `module` read, in order.
    pub fn days(&self, module: &str) -> Vec<Day> {
        self.modules.get(module).map(|days| days.iter().copied().collect()).unwrap_or_default()
    }

    pub fn count(&self, module: &str) -> usize {
        self.modules.get(module).map_or(0, BTreeSet::len)
    }

    fn save(&mut self, modules: BTreeMap<String, BTreeSet<Day>>) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        saving::save(&self.path, &write(&modules))?;
        self.modules = modules;
        Ok(())
    }

    /// Marks a day of `module` read or not. True when that changed it; a day already so is not written again.
    pub fn set_read(&mut self, module: &str, day: Day, read: bool) -> Result<bool, Error> {
        if Day::new(day.year, day.month, day.day).is_none() {
            return Err(Error::Argument(format!("not a day: {day}")));
        }
        if self.is_read(module, day) == read {
            return Ok(false);
        }
        let mut modules = self.modules.clone();
        let days = modules.entry(module.into()).or_default();
        if read {
            days.insert(day);
        } else {
            days.remove(&day);
            if days.is_empty() {
                modules.remove(module);
            }
        }
        self.save(modules)?;
        Ok(true)
    }

    /// Forgets every day read of `module`, so that it can be read again from the start. True when there were any.
    pub fn clear(&mut self, module: &str) -> Result<bool, Error> {
        if !self.modules.contains_key(module) {
            return Ok(false);
        }
        let mut modules = self.modules.clone();
        modules.remove(module);
        self.save(modules)?;
        Ok(true)
    }
}
