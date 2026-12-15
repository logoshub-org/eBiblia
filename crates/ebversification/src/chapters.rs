// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! References as eBiblia writes them ("John 3", "3 John 1:2", "John 3:16-18"): what one names (`reference`), and the
//! chapter before or after it in a work's books (`step`); and the chapters any reference names (`chapters_in`).
//!
//! A book has one name in each language, the one shown (`names::display_name`); SWORD's own spelling ("III John") is
//! understood, and never given. `reference::verses` reads what a reader or a module writes, abbreviations and lists.

use std::sync::OnceLock;

use crate::names::{display_name, locales, Locale};
use crate::reference::verses_in;
use crate::system::WorkBook;
use crate::usfm_books::BOOKS;

/// What a reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    /// The book's OSIS id, in any of the versifications.
    pub book: &'static str,
    /// SWORD's English name.
    pub name: &'static str,
    /// None for a book alone ("Jude").
    pub chapter: Option<u32>,
    pub verse: Option<u32>,
    /// The last of several verses ("John 3:16-18").
    pub last_verse: Option<u32>,
}

/// What a reference names, its book written out in full in the locale, in English or in another of SWORD's languages,
/// or as its OSIS id. None when no versification has the book, or what follows it is not a chapter and verses.
pub fn reference(text: &str, locale: &Locale) -> Option<Reference> {
    static KNOWN: OnceLock<Vec<WorkBook<'static>>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let mut known: Vec<WorkBook> = Vec::new();
        let swords = crate::canon::SYSTEMS.iter().flat_map(|s| s.books).map(|b| (b.name, b.osis));
        for (name, osis) in swords.chain(BOOKS.iter().map(|b| (b.name, b.osis))) {
            if !known.iter().any(|k| (k.name, k.osis) == (name, osis)) {
                known.push(WorkBook { name, osis, ..WorkBook::default() });
            }
        }
        known
    });
    let text = text.trim();
    let named =
        |i: usize| Reference { book: known[i].osis, name: known[i].name, chapter: None, verse: None, last_verse: None };
    // the name whole first: one may end in a number ("Petri 1", 1 Peter in Latin)
    if let Some(found) = find(known, text, locale) {
        return Some(named(found));
    }
    let (book, numbers) = text.rsplit_once(' ')?;
    let (chapter, verse, last_verse) = read_numbers(numbers)?;
    Some(Reference { chapter: Some(chapter), verse, last_verse, ..named(find(known, book, locale)?) })
}

/// "3", "3:16" or "3:16-18" (or an en dash): the chapter, the verse, and the last verse when it is after the first.
fn read_numbers(text: &str) -> Option<(u32, Option<u32>, Option<u32>)> {
    let Some((chapter, verses)) = text.split_once(':') else { return Some((text.parse().ok()?, None, None)) };
    let chapter = chapter.parse().ok()?;
    let Some((first, last)) = verses.split_once(['-', '\u{2013}']) else {
        return Some((chapter, Some(verses.parse().ok()?), None));
    };
    let (first, last): (u32, u32) = (first.parse().ok()?, last.parse().ok()?);
    Some((chapter, Some(first), (last > first).then_some(last)))
}

/// A chapter of a work: one stepped to, or one a reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The book's place in the books.
    pub book: usize,
    pub chapter: u32,
    /// Where stepping back into the chapter starts.
    pub last_verse: u32,
}

/// The chapter `by` chapters on from the reference's (back, when negative; 0 is the chapter itself), across the books'
/// boundaries and over chapters with no verses. A chapter the books lack is stepped from as if it were there ("Joel 4"
/// back is Joel 3 in the KJV). None past either end, and when the reference names no chapter or a book not among these.
pub fn step(books: &[WorkBook], reference: &str, by: i32, locale: &Locale) -> Option<Step> {
    let (book, numbers) = reference.trim().rsplit_once(' ')?;
    let from = (find(books, book, locale)?, read_numbers(numbers)?.0);
    if from.1 == 0 {
        return None;
    }
    let mut chapters = books.iter().enumerate().flat_map(|(book, b)| {
        let numbered = (1..).zip(&b.verses).filter(|(_, &verses)| verses > 0);
        numbered.map(move |(chapter, &last_verse)| Step { book, chapter, last_verse })
    });
    let place = |s: &Step| (s.book, s.chapter);
    let nth = by.unsigned_abs() as usize;
    match by {
        0 => chapters.find(|s| place(s) == from),
        1.. => chapters.filter(|s| place(s) > from).nth(nth - 1),
        _ => {
            let before: Vec<Step> = chapters.take_while(|s| place(s) < from).collect();
            before.len().checked_sub(nth).map(|i| before[i])
        }
    }
}

/// The chapters a reference names ("Genesis 4-7", "Gen.4-Gen.7", "Ps 1; 3:2"), each once, in the order it names them.
pub fn chapters_in(books: &[WorkBook], reference: &str, locale: &Locale) -> Vec<Step> {
    let mut found: Vec<Step> = Vec::new();
    for verse in verses_in(reference, books, None, locale) {
        let chapter = u32::from(verse.chapter);
        if chapter > 0 && !found.iter().rev().any(|s| (s.book, s.chapter) == (verse.book, chapter)) {
            found.push(Step { book: verse.book, chapter, last_verse: books[verse.book].verses[chapter as usize - 1] });
        }
    }
    found
}

/// The book a name names: by its name in the locale (as it is shown or as SWORD spells it) or its OSIS id, then by its English
/// name, then by its name in another of SWORD's languages (a reference saved before the interface language changed),
/// when every language that has the name means the same book by it (SWORD's lists of abbreviations, "fr_abbrev", are not
/// languages: "Jn" is Jonah in Estonian's).
fn find(books: &[WorkBook], name: &str, locale: &Locale) -> Option<usize> {
    let wanted = display_name(name);
    books
        .iter()
        .position(|b| display_name(locale.translate(b.name)) == wanted || b.osis == name)
        .or_else(|| books.iter().position(|b| display_name(b.name) == wanted))
        .or_else(|| {
            let mut named = locales().filter(|l| !l.name.ends_with("_abbrev")).filter_map(|l| {
                books.iter().position(|b| {
                    let local = l.translate(b.name);
                    local != b.name && display_name(local) == wanted
                })
            });
            let first = named.next()?;
            named.all(|other| other == first).then_some(first)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ENGLISH;

    /// Three books, enough to cross a book's boundary both ways (the Swift tests' books).
    fn books() -> Vec<WorkBook<'static>> {
        vec![
            WorkBook { name: "Genesis", osis: "Gen", verses: vec![31, 25], ..WorkBook::default() },
            WorkBook { name: "I Samuel", osis: "1Sam", verses: vec![28], ..WorkBook::default() },
            WorkBook { name: "Revelation of John", osis: "Rev", verses: vec![20, 29], ..WorkBook::default() },
        ]
    }

    /// The chapter as (OSIS id, chapter, last verse).
    fn stepped(books: &[WorkBook<'static>], from: &str, by: i32, locale: &Locale) -> Option<(&'static str, u32, u32)> {
        step(books, from, by, locale).map(|s| (books[s.book].osis, s.chapter, s.last_verse))
    }

    #[test]
    fn the_chapters_a_reference_names() {
        let books = books();
        let named = |text: &str| {
            let found = chapters_in(&books, text, &ENGLISH);
            found.iter().map(|s| (books[s.book].osis, s.chapter, s.last_verse)).collect::<Vec<_>>()
        };
        assert_eq!(named("Genesis 1-2"), [("Gen", 1, 31), ("Gen", 2, 25)]);
        assert_eq!(named("Gen.2-1Sam.1"), [("Gen", 2, 25), ("1Sam", 1, 28)]);
        assert_eq!(named("Rev 2:3, 5; Gen 1; Rev 2:1"), [("Rev", 2, 29), ("Gen", 1, 31)], "each once");
        assert_eq!(named("Genesis 9"), []);
        assert_eq!(named("3:16"), []);
    }

    #[test]
    fn what_a_reference_names() {
        let read = |text: &str, locale: &str| {
            let r = reference(text, Locale::named(locale).unwrap())?;
            Some((r.book, r.chapter, r.verse, r.last_verse))
        };
        assert_eq!(read("1 John 3:16", "en"), Some(("1John", Some(3), Some(16), None)));
        assert_eq!(read("I John 3", "en"), Some(("1John", Some(3), None, None)), "as SWORD spells it");
        assert_eq!(read("Jn 3", "en"), None, "an abbreviation is for reference::verses");
        assert_eq!(read("Song of Solomon 2", "en"), Some(("Song", Some(2), None, None)));
        assert_eq!(read("Song of Solomon", "en"), Some(("Song", None, None, None)));
        assert_eq!(read("Jude", "en"), Some(("Jude", None, None, None)));
        assert_eq!(read("Revelation 22", "en"), Some(("Rev", Some(22), None, None)));
        assert_eq!(read("John 3:16-18", "en"), Some(("John", Some(3), Some(16), Some(18))));
        assert_eq!(read("John 3:16\u{2013}18", "en"), Some(("John", Some(3), Some(16), Some(18))));
        assert_eq!(read("1. Mose 3:1", "de"), Some(("Gen", Some(3), Some(1), None)));
        assert_eq!(read("1. Mose 3:1", "en"), Some(("Gen", Some(3), Some(1), None)), "another language's name");
        assert_eq!(read("Petri 1", "la"), Some(("1Pet", None, None, None)), "a name that ends in a number");
        assert_eq!(read("Petri 1 2:3", "la"), Some(("1Pet", Some(2), Some(3), None)));
        assert_eq!(read("1Sam 3", "en"), Some(("1Sam", Some(3), None, None)), "an OSIS id");
        for nothing in ["", "Nothing 3", "John three", "John 3:", "John 3:x", "John 3:16-", "3:16", "PocketSword"] {
            assert_eq!(read(nothing, "en"), None, "{nothing}");
        }
    }

    #[test]
    fn stepping_crosses_books_and_stops_at_the_ends() {
        let books = books();
        let at = |from, by| stepped(&books, from, by, &ENGLISH);
        assert_eq!(at("Genesis 1", 1), Some(("Gen", 2, 25)));
        assert_eq!(at("Genesis 2:5", 1), Some(("1Sam", 1, 28)));
        assert_eq!(at("1 Samuel 1", -1), Some(("Gen", 2, 25)));
        assert_eq!(at("Revelation 1", -1), Some(("1Sam", 1, 28)));
        assert_eq!(at("Genesis 1", -1), None, "the first chapter has none before it");
        assert_eq!(at("Revelation 2", 1), None, "the last has none after it");
        assert_eq!(at("Tobit 1", 1), None, "a book not among them");
        assert_eq!(at("Genesis", 1), None, "no chapter");
        assert_eq!(at("Genesis 0", 1), None);
        assert_eq!(at("Genesis 1", 0), Some(("Gen", 1, 31)));
        assert_eq!(at("Genesis 1", 3), Some(("Rev", 1, 20)));
        assert_eq!(at("Revelation 2", -4), Some(("Gen", 1, 31)));
        assert_eq!(at("Revelation 2", -5), None);
        assert_eq!(at("Genesis 1", i32::MAX), None);
        assert_eq!(at("Genesis 1", i32::MIN), None);
    }

    #[test]
    fn a_book_is_found_by_each_of_its_names() {
        let books = books();
        let de = Locale::named("de").unwrap();
        assert_eq!(stepped(&books, "1Sam 1", 1, &ENGLISH), Some(("Rev", 1, 20)));
        assert_eq!(stepped(&books, "1. Mose 1", 1, de), Some(("Gen", 2, 25)));
        assert_eq!(stepped(&books, "1 Samuel 1", 1, de), Some(("Rev", 1, 20)), "its English name");
        // a reference saved in another interface language
        assert_eq!(stepped(&books, "Genèse 1", 1, &ENGLISH), Some(("Gen", 2, 25)));
        assert_eq!(stepped(&books, "1. Mose 1", 1, &ENGLISH), Some(("Gen", 2, 25)));
    }

    #[test]
    fn chapters_the_books_lack() {
        let books = [
            WorkBook { name: "Esther", osis: "Esth", verses: vec![0, 0, 5, 0, 7], ..WorkBook::default() },
            WorkBook { name: "Job", osis: "Job", verses: vec![], ..WorkBook::default() },
            WorkBook { name: "Psalms", osis: "Ps", verses: vec![6, 12], ..WorkBook::default() },
        ];
        let at = |from, by| stepped(&books, from, by, &ENGLISH);
        assert_eq!(at("Esther 3", 1), Some(("Esth", 5, 7)), "over a chapter with no verses");
        assert_eq!(at("Esther 5", 1), Some(("Ps", 1, 6)), "over a book with none");
        assert_eq!(at("Psalms 1", -1), Some(("Esth", 5, 7)));
        assert_eq!(at("Esther 3", -1), None);
        assert_eq!(at("Esther 4", 1), Some(("Esth", 5, 7)), "from a chapter it lacks");
        assert_eq!(at("Esther 4", -1), Some(("Esth", 3, 5)));
        assert_eq!(at("Psalms 9", -1), Some(("Ps", 2, 12)));
        assert_eq!(at("Esther 4", 0), None);
    }

    /// Every book of every system, in every locale: on from its last chapter and back from its first, its reference in
    /// SWORD's spelling and as it is shown.
    #[test]
    fn every_book_steps_on_and_back() {
        for system in crate::canon::SYSTEMS {
            let books: Vec<WorkBook> = system.books.iter().map(WorkBook::from).collect();
            for locale in locales() {
                let last = books.len() - 1;
                for (i, b) in books.iter().enumerate() {
                    let name = locale.translate(b.name);
                    let end = b.verses.len();
                    let forms =
                        |chapter: usize| [format!("{} {chapter}", display_name(name)), format!("{name} {chapter}")];
                    for from in forms(end) {
                        let on = step(&books, &from, 1, locale).map(|s| (s.book, s.chapter));
                        assert_eq!(on, (i < last).then_some((i + 1, 1)), "{from} ({})", locale.name);
                    }
                    for from in forms(1) {
                        let back = step(&books, &from, -1, locale).map(|s| (s.book, s.chapter));
                        let before = i.checked_sub(1).map(|p| (p, books[p].verses.len() as u32));
                        assert_eq!(back, before, "{from} ({})", locale.name);
                    }
                }
            }
        }
    }
}
