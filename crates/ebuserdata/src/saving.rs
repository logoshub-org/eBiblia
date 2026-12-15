// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What every record's file has in common: JSON with a version, written as the apps have always written it, saved beside
//! its place and moved there, and the rules for a file that cannot be read.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::ser::{Formatter, PrettyFormatter};

use crate::bookmarks::Refusal;

/// Why a change was not made.
#[derive(Debug)]
pub enum Error {
    /// A bookmark's or folder's name may not be used.
    Refused(Refusal),
    NoSuchItem(String),
    /// The file came from a newer app, so nothing is written over it.
    ReadOnly,
    /// Not something that can be changed this way (a place that is not one, an id that is taken, an entry not there).
    Argument(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Refused(Refusal::Duplicate) => write!(f, "another item in the folder has that name"),
            Error::Refused(Refusal::Invalid) => write!(f, "a folder may not have that name"),
            Error::NoSuchItem(id) => write!(f, "no item {id}"),
            Error::ReadOnly => write!(f, "the file came from a newer version, and is not changed"),
            Error::Argument(what) => write!(f, "{what}"),
            Error::Io(e) => write!(f, "the file could not be saved: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

/// Why a file was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Written by a newer app: not read, so that saving cannot lose what this version does not know.
    Newer(i64),
    /// Not a file of this kind.
    Unreadable(String),
}

/// Reads a file of version `current` or older: its version alone first, so that a newer file is not taken apart.
pub(crate) fn read<T: DeserializeOwned>(bytes: &[u8], current: i64) -> Result<T, ReadError> {
    #[derive(Deserialize)]
    struct Version {
        version: i64,
    }
    let unreadable = |e: serde_json::Error| ReadError::Unreadable(e.to_string());
    let Version { version } = serde_json::from_slice(bytes).map_err(unreadable)?;
    if version > current {
        return Err(ReadError::Newer(version));
    }
    if version < 1 {
        return Err(ReadError::Unreadable(format!("version {version}")));
    }
    serde_json::from_slice(bytes).map_err(unreadable)
}

/// The JSON as the apps have always written it (Foundation's pretty JSON): indented by two, a space on each side of a
/// colon, an empty list or object over three lines.
#[derive(Default)]
struct Spaced {
    pretty: PrettyFormatter<'static>,
    /// How many lists and objects are open.
    depth: usize,
    /// Whether the one just opened has nothing in it yet.
    empty: bool,
}

impl Spaced {
    fn open(&mut self) {
        self.depth += 1;
        self.empty = true;
    }

    /// Before an empty list or object closes: a blank line, and the indent of its closing bracket.
    fn close<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.depth -= 1;
        if std::mem::take(&mut self.empty) {
            w.write_all(b"\n\n")?;
            w.write_all("  ".repeat(self.depth).as_bytes())?;
        }
        Ok(())
    }
}

impl Formatter for Spaced {
    fn begin_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.open();
        self.pretty.begin_array(w)
    }
    fn end_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w)?;
        self.pretty.end_array(w)
    }
    fn begin_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.empty = false;
        self.pretty.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.pretty.end_array_value(w)
    }
    fn begin_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.open();
        self.pretty.begin_object(w)
    }
    fn end_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.close(w)?;
        self.pretty.end_object(w)
    }
    fn begin_object_key<W: ?Sized + io::Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.empty = false;
        self.pretty.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b" : ")
    }
    fn end_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.pretty.end_object_value(w)
    }
}

/// The file's JSON, its keys in the order its fields are declared (alphabetical in every record).
pub(crate) fn write<T: Serialize>(file: &T) -> Vec<u8> {
    let mut out = Vec::new();
    let mut to = serde_json::Serializer::with_formatter(&mut out, Spaced::default());
    file.serialize(&mut to).expect("strings and numbers, written to memory");
    out
}

/// What was found at a file's place.
pub(crate) enum Found<T> {
    Read(T),
    /// No file, or one that could not be read and has been set aside: the record starts again.
    Nothing,
    /// A newer app's file, left as it is.
    Newer,
}

/// Reads the file at `path`. One that is not of its kind is kept beside its place (`<name>-unreadable.json`); one that is
/// there but cannot be read just now (a device still locked) is an error, so that nothing is written over it.
pub(crate) fn open<T>(path: &Path, read: impl FnOnce(&[u8]) -> Result<T, ReadError>) -> Result<Found<T>, Error> {
    match fs::read(path) {
        Ok(bytes) => match read(&bytes) {
            Ok(file) => Ok(Found::Read(file)),
            Err(ReadError::Newer(_)) => Ok(Found::Newer),
            Err(ReadError::Unreadable(_)) => {
                fs::rename(path, set_aside(path))?;
                Ok(Found::Nothing)
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Found::Nothing),
        Err(e) => Err(e.into()),
    }
}

/// Where a file that cannot be read is kept.
fn set_aside(path: &Path) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{name}-unreadable.json"))
}

/// Writes `bytes` beside `path`, then moves them there, so that a write cut short leaves the old file whole.
pub(crate) fn save(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let next = path.with_file_name(format!("{name}.new"));
    let written = fs::File::create(&next)
        .and_then(|mut to| to.write_all(bytes).and_then(|()| to.sync_all()))
        .and_then(|()| fs::rename(&next, path));
    if let Err(e) = written {
        let _ = fs::remove_file(&next);
        return Err(e.into());
    }
    Ok(())
}
