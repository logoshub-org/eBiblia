// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The header (`include/ebiblia.h`) and the library agree: every function the library exports is declared, and nothing
//! else; every constant has the library's value; the structs have the library's sizes.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn crate_file(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// The names of the functions in `text` that follow `marker` ("fn " after `extern "C"`).
fn names_after(text: &str, marker: &str) -> BTreeSet<String> {
    text.match_indices(marker)
        .map(|(at, _)| {
            let rest = &text[at + marker.len()..];
            rest[..rest.find('(').unwrap()].trim().to_string()
        })
        .collect()
}

#[test]
fn every_function_is_declared() {
    let mut exported = BTreeSet::new();
    for file in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        // the functions exported to C: `#[no_mangle]` and `extern "C"` (the JNI glue's are `extern "system"`)
        exported.extend(names_after(&text, "#[no_mangle]\npub unsafe extern \"C\" fn "));
        exported.extend(names_after(&text, "#[no_mangle]\npub extern \"C\" fn "));
    }
    let header = crate_file("include/ebiblia.h");
    let declared: BTreeSet<String> = header
        .lines()
        .filter(|l| !l.starts_with([' ', '\t', '#']) && !l.starts_with("//") && !l.starts_with("/*"))
        // the table's inline helpers are the header's own, not the library's
        .filter(|l| !l.starts_with("static inline"))
        .filter(|l| l.contains("eb_") && l.contains('(') && !l.starts_with("typedef"))
        .map(|l| {
            let name = &l[..l.find('(').unwrap()];
            name.rsplit([' ', '*']).next().unwrap().to_string()
        })
        .collect();
    assert_eq!(declared, exported);
    assert!(exported.len() > 40, "{exported:?}");
}

#[test]
fn every_constant_has_the_librarys_value() {
    use ebiblia::*;
    let values: &[(&str, i32)] = &[
        ("EB_OK", EB_OK),
        ("EB_ERR_ARGUMENT", EB_ERR_ARGUMENT),
        ("EB_ERR_NOT_FOUND", EB_ERR_NOT_FOUND),
        ("EB_ERR_LOCKED", EB_ERR_LOCKED),
        ("EB_ERR_WRONG_KEY", EB_ERR_WRONG_KEY),
        ("EB_ERR_UNSUPPORTED", EB_ERR_UNSUPPORTED),
        ("EB_ERR_IO", EB_ERR_IO),
        ("EB_ERR_CANCELLED", EB_ERR_CANCELLED),
        ("EB_ERR_FETCH", EB_ERR_FETCH),
        ("EB_ERR_CORRUPT", EB_ERR_CORRUPT),
        ("EB_ERR_NO_INDEX", EB_ERR_NO_INDEX),
        ("EB_ERR_PANIC", EB_ERR_PANIC),
        ("EB_RANGE_ALL", EB_RANGE_ALL),
        ("EB_RANGE_OLD_TESTAMENT", EB_RANGE_OLD_TESTAMENT),
        ("EB_RANGE_NEW_TESTAMENT", EB_RANGE_NEW_TESTAMENT),
        ("EB_RANGE_BOOK", EB_RANGE_BOOK),
        ("EB_FETCH_OK", EB_FETCH_OK),
        ("EB_FETCH_CANCELLED", EB_FETCH_CANCELLED),
        ("EB_FETCH_TIMED_OUT", EB_FETCH_TIMED_OUT),
        ("EB_FETCH_DENIED", EB_FETCH_DENIED),
        ("EB_FETCH_FAILED", EB_FETCH_FAILED),
        ("EB_CHAPTER_VERSE", EB_CHAPTER_VERSE as i32),
        ("EB_CHAPTER_TEXT", EB_CHAPTER_TEXT as i32),
        ("EB_CHAPTER_LINKED", EB_CHAPTER_LINKED as i32),
        ("EB_CHAPTER_COLUMNS", EB_CHAPTER_COLUMNS as i32),
        ("EB_KEY_TEXT", EB_KEY_TEXT as i32),
        ("EB_KEY_COLUMNS", EB_KEY_COLUMNS as i32),
        ("EB_VERSE_VERSE", EB_VERSE_VERSE as i32),
        ("EB_VERSE_LAST_VERSE", EB_VERSE_LAST_VERSE as i32),
        ("EB_VERSE_TITLE", EB_VERSE_TITLE as i32),
        ("EB_VERSE_TEXT", EB_VERSE_TEXT as i32),
        ("EB_VERSE_COLUMNS", EB_VERSE_COLUMNS as i32),
        ("EB_OPTION_HEADINGS", EB_OPTION_HEADINGS as i32),
        ("EB_OPTION_FOOTNOTES", EB_OPTION_FOOTNOTES as i32),
        ("EB_OPTION_CROSS_REFERENCES", EB_OPTION_CROSS_REFERENCES as i32),
        ("EB_OPTION_STRONGS", EB_OPTION_STRONGS as i32),
        ("EB_OPTION_MORPHOLOGY", EB_OPTION_MORPHOLOGY as i32),
        ("EB_OPTION_RED_LETTER", EB_OPTION_RED_LETTER as i32),
        ("EB_OPTION_VERSE_PER_LINE", EB_OPTION_VERSE_PER_LINE as i32),
        ("EB_OPTION_GREEK_ACCENTS", EB_OPTION_GREEK_ACCENTS as i32),
        ("EB_OPTION_HEBREW_POINTS", EB_OPTION_HEBREW_POINTS as i32),
        ("EB_OPTION_CANTILLATION", EB_OPTION_CANTILLATION as i32),
        ("EB_HIT_BOOK", EB_HIT_BOOK as i32),
        ("EB_HIT_CHAPTER", EB_HIT_CHAPTER as i32),
        ("EB_HIT_VERSE", EB_HIT_VERSE as i32),
        ("EB_HIT_LAST_VERSE", EB_HIT_LAST_VERSE as i32),
        ("EB_HIT_TITLE", EB_HIT_TITLE as i32),
        ("EB_HIT_TEXT", EB_HIT_TEXT as i32),
        ("EB_HIT_ENGLISH_TEXT", EB_HIT_ENGLISH_TEXT as i32),
        ("EB_HIT_COLUMNS", EB_HIT_COLUMNS as i32),
        ("EB_MARK_START", EB_MARK_START as i32),
        ("EB_MARK_LENGTH", EB_MARK_LENGTH as i32),
        ("EB_MARK_COLUMNS", EB_MARK_COLUMNS as i32),
        ("EB_BLOCK_START", EB_BLOCK_START as i32),
        ("EB_BLOCK_LENGTH", EB_BLOCK_LENGTH as i32),
        ("EB_BLOCK_ROLE", EB_BLOCK_ROLE as i32),
        ("EB_BLOCK_SPACE_BEFORE", EB_BLOCK_SPACE_BEFORE as i32),
        ("EB_BLOCK_SPACE_AFTER", EB_BLOCK_SPACE_AFTER as i32),
        ("EB_BLOCK_COLUMNS", EB_BLOCK_COLUMNS as i32),
        ("EB_SEARCH_ANY_WORD", EB_SEARCH_ANY_WORD as i32),
        ("EB_SEARCH_PHRASE", EB_SEARCH_PHRASE as i32),
        ("EB_SEARCH_WORD_STARTS", EB_SEARCH_WORD_STARTS as i32),
        ("EB_SEARCH_STRONGS", EB_SEARCH_STRONGS as i32),
    ];
    let header = crate_file("include/ebiblia.h");
    let mut defined = 0;
    for line in header.lines().filter(|l| l.starts_with("#define EB_")) {
        let mut parts = line.split_whitespace().skip(1);
        let (name, value) = (parts.next().unwrap(), parts.next().unwrap());
        let value: i32 = value.trim_matches(|c| c == '(' || c == ')').parse().unwrap();
        let ours = values.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{name} is not checked"));
        assert_eq!(value, ours.1, "{name}");
        defined += 1;
    }
    assert_eq!(defined, values.len());
}

#[test]
fn the_structs_are_the_size_c_expects() {
    let pointer = std::mem::size_of::<usize>();
    assert_eq!(std::mem::size_of::<ebiblia::EbBuffer>(), 2 * pointer);
    assert_eq!(std::mem::size_of::<ebiblia::EbProgress>(), 3 * pointer);
    assert_eq!(std::mem::size_of::<ebiblia::EbFetcher>(), 4 * pointer);
    // eb_table: two uint32_t, so the cells after it start 8-byte aligned in an 8-byte aligned buffer
    assert_eq!(std::mem::size_of::<[u32; 2]>(), 8);
}

/// The `extern "system"` JNI names in `jni.rs` as "Class.method".
fn jni_exports() -> BTreeSet<String> {
    let glue = crate_file("src/jni.rs");
    glue.match_indices("Java_org_logoshub_ebiblia_")
        .map(|(at, prefix)| {
            let rest = &glue[at + prefix.len()..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let (class, method) = name.split_once('_').unwrap();
            format!("{class}.{method}")
        })
        .collect()
}

#[test]
fn the_kotlin_natives_match_the_jni_glue() {
    let kotlin = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../Android/ebiblia/src/main/kotlin/org/logoshub/ebiblia/EbNative.kt"),
    )
    .unwrap();
    // each `external fun` with the class (object) it is declared in
    let mut declared = BTreeSet::new();
    let mut class = "";
    for line in kotlin.lines() {
        let line = line.trim_start();
        for opener in ["object ", "class "] {
            if let Some(rest) = line.strip_prefix(opener) {
                class = rest.split([' ', '(', '{']).next().unwrap();
            }
        }
        if let Some(at) = line.find("external fun ") {
            let rest = &line[at + "external fun ".len()..];
            declared.insert(format!("{class}.{}", &rest[..rest.find('(').unwrap()]));
        }
    }
    assert_eq!(declared, jni_exports());

    // every C call but the buffer's, the version and the fetcher's own has its native method
    let glue = crate_file("src/jni.rs");
    let header = crate_file("include/ebiblia.h");
    for name in names_after(&header.replace("\n\t\t", " "), "\nint32_t eb_") {
        if !name.starts_with("fetch_") {
            assert!(glue.contains(&format!("eb_{name}(")), "eb_{name} has no native method");
        }
    }
}

#[test]
fn the_kotlin_constants_are_the_headers() {
    let kotlin = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../Android/ebiblia/src/main/kotlin/org/logoshub/ebiblia/EbNative.kt"),
    )
    .unwrap();
    let header = crate_file("include/ebiblia.h");
    let defined: std::collections::BTreeMap<String, i32> = header
        .lines()
        .filter_map(|l| l.strip_prefix("#define EB_"))
        .map(|l| {
            let mut parts = l.split_whitespace();
            let name = parts.next().unwrap().to_string();
            (name, parts.next().unwrap().trim_matches(['(', ')']).parse().unwrap())
        })
        .collect();
    let mut checked = 0;
    for line in kotlin.lines().map(str::trim).filter(|l| l.starts_with("const val ")) {
        let (name, value) = line["const val ".len()..].split_once(" = ").unwrap();
        assert_eq!(defined.get(name), Some(&value.parse::<i32>().unwrap()), "Eb.{name}");
        checked += 1;
    }
    assert_eq!(checked, defined.len(), "every constant of the header is in Kotlin's Eb");
}
