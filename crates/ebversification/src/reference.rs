// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! References as readers and modules write them ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1-Gen.1.3") read into
//! verses, as SWORD 1.9 reads them (its `parseVerseList` with ranges expanded, as SwordKit 0.2.0 called it), observed as a
//! black box on the references in the corpus's modules (`tools/ref_probe.cpp`, `tools/parity_refs.sh`).
//!
//! - **Books** are found by what is typed, in capitals, as the beginning of one of the locale's abbreviations or SWORD's
//!   English ones (`locales.rs`): the first in order that begins so. A book the system does not have names nothing.
//! - **Numbers** after a book are a chapter, then (after `:` or `.`) a verse; a book alone is the whole book, a chapter
//!   alone the whole chapter. A bare number after `,` or `;` (or a space) is a verse of the chapter before when that
//!   reference named a verse, otherwise a chapter. Context runs on from one reference to the next; before the first it is
//!   Genesis 1:1, as SwordKit asked.
//! - **Ranges** (`-`): an end `n` is a verse or a chapter as above; `n:m` is a chapter and verse; an end may name another
//!   book. `ff` and `f` straight after a verse run to the end of the chapter, or one verse on.
//!
//! Where SWORD's reading is an accident, this reads what was meant and says so (**Quirk** in `docs/SWORD-FORMAT.md`):
//! - a chapter or verse past the end names nothing, and a range stops at the end of its chapter or book (SWORD runs on
//!   into the next chapters and books: "Gen 1:32" is its Genesis 2:1, "Ps 151" in the KJV its Proverbs 1);
//! - in a book of one chapter a lone number above 1 is a verse ("Jude 3"; SWORD reads chapter 3, which runs into
//!   Revelation); "Jude 1" is the chapter, as in SWORD;
//! - an OSIS grain (`Rom.6.23!a`) is its verse (SWORD reads the whole chapter);
//! - verse 0 is the chapter's heading, entry 0 (a psalm's title, `Ps.120.0`; SWORD steps back to the verse before);
//! - numbers either side of a space are separate (SWORD joins them: "Joh 2:24,25 21:17" is its 2:2521, which runs on into
//!   Revelation), so a list of references separated by spaces reads as the list (SWORD loses most of it).

use crate::locales::ENGLISH_ABBREVS;
use crate::names::Locale;
use crate::system::{Book, System};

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
        } else if c.is_alphabetic() || c == '\'' {
            let mut w = String::new();
            while i < chars.len() && (chars[i].1.is_alphabetic() || chars[i].1 == '\'' || is_mark(chars[i].1)) {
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

/// Combining marks belong to the word they follow (Hebrew points, Devanagari vowel signs).
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x0591..=0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E | 0x200C | 0x200D)
}

/// The book an abbreviation names, as SWORD finds it: the first of the locale's abbreviations, then SWORD's English
/// ones, that begins with `typed` (in capitals). None when none does; `Some(None)` when it names a book the system lacks.
pub fn find_book(system: &System, locale: &Locale, typed: &str) -> Option<Option<usize>> {
    let typed = typed.trim().trim_end_matches('.').trim().to_uppercase();
    if typed.is_empty() {
        return None;
    }
    let osis = locale
        .abbrevs
        .iter()
        .chain(ENGLISH_ABBREVS.iter())
        .find(|(abbrev, _)| abbrev.starts_with(typed.as_str()))
        .map(|(_, osis)| *osis)?;
    Some(system.books.iter().position(|b| b.osis == osis))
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
    system: &'a System,
    locale: &'a Locale,
    text: &'a str,
    toks: Vec<(Token, usize, usize)>,
    pos: usize,
    out: Vec<Verse>,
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
        self.system.books[book].chapters() as u16
    }

    fn verses(&self, book: usize, chapter: u16) -> u16 {
        self.system.books[book].verse_counts.get(chapter as usize - 1).map_or(0, |&v| v as u16)
    }

    /// A book named at the current position: the longest run of words (with a number before, "1 John", "1. Mose") that
    /// begins an abbreviation; the position moves past it.
    fn book(&mut self) -> Option<Named> {
        let start = self.pos;
        // the words that could make a book's name: [number [.] [space]] word ([space or .] word)*
        let mut i = start;
        if let Some(Token::Number(_)) = self.peek(0) {
            i += 1;
            while matches!(self.toks.get(i).map(|t| &t.0), Some(Token::Colon) | Some(Token::Space)) {
                i += 1;
            }
            if !matches!(self.toks.get(i).map(|t| &t.0), Some(Token::Word(_))) {
                return None;
            }
        }
        let mut ends = Vec::new();
        while let Some((Token::Word(_), _, _)) = self.toks.get(i) {
            i += 1;
            ends.push(i);
            let mut j = i;
            while matches!(self.toks.get(j).map(|t| &t.0), Some(Token::Space) | Some(Token::Colon)) {
                j += 1;
            }
            if matches!(self.toks.get(j).map(|t| &t.0), Some(Token::Word(_))) {
                i = j;
            } else {
                break;
            }
        }
        if ends.is_empty() {
            return None;
        }
        for &end in ends.iter().rev() {
            let from = self.toks[start].1;
            let to = self.toks[end - 1].2;
            if let Some(found) = find_book(self.system, self.locale, &self.text[from..to]) {
                self.pos = end;
                // a dot after the name ("Gen. 1")
                if self.peek(0) == Some(&Token::Colon) && !matches!(self.peek(1), Some(Token::Number(_))) {
                    self.pos += 1;
                }
                return Some(found.map_or(Named::Missing, Named::Book));
            }
        }
        // a number joined to a word that names no book ("2Kor" in English) names nothing
        if matches!(self.peek(0), Some(Token::Number(_))) && self.toks[start].2 == self.toks[start + 1].1 {
            self.pos = ends[0];
            return Some(Named::Missing);
        }
        None
    }

    fn number(&mut self) -> Option<u16> {
        match self.peek(0) {
            Some(Token::Number(n)) => {
                let n = *n as u16;
                self.pos += 1;
                Some(n)
            }
            _ => None,
        }
    }

    /// `:` (or `.`) then a number, with spaces around the colon: `Some(None)` for a colon with no number ("Gen 1:").
    fn colon_number(&mut self) -> Option<Option<u16>> {
        let save = self.pos;
        self.skip_spaces();
        if self.peek(0) == Some(&Token::Colon) {
            self.pos += 1;
            self.skip_spaces();
            return Some(self.number());
        }
        self.pos = save;
        None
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
        match self.colon_number() {
            Some(Some(second)) => return Some(Point::Verse(book, first, second)),
            Some(None) => return Some(Point::Chapter(book, first)), // "Gen 1:" is the chapter
            None => {}
        }
        if explicit_book {
            if self.chapters(book) == 1 && first > 1 && !self.sword {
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

    /// A point carried on as SWORD normalises: a verse past its chapter's end into the next chapters, a chapter past its
    /// book's end into the next books, verse 0 back to the verse before, chapter 0 back to the chapter before; past the
    /// end of the system, its last verse.
    fn carry(&self, (mut b, mut c, mut v): (usize, u16, u16)) -> Option<(usize, u16, u16)> {
        let last = self.system.books.len() - 1;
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
            if c == 0 || c > self.chapters(b) || v > self.verses(b, c) {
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
            self.out.push(Verse { book: b, chapter: c, verse: v });
            if (b, c, v) >= (lb, lc, lv) {
                break;
            }
            if v < self.verses(b, c) {
                v += 1;
            } else if c < self.chapters(b) {
                c += 1;
                v = 1;
            } else if b + 1 < self.system.books.len() {
                b += 1;
                c = 1;
                v = 1;
            } else {
                break;
            }
        }
    }

    fn run(&mut self) {
        let mut ctx = Context { book: self.system.book("Gen").map(|(i, _)| i), chapter: 1, verse_named: true };
        loop {
            // separators between references
            while matches!(
                self.peek(0),
                Some(Token::Space | Token::Comma | Token::Semicolon | Token::Colon | Token::Dash | Token::Grain)
            ) {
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
    read(text, system, locale, false)
}

/// The verses as SWORD reads them, its accidents included (the Quirks above): for comparing with SWORD.
pub fn verses_as_sword(text: &str, system: &System, locale: &Locale) -> Vec<Verse> {
    read(text, system, locale, true)
}

fn read(text: &str, system: &System, locale: &Locale, sword: bool) -> Vec<Verse> {
    let mut parser = Parser { sword, system, locale, text, toks: tokens(text), pos: 0, out: Vec::new() };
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

    #[test]
    fn swords_accidents_are_not_copied() {
        assert_eq!(read("Jude 3"), ["Jude.1.3"]);
        assert!(read("Gen 1:32").is_empty());
        assert!(read("Ps 151").is_empty());
        assert_eq!(read("John 21:25-26"), ["John.21.25"]);
        assert_eq!(read("Rom.6.23!a"), ["Rom.6.23"]);
    }
}
