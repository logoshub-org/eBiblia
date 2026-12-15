// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Texts parsed and presented for the reader: a chapter of a Bible or commentary (a SWORD module's
//! or a USFM Bible's), a dictionary's entry, what a commentary says on one verse, and a verse quoted on its own, each as
//! encoded text (`ebtext::encoded`), which ScriptureViewer's `ScriptureText(encoded:)` reads. The reader's options
//! come as a bit set (`EB_OPTION_*`). Also a USFM Bible's books, versification and features.

use ebmodules::{Module, ModuleType, UsfmBible};
use ebtext::encoded;
use ebtext::present::option;
use ebtext::usfm::{Bible, Book, Features};
use ebtext::{
    entry_text, parse_chapter, quoted_verse, ModuleFacts, ParsedText, PassageIdentity, Presentation, Profile,
    ScriptureText,
};
use ebversification::{System, Testament};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::c_char;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::library::{EbLibrary, Work};
use crate::read::{entries, facts, reader_failure, Reader};
use crate::{answer, handle, lock, text, EbBuffer, Failure, Payload, EB_ERR_UNSUPPORTED};

/// The reader's options (`eb_library_text` and the others): what to show, and what to keep of accents and points (each
/// "keep" reaches only a module that declares the filter, as SWORD does; a USFM Bible's text, which declares none, is
/// given as chosen). ScriptureViewer's `ScriptureDisplayOptions`.
pub const EB_OPTION_HEADINGS: u32 = option::HEADINGS;
pub const EB_OPTION_FOOTNOTES: u32 = option::FOOTNOTES;
pub const EB_OPTION_CROSS_REFERENCES: u32 = option::CROSS_REFERENCES;
pub const EB_OPTION_STRONGS: u32 = option::STRONGS;
pub const EB_OPTION_MORPHOLOGY: u32 = option::MORPHOLOGY;
pub const EB_OPTION_RED_LETTER: u32 = option::RED_LETTER;
pub const EB_OPTION_VERSE_PER_LINE: u32 = option::VERSE_PER_LINE;
pub const EB_OPTION_GREEK_ACCENTS: u32 = option::GREEK_ACCENTS;
pub const EB_OPTION_HEBREW_POINTS: u32 = option::HEBREW_POINTS;
pub const EB_OPTION_CANTILLATION: u32 = option::CANTILLATION;

/// The options as a presentation, the marks a text declares (Greek accents, Hebrew points, cantillation) taken out
/// only where the reader's options do not keep them.
pub(crate) fn presentation(options: u32, declares: [bool; 3]) -> Presentation {
    Presentation::for_options(options, declares)
}

/// The filters a module's conf declares (`GlobalOptionFilter=UTF8GreekAccents` and the like).
fn declares(module: &Module) -> [bool; 3] {
    [module.has_feature("GreekAccents"), module.has_feature("HebrewPoints"), module.has_feature("Cantillation")]
}

/// A USFM Bible's text declares nothing, so the reader's choice is applied as it is.
const USFM_DECLARES: [bool; 3] = [true, true, true];

/// An encoded text, as a call's result.
pub(crate) struct Encoded(pub(crate) Vec<u8>);

impl Payload for Encoded {
    fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

fn encode(text: &ScriptureText) -> Encoded {
    Encoded(encoded::encode(text))
}

// USFM Bibles, opened once

/// A USFM Bible opened: its books indexed, its versification, and the last few books read.
pub(crate) struct OpenedUsfm {
    stamp: Option<SystemTime>,
    pub(crate) bible: Bible,
    pub(crate) versification: &'static System,
    books: Mutex<Vec<(String, Arc<Book>)>>,
    features: OnceLock<Features>,
}

/// When a Bible's folder or its record last changed: a Bible installed again, or its record rewritten, opens again.
fn usfm_stamp(bible: &UsfmBible) -> Option<SystemTime> {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let folder = modified(&bible.folder);
    let record = modified(&bible.folder.join(ebmodules::usfm::RECORD_NAME));
    folder.max(record)
}

impl OpenedUsfm {
    /// What its text carries, found by reading its books the first time it is asked.
    pub(crate) fn features(&self) -> Features {
        *self.features.get_or_init(|| self.bible.features())
    }

    /// A book, read and indexed; the last three are kept.
    pub(crate) fn book(&self, osis: &str) -> Option<Arc<Book>> {
        let mut books = lock(&self.books);
        if let Some(at) = books.iter().position(|(o, _)| o == osis) {
            let found = books.remove(at);
            books.push(found.clone());
            return Some(found.1);
        }
        let file = self.bible.books.iter().find(|f| f.book.osis.eq_ignore_ascii_case(osis))?;
        let book = Arc::new(self.bible.book(file)?);
        books.push((file.book.osis.to_string(), Arc::clone(&book)));
        if books.len() > 3 {
            books.remove(0);
        }
        Some(book)
    }
}

impl EbLibrary {
    /// The USFM Bible, opened (again when it has changed).
    /// Opening it (again), its books are first kept as eBiblia keeps them (`Bible::compact`: gzipped, with a summary
    /// that opens it without reading them): at once for a Bible just installed (the apps open it to check it before
    /// moving it into place), and once for one installed before. A folder that cannot be written is read as it is.
    pub(crate) fn usfm_opened(&self, bible: &UsfmBible) -> Result<Arc<OpenedUsfm>, Failure> {
        let name = bible.name().to_string();
        if let Some(opened) = lock(&self.usfm).get(&name) {
            if opened.stamp == usfm_stamp(bible) {
                return Ok(Arc::clone(opened));
            }
        }
        let _ = Bible::compact(&bible.folder);
        // after compacting, which changes the folder
        let stamp = usfm_stamp(bible);
        let opened = Bible::open(&bible.folder).ok_or_else(|| Failure::not_found("the folder holds no Bible"))?;
        let versification = opened.versification(bible.record.chosen_versification.as_deref());
        let opened = Arc::new(OpenedUsfm {
            stamp,
            bible: opened,
            versification,
            books: Mutex::new(Vec::new()),
            features: OnceLock::new(),
        });
        lock(&self.usfm).insert(name, Arc::clone(&opened));
        Ok(opened)
    }
}

fn chapter_number(chapter: i32) -> Result<u32, Failure> {
    u32::try_from(chapter).ok().filter(|&c| c >= 1).ok_or_else(|| Failure::not_found("no such chapter"))
}

/// A chapter of a Bible or commentary, parsed, and how the reader's options present it in that work: presented, it is
/// what `eb_library_text` gives.
pub(crate) fn parsed_chapter(
    library: &EbLibrary,
    name: &str,
    book: &str,
    chapter: i32,
    options: u32,
) -> Result<(ParsedText, Presentation), Failure> {
    let chapter = chapter_number(chapter)?;
    match library.work(name)? {
        Work::Sword(module) => {
            let opened = library.reader(name)?;
            let mut opened = lock(&opened);
            let Reader::Verses(reader) = &mut opened.reader else {
                return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a Bible or commentary")));
            };
            let Some((_, known)) = reader.system.book(book) else { return Err(Failure::not_found("no such book")) };
            let read = reader.chapter(known.osis, chapter as usize).map_err(reader_failure)?;
            let commentary = module.module_type() == ModuleType::Commentary;
            let mut parsed = parse_chapter(&entries(&read), facts(&module), commentary)
                .ok_or_else(|| Failure::new(EB_ERR_UNSUPPORTED, "the markup gives no verses (TEI)"))?;
            parsed.full.identity = Some(PassageIdentity {
                work: module.name().to_string(),
                versification: module.versification().to_string(),
                book: known.osis.to_string(),
                chapter: Some(chapter),
            });
            Ok((parsed, presentation(options, declares(&module))))
        }
        Work::Usfm(bible) => {
            let opened = library.usfm_opened(&bible)?;
            let file = opened.bible.books.iter().find(|f| f.book.osis.eq_ignore_ascii_case(book));
            let file = file.ok_or_else(|| Failure::not_found("no such book"))?;
            let read = opened.book(file.book.osis).ok_or_else(|| Failure::not_found("the book cannot be read"))?;
            let mut parsed = read.chapter(chapter).ok_or_else(|| Failure::not_found("no such chapter"))?;
            parsed.full.identity = Some(PassageIdentity {
                work: bible.name().to_string(),
                versification: opened.versification.name.to_string(),
                book: file.book.osis.to_string(),
                chapter: Some(chapter),
            });
            Ok((parsed, presentation(options, USFM_DECLARES)))
        }
    }
}

/// A chapter of a Bible or commentary, a SWORD module's or a USFM Bible's, parsed and presented for the reader's
/// options: encoded text. As the apps' reader reads a chapter: its introduction (verse 0) first; an empty entry, and one
/// the same as the entry before it (a linked or repeated one), left out; a commentary's verse numbers each on its own
/// line. Its identity is the work, its versification, the book (OSIS) and the chapter.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_text(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    options: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        let (parsed, shown) = parsed_chapter(library, name, book, chapter, options)?;
        Ok(encode(&parsed.present(&shown)))
    })
}

/// A dictionary's (or devotional's) entry, found as `eb_library_entry` finds it, parsed and presented as the apps' study
/// pages show an entry (`ebtext::entry_text`): encoded text, with no identity.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `key` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_entry_text(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    options: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, key) = (text(name, "module name")?, text(key, "key")?);
        Ok(encode(&shown_entry_text(library, name, key, options)?))
    })
}

/// A dictionary's entry as `eb_library_entry_text` gives it.
pub(crate) fn shown_entry_text(
    library: &EbLibrary,
    name: &str,
    key: &str,
    options: u32,
) -> Result<ScriptureText, Failure> {
    let module = library.module(name)?;
    let opened = library.reader(name)?;
    let mut opened = lock(&opened);
    let Reader::Lex(reader) = &mut opened.reader else {
        return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a dictionary")));
    };
    let entry =
        reader.entry(key).map_err(reader_failure)?.ok_or_else(|| Failure::not_found(format!("no entry {key}")))?;
    let shown = presentation(options, declares(&module));
    Ok(entry_text(&entry.text, module.name(), facts(&module), Profile::Dictionary, &shown))
}

/// What a commentary says on one verse, for the study pages: the chapter's entries of that verse (every one, a linked
/// one too), joined by line ends and parsed as `eb_library_entry_text` parses an entry, with the commentary's profile:
/// encoded text. `EB_ERR_NOT_FOUND` when the commentary says nothing on the verse (its entries are empty or white space).
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_commentary_text(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    verse: i32,
    options: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        Ok(encode(&commentary_verse_text(library, name, book, chapter, verse, options)?))
    })
}

/// What a commentary says on one verse, as `eb_library_commentary_text` gives it.
pub(crate) fn commentary_verse_text(
    library: &EbLibrary,
    name: &str,
    book: &str,
    chapter: i32,
    verse: i32,
    options: u32,
) -> Result<ScriptureText, Failure> {
    let (module, raw) = verse_entries(library, name, book, chapter, verse)?;
    let raw: Vec<&str> = raw.iter().map(|(_, t)| t.as_str()).collect();
    let raw = raw.join("\n");
    if raw.chars().all(|c| ebtext::unicode::is_white_space_or_newline(c as u32)) {
        return Err(Failure::not_found("nothing on this verse"));
    }
    let shown = presentation(options, declares(&module));
    Ok(entry_text(&raw, module.name(), facts(&module), Profile::Commentary, &shown))
}

/// One verse with no number or heading around it, for a place that quotes a verse (the apps' unlock screen): the
/// verse's first entry with text, parsed as `ebtext::quoted_verse` parses it: encoded text. `EB_ERR_NOT_FOUND` when
/// the module has no text for the verse; `EB_ERR_UNSUPPORTED` for TEI.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `book` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_verse_text(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    verse: i32,
    options: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        let (module, raw) = verse_entries(library, name, book, chapter, verse)?;
        let (_, entry) = raw.first().ok_or_else(|| Failure::not_found("no such verse"))?;
        if entry.chars().all(|c| ebtext::unicode::is_white_space_or_newline(c as u32)) {
            return Err(Failure::not_found("no text for this verse"));
        }
        let facts: ModuleFacts = facts(&module);
        let shown = presentation(options, declares(&module));
        let quoted = quoted_verse(entry, facts, &shown)
            .ok_or_else(|| Failure::new(EB_ERR_UNSUPPORTED, "TEI gives no verses"))?;
        Ok(encode(&quoted))
    })
}

/// A SWORD module's entries for one verse of a chapter, in order (a linked entry with its text).
fn verse_entries(
    library: &EbLibrary,
    name: &str,
    book: &str,
    chapter: i32,
    verse: i32,
) -> Result<(Module, Vec<(u32, String)>), Failure> {
    let module = library.module(name)?;
    let number = chapter_number(chapter)?;
    let verse = u32::try_from(verse).map_err(|_| Failure::not_found("no such verse"))?;
    let opened = library.reader(name)?;
    let mut opened = lock(&opened);
    let Reader::Verses(reader) = &mut opened.reader else {
        return Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a Bible or commentary")));
    };
    if reader.system.book(book).is_none() {
        return Err(Failure::not_found("no such book"));
    }
    let read = reader.chapter(book, number as usize).map_err(reader_failure)?;
    let found = entries(&read).into_iter().filter(|&(v, _)| v == verse).map(|(v, t)| (v, t.to_string())).collect();
    Ok((module, found))
}

// A USFM Bible's description

/// A USFM Bible's books, the versification it follows, and what its text carries: `{"name", "versification", "books":
/// [{"code", "osis", "name", "shortName", "longName", "abbreviation", "newTestament", "versesPerChapter", "chapters"}],
/// "features": {"headings", "footnotes", "crossReferences", "redLetter", "strongs", "morphology"}}`. The books are the
/// Bible's own, each chapter's verses up to its highest number (0 for one it does not have). The versification is the name of
/// the one of SWORD's systems its record chooses, else of the nearest to its books. The features are found by reading the
/// books once.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_usfm_bible(
    library: *const EbLibrary,
    name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "Bible name")?;
        let bible = library.current().usfm_bible(name).ok_or_else(|| Failure::not_found(format!("no Bible {name}")))?;
        let opened = library.usfm_opened(&bible)?;
        let files: Vec<Value> = opened
            .bible
            .books
            .iter()
            .map(|f| {
                json!({ "code": f.book.code, "osis": f.book.osis, "name": ebversification::display_name(f.book.name), "shortName": f.short_name,
                        "longName": f.long_name, "abbreviation": f.abbreviation, "chapters": f.chapters,
                        "newTestament": f.book.testament == Testament::New, "versesPerChapter": f.verses_per_chapter() })
            })
            .collect();
        let features = opened.features();
        Ok(json!({
            "name": bible.name(),
            "versification": opened.versification.name,
            "books": files,
            "features": {
                "headings": features.headings, "footnotes": features.footnotes,
                "crossReferences": features.cross_references, "redLetter": features.red_letter,
                "strongs": features.strongs, "morphology": features.morphology,
            },
        }))
    })
}

/// The cache of opened USFM Bibles, by name.
pub(crate) type UsfmCache = Mutex<HashMap<String, Arc<OpenedUsfm>>>;
