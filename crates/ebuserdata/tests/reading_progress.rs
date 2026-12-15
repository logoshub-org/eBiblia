// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The reading progress: its rules, from the cases of PocketSword's own tests of its earlier Swift code (Shared/Reader's
//! `EBDevotionalProgress`), its file, and the store over a real folder. `reading-progress-written-by-swift.json` and
//! `reading-progress-empty.json` were written by that code.

use ebuserdata::reading_progress::*;
use ebuserdata::{Error, ReadError};
use std::fs;
use std::path::PathBuf;

const WRITTEN: &[u8] = include_bytes!("fixtures/reading-progress-written-by-swift.json");
const EMPTY: &[u8] = include_bytes!("fixtures/reading-progress-empty.json");

fn day(text: &str) -> Day {
    Day::parse(text).expect(text)
}

/// A folder of its own for a test, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebuserdata-days-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("EBReadingProgress.json")
}

#[test]
fn a_day_is_a_gregorian_date_written_as_the_file_has_it() {
    assert_eq!(Day::new(2026, 11, 10).unwrap().to_string(), "2026-11-10");
    assert_eq!(Day::new(999, 1, 9).unwrap().to_string(), "0999-01-09");
    assert_eq!(day("2024-02-29"), Day { year: 2024, month: 2, day: 29 });
    for wrong in [
        "",
        "2026-11-1",
        "2026/11/10",
        "2026-13-01",
        "2026-02-29",
        "2026-11-00",
        "0000-01-01",
        "+026-11-10",
        "2026-11-10 ",
    ] {
        assert_eq!(Day::parse(wrong), None, "{wrong}");
    }
    assert_eq!(Day::new(2026, 4, 31), None);
    assert_eq!(Day::new(10_000, 1, 1), None);
}

#[test]
fn a_day_read_in_one_year_is_not_read_the_next() {
    let path = scratch("year");
    let mut days = ReadingProgress::open(&path).unwrap();
    assert!(days.set_read("MCheyne", day("2026-11-10"), true).unwrap());
    assert!(days.is_read("MCheyne", day("2026-11-10")));
    assert!(!days.is_read("MCheyne", day("2027-11-10")), "days are kept per year");
    assert!(!days.is_read("Spurgeon", day("2026-11-10")), "and per work");
    assert_eq!(days.count("MCheyne"), 1);
    assert!(ReadingProgress::open(&path).unwrap().is_read("MCheyne", day("2026-11-10")), "kept as it was changed");
}

#[test]
fn marking_a_day_as_it_is_changes_nothing_and_unread_removes_the_day_and_an_empty_work() {
    let path = scratch("unread");
    let mut days = ReadingProgress::open(&path).unwrap();
    assert!(!days.set_read("M", day("2026-01-01"), false).unwrap());
    assert!(!path.exists(), "nothing changed, nothing written");
    days.set_read("M", day("2026-01-01"), true).unwrap();
    assert!(!days.set_read("M", day("2026-01-01"), true).unwrap());
    assert!(days.set_read("M", day("2026-01-01"), false).unwrap());
    assert_eq!(days.count("M"), 0);
    assert_eq!(fs::read(&path).unwrap(), EMPTY, "no work left in the file");
}

#[test]
fn clearing_a_work_forgets_its_days_and_no_other() {
    let mut days = ReadingProgress::open(&scratch("clear")).unwrap();
    days.set_read("C365", day("2026-01-02"), true).unwrap();
    days.set_read("C365", day("2026-01-01"), true).unwrap();
    days.set_read("Daily", day("2026-01-01"), true).unwrap();
    assert_eq!(days.days("C365"), [day("2026-01-01"), day("2026-01-02")], "in order");
    assert!(days.clear("C365").unwrap());
    assert!(!days.clear("C365").unwrap());
    assert_eq!(days.count("C365"), 0);
    assert!(!days.is_read("C365", day("2026-01-01")));
    assert!(days.is_read("Daily", day("2026-01-01")), "another work keeps its days");
}

#[test]
fn a_day_that_is_not_one_is_refused() {
    let mut days = ReadingProgress::open(&scratch("wrong")).unwrap();
    let wrong = Day { year: 2026, month: 2, day: 30 };
    assert!(matches!(days.set_read("M", wrong, true), Err(Error::Argument(_))));
}

#[test]
fn the_file_the_apps_wrote_is_read_and_written_back_the_same() {
    let modules = read(WRITTEN).unwrap();
    assert_eq!(modules.len(), 2);
    assert_eq!(modules["MCheyne"].iter().map(Day::to_string).collect::<Vec<_>>(), ["2026-11-10", "2026-11-11"]);
    assert_eq!(write(&modules), WRITTEN);
    assert_eq!(read(EMPTY).unwrap().len(), 0);
    assert_eq!(write(&Default::default()), EMPTY);
}

#[test]
fn a_day_that_cannot_be_read_is_all_that_is_lost() {
    let text = r#"{"version": 1, "modules": {"A": ["2026-11-10", "someday", "2026-02-30"], "B": ["never"], "C": []}}"#;
    let modules = read(text.as_bytes()).unwrap();
    assert_eq!(modules.keys().collect::<Vec<_>>(), ["A"]);
    assert_eq!(modules["A"].len(), 1);
}

#[test]
fn a_newer_file_is_not_read_and_what_is_not_reading_progress_is_unreadable() {
    assert_eq!(read(br#"{"version": 2, "modules": {}}"#), Err(ReadError::Newer(2)));
    for text in
        ["", "[]", "{}", r#"{"version":1}"#, r#"{"version":1,"modules":[]}"#, r#"{"version":1,"modules":{"A":[1]}}"#]
    {
        assert!(matches!(read(text.as_bytes()), Err(ReadError::Unreadable(_))), "{text}");
    }
}

#[test]
fn a_newer_file_is_left_alone_and_an_unreadable_one_set_aside() {
    let path = scratch("newer");
    let newer = br#"{"version": 2, "modules": {"A": ["2026-11-10"]}}"#;
    fs::write(&path, newer).unwrap();
    let mut days = ReadingProgress::open(&path).unwrap();
    assert!(days.read_only());
    assert!(matches!(days.set_read("A", day("2026-11-11"), true), Err(Error::ReadOnly)));
    assert_eq!(fs::read(&path).unwrap(), newer);

    let path = scratch("unreadable");
    fs::write(&path, b"[]").unwrap();
    let days = ReadingProgress::open(&path).unwrap();
    assert!(!days.read_only() && days.count("A") == 0);
    assert_eq!(fs::read(path.with_file_name("EBReadingProgress-unreadable.json")).unwrap(), b"[]");
}
