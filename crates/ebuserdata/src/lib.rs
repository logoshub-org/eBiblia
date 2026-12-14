// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! A reader's own records, the same on iOS and Android: their bookmarks (`bookmarks`), the places they have read
//! (`history`) and the days of a devotional or reading plan they have read (`reading_progress`). Each is a JSON file at a path
//! the app gives, and each change is written before it counts (`saving`). Nothing here knows of a Bible: a place is a
//! book's OSIS id, a chapter and verses, and a work is its name, as they were given.

pub mod bookmarks;
mod date;
pub mod history;
pub mod reading_progress;
mod reference;
mod saving;

pub use reference::Reference;
pub use saving::{Error, ReadError};
