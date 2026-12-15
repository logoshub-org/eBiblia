// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Versification systems as static tables (`canon.rs`, generated from SWORD's headers by `tools/gen_canon.py`).
//! A verse's place in a testament's index is `chapter_entries[chapter - 1] + verse`, so a lookup is two array reads.

use crate::usfm_books::UsfmBook;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Testament {
    Old,
    New,
}

impl Testament {
    /// SWORD's testament number, used in its heading entry ("[ Testament 1 Heading ]").
    pub fn number(self) -> u8 {
        match self {
            Testament::Old => 1,
            Testament::New => 2,
        }
    }
}

#[derive(Debug)]
pub struct Book {
    /// SWORD's English name ("Revelation of John").
    pub name: &'static str,
    pub osis: &'static str,
    pub abbrev: &'static str,
    pub testament: Testament,
    /// The book's introduction entry in its testament's index.
    pub entry: u16,
    /// Each chapter's introduction entry (verse 0); verse v of the chapter is this plus v.
    pub chapter_entries: &'static [u16],
    pub verse_counts: &'static [u8],
}

impl Book {
    pub fn chapters(&self) -> usize {
        self.verse_counts.len()
    }

    /// The index entry of `chapter:verse` (verse 0 is the chapter's introduction), or None outside the book.
    pub fn entry_of(&self, chapter: usize, verse: usize) -> Option<usize> {
        let count = *self.verse_counts.get(chapter.checked_sub(1)?)? as usize;
        (verse <= count).then(|| self.chapter_entries[chapter - 1] as usize + verse)
    }
}

/// A book of a work, as references to it are read and its chapters stepped through: a versification system's, or a USFM
/// Bible's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkBook<'a> {
    /// SWORD's English name.
    pub name: &'a str,
    pub osis: &'a str,
    /// The verses in each chapter, the first chapter first; 0 for a chapter the work does not have.
    pub verses: Vec<u32>,
    /// What the work itself calls the book (a USFM Bible's titles and abbreviation, then its code), the surest first.
    pub own_names: Vec<&'a str>,
}

impl<'a> From<&'a Book> for WorkBook<'a> {
    fn from(book: &'a Book) -> Self {
        let verses = book.verse_counts.iter().map(|&v| v.into()).collect();
        WorkBook { name: book.name, osis: book.osis, verses, own_names: Vec::new() }
    }
}

#[derive(Debug)]
pub struct System {
    /// The name a conf gives in `Versification=`.
    pub name: &'static str,
    pub books: &'static [Book],
}

impl System {
    /// A book by OSIS id ("Ps"), with its index in `books`.
    pub fn book(&self, osis: &str) -> Option<(usize, &'static Book)> {
        self.books.iter().enumerate().find(|(_, b)| b.osis.eq_ignore_ascii_case(osis))
    }

    /// The system's books, for reading references in them.
    pub fn work_books(&self) -> Vec<WorkBook<'static>> {
        self.books.iter().map(WorkBook::from).collect()
    }

    /// How many entries a testament's index has in this system: the two headings, and each book's and chapter's
    /// introduction and verses (0 when the system has no books in it).
    pub fn index_entries(&self, testament: Testament) -> usize {
        self.books
            .iter()
            .rev()
            .find(|b| b.testament == testament)
            .map_or(0, |b| *b.chapter_entries.last().unwrap() as usize + *b.verse_counts.last().unwrap() as usize + 1)
    }

    pub fn verse_count(&self) -> usize {
        self.books.iter().flat_map(|b| b.verse_counts.iter()).map(|&c| c as usize).sum()
    }
}

/// The system a conf names; a conf that names none is KJV, as in SWORD. None for a name SWORD does not register either
/// (`VerseModule::open` then reads the module as KJV, as SWORD does, if its index fits KJV).
pub fn system(name: Option<&str>) -> Option<&'static System> {
    let name = name.unwrap_or("KJV");
    crate::canon::SYSTEMS.iter().copied().find(|s| s.name == name)
}

/// The system nearest to a Bible whose files say what it has (a USFM Bible): the one whose chapters' last verses differ from
/// the Bible's by the fewest verses in all (a book the system lacks, by every verse). One without the New Testament
/// (Leningrad, MT) is only for a Bible without it. The first SWORD registers wins a tie, so a Bible of the 66 books numbered
/// as KJV and KJVA both are is KJV's. A chapter the Bible does not have says nothing, nor does a book it lacks.
pub fn nearest(books: &[WorkBook]) -> &'static System {
    let is_new = |osis: &str| UsfmBook::by_osis(osis).is_some_and(|b| b.testament == Testament::New);
    let has_new = books.iter().any(|b| is_new(b.osis));
    let apart = |system: &System| -> u32 {
        let differ = |book: &WorkBook| -> u32 {
            let known = system.book(book.osis).map_or(&[][..], |(_, b)| b.verse_counts);
            let chapters = book.verses.iter().enumerate().filter(|(_, &verses)| verses > 0);
            chapters.map(|(i, verses)| verses.abs_diff(known.get(i).map_or(0, |&v| v.into()))).sum()
        };
        books.iter().map(differ).sum()
    };
    let systems = crate::canon::SYSTEMS.iter().copied();
    let fitting = systems.filter(|s| !has_new || s.index_entries(Testament::New) > 0);
    fitting.min_by_key(|s| apart(s)).expect("there are systems with a New Testament")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_is_nearest_to_itself() {
        for s in crate::canon::SYSTEMS {
            let found = nearest(&s.work_books());
            let counts = |s: &System| s.books.iter().map(|b| (b.osis, b.verse_counts)).collect::<Vec<_>>();
            assert!(
                found.name == s.name || counts(s).iter().all(|b| counts(found).contains(b)),
                "{}: {}",
                s.name,
                found.name
            );
        }
    }

    #[test]
    fn nearest_by_what_a_bible_has() {
        let book =
            |osis: &'static str, verses: &[u32]| WorkBook { osis, verses: verses.to_vec(), ..WorkBook::default() };
        assert_eq!(nearest(&[]).name, "KJV");
        // Psalm 3 alone: 8 verses in English numbering, 9 where its title is the first
        assert_eq!(nearest(&[book("Ps", &[0, 0, 8])]).name, "KJV");
        assert_eq!(nearest(&[book("Ps", &[0, 0, 9])]).name, "Leningrad");
        // 3 John's 15 verses, Revelation 12's 18
        assert_eq!(nearest(&[book("3John", &[15])]).name, "NRSV");
        // a book only some have
        assert_eq!(nearest(&[book("Gen", &[31]), book("Tob", &[22])]).name, "KJVA");
        // one none has tells them apart by the rest
        assert_eq!(nearest(&[book("DanGr", &[21]), book("3John", &[14])]).name, "KJV");
    }
}
