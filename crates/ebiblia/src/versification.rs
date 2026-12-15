// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Versifications, book names in SWORD's languages, and references (`ebversification`). Nothing is kept between
//! calls: the locale is named in each. A book has one name in a language, the one shown (`display_name`: "3 John" for
//! SWORD's "III John"); SWORD's spelling is understood wherever a name is given.

use ebversification::chapters::{reference, step};
use ebversification::{display_name, locales, system, verses_in, Locale, System, Verse, WorkBook};
use serde_json::{json, Value};
use std::ffi::c_char;

use crate::library::Work;
use crate::study::chapter_json;
use crate::{answer, handle, json_arg, optional_text, text, EbBuffer, EbLibrary, Failure, EB_ERR_UNSUPPORTED};

/// The locale of that name ("de", "pt_BR", "fr-CA" is "fr"), or English.
pub(crate) fn locale(name: Option<&str>) -> &'static Locale {
    Locale::choose(name)
}

/// The system of that name, or KJV for none or one SWORD does not have (as SWORD reads such a module).
fn system_or_kjv(name: Option<&str>) -> &'static System {
    name.and_then(|n| system(Some(n))).unwrap_or_else(|| system(None).expect("KJV"))
}

/// The versification systems: an array of names ("KJV", "NRSV", ...).
///
/// # Safety
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_versification_systems(out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(json!(ebversification::canon::SYSTEMS.iter().map(|s| s.name).collect::<Vec<_>>())))
}

/// The books of a system (null or one SWORD does not have: KJV's) with their names in a locale (null: English):
/// `{"system", "books": [{"osis", "name", "abbreviation", "englishName", "newTestament", "versesPerChapter"}]}`.
///
/// # Safety
/// The strings are null or C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_versification_books(
    system_name: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let system = system_or_kjv(optional_text(system_name, "versification")?);
        let locale = locale(optional_text(locale_name, "locale")?);
        let books: Vec<Value> = system
            .books
            .iter()
            .map(|book| {
                json!({
                    "osis": book.osis,
                    "name": display_name(locale.book_name(book)),
                    "abbreviation": locale.book_abbrev(book),
                    "englishName": display_name(book.name),
                    "newTestament": book.testament == ebversification::Testament::New,
                    "versesPerChapter": book.verse_counts,
                })
            })
            .collect();
        Ok(json!({ "system": system.name, "books": books }))
    })
}

/// SWORD's locales: an array of `{"name", "description"}`, English first.
///
/// # Safety
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_locales(out: *mut EbBuffer) -> i32 {
    answer(out, || {
        Ok(Value::Array(locales().map(|l| json!({ "name": l.name, "description": l.description })).collect()))
    })
}

/// The locale for the reader's preferred languages (a JSON array, first preferred first: `["fr-CA", "en"]`): the
/// first SWORD has, by its whole name or a shorter form; English when none. `{"name",
/// "description"}`.
///
/// # Safety
/// `preferred` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_locale_choose(preferred: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let preferred: Vec<String> = json_arg(preferred, "preferred languages")?;
        let chosen = Locale::choose(preferred.iter().map(String::as_str));
        Ok(json!({ "name": chosen.name, "description": chosen.description }))
    })
}

/// A verse's reference in the locale and in English: with `last`, the verses up to it ("John 3:16-17"); verse 0, what
/// stands before a chapter's verses, the chapter ("Psalms 120").
pub(crate) fn verse_names(book: &WorkBook, verse: &Verse, last: Option<u32>, locale: &Locale) -> [String; 2] {
    let (chapter, number) = (verse.chapter, verse.verse);
    let written = |name| match (display_name(name), number, last) {
        (name, 0, _) => format!("{name} {chapter}"),
        (name, _, Some(last)) => format!("{name} {chapter}:{number}-{last}"),
        (name, _, None) => format!("{name} {chapter}:{number}"),
    };
    [written(locale.translate(book.name)), written(book.name)]
}

/// A verse as JSON, named as `verse_names` names it.
pub(crate) fn verse_json(book: &WorkBook, verse: &Verse, last: Option<u32>, locale: &Locale) -> Value {
    let (chapter, number) = (verse.chapter, verse.verse);
    let [shown, english] = verse_names(book, verse, last, locale);
    json!({
        "book": book.osis,
        "chapter": chapter,
        "verse": number,
        "osis": format!("{}.{chapter}.{number}", book.osis),
        "text": shown,
        "englishText": english,
    })
}

/// The books of a Bible or commentary, as references to it are read: a SWORD module's are its versification's, a USFM
/// Bible's its own, with its own names for them.
pub(crate) fn with_books<T>(
    library: &EbLibrary,
    name: &str,
    read: impl FnOnce(&[WorkBook]) -> Result<T, Failure>,
) -> Result<T, Failure> {
    match library.work(name)? {
        Work::Sword(module) if !module.verse_keyed() => {
            Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{name} is not a Bible or commentary")))
        }
        Work::Sword(module) => read(&system_or_kjv(Some(module.versification())).work_books()),
        Work::Usfm(bible) => {
            let opened = library.usfm_opened(&bible)?;
            read(&opened.bible.work_books())
        }
    }
}

/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4"), read in a system (null: KJV) with the book
/// names of a locale (null: English) and SWORD's English ones: an array of `{"book", "chapter", "verse", "osis",
/// "text", "englishText"}` ("John", 3, 16, "John.3.16", "John 3:16" in the locale, and in English). Numbers before a book
/// name nothing. `eb_library_passage` gives the verses of a work, with their words.
///
/// # Safety
/// `reference` is a C string, the others null or C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_verses(
    reference: *const c_char,
    system_name: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let reference = text(reference, "reference")?;
        let system = system_or_kjv(optional_text(system_name, "versification")?);
        let locale = locale(optional_text(locale_name, "locale")?);
        let books = system.work_books();
        let found = verses_in(reference, &books, None, locale);
        Ok(Value::Array(found.iter().map(|v| verse_json(&books[v.book], v, None, locale)).collect()))
    })
}

/// What a reference names, its book written out in full ("3 John 1:2", "John 3:16-18", "1. Mose 3", "Jude"): `{"book"
/// (OSIS), "name", "englishName", "chapter", "verse", "lastVerse"}`, the book named in the locale (null: English) and in
/// English; null for what it does not say (`lastVerse` when it names one verse). The book may be named in the locale, in
/// English or another of SWORD's languages, or by its OSIS id. Null when no versification has the book, or what follows
/// it is not a chapter and verses. `eb_verses` reads what a reader types.
///
/// # Safety
/// `text` is a C string, `locale_name` null or a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_reference(text: *const c_char, locale_name: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let written = crate::text(text, "reference")?;
        let locale = locale(optional_text(locale_name, "locale")?);
        Ok(json!(reference(written, locale).map(|found| json!({
            "book": found.book,
            "name": display_name(locale.translate(found.name)),
            "englishName": display_name(found.name),
            "chapter": found.chapter,
            "verse": found.verse,
            "lastVerse": found.last_verse,
        }))))
    })
}

/// A reference as a tab's title shows it, as a JSON string: the book cut to three letters, keeping a number before it
/// ("1 Corinthians 3:16" is "1 Cor 3:16", "1. Mose 3:1" is "1. Mos 3:1"); a book of three letters or fewer whole; text
/// with no space (the app's name) as it is.
///
/// # Safety
/// `text` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_reference_title(text: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(json!(ebversification::title_reference(crate::text(text, "text")?))))
}

/// The line put above copied verses, as a JSON string: "John 3:16 KJV", "John 3:16–18 KJV" (an en dash), or the
/// reference alone when `module` is null. `chapter` is the chapter's reference as shown ("3 John 1").
///
/// # Safety
/// `chapter` is a C string, `module` null or a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_reference_copy_line(
    chapter: *const c_char,
    first_verse: i32,
    last_verse: i32,
    module: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let chapter = crate::text(chapter, "chapter")?;
        let module = optional_text(module, "module")?;
        Ok(json!(ebversification::copy_reference_line(chapter, first_verse, last_verse, module)))
    })
}

/// The chapter `by` chapters on from a reference's ("John 3", "John 3:16"; -1 the one before, 0 the chapter itself) in
/// a Bible or commentary's books, over the books' boundaries: a SWORD module's are its versification's, a USFM Bible's
/// its own, over the chapters it lacks. The reference's book is named in the locale (null: English), in English, by its
/// OSIS id, or in another of SWORD's languages. `{"book" (OSIS), "chapter", "lastVerse", "text",
/// "englishText"}`, the reference in the locale and in English; null past either end, and
/// when the reference names no chapter or a book the work does not have.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `reference` C strings, `locale_name` null or a C string;
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_step(
    library: *const EbLibrary,
    name: *const c_char,
    reference: *const c_char,
    by: i32,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "module name")?;
        let reference = text(reference, "reference")?;
        let locale = locale(optional_text(locale_name, "locale")?);
        with_books(library, name, |books| {
            Ok(json!(step(books, reference, by, locale).map(|found| chapter_json(books, &found, locale))))
        })
    })
}

/// A language's code in one spelling and its name in English: `{"code", "name"}`, "de" and "German" for "deu", "ger" or
/// "de"; "zh-Hans" and "Chinese (Simplified)". For a code of no language known, the code as it is and a null name.
///
/// # Safety
/// `code` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_language(code: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let code = ebmodules::languages::canonical(text(code, "language")?);
        Ok(json!({ "name": ebmodules::languages::name(&code), "code": code }))
    })
}
