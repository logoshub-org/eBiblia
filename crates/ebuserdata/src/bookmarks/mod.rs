// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! A reader's bookmarks: folders and bookmarks, the rules for changing them, and the JSON file they are kept in. `File` is
//! what the file holds and the questions and changes asked of it; `Bookmarks` keeps one at a path.

mod file;
mod store;

pub use file::{File, Item, Kind, Mark, Refusal, CURRENT_VERSION, FOLDER_SEPARATOR, MARKS_COLOUR, MARKS_FOLDER};
pub use store::{Bookmarks, Edit};
