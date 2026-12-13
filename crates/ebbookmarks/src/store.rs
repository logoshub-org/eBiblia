// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::{File, Item, ReadError, Refusal, MARKS_FOLDER};

/// A reader's bookmarks, kept in a file. Every change is written before it counts: one that cannot be written leaves the
/// bookmarks, and the file, as they were.
pub struct Store {
    path: PathBuf,
    file: File,
    read_only: bool,
}

/// Why a change was not made.
#[derive(Debug)]
pub enum Error {
    /// The name may not be used.
    Refused(Refusal),
    NoSuchItem(String),
    /// The file came from a newer app, so nothing is written over it.
    ReadOnly,
    /// Not something that can be changed this way (a place that is not one, an id that is taken).
    Argument(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Refused(Refusal::Duplicate) => write!(f, "another item in the folder has that name"),
            Error::Refused(Refusal::Invalid) => write!(f, "a folder may not have that name"),
            Error::NoSuchItem(id) => write!(f, "no item {id}"),
            Error::ReadOnly => write!(f, "the bookmarks came from a newer version, and are not changed"),
            Error::Argument(what) => write!(f, "{what}"),
            Error::Io(e) => write!(f, "the bookmarks could not be saved: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

/// What an item is changed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A bookmark's name and folder.
    Bookmark { name: String, parent: Option<String> },
    /// A folder's name and colour.
    Folder { name: String, colour: Option<String> },
}

impl Store {
    /// Opens the bookmarks in `path`, and makes the Marks folder, named `marks_name`, when it is not there
    /// (`File::ensure_marks_folder`). No file: the bookmarks start with that folder alone. A file that is not bookmarks is kept
    /// beside its place (`<name>-unreadable.json`) and they start again; a newer app's file is left as it is (`read_only`).
    /// A file that is there but cannot be read just now (a device still locked) is an error, so that nothing is written over it.
    pub fn open(path: &Path, marks_name: &str, now: i64) -> Result<Store, Error> {
        let mut store = Store { path: path.into(), file: File::default(), read_only: false };
        match fs::read(path) {
            Ok(bytes) => match File::read(&bytes) {
                Ok(file) => store.file = file,
                Err(ReadError::Newer(_)) => {
                    store.read_only = true;
                    return Ok(store);
                }
                Err(ReadError::Unreadable(_)) => fs::rename(path, store.set_aside())?,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let mut file = store.file.clone();
        if file.ensure_marks_folder(marks_name, now) && store.save(file.clone()).is_err() {
            store.file = file; // no room to write: the bookmarks can still be read
        }
        Ok(store)
    }

    /// Where a file that cannot be read is kept.
    fn set_aside(&self) -> PathBuf {
        let name = self.path.file_stem().unwrap_or_default().to_string_lossy();
        self.path.with_file_name(format!("{name}-unreadable.json"))
    }

    /// Whether the file came from a newer app: it is not read, and nothing is saved over it.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    /// Writes `file` beside its place, then moves it there, so that a write cut short leaves the old one whole; then it is the
    /// bookmarks.
    fn save(&mut self, file: File) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let next = self.path.with_file_name(format!("{name}.new"));
        let written = fs::File::create(&next)
            .and_then(|mut to| to.write_all(&file.write()).and_then(|()| to.sync_all()))
            .and_then(|()| fs::rename(&next, &self.path));
        if let Err(e) = written {
            let _ = fs::remove_file(&next);
            return Err(e.into());
        }
        self.file = file;
        Ok(())
    }

    fn change(&mut self, change: impl FnOnce(&mut File)) -> Result<(), Error> {
        let mut file = self.file.clone();
        change(&mut file);
        self.save(file)
    }

    fn folder(&self, id: &Option<String>) -> Result<(), Error> {
        let Some(id) = id else { return Ok(()) };
        self.file.item(id).filter(|i| i.is_folder()).map(|_| ()).ok_or_else(|| Error::NoSuchItem(id.clone()))
    }

    /// Adds an item (`Item::bookmark`, `Item::folder`) at the end of its folder, and gives it.
    pub fn add(&mut self, item: Item) -> Result<Item, Error> {
        if item.id.is_empty() || self.file.item(&item.id).is_some() {
            return Err(Error::Argument(format!("an item needs an id of its own, not {:?}", item.id)));
        }
        if !item.is_folder() && item.reference().is_none() {
            return Err(Error::Argument("a bookmark without its place".into()));
        }
        self.folder(&item.parent)?;
        if let Some(refusal) = self.file.refusal(&item) {
            return Err(Error::Refused(refusal));
        }
        let added = item.clone();
        self.change(|file| file.add(item))?;
        Ok(added)
    }

    fn existing(&self, id: &str) -> Result<Item, Error> {
        self.file.item(id).cloned().ok_or_else(|| Error::NoSuchItem(id.into()))
    }

    /// Changes an item's name, and a bookmark's folder or a folder's colour, and gives it. An edit of the other kind is refused.
    pub fn edit(&mut self, id: &str, edit: Edit) -> Result<Item, Error> {
        let mut item = self.existing(id)?;
        match edit {
            Edit::Bookmark { name, parent } if !item.is_folder() => {
                self.folder(&parent)?;
                item.name = name;
                item.parent = parent;
            }
            Edit::Folder { name, colour } if item.is_folder() => {
                item.name = name;
                item.colour = colour;
            }
            _ => return Err(Error::Argument(format!("{id} is not of that kind"))),
        }
        if let Some(refusal) = self.file.refusal(&item) {
            return Err(Error::Refused(refusal));
        }
        let edited = item.clone();
        self.change(|file| file.update(item))?;
        Ok(edited)
    }

    /// A bookmark was opened: its last-opened date is `now`.
    pub fn opened(&mut self, id: &str, now: i64) -> Result<(), Error> {
        let item = Item { accessed: now, ..self.existing(id)? };
        self.change(|file| file.update(item))
    }

    /// Removes an item, and with a folder everything in it. False for the Marks folder, which stays.
    pub fn remove(&mut self, id: &str) -> Result<bool, Error> {
        self.existing(id)?;
        if id == MARKS_FOLDER {
            return Ok(false);
        }
        self.change(|file| file.remove(id))?;
        Ok(true)
    }

    /// Moves a child of a folder among its children (`File::move_child`).
    pub fn move_child(&mut self, parent: Option<&str>, from: usize, to: usize) -> Result<(), Error> {
        self.change(|file| file.move_child(parent, from, to))
    }

    /// Takes these items in place of all there are, mended, for a screen that keeps its own copy of them and gives it back
    /// whole.
    pub fn replace(&mut self, items: Vec<Item>) -> Result<(), Error> {
        self.save(File::new(items))
    }
}
