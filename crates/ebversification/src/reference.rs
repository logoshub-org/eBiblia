// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! References as readers and modules write them ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1-Gen.1.3") read into
//! verses, as SWORD 1.9 reads them (its `parseVerseList` with ranges expanded, as SwordKit 0.2.0 called it), observed as a
//! black box on the references in the corpus's modules (`tools/ref_probe.cpp`, `tools/parity_refs.sh`).
//!
//! - **Books** are found by what is typed, in capitals, as the beginning of one of the locale's abbreviations or SWORD's
//!   English ones (`locales.rs`): the first of them all in alphabetical order that names a book the system has.
//! - **Numbers** after a book are a chapter, then (after `:` or `.`) a verse; a book alone is the whole book, a chapter
//!   alone the whole chapter. A bare number after `,` or `;` (or a space) is a verse of the chapter before when that
//!   reference named a verse, otherwise a chapter. Context runs on from one reference to the next; before a book is named
//!   numbers are in the book and chapter the reference is written in (`verses_in`), or name nothing. A full stop with no number after it ends a sentence ("Isa 53:5-6."), and a letter straight
//!   after a verse is a part of it ("Acts 5:21b-24").
//! - **Ranges** (`-`): an end `n` is a verse or a chapter as above; `n:m` is a chapter and verse; an end may name another
//!   book. `ff` and `f` straight after a verse run to the end of the chapter, or one verse on.
//!
//! A book's name written out in full is that book, whatever abbreviation begins so (`Parser::full_name`): what eBiblia
//! writes it reads, in every language (**Quirk**: SWORD knows a name only as an abbreviation, and misses some). In a USFM
//! Bible (`verses_in`) the Bible's own names for its books come first, whole ("Mak", Mark) or by their beginning.
//!
//! Where SWORD's reading is an accident, this reads what was meant and says so (**Quirk** in `docs/SWORD-FORMAT.md`):
//! - a chapter or verse past the end names nothing, and a range stops at the end of its chapter or book (SWORD runs on
//!   into the next chapters and books: "Gen 1:32" is its Genesis 2:1, "Ps 151" in the KJV its Proverbs 1);
//! - in a book of one chapter a lone number above 1 is a verse ("Jude 3"; SWORD reads chapter 3, which runs into
//!   Revelation); "Jude 1" is the chapter, as in SWORD, but "Jude 1-4" and "Jude 1, 3" are verses;
//! - a number before any book, where it is not known where the reference is written, names nothing ("3:16"; SWORD begins at
//!   Genesis 1:1);
//! - an OSIS grain (`Rom.6.23!a`) is its verse (SWORD reads the whole chapter);
//! - verse 0 is the chapter's heading, entry 0 (a psalm's title, `Ps.120.0`; SWORD steps back to the verse before);
//! - numbers either side of a space are separate (SWORD joins them: "Joh 2:24,25 21:17" is its 2:2521, which runs on into
//!   Revelation), so a list of references separated by spaces reads as the list (SWORD loses most of it).

use crate::locales::ENGLISH_ABBREVS;
use std::collections::HashMap;

use crate::names::{display_name, Locale};
use crate::system::{Book, System, WorkBook};
use crate::usfm_books::BOOKS;

/// One verse of a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verse {
    /// The book's place in the system's `books`.
    pub book: usize,
    pub chapter: u16,
    pub verse: u16,
}

impl Verse {
    pub fn book<'a>(&self, system: &'a System) -> &'a Book {
        &system.books[self.book]
    }

    /// "John 3:16", with the book's name in the locale.
    pub fn text(&self, system: &System, locale: &Locale) -> String {
        format!("{} {}:{}", locale.book_name(self.book(system)), self.chapter, self.verse)
    }

    /// "John.3.16".
    pub fn osis(&self, system: &System) -> String {
        format!("{}.{}.{}", self.book(system).osis, self.chapter, self.verse)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Number(u32),
    /// `:` or `.` between numbers
    Colon,
    Dash,
    Comma,
    Semicolon,
    Space,
    /// `!` and what follows it up to the next space: an OSIS grain
    Grain,
}

fn tokens(text: &str) -> Vec<(Token, usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let end_of = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (start, c) = chars[i];
        let token = if c.is_ascii_digit() {
            let mut n: u32 = 0;
            while i < chars.len() && chars[i].1.is_ascii_digit() {
                n = n.saturating_mul(10).saturating_add(chars[i].1 as u32 - '0' as u32);
                i += 1;
            }
            out.push((Token::Number(n.min(u16::MAX as u32)), start, end_of(i)));
            continue;
        } else if is_letter(c) {
            let mut w = String::new();
            while i < chars.len() && (is_letter(chars[i].1) || is_mark(chars[i].1)) {
                w.push(chars[i].1);
                i += 1;
            }
            out.push((Token::Word(w), start, end_of(i)));
            continue;
        } else if c == '!' {
            while i < chars.len() && !chars[i].1.is_whitespace() && !matches!(chars[i].1, ';' | ',' | '-') {
                i += 1;
            }
            out.push((Token::Grain, start, end_of(i)));
            continue;
        } else {
            match c {
                ':' | '.' => Token::Colon,
                '-' | '\u{2013}' | '\u{2014}' => Token::Dash,
                ',' => Token::Comma,
                ';' => Token::Semicolon,
                c if c.is_whitespace() => Token::Space,
                _ => Token::Space,
            }
        };
        out.push((token, start, end_of(i + 1)));
        i += 1;
    }
    out
}

/// Burmese digits are letters here: its books' names begin with them ("၁ ကော်", 1 Corinthians), a chapter's number never.
fn is_letter(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || matches!(c as u32, 0x1040..=0x1049)
}

/// Combining marks belong to the word they follow (Hebrew points, Devanagari and Burmese vowel signs).
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x0591..=0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E | 0x102B..=0x103E | 0x200C | 0x200D)
}

/// The book an abbreviation names, as SWORD finds it: of the locale's abbreviations and SWORD's English ones together, in
/// order of their letters, the first that begins with `typed` (in capitals) and names a book the system has. None when none
/// begins so; `Some(None)` when the system has none of the books they name.
pub fn find_book(books: &[WorkBook], locale: &Locale, typed: &str) -> Option<Option<usize>> {
    let typed = typed.trim().trim_end_matches('.').trim().to_uppercase();
    if typed.is_empty() {
        return None;
    }
    let beginning = |abbrevs: &'static [(&'static str, &'static str)]| {
        let from = abbrevs.partition_point(|(abbrev, _)| *abbrev < typed.as_str());
        abbrevs[from..].iter().take_while(|(abbrev, _)| abbrev.starts_with(typed.as_str())).peekable()
    };
    let (mut local, mut english) = (beginning(locale.abbrevs), beginning(&ENGLISH_ABBREVS));
    let mut named = None;
    loop {
        // the next of the two in order; the same one in both is the locale's
        let osis = match (local.peek(), english.peek()) {
            (Some((l, _)), Some((e, _))) if l == e => {
                english.next();
                local.next()
            }
            (Some((l, _)), Some((e, _))) if l < e => local.next(),
            (Some(_), None) => local.next(),
            (_, Some(_)) => english.next(),
            (None, None) => return named,
        }
        .map(|(_, osis)| *osis)?;
        let found = books.iter().position(|b| b.osis == osis);
        if found.is_some() {
            return Some(found);
        }
        named = Some(None);
    }
}

/// What a run of words named.
enum Named {
    Book(usize),
    /// a book the system lacks: what follows names nothing
    Missing,
}

/// Where a reference stands: what the next bare number means.
#[derive(Clone, Copy)]
struct Context {
    book: Option<usize>,
    chapter: u16,
    /// The last reference named a verse, so a bare number is a verse.
    verse_named: bool,
}

struct Parser<'a> {
    /// Read as SWORD does, its accidents included (for comparing with it)
    sword: bool,
    books: &'a [WorkBook<'a>],
    locale: &'a Locale,
    text: &'a str,
    /// The books' names in full, `folded`; empty when reading as SWORD does.
    names: HashMap<String, usize>,
    toks: Vec<(Token, usize, usize)>,
    pos: usize,
    /// Where the reference is written: what numbers before a book are in.
    from: Option<Verse>,
    out: Vec<Verse>,
}

/// A name as it is compared: in capitals, without spaces and full stops ("1 Sam." is "1Sam").
fn folded(name: &str) -> String {
    name.chars().filter(|&c| !c.is_whitespace() && c != '.').flat_map(char::to_uppercase).collect()
}

/// The books' names: the work's own, the surest of every book before the next of any, then in the locale and in English,
/// as SWORD spells them and as they are shown; `folded`.
fn full_names(books: &[WorkBook], locale: &Locale) -> HashMap<String, usize> {
    let mut names = HashMap::new();
    for nth in 0..books.iter().map(|b| b.own_names.len()).max().unwrap_or(0) {
        for (book, b) in books.iter().enumerate() {
            if let Some(name) = b.own_names.get(nth).map(|n| folded(n)).filter(|n| !n.is_empty()) {
                names.entry(name).or_insert(book);
            }
        }
    }
    let local = books.iter().map(|b| locale.translate(b.name)).enumerate();
    for (book, name) in local.chain(books.iter().map(|b| b.name).enumerate()) {
        names.entry(folded(name)).or_insert(book);
        names.entry(folded(&display_name(name))).or_insert(book);
    }
    names
}

/// A point named so far: a whole book, a whole chapter or a verse.
#[derive(Clone, Copy, Debug)]
enum Point {
    Book(usize),
    Chapter(usize, u16),
    Verse(usize, u16, u16),
}

impl<'a> Parser<'a> {
    fn peek(&self, ahead: usize) -> Option<&Token> {
        self.toks.get(self.pos + ahead).map(|t| &t.0)
    }

    fn skip_spaces(&mut self) {
        while self.peek(0) == Some(&Token::Space) {
            self.pos += 1;
        }
    }

    fn chapters(&self, book: usize) -> u16 {
        self.books[book].verses.len() as u16
    }

    fn verses(&self, book: usize, chapter: u16) -> u16 {
        self.books[book].verses.get(chapter as usize - 1).map_or(0, |&v| v.min(u16::MAX.into()) as u16)
    }

    /// A book named in full at the current position, by the longest name that fits, and where the name ends. A name that
    /// ends in a number ("Petri 1", 1 Peter in Latin) fits only where a space or nothing follows ("Petri 1 2:3"), so that
    /// the number is not a chapter's.
    fn full_name(&self) -> Option<(usize, usize)> {
        if self.names.is_empty() {
            return None;
        }
        let from = self.toks[self.pos].1;
        let outside = |c: char| c.is_whitespace() || c == '.';
        // no name has more pieces than this
        let most = (self.pos + 20).min(self.toks.len());
        (self.pos + 1..=most).rev().find_map(|end| {
            let (last, _, to) = &self.toks[end - 1];
            if self.text[from..*to].starts_with(outside) || self.text[from..*to].ends_with(outside) {
                return None;
            }
            if matches!(last, Token::Number(_)) && !matches!(self.toks.get(end), None | Some((Token::Space, ..))) {
                return None;
            }
            self.names.get(&folded(&self.text[from..*to])).map(|&book| (end, book))
        })
    }

    /// A dot after a book's name ("Gen. 1").
    fn skip_dot(&mut self) {
        if self.peek(0) == Some(&Token::Colon) && !matches!(self.peek(1), Some(Token::Number(_))) {
            self.pos += 1;
        }
    }

    /// Where each run of words that could make a book's name ends, from the current position: [number [.] [space]] word
    /// ([space or .] word)*.
    fn word_runs(&self) -> Vec<usize> {
        let is_gap = |i: usize| matches!(self.toks.get(i).map(|t| &t.0), Some(Token::Space | Token::Colon));
        let mut i = self.pos;
        if let Some(Token::Number(_)) = self.peek(0) {
            i += 1;
            while is_gap(i) {
                i += 1;
            }
        }
        let mut ends = Vec::new();
        while let Some((Token::Word(_), ..)) = self.toks.get(i) {
            i += 1;
            ends.push(i);
            while is_gap(i) {
                i += 1;
            }
        }
        ends
    }

    /// The book whose own name begins so, when one alone does (or, with `first`, the first that does).
    fn own_beginning(&self, typed: &str, first: bool) -> Option<usize> {
        let typed = folded(typed);
        typed.chars().nth(1)?; // one letter says too little
        let begins = |b: &WorkBook| b.own_names.iter().any(|n| folded(n).starts_with(&typed));
        let mut found = self.books.iter().enumerate().filter(|(_, b)| begins(b)).map(|(i, _)| i);
        let book = found.next()?;
        (first || found.next().is_none()).then_some(book)
    }

    /// The book a run of words names by its beginning: the one book of the work's own whose name begins so, else by SWORD's
    /// abbreviations (`find_book`), else the first of several of the work's own.
    fn beginning(&self, typed: &str) -> Option<Named> {
        let own = |first| self.own_beginning(typed, first).map(Named::Book);
        own(false)
            .or_else(|| find_book(self.books, self.locale, typed)?.map(Named::Book))
            .or_else(|| own(true))
            .or_else(|| find_book(self.books, self.locale, typed).map(|_| Named::Missing))
    }

    /// A book named by its USFM code in capitals ("JUD 1:3", "PS2.1.1"), as a link in a USFM Bible does: that book, and no
    /// other where the work lacks it ("JUD" begins Judges too, "PSS" is the Psalms); and where the code ends. In a work that
    /// is not a USFM Bible only the codes past the 66 books' count, as the 66's are abbreviations there.
    fn code(&self) -> Option<(usize, Named)> {
        let start = self.toks[self.pos].1;
        let typed = self.text.get(start..start + 3)?;
        let place = BOOKS.iter().position(|b| b.code == typed)?;
        if place < 66 && self.books.iter().all(|b| b.own_names.is_empty()) {
            return None;
        }
        let end = self.toks.iter().position(|t| t.2 == start + 3)? + 1;
        let next = |i: usize| self.toks.get(end + i).map(|t| &t.0);
        // part of a longer name ("SIR", "PSS OF SOLOMON")
        if matches!(next(0), Some(Token::Word(_)))
            || (next(0) == Some(&Token::Space) && matches!(next(1), Some(Token::Word(_))))
        {
            return None;
        }
        // "PS2:3", "PS2, 5" are Psalm 2; "PS2 1:1", "PS2.1.1" are Psalm 151
        if typed.starts_with("PS") && typed.ends_with(|c: char| c.is_ascii_digit()) {
            let number = |i| matches!(next(i), Some(Token::Number(_)));
            let chapter = match next(0) {
                Some(Token::Space) => number(1) && !matches!(next(2), Some(Token::Word(_))),
                Some(Token::Colon) => number(1) && next(2) == Some(&Token::Colon) && number(3),
                _ => false,
            };
            if !chapter {
                return None;
            }
        }
        // a Bible may write its own name for another book so
        let own = |b: &WorkBook| b.osis != BOOKS[place].osis && b.own_names.contains(&typed);
        if self.books.iter().any(own) {
            return None;
        }
        let book = self.books.iter().position(|b| b.osis == BOOKS[place].osis);
        Some((end, book.map_or(Named::Missing, Named::Book)))
    }

    /// Whether the number `ahead` has the letter of a part of a verse straight after it ("21a", "21b-24").
    fn has_part(&self, ahead: usize) -> bool {
        let at = self.pos + ahead;
        match (self.toks.get(at), self.toks.get(at + 1)) {
            (Some((Token::Number(_), _, end)), Some((Token::Word(letter), start, _))) => {
                start == end && matches!(letter.as_str(), "a" | "b" | "c" | "d" | "e")
            }
            _ => false,
        }
    }

    /// A book named at the current position: by the longest run of words (with a number before, "1 John", "1. Mose") that
    /// is its name in full or begins an abbreviation, the name first; the position moves past it.
    fn book(&mut self) -> Option<Named> {
        let start = self.pos;
        if start < self.toks.len() && !self.sword {
            if let Some((end, named)) = self.code() {
                self.pos = end;
                self.skip_dot();
                return Some(named);
            }
        }
        // "21b" is part of a verse, unless it is a book with its chapter after it ("1c 3:16")
        if self.has_part(0) {
            let after = self.toks[start + 2..].iter().map(|t| &t.0).find(|t| **t != Token::Space);
            if !matches!(after, Some(Token::Number(_))) {
                return None;
            }
        }
        let ends = self.word_runs();
        let full = self.full_name();
        let past_name = full.map_or(start, |(end, _)| end);
        for &end in ends.iter().rev().filter(|&&end| end > past_name) {
            let typed = &self.text[self.toks[start].1..self.toks[end - 1].2];
            if let Some(found) = self.beginning(typed) {
                self.pos = end;
                self.skip_dot();
                return Some(found);
            }
        }
        if let Some((end, book)) = full {
            self.pos = end;
            self.skip_dot();
            return Some(Named::Book(book));
        }
        // a number joined to a word that names no book ("2Kor", "2. Kor" in English) names nothing; one before a full stop and
        // a book ("6. Mt 2:1") is the end of the reference before
        if !ends.is_empty()
            && matches!(self.peek(0), Some(Token::Number(_)))
            && self.toks[start].2 == self.toks[start + 1].1
        {
            if !self.sword && self.peek(1) == Some(&Token::Colon) {
                self.pos += 1;
                while matches!(self.peek(0), Some(Token::Colon | Token::Space)) {
                    self.pos += 1;
                }
                let named = matches!(self.book(), Some(Named::Book(_)));
                self.pos = start;
                if named {
                    return None;
                }
            }
            self.pos = ends[0];
            return Some(Named::Missing);
        }
        None
    }

    /// A number, and past the letter of a part of a verse after it ("21a" is verse 21).
    fn number(&mut self) -> Option<u16> {
        let part = self.has_part(0);
        match self.peek(0) {
            Some(Token::Number(n)) => {
                let n = *n as u16;
                self.pos += 1 + part as usize;
                Some(n)
            }
            _ => None,
        }
    }

    /// `:` (or `.`) then a number, with spaces around them. With no number after it, it is punctuation, passed over ("Gen
    /// 1:", the end of a sentence in "Isa 53:5-6."). So is a full stop before a space where the number before it is a verse
    /// already ("Isa 53:5-6. 8"), or where what follows is a book's name ("Isa 53. 1 Cor 2"); SWORD reads on over these.
    fn colon_number(&mut self, is_verse: bool) -> Option<u16> {
        let save = self.pos;
        self.skip_spaces();
        if self.peek(0) != Some(&Token::Colon) {
            self.pos = save;
            return None;
        }
        let stop = self.text[self.toks[self.pos].1..].starts_with('.') && self.peek(1) == Some(&Token::Space);
        self.pos += 1;
        self.skip_spaces();
        if stop && !self.sword {
            let next = self.pos;
            let ends = is_verse || self.book().is_some();
            self.pos = next;
            if ends {
                return None;
            }
        }
        self.number()
    }

    /// A point after a book (or in the context): chapter[:verse], or in a book of one chapter a verse.
    fn point(&mut self, book: usize, explicit_book: bool, ctx: &Context) -> Option<Point> {
        // the dot of an OSIS reference between book and chapter ("Rom.6")
        if explicit_book && self.peek(0) == Some(&Token::Colon) && matches!(self.peek(1), Some(Token::Number(_))) {
            self.pos += 1;
        }
        let Some(first) = self.number() else {
            return explicit_book.then_some(Point::Book(book));
        };
        if let Some(second) = self.colon_number(!explicit_book && ctx.verse_named) {
            return Some(Point::Verse(book, first, second));
        }
        if explicit_book {
            if self.chapters(book) == 1 && (first > 1 || self.verses_follow()) && !self.sword {
                return Some(Point::Verse(book, 1, first)); // Quirk: SWORD reads a chapter here
            }
            return Some(Point::Chapter(book, first));
        }
        if ctx.verse_named {
            Some(Point::Verse(book, ctx.chapter, first))
        } else {
            Some(Point::Chapter(book, first))
        }
    }

    /// Whether a range's end or a list's next number follows ("Jude 1-2", "Jude 1, 3"), not another book or a chapter and
    /// verse: the number before is then a verse of a book of one chapter.
    fn verses_follow(&mut self) -> bool {
        let save = self.pos;
        self.skip_spaces();
        let mut follow = false;
        if matches!(self.peek(0), Some(Token::Dash | Token::Comma)) {
            self.pos += 1;
            self.skip_spaces();
            follow = self.book().is_none() && self.number().is_some() && self.peek(0) != Some(&Token::Colon);
        }
        self.pos = save;
        follow
    }

    /// A point carried on as SWORD normalises: a verse past its chapter's end into the next chapters, a chapter past its
    /// book's end into the next books, verse 0 back to the verse before, chapter 0 back to the chapter before; past the
    /// end of the system, its last verse.
    fn carry(&self, (mut b, mut c, mut v): (usize, u16, u16)) -> Option<(usize, u16, u16)> {
        let last = self.books.len() - 1;
        let end = (last, self.chapters(last), self.verses(last, self.chapters(last)));
        loop {
            if c == 0 {
                if b == 0 {
                    return None;
                }
                b -= 1;
                c = self.chapters(b);
                continue;
            }
            if c > self.chapters(b) {
                c -= self.chapters(b);
                b += 1;
                if b > last {
                    return Some(end);
                }
                continue;
            }
            if v == 0 {
                if c > 1 {
                    c -= 1;
                } else if b > 0 {
                    b -= 1;
                    c = self.chapters(b);
                } else {
                    return None;
                }
                v = self.verses(b, c);
                continue;
            }
            if v > self.verses(b, c) {
                v -= self.verses(b, c);
                c += 1;
                if c > self.chapters(b) {
                    c = 1;
                    b += 1;
                    if b > last {
                        return Some(end);
                    }
                }
                continue;
            }
            return Some((b, c, v));
        }
    }

    /// A point as SWORD holds it once carried on (`carry`).
    fn normalise(&self, p: Point) -> Option<Point> {
        match p {
            Point::Book(_) => Some(p),
            Point::Chapter(b, c) => self.carry((b, c, 1)).map(|(b, c, _)| Point::Chapter(b, c)),
            Point::Verse(b, c, v) => self.carry((b, c, v)).map(|(b, c, v)| Point::Verse(b, c, v)),
        }
    }

    /// Appends the verses from `from` to `to` (both included).
    fn emit_range(&mut self, from: Point, to: Option<Point>) {
        let start = |p: Point| match p {
            Point::Book(b) => (b, 1, 1),
            Point::Chapter(b, c) => (b, c, 1),
            Point::Verse(b, c, v) => (b, c, v),
        };
        let (first, last) = if self.sword {
            // SWORD: a chapter past the end carries on whole; a verse past the end carries on
            let first = match from {
                Point::Chapter(b, c) => self.carry((b, c, 1)).map(|(b, c, _)| (b, c, 1)),
                p => self.carry(start(p)),
            };
            let last = match to.unwrap_or(from) {
                Point::Book(b) => Some((b, self.chapters(b), self.verses(b, self.chapters(b)))),
                Point::Chapter(b, c) => self.carry((b, c, 1)).map(|(b, c, _)| (b, c, self.verses(b, c))),
                Point::Verse(b, c, v) => self.carry((b, c, v)),
            };
            match (first, last) {
                (Some(f), Some(l)) => (f, l),
                (Some(f), None) => (f, f),
                _ => return,
            }
        } else {
            let first = start(from);
            let (b, c, v) = first;
            if c == 0 || c > self.chapters(b) || (matches!(from, Point::Verse(..)) && v > self.verses(b, c)) {
                return;
            }
            if v == 0 && to.is_none() {
                // verse 0: the chapter's heading (a psalm's title), itself (Quirk: SWORD steps back a verse)
                self.out.push(Verse { book: b, chapter: c, verse: 0 });
                return;
            }
            // a range's end is held to its chapter and book (Quirk: SWORD runs on)
            let (lb, mut lc, mut lv) = match to.unwrap_or(from) {
                Point::Book(b) => (b, self.chapters(b), self.verses(b, self.chapters(b))),
                Point::Chapter(b, c) => (b, c, u16::MAX),
                Point::Verse(b, c, v) => (b, c, v),
            };
            if lc > self.chapters(lb) {
                lc = self.chapters(lb);
                lv = u16::MAX;
            }
            if lc == 0 {
                return;
            }
            lv = lv.min(self.verses(lb, lc));
            (first, (lb, lc, lv))
        };
        // an end before the start: the start alone
        let last = if last < first { first } else { last };
        let (lb, lc, lv) = last;
        let (mut b, mut c, mut v) = first;
        v = v.max(1);
        loop {
            // a USFM Bible may lack a chapter
            if v <= self.verses(b, c) {
                self.out.push(Verse { book: b, chapter: c, verse: v });
            }
            if (b, c, v) >= (lb, lc, lv) {
                break;
            }
            if v < self.verses(b, c) {
                v += 1;
            } else if c < self.chapters(b) {
                c += 1;
                v = 1;
            } else if b + 1 < self.books.len() {
                b += 1;
                c = 1;
                v = 1;
            } else {
                break;
            }
        }
    }

    fn run(&mut self) {
        // before a book is named, numbers are in the book and chapter the reference is written in, or name nothing (Quirk:
        // SWORD begins at Genesis 1:1 when it is told no place)
        let genesis = self.books.iter().position(|b| b.osis == "Gen").filter(|_| self.sword);
        let mut ctx = Context {
            book: self.from.map(|v| v.book).or(genesis),
            chapter: self.from.map_or(1, |v| v.chapter),
            verse_named: true,
        };
        loop {
            // separators between references
            while matches!(
                self.peek(0),
                Some(Token::Space | Token::Comma | Token::Semicolon | Token::Colon | Token::Dash | Token::Grain)
            ) {
                // a name may begin with a character read as a separator (a Burmese digit)
                if self.full_name().is_some() {
                    break;
                }
                self.pos += 1;
            }
            if self.pos >= self.toks.len() {
                break;
            }
            let explicit = match self.book() {
                Some(Named::Book(b)) => Some(b),
                Some(Named::Missing) => {
                    // a book this system lacks: its numbers name nothing
                    ctx.book = None;
                    continue;
                }
                None => None,
            };
            if explicit.is_none() && matches!(self.peek(0), Some(Token::Word(_))) {
                // a word that names no book: what follows it, up to the next book, names nothing
                ctx.book = None;
                self.pos += 1;
                continue;
            }
            let Some(book) = explicit.or(ctx.book) else {
                self.pos += 1;
                continue;
            };
            self.skip_spaces();
            let Some(mut from) = self.point(book, explicit.is_some(), &ctx) else {
                self.pos += 1;
                continue;
            };
            // SWORD carries an overflowing point on at once, and what follows reads from where it landed
            if self.sword {
                if let Some(p) = self.normalise(from) {
                    from = p;
                }
            }
            // an OSIS grain belongs to its verse (Quirk: SWORD reads the whole chapter)
            if self.peek(0) == Some(&Token::Grain) {
                self.pos += 1;
                if let (true, Point::Verse(b, c, _)) = (self.sword, from) {
                    from = Point::Chapter(b, c);
                }
            }
            let mut to = None;
            // ff, f straight after a verse
            if let (Point::Verse(b, c, v), Some(Token::Word(w))) = (from, self.peek(0)) {
                let attached = self.toks[self.pos].1 == self.toks[self.pos - 1].2;
                if attached && (w == "ff" || w == "f") {
                    let end = if w == "ff" { self.verses(b, c) } else { v + 1 };
                    to = Some(Point::Verse(b, c, end));
                    self.pos += 1;
                }
            }
            // a range
            let save = self.pos;
            self.skip_spaces();
            if to.is_none() && self.peek(0) == Some(&Token::Dash) {
                self.pos += 1;
                self.skip_spaces();
                let from_book = match from {
                    Point::Book(b) | Point::Chapter(b, _) | Point::Verse(b, _, _) => b,
                };
                let range_ctx = Context {
                    book: Some(from_book),
                    chapter: match from {
                        Point::Verse(_, c, _) | Point::Chapter(_, c) => c,
                        Point::Book(_) => 1,
                    },
                    verse_named: matches!(from, Point::Verse(..)),
                };
                to = match self.book() {
                    Some(Named::Book(eb)) => {
                        self.skip_spaces();
                        self.point(eb, true, &range_ctx)
                    }
                    Some(Named::Missing) => None,
                    None => self.point(from_book, false, &range_ctx),
                };
                if self.peek(0) == Some(&Token::Grain) {
                    self.pos += 1;
                    if let (true, Some(Point::Verse(b, c, _))) = (self.sword, to) {
                        to = Some(Point::Chapter(b, c));
                    }
                }
            } else if to.is_none() {
                self.pos = save;
            }
            if self.sword {
                to = to.map(|p| self.normalise(p).unwrap_or(p));
            }
            self.emit_range(from, to);
            ctx = match to.unwrap_or(from) {
                Point::Book(b) => Context { book: Some(b), chapter: 1, verse_named: false },
                Point::Chapter(b, c) => Context { book: Some(b), chapter: c, verse_named: false },
                Point::Verse(b, c, _) => Context { book: Some(b), chapter: c, verse_named: true },
            };
        }
    }
}

/// The verses a reference names, in order, ranges expanded, in `system`; book names read in `locale` and in English.
pub fn verses(text: &str, system: &System, locale: &Locale) -> Vec<Verse> {
    verses_in(text, &system.work_books(), None, locale)
}

/// The verses a reference names in a work's books: a USFM Bible's own, by its own names for them as well. `from` is where
/// it is written: a commentary's "24:2; Jud 6:17" at Genesis 15 begins in Genesis, and its "7, 9" in the chapter.
pub fn verses_in(text: &str, books: &[WorkBook], from: Option<Verse>, locale: &Locale) -> Vec<Verse> {
    read(text, books, from, locale, false)
}

/// The verses as SWORD reads them, its accidents included (the Quirks above): for comparing with SWORD.
pub fn verses_as_sword(text: &str, system: &System, locale: &Locale) -> Vec<Verse> {
    read(text, &system.work_books(), None, locale, true)
}

fn read(text: &str, books: &[WorkBook], from: Option<Verse>, locale: &Locale, sword: bool) -> Vec<Verse> {
    let names = if sword { HashMap::new() } else { full_names(books, locale) };
    let mut parser = Parser { sword, books, locale, text, names, toks: tokens(text), pos: 0, from, out: Vec::new() };
    parser.run();
    parser.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{system, ENGLISH};

    fn read(text: &str) -> Vec<String> {
        let kjv = system(None).unwrap();
        verses(text, kjv, &ENGLISH).iter().map(|v| v.osis(kjv)).collect()
    }

    fn count(text: &str) -> usize {
        read(text).len()
    }

    #[test]
    fn the_apps_forms() {
        assert_eq!(read("Jn 3:16"), ["John.3.16"]);
        assert_eq!(count("Genesis 4-5"), 58);
        assert_eq!(read("Genesis 4:25-26"), ["Gen.4.25", "Gen.4.26"]);
        assert_eq!(count("Psalms 7, 27, 31"), 55);
        assert_eq!(count("III John 1"), 14);
        assert_eq!(count("Rom 5, 8:1-4"), 25);
        assert_eq!(count("1 Samuel 18-20"), 96);
        assert!(read("").is_empty());
        let in_system = |text: &str, name: &str| verses(text, system(Some(name)).unwrap(), &ENGLISH).len();
        assert_eq!(in_system("Rom 5, 8:1-4", "Vulg"), 25);
        assert_eq!(in_system("1 Samuel 18-20", "NRSV"), 96);
    }

    /// YouVersion's and Paratext's codes: each its own book, or nothing in a work without it.
    #[test]
    fn usfm_codes() {
        use crate::usfm_books::BOOKS;
        for (i, b) in BOOKS.iter().enumerate() {
            let [spaced, dotted] = [format!("{} 1:1", b.code), format!("{}.1.1", b.code)];
            let own = if i < 66 { vec![format!("{}.1.1", b.osis)] } else { vec![] };
            assert_eq!((read(&spaced), read(&dotted)), (own.clone(), own), "{}", b.code);
        }
        // not codes: abbreviations, and names that begin so
        assert_eq!(read("Pss 1:1"), ["Ps.1.1"]);
        assert_eq!(read("PS2:3"), ["Ps.2.3"]);
        assert_eq!(read("Ps2 5"), read("Ps 2 5"));
        assert_eq!(read("PS 2:3; PSALMS 1:1"), ["Ps.2.3", "Ps.1.1"]);
        assert_eq!(read("JHN.3.16-18"), ["John.3.16", "John.3.17", "John.3.18"]);
        // a missing book's numbers name nothing, and the next book reads on
        assert_eq!(read("PSS 1:1, 5; S3Y 1:2; PS2 1:1-PS2 1:3; JHN 3:16"), ["John.3.16"]);

        // a USFM Bible: any code in capitals is its book, unless the Bible calls another book so
        let bible = |names: &[(&'static str, &'static str, &[&'static str])]| -> Vec<WorkBook<'static>> {
            let book = |b: &(&'static str, &'static str, &[&'static str])| WorkBook {
                name: b.0,
                osis: b.1,
                verses: vec![40; 5],
                own_names: b.2.to_vec(),
            };
            names.iter().map(book).collect()
        };
        let first = |text: &str, books: &[WorkBook<'static>]| {
            verses_in(text, books, None, &ENGLISH).first().map(|v| books[v.book].osis)
        };
        let old = bible(&[("Judges", "Judg", &["Jud", "JDG"]), ("Psalms", "Ps", &["PSA"])]);
        assert_eq!(first("JUD 1:1", &old), None);
        assert_eq!(first("Jud 1:1", &old), Some("Judg"));
        assert_eq!(first("JDG 1:1", &old), Some("Judg"));
        let new = bible(&[("John", "John", &["Jon", "JHN"]), ("Jude", "Jude", &["JUD"])]);
        assert_eq!(first("JON 1:1", &new), None);
        assert_eq!(first("JUD 1:1", &new), Some("Jude"));
        let capitals = bible(&[("Judges", "Judg", &["JUD", "JDG"]), ("Psalms 152-155", "5ApocSyrPss", &["PS3"])]);
        assert_eq!(first("JUD 1:1", &capitals), Some("Judg"));
        assert_eq!(first("PS3 1:1", &capitals), Some("5ApocSyrPss"));
    }

    /// Every book's name, in every locale and system, as SWORD spells it, as it is shown and in English: a reference with it
    /// reads as that book's.
    #[test]
    fn what_is_written_is_read_back() {
        for system in crate::canon::SYSTEMS {
            for locale in crate::locales() {
                for (book, b) in system.books.iter().enumerate() {
                    let local = locale.book_name(b);
                    for name in [local.to_string(), display_name(local), display_name(b.name)] {
                        let first = Verse { book, chapter: 1, verse: 1 };
                        let read = verses(&format!("{name} 1:1; {name} 1:1, 1"), system, locale);
                        assert_eq!(read, [first; 3], "{name} ({}, {})", locale.name, system.name);
                    }
                }
            }
        }
    }

    #[test]
    fn swords_accidents_are_not_copied() {
        assert_eq!(read("Jude 3"), ["Jude.1.3"]);
        assert!(read("Gen 1:32").is_empty());
        assert!(read("Ps 151").is_empty());
        assert_eq!(read("John 21:25-26"), ["John.21.25"]);
        assert_eq!(read("Rom.6.23!a"), ["Rom.6.23"]);
    }

    #[test]
    fn parts_of_verses() {
        assert_eq!(read("Acts 5:21b-24"), ["Acts.5.21", "Acts.5.22", "Acts.5.23", "Acts.5.24"]);
        assert_eq!(count("Acts 5:17-21a"), 5);
        assert_eq!(read("Mt 5:3a, 5b; 6:1a"), ["Matt.5.3", "Matt.5.5", "Matt.6.1"]);
        assert_eq!(read("Gen 2:4a."), ["Gen.2.4"]);
        assert_eq!(read("1c 3:16"), read("1 Cor 3:16"), "a book, with its chapter after it");
    }

    #[test]
    fn verses_of_a_book_of_one_chapter() {
        assert_eq!(read("Jude 1-2"), ["Jude.1.1", "Jude.1.2"]);
        assert_eq!(count("3JN 1-4"), 4);
        assert_eq!(read("Jude 1, 3"), ["Jude.1.1", "Jude.1.3"]);
        assert_eq!(count("Jude 1"), 25);
        assert_eq!(count("Jude 1, 2 Pet 1:1"), 26);
        assert_eq!(read("Jude 1:1-2"), ["Jude.1.1", "Jude.1.2"]);
    }

    #[test]
    fn numbers_before_a_book_name_nothing() {
        assert!(read("3:16").is_empty());
        assert_eq!(read("3:16; John 3:16"), ["John.3.16"]);
        // unless it is known where they are written
        let kjv = system(None).unwrap();
        let at = Verse { book: kjv.book("Judg").unwrap().0, chapter: 6, verse: 17 };
        let read = |text: &str| -> Vec<String> {
            verses_in(text, &kjv.work_books(), Some(at), &ENGLISH).iter().map(|v| v.osis(kjv)).collect()
        };
        assert_eq!(read("7,9; 8:14; 1Sa 14:9,10"), ["Judg.6.7", "Judg.6.9", "Judg.8.14", "1Sam.14.9", "1Sam.14.10"]);
    }

    /// A USFM Bible's references, by its own names for its books and in its own verses (PocketSword's Swift tests' cases).
    #[test]
    fn a_usfm_bibles_references() {
        let book = |name, osis, verses: &[u32], own_names: &[&'static str]| WorkBook {
            name,
            osis,
            verses: verses.to_vec(),
            own_names: own_names.to_vec(),
        };
        let books = [
            book("Psalms", "Ps", &[6, 12, 8], &["Ps", "Psalms", "PSA"]),
            book("I Samuel", "1Sam", &[28, 36], &["1 Sam", "1 Samuel", "First Book of Samuel", "1SA"]),
            book("Matthew", "Matt", &[25, 23], &["Mt", "Matthew", "Gospel of Matthew", "MAT"]),
            book("Mark", "Mark", &[0, 28, 0, 41], &["Mak", "Mak", "MRK"]),
            book("John", "John", &[51], &["Jon", "Jon", "JHN"]),
            book("Jude", "Jude", &[25], &["Jud", "Jude", "JUD"]),
        ];
        let read = |text: &str| -> Vec<String> {
            let found = verses_in(text, &books, None, &ENGLISH);
            found.iter().map(|v| format!("{} {}:{}", books[v.book].osis, v.chapter, v.verse)).collect()
        };
        assert_eq!(read("Ps 2:1; 3:4-6, 8; Mt 1:2"), ["Ps 2:1", "Ps 3:4", "Ps 3:5", "Ps 3:6", "Ps 3:8", "Matt 1:2"]);
        for samuel in ["1 Sam 2:3", "1Sa 2:3", "1Sam.2.3", "1SA 2:3", "First Book of Samuel 2:3"] {
            assert_eq!(read(samuel), ["1Sam 2:3"], "{samuel}");
        }
        assert_eq!(read("Matt. 2.5\u{2013}6"), ["Matt 2:5", "Matt 2:6"]);
        assert_eq!(read("Gospel of Matthew 2:1"), ["Matt 2:1"]);
        assert_eq!(read("Mt 1:24-2:1"), ["Matt 1:24", "Matt 1:25", "Matt 2:1"]);
        assert_eq!(read("Jude 3"), ["Jude 1:3"]);
        assert_eq!(read("Ps 1").len(), 6);
        assert_eq!(read("Matt.1.24-Matt.2.1 Ps.3.2"), ["Matt 1:24", "Matt 1:25", "Matt 2:1", "Ps 3:2"]);
        assert!(read("Gen 1:1; Ps 2:99; Ps 9:1").is_empty());
        assert!(read("3:4").is_empty());
        // its own names before SWORD's abbreviations (Jonah), and none for the chapters it lacks
        assert_eq!(read("(Mak 2:5; Jon 1:3)"), ["Mark 2:5", "John 1:3"]);
        assert_eq!(read("Mak").len(), 28 + 41);
        assert_eq!(read("Mak 1-2").len(), 28);
        assert!(read("Mak 3").is_empty());
    }

    /// A full stop (or a colon) with no number after it is punctuation, not the mark between a chapter and a verse.
    #[test]
    fn a_full_stop_ends_a_sentence() {
        let two = ["Isa.53.5", "Isa.53.6"];
        for text in ["Isa 53:5-6.", "Isa 53.5-6.", "Isa 53:5, 6.", "Isa 53:5-6:", "Isa 53:5-6.)", "Isa 53:5. 6"] {
            assert_eq!(read(text), two, "{text}");
        }
        assert_eq!(count("Mt 27:1-2,11-31."), 23);
        assert_eq!(read("Isa 53:5-6. 8"), ["Isa.53.5", "Isa.53.6", "Isa.53.8"]);
        assert_eq!(read("Isa 53:5,6. Mt 2:1"), ["Isa.53.5", "Isa.53.6", "Matt.2.1"]);
        assert_eq!(read("Isa 53:5-6. 1 Cor 2:1"), ["Isa.53.5", "Isa.53.6", "1Cor.2.1"]);
        assert_eq!(count("Isa 53. 1 Cor 2"), 12 + 16);
        assert_eq!(count("Isa 53."), 12);
        assert_eq!(read("Jude 3."), ["Jude.1.3"]);
        assert_eq!(count("Ps.78.-Ps.78.37"), 37);
        assert!(read("2. Kor 3:4").is_empty());
        // between a chapter and its verse, with a space too
        assert_eq!(read("Isa. 53. 5."), ["Isa.53.5"]);
        assert_eq!(read("Isa 53: 5"), ["Isa.53.5"]);
    }
}
