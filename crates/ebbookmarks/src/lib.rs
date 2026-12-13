// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! A reader's bookmarks: folders and bookmarks, the rules for changing them, and the JSON file they are kept in, the same
//! on iOS and Android. `File` is what the file holds and the questions and changes asked of it; `Store` keeps one at a
//! path, writing every change before it counts. Nothing here knows of a Bible: a place is a book's OSIS id, a chapter and
//! verses, as they were given.

mod date;
mod file;
mod reference;
mod store;

pub use file::{
    File, Item, Kind, Mark, ReadError, Refusal, CURRENT_VERSION, FOLDER_SEPARATOR, MARKS_COLOUR, MARKS_FOLDER,
};
pub use reference::Reference;
pub use store::{Edit, Error, Store};
