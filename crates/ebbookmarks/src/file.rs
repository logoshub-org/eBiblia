// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! What the file holds: one flat list, in the order the reader sees it, in which each item names its folder by id. A flat
//! list with ids merges by item, where a nest of arrays would not.
//!
//! ```json
//! { "version" : 1, "items" : [
//!   { "type" : "folder", "id" : "…", "name" : "Favourites", "colour" : "#FF9500", "added" : "…", "accessed" : "…" },
//!   { "type" : "bookmark", "id" : "…", "parent" : "<folder id>", "name" : "Creation", "ref" : "Gen.1.3-5", … } ] }
//! ```

use std::collections::{HashMap, HashSet};
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::ser::{Formatter, PrettyFormatter};

use crate::date;
use crate::Reference;

/// The version of the file this library reads and writes.
pub const CURRENT_VERSION: i64 = 1;
/// What a folder's name may not hold: a screen may join folders' names with it into a path.
pub const FOLDER_SEPARATOR: &str = ":::";
/// The id of the Marks folder: at the top, the folder a new bookmark goes in unless another is chosen, and the one folder
/// that cannot be removed. Its id is fixed, so it keeps its part when it is renamed.
pub const MARKS_FOLDER: &str = "marks";
/// The Marks folder's colour when it is made: yellow.
pub const MARKS_COLOUR: &str = "#FFFF00";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    Bookmark,
}

/// A folder or a bookmark. The fields are in the order the file has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// When a bookmark was last opened; seconds since 1970, as `added`.
    #[serde(with = "date")]
    pub accessed: i64,
    #[serde(with = "date")]
    pub added: i64,
    /// A folder's colour, `#RRGGBB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    pub id: String,
    pub name: String,
    /// The folder it is in; none at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// A bookmark's place, `Gen.1.3-5`.
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(rename = "type")]
    pub kind: Kind,
}

impl Item {
    pub fn folder(id: &str, parent: Option<&str>, name: &str, colour: Option<&str>, now: i64) -> Item {
        Item {
            accessed: now,
            added: now,
            colour: colour.map(Into::into),
            id: id.into(),
            name: name.into(),
            parent: parent.map(Into::into),
            place: None,
            kind: Kind::Folder,
        }
    }

    pub fn bookmark(id: &str, parent: Option<&str>, name: &str, place: &Reference, now: i64) -> Item {
        Item { place: Some(place.to_string()), kind: Kind::Bookmark, ..Item::folder(id, parent, name, None, now) }
    }

    pub fn is_folder(&self) -> bool {
        self.kind == Kind::Folder
    }

    /// A bookmark's place, when it can be read.
    pub fn reference(&self) -> Option<Reference> {
        self.place.as_deref().and_then(Reference::parse)
    }
}

/// A verse a bookmark marks, and its folder's colour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub verse: u32,
    pub colour: Option<String>,
}

/// Why a name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    /// Another item in the folder has it.
    Duplicate,
    /// A folder's, holding `FOLDER_SEPARATOR`.
    Invalid,
}

/// Why a file was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Written by a newer app: not read, so that saving cannot lose what this version does not know.
    Newer(i64),
    /// Not a bookmarks file.
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    items: Vec<Item>,
    version: i64,
}

impl Default for File {
    fn default() -> File {
        File { items: Vec::new(), version: CURRENT_VERSION }
    }
}

/// The JSON as the apps have always written it: indented by two, a space on each side of a colon, an empty list over
/// three lines.
#[derive(Default)]
struct Spaced(PrettyFormatter<'static>, bool);

impl Formatter for Spaced {
    fn begin_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.1 = true;
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        if self.1 {
            // only `items` can be empty: its closing bracket is one level in
            w.write_all(b"\n\n  ")?;
            self.1 = false;
        }
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.1 = false;
        self.0.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b" : ")
    }
    fn end_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object_value(w)
    }
}

impl File {
    /// A file of these items, mended (`mend`).
    pub fn new(items: Vec<Item>) -> File {
        let mut file = File { items, version: CURRENT_VERSION };
        file.mend();
        file
    }

    /// Reads a file and mends it.
    pub fn read(bytes: &[u8]) -> Result<File, ReadError> {
        /// The version alone, read first so that a newer file is not taken apart.
        #[derive(Deserialize)]
        struct Version {
            version: i64,
        }
        let unreadable = |e: serde_json::Error| ReadError::Unreadable(e.to_string());
        let Version { version } = serde_json::from_slice(bytes).map_err(unreadable)?;
        if version > CURRENT_VERSION {
            return Err(ReadError::Newer(version));
        }
        let mut file: File = serde_json::from_slice(bytes).map_err(unreadable)?;
        file.mend();
        Ok(file)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut to = serde_json::Serializer::with_formatter(&mut out, Spaced::default());
        self.serialize(&mut to).expect("strings and numbers, written to memory");
        out
    }

    /// Puts right what would lose or hide an item: one whose folder is missing, is not a folder or would put a folder inside
    /// itself goes to the top; a repeated id keeps its first item; a bookmark with no readable place is dropped.
    fn mend(&mut self) {
        let mut seen = HashSet::new();
        self.items.retain(|item| seen.insert(item.id.clone()) && (item.is_folder() || item.reference().is_some()));
        let folders: HashMap<String, Option<String>> =
            self.items.iter().filter(|i| i.is_folder()).map(|i| (i.id.clone(), i.parent.clone())).collect();
        // whether the folders above an item lead to the top, without coming back to it or going round
        let reaches_top = |item: &Item| {
            let mut cursor = item.parent.as_ref();
            let mut steps = 0;
            while let Some(current) = cursor {
                let Some(above) = folders.get(current) else { return steps > 0 };
                if *current == item.id || steps > folders.len() {
                    return false;
                }
                cursor = above.as_ref();
                steps += 1;
            }
            true
        };
        let lost: Vec<bool> = self.items.iter().map(|item| !reaches_top(item)).collect();
        for (item, lost) in self.items.iter_mut().zip(lost) {
            if lost {
                item.parent = None;
            }
        }
    }

    // ---- The Marks folder

    /// Makes sure the Marks folder is there and puts each bookmark at the top into it, in order. A folder at the top already
    /// called `name` becomes it, keeping its colour; otherwise it is made first at the top, in yellow. True when the file
    /// changed.
    pub fn ensure_marks_folder(&mut self, name: &str, now: i64) -> bool {
        let mut changed = false;
        if self.item(MARKS_FOLDER).is_none() {
            match self.items.iter().position(|i| i.is_folder() && i.parent.is_none() && i.name == name) {
                Some(at) => {
                    let old = std::mem::replace(&mut self.items[at].id, MARKS_FOLDER.into());
                    for item in &mut self.items {
                        if item.parent.as_ref() == Some(&old) {
                            item.parent = Some(MARKS_FOLDER.into());
                        }
                    }
                }
                None => self.items.insert(0, Item::folder(MARKS_FOLDER, None, name, Some(MARKS_COLOUR), now)),
            }
            changed = true;
        }
        for item in &mut self.items {
            if !item.is_folder() && item.parent.is_none() {
                item.parent = Some(MARKS_FOLDER.into());
                changed = true;
            }
        }
        changed
    }

    // ---- Questions

    /// Every item, in the file's order.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    /// A folder's folders and bookmarks (the top's for none), in order.
    pub fn children<'a>(&'a self, parent: Option<&'a str>) -> impl Iterator<Item = &'a Item> {
        self.items.iter().filter(move |i| i.parent.as_deref() == parent)
    }

    /// The folders from the top down to `folder`, itself included; empty for the top.
    pub fn path(&self, folder: Option<&str>) -> Vec<&Item> {
        let mut path = Vec::new();
        let mut cursor = folder;
        while let Some(item) = cursor.and_then(|id| self.item(id)) {
            path.push(item);
            cursor = item.parent.as_deref();
            if path.len() > self.items.len() {
                break;
            }
        }
        path.reverse();
        path
    }

    /// The verses of a chapter that a bookmark marks, each with its folder's colour, the first bookmark to mark a verse
    /// winning. `book` is as the references write it.
    pub fn marks(&self, book: &str, chapter: u32) -> Vec<Mark> {
        let mut marks = Vec::new();
        let mut marked = HashSet::new();
        for item in self.items.iter().filter(|i| !i.is_folder()) {
            let Some(place) = item.reference().filter(|r| r.book == book && r.chapter == chapter) else { continue };
            let colour = item.parent.as_deref().and_then(|id| self.item(id)).and_then(|folder| folder.colour.clone());
            // no chapter has a thousand verses: a place that says so marks no more
            for verse in place.first_verse..=place.last_verse.min(place.first_verse.saturating_add(999)) {
                if marked.insert(verse) {
                    marks.push(Mark { verse, colour: colour.clone() });
                }
            }
        }
        marks
    }

    /// Why `item` may not have its name in its folder, if it may not.
    pub fn refusal(&self, item: &Item) -> Option<Refusal> {
        if self.children(item.parent.as_deref()).any(|i| i.name == item.name && i.id != item.id) {
            return Some(Refusal::Duplicate);
        }
        (item.is_folder() && item.name.contains(FOLDER_SEPARATOR)).then_some(Refusal::Invalid)
    }

    // ---- Changes

    /// Adds an item at the end of its folder.
    pub fn add(&mut self, item: Item) {
        self.items.push(item);
    }

    /// Changes an item. One that moved to another folder goes to the end of it; otherwise it keeps its place.
    pub fn update(&mut self, item: Item) {
        let Some(at) = self.items.iter().position(|i| i.id == item.id) else { return };
        if self.items[at].parent == item.parent {
            self.items[at] = item;
        } else {
            self.items.remove(at);
            self.items.push(item);
        }
    }

    /// Removes an item, and with a folder everything in it. The Marks folder stays.
    pub fn remove(&mut self, id: &str) {
        if id == MARKS_FOLDER {
            return;
        }
        let mut gone = HashSet::from([id.to_string()]);
        loop {
            let before = gone.len();
            for item in &self.items {
                if item.parent.as_ref().is_some_and(|p| gone.contains(p)) {
                    gone.insert(item.id.clone());
                }
            }
            if gone.len() == before {
                break;
            }
        }
        self.items.retain(|i| !gone.contains(&i.id));
    }

    /// Moves the child at `from` among a folder's children (as `children` lists them) to `to`; the folder's other items and
    /// everything elsewhere stay where they are. A place that is not there is ignored.
    pub fn move_child(&mut self, parent: Option<&str>, from: usize, to: usize) {
        let slots: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].parent.as_deref() == parent).collect();
        if from >= slots.len() || to >= slots.len() || from == to {
            return;
        }
        let mut order: Vec<Item> = slots.iter().map(|&i| self.items[i].clone()).collect();
        let moved = order.remove(from);
        order.insert(to, moved);
        for (slot, item) in slots.into_iter().zip(order) {
            self.items[slot] = item;
        }
    }
}
