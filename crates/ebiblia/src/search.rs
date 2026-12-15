// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The search (`ebsearch`): an index per Bible or commentary, SWORD or USFM, built on the device on request and
//! kept beside the work (`<module's data folder>/ebiblia-index/<name>`, `<Bible's folder>/ebiblia-index/<name>`), or,
//! when the app gave an index folder, there (`<folder>/sword/<name>`, `<folder>/usfm/<name>`), with a stamp of what it
//! was built from beside it (`<name>.stamp`: the module's version and its files' sizes and times, the `ebiblia-index`
//! folder left out), so a module installed again is indexed again. A SWORD module is read for its index by a reader of
//! its own, so reading goes on meanwhile.

use ebsearch::{marks, BookRef, Error as SearchError, IndexBuilder, Range, Search, SearchIndex, Words};
use ebsword::Testament;
use ebtext::search_items;
use ebtext::usfm::Bible;
use ebversification::{chapters::reference, verses_in, Locale, Verse, WorkBook};
use serde_json::{json, Value};
use std::ffi::c_char;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use crate::library::{EbLibrary, Work};
use crate::read::{self, Reader};
use crate::text::parsed_chapter;
use crate::versification::{locale, verse_names, with_books};
use crate::{answer, handle, lock, optional_text, text, EbBuffer, EbProgress, Failure, Progress, Table};
use crate::{EB_ERR_CANCELLED, EB_ERR_CORRUPT, EB_ERR_NO_INDEX, EB_ERR_UNSUPPORTED};

pub const EB_RANGE_ALL: i32 = 0;
pub const EB_RANGE_OLD_TESTAMENT: i32 = 1;
pub const EB_RANGE_NEW_TESTAMENT: i32 = 2;
pub const EB_RANGE_BOOK: i32 = 3;

/// How what the reader typed is taken (`ebsearch::Search`), a sum: all the words (0), any of them, or one phrase; each
/// word as a word's beginning; Strong's numbers as numbers.
pub const EB_SEARCH_ANY_WORD: u32 = 1;
pub const EB_SEARCH_PHRASE: u32 = 2;
pub const EB_SEARCH_WORD_STARTS: u32 = 4;
pub const EB_SEARCH_STRONGS: u32 = 8;

/// A search's table's columns (`EB_HIT_*`): the book's OSIS id (a string), the chapter, the verse (for a title, the verse
/// it stands before), the last verse of a bridge (0 for none), 1 for a psalm's title, and the reference in the locale and
/// in English (strings).
pub const EB_HIT_BOOK: u32 = 0;
pub const EB_HIT_CHAPTER: u32 = 2;
pub const EB_HIT_VERSE: u32 = 3;
pub const EB_HIT_LAST_VERSE: u32 = 4;
pub const EB_HIT_TITLE: u32 = 5;
pub const EB_HIT_TEXT: u32 = 6;
pub const EB_HIT_ENGLISH_TEXT: u32 = 8;
pub const EB_HIT_COLUMNS: u32 = 10;

/// A search's marks' table's columns: where one starts in the chapter's text and how long it is, in UTF-16.
pub const EB_MARK_START: u32 = 0;
pub const EB_MARK_LENGTH: u32 = 1;
pub const EB_MARK_COLUMNS: u32 = 2;

fn search_failure(e: SearchError) -> Failure {
    match e {
        SearchError::Io(e) => e.into(),
        other => Failure::new(EB_ERR_CORRUPT, other.to_string()),
    }
}

/// A name made safe as a folder's.
fn folder_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
}

/// The folder beside a work that holds its index (and, for modules sharing their files, the others'), left out of
/// the stamp.
pub const BESIDE: &str = "ebiblia-index";

/// Where a work's index is kept: in the app's index folder when it gave one, else beside the work.
fn work_folder(library: &EbLibrary, work: &Work) -> Result<PathBuf, Failure> {
    if let Some(root) = library.indexes.as_deref() {
        return Ok(match work {
            Work::Sword(module) => root.join("sword").join(folder_name(module.name())),
            Work::Usfm(bible) => root.join("usfm").join(folder_name(bible.name())),
        });
    }
    match work {
        Work::Sword(module) => module
            .data_folder()
            .map(|data| library.root().join(data).join(BESIDE).join(folder_name(module.name())))
            .ok_or_else(|| Failure::new(EB_ERR_UNSUPPORTED, format!("{} has no data folder", module.name()))),
        Work::Usfm(bible) => Ok(bible.folder.join(BESIDE).join(folder_name(bible.name()))),
    }
}

/// Where the indexes of whatever has that name may be: a SWORD module's and a USFM Bible's.
pub(crate) fn index_folders(library: &EbLibrary, name: &str) -> Vec<PathBuf> {
    if let Some(root) = library.indexes.as_deref() {
        return vec![root.join("sword").join(folder_name(name)), root.join("usfm").join(folder_name(name))];
    }
    library.work(name).ok().and_then(|work| work_folder(library, &work).ok()).into_iter().collect()
}

fn stamp_file(folder: &Path) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(".stamp");
    folder.with_file_name(name)
}

/// Where a work's index is kept.
pub(crate) fn work_index_folder(library: &EbLibrary, work: &Work) -> Option<PathBuf> {
    work_folder(library, work).ok()
}

/// An index made stale: its stamp taken away, so it is built again before it is searched.
pub(crate) fn mark_stale(folder: &Path) {
    let _ = fs::remove_file(stamp_file(folder));
}

/// An index and its stamp taken away.
pub(crate) fn remove_index(folder: &Path) -> io::Result<()> {
    for result in [fs::remove_file(stamp_file(folder)), fs::remove_dir_all(folder)] {
        match result {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// The files under `folder`, each as "path size time", sorted; the indexes kept beside the work left out.
fn file_lines(folder: &Path, lines: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() && entry.file_name() == BESIDE {
            continue;
        }
        if meta.is_dir() {
            file_lines(&path, lines);
        } else {
            let time = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            lines.push(format!("{} {} {time}", path.to_string_lossy(), meta.len()));
        }
    }
}

/// What a work's index is built from, as text: a different stamp means the index is stale.
fn stamp(library: &EbLibrary, work: &Work) -> String {
    let mut lines = Vec::new();
    match work {
        Work::Sword(module) => {
            lines.push(format!("sword {} {}", module.name(), module.version().unwrap_or("")));
            if let Some(data) = module.data_folder() {
                file_lines(&library.root().join(data), &mut lines);
            }
        }
        Work::Usfm(bible) => {
            lines.push(format!("usfm {} {}", bible.name(), bible.record.update_date));
            file_lines(&bible.folder, &mut lines);
        }
    }
    lines[1..].sort();
    lines.push(format!("index format {}", ebsearch::FORMAT));
    lines.join("\n")
}

/// A Bible's or commentary's index, current and open; None when it has none (or a stale one).
fn open_index(library: &EbLibrary, work: &Work) -> Result<Option<Arc<SearchIndex>>, Failure> {
    let folder = work_folder(library, work)?;
    let current = fs::read_to_string(stamp_file(&folder)).ok() == Some(stamp(library, work));
    let mut searches = lock(&library.searches);
    if !current {
        searches.remove(&folder);
        return Ok(None);
    }
    if let Some(index) = searches.get(&folder) {
        return Ok(Some(Arc::clone(index)));
    }
    let Some(index) = SearchIndex::open(&folder).map_err(search_failure)? else { return Ok(None) };
    let index = Arc::new(index);
    searches.insert(folder, Arc::clone(&index));
    Ok(Some(index))
}

fn searchable(work: &Work) -> Result<(), Failure> {
    match work {
        Work::Sword(module) if !module.verse_keyed() => {
            Err(Failure::new(EB_ERR_UNSUPPORTED, format!("{} is not a Bible or commentary", module.name())))
        }
        _ => Ok(()),
    }
}

fn cancelled() -> Failure {
    Failure::new(EB_ERR_CANCELLED, "cancelled")
}

/// Builds a SWORD module's index with a reader of its own; progress in chapters.
fn build_sword(
    library: &EbLibrary,
    module: &ebmodules::Module,
    folder: &Path,
    progress: Progress,
) -> Result<SearchIndex, Failure> {
    let Reader::Verses(mut reader) = read::open(&library.root(), module)? else {
        return Err(Failure::new(EB_ERR_UNSUPPORTED, "not a Bible or commentary"));
    };
    let total: usize = reader.system.books.iter().map(|b| b.chapters()).sum();
    let mut builder = IndexBuilder::create(folder).map_err(search_failure)?;
    let mut done = 0;
    for (index, book) in reader.system.books.iter().enumerate() {
        let reference = BookRef {
            index: index as u32,
            osis: book.osis.to_string(),
            new_testament: book.testament == Testament::New,
        };
        for chapter in 1..=book.chapters() {
            if progress.cancelled() {
                return Err(cancelled());
            }
            let read = reader.chapter_of(book, chapter).map_err(read::reader_failure)?;
            if let Some(parsed) = read::parse(module, &read) {
                builder.add_verses(&reference, chapter as u32, &search_items(&parsed)).map_err(search_failure)?;
            }
            done += 1;
            progress.report(done as u64, total as u64);
        }
    }
    builder.finish().map_err(search_failure)
}

/// Builds a USFM Bible's index; progress in books.
fn build_usfm(bible_folder: &Path, folder: &Path, progress: Progress) -> Result<SearchIndex, Failure> {
    let bible = Bible::open(bible_folder).ok_or_else(|| Failure::not_found("the folder holds no Bible"))?;
    let mut builder = IndexBuilder::create(folder).map_err(search_failure)?;
    let total = bible.books.len() as u64;
    for (done, file) in bible.books.iter().enumerate() {
        if progress.cancelled() {
            return Err(cancelled());
        }
        let order = done as u32; // in the Bible's order
        let new_testament = file.book.testament == ebtext::usfm::Testament::New;
        let book = BookRef { index: order, osis: file.book.osis.to_string(), new_testament };
        if let Some(read) = bible.book(file) {
            for &chapter in &file.chapters {
                if let Some(parsed) = read.chapter(chapter) {
                    builder.add_verses(&book, chapter, &search_items(&parsed)).map_err(search_failure)?;
                }
            }
        }
        progress.report(done as u64 + 1, total);
    }
    builder.finish().map_err(search_failure)
}

/// Whether a Bible or commentary (SWORD or USFM) has a current search index: true or false.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_has_index(
    library: *const EbLibrary,
    name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let work = library.work(text(name, "module name")?)?;
        searchable(&work)?;
        Ok(Value::Bool(open_index(library, &work)?.is_some()))
    })
}

/// The bytes a Bible's or commentary's current search index takes on disk (its folder and stamp): a number, or null
/// when it has none (or none current), for the module's preferences.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_index_size(
    library: *const EbLibrary,
    name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let work = library.work(text(name, "module name")?)?;
        searchable(&work)?;
        if open_index(library, &work)?.is_none() {
            return Ok(Value::Null);
        }
        let folder = work_folder(library, &work)?;
        let stamp = fs::metadata(stamp_file(&folder)).map_or(0, |m| m.len());
        Ok(json!(folder_bytes(&folder) + stamp))
    })
}

/// The bytes of the files under `folder`.
fn folder_bytes(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => folder_bytes(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Builds a Bible's or commentary's search index (seconds; call it off the main thread), in place of any it had.
/// `progress` (may be null) hears the chapters (SWORD) or books (USFM) done, and is asked whether to stop: cancelled,
/// nothing is kept (`EB_ERR_CANCELLED`). `{"entries"}`: the verses and titles indexed.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `progress` null or valid for the call; `out` is
/// valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_build_index(
    library: *const EbLibrary,
    name: *const c_char,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let library = handle(library, "library")?;
        let work = library.work(text(name, "module name")?)?;
        searchable(&work)?;
        let folder = work_folder(library, &work)?;
        let one = Arc::clone(lock(&library.building).entry(folder.clone()).or_insert_with(|| Arc::new(Mutex::new(()))));
        let _one = lock(&one);
        lock(&library.searches).remove(&folder);
        remove_index(&folder)?;
        if let Some(parent) = folder.parent() {
            fs::create_dir_all(parent)?;
        }
        // the stamp as it was before reading, so a change made while building shows as stale
        let stamp = stamp(library, &work);
        let built = match &work {
            Work::Sword(module) => build_sword(library, module, &folder, progress),
            Work::Usfm(bible) => build_usfm(&bible.folder, &folder, progress),
        };
        let index = match built {
            Ok(index) => index,
            Err(e) => {
                let _ = remove_index(&folder);
                return Err(e);
            }
        };
        fs::write(stamp_file(&folder), stamp)?;
        let entries = index.len();
        lock(&library.searches).insert(folder, Arc::new(index));
        Ok(json!({ "entries": entries }))
    })
}

/// Deletes a Bible's or commentary's search index.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_delete_index(
    library: *const EbLibrary,
    name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let work = library.work(text(name, "module name")?)?;
        let folder = work_folder(library, &work)?;
        lock(&library.searches).remove(&folder);
        remove_index(&folder)?;
        Ok(Value::Null)
    })
}

/// What the reader typed and how it is taken (`EB_SEARCH_*`).
unsafe fn search<'a>(typed: *const c_char, how: u32) -> Result<Search<'a>, Failure> {
    let words = match how & (EB_SEARCH_ANY_WORD | EB_SEARCH_PHRASE) {
        0 => Words::All,
        EB_SEARCH_ANY_WORD => Words::Any,
        EB_SEARCH_PHRASE => Words::Phrase,
        _ => return Err(Failure::argument("a search is of any word or of a phrase, not both")),
    };
    if how > (EB_SEARCH_PHRASE | EB_SEARCH_WORD_STARTS | EB_SEARCH_STRONGS) {
        return Err(Failure::argument(format!("no way to search {how}")));
    }
    Ok(Search {
        text: text(typed, "search")?,
        words,
        word_starts: how & EB_SEARCH_WORD_STARTS != 0,
        strongs: how & EB_SEARCH_STRONGS != 0,
    })
}

/// The part of a work to search; the book is a reference's, in the work's own books.
fn range(kind: i32, book: Option<&str>, books: &[WorkBook], locale: &Locale) -> Result<Range, Failure> {
    Ok(match kind {
        EB_RANGE_ALL => Range::All,
        EB_RANGE_OLD_TESTAMENT => Range::OldTestament,
        EB_RANGE_NEW_TESTAMENT => Range::NewTestament,
        EB_RANGE_BOOK => {
            let written = book.ok_or_else(|| Failure::argument("no book to search"))?;
            // as a reader may type it, else written out in full in another language (a range kept from before)
            let osis = match verses_in(written, books, None, locale).first() {
                Some(verse) => Some(books[verse.book].osis),
                None => reference(written, locale).map(|r| r.book).filter(|osis| books.iter().any(|b| b.osis == *osis)),
            };
            let osis = osis.ok_or_else(|| Failure::not_found(format!("no book {written}")))?;
            Range::Book(osis.to_string())
        }
        _ => return Err(Failure::argument(format!("no range {kind}"))),
    })
}

/// The search index of `name`, or `EB_ERR_NO_INDEX`.
unsafe fn index_of(library: *const EbLibrary, name: *const c_char) -> Result<Arc<SearchIndex>, Failure> {
    let library = handle(library, "library")?;
    let name = text(name, "module name")?;
    let work = library.work(name)?;
    searchable(&work)?;
    open_index(library, &work)?.ok_or_else(|| Failure::new(EB_ERR_NO_INDEX, format!("{name} has no search index")))
}

/// Searches a Bible or commentary for what the reader typed, taken as they chose (`how`, a sum of `EB_SEARCH_*`;
/// `ebsearch::Search`), in a range (`EB_RANGE_*`; for `EB_RANGE_BOOK`, the book of the reference `book`, read in the
/// work's own books, in the locale or in English): a table of hits (`EB_HIT_*`) in the work's order. A verse is one hit; a
/// psalm's title is one of its own only when its verse is not found too. References are named in the locale (null:
/// English), a bridge whole. `EB_ERR_NO_INDEX` until its index is built; `EB_ERR_NOT_FOUND` for a book it does not have.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `typed` C strings, `book` and `locale_name` null or C
/// strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_search(
    library: *const EbLibrary,
    name: *const c_char,
    typed: *const c_char,
    how: u32,
    range_kind: i32,
    book: *const c_char,
    locale_name: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        let search = search(typed, how)?;
        let book = optional_text(book, "book")?;
        let locale = locale(optional_text(locale_name, "locale")?);
        with_books(handle(library, "library")?, text(name, "module name")?, |books| {
            let hits = index.search(&search, &range(range_kind, book, books, locale)?).map_err(search_failure)?;
            let mut table = Table::new(EB_HIT_COLUMNS as usize);
            // the hits come book by book: the book of the last one, and its id in the table
            let mut last: Option<(&WorkBook, [u32; 2])> = None;
            for (i, hit) in hits.iter().enumerate() {
                let place = |h: &ebsearch::Hit| (h.osis == hit.osis, h.chapter, h.verse);
                if hit.title && hits.get(i + 1).is_some_and(|next| !next.title && place(next) == place(hit)) {
                    continue;
                }
                let (book, id) = match last {
                    Some(found) if found.0.osis == hit.osis => found,
                    _ => {
                        let known = books.iter().find(|b| b.osis == hit.osis);
                        let known = known.ok_or_else(|| Failure::not_found(format!("no book {}", hit.osis)))?;
                        (known, table.text(&hit.osis))
                    }
                };
                last = Some((book, id));
                let verse = Verse { book: 0, chapter: hit.chapter as u16, verse: hit.verse as u16 };
                let [shown, english] = verse_names(book, &verse, hit.last_verse, locale);
                let at = table.text(&shown);
                let in_english = if english == shown { at } else { table.text(&english) };
                let last_verse = hit.last_verse.unwrap_or(0);
                table.row(&[
                    id[0],
                    id[1],
                    hit.chapter,
                    hit.verse,
                    last_verse,
                    hit.title as u32,
                    at[0],
                    at[1],
                    in_english[0],
                    in_english[1],
                ]);
            }
            Ok(table)
        })
    })
}

/// The words a search marks in a chapter as `eb_library_text` gives it for the same `options`: a table of where each
/// starts in the text and its length, in UTF-16 (`EB_MARK_*`), in order. Those the search finds a verse by, wherever they
/// stand in the chapter: a word's possessive but not a longer word, the whole of a word whose beginning was typed, a
/// phrase where its words follow one another, the words that carry a Strong's number; nothing in headings and notes. No
/// index is needed.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name`, `book` and `typed` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_search_marks(
    library: *const EbLibrary,
    name: *const c_char,
    book: *const c_char,
    chapter: i32,
    options: u32,
    typed: *const c_char,
    how: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let (name, book) = (text(name, "module name")?, text(book, "book")?);
        let search = search(typed, how)?;
        let (parsed, shown) = parsed_chapter(library, name, book, chapter, options)?;
        let mut table = Table::new(EB_MARK_COLUMNS as usize);
        for (start, length) in marks(&parsed, &shown, &search) {
            table.row(&[start as u32, length as u32]);
        }
        Ok(table)
    })
}

/// "Did you mean …?": for each whole word of a search (`eb_library_search`'s `typed` and `how`) the index lacks, its
/// closest words (at most `limit`): an array of `{"word", "candidates"}`.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_suggestions(
    library: *const EbLibrary,
    name: *const c_char,
    typed: *const c_char,
    how: u32,
    limit: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        let suggestions = index.suggestions(&search(typed, how)?, limit as usize).map_err(search_failure)?;
        Ok(Value::Array(suggestions.iter().map(|s| json!({ "word": s.word, "candidates": s.candidates })).collect()))
    })
}

/// What was typed with the closest words put in for those the index lacks, the rest as it was, to search the same way: a
/// string, or null when the index lacks none or has nothing close.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_did_you_mean(
    library: *const EbLibrary,
    name: *const c_char,
    typed: *const c_char,
    how: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        Ok(json!(index.did_you_mean(&search(typed, how)?).map_err(search_failure)?))
    })
}
