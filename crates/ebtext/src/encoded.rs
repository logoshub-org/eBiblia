// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A `ScriptureText` as bytes, read in place: "encoded text", version 2. The library parses and
//! presents a text; ScriptureViewer's `ScriptureText(encoded:)` reads these bytes into its model, field for field. The
//! layout is the contract between the two, which do not depend on each other; it is described in full in
//! `docs/ARCHITECTURE.md` §5 ("Encoded text"), and in short here.
//!
//! Little-endian; every section starts at a multiple of 8 from the start of the bytes.
//!
//! - **Header** (16 bytes): `EBTX`, the version (u16, 2), flags (u16, 0), the number of sections (u32), 0 (u32). Then a
//!   section table: per section its id, its offset from the start and its length in bytes (three u32). A reader skips a
//!   section it does not know; a section it needs and does not find is empty.
//! - **TEXT** (1): the text, UTF-16LE: the unit every offset counts.
//! - **SPANS** (2): the count (u32), then four columns of that many: `start` (u32), `length` (u32), `value` (u32),
//!   `kind` (u16). The kinds and their values are `SpanKind`'s. A reader draws a span of a kind it does not know as plain
//!   text (it leaves it out).
//! - **VERSES** (3): the count, then per verse five u32: the verse, start, length, the last verse of a bridge (0 for
//!   none), and the label (a string, or `NONE`).
//! - **NOTES** (4): the count, then per note five u32: the id and the text (strings), the kind (0 a footnote, 1 a cross
//!   reference), and its references as a range of REFS (first, count).
//! - **WORDS** (5): the count, then per word four u32: the verse, the index in the verse, start, length.
//! - **STRINGS** (6): the count (u32), the start of each string and the end of the last (count + 1 u32, byte offsets into
//!   the blob), then the UTF-8 blob. Each distinct string is there once; a string is named by its index.
//! - **LEX** (7): a word's lexical data, and the Strong's numbers and morphology codes of words and markers. Four counts
//!   (u32): numbers, codes, data, list; then the numbers, three u32 each (language: 0 none, 1 Greek, 2 Hebrew; the number;
//!   the suffix, a string or `NONE`); the codes, four u32 each (the scheme, `Scheme`'s number; the scheme's name, a string
//!   for `Other` or `NONE`; the code, a string; the language, a string or `NONE`); the data, six u32 each (its Strong's
//!   numbers, its codes and its unrecognised tokens, each a range of the list: first, count); the list (u32: numbers'
//!   and codes' indexes, and strings).
//! - **REFS** (8): the count, then that many strings: the references of the notes.
//! - **IDENTITY** (9), when the text has one: four u32: the work, the versification and the book (strings), the chapter
//!   (`NONE` for none).

use crate::model::{
    Attribute, Language, LexicalData, MorphologyCode, Note, NoteKind, ParagraphRole, PassageIdentity, Scheme,
    ScriptureText, Span, StrongsNumber, VerseRange, WordAnchor,
};
use std::collections::HashMap;
use std::hash::Hash;

/// The first four bytes.
pub const MAGIC: [u8; 4] = *b"EBTX";
/// The version written.
pub const VERSION: u16 = 2;
/// No string, no chapter.
pub const NONE: u32 = u32::MAX;

/// The sections' ids.
pub mod section {
    pub const TEXT: u32 = 1;
    pub const SPANS: u32 = 2;
    pub const VERSES: u32 = 3;
    pub const NOTES: u32 = 4;
    pub const WORDS: u32 = 5;
    pub const STRINGS: u32 = 6;
    pub const LEX: u32 = 7;
    pub const REFS: u32 = 8;
    pub const IDENTITY: u32 = 9;
}

/// A span's kind (u16), and what its value holds.
pub mod span_kind {
    /// A paragraph role: the value is its name (a string: `ParagraphRole::name`, USFM's marker, "q2").
    pub const BLOCK: u16 = 1;
    /// The value is the verse.
    pub const VERSE_NUMBER: u16 = 2;
    pub const RED_LETTER: u16 = 3;
    pub const SMALL: u16 = 4;
    pub const BOLD: u16 = 5;
    pub const ITALIC: u16 = 6;
    /// A Strong's number marker: the value is a number of LEX.
    pub const STRONGS: u16 = 7;
    /// A morphology marker: the value is a code of LEX.
    pub const MORPH: u16 = 8;
    /// A word with lexical data: the value is a datum of LEX.
    pub const WORD: u16 = 9;
    /// A footnote's marker: the value is its id (a string).
    pub const FOOTNOTE: u16 = 10;
    /// A link: the value is its target (a string).
    pub const LINK: u16 = 11;
    pub const DIVINE_NAME: u16 = 12;
    pub const SUPERSCRIPT: u16 = 13;
    /// Ruby: the value is the gloss (a string).
    pub const RUBY: u16 = 14;
}

/// A scheme's number: 0 another (by its name), 1 Robinson, 2 OSHM, 3 Packard, 4 Strong's tense numbers, 5 unfoldingWord.
fn scheme_number(scheme: &Scheme) -> u32 {
    match scheme {
        Scheme::Other(_) => 0,
        Scheme::Robinson => 1,
        Scheme::Oshm => 2,
        Scheme::Packard => 3,
        Scheme::StrongsMorph => 4,
        Scheme::UnfoldingWord => 5,
    }
}

/// Things kept once each, numbered in the order first met.
struct Interned<T> {
    items: Vec<T>,
    index: HashMap<T, u32>,
}

impl<T: Clone + Eq + Hash> Interned<T> {
    fn new() -> Self {
        Interned { items: Vec::new(), index: HashMap::new() }
    }

    fn add(&mut self, item: &T) -> u32 {
        if let Some(&i) = self.index.get(item) {
            return i;
        }
        let i = self.items.len() as u32;
        self.items.push(item.clone());
        self.index.insert(item.clone(), i);
        i
    }
}

/// A section's bytes, little-endian.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn usize(&mut self, v: usize) {
        self.u32(u32::try_from(v).expect("a text under 4 GB"));
    }
}

/// The text's bytes in the encoded layout.
pub fn encode(text: &ScriptureText) -> Vec<u8> {
    let mut strings: Interned<String> = Interned::new();
    let mut numbers: Interned<StrongsNumber> = Interned::new();
    let mut codes: Interned<MorphologyCode> = Interned::new();
    let mut data: Interned<LexicalData> = Interned::new();
    let optional = |strings: &mut Interned<String>, s: &Option<String>| match s {
        Some(s) => strings.add(s),
        None => NONE,
    };

    // TEXT
    let mut text_bytes = Bytes::default();
    for unit in text.text.encode_utf16() {
        text_bytes.u16(unit);
    }

    // SPANS
    let mut values = Vec::with_capacity(text.spans.len());
    let mut kinds = Vec::with_capacity(text.spans.len());
    for span in &text.spans {
        use span_kind::*;
        let (kind, value) = match &span.attribute {
            Attribute::Block(role) => (BLOCK, strings.add(&role.name().to_string())),
            Attribute::VerseNumber(verse) => (VERSE_NUMBER, *verse),
            Attribute::RedLetter => (RED_LETTER, 0),
            Attribute::Small => (SMALL, 0),
            Attribute::Bold => (BOLD, 0),
            Attribute::Italic => (ITALIC, 0),
            Attribute::Strongs(number) => (STRONGS, numbers.add(number)),
            Attribute::Morph(code) => (MORPH, codes.add(code)),
            Attribute::Word(datum) => (WORD, data.add(datum)),
            Attribute::Footnote(id) => (FOOTNOTE, strings.add(id)),
            Attribute::Link(target) => (LINK, strings.add(target)),
            Attribute::DivineName => (DIVINE_NAME, 0),
            Attribute::Superscript => (SUPERSCRIPT, 0),
            Attribute::Ruby(gloss) => (RUBY, strings.add(gloss)),
        };
        kinds.push(kind);
        values.push(value);
    }
    let mut spans = Bytes::default();
    spans.usize(text.spans.len());
    for span in &text.spans {
        spans.usize(span.start);
    }
    for span in &text.spans {
        spans.usize(span.length);
    }
    for &value in &values {
        spans.u32(value);
    }
    for &kind in &kinds {
        spans.u16(kind);
    }

    // VERSES
    let mut verses = Bytes::default();
    verses.usize(text.verses.len());
    for v in &text.verses {
        verses.u32(v.verse);
        verses.usize(v.start);
        verses.usize(v.length);
        verses.u32(v.last_verse.unwrap_or(0));
        verses.u32(optional(&mut strings, &v.label));
    }

    // NOTES and REFS
    let mut notes = Bytes::default();
    let mut references: Vec<u32> = Vec::new();
    notes.usize(text.notes.len());
    for note in &text.notes {
        notes.u32(strings.add(&note.id));
        notes.u32(strings.add(&note.text));
        notes.u32(match note.kind {
            NoteKind::Footnote => 0,
            NoteKind::CrossReference => 1,
        });
        notes.usize(references.len());
        notes.usize(note.references.len());
        for reference in &note.references {
            references.push(strings.add(reference));
        }
    }
    let mut refs = Bytes::default();
    refs.usize(references.len());
    for r in references {
        refs.u32(r);
    }

    // WORDS
    let mut words = Bytes::default();
    words.usize(text.words.len());
    for w in &text.words {
        words.u32(w.verse);
        words.usize(w.index);
        words.usize(w.start);
        words.usize(w.length);
    }

    // LEX: the data first, which may add numbers and codes
    let mut list: Vec<u32> = Vec::new();
    let mut data_rows: Vec<[u32; 6]> = Vec::new();
    for datum in &data.items {
        let mut row = [0u32; 6];
        row[0] = list.len() as u32;
        row[1] = datum.strongs.len() as u32;
        for number in &datum.strongs {
            list.push(numbers.add(number));
        }
        row[2] = list.len() as u32;
        row[3] = datum.morphology.len() as u32;
        for code in &datum.morphology {
            list.push(codes.add(code));
        }
        row[4] = list.len() as u32;
        row[5] = datum.unrecognised.len() as u32;
        for token in &datum.unrecognised {
            list.push(strings.add(token));
        }
        data_rows.push(row);
    }
    let mut number_rows: Vec<[u32; 3]> = Vec::new();
    for n in &numbers.items {
        let language = match n.language {
            None => 0,
            Some(Language::Greek) => 1,
            Some(Language::Hebrew) => 2,
        };
        number_rows.push([language, n.number, optional(&mut strings, &n.suffix)]);
    }
    let mut code_rows: Vec<[u32; 4]> = Vec::new();
    for c in &codes.items {
        let name = match &c.scheme {
            Scheme::Other(name) => strings.add(name),
            _ => NONE,
        };
        code_rows.push([scheme_number(&c.scheme), name, strings.add(&c.code), optional(&mut strings, &c.language)]);
    }
    let mut lex = Bytes::default();
    lex.usize(number_rows.len());
    lex.usize(code_rows.len());
    lex.usize(data_rows.len());
    lex.usize(list.len());
    for row in number_rows.iter().map(|r| r.as_slice()).chain(code_rows.iter().map(|r| r.as_slice())) {
        for &v in row {
            lex.u32(v);
        }
    }
    for row in &data_rows {
        for &v in row {
            lex.u32(v);
        }
    }
    for v in list {
        lex.u32(v);
    }

    // IDENTITY
    let identity = text.identity.as_ref().map(|id| {
        let mut b = Bytes::default();
        b.u32(strings.add(&id.work));
        b.u32(strings.add(&id.versification));
        b.u32(strings.add(&id.book));
        b.u32(id.chapter.unwrap_or(NONE));
        b
    });

    // STRINGS, last: every section has named its strings
    let mut blob: Vec<u8> = Vec::new();
    let mut starts = Bytes::default();
    for s in &strings.items {
        starts.usize(blob.len());
        blob.extend_from_slice(s.as_bytes());
    }
    starts.usize(blob.len());
    let mut strings_bytes = Bytes::default();
    strings_bytes.usize(strings.items.len());
    strings_bytes.0.extend_from_slice(&starts.0);
    strings_bytes.0.extend_from_slice(&blob);

    let mut sections: Vec<(u32, Bytes)> = vec![
        (section::TEXT, text_bytes),
        (section::SPANS, spans),
        (section::VERSES, verses),
        (section::NOTES, notes),
        (section::WORDS, words),
        (section::LEX, lex),
        (section::REFS, refs),
    ];
    if let Some(identity) = identity {
        sections.push((section::IDENTITY, identity));
    }
    sections.push((section::STRINGS, strings_bytes));

    let aligned = |n: usize| n.div_ceil(8) * 8;
    let table_end = aligned(16 + 12 * sections.len());
    let mut out = Bytes::default();
    out.0.extend_from_slice(&MAGIC);
    out.u16(VERSION);
    out.u16(0);
    out.usize(sections.len());
    out.u32(0);
    let mut offset = table_end;
    for (id, bytes) in &sections {
        out.u32(*id);
        out.usize(offset);
        out.usize(bytes.0.len());
        offset = aligned(offset + bytes.0.len());
    }
    for (_, bytes) in sections {
        out.0.resize(aligned(out.0.len()), 0);
        out.0.extend_from_slice(&bytes.0);
    }
    out.0
}

/// Why bytes are not encoded text.
#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Not `EBTX`.
    NotEncodedText,
    /// A version this reader does not read.
    Version(u16),
    /// A section or a value outside the bytes, or naming what is not there.
    Corrupt(&'static str),
}

/// A reader of the encoded bytes: the library's own, for the text's rules called over C, its tests and tools (the apps
/// read them with ScriptureViewer).
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn u32(&self, at: usize) -> Result<u32, DecodeError> {
        let b = self.bytes.get(at..at + 4).ok_or(DecodeError::Corrupt("past the end"))?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u16(&self, at: usize) -> Result<u16, DecodeError> {
        let b = self.bytes.get(at..at + 2).ok_or(DecodeError::Corrupt("past the end"))?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
}

/// The header checked, and each section's offset and length by its id.
fn sections(r: &Reader) -> Result<HashMap<u32, (usize, usize)>, DecodeError> {
    if r.bytes.get(0..4) != Some(&MAGIC[..]) {
        return Err(DecodeError::NotEncodedText);
    }
    let version = r.u16(4)?;
    if version != VERSION {
        return Err(DecodeError::Version(version));
    }
    let count = r.u32(8)? as usize;
    let mut sections: HashMap<u32, (usize, usize)> = HashMap::new();
    for i in 0..count {
        let at = 16 + 12 * i;
        let (id, offset, length) = (r.u32(at)?, r.u32(at + 4)? as usize, r.u32(at + 8)? as usize);
        if offset + length > r.bytes.len() {
            return Err(DecodeError::Corrupt("a section past the end"));
        }
        sections.insert(id, (offset, length));
    }
    Ok(sections)
}

/// The paragraph spans alone (`Attribute::Block`, in their order), read in place: the header, SPANS and the strings
/// the paragraphs' roles name, nothing else. What a style sheet's paragraphs need (`StyleSheet::resolve_block_spans`),
/// without reading the text, its other spans, verses, notes and words. For bytes `decode` reads, the same as its spans
/// with the others left out; the sections not read are not checked.
pub fn block_spans(bytes: &[u8]) -> Result<Vec<Span>, DecodeError> {
    let r = Reader { bytes };
    let sections = sections(&r)?;
    let Some(&(at, _)) = sections.get(&section::SPANS) else { return Ok(Vec::new()) };
    let strings = sections.get(&section::STRINGS).map(|&(o, _)| o);
    let role = |i: u32| -> Result<Option<ParagraphRole>, DecodeError> {
        let at = strings.ok_or(DecodeError::Corrupt("no such string"))?;
        let (n, i) = (r.u32(at)? as usize, i as usize);
        if i >= n {
            return Err(DecodeError::Corrupt("no such string"));
        }
        let blob = at + 4 + 4 * (n + 1);
        let (a, b) = (r.u32(at + 4 + 4 * i)? as usize, r.u32(at + 8 + 4 * i)? as usize);
        let s = bytes.get(blob + a..blob + b).ok_or(DecodeError::Corrupt("a string past the end"))?;
        let name = std::str::from_utf8(s).map_err(|_| DecodeError::Corrupt("a string not UTF-8"))?;
        Ok(ParagraphRole::from_name(name))
    };
    let n = r.u32(at)? as usize;
    let (starts, lengths, values, kinds) = (at + 4, at + 4 + 4 * n, at + 4 + 8 * n, at + 4 + 12 * n);
    let mut spans = Vec::new();
    for i in 0..n {
        if r.u16(kinds + 2 * i)? != span_kind::BLOCK {
            continue;
        }
        // a role this reader does not know: an ordinary paragraph, as in `decode`
        let Some(role) = role(r.u32(values + 4 * i)?)? else { continue };
        spans.push(Span {
            start: r.u32(starts + 4 * i)? as usize,
            length: r.u32(lengths + 4 * i)? as usize,
            attribute: Attribute::Block(role),
        });
    }
    Ok(spans)
}

/// The encoded bytes read back into the model.
pub fn decode(bytes: &[u8]) -> Result<ScriptureText, DecodeError> {
    let r = Reader { bytes };
    let sections = sections(&r)?;
    let start = |id: u32| sections.get(&id).map(|&(o, _)| o);

    // STRINGS
    let mut strings: Vec<String> = Vec::new();
    if let Some(at) = start(section::STRINGS) {
        let n = r.u32(at)? as usize;
        let blob = at + 4 + 4 * (n + 1);
        for i in 0..n {
            let (a, b) = (r.u32(at + 4 + 4 * i)? as usize, r.u32(at + 8 + 4 * i)? as usize);
            let s = bytes.get(blob + a..blob + b).ok_or(DecodeError::Corrupt("a string past the end"))?;
            strings.push(String::from_utf8(s.to_vec()).map_err(|_| DecodeError::Corrupt("a string not UTF-8"))?);
        }
    }
    let string = |i: u32| strings.get(i as usize).cloned().ok_or(DecodeError::Corrupt("no such string"));
    let optional = |i: u32| if i == NONE { Ok(None) } else { string(i).map(Some) };

    // TEXT
    let text = match sections.get(&section::TEXT) {
        Some(&(at, length)) => {
            let units: Vec<u16> = (0..length / 2).map(|i| r.u16(at + 2 * i)).collect::<Result<_, _>>()?;
            String::from_utf16(&units).map_err(|_| DecodeError::Corrupt("the text is not UTF-16"))?
        }
        None => String::new(),
    };

    // LEX
    let mut numbers: Vec<StrongsNumber> = Vec::new();
    let mut codes: Vec<MorphologyCode> = Vec::new();
    let mut data: Vec<LexicalData> = Vec::new();
    if let Some(at) = start(section::LEX) {
        let (n, c, d, l) = (r.u32(at)? as usize, r.u32(at + 4)? as usize, r.u32(at + 8)? as usize, r.u32(at + 12)?);
        let numbers_at = at + 16;
        let codes_at = numbers_at + 12 * n;
        let data_at = codes_at + 16 * c;
        let list_at = data_at + 24 * d;
        let list = |i: u32| if i < l { r.u32(list_at + 4 * i as usize) } else { Err(DecodeError::Corrupt("the list")) };
        for i in 0..n {
            let at = numbers_at + 12 * i;
            let language = match r.u32(at)? {
                0 => None,
                1 => Some(Language::Greek),
                2 => Some(Language::Hebrew),
                _ => return Err(DecodeError::Corrupt("a language")),
            };
            numbers.push(StrongsNumber { language, number: r.u32(at + 4)?, suffix: optional(r.u32(at + 8)?)? });
        }
        for i in 0..c {
            let at = codes_at + 16 * i;
            let scheme = match r.u32(at)? {
                0 => Scheme::Other(optional(r.u32(at + 4)?)?.unwrap_or_default()),
                1 => Scheme::Robinson,
                2 => Scheme::Oshm,
                3 => Scheme::Packard,
                4 => Scheme::StrongsMorph,
                5 => Scheme::UnfoldingWord,
                _ => return Err(DecodeError::Corrupt("a scheme")),
            };
            codes.push(MorphologyCode { scheme, code: string(r.u32(at + 8)?)?, language: optional(r.u32(at + 12)?)? });
        }
        for i in 0..d {
            let at = data_at + 24 * i;
            let range = |k: usize| -> Result<Vec<u32>, DecodeError> {
                let (first, count) = (r.u32(at + 8 * k)?, r.u32(at + 8 * k + 4)?);
                (first..first + count).map(list).collect()
            };
            let strongs = range(0)?
                .iter()
                .map(|&i| numbers.get(i as usize).cloned())
                .collect::<Option<Vec<_>>>()
                .ok_or(DecodeError::Corrupt("a number"))?;
            let morphology = range(1)?
                .iter()
                .map(|&i| codes.get(i as usize).cloned())
                .collect::<Option<Vec<_>>>()
                .ok_or(DecodeError::Corrupt("a code"))?;
            let unrecognised = range(2)?.iter().map(|&i| string(i)).collect::<Result<Vec<_>, _>>()?;
            data.push(LexicalData { strongs, morphology, unrecognised });
        }
    }

    // SPANS
    let mut spans = Vec::new();
    if let Some(at) = start(section::SPANS) {
        let n = r.u32(at)? as usize;
        let (starts, lengths, values, kinds) = (at + 4, at + 4 + 4 * n, at + 4 + 8 * n, at + 4 + 12 * n);
        for i in 0..n {
            let value = r.u32(values + 4 * i)?;
            use span_kind::*;
            let attribute = match r.u16(kinds + 2 * i)? {
                BLOCK => match ParagraphRole::from_name(&string(value)?) {
                    Some(role) => Attribute::Block(role),
                    None => continue, // a role this reader does not know: an ordinary paragraph
                },
                VERSE_NUMBER => Attribute::VerseNumber(value),
                RED_LETTER => Attribute::RedLetter,
                SMALL => Attribute::Small,
                BOLD => Attribute::Bold,
                ITALIC => Attribute::Italic,
                STRONGS => {
                    Attribute::Strongs(numbers.get(value as usize).cloned().ok_or(DecodeError::Corrupt("a number"))?)
                }
                MORPH => Attribute::Morph(codes.get(value as usize).cloned().ok_or(DecodeError::Corrupt("a code"))?),
                WORD => Attribute::Word(data.get(value as usize).cloned().ok_or(DecodeError::Corrupt("a word"))?),
                FOOTNOTE => Attribute::Footnote(string(value)?),
                LINK => Attribute::Link(string(value)?),
                DIVINE_NAME => Attribute::DivineName,
                SUPERSCRIPT => Attribute::Superscript,
                RUBY => Attribute::Ruby(string(value)?),
                _ => continue, // a kind this reader does not know: plain text
            };
            spans.push(Span {
                start: r.u32(starts + 4 * i)? as usize,
                length: r.u32(lengths + 4 * i)? as usize,
                attribute,
            });
        }
    }

    // VERSES
    let mut verses = Vec::new();
    if let Some(at) = start(section::VERSES) {
        for i in 0..r.u32(at)? as usize {
            let at = at + 4 + 20 * i;
            let last = r.u32(at + 12)?;
            verses.push(VerseRange {
                verse: r.u32(at)?,
                start: r.u32(at + 4)? as usize,
                length: r.u32(at + 8)? as usize,
                last_verse: (last != 0).then_some(last),
                label: optional(r.u32(at + 16)?)?,
            });
        }
    }

    // NOTES
    let mut references: Vec<String> = Vec::new();
    if let Some(at) = start(section::REFS) {
        for i in 0..r.u32(at)? as usize {
            references.push(string(r.u32(at + 4 + 4 * i)?)?);
        }
    }
    let mut notes = Vec::new();
    if let Some(at) = start(section::NOTES) {
        for i in 0..r.u32(at)? as usize {
            let at = at + 4 + 20 * i;
            let (first, count) = (r.u32(at + 12)? as usize, r.u32(at + 16)? as usize);
            notes.push(Note {
                id: string(r.u32(at)?)?,
                text: string(r.u32(at + 4)?)?,
                kind: if r.u32(at + 8)? == 1 { NoteKind::CrossReference } else { NoteKind::Footnote },
                references: references.get(first..first + count).ok_or(DecodeError::Corrupt("references"))?.to_vec(),
            });
        }
    }

    // WORDS
    let mut words = Vec::new();
    if let Some(at) = start(section::WORDS) {
        for i in 0..r.u32(at)? as usize {
            let at = at + 4 + 16 * i;
            words.push(WordAnchor {
                verse: r.u32(at)?,
                index: r.u32(at + 4)? as usize,
                start: r.u32(at + 8)? as usize,
                length: r.u32(at + 12)? as usize,
            });
        }
    }

    // IDENTITY
    let identity = match start(section::IDENTITY) {
        Some(at) => Some(PassageIdentity {
            work: string(r.u32(at)?)?,
            versification: string(r.u32(at + 4)?)?,
            book: string(r.u32(at + 8)?)?,
            chapter: Some(r.u32(at + 12)?).filter(|&c| c != NONE),
        }),
        None => None,
    };

    Ok(ScriptureText { text, spans, verses, notes, words, identity })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_chapter, ModuleFacts, Presentation, SourceType};

    #[test]
    fn round_trip() {
        let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
        let entries = [
            (0, "<title>The Creation</title>"),
            (
                1,
                "In the <w lemma=\"strong:H07225 lemma.TR:x\" morph=\"robinson:N-NSF strongMorph:TH8799 He,Ncmsa x\">\
                 beginning</w> God<note type=\"x-study\" osisRef=\"Gen.1.1\">a <reference osisRef=\"John.1.1\">note\
                 </reference></note> <divineName>Lord</divineName>.",
            ),
            (
                2,
                "And the earth <q who=\"Jesus\">was</q> <hi type=\"italic\">empty</hi>.<note type=\"crossReference\">\
                 <reference osisRef=\"Isa.45.18\">Isa 45:18</reference></note>",
            ),
        ];
        let parsed = parse_chapter(&entries, facts, false).unwrap();
        let all = Presentation { strongs: true, morphology: true, ..Presentation::default() };
        for options in [Presentation::default(), all, Presentation::words_only()] {
            let mut text = parsed.present(&options);
            assert_eq!(decode(&encode(&text)), Ok(text.clone()));
            text.identity = Some(PassageIdentity {
                work: "KJV".into(),
                versification: "KJV".into(),
                book: "Gen".into(),
                chapter: Some(1),
            });
            assert_eq!(decode(&encode(&text)), Ok(text.clone()));
            text.identity.as_mut().unwrap().chapter = None;
            assert_eq!(decode(&encode(&text)), Ok(text));
        }
        assert!(parsed.full.spans.iter().any(|s| matches!(s.attribute, Attribute::Morph(_))));
        assert!(!parsed.full.notes.is_empty());
    }

    #[test]
    fn empty() {
        let text = ScriptureText::default();
        let bytes = encode(&text);
        assert_eq!(&bytes[0..4], b"EBTX");
        assert_eq!(bytes.len() % 8, 0);
        assert_eq!(decode(&bytes), Ok(text));
    }

    #[test]
    fn every_kind_and_label() {
        let roles: Vec<Span> = ParagraphRole::ALL
            .iter()
            .enumerate()
            .map(|(i, &role)| Span { start: i, length: 1, attribute: Attribute::Block(role) })
            .collect();
        let mut spans = roles;
        let other = MorphologyCode { scheme: Scheme::Other("x".into()), code: "c".into(), language: None };
        let blank = MorphologyCode { scheme: Scheme::Other(String::new()), code: "N".into(), language: None };
        for (i, a) in [
            Attribute::VerseNumber(7),
            Attribute::RedLetter,
            Attribute::Small,
            Attribute::Bold,
            Attribute::Italic,
            Attribute::Strongs(StrongsNumber { language: None, number: 3056, suffix: Some("a".into()) }),
            Attribute::Morph(other),
            Attribute::Morph(blank),
            Attribute::Word(LexicalData::default()),
            Attribute::Footnote("n1".into()),
            Attribute::Link("bible:///John%203:16".into()),
            Attribute::DivineName,
            Attribute::Superscript,
            Attribute::Ruby("kàn".into()),
        ]
        .into_iter()
        .enumerate()
        {
            spans.push(Span { start: 100 + i, length: 2, attribute: a });
        }
        let text = ScriptureText::new(
            "x".repeat(120) + "𝔊é",
            spans,
            vec![VerseRange::new(14, 0, 3, None, Some("14a".into())), VerseRange::new(1, 3, 4, Some(2), None)],
            vec![],
            vec![WordAnchor { verse: 1, index: 0, start: 3, length: 2 }],
        );
        assert_eq!(decode(&encode(&text)), Ok(text));
    }

    #[test]
    fn an_unknown_kind_is_plain_text_and_an_unknown_section_is_skipped() {
        let text = ScriptureText::new(
            "ab".into(),
            vec![Span { start: 0, length: 1, attribute: Attribute::Bold }],
            vec![],
            vec![],
            vec![],
        );
        let mut bytes = encode(&text);
        // the span's kind, the last two bytes of SPANS
        let r = Reader { bytes: &bytes };
        let (spans_at, spans_length) = (0..r.u32(8).unwrap() as usize)
            .map(|i| 16 + 12 * i)
            .find(|&at| r.u32(at).unwrap() == section::SPANS)
            .map(|at| (r.u32(at + 4).unwrap() as usize, r.u32(at + 8).unwrap() as usize))
            .unwrap();
        bytes[spans_at + spans_length - 2] = 0xEE;
        // and an unknown section's id
        bytes[16] = 0x7F;
        let read = decode(&bytes).unwrap();
        assert!(read.spans.is_empty());
        assert_eq!(read.text, "");
        assert_eq!(decode(b"NOPE"), Err(DecodeError::NotEncodedText));
    }
}
