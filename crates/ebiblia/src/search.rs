// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The search (`ebsearch`): an index per Bible or commentary, SWORD or USFM, built on the device on request and
//! kept beside the work (`<module's data folder>/ebiblia-index/<name>`, `<Bible's folder>/ebiblia-index/<name>`), or,
//! when the app gave an index folder, there (`<folder>/sword/<name>`, `<folder>/usfm/<name>`), with a stamp of what it
//! was built from beside it (`<name>.stamp`: the module's version and its files' sizes and times, the `ebiblia-index`
//! folder left out), so a module installed again is indexed again. A SWORD module is read for its index by a reader of
//! its own, so reading goes on meanwhile.

use ebsearch::{BookRef, Error as SearchError, IndexBuilder, Range, SearchIndex};
use ebsword::Testament;
use ebtext::search_items;
use ebtext::usfm::Bible;
use serde_json::{json, Value};
use std::ffi::c_char;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use crate::library::{EbLibrary, Work};
use crate::read::{self, Reader};
use crate::{answer, handle, lock, text, EbBuffer, EbProgress, Failure, Progress, Table};
use crate::{EB_ERR_CANCELLED, EB_ERR_CORRUPT, EB_ERR_NO_INDEX, EB_ERR_UNSUPPORTED};

pub const EB_RANGE_ALL: i32 = 0;
pub const EB_RANGE_OLD_TESTAMENT: i32 = 1;
pub const EB_RANGE_NEW_TESTAMENT: i32 = 2;
pub const EB_RANGE_BOOK: i32 = 3;

/// A search's table's columns (`EB_HIT_*`): the book's OSIS id (a string), the chapter, the verse (for a title, the verse
/// it stands before), the last verse of a bridge (0 for none), and 1 for a psalm's title.
pub const EB_HIT_BOOK: u32 = 0;
pub const EB_HIT_CHAPTER: u32 = 2;
pub const EB_HIT_VERSE: u32 = 3;
pub const EB_HIT_LAST_VERSE: u32 = 4;
pub const EB_HIT_TITLE: u32 = 5;
pub const EB_HIT_COLUMNS: u32 = 6;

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
        let order = file.book.order() as u32;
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

unsafe fn range(range: i32, book: *const c_char) -> Result<Range, Failure> {
    Ok(match range {
        EB_RANGE_ALL => Range::All,
        EB_RANGE_OLD_TESTAMENT => Range::OldTestament,
        EB_RANGE_NEW_TESTAMENT => Range::NewTestament,
        EB_RANGE_BOOK => Range::Book(text(book, "book")?.to_string()),
        _ => return Err(Failure::argument(format!("no range {range}"))),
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

/// Searches a Bible or commentary with a query as the apps' search sheets write it (`&&`, `||`, quotes, `*`,
/// `lemma:`), in a range (`EB_RANGE_*`; `book`, an OSIS id, for `EB_RANGE_BOOK`): a table of hits (`EB_HIT_*`) in the
/// module's order, each book's id once in its text. `EB_ERR_NO_INDEX` until its index is built.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings (`book` may be null but for
/// `EB_RANGE_BOOK`); `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_search(
    library: *const EbLibrary,
    name: *const c_char,
    query: *const c_char,
    range_kind: i32,
    book: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        let hits = index.search(text(query, "query")?, &range(range_kind, book)?).map_err(search_failure)?;
        let mut table = Table::new(EB_HIT_COLUMNS as usize);
        let mut books: Vec<(String, [u32; 2])> = Vec::new();
        for h in &hits {
            // the hits come book by book, so the last book is nearly always this one
            let cells = match books.iter().rev().find(|(osis, _)| *osis == h.osis) {
                Some((_, cells)) => *cells,
                None => {
                    let cells = table.text(&h.osis);
                    books.push((h.osis.clone(), cells));
                    cells
                }
            };
            table.row(&[cells[0], cells[1], h.chapter, h.verse, h.last_verse.unwrap_or(0), h.title as u32]);
        }
        Ok(table)
    })
}

/// "Did you mean …?": for each word of the query the index lacks, its closest words (at most `limit`): an array of
/// `{"word", "candidates"}`.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_suggestions(
    library: *const EbLibrary,
    name: *const c_char,
    query: *const c_char,
    limit: u32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        let suggestions = index.suggestions(text(query, "query")?, limit as usize).map_err(search_failure)?;
        Ok(Value::Array(suggestions.iter().map(|s| json!({ "word": s.word, "candidates": s.candidates })).collect()))
    })
}

/// The query with the closest words put in for those the index lacks: a string, or null when it lacks none or has
/// nothing close.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_did_you_mean(
    library: *const EbLibrary,
    name: *const c_char,
    query: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let index = index_of(library, name)?;
        Ok(json!(index.did_you_mean(text(query, "query")?).map_err(search_failure)?))
    })
}
