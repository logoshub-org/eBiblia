// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eBiblia's search: an index per Bible or commentary on
//! Tantivy, built once on the device, of each verse's words and its words' Strong's numbers as the reader shows them
//! (`ebtext`), searched for what the reader typed, taken as they chose (`Search`), and the words of a chapter a search
//! marks (`marks`). A psalm's title is found as a title of its
//! own; a repeated or linked entry is one hit, at its first verse. SWORD modules are read by whoever holds the
//! module (the reader is `ebsword`'s, kept out of this crate) and given chapter by chapter (`IndexBuilder::add_chapter`); a USFM Bible is
//! indexed from its folder here (`index_usfm`).

pub mod analysis;
pub mod index;
pub mod marks;
pub mod query;

pub use index::{BookRef, Error, Hit, IndexBuilder, Range, SearchIndex, Suggestion, FORMAT};
pub use marks::marks;
pub use query::{Search, Words};

use ebtext::usfm::Bible;
use std::path::Path;

/// Builds the index of the USFM Bible in `folder` into `index_folder`. `progress` hears the share done, 0 to 1, after
/// each book. None when the folder holds no Bible.
pub fn index_usfm(
    folder: &Path,
    index_folder: &Path,
    mut progress: impl FnMut(f64),
) -> Result<Option<SearchIndex>, Error> {
    let Some(bible) = Bible::open(folder) else { return Ok(None) };
    let mut builder = IndexBuilder::create(index_folder)?;
    for (done, file) in bible.books.iter().enumerate() {
        let order = done as u32; // in the Bible's order
        let new_testament = file.book.testament == ebtext::usfm::Testament::New;
        let book = BookRef { index: order, osis: file.book.osis.to_string(), new_testament };
        if let Some(read) = bible.book(file) {
            for &chapter in &file.chapters {
                if let Some(parsed) = read.chapter(chapter) {
                    builder.add_chapter(&book, chapter, &parsed)?;
                }
            }
        }
        progress((done + 1) as f64 / bible.books.len() as f64);
    }
    builder.finish().map(Some)
}
