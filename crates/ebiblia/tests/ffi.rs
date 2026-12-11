// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The C interface, called as the apps call it, offline: ebsword's fixture modules (public domain, or our own) copied
//! into a temporary library, ebtext's USFM sample, and a repository served by a fetcher written here in the
//! host's place (its functions are `extern "C"`, as URLSession's and OkHttp's glue will be). What each call gives is
//! checked against the crates it wraps.

use ebiblia::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ebsword/tests/fixtures")
}

fn usfm_sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ebtext/tests/fixtures/usfm-sample")
}

fn temp(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ebiblia-ffi-test-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// Runs a call: its status and its JSON, the buffer freed.
fn call(f: impl FnOnce(*mut EbBuffer) -> i32) -> (i32, Value) {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let code = f(&mut buffer);
    assert!(!buffer.data.is_null(), "every call fills its buffer");
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }.to_vec();
    unsafe { eb_buffer_free(&mut buffer) };
    assert!(buffer.data.is_null() && buffer.len == 0);
    let value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("not JSON ({e}): {bytes:?}"));
    (code, value)
}

fn ok(f: impl FnOnce(*mut EbBuffer) -> i32) -> Value {
    let (code, value) = call(f);
    assert_eq!(code, EB_OK, "{value}");
    value
}

/// A call that fails with `code`, and its error's name.
fn fails(code: i32, f: impl FnOnce(*mut EbBuffer) -> i32) -> Value {
    let (got, value) = call(f);
    assert_eq!(got, code, "{value}");
    assert!(value["message"].is_string(), "{value}");
    value
}

/// A bulky call's result, read as C reads `eb_table`: rows of u32 cells and the text the strings point into.
#[derive(Debug, PartialEq)]
struct Rows {
    columns: usize,
    cells: Vec<u32>,
    text: Vec<u8>,
}

impl Rows {
    fn len(&self) -> usize {
        self.cells.len() / self.columns
    }

    fn cell(&self, row: usize, column: u32) -> u32 {
        self.cells[row * self.columns + column as usize]
    }

    fn string(&self, row: usize, column: u32) -> String {
        let (start, length) = (self.cell(row, column) as usize, self.cell(row, column + 1) as usize);
        String::from_utf8(self.text[start..start + length].to_vec()).expect("a string cell is UTF-8")
    }
}

/// Runs a call whose result is a table: the table, or its status and error JSON; the buffer freed.
fn table_call(f: impl FnOnce(*mut EbBuffer) -> i32) -> Result<Rows, (i32, Value)> {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let code = f(&mut buffer);
    assert!(!buffer.data.is_null() && (buffer.data as usize).is_multiple_of(8), "an 8-byte aligned buffer");
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }.to_vec();
    unsafe { eb_buffer_free(&mut buffer) };
    if code != EB_OK {
        return Err((code, serde_json::from_slice(&bytes).expect("a failure is JSON")));
    }
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (rows, columns) = (word(0) as usize, word(4) as usize);
    let cells: Vec<u32> = (0..rows * columns).map(|i| word(8 + 4 * i)).collect();
    let text = bytes[8 + 4 * rows * columns..].to_vec();
    Ok(Rows { columns, cells, text })
}

fn table(f: impl FnOnce(*mut EbBuffer) -> i32) -> Rows {
    table_call(f).unwrap_or_else(|(code, json)| panic!("status {code}: {json}"))
}

/// A chapter's table as (verse, text, linked).
fn chapter_entries(rows: &Rows) -> Vec<(u32, String, bool)> {
    assert_eq!(rows.columns, EB_CHAPTER_COLUMNS as usize);
    (0..rows.len())
        .map(|r| {
            (rows.cell(r, EB_CHAPTER_VERSE), rows.string(r, EB_CHAPTER_TEXT), rows.cell(r, EB_CHAPTER_LINKED) != 0)
        })
        .collect()
}

/// The verses' table as the JSON objects the tests compare.
fn verse_items(rows: &Rows) -> Vec<Value> {
    assert_eq!(rows.columns, EB_VERSE_COLUMNS as usize);
    (0..rows.len())
        .map(|r| {
            let last = rows.cell(r, EB_VERSE_LAST_VERSE);
            json!({ "verse": rows.cell(r, EB_VERSE_VERSE), "lastVerse": if last == 0 { Value::Null } else { json!(last) },
                    "title": rows.cell(r, EB_VERSE_TITLE) != 0, "text": rows.string(r, EB_VERSE_TEXT) })
        })
        .collect()
}

struct Lib {
    root: PathBuf,
    handle: *mut EbLibrary,
}

impl Drop for Lib {
    fn drop(&mut self) {
        unsafe { eb_library_close(self.handle) };
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A library holding a copy of ebsword's fixtures, with a USFM folder and an index folder.
fn library(name: &str) -> Lib {
    let root = temp(name);
    copy_tree(&fixtures().join("mods.d"), &root.join("library/mods.d"));
    copy_tree(&fixtures().join("modules"), &root.join("library/modules"));
    open_library(root, true)
}

fn open_library(root: PathBuf, indexes: bool) -> Lib {
    let (folder, usfm, index) = (
        c(&root.join("library").to_string_lossy()),
        c(&root.join("usfm").to_string_lossy()),
        c(&root.join("indexes").to_string_lossy()),
    );
    let mut handle = null_mut();
    let index = if indexes { index.as_ptr() } else { null() };
    ok(|out| unsafe { eb_library_open(folder.as_ptr(), usfm.as_ptr(), index, &mut handle, out) });
    assert!(!handle.is_null());
    Lib { root, handle }
}

#[test]
fn modules_and_their_facts() {
    let lib = library("facts");
    let modules = ok(|out| unsafe { eb_library_modules(lib.handle, out) });
    let names: Vec<&str> = modules.as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    let expected = ebmodules::Library::open(&fixtures()).unwrap();
    assert_eq!(names, expected.names());

    let kjv = ok(|out| unsafe { eb_library_module(lib.handle, c("KJVZip").as_ptr(), out) });
    assert_eq!(kjv["kind"], "bible");
    assert_eq!(kjv["type"], "Biblical Texts");
    assert_eq!(kjv["sourceType"], "OSIS");
    assert_eq!(kjv["versification"], "KJV");
    assert_eq!(kjv["verseKeyed"], true);
    assert_eq!(kjv["encrypted"], false);
    assert_eq!(kjv["refused"], Value::Null);
    let dictionary = ok(|out| unsafe { eb_library_module(lib.handle, c("DictZip").as_ptr(), out) });
    assert_eq!(dictionary["kind"], "dictionary");
    assert_eq!(dictionary["verseKeyed"], false);
    let locked = ok(|out| unsafe { eb_library_module(lib.handle, c("KJVLocked").as_ptr(), out) });
    assert_eq!((locked["encrypted"].clone(), locked["locked"].clone()), (json!(true), json!(false)));

    let missing = fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_library_module(lib.handle, c("Nope").as_ptr(), out) });
    assert_eq!(missing["error"], "notFound");

    let entry = |key: &str| {
        ok(|out| unsafe { eb_library_config_entry(lib.handle, c("KJVZip").as_ptr(), c(key).as_ptr(), out) })
    };
    assert_eq!(entry("CompressType"), "ZIP");
    assert_eq!(entry("NoSuchKey"), Value::Null);
    let feature =
        ok(|out| unsafe { eb_library_has_feature(lib.handle, c("KJVZip").as_ptr(), c("GreekDef").as_ptr(), out) });
    assert_eq!(feature, false);

    let about = ok(|out| unsafe { eb_library_about(lib.handle, c("KJVZip").as_ptr(), c("2.0").as_ptr(), out) });
    let about = about.as_array().unwrap();
    assert_eq!(about[0], json!({ "title": "AboutModuleName", "kind": "plain", "text": "KJVZip", "block": false }));
    assert!(about.iter().any(|f| f["title"] == "AboutModuleCurrentVersion" && f["text"] == "2.0"));
    assert!(about.iter().any(|f| f["kind"] == "language" && f["text"] == "en"));
}

#[test]
fn chapters_entries_and_keys_as_sl_sword_reads_them() {
    let lib = library("read");
    let chapter =
        table(|out| unsafe { eb_library_chapter(lib.handle, c("KJVZip").as_ptr(), c("gen").as_ptr(), 1, out) });
    let mut direct = ebsword::VerseModule::open(&fixtures(), &fixtures().join("mods.d/kjvzip.conf")).unwrap();
    let read = direct.chapter("Gen", 1).unwrap();
    assert_eq!(chapter.text, read.text.as_bytes(), "the table's text is the chapter's");
    let entries = chapter_entries(&chapter);
    assert_eq!(entries.len(), read.entries.len());
    for (mine, theirs) in entries.iter().zip(&read.entries) {
        assert_eq!(mine.0, theirs.verse as u32);
        assert_eq!(mine.2, theirs.linked);
        assert_eq!(mine.1, read.verse(theirs.verse).unwrap());
    }
    assert!(entries[1].1.contains("In the beginning"));

    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_chapter(lib.handle, c("KJVZip").as_ptr(), c("Gen").as_ptr(), 51, out)
    });
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_chapter(lib.handle, c("KJVZip").as_ptr(), c("Xyz").as_ptr(), 1, out)
    });
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_chapter(lib.handle, c("KJVZip").as_ptr(), c("Gen").as_ptr(), 0, out)
    });
    fails(EB_ERR_UNSUPPORTED, |out| unsafe {
        eb_library_chapter(lib.handle, c("DictZip").as_ptr(), c("Gen").as_ptr(), 1, out)
    });

    let mut lex = ebsword::LexModule::open(&fixtures(), &fixtures().join("mods.d/dictzip.conf")).unwrap();
    let rows = table(|out| unsafe { eb_library_keys(lib.handle, c("DictZip").as_ptr(), out) });
    assert_eq!(rows.columns, EB_KEY_COLUMNS as usize);
    let keys: Vec<String> = (0..rows.len()).map(|r| rows.string(r, EB_KEY_TEXT)).collect();
    assert_eq!(keys, lex.keys().unwrap());
    let first = keys[0].to_lowercase();
    let entry = ok(|out| unsafe { eb_library_entry(lib.handle, c("DictZip").as_ptr(), c(&first).as_ptr(), out) });
    let theirs = lex.entry(&first).unwrap().unwrap();
    assert_eq!(entry, json!({ "key": theirs.key, "text": theirs.text }));
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_entry(lib.handle, c("DictZip").as_ptr(), c("zzzz-none").as_ptr(), out)
    });
    fails(EB_ERR_UNSUPPORTED, |out| unsafe {
        eb_library_entry(lib.handle, c("KJVZip").as_ptr(), c("a").as_ptr(), out)
    });
}

/// A call whose result is encoded text, read back into the model; or its status and error JSON.
fn text_call(f: impl FnOnce(*mut EbBuffer) -> i32) -> Result<ebtext::ScriptureText, (i32, Value)> {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let code = f(&mut buffer);
    assert!(!buffer.data.is_null() && (buffer.data as usize).is_multiple_of(8), "an 8-byte aligned buffer");
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }.to_vec();
    unsafe { eb_buffer_free(&mut buffer) };
    if code != EB_OK {
        return Err((code, serde_json::from_slice(&bytes).expect("a failure is JSON")));
    }
    Ok(ebtext::encoded::decode(&bytes).expect("encoded text"))
}

fn text_of(f: impl FnOnce(*mut EbBuffer) -> i32) -> ebtext::ScriptureText {
    text_call(f).unwrap_or_else(|(code, json)| panic!("status {code}: {json}"))
}

#[test]
fn texts_for_the_reader() {
    use ebtext::{parse_chapter, ModuleFacts, PassageIdentity, Presentation, SourceType};
    let lib = library("text");
    let facts = ModuleFacts { source_type: SourceType::Osis, osis_q_to_tick: true };
    let mut direct = ebsword::VerseModule::open(&fixtures(), &fixtures().join("mods.d/kjvzip.conf")).unwrap();
    let read = direct.chapter("John", 3).unwrap();
    let raw: Vec<(u32, &str)> = read.entries.iter().map(|e| (e.verse as u32, read.verse(e.verse).unwrap())).collect();
    let parsed = parse_chapter(&raw, facts, false).unwrap();
    let identity =
        PassageIdentity { work: "KJVZip".into(), versification: "KJV".into(), book: "John".into(), chapter: Some(3) };

    // the defaults (headings, notes, red letter), then everything on
    let options = EB_OPTION_HEADINGS | EB_OPTION_FOOTNOTES | EB_OPTION_CROSS_REFERENCES | EB_OPTION_RED_LETTER;
    let all = options | EB_OPTION_STRONGS | EB_OPTION_MORPHOLOGY | EB_OPTION_VERSE_PER_LINE;
    for (bits, shown) in [
        (options, Presentation::default()),
        (all, Presentation { strongs: true, morphology: true, verse_per_line: true, ..Presentation::default() }),
        (0, Presentation { red_letter: false, ..Presentation::words_only() }),
    ] {
        let text = text_of(|out| unsafe {
            eb_library_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, bits, out)
        });
        let mut expected = parsed.present(&shown);
        expected.identity = Some(identity.clone());
        assert_eq!(text, expected);
    }
    let text =
        text_of(|out| unsafe { eb_library_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, 0, out) });
    assert!(text.text.contains("For God so loved the world"));
    assert!(text.verses.iter().any(|v| v.verse == 16));

    assert_eq!(
        text_call(|out| unsafe { eb_library_text(lib.handle, c("KJVZip").as_ptr(), c("Gen").as_ptr(), 51, 0, out) })
            .unwrap_err()
            .0,
        EB_ERR_NOT_FOUND
    );
    assert_eq!(
        text_call(|out| unsafe { eb_library_text(lib.handle, c("DictZip").as_ptr(), c("Gen").as_ptr(), 1, 0, out) })
            .unwrap_err()
            .0,
        EB_ERR_UNSUPPORTED
    );

    // a dictionary's entry, as the study pages show it (TEI: the default presentation, whatever the options)
    let mut lex = ebsword::LexModule::open(&fixtures(), &fixtures().join("mods.d/dictzip.conf")).unwrap();
    let key = lex.keys().unwrap()[0].clone();
    let raw = lex.entry(&key).unwrap().unwrap().text;
    let entry =
        text_of(|out| unsafe { eb_library_entry_text(lib.handle, c("DictZip").as_ptr(), c(&key).as_ptr(), 0, out) });
    assert_eq!(entry, ebtext::tei::parse(&raw, Some("DictZip")).present(&Presentation::default()));
    assert_eq!(entry.identity, None);
    assert_eq!(
        text_call(|out| unsafe {
            eb_library_entry_text(lib.handle, c("DictZip").as_ptr(), c("zzzz-none").as_ptr(), 0, out)
        })
        .unwrap_err()
        .0,
        EB_ERR_NOT_FOUND
    );

    // a verse's entries as a commentary's (any verse-keyed module will do), and a verse quoted on its own
    let sixteen = read.verse(16).unwrap();
    let commentary = text_of(|out| unsafe {
        eb_library_commentary_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, 16, 0, out)
    });
    let shown = Presentation { red_letter: false, ..Presentation::words_only() };
    let commentary_parse =
        ebtext::osis::parse_chapter(&[(0, sixteen)], Default::default(), ebtext::Profile::Commentary);
    assert_eq!(commentary, commentary_parse.present(&shown));
    let quoted = text_of(|out| unsafe {
        eb_library_verse_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, 16, 0, out)
    });
    let quoted_parse = ebtext::osis::parse_chapter(&[(0, sixteen)], Default::default(), ebtext::Profile::Chapter);
    assert_eq!(quoted, quoted_parse.present(&shown));
    assert!(quoted.text.starts_with("For God so loved"), "{}", quoted.text);
    assert_eq!(
        text_call(|out| unsafe {
            eb_library_verse_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, 99, 0, out)
        })
        .unwrap_err()
        .0,
        EB_ERR_NOT_FOUND
    );
}

#[test]
fn paratext_versifications() {
    let all = ok(|out| unsafe { eb_versification_paratext(null(), out) });
    let names: Vec<&str> = all.as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Original", "Septuagint", "Vulgate", "English", "Russian Protestant", "Russian Orthodox"]);
    let english = ok(|out| unsafe { eb_versification_paratext(c("eng").as_ptr(), out) });
    assert_eq!(english["name"], "English");
    assert_eq!(
        english["books"][0],
        json!({ "osis": "Gen", "name": "Genesis", "newTestament": false,
        "versesPerChapter": english["books"][0]["versesPerChapter"] })
    );
    assert_eq!(english["mappings"].as_array().unwrap().len(), 269);
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_versification_paratext(c("KJV").as_ptr(), out) });
}

#[test]
fn verse_texts_for_result_rows() {
    let lib = library("texts");
    let verses = verse_items(&table(|out| unsafe {
        eb_library_verse_texts(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, out)
    }));
    let sixteen = verses.iter().find(|v| v["verse"] == 16 && v["title"] == false).unwrap();
    assert!(sixteen["text"].as_str().unwrap().starts_with("For God so loved the world"), "{sixteen}");
    assert_eq!(sixteen["lastVerse"], Value::Null);
}

#[test]
fn locked_modules_and_their_keys() {
    let lib = library("locked");
    let gen1 = |name: &str| unsafe {
        let name = c(name);
        table_call(|out| eb_library_chapter(lib.handle, name.as_ptr(), c("Gen").as_ptr(), 1, out))
    };
    let status = |result: &Result<Rows, (i32, Value)>| result.as_ref().map_or_else(|(code, _)| *code, |_| EB_OK);
    let key = |key: Option<&str>| {
        let key = key.map(c);
        call(|out| unsafe {
            eb_library_set_cipher_key(
                lib.handle,
                c("KJVLocked").as_ptr(),
                key.as_ref().map_or(null(), |k| k.as_ptr()),
                out,
            )
        })
    };
    let opened = gen1("KJVLocked").unwrap();
    assert_eq!(opened, gen1("KJVZip").unwrap(), "the same text as the unlocked fixture");

    assert_eq!(key(None).0, EB_OK);
    let module = ok(|out| unsafe { eb_library_module(lib.handle, c("KJVLocked").as_ptr(), out) });
    assert_eq!(module["locked"], true);
    assert_eq!(status(&gen1("KJVLocked")), EB_ERR_LOCKED);
    assert_eq!(key(Some("Wrong-Key")).0, EB_OK);
    assert_eq!(status(&gen1("KJVLocked")), EB_ERR_WRONG_KEY);
    assert_eq!(key(Some("TestKey-123")).0, EB_OK);
    assert_eq!(gen1("KJVLocked").unwrap(), opened);

    assert_eq!(key(Some(" spaced")).0, EB_ERR_ARGUMENT);
    let plain = fails(EB_ERR_UNSUPPORTED, |out| unsafe {
        eb_library_set_cipher_key(lib.handle, c("KJVZip").as_ptr(), c("k").as_ptr(), out)
    });
    assert_eq!(plain["error"], "unsupported");
}

unsafe extern "C" fn count_progress(context: *mut c_void, done: u64, total: u64) {
    let seen = &mut *(context as *mut Vec<(u64, u64)>);
    seen.push((done, total));
}

unsafe extern "C" fn always_cancelled(_: *mut c_void) -> i32 {
    1
}

fn hits(lib: &Lib, name: &str, query: &str, range: i32, book: Option<&str>) -> Vec<String> {
    let book = book.map(c);
    let found = table(|out| unsafe {
        eb_library_search(
            lib.handle,
            c(name).as_ptr(),
            c(query).as_ptr(),
            range,
            book.as_ref().map_or(null(), |b| b.as_ptr()),
            out,
        )
    });
    assert_eq!(found.columns, EB_HIT_COLUMNS as usize);
    (0..found.len())
        .map(|r| {
            let title = if found.cell(r, EB_HIT_TITLE) != 0 { " title" } else { "" };
            let book = found.string(r, EB_HIT_BOOK);
            format!("{book} {}:{}{title}", found.cell(r, EB_HIT_CHAPTER), found.cell(r, EB_HIT_VERSE))
        })
        .collect()
}

#[test]
fn search_built_searched_and_stale() {
    let lib = library("search");
    let name = c("KJVZip");
    let has = || ok(|out| unsafe { eb_library_has_index(lib.handle, name.as_ptr(), out) });
    let size = || ok(|out| unsafe { eb_library_index_size(lib.handle, name.as_ptr(), out) });
    assert_eq!(has(), false);
    assert_eq!(size(), Value::Null);
    let none = fails(EB_ERR_NO_INDEX, |out| unsafe {
        eb_library_search(lib.handle, name.as_ptr(), c("God").as_ptr(), EB_RANGE_ALL, null(), out)
    });
    assert_eq!(none["error"], "noIndex");

    // cancelled: nothing kept
    let progress = EbProgress { context: null_mut(), report: None, cancelled: Some(always_cancelled) };
    fails(EB_ERR_CANCELLED, |out| unsafe { eb_library_build_index(lib.handle, name.as_ptr(), &progress, out) });
    assert_eq!(has(), false);

    let mut seen: Vec<(u64, u64)> = Vec::new();
    let progress =
        EbProgress { context: &mut seen as *mut _ as *mut c_void, report: Some(count_progress), cancelled: None };
    let built = ok(|out| unsafe { eb_library_build_index(lib.handle, name.as_ptr(), &progress, out) });
    assert!(built["entries"].as_u64().unwrap() > 50, "{built}");
    let chapters: u64 = ebversification::system(None).unwrap().books.iter().map(|b| b.chapters() as u64).sum();
    assert_eq!(seen.len() as u64, chapters);
    assert_eq!(seen.last(), Some(&(chapters, chapters)));
    assert_eq!(has(), true);
    assert!(size().as_u64().unwrap() > 1000, "{}", size());

    assert_eq!(hits(&lib, "KJVZip", "\"God so loved\"", EB_RANGE_ALL, None), ["John 3:16"]);
    // a phrase's words in another order are not it: John 3:16 has these words, not in this order
    assert_eq!(hits(&lib, "KJVZip", "\"loved so God\"", EB_RANGE_ALL, None), Vec::<String>::new());
    assert_eq!(hits(&lib, "KJVZip", "\"loved so God\" || Nicodemus", EB_RANGE_BOOK, Some("John")).len(), 3);
    assert_eq!(hits(&lib, "KJVZip", "lemma:G25", EB_RANGE_ALL, None), ["John 3:16", "John 3:19", "John 3:35"]);
    let beginning = hits(&lib, "KJVZip", "beginning", EB_RANGE_ALL, None);
    assert!(beginning.contains(&"Gen 1:1".to_string()), "{beginning:?}");
    assert!(hits(&lib, "KJVZip", "beginning", EB_RANGE_NEW_TESTAMENT, None).iter().all(|h| !h.starts_with("Gen")));
    assert!(hits(&lib, "KJVZip", "God", EB_RANGE_BOOK, Some("John")).iter().all(|h| h.starts_with("John")));
    fails(EB_ERR_ARGUMENT, |out| unsafe {
        eb_library_search(lib.handle, name.as_ptr(), c("God").as_ptr(), 7, null(), out)
    });

    let suggestions =
        ok(|out| unsafe { eb_library_suggestions(lib.handle, name.as_ptr(), c("lovedd").as_ptr(), 3, out) });
    assert_eq!(suggestions[0]["word"], "lovedd");
    assert!(suggestions[0]["candidates"].as_array().unwrap().contains(&json!("loved")), "{suggestions}");
    let mean =
        ok(|out| unsafe { eb_library_did_you_mean(lib.handle, name.as_ptr(), c("God so lovedd").as_ptr(), out) });
    assert_eq!(mean, "God || so || loved", "words side by side are any of them, written as ebsearch writes them");
    let fine = ok(|out| unsafe { eb_library_did_you_mean(lib.handle, name.as_ptr(), c("God").as_ptr(), out) });
    assert_eq!(fine, Value::Null);

    // installed again: the index is stale
    std::thread::sleep(std::time::Duration::from_millis(20));
    let source = temp("search-source");
    copy_tree(&fixtures().join("modules/texts/kjvzip"), &source.join("modules/texts/kjvzip"));
    fs::create_dir_all(source.join("mods.d")).unwrap();
    fs::copy(fixtures().join("mods.d/kjvzip.conf"), source.join("mods.d/kjvzip.conf")).unwrap();
    let installed =
        ok(|out| unsafe { eb_library_install_folder(lib.handle, c(&source.to_string_lossy()).as_ptr(), out) });
    assert_eq!(installed, json!([{ "name": "KJVZip", "installed": true }]));
    assert_eq!(has(), false);
    assert_eq!(size(), Value::Null, "a stale index is not counted");
    let _ = fs::remove_dir_all(&source);

    ok(|out| unsafe { eb_library_build_index(lib.handle, name.as_ptr(), null(), out) });
    ok(|out| unsafe { eb_library_delete_index(lib.handle, name.as_ptr(), out) });
    assert_eq!(has(), false);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_library_build_index(lib.handle, c("DictZip").as_ptr(), null(), out) });
}

#[test]
fn without_an_index_folder_each_index_is_beside_its_work() {
    let root = temp("no-index");
    copy_tree(&fixtures().join("mods.d"), &root.join("library/mods.d"));
    copy_tree(&fixtures().join("modules"), &root.join("library/modules"));
    let lib = open_library(root, false);
    let name = c("KJVZip");
    let has = || ok(|out| unsafe { eb_library_has_index(lib.handle, name.as_ptr(), out) });
    assert_eq!(has(), false);
    ok(|out| unsafe { eb_library_build_index(lib.handle, name.as_ptr(), null(), out) });
    let beside = lib.root.join("library/modules/texts/kjvzip/ebiblia-index");
    assert!(beside.join("KJVZip").is_dir(), "the index in the module's data folder");
    assert!(beside.join("KJVZip.stamp").is_file());
    assert_eq!(has(), true, "the index's own files are not part of what it was built from");
    assert_eq!(hits(&lib, "KJVZip", "beginning", EB_RANGE_ALL, None)[0], "Gen 1:1");
    assert!(ok(|out| unsafe { eb_library_index_size(lib.handle, name.as_ptr(), out) }).as_u64().unwrap() > 0);

    // a USFM Bible's, in its folder (the readers take only its book files)
    let zip = lib.root.join("sample_usfm.zip");
    zip_folder(&usfm_sample(), &zip);
    let upload = ok(|out| unsafe {
        eb_library_install_upload(
            lib.handle,
            c(&zip.to_string_lossy()).as_ptr(),
            c("sample_usfm.zip").as_ptr(),
            null(),
            out,
        )
    });
    let bible = upload["usfm"]["name"].as_str().unwrap().to_string();
    ok(|out| unsafe { eb_library_build_index(lib.handle, c(&bible).as_ptr(), null(), out) });
    assert!(lib.root.join("usfm").join(&bible).join("ebiblia-index").join(&bible).is_dir());
    assert_eq!(hits(&lib, &bible, "beginning", EB_RANGE_ALL, None), ["Gen 1:1"]);
    assert_eq!(ok(|out| unsafe { eb_library_usfm_bibles(lib.handle, out) }).as_array().unwrap().len(), 1);

    // removed with the module
    ok(|out| unsafe { eb_library_remove(lib.handle, name.as_ptr(), out) });
    assert!(!beside.exists(), "the index goes with the module");
}

fn zip_folder(folder: &Path, zip_path: &Path) {
    let mut zip = zip::ZipWriter::new(fs::File::create(zip_path).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        zip.start_file(path.file_name().unwrap().to_string_lossy(), options).unwrap();
        zip.write_all(&fs::read(&path).unwrap()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn usfm_bibles_uploaded_read_searched_and_removed() {
    let lib = library("usfm");
    let zip = lib.root.join("sample_usfm.zip");
    zip_folder(&usfm_sample(), &zip);
    let upload = ok(|out| unsafe {
        eb_library_install_upload(
            lib.handle,
            c(&zip.to_string_lossy()).as_ptr(),
            c("sample_usfm.zip").as_ptr(),
            null(),
            out,
        )
    });
    assert_eq!(upload["describedFrom"], "books", "{upload}");
    let name = upload["usfm"]["name"].as_str().unwrap().to_string();
    let bibles = ok(|out| unsafe { eb_library_usfm_bibles(lib.handle, out) });
    assert_eq!(bibles.as_array().unwrap().len(), 1);
    assert_eq!(bibles[0]["name"], name.as_str());

    let verses = verse_items(&table(|out| unsafe {
        eb_library_verse_texts(lib.handle, c(&name).as_ptr(), c("Gen").as_ptr(), 1, out)
    }));
    let first = verses.iter().find(|v| v["verse"] == 1).unwrap();
    assert!(first["text"].as_str().unwrap().contains("In the beginning God"), "{first}");
    let title = verse_items(&table(|out| unsafe {
        eb_library_verse_texts(lib.handle, c(&name).as_ptr(), c("Ps").as_ptr(), 3, out)
    }));
    assert_eq!(title[0]["title"], true, "a psalm's title is its own item: {title:?}");

    // its chapters as the reader shows them, and its books, versification and features
    let genesis = text_of(|out| unsafe {
        eb_library_text(lib.handle, c(&name).as_ptr(), c("Gen").as_ptr(), 1, EB_OPTION_HEADINGS, out)
    });
    assert!(genesis.text.contains("In the beginning God"), "{}", genesis.text);
    let identity = genesis.identity.clone().unwrap();
    assert_eq!((identity.work.as_str(), identity.book.as_str(), identity.chapter), (name.as_str(), "Gen", Some(1)));
    let bible = ok(|out| unsafe { eb_library_usfm_bible(lib.handle, c(&name).as_ptr(), out) });
    assert_eq!(bible["versification"]["name"], identity.versification.as_str(), "{bible}");
    assert_eq!(bible["versification"]["source"], "bestFit");
    let osis: Vec<&str> = bible["books"].as_array().unwrap().iter().map(|b| b["osis"].as_str().unwrap()).collect();
    assert_eq!(osis, ["Gen", "Ps", "Matt"]);
    assert_eq!(bible["versification"]["books"][0]["osis"], "Gen");
    assert_eq!(bible["features"]["strongs"], true, "{bible}");
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_library_usfm_bible(lib.handle, c("KJVZip").as_ptr(), out) });

    // opened, it is kept compact: each book gzipped, a summary beside them
    let mut files: Vec<String> = std::fs::read_dir(lib.root.join("usfm").join(&name))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| !f.starts_with("ebiblia-index"))
        .collect();
    files.sort();
    assert!(files.contains(&"ebiblia-books.txt".to_string()), "{files:?}");
    assert!(files.iter().filter(|f| f.contains("sample.")).all(|f| f.ends_with(".gz")), "{files:?}");

    ok(|out| unsafe { eb_library_build_index(lib.handle, c(&name).as_ptr(), null(), out) });
    assert_eq!(hits(&lib, &name, "beginning", EB_RANGE_ALL, None), ["Gen 1:1"]);
    assert_eq!(hits(&lib, &name, "David", EB_RANGE_ALL, None), ["Ps 3:1 title"]);
    assert_eq!(hits(&lib, &name, "lemma:H430", EB_RANGE_ALL, None), ["Gen 1:1"]);
    assert_eq!(hits(&lib, &name, "\"in the beginning\"", EB_RANGE_ALL, None), ["Gen 1:1"]);
    assert_eq!(hits(&lib, &name, "\"beginning the in\"", EB_RANGE_ALL, None), Vec::<String>::new());

    ok(|out| unsafe { eb_library_remove(lib.handle, c(&name).as_ptr(), out) });
    assert_eq!(ok(|out| unsafe { eb_library_usfm_bibles(lib.handle, out) }), json!([]));
    assert!(!lib.root.join("indexes/usfm").join(&name).exists(), "its index removed with it");
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_library_remove(lib.handle, c(&name).as_ptr(), out) });
}

#[test]
fn versifications_names_and_references() {
    let systems = ok(|out| unsafe { eb_versification_systems(out) });
    assert!(systems.as_array().unwrap().contains(&json!("NRSV")));
    let books = ok(|out| unsafe { eb_versification_books(null(), c("de").as_ptr(), out) });
    assert_eq!(books["system"], "KJV");
    assert_eq!(books["books"][0]["osis"], "Gen");
    assert_eq!(books["books"][0]["name"], "1. Mose");
    assert_eq!(books["books"][0]["englishName"], "Genesis");
    assert_eq!(books["books"][0]["versesPerChapter"].as_array().unwrap().len(), 50);
    let english = ok(|out| unsafe { eb_versification_books(c("NoSuchSystem").as_ptr(), null(), out) });
    assert_eq!(english["system"], "KJV");
    let third_john = english["books"].as_array().unwrap().iter().find(|b| b["osis"] == "3John").unwrap().clone();
    assert_eq!((third_john["name"].as_str(), third_john["displayName"].as_str()), (Some("III John"), Some("3 John")));

    let verses = ok(|out| unsafe { eb_verses(c("Jn 3:16-17").as_ptr(), null(), null(), out) });
    assert_eq!(
        verses,
        json!([
            { "book": "John", "chapter": 3, "verse": 16, "osis": "John.3.16", "text": "John 3:16", "displayText": "John 3:16" },
            { "book": "John", "chapter": 3, "verse": 17, "osis": "John.3.17", "text": "John 3:17", "displayText": "John 3:17" },
        ])
    );
    let third = ok(|out| unsafe { eb_verses(c("3 Jn 2").as_ptr(), c("KJV").as_ptr(), null(), out) });
    assert_eq!(
        (third[0]["text"].as_str(), third[0]["displayText"].as_str()),
        (Some("III John 1:2"), Some("3 John 1:2"))
    );

    let chosen = ok(|out| unsafe { eb_locale_choose(c(r#"["fr-CA", "en"]"#).as_ptr(), out) });
    assert_eq!(chosen["name"], "fr");
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_locale_choose(c("fr").as_ptr(), out) });
    let locales = ok(|out| unsafe { eb_locales(out) });
    assert_eq!(locales[0]["name"], "en");

    let name = |n: &str, l: Option<&str>| {
        let l = l.map(c);
        ok(|out| unsafe { eb_english_book_name(c(n).as_ptr(), l.as_ref().map_or(null(), |l| l.as_ptr()), out) })
    };
    assert_eq!(name("1. Mose", Some("de")), "Genesis");
    assert_eq!(name("Genesis", None), "Genesis");
    assert_eq!(name("Nothing", Some("de")), Value::Null);
}

// ---- Downloads, through a fetcher of the host's kind

/// The host's side: a web of URLs and their bodies, what was asked, and whether it was let go.
struct Web {
    files: HashMap<String, Vec<u8>>,
    asked: Mutex<Vec<String>>,
    released: AtomicBool,
}

unsafe extern "C" fn web_fetch(context: *mut c_void, url: *const c_char, call: *mut EbFetchCall) -> i32 {
    let web = &*(context as *const Web);
    let url = CStr::from_ptr(url).to_str().unwrap().to_string();
    web.asked.lock().unwrap().push(url.clone());
    if eb_fetch_cancelled(call) != 0 {
        return EB_FETCH_CANCELLED;
    }
    let Some(body) = web.files.get(&url) else {
        if url.contains("offline") {
            eb_fetch_fail(call, c("no network").as_ptr());
            return EB_FETCH_FAILED;
        }
        return 404;
    };
    // in two pieces, as a download arrives
    let half = body.len() / 2;
    for (start, end) in [(0, half), (half, body.len())] {
        if eb_fetch_append(call, body[start..end].as_ptr(), end - start) != EB_OK {
            return EB_FETCH_CANCELLED;
        }
        eb_fetch_progress(call, end as u64, body.len() as i64);
    }
    EB_FETCH_OK
}

unsafe extern "C" fn web_size(context: *mut c_void, url: *const c_char) -> i64 {
    let web = &*(context as *const Web);
    web.files.get(CStr::from_ptr(url).to_str().unwrap()).map_or(-1, |b| b.len() as i64)
}

unsafe extern "C" fn web_release(context: *mut c_void) {
    (*(context as *const Web)).released.store(true, Ordering::SeqCst);
}

const CATALOGUE: &str = "languageCode,translationId,languageName,languageNameInEnglish,title,description,Redistributable,Copyright,UpdateDate,OTbooks,NTbooks,DCbooks,textDirection,downloadable,shortTitle\n\
    eng,eng-sample,English,English,Sample Bible,The sample,True,public domain,2026-12-02,2,1,0,ltr,True,SAMPLE\n";

/// The repository `https://example.org/sword/`: the fixtures' confs as `mods.d.tar.gz` and `packages/KJVZip.zip`;
/// and eBible's catalogue and one Bible at `https://example.org/Scriptures/`.
fn web(root: &Path) -> Web {
    let mut files = HashMap::new();
    let gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
    let mut tar = tar::Builder::new(gz);
    for entry in fs::read_dir(fixtures().join("mods.d")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "conf") {
            tar.append_path_with_name(&p, Path::new("mods.d").join(p.file_name().unwrap())).unwrap();
        }
    }
    files.insert("https://example.org/sword/mods.d.tar.gz".to_string(), tar.into_inner().unwrap().finish().unwrap());

    let package = root.join("KJVZip.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mods.d/kjvzip.conf", options).unwrap();
    zip.write_all(&fs::read(fixtures().join("mods.d/kjvzip.conf")).unwrap()).unwrap();
    for entry in fs::read_dir(fixtures().join("modules/texts/kjvzip")).unwrap() {
        let p = entry.unwrap().path();
        zip.start_file(format!("modules/texts/kjvzip/{}", p.file_name().unwrap().to_string_lossy()), options).unwrap();
        zip.write_all(&fs::read(&p).unwrap()).unwrap();
    }
    zip.finish().unwrap();
    files.insert("https://example.org/sword/packages/KJVZip.zip".to_string(), fs::read(&package).unwrap());

    files.insert("https://example.org/Scriptures/translations.csv".to_string(), CATALOGUE.as_bytes().to_vec());
    let bible = root.join("eng-sample_usfm.zip");
    zip_folder(&usfm_sample(), &bible);
    files.insert("https://example.org/Scriptures/eng-sample_usfm.zip".to_string(), fs::read(&bible).unwrap());
    Web { files, asked: Mutex::new(Vec::new()), released: AtomicBool::new(false) }
}

fn installer(folder: &Path, web: &Web) -> *mut EbInstaller {
    let fetcher = EbFetcher {
        context: web as *const Web as *mut c_void,
        fetch: Some(web_fetch),
        size: Some(web_size),
        release: Some(web_release),
    };
    let mut handle = null_mut();
    ok(|out| unsafe { eb_installer_open(c(&folder.to_string_lossy()).as_ptr(), &fetcher, &mut handle, out) });
    handle
}

#[test]
fn sources_refreshed_offered_and_installed_through_the_hosts_fetch() {
    let root = temp("installer");
    fs::create_dir_all(root.join("library/mods.d")).unwrap();
    let lib = open_library(root.clone(), true);
    let web = web(&root);
    let inst = installer(&root.join("installer"), &web);

    let sources = ok(|out| unsafe { eb_installer_sources(inst, out) });
    let defaults = ebfetch::default_sources();
    assert_eq!(sources.as_array().unwrap().len(), defaults.len());
    assert_eq!(sources[0]["caption"], defaults[0].caption.as_str());
    let test = c(r#"{"caption": "Test", "protocol": "HTTPS", "host": "example.org", "directory": "/sword/"}"#);
    assert_eq!(ok(|out| unsafe { eb_installer_add_source(inst, test.as_ptr(), out) }), true);
    assert_eq!(ok(|out| unsafe { eb_installer_add_source(inst, test.as_ptr(), out) }), false);
    let caption = c("Test");
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_installer_offered(inst, caption.as_ptr(), lib.handle, out) });

    let mut seen: Vec<(u64, u64)> = Vec::new();
    let progress =
        EbProgress { context: &mut seen as *mut _ as *mut c_void, report: Some(count_progress), cancelled: None };
    ok(|out| unsafe { eb_installer_refresh(inst, caption.as_ptr(), &progress, out) });
    let size = web.files["https://example.org/sword/mods.d.tar.gz"].len() as u64;
    assert_eq!(seen.last(), Some(&(size, size)));

    let offered = ok(|out| unsafe { eb_installer_offered(inst, caption.as_ptr(), lib.handle, out) });
    let kjv = offered.as_array().unwrap().iter().find(|m| m["name"] == "KJVZip").unwrap().clone();
    assert_eq!(kjv["status"], "new");
    let module = ok(|out| unsafe { eb_installer_offered_module(inst, caption.as_ptr(), c("KJVZip").as_ptr(), out) });
    assert_eq!(module["kind"], "bible");
    let description = ok(|out| unsafe {
        eb_installer_offered_config_entry(inst, caption.as_ptr(), c("KJVZip").as_ptr(), c("CompressType").as_ptr(), out)
    });
    assert_eq!(description, "ZIP");
    let about =
        ok(|out| unsafe { eb_installer_offered_about(inst, caption.as_ptr(), c("KJVZip").as_ptr(), null(), out) });
    assert_eq!(about[0]["text"], "KJVZip");

    let installed = ok(|out| unsafe {
        eb_installer_install(inst, caption.as_ptr(), c("KJVZip").as_ptr(), lib.handle, null(), out)
    });
    assert_eq!(installed, json!([{ "name": "KJVZip", "installed": true }]));
    let chapter =
        table(|out| unsafe { eb_library_chapter(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, out) });
    let sixteen = chapter_entries(&chapter).into_iter().find(|e| e.0 == 16).unwrap();
    assert!(sixteen.1.contains(">loved</w>"), "{sixteen:?}");
    let offered = ok(|out| unsafe { eb_installer_offered(inst, caption.as_ptr(), lib.handle, out) });
    assert_eq!(offered.as_array().unwrap().iter().find(|m| m["name"] == "KJVZip").unwrap()["status"], "same");
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_installer_install(inst, caption.as_ptr(), c("Nope").as_ptr(), lib.handle, null(), out)
    });

    // the failures
    let missing = c(r#"{"caption": "Missing", "protocol": "HTTPS", "host": "example.org", "directory": "/none/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, missing.as_ptr(), out) });
    let status = fails(EB_ERR_FETCH, |out| unsafe { eb_installer_refresh(inst, c("Missing").as_ptr(), null(), out) });
    assert_eq!((status["httpStatus"].clone(), status["swordCode"].clone()), (json!(404), json!(-5)));
    let offline = c(r#"{"caption": "Offline", "protocol": "HTTPS", "host": "offline.example.org", "directory": "/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, offline.as_ptr(), out) });
    let failed = fails(EB_ERR_FETCH, |out| unsafe { eb_installer_refresh(inst, c("Offline").as_ptr(), null(), out) });
    assert_eq!((failed["message"].as_str(), failed["swordCode"].as_i64()), (Some("no network"), Some(-10)));
    let cancel = EbProgress { context: null_mut(), report: None, cancelled: Some(always_cancelled) };
    fails(EB_ERR_CANCELLED, |out| unsafe { eb_installer_refresh(inst, caption.as_ptr(), &cancel, out) });
    let ftp = c(r#"{"caption": "Old", "protocol": "FTP", "host": "ftp.example.org", "directory": "/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, ftp.as_ptr(), out) });
    let sources = ok(|out| unsafe { eb_installer_sources(inst, out) });
    assert_eq!(sources.as_array().unwrap().iter().find(|s| s["caption"] == "Old").unwrap()["usable"], false);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_installer_refresh(inst, c("Old").as_ptr(), null(), out) });
    assert_eq!(ok(|out| unsafe { eb_installer_remove_source(inst, c("Old").as_ptr(), out) }), true);
    assert_eq!(ok(|out| unsafe { eb_installer_remove_source(inst, c("Old").as_ptr(), out) }), false);

    ok(|out| unsafe { eb_installer_reset_sources(inst, out) });
    assert_eq!(ok(|out| unsafe { eb_installer_sources(inst, out) }).as_array().unwrap().len(), defaults.len());

    assert!(!web.released.load(Ordering::SeqCst));
    unsafe { eb_installer_close(inst) };
    assert!(web.released.load(Ordering::SeqCst), "the fetcher let go when the installer closed");
}

#[test]
fn usfm_catalogue_and_bible_through_the_hosts_fetch() {
    let root = temp("usfm-fetch");
    fs::create_dir_all(root.join("library/mods.d")).unwrap();
    let lib = open_library(root.clone(), true);
    let web = web(&root);
    let inst = installer(&root.join("installer"), &web);

    let defaults = ok(|out| unsafe { eb_usfm_repositories(null(), out) });
    assert_eq!(defaults[0]["id"], "ebible-usfm");
    let mine = json!({ "version": 1, "repositories": [{
        "id": "test", "caption": "Test", "format": "usfm",
        "catalogue": "https://example.org/Scriptures/translations.csv",
        "download": "https://example.org/Scriptures/{id}_usfm.zip" }] });
    let repositories = ok(|out| unsafe { eb_usfm_repositories(c(&mine.to_string()).as_ptr(), out) });
    let repository = c(&repositories[0].to_string());

    let catalogue = ok(|out| unsafe { eb_installer_usfm_catalogue(inst, repository.as_ptr(), 0, null(), out) });
    assert_eq!(catalogue.as_array().unwrap().len(), 1);
    assert_eq!(catalogue[0]["id"], "eng-sample");
    let size = ok(|out| unsafe { eb_installer_usfm_size(inst, repository.as_ptr(), c("eng-sample").as_ptr(), out) });
    assert_eq!(size, web.files["https://example.org/Scriptures/eng-sample_usfm.zip"].len());

    let record = c(&catalogue[0].to_string());
    let bible = ok(|out| unsafe {
        eb_installer_install_usfm(inst, repository.as_ptr(), record.as_ptr(), lib.handle, null(), out)
    });
    assert_eq!((bible["name"].as_str(), bible["title"].as_str()), (Some("eng-sample"), Some("Sample Bible")));
    assert_eq!(bible["record"]["repositoryID"], "test");
    let bibles = ok(|out| unsafe { eb_library_usfm_bibles(lib.handle, out) });
    assert_eq!(bibles[0]["name"], "eng-sample");

    let none = c(&json!({ "id": "eng-none", "languageCode": "eng", "languageName": "English",
        "languageNameInEnglish": "English", "title": "None", "shortTitle": "N", "description": "", "copyright": "",
        "redistributable": true, "updateDate": "", "oldTestamentBooks": 0, "newTestamentBooks": 0,
        "deuterocanonBooks": 0, "rightToLeft": false })
    .to_string());
    let missing = fails(EB_ERR_FETCH, |out| unsafe {
        eb_installer_install_usfm(inst, repository.as_ptr(), none.as_ptr(), lib.handle, null(), out)
    });
    assert_eq!(missing["httpStatus"], 404);
    unsafe { eb_installer_close(inst) };
}

#[test]
fn bad_arguments_and_buffers() {
    // no buffer: nothing to fill
    assert_eq!(unsafe { eb_library_modules(null(), null_mut()) }, EB_ERR_ARGUMENT);
    let none = fails(EB_ERR_ARGUMENT, |out| unsafe { eb_library_modules(null(), out) });
    assert_eq!(none["error"], "argument");
    let lib = library("arguments");
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_library_module(lib.handle, null(), out) });
    let latin1 = [0xE9u8, 0];
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_library_module(lib.handle, latin1.as_ptr() as *const c_char, out) });
    // a folder without mods.d is an empty library, as in SWORD
    let mut handle = null_mut();
    let opened = ok(|out| unsafe { eb_library_open(c("/no/such/folder").as_ptr(), null(), null(), &mut handle, out) });
    assert_eq!(opened, json!({ "modules": 0 }));
    unsafe { eb_library_close(handle) };
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_library_open(null(), null(), null(), &mut handle, out) });
    assert!(handle.is_null());
    // an empty buffer is freed as it is
    let mut empty = EbBuffer { data: null_mut(), len: 0 };
    unsafe { eb_buffer_free(&mut empty) };
    unsafe { eb_buffer_free(null_mut()) };
    let version = unsafe { CStr::from_ptr(eb_version()) }.to_str().unwrap();
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
}

#[test]
fn many_threads_read_at_once() {
    let lib = library("threads");
    struct Shared(*mut EbLibrary);
    unsafe impl Sync for Shared {}
    let shared = Shared(lib.handle);
    std::thread::scope(|scope| {
        for t in 0..8 {
            let shared = &shared;
            scope.spawn(move || {
                for i in 0..20 {
                    let (name, book) = if (t + i) % 2 == 0 { ("KJVZip", "John") } else { ("KJVXz", "Gen") };
                    let chapter = table(|out| unsafe {
                        eb_library_chapter(
                            shared.0,
                            c(name).as_ptr(),
                            c(book).as_ptr(),
                            if book == "John" { 3 } else { 1 },
                            out,
                        )
                    });
                    assert!(chapter.len() > 10);
                }
            });
        }
    });
}
