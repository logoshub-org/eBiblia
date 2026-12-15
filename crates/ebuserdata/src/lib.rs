// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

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
