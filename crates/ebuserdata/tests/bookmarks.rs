// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The file and its rules, and the store over a real folder. The cases are those of PocketSword's own tests of its earlier
//! Swift code (D108), which iOS ran as Swift and Android through Skip; `bookmarks-written-by-0.5.json` was written by both, byte for
//! byte the same.

use ebuserdata::bookmarks::*;
use ebuserdata::{Error, ReadError, Reference};
use std::fs;
use std::path::PathBuf;

const NOW: i64 = 1_800_000_000;
const WRITTEN: &[u8] = include_bytes!("fixtures/bookmarks-written-by-0.5.json");
const EMPTY: &[u8] = include_bytes!("fixtures/bookmarks-empty.json");

fn folder(id: &str, parent: Option<&str>, colour: Option<&str>) -> Item {
    Item::folder(id, parent, id, colour, NOW)
}

fn place(text: &str) -> Reference {
    Reference::parse(text).expect(text)
}

fn mark(id: &str, parent: Option<&str>, at: &str) -> Item {
    Item::bookmark(id, parent, id, &place(at), NOW)
}

fn ids<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<&'a str> {
    items.into_iter().map(|i| i.id.as_str()).collect()
}

/// A folder of its own for a test, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ebuserdata-bookmarks-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("EBBookmarks.json")
}

// ---- The file

#[test]
fn a_file_the_apps_wrote_is_read_and_written_back_the_same() {
    let file = File::read(WRITTEN).unwrap();
    assert_eq!(file.items().len(), 7);
    assert_eq!(file.items()[1].name, "Psalms / \"songs\" \\ Псалми 詩篇 😀");
    assert_eq!(file.items()[2].name, "Line\nbreak\tand tab");
    assert_eq!(file.items()[3].reference(), Reference::new("Gen", 1, 1, 3));
    assert_eq!(file.items()[5].reference().unwrap().book, "1 Samuel");
    assert_eq!((file.items()[4].added, file.items()[4].accessed), (NOW, 1_796_123_456));
    assert_eq!(String::from_utf8(file.write()).unwrap(), String::from_utf8(WRITTEN.to_vec()).unwrap());
    assert_eq!(File::default().write(), EMPTY);
    assert_eq!(File::read(EMPTY), Ok(File::default()));
}

#[test]
fn a_newer_file_is_not_read_and_what_is_not_bookmarks_is_unreadable() {
    assert_eq!(File::read(br#"{"version": 2, "items": [{"new": 1}], "extra": true}"#), Err(ReadError::Newer(2)));
    for text in ["", "not json", "[]", "{}", r#"{"version":1}"#, r#"{"version":1,"items":[{"type":"star"}]}"#] {
        assert!(matches!(File::read(text.as_bytes()), Err(ReadError::Unreadable(_))), "{text}");
    }
}

#[test]
fn a_file_is_mended_when_it_is_read() {
    let mut bad = mark("bad", None, "Gen.1.1");
    bad.place = Some("nonsense".into());
    let file = File::new(vec![
        folder("a", Some("b"), None), // a loop
        folder("b", Some("a"), None),
        folder("below", Some("a"), None),         // under the loop
        folder("self", Some("self"), None),       // in itself
        mark("lost", Some("nowhere"), "Gen.1.1"), // no such folder
        mark("inside", Some("lost"), "Gen.1.2"),  // in a bookmark
        mark("dup", None, "Gen.1.3"),             // a repeated id: the first stays
        mark("dup", None, "Gen.1.4"),
        bad,
        folder("ok", None, None),
        mark("kept", Some("ok"), "Gen.2.1"),
    ]);
    assert_eq!(ids(file.items()), ["a", "b", "below", "self", "lost", "inside", "dup", "ok", "kept"]);
    let parents: Vec<_> = file.items().iter().map(|i| i.parent.as_deref()).collect();
    assert_eq!(parents, [None, None, None, None, None, None, None, None, Some("ok")]);
    assert_eq!(file.item("dup").unwrap().place.as_deref(), Some("Gen.1.3"));
}

#[test]
fn the_marks_of_a_chapter_are_in_the_folders_colour() {
    let file = File::new(vec![
        folder("red", None, Some("#FF0000")),
        folder("plain", None, None),
        mark("run", Some("red"), "Gen.1.3-5"),
        mark("overlap", Some("plain"), "Gen.1.5-6"),
        mark("other", Some("red"), "Gen.2.1"),
        mark("top", None, "Gen.1.9"),
        mark("endless", Some("red"), "Exod.1.1-4000000000"),
    ]);
    let marks: Vec<_> = file.marks("Gen", 1).into_iter().map(|m| (m.verse, m.colour)).collect();
    let red = || Some("#FF0000".to_string());
    assert_eq!(marks, [(3, red()), (4, red()), (5, red()), (6, None), (9, None)], "the first to mark a verse wins");
    assert!(file.marks("Lev", 1).is_empty());
    assert_eq!(file.marks("Exod", 1).len(), 1000);
}

#[test]
fn children_paths_and_moves() {
    let mut file = File::new(vec![
        folder("A", None, None),
        mark("x", None, "Gen.1.1"),
        folder("B", Some("A"), None),
        mark("y", None, "Gen.1.2"),
        mark("z", Some("B"), "Gen.1.3"),
    ]);
    assert_eq!(ids(file.children(None)), ["A", "x", "y"]);
    assert_eq!(ids(file.path(Some("B"))), ["A", "B"]);
    assert!(file.path(None).is_empty());
    file.move_child(None, 2, 0);
    assert_eq!(ids(file.items()), ["y", "A", "B", "x", "z"], "the items of other folders keep their places");
    file.move_child(None, 0, 9);
    assert_eq!(ids(file.children(None)), ["y", "A", "x"], "a move past the end is ignored");
    file.remove("A");
    assert_eq!(ids(file.items()), ["y", "x"], "a folder goes with everything in it");
}

#[test]
fn a_folder_with_the_marks_folders_name_becomes_it() {
    let mut named = folder("f1", None, Some("#FF0000"));
    named.name = "Marks".into();
    let mut file = File::new(vec![named, mark("b1", Some("f1"), "Gen.1.1"), mark("b2", None, "Gen.1.2")]);
    assert!(file.ensure_marks_folder("Marks", NOW));
    assert_eq!(ids(file.items()), ["marks", "b1", "b2"]);
    assert_eq!(ids(file.children(Some("marks"))), ["b1", "b2"]);
    assert_eq!(file.item(MARKS_FOLDER).unwrap().colour.as_deref(), Some("#FF0000"), "its colour is kept");
    assert!(!file.ensure_marks_folder("Marks", NOW), "nothing more to do");
}

#[test]
fn an_edit_keeps_its_place_unless_it_changes_folder() {
    let mut file = File::new(vec![folder("F", None, None), mark("a", None, "Gen.1.1"), mark("b", None, "Gen.1.2")]);
    let mut a = mark("a", None, "Gen.1.1");
    a.name = "Renamed".into();
    file.update(a.clone());
    assert_eq!(ids(file.items()), ["F", "a", "b"]);
    assert_eq!(file.items()[1].name, "Renamed");
    a.parent = Some("F".into());
    file.update(a);
    assert_eq!(ids(file.items()), ["F", "b", "a"]);
}

// ---- The store

#[test]
fn bookmarks_and_folders_are_added_edited_and_saved() {
    let path = scratch("edits");
    let mut store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    let saved = || File::read(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(ids(saved().items()), ["marks"], "made at once, and saved");
    assert_eq!(saved().items()[0].colour.as_deref(), Some(MARKS_COLOUR));

    store.add(Item::folder("id1", None, "Psalms", Some("#FF0000"), NOW)).unwrap();
    let refused = |r: Result<Item, Error>| match r {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused(store.add(Item::folder("id9", None, "Psalms", None, NOW))), Refusal::Duplicate);
    assert_eq!(refused(store.add(Item::folder("id9", None, "a:::b", None, NOW))), Refusal::Invalid);
    let added = store.add(Item::bookmark("id2", Some("id1"), "Shepherd", &place("Ps.23.1"), NOW)).unwrap();
    assert_eq!(added.place.as_deref(), Some("Ps.23.1"));
    assert_eq!(
        refused(store.add(Item::bookmark("id3", Some("id1"), "Shepherd", &place("Ps.23.2"), NOW))),
        Refusal::Duplicate
    );
    store
        .add(Item::bookmark("id4", Some("id1"), "a:::b", &place("Ps.1.1"), NOW))
        .expect("a bookmark may have such a name");
    assert_eq!(store.file().marks("Ps", 23)[0].colour.as_deref(), Some("#FF0000"));
    assert_eq!(&saved(), store.file());

    let to = |name: &str, parent: Option<&str>| Edit::Bookmark { name: name.into(), parent: parent.map(Into::into) };
    store.edit("id2", to("The Lord is my shepherd", None)).unwrap();
    let names: Vec<_> = store.file().children(None).map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Marks", "Psalms", "The Lord is my shepherd"]);
    store.edit("id1", Edit::Folder { name: "Psalms".into(), colour: None }).expect("a folder may keep its name");
    assert_eq!(store.file().item("id1").unwrap().colour, None);
    assert!(matches!(store.edit("id2", to("Psalms", None)), Err(Error::Refused(Refusal::Duplicate))));

    store.opened("id2", NOW + 60).unwrap();
    assert_eq!(saved().item("id2").unwrap().accessed, NOW + 60);
    store.move_child(None, 2, 0).unwrap();
    assert_eq!(ids(saved().children(None)), ["id2", "marks", "id1"]);
    assert!(store.remove("id1").unwrap());
    assert_eq!(ids(saved().items()), ["id2", "marks"]);
    assert!(!store.remove(MARKS_FOLDER).unwrap(), "the Marks folder stays");
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "nothing is left beside the file");
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let path = scratch("refused");
    let mut store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    store.add(Item::bookmark("b", Some("marks"), "b", &place("Gen.1.1"), NOW)).unwrap();
    let before = fs::read(&path).unwrap();
    let gen = place("Gen.1.2");
    assert!(
        matches!(store.add(Item::bookmark("b", None, "c", &gen, NOW)), Err(Error::Argument(_))),
        "an id that is taken"
    );
    assert!(matches!(store.add(Item::bookmark("", None, "c", &gen, NOW)), Err(Error::Argument(_))));
    assert!(matches!(store.add(Item::bookmark("c", Some("no"), "c", &gen, NOW)), Err(Error::NoSuchItem(_))));
    assert!(
        matches!(store.add(Item::folder("c", Some("b"), "c", None, NOW)), Err(Error::NoSuchItem(_))),
        "in a bookmark"
    );
    let nowhere = Reference { book: "Gen".into(), chapter: 0, first_verse: 1, last_verse: 1 };
    assert!(matches!(store.add(Item::bookmark("c", None, "c", &nowhere, NOW)), Err(Error::Argument(_))));
    let folder = Edit::Folder { name: "b".into(), colour: None };
    assert!(matches!(store.edit("b", folder), Err(Error::Argument(_))), "a bookmark is not a folder");
    assert!(matches!(store.remove("no"), Err(Error::NoSuchItem(_))));
    assert!(matches!(store.opened("no", NOW), Err(Error::NoSuchItem(_))));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn the_marks_folder_takes_the_bookmarks_at_the_top_when_the_file_is_opened() {
    let path = scratch("marks");
    let file = File::new(vec![
        folder("f", None, None),
        mark("b1", None, "Gen.1.1"),
        mark("b2", Some("f"), "Ps.23.1"),
        mark("b3", None, "John.3.16"),
    ]);
    fs::write(&path, file.write()).unwrap();
    let store = Bookmarks::open(&path, "Notes", NOW).unwrap();
    assert_eq!(ids(store.file().children(None)), ["marks", "f"]);
    assert_eq!(ids(store.file().children(Some("marks"))), ["b1", "b3"]);
    assert_eq!(store.file().item("marks").unwrap().name, "Notes");
    assert_eq!(File::read(&fs::read(&path).unwrap()).as_ref(), Ok(store.file()), "the change is saved");
}

#[test]
fn a_file_the_apps_wrote_is_left_as_it_is_until_it_changes() {
    let path = scratch("as-it-is");
    fs::write(&path, WRITTEN).unwrap();
    let mut store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    assert_eq!(fs::read(&path).unwrap(), WRITTEN);
    let items = store.file().items().to_vec();
    store.replace(items).unwrap();
    assert_eq!(fs::read(&path).unwrap(), WRITTEN, "given back whole, it is the same");
}

#[test]
fn a_newer_apps_file_is_never_written_over() {
    let path = scratch("newer");
    let newer = br#"{"version": 9, "items": []}"#;
    fs::write(&path, newer).unwrap();
    let mut store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    assert!(store.read_only());
    assert!(matches!(store.add(Item::bookmark("x", None, "x", &place("Gen.1.1"), NOW)), Err(Error::ReadOnly)));
    assert!(matches!(store.replace(Vec::new()), Err(Error::ReadOnly)));
    assert!(store.file().items().is_empty());
    assert_eq!(fs::read(&path).unwrap(), newer);
}

#[test]
fn an_unreadable_file_is_set_aside() {
    let path = scratch("unreadable");
    fs::write(path.with_file_name("EBBookmarks-unreadable.json"), "an earlier one").unwrap();
    fs::write(&path, "not json").unwrap();
    let store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    assert!(!store.read_only());
    assert_eq!(ids(store.file().items()), ["marks"]);
    assert_eq!(fs::read(path.with_file_name("EBBookmarks-unreadable.json")).unwrap(), b"not json");
}

#[test]
fn a_file_that_cannot_be_read_now_is_an_error_and_stays() {
    // a folder in its place is there, and cannot be read
    let path = scratch("there");
    fs::create_dir(&path).unwrap();
    assert!(matches!(Bookmarks::open(&path, "Marks", NOW), Err(Error::Io(_))));
    assert!(path.is_dir());
}

#[test]
fn a_change_that_cannot_be_saved_is_not_made() {
    let path = scratch("full");
    let mut store = Bookmarks::open(&path, "Marks", NOW).unwrap();
    let before = store.file().clone();
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
    assert!(matches!(store.add(Item::folder("f", None, "f", None, NOW)), Err(Error::Io(_))));
    assert_eq!(store.file(), &before);
    let store = Bookmarks::open(&path, "Marks", NOW).expect("nowhere to write: still readable");
    assert_eq!(ids(store.file().items()), ["marks"]);
}
