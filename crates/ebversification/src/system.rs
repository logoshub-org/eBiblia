// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Versification systems as static tables (`canon.rs`, generated from SWORD's headers by `tools/gen_canon.py`).
//! A verse's place in a testament's index is `chapter_entries[chapter - 1] + verse`, so a lookup is two array reads.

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
