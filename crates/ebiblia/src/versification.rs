// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Versifications, book names in SWORD's languages, and references (`ebversification`). Nothing is kept between
//! calls: the locale is named in each.

use ebversification::{locales, system, verses, Locale, System};
use serde_json::{json, Value};
use std::ffi::c_char;

use crate::{answer, json_arg, optional_text, text, EbBuffer};

/// The locale of that name ("de", "pt_BR", "fr-CA" is "fr"), or English.
pub(crate) fn locale(name: Option<&str>) -> &'static Locale {
    Locale::choose(name)
}

/// The system of that name, or KJV for none or one SWORD does not have (as SWORD reads such a module).
fn system_or_kjv(name: Option<&str>) -> &'static System {
    name.and_then(|n| system(Some(n))).unwrap_or_else(|| system(None).expect("KJV"))
}

/// A book's name as the apps show it: SWORD's Roman numerals as digits, and no "of John" ("III John" is "3 John").
pub(crate) fn display_name(name: &str) -> String {
    name.replace("III ", "3 ").replace("II ", "2 ").replace("I ", "1 ").replace(" of John", "")
}

/// A reference as the apps show it ("III John 1:1" is "3 John 1:1").
pub(crate) fn display_reference(reference: &str) -> String {
    reference.replace("III ", "3 ").replace("II ", "2 ").replace("I ", "1 ").replace(" of John ", " ")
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
/// `{"system", "books": [{"osis", "name", "displayName", "abbreviation", "englishName", "newTestament",
/// "versesPerChapter"}]}`.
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
                let name = locale.book_name(book);
                json!({
                    "osis": book.osis,
                    "name": name,
                    "displayName": display_name(name),
                    "abbreviation": locale.book_abbrev(book),
                    "englishName": book.name,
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

/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4"), read in a system (null: KJV) with the book
/// names of a locale (null: English) and SWORD's English ones: an array of `{"book", "chapter", "verse", "osis",
/// "text", "displayText"}` ("John", 3, 16, "John.3.16", "John 3:16" in the locale, and as the apps show it).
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
        let found: Vec<Value> = verses(reference, system, locale)
            .iter()
            .map(|v| {
                let written = v.text(system, locale);
                json!({
                    "book": v.book(system).osis,
                    "chapter": v.chapter,
                    "verse": v.verse,
                    "osis": v.osis(system),
                    "displayText": display_reference(&written),
                    "text": written,
                })
            })
            .collect();
        Ok(Value::Array(found))
    })
}

/// SWORD's English name for a book's name in a locale ("1. Mose" in "de" is "Genesis"; an English name is itself): a
/// string, or null when the locale has no such name.
///
/// # Safety
/// `name` is a C string, `locale_name` null or a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_english_book_name(
    name: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let name = text(name, "book name")?;
        let locale = locale(optional_text(locale_name, "locale")?);
        let english = locale.english_name(name).or_else(|| {
            let systems = ebversification::canon::SYSTEMS.iter();
            systems.flat_map(|s| s.books.iter()).find(|b| b.name == name).map(|b| b.name)
        });
        Ok(json!(english))
    })
}

/// A Paratext versification as JSON: `{"name", "books": [{"osis", "name", "newTestament", "versesPerChapter"}],
/// "mappings": [{"here", "original", "count"}], "excluded": [verse]}`, a verse `{"book", "chapter", "verse", "part"}`.
pub(crate) fn paratext_json(v: &ebversification::paratext::Versification) -> Value {
    use ebversification::paratext::VerseRef;
    let verse = |r: &VerseRef| json!({ "book": r.book, "chapter": r.chapter, "verse": r.verse, "part": r.part });
    json!({
        "name": v.name,
        "books": v.books.iter().map(|b| json!({
            "osis": b.osis, "name": b.name, "versesPerChapter": b.verses_per_chapter,
            "newTestament": b.testament == ebversification::Testament::New,
        })).collect::<Vec<_>>(),
        "mappings": v.mappings.iter().map(|m| json!({
            "here": verse(&m.here), "original": verse(&m.original), "count": m.count,
        })).collect::<Vec<_>>(),
        "excluded": v.excluded.iter().map(verse).collect::<Vec<_>>(),
    })
}

/// Paratext's standard versifications (SIL's, for USFM Bibles): the one named (by its code, "eng", or its name,
/// "English", in any case) as `paratext_json` writes it, or with a null name all six in Paratext's numbering (Original,
/// Septuagint, Vulgate, English, Russian Protestant, Russian Orthodox). `EB_ERR_NOT_FOUND` for a name that is none.
///
/// # Safety
/// `name` is null or a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_versification_paratext(name: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || match optional_text(name, "versification")? {
        None => Ok(Value::Array(ebversification::paratext::systems().iter().map(paratext_json).collect())),
        Some(name) => ebversification::paratext::system(name)
            .map(paratext_json)
            .ok_or_else(|| crate::Failure::not_found(format!("no Paratext versification {name}"))),
    })
}
