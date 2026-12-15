// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The reading history: its rules, from the cases of PocketSword's own tests of its earlier Swift code (Shared/Reader's
//! `EBHistoryList`), its file, and the store over a real folder.

use ebuserdata::history::*;
use ebuserdata::{Error, ReadError, Reference};
use std::fs;
use std::path::PathBuf;

const NOW: i64 = 1_800_000_000;

fn place(text: &str) -> Reference {
    Reference::parse(text).expect(text)
}

fn places(history: &History) -> Vec<String> {
    history.entries().iter().map(|e| e.reference.to_string()).collect()
}

/// A folder of its own for a test, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebuserdata-history-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("EBHistory.json")
}

fn opened(name: &str) -> History {
    History::open(&scratch(name)).unwrap()
}

#[test]
fn a_place_read_goes_to_the_top_and_the_same_place_moves_up_not_repeated() {
    let path = scratch("top");
    let mut history = History::open(&path).unwrap();
    assert!(history.entries().is_empty());
    history.add(place("John.3.16"), Some("KJV"), NOW).unwrap();
    history.add(place("Gen.1.1"), Some("KJV"), NOW + 1).unwrap();
    history.add(place("John.3.16"), Some("KJV"), NOW + 2).unwrap();
    assert_eq!(places(&history), ["John.3.16", "Gen.1.1"]);
    assert_eq!(history.entries()[0].date, Some(NOW + 2));
    assert_eq!(History::open(&path).unwrap().entries(), history.entries(), "kept as it was changed");

    history.add(place("John.3.16"), Some("ESV"), NOW + 3).unwrap();
    let modules: Vec<_> = history.entries().iter().map(|e| e.module.as_deref()).collect();
    assert_eq!(modules, [Some("ESV"), Some("KJV"), Some("KJV")], "another work is another entry");
}

#[test]
fn an_entry_without_a_work_is_the_same_place() {
    let mut history = opened("no-work");
    history.add(place("John.3.16"), None, NOW).unwrap();
    history.add(place("John.3.16"), Some("KJV"), NOW + 1).unwrap();
    assert_eq!(history.entries(), [Entry::new(place("John.3.16"), Some("KJV"), Some(NOW + 1))]);
    history.add(place("John.3.16"), None, NOW + 2).unwrap();
    assert_eq!(history.entries(), [Entry::new(place("John.3.16"), None, Some(NOW + 2))], "either way round");
    history.add(place("John.3.16"), Some(""), NOW + 3).unwrap();
    assert_eq!(history.entries()[0].module, None, "an empty work is none");
}

#[test]
fn the_history_keeps_a_hundred_and_entries_go_one_at_a_time_and_all_together() {
    let mut history = opened("full");
    for verse in (1..=MAX_ENTRIES as u32).rev() {
        history.add(Reference::new("Ps", 1, verse, verse).unwrap(), Some("KJV"), NOW).unwrap();
    }
    assert_eq!(history.entries()[0].reference.to_string(), "Ps.1.1");
    history.add(place("3John.1.2"), Some("KJV"), NOW).unwrap();
    assert_eq!(history.entries().len(), MAX_ENTRIES, "the oldest went");
    assert_eq!(history.entries()[0].reference.to_string(), "3John.1.2");
    assert_eq!(history.entries()[MAX_ENTRIES - 1].reference.to_string(), "Ps.1.99");
    history.remove(0).unwrap();
    assert_eq!(history.entries()[0].reference.to_string(), "Ps.1.1");
    assert!(matches!(history.remove(500), Err(Error::Argument(_))));
    assert_eq!(history.entries().len(), MAX_ENTRIES - 1, "a place not there changes nothing");
    history.clear().unwrap();
    assert!(history.entries().is_empty());
}

#[test]
fn a_place_that_is_not_one_is_refused() {
    let mut history = opened("wrong");
    let wrong = Reference { book: "John".into(), chapter: 0, first_verse: 1, last_verse: 1 };
    assert!(matches!(history.add(wrong, None, NOW), Err(Error::Argument(_))));
    assert!(history.entries().is_empty());
}

#[test]
fn a_file_is_mended_as_it_is_read() {
    let text = r#"{"version": 1, "entries": [
        {"ref": "John.3.16", "module": "", "date": "2027-01-15T08:00:00Z"},
        {"ref": "John.3.16", "module": "KJV"},
        {"ref": "1 Samuel.3.10", "module": "KJV"}]}"#;
    assert_eq!(
        read(text.as_bytes()).unwrap(),
        [Entry::new(place("John.3.16"), None, Some(NOW)), Entry::new(place("1 Samuel.3.10"), Some("KJV"), None)],
        "an empty work is none, and a place the second time is dropped"
    );
    let many: Vec<String> = (1..=150).map(|v| format!(r#"{{"ref": "Ps.119.{v}"}}"#)).collect();
    let text = format!(r#"{{"version": 1, "entries": [{}]}}"#, many.join(","));
    let entries = read(text.as_bytes()).unwrap();
    assert_eq!(entries.len(), MAX_ENTRIES, "past a hundred, the oldest go");
    assert_eq!(entries[MAX_ENTRIES - 1].reference.to_string(), "Ps.119.100");
}

#[test]
fn the_file_is_written_as_the_apps_write_json_and_read_back() {
    let entries =
        [Entry::new(place("John.3.16"), Some("KJV"), Some(NOW)), Entry::new(place("Song of Solomon.2.4"), None, None)];
    let text = String::from_utf8(write(&entries)).unwrap();
    assert_eq!(
        text,
        r#"{
  "entries" : [
    {
      "date" : "2027-01-15T08:00:00Z",
      "module" : "KJV",
      "ref" : "John.3.16"
    },
    {
      "ref" : "Song of Solomon.2.4"
    }
  ],
  "version" : 1
}"#
    );
    assert_eq!(read(text.as_bytes()).unwrap(), entries);
    assert_eq!(String::from_utf8(write(&[])).unwrap(), "{\n  \"entries\" : [\n\n  ],\n  \"version\" : 1\n}");
}

#[test]
fn an_entry_that_cannot_be_read_is_all_that_is_lost() {
    let text = r#"{"version": 1, "entries": [
        {"ref": "John.3.16", "date": "yesterday", "module": "KJV"},
        {"ref": "not a place"},
        {"ref": "Gen.1.1", "extra": 1}]}"#;
    let entries = read(text.as_bytes()).unwrap();
    assert_eq!(entries, [Entry::new(place("John.3.16"), Some("KJV"), None), Entry::new(place("Gen.1.1"), None, None)]);
}

#[test]
fn a_newer_file_is_not_read_and_what_is_not_a_history_is_unreadable() {
    assert_eq!(read(br#"{"version": 2, "entries": [{"new": 1}]}"#), Err(ReadError::Newer(2)));
    for text in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"version":1}"#,
        r#"{"version":0,"entries":[]}"#,
        r#"{"version":1,"entries":[{"date":"x"}]}"#,
    ] {
        assert!(matches!(read(text.as_bytes()), Err(ReadError::Unreadable(_))), "{text}");
    }
}

#[test]
fn a_newer_file_is_left_alone_and_an_unreadable_one_set_aside() {
    let path = scratch("newer");
    let newer = br#"{"version": 2, "entries": []}"#;
    fs::write(&path, newer).unwrap();
    let mut history = History::open(&path).unwrap();
    assert!(history.read_only());
    assert!(matches!(history.add(place("John.3.16"), Some("KJV"), NOW), Err(Error::ReadOnly)));
    assert!(matches!(history.clear(), Err(Error::ReadOnly)));
    assert_eq!(fs::read(&path).unwrap(), newer);

    let path = scratch("unreadable");
    fs::write(&path, b"not json").unwrap();
    let mut history = History::open(&path).unwrap();
    assert!(!history.read_only() && history.entries().is_empty());
    assert_eq!(fs::read(path.with_file_name("EBHistory-unreadable.json")).unwrap(), b"not json");
    history.add(place("John.3.16"), Some("KJV"), NOW).unwrap();
    assert_eq!(History::open(&path).unwrap().entries().len(), 1);
}

#[test]
fn a_change_that_cannot_be_written_changes_nothing() {
    let path = scratch("unwritable");
    let mut history = History::open(&path).unwrap();
    history.add(place("John.3.16"), Some("KJV"), NOW).unwrap();
    fs::create_dir(path.with_file_name("EBHistory.json.new")).unwrap(); // where it would be written
    assert!(matches!(history.add(place("Gen.1.1"), Some("KJV"), NOW), Err(Error::Io(_))));
    assert_eq!(places(&history), ["John.3.16"]);
    assert_eq!(places(&History::open(&path).unwrap()), ["John.3.16"]);
}
