// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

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
    let rows = table(|out| unsafe { eb_library_keys(lib.handle, c("DictZip").as_ptr(), null(), out) });
    assert_eq!(rows.columns, EB_KEY_COLUMNS as usize);
    let keys: Vec<String> = (0..rows.len()).map(|r| rows.string(r, EB_KEY_TEXT)).collect();
    let own: Vec<String> = lex.keys().unwrap();
    let own: Vec<&str> = own.iter().map(|key| if key == "LOVE" { "Love" } else { key }).collect();
    assert_eq!(keys, own, "words as words, codes as they are");
    let matching = |text: &str| {
        let rows = table(|out| unsafe { eb_library_keys(lib.handle, c("DictZip").as_ptr(), c(text).as_ptr(), out) });
        (0..rows.len()).map(|r| rows.string(r, EB_KEY_TEXT)).collect::<Vec<_>>()
    };
    assert_eq!(matching(" lÓv"), ["Love"], "case and accents aside");
    assert_eq!(matching("g000"), keys[1..10]);
    assert_eq!(matching("zz"), [""; 0]);
    assert_eq!(matching("").len(), keys.len());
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

/// A call's result as bytes, the buffer freed; or its status and error JSON.
fn bytes_call(f: impl FnOnce(*mut EbBuffer) -> i32) -> Result<Vec<u8>, (i32, Value)> {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let code = f(&mut buffer);
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }.to_vec();
    unsafe { eb_buffer_free(&mut buffer) };
    if code != EB_OK {
        return Err((code, serde_json::from_slice(&bytes).expect("a failure is JSON")));
    }
    Ok(bytes)
}

fn bytes_of(f: impl FnOnce(*mut EbBuffer) -> i32) -> Vec<u8> {
    bytes_call(f).unwrap_or_else(|(code, json)| panic!("status {code}: {json}"))
}

/// The text's rules, called over a text's bytes, give what ebtext's rules give: a chapter as the reader gets it with
/// everything shown, and a provider's text from JSON (a word's lexical data, a note, a link, a bridge).
#[test]
fn the_texts_rules_over_its_bytes() {
    use ebtext::{DetailContent, DetailSection, Highlight, HighlightStyle, HighlightTarget, ParagraphRole, StyleSheet};
    let lib = library("rules");
    let all = EB_OPTION_HEADINGS
        | EB_OPTION_FOOTNOTES
        | EB_OPTION_CROSS_REFERENCES
        | EB_OPTION_RED_LETTER
        | EB_OPTION_STRONGS
        | EB_OPTION_MORPHOLOGY;
    let chapter =
        bytes_of(|out| unsafe { eb_library_text(lib.handle, c("KJVZip").as_ptr(), c("John").as_ptr(), 3, all, out) });
    let example = fs::read_to_string(usfm_sample().join("../provider_example.json")).unwrap();
    let provided = bytes_of(|out| unsafe { eb_text_from_json(c(&example).as_ptr(), out) });
    assert_eq!(ebtext::encoded::decode(&provided).unwrap(), ebtext::ScriptureText::from_json(&example).unwrap());

    let identity = |i: &ebtext::PassageIdentity| json!({"work": i.work, "versification": i.versification, "book": i.book, "chapter": i.chapter});
    let mut kinds = std::collections::BTreeSet::new();
    for bytes in [&chapter, &provided] {
        let text = ebtext::encoded::decode(bytes).unwrap();
        let (p, n) = (bytes.as_ptr(), bytes.len());

        // a tap at every offset, and past the end
        for offset in 0..=text.utf16_length() as u32 {
            let got = ok(|out| unsafe { eb_text_tap(p, n, offset, out) });
            let Some(target) = text.tap_target(offset as usize) else {
                assert_eq!(got, Value::Null, "offset {offset}");
                continue;
            };
            let context = &target.context;
            let expected = json!({
                "kind": target.kind, "key": target.key, "attributes": target.attributes,
                "context": {"offset": offset, "verse": context.verse, "wordIndex": context.word_index,
                            "passage": context.passage.as_ref().map(identity)},
                "strongs": target.strongs.as_ref().map(ebtext::json::strongs),
                "morphology": target.morphology.as_ref().map(ebtext::json::morph),
                "lexicalData": target.lexical_data.as_ref().map(ebtext::json::lexical),
            });
            assert_eq!(got, expected, "offset {offset}");
            kinds.insert(target.kind);
        }

        // copied: every verse, one not there, and ranges clipped to the text
        let copied = |c: &ebtext::CopiedText| {
            json!({"text": c.text, "verses": c.verses.as_ref().map(|v| json!({"first": v.start(), "last": v.end()})),
                   "takesInVerseNumber": c.takes_in_verse_number})
        };
        for verse in text.verses.iter().map(|v| v.verse).chain([999]) {
            let expected = text.copied_verse(verse).as_ref().map_or(Value::Null, copied);
            assert_eq!(ok(|out| unsafe { eb_text_copied_verse(p, n, verse, out) }), expected, "verse {verse}");
        }
        let length = text.utf16_length() as i64;
        for (start, count) in [(0, length), (-5, 20), (3, 10), (length - 4, 100), (length, 5), (2, 0)] {
            assert_eq!(
                ok(|out| unsafe { eb_text_copied(p, n, start, count, out) }),
                copied(&text.copied_range(start, count)),
                "{start}, {count}"
            );
        }

        // highlights: a verse, a range, a verse not there and a range past the end
        let given = json!([
            {"verse": text.verses[0].verse, "style": {"name": "bookmark", "colour": "#FF0000"}},
            {"start": 2, "length": 5, "style": {"name": "search"}},
            {"verse": 999, "style": {"name": "bookmark"}},
            {"start": length, "length": 5, "style": {"name": "search", "colour": null}},
        ]);
        let resolved = text.resolve(&[
            Highlight {
                target: HighlightTarget::Verse(text.verses[0].verse),
                style: HighlightStyle::bookmark(Some("#FF0000")),
            },
            Highlight { target: HighlightTarget::Range { start: 2, length: 5 }, style: HighlightStyle::search() },
            Highlight { target: HighlightTarget::Verse(999), style: HighlightStyle::bookmark(None) },
            Highlight { target: HighlightTarget::Range { start: length, length: 5 }, style: HighlightStyle::search() },
        ]);
        let expected: Vec<Value> = resolved
            .iter()
            .map(|r| json!({"start": r.start, "length": r.length, "style": {"name": r.style.name, "colour": r.style.colour}}))
            .collect();
        assert_eq!(resolved.len(), 2);
        assert_eq!(ok(|out| unsafe { eb_text_highlights(p, n, c(&given.to_string()).as_ptr(), out) }), json!(expected));
        for bad in [
            r#"{"verse": 1}"#,
            r#"[{"style": {"name": "search"}}]"#,
            r#"[{"verse": 1, "start": 0, "length": 1, "style": {"name": "x"}}]"#,
        ] {
            fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_highlights(p, n, c(bad).as_ptr(), out) });
        }

        // the blocks with the classic sheet, given or not, and with a sheet changed
        let classic = ok(|out| unsafe { eb_style_sheet_classic(out) });
        assert_eq!(StyleSheet::from_json(&classic.to_string()).unwrap(), StyleSheet::classic());
        // (start, length, role, space before, space after), as resolve_blocks gives them and as the table does
        let blocks = |sheet: &StyleSheet| -> Vec<(u32, u32, String, f64, f64)> {
            sheet
                .resolve_blocks(&text)
                .iter()
                .map(|b| (b.start as u32, b.length as u32, b.role.name().to_string(), b.space_before, b.space_after))
                .collect()
        };
        let rows = |rows: Rows| -> Vec<(u32, u32, String, f64, f64)> {
            assert_eq!(rows.columns, EB_BLOCK_COLUMNS as usize);
            let double = |r: usize, column: u32| {
                f64::from_bits(rows.cell(r, column) as u64 | ((rows.cell(r, column + 1) as u64) << 32))
            };
            (0..rows.len())
                .map(|r| {
                    (
                        rows.cell(r, EB_BLOCK_START),
                        rows.cell(r, EB_BLOCK_LENGTH),
                        rows.string(r, EB_BLOCK_ROLE),
                        double(r, EB_BLOCK_SPACE_BEFORE),
                        double(r, EB_BLOCK_SPACE_AFTER),
                    )
                })
                .collect()
        };
        let expected = blocks(&StyleSheet::classic());
        assert!(!expected.is_empty());
        assert!(expected.iter().any(|b| b.3 != 0.0 && b.3.fract() != 0.0), "a space that is not a whole number");
        assert_eq!(rows(table(|out| unsafe { eb_text_blocks(p, n, null(), out) })), expected);
        assert_eq!(rows(table(|out| unsafe { eb_text_blocks(p, n, c(&classic.to_string()).as_ptr(), out) })), expected);
        let mut changed = StyleSheet::classic();
        changed.blocks.clear();
        assert_eq!(
            rows(table(|out| unsafe { eb_text_blocks(p, n, c(&changed.to_json()).as_ptr(), out) })),
            blocks(&changed)
        );
        fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_blocks(p, n, c("{}").as_ptr(), out) });
        fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_blocks(b"not encoded text".as_ptr(), 16, null(), out) });

        // the problems, the JSON, a heading put above
        assert_eq!(ok(|out| unsafe { eb_text_problems(p, n, out) }), json!(text.validation_problems()));
        let json = bytes_of(|out| unsafe { eb_text_json(p, n, out) });
        assert_eq!(String::from_utf8(json).unwrap(), text.to_json());
        let headed =
            bytes_of(|out| unsafe { eb_text_prepending_heading(p, n, c(" Above ").as_ptr(), c("s1").as_ptr(), out) });
        assert_eq!(ebtext::encoded::decode(&headed).unwrap(), text.prepending_heading("Above", ParagraphRole::S1));
        fails(EB_ERR_ARGUMENT, |out| unsafe {
            eb_text_prepending_heading(p, n, c("Above").as_ptr(), c("no-such-role").as_ptr(), out)
        });
    }

    let wanted = ["footnote", "link", "morph", "strongs", "verse", "word"];
    assert!(wanted.iter().all(|k| kinds.contains(*k)), "{kinds:?}");

    // a text that breaks the rules says so
    let broken = r#"{"text": "ab", "spans": [{"start": 1, "length": 5, "kind": "bold"}]}"#;
    let broken = bytes_of(|out| unsafe { eb_text_from_json(c(broken).as_ptr(), out) });
    let problems = ok(|out| unsafe { eb_text_problems(broken.as_ptr(), broken.len(), out) });
    assert!(!problems.as_array().unwrap().is_empty(), "{problems}");

    // a detail pane's sections, one untitled, as one text; and none
    let (one, two) = (ebtext::encoded::decode(&chapter).unwrap(), ebtext::encoded::decode(&provided).unwrap());
    let titles = [c("John 3"), c("")];
    let title_ptrs = [titles[0].as_ptr(), null()];
    let texts = [chapter.as_ptr(), provided.as_ptr()];
    let lengths = [chapter.len(), provided.len()];
    let combined =
        bytes_of(|out| unsafe { eb_text_combined(title_ptrs.as_ptr(), texts.as_ptr(), lengths.as_ptr(), 2, out) });
    let expected = DetailContent {
        title: String::new(),
        sections: vec![
            DetailSection { title: Some("John 3".into()), text: one },
            DetailSection { title: None, text: two },
        ],
    };
    assert_eq!(ebtext::encoded::decode(&combined).unwrap(), expected.combined());
    let empty = bytes_of(|out| unsafe { eb_text_combined(null(), null(), null(), 0, out) });
    assert_eq!(ebtext::encoded::decode(&empty).unwrap(), ebtext::ScriptureText::default());
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_combined(null(), null(), null(), 1, out) });

    // bytes that are not a text, none, and JSON that is not a text
    let junk = b"not encoded text";
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_tap(junk.as_ptr(), junk.len(), 0, out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_problems(null(), 0, out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_json(chapter.as_ptr(), 20, out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_from_json(c("[1, 2]").as_ptr(), out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_text_from_json(null(), out) });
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

/// `eb_library_passage` with no limit: each verse as (its reference, its words).
fn passage(lib: &Lib, name: &str, reference: &str, from: Option<&str>) -> Vec<(String, String)> {
    let from = from.map(c);
    let found = ok(|out| unsafe {
        let from = from.as_ref().map_or(null(), |f| f.as_ptr());
        eb_library_passage(lib.handle, c(name).as_ptr(), c(reference).as_ptr(), from, 0, null(), out)
    });
    let text = |v: &Value| v.as_str().unwrap().to_string();
    found.as_array().unwrap().iter().map(|v| (text(&v["verse"]["text"]), text(&v["text"]))).collect()
}

#[test]
fn a_passages_verses_and_their_words() {
    let lib = library("passage");
    let references = |reference: &str, from: Option<&str>| -> Vec<String> {
        passage(&lib, "KJVZip", reference, from).into_iter().map(|(r, _)| r).collect()
    };
    let sixteen = passage(&lib, "KJVZip", "John.3.16", None);
    assert_eq!(sixteen.len(), 1);
    assert!(sixteen[0].1.starts_with("For God so loved the world"), "{sixteen:?}");
    // read as a whole, not cut at its spaces
    assert_eq!(references("Jn 3:16-17, 19.", None), ["John 3:16", "John 3:17", "John 3:19"]);
    assert_eq!(references("John.3.16 John.3.17", None), ["John 3:16", "John 3:17"]);
    // numbers before a book are where the reference is written
    assert_eq!(references("3:16; Jn 3:17", None), ["John 3:17"]);
    assert_eq!(references("3:16; Jn 3:17", Some("John 1:5")), ["John 3:16", "John 3:17"]);
    assert_eq!(references("16, 17", Some("John 3")), ["John 3:16", "John 3:17"]);
    assert!(references("Nothing at all", None).is_empty());
    let first = ok(|out| unsafe {
        eb_library_passage(lib.handle, c("KJVZip").as_ptr(), c("John 3").as_ptr(), null(), 2, c("de").as_ptr(), out)
    });
    assert_eq!(first.as_array().unwrap().len(), 2);
    assert_eq!(first[1]["verse"]["osis"], "John.3.2");
    assert_eq!(first[1]["verse"]["text"], "Johannes 3:2");
    assert_eq!(first[1]["verse"]["englishText"], "John 3:2");
    assert_eq!(first[1]["lastVerse"], Value::Null);
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_passage(lib.handle, c("Nope").as_ptr(), c("John 3").as_ptr(), null(), 0, null(), out)
    });
    fails(EB_ERR_UNSUPPORTED, |out| unsafe {
        eb_library_passage(lib.handle, c("DictZip").as_ptr(), c("John 3").as_ptr(), null(), 0, null(), out)
    });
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

/// A search's table, what is typed taken as `how` says.
fn searched(
    lib: &Lib,
    name: &str,
    typed: &str,
    how: u32,
    range: i32,
    book: Option<&str>,
    locale: Option<&str>,
) -> Rows {
    let (book, locale) = (book.map(c), locale.map(c));
    let ptr = |s: &Option<CString>| s.as_ref().map_or(null(), |s| s.as_ptr());
    let found = table(|out| unsafe {
        let (name, typed) = (c(name), c(typed));
        eb_library_search(lib.handle, name.as_ptr(), typed.as_ptr(), how, range, ptr(&book), ptr(&locale), out)
    });
    assert_eq!(found.columns, EB_HIT_COLUMNS as usize);
    found
}

fn hits(lib: &Lib, name: &str, typed: &str, range: i32, book: Option<&str>) -> Vec<String> {
    let found = searched(lib, name, typed, 0, range, book, None);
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
        eb_library_search(lib.handle, name.as_ptr(), c("God").as_ptr(), 0, EB_RANGE_ALL, null(), null(), out)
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
    // the book is a reference's, in the locale, in English, in another language or as typed
    for (book, locale) in
        [("John 3", None), ("Johannes", Some("de")), ("John", Some("de")), ("Johannes 3", None), ("Jn 3", None)]
    {
        let found = searched(&lib, "KJVZip", "Nicodemus", 0, EB_RANGE_BOOK, Some(book), locale);
        assert_eq!(found.len(), 3, "{book} {locale:?}");
    }
    // references as the locale and English name them
    let german = searched(&lib, "KJVZip", "Nicodemus", 0, EB_RANGE_ALL, None, Some("de"));
    assert_eq!(german.string(0, EB_HIT_TEXT), "Johannes 3:1");
    assert_eq!(german.string(0, EB_HIT_ENGLISH_TEXT), "John 3:1");
    // as the reader chose
    let found = |typed: &str, how: u32| searched(&lib, "KJVZip", typed, how, EB_RANGE_ALL, None, None).len();
    assert_eq!(found("Nicodemus Eden", 0), 0);
    assert_eq!(found("Nicodemus Eden", EB_SEARCH_ANY_WORD), 6);
    assert_eq!(found("God so loved", EB_SEARCH_PHRASE), 1);
    assert_eq!(found("nicodem", EB_SEARCH_WORD_STARTS), 3);
    assert_eq!(found("g25", EB_SEARCH_STRONGS), 3);
    let refused = |how: u32, range: i32, book: Option<&str>, code: i32| {
        let book = book.map(c);
        fails(code, |out| unsafe {
            let (typed, book) = (c("God"), book.as_ref().map_or(null(), |b| b.as_ptr()));
            eb_library_search(lib.handle, name.as_ptr(), typed.as_ptr(), how, range, book, null(), out)
        });
    };
    refused(0, 7, None, EB_ERR_ARGUMENT);
    refused(EB_SEARCH_ANY_WORD | EB_SEARCH_PHRASE, EB_RANGE_ALL, None, EB_ERR_ARGUMENT);
    refused(16, EB_RANGE_ALL, None, EB_ERR_ARGUMENT);
    refused(0, EB_RANGE_BOOK, None, EB_ERR_ARGUMENT);
    refused(0, EB_RANGE_BOOK, Some("Tobit"), EB_ERR_NOT_FOUND);

    let suggestions =
        ok(|out| unsafe { eb_library_suggestions(lib.handle, name.as_ptr(), c("lovedd").as_ptr(), 0, 3, out) });
    assert_eq!(suggestions[0]["word"], "lovedd");
    assert!(suggestions[0]["candidates"].as_array().unwrap().contains(&json!("loved")), "{suggestions}");
    let mean =
        ok(|out| unsafe { eb_library_did_you_mean(lib.handle, name.as_ptr(), c("God so lovedd").as_ptr(), 0, out) });
    assert_eq!(mean, "God so loved", "the rest as it was typed");
    let fine = ok(|out| unsafe { eb_library_did_you_mean(lib.handle, name.as_ptr(), c("God").as_ptr(), 0, out) });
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

/// What a search marks, in the text `eb_library_text` gives for the same options.
#[test]
fn search_marks() {
    let lib = library("marks");
    let marked = |name: &str, (book, chapter): (&str, i32), options: u32, typed: &str, how: u32| -> Vec<String> {
        let (name, book, typed) = (c(name), c(book), c(typed));
        let shown =
            text_of(|out| unsafe { eb_library_text(lib.handle, name.as_ptr(), book.as_ptr(), chapter, options, out) });
        let found = table(|out| unsafe {
            let (name, book, typed) = (name.as_ptr(), book.as_ptr(), typed.as_ptr());
            eb_library_search_marks(lib.handle, name, book, chapter, options, typed, how, out)
        });
        assert_eq!(found.columns, EB_MARK_COLUMNS as usize);
        let range = |r| (found.cell(r, EB_MARK_START) as usize, found.cell(r, EB_MARK_LENGTH) as usize);
        (0..found.len()).map(range).map(|(at, n)| shown.substring(at, n).unwrap()).collect()
    };
    for options in [0, EB_OPTION_HEADINGS | EB_OPTION_STRONGS | EB_OPTION_VERSE_PER_LINE] {
        assert_eq!(marked("KJVZip", ("John", 3), options, "Nicodemus Eden", 0), vec!["Nicodemus"; 3]);
        assert_eq!(marked("KJVZip", ("John", 3), options, "nicodem", EB_SEARCH_WORD_STARTS), vec!["Nicodemus"; 3]);
        let loved = marked("KJVZip", ("John", 3), options, "G25", EB_SEARCH_STRONGS);
        assert_eq!(loved, ["loved", "loved", "loveth"]);
        assert!(marked("KJVZip", ("John", 3), options, "God so loved", EB_SEARCH_PHRASE).concat().starts_with("God"));
    }
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        let (name, book, typed) = (c("KJVZip"), c("Nope"), c("God"));
        eb_library_search_marks(lib.handle, name.as_ptr(), book.as_ptr(), 3, 0, typed.as_ptr(), 0, out)
    });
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
    // what a work is, by name: the Bible as eBible.org's, a SWORD module as itself, nothing for neither
    let work = |name: &str| ok(|out| unsafe { eb_library_work(lib.handle, c(name).as_ptr(), out) });
    assert_eq!(
        work(&name),
        json!({ "name": name, "usfm": true, "title": bibles[0]["title"], "shortName": bibles[0]["shortName"] })
    );
    let kjv = ok(|out| unsafe { eb_library_module(lib.handle, c("KJVZip").as_ptr(), out) });
    assert_eq!(
        work("KJVZip"),
        json!({ "name": "KJVZip", "usfm": false, "title": kjv["title"], "shortName": "KJVZip" })
    );
    assert_eq!(work("Nope"), Value::Null);

    let verses = verse_items(&table(|out| unsafe {
        eb_library_verse_texts(lib.handle, c(&name).as_ptr(), c("Gen").as_ptr(), 1, out)
    }));
    let first = verses.iter().find(|v| v["verse"] == 1).unwrap();
    assert!(first["text"].as_str().unwrap().contains("In the beginning God"), "{first}");
    let title = verse_items(&table(|out| unsafe {
        eb_library_verse_texts(lib.handle, c(&name).as_ptr(), c("Ps").as_ptr(), 3, out)
    }));
    assert_eq!(title[0]["title"], true, "a psalm's title is its own item: {title:?}");

    // a cross-reference in it, by its own names: a bridge whole and once, a verse's parts together, what it lacks left out
    let named = |reference: &str| passage(&lib, &name, reference, None);
    let bridge = named("The First Book 1:2-3; Mal 1:1");
    assert_eq!(bridge.len(), 1, "{bridge:?}");
    assert_eq!(bridge[0].0, "Genesis 1:2-3");
    assert!(bridge[0].1.starts_with("The second and third"), "{bridge:?}");
    assert_eq!(named("Gen 1:3"), bridge);
    let parts = named("Gen 1:4");
    assert_eq!(parts.len(), 1);
    assert!(
        parts[0].1.starts_with("A line in parts") && parts[0].1.ends_with("The other part of verse four."),
        "{parts:?}"
    );
    assert_eq!(named("Ps.3.0"), [("Psalms 3".to_string(), "A Psalm of David, when he fled.".to_string())]);

    // its chapters as the reader shows them, and its books, versification and features
    let genesis = text_of(|out| unsafe {
        eb_library_text(lib.handle, c(&name).as_ptr(), c("Gen").as_ptr(), 1, EB_OPTION_HEADINGS, out)
    });
    assert!(genesis.text.contains("In the beginning God"), "{}", genesis.text);
    let identity = genesis.identity.clone().unwrap();
    assert_eq!((identity.work.as_str(), identity.book.as_str(), identity.chapter), (name.as_str(), "Gen", Some(1)));
    let bible = ok(|out| unsafe { eb_library_usfm_bible(lib.handle, c(&name).as_ptr(), out) });
    assert_eq!((bible["versification"].as_str(), identity.versification.as_str()), (Some("KJV"), "KJV"), "{bible}");
    let osis: Vec<&str> = bible["books"].as_array().unwrap().iter().map(|b| b["osis"].as_str().unwrap()).collect();
    assert_eq!(osis, ["Gen", "Ps", "Matt"]);
    let last = |book: usize| (&bible["books"][book]["versesPerChapter"], &bible["books"][book]["newTestament"]);
    assert_eq!(last(1), (&json!([0, 0, 2, 1]), &json!(false)), "the psalms before the third are not there");
    assert_eq!(last(2).1, true);
    assert_eq!(bible["features"]["strongs"], true, "{bible}");
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_library_usfm_bible(lib.handle, c("KJVZip").as_ptr(), out) });

    // stepping goes through its own books, over those it lacks and the psalms before the third
    let step = |from: &str, by: i32| {
        let locale = c("de");
        ok(|out| unsafe { eb_library_step(lib.handle, c(&name).as_ptr(), c(from).as_ptr(), by, locale.as_ptr(), out) })
    };
    assert_eq!(step("Genesis 2", 1)["englishText"], "Psalms 3");
    assert_eq!(step("Ps 3", -1)["text"], "1. Mose 2");
    assert_eq!(step("Matthew 1", -1)["englishText"], "Psalms 4");
    assert_eq!(step("Matthew 1", 1), Value::Null);
    assert_eq!(step("Exodus 1", 1), Value::Null, "a book it lacks");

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
    assert_eq!(hits(&lib, &name, "David OR how", EB_RANGE_ALL, None), ["Ps 3:1"], "found in its title too: one hit");
    let bridge = searched(&lib, &name, "bridge", 0, EB_RANGE_BOOK, Some("The First Book 1"), None);
    assert_eq!((bridge.len(), bridge.string(0, EB_HIT_TEXT).as_str()), (1, "Genesis 1:2-3"));
    assert_eq!((bridge.cell(0, EB_HIT_VERSE), bridge.cell(0, EB_HIT_LAST_VERSE)), (2, 3));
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
    assert_eq!((third_john["name"].as_str(), third_john["englishName"].as_str()), (Some("3 John"), Some("3 John")));

    let verses = ok(|out| unsafe { eb_verses(c("Jn 3:16-17").as_ptr(), null(), null(), out) });
    assert_eq!(
        verses,
        json!([
            { "book": "John", "chapter": 3, "verse": 16, "osis": "John.3.16", "text": "John 3:16", "englishText": "John 3:16" },
            { "book": "John", "chapter": 3, "verse": 17, "osis": "John.3.17", "text": "John 3:17", "englishText": "John 3:17" },
        ])
    );
    let third = ok(|out| unsafe { eb_verses(c("III John 2").as_ptr(), c("KJV").as_ptr(), null(), out) });
    assert_eq!(third[0]["text"], "3 John 1:2");
    // a book's name in full, in the locale
    let psalm = ok(|out| unsafe { eb_verses(c("Psaumes 1:1").as_ptr(), null(), c("fr").as_ptr(), out) });
    assert_eq!(
        (psalm[0]["text"].as_str(), psalm[0]["englishText"].as_str()),
        (Some("Psaumes 1:1"), Some("Psalms 1:1"))
    );

    let chosen = ok(|out| unsafe { eb_locale_choose(c(r#"["fr-CA", "en"]"#).as_ptr(), out) });
    assert_eq!(chosen["name"], "fr");
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_locale_choose(c("fr").as_ptr(), out) });
    let locales = ok(|out| unsafe { eb_locales(out) });
    assert_eq!(locales[0]["name"], "en");
}

#[test]
fn stepping_and_what_a_reference_names() {
    let lib = library("step");
    let step = |module: &str, from: &str, by: i32, l: Option<&str>| {
        let l = l.map(c);
        let l = l.as_ref().map_or(null(), |l| l.as_ptr());
        call(|out| unsafe { eb_library_step(lib.handle, c(module).as_ptr(), c(from).as_ptr(), by, l, out) })
    };
    assert_eq!(
        step("KJVZip", "II John 1:3", 1, None),
        (
            EB_OK,
            json!({ "book": "3John", "chapter": 1, "lastVerse": 14, "text": "3 John 1",
                    "englishText": "3 John 1" })
        )
    );
    let german = step("KJVZip", "2. Mose 1", -1, Some("de")).1;
    assert_eq!((german["text"].as_str(), german["englishText"].as_str()), (Some("1. Mose 50"), Some("Genesis 50")));
    assert_eq!(german["lastVerse"], 26);
    assert_eq!(step("KJVZip", "Genesis 1", -1, None), (EB_OK, Value::Null));
    assert_eq!(step("KJVZip", "Revelation 22", 1, None), (EB_OK, Value::Null));
    assert_eq!(step("KJVZip", "Tobit 1", 1, None), (EB_OK, Value::Null));
    assert_eq!(step("DictZip", "Genesis 1", 1, None).0, EB_ERR_UNSUPPORTED);
    assert_eq!(step("Nope", "Genesis 1", 1, None).0, EB_ERR_NOT_FOUND);

    let names = |reference: &str, l: &str| {
        let (reference, l) = (c(reference), c(l));
        ok(|out| unsafe { eb_reference(reference.as_ptr(), l.as_ptr(), out) })
    };
    assert_eq!(
        names("III John 1:2", "en"),
        json!({ "book": "3John", "name": "3 John", "englishName": "3 John", "chapter": 1, "verse": 2, "lastVerse": null })
    );
    assert_eq!(
        names("Genesis 3:1-5", "de"),
        json!({ "book": "Gen", "name": "1. Mose", "englishName": "Genesis", "chapter": 3, "verse": 1, "lastVerse": 5 })
    );
    assert_eq!(names("Jude", "en")["chapter"], Value::Null);
    assert_eq!(names("Nothing 1", "en"), Value::Null);

    // as the readers show a reference: a tab's title, and the line above copied verses
    let title = |text: &str| ok(|out| unsafe { eb_reference_title(c(text).as_ptr(), out) });
    assert_eq!(title("1 Corinthians 3:16"), "1 Cor 3:16");
    assert_eq!(title("1. Mose 3:1"), "1. Mos 3:1");
    assert_eq!(title("PocketSword"), "PocketSword");
    let line = |chapter: &str, first: i32, last: i32, module: Option<&str>| {
        let module = module.map(c);
        let module = module.as_ref().map_or(null(), |m| m.as_ptr());
        ok(|out| unsafe { eb_reference_copy_line(c(chapter).as_ptr(), first, last, module, out) })
    };
    assert_eq!(line("3 John 1", 2, 4, Some("KJV")), "3 John 1:2\u{2013}4 KJV");
    assert_eq!(line("John 3", 16, 16, None), "John 3:16");
}

/// Writes a dictionary (RawLD: an index of starts and lengths, and the entries) into a library.
fn dictionary(root: &Path, name: &str, conf: &str, entries: &[(&str, &str)]) {
    let folder = format!("modules/lexdict/{}", name.to_lowercase());
    fs::create_dir_all(root.join(&folder)).unwrap();
    fs::create_dir_all(root.join("mods.d")).unwrap();
    let (mut index, mut data) = (Vec::new(), Vec::new());
    let mut entries = entries.to_vec();
    entries.sort();
    for (key, text) in entries {
        let entry = format!("{key}\r\n{text}");
        index.extend((data.len() as u32).to_le_bytes());
        index.extend((entry.len() as u16).to_le_bytes());
        data.extend(entry.as_bytes());
    }
    fs::write(root.join(&folder).join("dict.idx"), index).unwrap();
    fs::write(root.join(&folder).join("dict.dat"), data).unwrap();
    let conf =
        format!("[{name}]\nDataPath=./{folder}/dict\nModDrv=RawLD\nEncoding=UTF-8\nDescription={name}\n{conf}\n");
    fs::write(root.join(format!("mods.d/{}.conf", name.to_lowercase())), conf).unwrap();
}

#[test]
fn lexicons_and_what_their_keys_stand_for() {
    let root = temp("lexicons");
    let modules = root.join("library");
    dictionary(&modules, "Greek", "Feature=GreekDef", &[("00026", "26 ἀγάπη love"), ("03056", "3056\nλόγος word")]);
    dictionary(&modules, "AWords", "Feature=GreekDef", &[("ΛΟΓΟΣ", "a word")]);
    dictionary(&modules, "Lettered", "Feature=HebrewDef", &[("H7225", "7225 רֵאשִׁית"), ("H7226", "7226 x")]);
    dictionary(&modules, "Codes", "Feature=GreekParse\nSourceType=ThML", &[("N-NSF", "Noun, Nominative<br/>more")]);
    dictionary(&modules, "Webster", "Lang=en", &[("LOVE", "To love"), ("G26", "The reader's own")]);
    let lib = open_library(root, false);
    let lexicon = |token: &str, preferred: Option<&str>| {
        let preferred = preferred.map(c);
        let preferred = preferred.as_ref().map_or(null(), |p| p.as_ptr());
        ok(|out| unsafe { eb_library_lexicon(lib.handle, c(token).as_ptr(), preferred, out) })
    };
    assert_eq!(
        lexicon("strong:G3056", None),
        json!({ "title": "G3056", "feature": "GreekDef", "modules": ["AWords", "Greek"], "module": "Greek", "key": "03056" })
    );
    let found = lexicon("strong:H07225", None);
    assert_eq!(
        (&found["title"], &found["module"], &found["key"]),
        (&json!("H7225"), &json!("Lettered"), &json!("H7225"))
    );
    let chosen = lexicon("26", Some(r#"["Nope", "KJV", "Webster"]"#));
    assert_eq!(
        (&chosen["module"], &chosen["key"], &chosen["title"]),
        (&json!("Webster"), &json!("G26"), &json!("G26"))
    );
    let parsed = lexicon("robinson:N-NSF", Some("[]"));
    assert_eq!((&parsed["module"], &parsed["title"]), (&json!("Codes"), &json!("N-NSF")));
    // no such entry, no lexicon installed, and nothing that could explain it
    let unknown = lexicon("G9999", None);
    assert_eq!((&unknown["module"], &unknown["modules"]), (&Value::Null, &json!(["AWords", "Greek"])));
    let none = lexicon("oshm:HC", None);
    assert_eq!((&none["feature"], &none["modules"], &none["key"]), (&json!("HebrewParse"), &json!([]), &Value::Null));
    assert_eq!(lexicon("strongMorph:TH8799", None)["feature"], Value::Null);
    assert_eq!(lexicon("", None), Value::Null);

    let meaning = |name: &str, key: &str| {
        ok(|out| unsafe { eb_library_key_meaning(lib.handle, c(name).as_ptr(), c(key).as_ptr(), out) })
    };
    assert_eq!(meaning("Greek", "00026"), "ἀγάπη");
    assert_eq!(meaning("Greek", "03056"), "λόγος");
    assert_eq!(meaning("Codes", "N-NSF"), "Noun, Nominative");
    assert_eq!(meaning("Webster", "Love"), Value::Null);
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_library_key_meaning(lib.handle, c("Greek").as_ptr(), c("09999").as_ptr(), out)
    });
}

/// What a tap leads to: the cases of PocketSword's tests of its resolvers (iOS `EBStudyResolverTests`, Android's), over
/// the fixture Bible and lexicons made here.
#[test]
fn a_tap_leads_to_what_explains_it() {
    let lib = library("study");
    let modules = PathBuf::from(&lib.root).join("library");
    dictionary(&modules, "Greek", "Feature=GreekDef", &[("03056", "3056 logos"), ("00026", "26 agape")]);
    dictionary(&modules, "Theirs", "Feature=GreekDef", &[("03056", "the chosen one")]);
    dictionary(&modules, "Lettered", "Feature=HebrewDef", &[("H7225", "7225 re'shiyth")]);
    dictionary(&modules, "Codes", "Feature=GreekParse", &[("N-NSM", "Noun Nominative Singular Masculine")]);
    dictionary(&modules, "Easton", "Lang=en", &[("GRACE", "Favour")]);
    let see = r#"3588 the definite article; see <a href="sword://Linked/00846">846</a>"#;
    dictionary(&modules, "Linked", "Feature=GreekDef\nSourceType=ThML", &[("03588", see)]);
    ok(|out| unsafe { eb_library_reload(lib.handle, out) });
    let study = |target: Value, settings: Value| {
        let (target, settings) = (c(&target.to_string()), c(&settings.to_string()));
        ok(|out| unsafe { eb_library_study(lib.handle, target.as_ptr(), settings.as_ptr(), out) })
    };
    let plain = |target: Value| study(target, json!({}));
    let text = |answer: &Value| answer["text"]["text"].as_str().unwrap_or_default().to_string();
    let links = |answer: &Value| -> Vec<(u64, String)> {
        let spans = answer["text"]["spans"].as_array().cloned().unwrap_or_default();
        let links = spans.iter().filter(|s| s["kind"] == "link");
        links.map(|s| (s["start"].as_u64().unwrap(), s["target"].as_str().unwrap().to_string())).collect()
    };

    // a Strong's number: the first lexicon that has it, and a link that searches for it
    let greek = plain(json!({ "kind": "strongs", "key": "G3056", "strongs": { "language": "greek", "number": 3056 } }));
    assert_eq!((&greek["title"], &greek["link"]), (&json!("G3056"), &Value::Null));
    assert_eq!(text(&greek), "3056 logos\n\nFind all occurrences");
    assert_eq!(links(&greek), [(12, "search://G3056".to_string())]);
    let unsearched = study(json!({ "kind": "strongs", "key": "G3056" }), json!({ "searchLink": false }));
    assert_eq!(text(&unsearched), "3056 logos", "a number in its key alone, and no search");
    let chosen =
        study(json!({ "kind": "strongs", "key": "G3056" }), json!({ "lexicons": { "strongsGreek": ["Theirs"] } }));
    assert!(text(&chosen).starts_with("the chosen one"), "the reader's lexicon first");
    // made by hand: the language in its attributes, the number padded
    let hebrew = plain(json!({ "kind": "strongs", "key": "07225", "attributes": { "language": "Hebrew" } }));
    assert_eq!((hebrew["title"].as_str(), text(&hebrew).starts_with("7225 re'shiyth")), (Some("H7225"), true));
    // a number no lexicon has, in the app's words
    let german = json!({ "words": { "notIn": "{entry} fehlt in {lexicons}." } });
    assert_eq!(
        text(&study(json!({ "kind": "strongs", "key": "G9999" }), german)),
        "G9999 fehlt in Greek, Linked, Theirs."
    );
    // an entry's own links stay where they are, the search link after them
    let linked = plain(json!({ "kind": "strongs", "key": "G3588" }));
    let own = "3588 the definite article; see 846";
    assert_eq!(text(&linked), format!("{own}\n\nFind all occurrences"));
    let (at, after) = ((own.len() - 3) as u64, (own.len() + 2) as u64);
    assert_eq!(links(&linked), [(at, "sword://Linked/00846".to_string()), (after, "search://G3588".to_string())]);

    // a morphology code: its code, not its scheme; no search
    let code = plain(json!({ "kind": "morph", "key": "robinson:N-NSM" }));
    assert_eq!((code["title"].as_str(), text(&code)), (Some("N-NSM"), "Noun Nominative Singular Masculine".into()));
    let typed = plain(json!({ "kind": "morph", "key": "x", "morphology": { "scheme": "robinson", "code": "N-NSM" } }));
    assert_eq!(text(&typed), text(&code));
    let tense = plain(json!({ "kind": "morph", "key": "strongMorph:TH8799" }));
    assert_eq!(text(&tense), "No installed lexicon explains this code.");
    let words = json!({ "words": { "noHebrewMorphologyLexicon": "Kein Lexikon" } });
    assert_eq!(text(&study(json!({ "kind": "morph", "key": "oshm:HC" }), words)), "Kein Lexikon");

    // a word: its number, then its code, each titled
    let word = plain(json!({ "kind": "word", "key": "", "lexicalData": {
        "strongs": [{ "language": "greek", "number": 3056 }], "morphology": [{ "scheme": "robinson", "code": "N-NSM" }] } }));
    assert_eq!(word["title"], "G3056 · N-NSM");
    assert_eq!(text(&word), "G3056\n3056 logos\n\nFind all occurrences\n\nN-NSM\nNoun Nominative Singular Masculine");
    let from_attributes = plain(json!({ "kind": "word", "key": "", "attributes": { "lemma": "strong:G3056" } }));
    assert_eq!(from_attributes["title"], "G3056");
    assert_eq!(plain(json!({ "kind": "word", "key": "" })), Value::Null);

    // a note's words, and under them the verses its references name, where the note is written
    let kjv = json!({ "bible": "KJVZip" });
    let in_john = json!({ "offset": 0, "verse": 16, "passage": { "work": "KJVZip", "versification": "KJV", "book": "John", "chapter": 3 } });
    let note = study(
        json!({ "kind": "footnote", "key": "n1", "attributes": { "text": "See 17", "references": "17" }, "context": in_john }),
        kjv.clone(),
    );
    assert!(text(&note).starts_with("See 17\n\nJohn 3:17: For God sent"), "{}", text(&note));
    assert_eq!(links(&note), [(8, "bible:///John%203:17".to_string())]);
    assert_eq!(study(json!({ "kind": "footnote", "key": "n1" }), kjv.clone()), Value::Null, "a note without words");

    // a cross-reference: each verse on its line, named in the locale, a link to it; titled by the Bible
    let refs = json!({ "kind": "crossReference", "key": "x", "attributes": { "references": "John.3.16 John.3.17" } });
    let cross = study(refs.clone(), json!({ "bible": "KJVZip", "locale": "de" }));
    assert_eq!(cross["title"], "KJVZip");
    let lines: Vec<String> = text(&cross).lines().map(|l| l.split(':').take(2).collect::<Vec<_>>().join(":")).collect();
    assert_eq!(lines, ["Johannes 3:16", "Johannes 3:17"]);
    assert_eq!(links(&cross)[0], (0, "bible:///Johannes%203:16".to_string()));
    assert_eq!(plain(refs), Value::Null, "no Bible to read it in");

    // a reference: its verses, a work name that is no module passed over; a reading plan's opens the Bible
    let scripture = json!({ "kind": "scripture", "key": "John.3.16", "attributes": { "work": "Bible" } });
    let shown = study(scripture.clone(), kjv.clone());
    assert_eq!(shown["title"], "John.3.16");
    assert!(text(&shown).starts_with("John 3:16: For God so loved"));
    let opens = json!({ "bible": "KJVZip", "opensBible": true });
    assert_eq!(study(scripture, opens.clone()), json!({ "title": "", "text": null, "link": "bible:///John%203:16" }));
    assert_eq!(study(json!({ "kind": "scripture", "key": "Nothing.1" }), opens)["link"], "bible:///Nothing.1");

    // a dictionary's link
    let entry = |work: &str, key: &str| plain(json!({ "kind": "entry", "key": key, "attributes": { "work": work } }));
    assert_eq!(
        (entry("Easton", "Grace")["title"].as_str(), text(&entry("Easton", "Grace"))),
        (Some("Grace"), "Favour".into())
    );
    assert_eq!(text(&entry("Webster", "Love")), "Webster is not installed.");
    assert_eq!(text(&entry("Easton", "Nope")), "Nope is not in Easton.");

    // links: only the schemes the apps open; a verse number leads nowhere
    for (key, opened) in [
        ("search://H0430", true),
        ("https://example.org", true),
        ("bible:///John%203:16", true),
        ("javascript:alert(1)", false),
        ("plain", false),
    ] {
        let answer = plain(json!({ "kind": "link", "key": key }));
        assert_eq!(answer["link"].as_str(), opened.then_some(key), "{key}");
    }
    assert_eq!(plain(json!({ "kind": "verse", "key": "3" })), Value::Null);

    // a commentary on one verse, titled; a verse it is silent on says so; a module not installed is nothing
    let commentary = |name: &str, verse: i32| {
        ok(|out| unsafe {
            eb_library_study_commentary(lib.handle, c(name).as_ptr(), c("John").as_ptr(), 3, verse, null(), out)
        })
    };
    let on = commentary("KJVZip", 16);
    assert_eq!(on["title"], "KJVZip John 3:16");
    assert!(text(&on).contains("God so loved"));
    assert_eq!(text(&commentary("KJVZip", 99)), "No commentary on this verse.");
    assert_eq!(commentary("Missing", 16), Value::Null);

    // what does not read
    let wrong = |target: &str, settings: Option<&str>| {
        let (target, settings) = (c(target), settings.map(c));
        let settings = settings.as_ref().map_or(null(), |s| s.as_ptr());
        call(|out| unsafe { eb_library_study(lib.handle, target.as_ptr(), settings, out) }).0
    };
    assert_eq!(wrong(r#"{"key": "G1"}"#, None), EB_ERR_ARGUMENT);
    assert_eq!(wrong(r#"{"kind": "strongs", "key": "G1"}"#, Some(r#"{"unknown": 1}"#)), EB_ERR_ARGUMENT);
    assert_eq!(wrong(r#"{"kind": "strongs", "key": "G26"}"#, None), EB_OK, "settings may be null");

    // a Hebrew parsing code (OSHM), once a lexicon of them is installed, is looked up as a Greek code is
    dictionary(&modules, "OSHM", "Feature=HebrewParse", &[("HC", "Hebrew: Conjunction")]);
    ok(|out| unsafe { eb_library_reload(lib.handle, out) });
    let hebrew_code = plain(json!({ "kind": "morph", "key": "oshm:HC" }));
    assert_eq!((hebrew_code["title"].as_str(), text(&hebrew_code)), (Some("HC"), "Hebrew: Conjunction".into()));
}

#[test]
fn the_chapters_of_a_reference_and_of_a_reading_plan() {
    let lib = library("reading");
    let chapters = |reference: &str, l: &str| {
        let found = ok(|out| unsafe {
            eb_library_chapters(lib.handle, c("KJVZip").as_ptr(), c(reference).as_ptr(), c(l).as_ptr(), out)
        });
        found.as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(chapters("Genesis 4-6; Ps 7:2; Gen 5", "en"), ["Genesis 4", "Genesis 5", "Genesis 6", "Psalms 7"]);
    assert_eq!(chapters("Gen.50-Exod.1", "de"), ["1. Mose 50", "2. Mose 1"]);
    assert_eq!(chapters("nothing", "en"), [""; 0]);

    let modules = PathBuf::from(&lib.root).join("library");
    let entry = r#"<scripRef passage="Genesis 4-5">Gen 4-5</scripRef>, <scripRef osisRef="Bible:Gen.5 Bible:3John.1">3 Jn</scripRef>
        and <a href="https://example.org">more</a>"#;
    let plan = "SourceType=ThML\nCategory=Daily Devotional\nFeature=ReadingPlan";
    dictionary(&modules, "Plan", plan, &[("11.10", entry), ("11.11", "Rest.")]);
    ok(|out| unsafe { eb_library_reload(lib.handle, out) });
    let reading = |key: &str| {
        call(|out| unsafe {
            let (plan, bible) = (c("Plan"), c("KJVZip"));
            eb_library_reading(lib.handle, plan.as_ptr(), c(key).as_ptr(), bible.as_ptr(), null(), out)
        })
    };
    let day = reading("11.10").1;
    let names: Vec<&str> = day.as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap()).collect();
    assert_eq!(names, ["Genesis 4", "Genesis 5", "3 John 1"]);
    assert_eq!(
        day[2],
        json!({ "book": "3John", "chapter": 1, "lastVerse": 14, "text": "3 John 1", "englishText": "3 John 1" })
    );
    assert_eq!(reading("11.11"), (EB_OK, json!([])));
    assert_eq!(reading("02.30").0, EB_ERR_NOT_FOUND);
    let facts = ok(|out| unsafe { eb_library_module(lib.handle, c("Plan").as_ptr(), out) });
    assert_eq!(
        (&facts["readingPlan"], &facts["kind"], &facts["language"]),
        (&json!(true), &json!("devotional"), &json!("en"))
    );
}

#[test]
fn languages() {
    let language = |code: &str| ok(|out| unsafe { eb_language(c(code).as_ptr(), out) });
    assert_eq!(language("deu"), json!({ "code": "de", "name": "German" }));
    assert_eq!(language("zh-Hans"), json!({ "code": "zh-Hans", "name": "Chinese (Simplified)" }));
    assert_eq!(language("xyzzy"), json!({ "code": "xyzzy", "name": null }));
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
            // enciphered modules are offered without their keys
            let conf = fs::read_to_string(&p).unwrap().replace("CipherKey=TestKey-123\n", "CipherKey=\n");
            let mut header = tar::Header::new_gnu();
            header.set_size(conf.len() as u64);
            header.set_mode(0o644);
            let name = Path::new("mods.d").join(p.file_name().unwrap());
            tar.append_data(&mut header, name, conf.as_bytes()).unwrap();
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

    let master = "[Repos]\n1=HTTPSPackagePreference=Found|found.example|/sword\n";
    files.insert("https://example.org/master.conf".to_string(), master.as_bytes().to_vec());
    files.insert("https://example.org/Scriptures/translations.csv".to_string(), CATALOGUE.as_bytes().to_vec());
    let bible = root.join("eng-sample_usfm.zip");
    zip_folder(&usfm_sample(), &bible);
    files.insert("https://example.org/Scriptures/eng-sample_usfm.zip".to_string(), fs::read(&bible).unwrap());
    Web { files, asked: Mutex::new(Vec::new()), released: AtomicBool::new(false) }
}

/// The app's configuration: a source of each format, and a list to find more in.
const CONFIGURATION: &str = r#"{"version": 1,
    "sourceLists": [{"format": "sword-master-list", "url": "https://example.org/master.conf"}],
    "sources": [
        {"id": "main", "caption": "Main", "format": "sword", "url": "https://example.org/main/"},
        {"id": "test", "caption": "Bibles", "format": "usfm", "catalogue": "https://example.org/Scriptures/translations.csv",
         "download": "https://example.org/Scriptures/{id}_usfm.zip"}]}"#;

fn installer(folder: &Path, web: &Web) -> *mut EbInstaller {
    let fetcher = EbFetcher {
        context: web as *const Web as *mut c_void,
        fetch: Some(web_fetch),
        size: Some(web_size),
        release: Some(web_release),
    };
    let mut handle = null_mut();
    ok(|out| unsafe {
        eb_installer_open(c(&folder.to_string_lossy()).as_ptr(), c(CONFIGURATION).as_ptr(), &fetcher, &mut handle, out)
    });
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
    let main =
        json!({"id": "main", "caption": "Main", "format": "sword", "url": "https://example.org/main/", "usable": true});
    assert_eq!((sources.as_array().unwrap().len(), &sources[0]), (2, &main));
    assert_eq!(ok(|out| unsafe { eb_installer_refresh_sources(inst, null(), out) }), json!(["Found"]));
    assert_eq!(ok(|out| unsafe { eb_installer_refresh_sources(inst, null(), out) }), json!([]));
    let bare = c(r#"{"caption": "Bare", "format": "sword", "url": "example.org"}"#);
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_installer_add_source(inst, bare.as_ptr(), out) });
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_installer_refresh(inst, c("Bibles").as_ptr(), null(), out) });
    let test = c(r#"{"caption": "Test", "format": "sword", "url": "https://example.org/sword/"}"#);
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

    let offered = || {
        let lists = ok(|out| unsafe { eb_installer_offered(inst, caption.as_ptr(), lib.handle, out) });
        let bibles = &lists[0]["languages"][0];
        assert_eq!(
            (&lists[0]["kind"], &bibles["code"], &bibles["name"]),
            (&json!("bible"), &json!("en"), &json!("English"))
        );
        assert_eq!(lists[1]["kind"], "dictionary");
        bibles["modules"].as_array().unwrap().iter().find(|m| m["name"] == "KJVZip").unwrap().clone()
    };
    let kjv = offered();
    assert_eq!(kjv["status"], "new");
    let module = |name: &str| {
        ok(|out| unsafe { eb_installer_offered_module(inst, caption.as_ptr(), c(name).as_ptr(), lib.handle, out) })
    };
    assert_eq!(module("KJVZip"), kjv);
    assert_eq!((&module("KJVLocked")["locked"], &module("KJVLocked")["status"]), (&json!(true), &json!("new")));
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
    assert_eq!(offered()["status"], "same");
    // a locked module whose copy here has its key is not locked: installing again keeps the key
    fs::copy(fixtures().join("mods.d/kjvlocked.conf"), root.join("library/mods.d/kjvlocked.conf")).unwrap();
    ok(|out| unsafe { eb_library_reload(lib.handle, out) });
    assert_eq!((&module("KJVLocked")["locked"], &module("KJVLocked")["status"]), (&json!(false), &json!("same")));
    fails(EB_ERR_NOT_FOUND, |out| unsafe {
        eb_installer_install(inst, caption.as_ptr(), c("Nope").as_ptr(), lib.handle, null(), out)
    });

    // the failures
    let missing = c(r#"{"caption": "Missing", "format": "sword", "url": "https://example.org/none/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, missing.as_ptr(), out) });
    let status = fails(EB_ERR_FETCH, |out| unsafe { eb_installer_refresh(inst, c("Missing").as_ptr(), null(), out) });
    assert_eq!((status["httpStatus"].clone(), status["swordCode"].clone()), (json!(404), json!(-5)));
    let offline = c(r#"{"caption": "Offline", "format": "sword", "url": "https://offline.example.org/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, offline.as_ptr(), out) });
    let failed = fails(EB_ERR_FETCH, |out| unsafe { eb_installer_refresh(inst, c("Offline").as_ptr(), null(), out) });
    assert_eq!((failed["message"].as_str(), failed["swordCode"].as_i64()), (Some("no network"), Some(-10)));
    let cancel = EbProgress { context: null_mut(), report: None, cancelled: Some(always_cancelled) };
    fails(EB_ERR_CANCELLED, |out| unsafe { eb_installer_refresh(inst, caption.as_ptr(), &cancel, out) });
    let ftp = c(r#"{"caption": "Old", "format": "sword", "url": "ftp://ftp.example.org/"}"#);
    ok(|out| unsafe { eb_installer_add_source(inst, ftp.as_ptr(), out) });
    let sources = ok(|out| unsafe { eb_installer_sources(inst, out) });
    assert_eq!(sources.as_array().unwrap().iter().find(|s| s["caption"] == "Old").unwrap()["usable"], false);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_installer_refresh(inst, c("Old").as_ptr(), null(), out) });
    assert_eq!(ok(|out| unsafe { eb_installer_remove_source(inst, c("Old").as_ptr(), out) }), true);
    assert_eq!(ok(|out| unsafe { eb_installer_remove_source(inst, c("Old").as_ptr(), out) }), false);

    ok(|out| unsafe { eb_installer_reset_sources(inst, out) });
    assert_eq!(ok(|out| unsafe { eb_installer_sources(inst, out) }).as_array().unwrap().len(), 2);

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

    let sources = ok(|out| unsafe { eb_installer_sources(inst, out) });
    let source = c(&sources[1].to_string());

    let catalogue = ok(|out| unsafe { eb_installer_usfm_catalogue(inst, source.as_ptr(), 0, null(), out) });
    assert_eq!(catalogue.as_array().unwrap().len(), 1);
    let language = [&catalogue[0]["code"], &catalogue[0]["name"], &catalogue[0]["ownName"]];
    assert_eq!(language, ["en", "English", "English"]);
    let offered = &catalogue[0]["bibles"][0];
    assert_eq!(offered["id"], "eng-sample");
    let size = ok(|out| unsafe { eb_installer_usfm_size(inst, source.as_ptr(), c("eng-sample").as_ptr(), out) });
    assert_eq!(size, web.files["https://example.org/Scriptures/eng-sample_usfm.zip"].len());

    let record = c(&offered.to_string());
    let bible =
        ok(|out| unsafe { eb_installer_install_usfm(inst, source.as_ptr(), record.as_ptr(), lib.handle, null(), out) });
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
        eb_installer_install_usfm(inst, source.as_ptr(), none.as_ptr(), lib.handle, null(), out)
    });
    assert_eq!(missing["httpStatus"], 404);
    unsafe { eb_installer_close(inst) };
}

#[test]
fn an_installer_without_a_configuration_has_the_librarys_own() {
    let root = temp("installer-defaults");
    let folder = c(&root.to_string_lossy());
    let mut handle = null_mut();
    for bad in ["{", r#"{"version": 99, "sources": []}"#] {
        fails(EB_ERR_ARGUMENT, |out| unsafe {
            eb_installer_open(folder.as_ptr(), c(bad).as_ptr(), null(), &mut handle, out)
        });
        assert!(handle.is_null());
    }
    ok(|out| unsafe { eb_installer_open(folder.as_ptr(), null(), null(), &mut handle, out) });
    let sources = ok(|out| unsafe { eb_installer_sources(handle, out) });
    assert_eq!(sources.as_array().unwrap().len(), ebfetch::Configuration::default().sources.len());
    unsafe { eb_installer_close(handle) };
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

#[test]
fn bookmarks_are_kept_in_their_file() {
    let path = temp("bookmarks").join("EBBookmarks.json");
    let (file, marks) = (c(path.to_str().unwrap()), c("Marks"));
    let open = || {
        let mut bookmarks = null_mut();
        assert_eq!(
            ok(|out| unsafe { eb_bookmarks_open(file.as_ptr(), marks.as_ptr(), &mut bookmarks, out) }),
            Value::Null
        );
        bookmarks
    };
    let b = open();
    let items = || ok(|out| unsafe { eb_bookmarks_items(b, out) });
    let add = |item: Value| {
        let item = c(&item.to_string());
        call(|out| unsafe { eb_bookmarks_add(b, item.as_ptr(), out) })
    };
    assert_eq!(ok(|out| unsafe { eb_bookmarks_read_only(b, out) }), false);
    assert_eq!(items()[0]["id"], "marks");
    assert_eq!(items()[0]["name"], "Marks");

    let place = json!({ "book": "Ps", "chapter": 23, "firstVerse": 1, "lastVerse": 2 });
    let (_, folder) = add(json!({ "id": "f", "type": "folder", "name": "Psalms", "colour": "#FF0000" }));
    assert_eq!(folder["refused"], Value::Null);
    let (_, added) = add(json!({ "id": "b", "type": "bookmark", "name": "x", "parent": "f", "reference": place }));
    assert_eq!(added["item"]["reference"], place);
    assert_eq!(added["item"]["added"], added["item"]["accessed"]);
    assert!(added["item"]["added"].as_i64().unwrap() > 1_700_000_000);
    let (code, again) = add(json!({ "id": "f2", "type": "folder", "name": "Psalms" }));
    assert_eq!((code, &again["refused"], &again["item"]), (EB_OK, &json!("duplicate"), &Value::Null));
    assert_eq!(add(json!({ "id": "f2", "type": "folder", "name": "a:::b" })).1["refused"], "invalid");
    assert_eq!(add(json!({ "id": "c", "type": "bookmark", "name": "x" })).0, EB_ERR_ARGUMENT, "no place");
    assert_eq!(add(json!({ "id": "c", "type": "folder", "name": "x", "parent": "no" })).0, EB_ERR_NOT_FOUND);

    let (id, folder, book) = (c("b"), c("f"), c("Ps"));
    let children = |of: *const c_char| ok(|out| unsafe { eb_bookmarks_children(b, of, out) }).as_array().unwrap().len();
    assert_eq!((children(null()), children(folder.as_ptr())), (2, 1));
    assert_eq!(ok(|out| unsafe { eb_bookmarks_path(b, folder.as_ptr(), out) })[0]["id"], "f");
    assert_eq!(
        ok(|out| unsafe { eb_bookmarks_marks(b, book.as_ptr(), 23, out) }),
        json!([{ "verse": 1, "colour": "#FF0000" }, { "verse": 2, "colour": "#FF0000" }])
    );
    let changes = c(r#"{"name": "y", "parent": null}"#);
    let edited = ok(|out| unsafe { eb_bookmarks_edit(b, id.as_ptr(), changes.as_ptr(), out) });
    assert_eq!((&edited["item"]["name"], &edited["item"]["parent"]), (&json!("y"), &Value::Null));
    ok(|out| unsafe { eb_bookmarks_opened(b, id.as_ptr(), out) });
    ok(|out| unsafe { eb_bookmarks_move(b, null(), 2, 0, out) });
    assert_eq!(ok(|out| unsafe { eb_bookmarks_children(b, null(), out) })[0]["id"], "b");
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_bookmarks_move(b, null(), -1, 0, out) });
    assert_eq!(ok(|out| unsafe { eb_bookmarks_remove(b, folder.as_ptr(), out) }), true);
    assert_eq!(ok(|out| unsafe { eb_bookmarks_item(b, folder.as_ptr(), out) }), Value::Null);
    fails(EB_ERR_NOT_FOUND, |out| unsafe { eb_bookmarks_remove(b, folder.as_ptr(), out) });
    let marks_id = c("marks");
    assert_eq!(ok(|out| unsafe { eb_bookmarks_remove(b, marks_id.as_ptr(), out) }), false);

    // given back whole, they are the same
    let (all, written) = (items(), fs::read(&path).unwrap());
    let given = c(&all.to_string());
    ok(|out| unsafe { eb_bookmarks_replace(b, given.as_ptr(), out) });
    assert_eq!((items(), fs::read(&path).unwrap()), (all.clone(), written));
    unsafe { eb_bookmarks_close(b) };
    let b = open();
    let mut again = all.clone();
    again[0]["parent"] = json!("marks"); // the bookmark at the top goes into Marks when the file is opened
    assert_eq!(ok(|out| unsafe { eb_bookmarks_items(b, out) }), again);
    unsafe { eb_bookmarks_close(b) };

    // a newer version's file
    fs::write(&path, r#"{"version": 9, "items": []}"#).unwrap();
    let b = open();
    assert_eq!(ok(|out| unsafe { eb_bookmarks_read_only(b, out) }), true);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_bookmarks_replace(b, given.as_ptr(), out) });
    unsafe { eb_bookmarks_close(b) };
    unsafe { eb_bookmarks_close(null_mut()) };
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_bookmarks_items(null(), out) });
}

#[test]
fn the_history_is_kept_in_its_file() {
    let path = temp("history").join("EBHistory.json");
    let file = c(path.to_str().unwrap());
    let open = || {
        let mut history = null_mut();
        assert_eq!(ok(|out| unsafe { eb_history_open(file.as_ptr(), &mut history, out) }), Value::Null);
        history
    };
    let h = open();
    let entries = || ok(|out| unsafe { eb_history_entries(h, out) });
    let add = |place: Value, module: Option<&str>| {
        let (place, module) = (c(&place.to_string()), module.map(c));
        call(|out| unsafe { eb_history_add(h, place.as_ptr(), module.as_ref().map_or(null(), |m| m.as_ptr()), out) }).0
    };
    assert_eq!(ok(|out| unsafe { eb_history_read_only(h, out) }), false);
    assert_eq!(entries(), json!([]));

    let john = json!({ "book": "John", "chapter": 3, "firstVerse": 16, "lastVerse": 16 });
    assert_eq!(add(json!({ "book": "John", "chapter": 3, "firstVerse": 16 }), Some("KJV")), EB_OK);
    assert_eq!(add(json!({ "book": "Gen", "chapter": 1, "firstVerse": 1 }), None), EB_OK);
    assert_eq!(add(john.clone(), Some("KJV")), EB_OK);
    let now = entries();
    assert_eq!(now.as_array().unwrap().len(), 2, "the same place moves up");
    assert_eq!((&now[0]["reference"], &now[0]["module"]), (&john, &json!("KJV")));
    assert!(now[0]["date"].as_i64().unwrap() > 1_700_000_000);
    assert_eq!(now[1]["module"], Value::Null);
    assert_eq!(add(json!({ "book": "John", "chapter": 0, "firstVerse": 1 }), None), EB_ERR_ARGUMENT);
    assert_eq!(add(json!("John 3:16"), None), EB_ERR_ARGUMENT);

    ok(|out| unsafe { eb_history_remove(h, 1, out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_history_remove(h, 1, out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_history_remove(h, -1, out) });
    let kept = entries();
    assert_eq!(kept.as_array().unwrap().len(), 1);
    assert_eq!(kept[0]["reference"], john);
    unsafe { eb_history_close(h) };
    let h = open();
    assert_eq!(ok(|out| unsafe { eb_history_entries(h, out) }), kept, "kept");
    ok(|out| unsafe { eb_history_clear(h, out) });
    assert_eq!(ok(|out| unsafe { eb_history_entries(h, out) }), json!([]));
    unsafe { eb_history_close(h) };

    // a newer version's file
    fs::write(&path, r#"{"version": 9, "entries": []}"#).unwrap();
    let h = open();
    assert_eq!(ok(|out| unsafe { eb_history_read_only(h, out) }), true);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_history_clear(h, out) });
    unsafe { eb_history_close(h) };
    unsafe { eb_history_close(null_mut()) };
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_history_entries(null(), out) });
}

#[test]
fn the_reading_progress_are_kept_in_their_file() {
    let path = temp("days").join("EBReadingProgress.json");
    let file = c(path.to_str().unwrap());
    let open = || {
        let mut days = null_mut();
        assert_eq!(ok(|out| unsafe { eb_reading_progress_open(file.as_ptr(), &mut days, out) }), Value::Null);
        days
    };
    let d = open();
    let (module, other) = (c("MCheyne"), c("Daily"));
    let (day, next, wrong) = (c("2026-11-10"), c("2026-11-11"), c("2026-02-30"));
    let set = |m: &CString, day: &CString, read: bool| {
        ok(|out| unsafe { eb_reading_progress_set(d, m.as_ptr(), day.as_ptr(), i32::from(read), out) })
    };
    assert_eq!(ok(|out| unsafe { eb_reading_progress_read_only(d, out) }), false);
    assert_eq!(set(&module, &next, true), true);
    assert_eq!(set(&module, &day, true), true);
    assert_eq!(set(&module, &day, true), false, "already read");
    assert_eq!(set(&other, &day, true), true);
    assert_eq!(ok(|out| unsafe { eb_reading_progress_is_read(d, module.as_ptr(), day.as_ptr(), out) }), true);
    assert_eq!(
        ok(|out| unsafe { eb_reading_progress_days(d, module.as_ptr(), out) }),
        json!(["2026-11-10", "2026-11-11"])
    );
    assert_eq!(ok(|out| unsafe { eb_reading_progress_count(d, module.as_ptr(), out) }), 2);
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_reading_progress_is_read(d, module.as_ptr(), wrong.as_ptr(), out) });
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_reading_progress_set(d, module.as_ptr(), wrong.as_ptr(), 1, out) });
    assert_eq!(set(&module, &next, false), true);
    unsafe { eb_reading_progress_close(d) };
    let d = open();
    assert_eq!(ok(|out| unsafe { eb_reading_progress_days(d, module.as_ptr(), out) }), json!(["2026-11-10"]), "kept");
    assert_eq!(ok(|out| unsafe { eb_reading_progress_clear(d, module.as_ptr(), out) }), true);
    assert_eq!(ok(|out| unsafe { eb_reading_progress_clear(d, module.as_ptr(), out) }), false);
    assert_eq!(
        ok(|out| unsafe { eb_reading_progress_count(d, other.as_ptr(), out) }),
        1,
        "another work keeps its days"
    );
    unsafe { eb_reading_progress_close(d) };

    // a newer version's file
    fs::write(&path, r#"{"version": 9, "modules": {}}"#).unwrap();
    let d = open();
    assert_eq!(ok(|out| unsafe { eb_reading_progress_read_only(d, out) }), true);
    fails(EB_ERR_UNSUPPORTED, |out| unsafe { eb_reading_progress_set(d, module.as_ptr(), day.as_ptr(), 1, out) });
    unsafe { eb_reading_progress_close(d) };
    unsafe { eb_reading_progress_close(null_mut()) };
    fails(EB_ERR_ARGUMENT, |out| unsafe { eb_reading_progress_count(null(), module.as_ptr(), out) });
}

/// A bookmark keeps a place by its book's OSIS id and shows it by name, so each must read back as the other: every book
/// USFM names, those SWORD's versifications do not have among them.
#[test]
fn every_usfm_books_id_and_name_name_each_other() {
    let read = |text: String| {
        let text = c(&text);
        ok(|out| unsafe { eb_reference(text.as_ptr(), null(), out) })
    };
    let mut wrong = Vec::new();
    for book in ebversification::usfm_books::BOOKS {
        let by_id = read(format!("{} 2:3", book.osis));
        let shown = by_id["name"].as_str().unwrap_or_default().to_string();
        let by_name = read(format!("{shown} 2:3-4"));
        let place = (by_name["chapter"].as_i64(), by_name["verse"].as_i64(), by_name["lastVerse"].as_i64());
        if by_id["book"] != book.osis || by_name["book"] != book.osis || place != (Some(2), Some(3), Some(4)) {
            wrong.push(format!("{} {}: {by_id} {by_name}", book.code, book.osis));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
