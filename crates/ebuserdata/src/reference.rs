// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A place in a Bible: one verse, or a run of verses in one chapter. Written `Gen.1.3` or `Gen.1.3-5`. `book` is an OSIS id
/// where the app knows one, else the book's own name, which may hold spaces and dots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    pub book: String,
    pub chapter: u32,
    pub first_verse: u32,
    pub last_verse: u32,
}

impl Reference {
    /// A chapter and verses from 1, the last not before the first, in a named book; none otherwise.
    pub fn new(book: &str, chapter: u32, first_verse: u32, last_verse: u32) -> Option<Reference> {
        (!book.is_empty() && chapter > 0 && first_verse > 0 && last_verse >= first_verse).then(|| Reference {
            book: book.into(),
            chapter,
            first_verse,
            last_verse,
        })
    }

    /// Whether what was given to it is a place (it may have come from JSON).
    pub fn is_valid(&self) -> bool {
        Reference::new(&self.book, self.chapter, self.first_verse, self.last_verse).is_some()
    }

    /// Reads `Gen.1.3-5`; none when the text is not a reference.
    pub fn parse(text: &str) -> Option<Reference> {
        let (rest, verses) = text.rsplit_once('.')?;
        let (book, chapter) = rest.rsplit_once('.')?;
        let (first, last) = match verses.split_once('-') {
            Some((first, last)) => (first.parse().ok()?, last.parse().ok()?),
            None => {
                let verse = verses.parse().ok()?;
                (verse, verse)
            }
        };
        Reference::new(book, chapter.parse().ok()?, first, last)
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.book, self.chapter, self.first_verse)?;
        if self.last_verse > self.first_verse {
            write!(f, "-{}", self.last_verse)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_one_verse_or_a_run() {
        for text in ["Gen.1.3", "Gen.1.3-5", "Song of Solomon.2.4", "A.B.1.2"] {
            assert_eq!(Reference::parse(text).expect(text).to_string(), text);
        }
        assert_eq!(Reference::parse("A.B.1.2").unwrap().book, "A.B");
        assert_eq!(Reference::parse("Gen.1.3-3").unwrap().to_string(), "Gen.1.3");
    }

    #[test]
    fn text_that_is_not_a_reference_is_refused() {
        let wrong = [
            "",
            "Gen",
            "Gen.1",
            "Gen.x.3",
            "Gen.1.x",
            "Gen.0.3",
            "Gen.1.0",
            "Gen.1.5-3",
            "Gen.1.3-4-5",
            ".1.3",
            "Gen.1.-3",
            "Gen.1.3-",
            "Gen.-1.3",
            "Gen.1.99999999999",
        ];
        for text in wrong {
            assert_eq!(Reference::parse(text), None, "{text}");
        }
    }
}
