// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reading: a chapter of a Bible or commentary in its own markup (`ebsword`, for ScriptureViewer), a dictionary's entry
//! and keys, and a chapter's verses as plain text (`ebtext`), for the search's result rows (in place of SWORD's
//! stripped text) from a SWORD module or a USFM Bible.

use ebmodules::{Conf, Module, ModuleType};
use ebsearch::analysis::fold;
use ebsword::{Chapter, LexModule, VerseModule};
use ebtext::{parse_chapter, verse_texts, ModuleFacts, ParsedText, Presentation, SourceType, VerseText};
use ebversification::{verses_in, Locale, Verse};
use serde_json::{json, Value};
use std::ffi::c_char;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::library::{EbLibrary, Work};
use crate::versification::{locale, verse_json, with_books};
use crate::{answer, handle, lock, optional_text, text, EbBuffer, Failure, Table};
use crate::{EB_ERR_CORRUPT, EB_ERR_LOCKED, EB_ERR_NOT_FOUND, EB_ERR_UNSUPPORTED, EB_ERR_WRONG_KEY};

pub(crate) enum Reader {
    Verses(VerseModule),
    Lex(LexModule),
}

/// A module's reader and the conf it was opened with: a key entered since, or the module installed again, opens it
/// again.
pub(crate) struct Opened {
    conf: Conf,
    pub(crate) reader: Reader,
}

impl Opened {
    fn is_current(&self, conf: &Conf) -> bool {
        self.conf == *conf
            && match &self.reader {
                Reader::Verses(m) => m.is_current(),
                Reader::Lex(m) => m.is_current(),
            }
    }
}

pub(crate) fn reader_failure(e: ebsword::Error) -> Failure {
    use ebsword::Error;
    match e {
        Error::Io(e) => e.into(),
        Error::Unsupported(s) => Failure::new(EB_ERR_UNSUPPORTED, format!("not read: {s}")),
        Error::Locked => Failure::new(EB_ERR_LOCKED, "the module is locked and has no key"),
        Error::WrongKey => Failure::new(EB_ERR_WRONG_KEY, "the key does not unlock the module"),
        Error::NoSuchChapter => Failure::not_found("no such chapter"),
        Error::Corrupt(s) => Failure::new(EB_ERR_CORRUPT, format!("the module's files cannot be read: {s}")),
    }
}

/// Opens a module's reader afresh.
pub(crate) fn open(root: &Path, module: &Module) -> Result<Reader, Failure> {
    if let Err(refusal) = module.support(Some(root)) {
        return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("not read: {}", refusal.0)));
    }
    let conf = module.conf.clone();
    match module.module_type() {
        ModuleType::Bible | ModuleType::Commentary => VerseModule::open_conf(root, conf).map(Reader::Verses),
        ModuleType::Dictionary => LexModule::open_conf(root, conf).map(Reader::Lex),
        ModuleType::GeneralBook => return Err(Failure::new(EB_ERR_UNSUPPORTED, "general books are not read")),
    }
    .map_err(reader_failure)
}

impl EbLibrary {
    /// The module's open reader, opened (again) when need be.
    pub(crate) fn reader(&self, name: &str) -> Result<Arc<Mutex<Opened>>, Failure> {
        let module = self.module(name)?;
        let mut readers = lock(&self.readers);
        if let Some(opened) = readers.get(name) {
            if lock(opened).is_current(&module.conf) {
                return Ok(Arc::clone(opened));
            }
        }
        readers.remove(name);
        let reader = open(&self.root(), &module)?;
        let opened = Arc::new(Mutex::new(Opened { conf: module.conf.clone(), reader }));
        readers.insert(name.to_string(), Arc::clone(&opened));
        Ok(opened)
    }
}

fn chapter_number(chapter: i32) -> Result<usize, Failure> {
    usize::try_from(chapter).ok().filter(|&c| c >= 1).ok_or_else(|| Failure::not_found("no such chapter"))
}

/// A chapter's entries as (verse, text).
pub(crate) fn entries(chapter: &Chapter) -> Vec<(u32, &str)> {
    chapter
        .entries
        .iter()
        .map(|e| (e.verse as u32, &chapter.text[e.start as usize..(e.start + e.len) as usize]))
        .collect()
}

/// What the parsers need to know of a module.
pub(crate) fn facts(module: &Module) -> ModuleFacts {
    ModuleFacts { source_type: SourceType::from_conf(module.source_type()), osis_q_to_tick: module.osis_q_to_tick() }
}

/// A SWORD module's chapter, parsed as the reader shows it; None for a markup the reader does not make verses of
/// (TEI).
pub(crate) fn parse(module: &Module, chapter: &Chapter) -> Option<ParsedText> {
    parse_chapter(&entries(chapter), facts(module), module.module_type() == ModuleType::Commentary)
}

/// A chapter's table's columns (`EB_CHAPTER_*`): the verse (0 for the chapter's introduction), the entry's text (start,
/// length), and 1 for a linked entry, which shares the one before's text.
pub const EB_CHAPTER_VERSE: u32 = 0;
pub const EB_CHAPTER_TEXT: u32 = 1;
pub const EB_CHAPTER_LINKED: u32 = 3;
pub const EB_CHAPTER_COLUMNS: u32 = 4;

/// A dictionary's keys' table: one string a row.
pub const EB_KEY_TEXT: u32 = 0;
pub const EB_KEY_COLUMNS: u32 = 2;

/// The verses' text table: the verse (for a title, the verse it stands before), the last verse of a bridge (0 for
/// none), 1 for a psalm's canonical title, the text.
pub const EB_VERSE_VERSE: u32 = 0;
pub const EB_VERSE_LAST_VERSE: u32 = 1;
pub const EB_VERSE_TITLE: u32 = 2;
pub const EB_VERSE_TEXT: u32 = 3;
pub const EB_VERSE_COLUMNS: u32 = 5;

pub(crate) fn verse_text_table(items: &[VerseText]) -> Table {
    let mut table = Table::new(EB_VERSE_COLUMNS as usize);
    for v in items {
        let [start, length] = table.text(&v.text);
        table.row(&[v.verse, v.last_verse.unwrap_or(0), v.title as u32, start, length]);
    }
    table
}

/// A chapter of a Bible or commentary in the module's own markup, for ScriptureViewer: a table (`EB_CHAPTER_*`) of its
/// entries from verse 0 (the chapter's introduction), whose text is the chapter's; a linked entry shares the one before's
/// text (a note on several verses).
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_chapter(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        let number = chapter_number(chapter)?;
        let opened = library.reader(name)?;
        let mut opened = lock(&opened);
        let Reader::Verses(module) = &mut opened.reader else {
            return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a Bible or commentary")));
        };
        if module.system.book(book).is_none() {
            return Err(Failure::not_found("no such book"));
        }
        let read = module.chapter(book, number).map_err(reader_failure)?;
        let mut table = Table::with_text(EB_CHAPTER_COLUMNS as usize, read.text.into_bytes());
        for e in &read.entries {
            table.row(&[e.verse as u32, e.start, e.len, e.linked as u32]);
        }
        Ok(table)
    })
}

/// A dictionary's entry, found as SWORD finds it (case aside, Strong's numbers with or without their zeros):
/// `{"key", "text"}`, the key as the module names it.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `key` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_entry(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, key) = (text(name, "module name")?, text(key, "key")?);
        let opened = library.reader(name)?;
        let mut opened = lock(&opened);
        let Reader::Lex(module) = &mut opened.reader else {
            return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a dictionary")));
        };
        match module.entry(key).map_err(reader_failure)? {
            Some(entry) => Ok(json!({ "key": entry.key, "text": entry.text })),
            None => Err(Failure::not_found(format!("no entry {key}"))),
        }
    })
}

/// The keys of a dictionary, in the module's order, as they are shown ("Aaron" for a module's "AARON"; a code or a number
/// as it is): a table of strings (`EB_KEY_*`). With `matching`, those that hold it, case and accents aside; null or empty:
/// all. Every call that takes a key takes one of these.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string, `matching` null or one; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_keys(
    library: *const EbLibrary,
    name: *const c_char,
    matching: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "module name")?;
        let matching = fold(optional_text(matching, "text")?.unwrap_or("").trim());
        let facts = library.module(name)?;
        let opened = library.reader(name)?;
        let mut opened = lock(&opened);
        let Reader::Lex(module) = &mut opened.reader else {
            return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a dictionary")));
        };
        let keys = crate::study::shown_keys(&facts, module.keys().map_err(reader_failure)?);
        let mut table = Table::new(EB_KEY_COLUMNS as usize);
        for key in keys.into_iter().filter(|key| matching.is_empty() || fold(key).contains(&matching)) {
            let cells = table.text(&key);
            table.row(&cells);
        }
        Ok(table)
    })
}

/// A chapter's verses as plain text, the words alone: a SWORD Bible or commentary's, or a USFM Bible's.
fn chapter_verses(library: &EbLibrary, name: &str, book: &str, number: usize) -> Result<Vec<VerseText>, Failure> {
    let parsed = match library.work(name)? {
        Work::Sword(module) => {
            let opened = library.reader(name)?;
            let mut opened = lock(&opened);
            let Reader::Verses(reader) = &mut opened.reader else {
                return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a Bible or commentary")));
            };
            let read = reader.chapter(book, number).map_err(reader_failure)?;
            parse(&module, &read).ok_or_else(|| Failure::new(EB_ERR_UNSUPPORTED, "the markup gives no verses"))?
        }
        Work::Usfm(bible) => {
            let opened = library.usfm_opened(&bible)?;
            let read = opened.book(book).ok_or_else(|| Failure::not_found("no such book"))?;
            read.chapter(number as u32).ok_or_else(|| Failure::not_found("no such chapter"))?
        }
    };
    Ok(verse_texts(&parsed.present(&Presentation::words_only())))
}

/// A chapter's verses as plain text, the words alone (no headings, notes or markers), as the search reads them: a table
/// (`EB_VERSE_*`), a psalm's canonical title its own row. For the search's result rows; from a SWORD Bible or
/// commentary or a USFM Bible.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_verse_texts(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        Ok(verse_text_table(&chapter_verses(library, name, book, chapter_number(chapter)?)?))
    })
}

/// The verses a reference names in a Bible or commentary, each with its words, in the reference's order: an array of
/// `{"verse": {as eb_verses}, "lastVerse", "text"}`, the words alone as `eb_library_verse_texts` gives them. The whole
/// reference is read at once ("Ps 2:1; 3:4-6, 8; Mt 5:3", "Gen.1.1 Gen.1.2", "1 Thessalonians 1"), in the work's own
/// books: a SWORD module's are its versification's, named in the locale (null: English) or in English; a USFM Bible's its
/// own, also by its own names for them. `from` is where the reference is written ("Judges 6:17"; null: not known): what
/// numbers before any book are in. A bridge is given once, whole: `lastVerse` is its last verse (else null) and its
/// `verse` its first, named "John 3:16-17"; verse 0 (a link to a psalm's title) is the title. A verse the work has no
/// words for is left out; at most `limit` are given (0: all).
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `reference` C strings, `from` and `locale_name` null or C
/// strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_passage(
    library: *const EbLibrary,
    name: *const c_char,
    reference: *const c_char,
    from: *const c_char,
    limit: u32,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, reference) = (text(name, "module name")?, text(reference, "reference")?);
        let from = optional_text(from, "place")?;
        let locale = locale(optional_text(locale_name, "locale")?);
        let limit = if limit == 0 { usize::MAX } else { limit as usize };
        Ok(Value::Array(passage(library, name, reference, from, limit, locale)?))
    })
}

/// The verses a reference names, as `eb_library_passage` gives them, at most `limit`.
pub(crate) fn passage(
    library: &EbLibrary,
    name: &str,
    reference: &str,
    from: Option<&str>,
    limit: usize,
    locale: &Locale,
) -> Result<Vec<Value>, Failure> {
    with_books(library, name, |books| {
        let from = from.and_then(|from| verses_in(from, books, None, locale).into_iter().next());
        let mut found: Vec<Value> = Vec::new();
        // the chapter read last, and the bridge given last
        let mut read: Option<((usize, u16), Vec<VerseText>)> = None;
        let mut bridge = None;
        for named in verses_in(reference, books, from, locale) {
            if found.len() >= limit {
                break;
            }
            let chapter = (named.book, named.chapter);
            if read.as_ref().is_none_or(|(at, _)| *at != chapter) {
                let rows = chapter_verses(library, name, books[named.book].osis, named.chapter as usize);
                match rows {
                    Ok(rows) => read = Some((chapter, rows)),
                    Err(e) if e.code == EB_ERR_NOT_FOUND => read = Some((chapter, Vec::new())),
                    Err(e) => return Err(e),
                }
            }
            let rows = read.as_ref().map_or(&[][..], |(_, rows)| rows);
            let number = u32::from(named.verse);
            // a verse's words may be in parts (a heading or a psalm's title between them)
            let parts: Vec<&VerseText> = rows
                .iter()
                .filter(|row| match number {
                    0 => row.title,
                    _ => !row.title && (row.verse..=row.last_verse.unwrap_or(row.verse)).contains(&number),
                })
                .filter(|row| !row.text.is_empty())
                .collect();
            let Some(first) = parts.first() else { continue };
            let last = first.last_verse.filter(|_| number > 0);
            let whole = last.map(|_| (chapter, first.verse));
            if whole.is_some() && whole == bridge {
                continue;
            }
            bridge = whole;
            let verse = Verse { verse: if last.is_some() { first.verse as u16 } else { named.verse }, ..named };
            found.push(json!({
                "verse": verse_json(&books[named.book], &verse, last, locale),
                "lastVerse": last,
                "text": parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "),
            }));
        }
        Ok(found)
    })
}
