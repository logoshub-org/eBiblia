// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The fixtures (tests/fixtures, made by tools/make_fixtures.sh with SWORD's own tools) read as SWORD read them: every
//! compression, every block size, locked modules with their key, and what happens without the key or with a wrong one.
//! Runs anywhere, without SWORD: SWORD's reading is saved in tests/fixtures/expected.

use ebsword::parity::{compare_verses, lex_entries, lex_keys, lex_walk};
use ebsword::{Conf, Error, LexModule, VerseModule};
use std::path::{Path, PathBuf};

const KEY: &str = "TestKey-123";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn conf_path(name: &str) -> PathBuf {
    root().join("mods.d").join(format!("{}.conf", name.to_ascii_lowercase()))
}

fn expected(file: &str) -> Vec<u8> {
    std::fs::read(root().join("expected").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// A fixture's conf with its `CipherKey` line replaced (None: removed).
fn conf_with_key(name: &str, key: Option<&str>) -> Conf {
    let text = std::fs::read_to_string(conf_path(name)).unwrap();
    let mut lines: Vec<String> = text.lines().filter(|l| !l.starts_with("CipherKey=")).map(String::from).collect();
    if let Some(key) = key {
        lines.push(format!("CipherKey={key}"));
    }
    Conf::parse(&lines.join("\n"))
}

const BIBLES: [&str; 6] = ["KJVZip", "KJVBzip2", "KJVXz", "KJVLocked", "KJVRaw", "KJVRawLocked"];
const DICTIONARIES: [&str; 7] =
    ["DictRaw", "DictRaw4", "DictZip", "DictBzip2", "DictXz", "DictLocked", "DictRawLocked"];

#[test]
fn bibles_read_as_sword_reads_them() {
    for name in BIBLES {
        let mut m = VerseModule::open(&root(), &conf_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let report = compare_verses(&mut m, &expected(&format!("{name}.imp"))).unwrap();
        assert!(report.differ.is_empty(), "{report}\n{}", report.differ.join("\n"));
        // the fixture's 103 entries with text (SWORD's export keeps only those), every one the same
        assert_eq!(report.same, 103, "{report}");
    }
}

#[test]
fn a_chapter_reads() {
    let mut m = VerseModule::open(&root(), &conf_path("KJVLocked")).unwrap();
    let john = m.chapter("John", 3).unwrap();
    assert_eq!(john.entries.len(), 37);
    assert!(john.verse(16).unwrap().contains("loved"));
    let ps = m.chapter("Ps", 117).unwrap();
    assert!(ps.verse(2).unwrap().starts_with("<w lemma=\"strong:H02617\">For his merciful</w>"));
}

#[test]
fn dictionaries_read_as_sword_reads_them() {
    let lookups = std::fs::read_to_string(root().join("src/lookups.txt")).unwrap();
    for name in DICTIONARIES {
        let open = || LexModule::open(&root(), &conf_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        assert_eq!(lex_walk(&mut open()).unwrap(), text(expected(&format!("{name}.walk"))), "{name} walk");
        assert_eq!(lex_keys(&mut open()).unwrap(), text(expected(&format!("{name}.keys"))), "{name} keys");
        assert_eq!(lex_entries(&mut open(), &lookups), text(expected(&format!("{name}.entries"))), "{name} entries");
    }
}

#[test]
fn a_locked_module_without_its_key() {
    // offered locked: `CipherKey=` with no value until the user enters one
    for name in ["KJVLocked", "KJVRawLocked"] {
        assert!(matches!(VerseModule::open_conf(&root(), conf_with_key(name, Some(""))), Err(Error::Locked)), "{name}");
    }
    for name in ["DictLocked", "DictRawLocked"] {
        assert!(matches!(LexModule::open_conf(&root(), conf_with_key(name, Some(""))), Err(Error::Locked)), "{name}");
    }
}

#[test]
fn a_wrong_key() {
    // compressed: the block does not decompress, so the wrong key is known
    let mut m = VerseModule::open_conf(&root(), conf_with_key("KJVLocked", Some("WrongKey-456"))).unwrap();
    assert!(matches!(m.chapter("John", 3), Err(Error::WrongKey)));
    let mut d = LexModule::open_conf(&root(), conf_with_key("DictLocked", Some("WrongKey-456"))).unwrap();
    assert!(matches!(d.entry("G0007"), Err(Error::WrongKey)));
    // uncompressed: nothing to tell it by; the text is not the text
    let mut m = VerseModule::open_conf(&root(), conf_with_key("KJVRawLocked", Some("WrongKey-456"))).unwrap();
    assert!(!m.chapter("John", 3).unwrap().verse(16).unwrap_or("").contains("loved"));
    // and the right key, given as the app would give it
    let mut m = VerseModule::open_conf(&root(), conf_with_key("KJVRawLocked", Some(KEY))).unwrap();
    assert!(m.chapter("John", 3).unwrap().verse(16).unwrap().contains("loved"));
}

#[test]
fn a_locked_module_without_a_cipher_key_line_is_not_read_as_plain() {
    // the same files without `CipherKey`: compressed, they do not decompress
    let mut m = VerseModule::open_conf(&root(), conf_with_key("KJVLocked", None)).unwrap();
    assert!(matches!(m.chapter("John", 3), Err(Error::Corrupt(_))));
}

#[test]
fn lzss_is_refused() {
    let text = std::fs::read_to_string(conf_path("KJVZip")).unwrap().replace("CompressType=ZIP", "CompressType=LZSS");
    assert!(matches!(VerseModule::open_conf(&root(), Conf::parse(&text)), Err(Error::Unsupported(_))));
}

/// Whether ebsword opens a module, as ebmodules's `Module::support` says before installing it.
fn opens(conf: Conf) -> bool {
    let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
    match driver.as_str() {
        "rawld" | "rawld4" | "zld" => LexModule::open_conf(&root(), conf).is_ok(),
        _ => VerseModule::open_conf(&root(), conf).is_ok(),
    }
}

#[test]
fn the_library_says_what_this_reader_opens() {
    let library = ebmodules::Library::open(&root()).unwrap();
    let mut seen = 0;
    for name in BIBLES.iter().chain(DICTIONARIES.iter()) {
        let module = library.module(name).unwrap_or_else(|| panic!("{name} not in the library"));
        assert_eq!(module.support(Some(&root())).is_ok(), opens(module.conf.clone()), "{name}");
        // and with each thing ebsword refuses
        let text = std::fs::read_to_string(conf_path(name)).unwrap();
        for (from, to) in [
            ("ModDrv=zText", "ModDrv=zText4"),
            ("ModDrv=zText", "ModDrv=RawGenBook"),
            ("ModDrv=RawText", "ModDrv=RawText4"),
            ("ModDrv=zLD", "ModDrv=RawGenBook"),
            ("CompressType=ZIP", "CompressType=LZSS"),
            ("CompressType=BZIP2", "CompressType=LZSS"),
            ("Encoding=UTF-8", "Encoding=UTF-16"),
        ] {
            if !text.contains(from) {
                continue;
            }
            let conf = Conf::parse(&text.replace(from, to));
            let refused = ebmodules::Module::from_conf(conf.clone()).is_none_or(|m| m.support(Some(&root())).is_err());
            assert!(refused, "{name} with {to}: the library would install it");
            assert!(!opens(conf), "{name} with {to}: ebsword opens it");
            seen += 1;
        }
    }
    assert!(seen > 13);
}
