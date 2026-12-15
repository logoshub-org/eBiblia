// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A library as ebmodules reads it, in the format `tools/library_probe.cpp` prints SWORD's reading in, so the two can
//! be compared (`tools/parity_library.sh`, `tests/sword.rs`). Every module by name (the listed ones, then the utility
//! ones): its type, description, Unicode flag, whether it is keyed by verse, and its entries by key (a key's values in
//! the conf's order). Names, keys and values are their bytes, with `\\`, line breaks, tabs, bytes below 0x20 and from
//! 0x7f escaped (`\\xNN`), and in names and keys spaces too.

use std::fmt::Write;

use crate::Library;

fn esc(bytes: &[u8], key: bool) -> String {
    let mut out = String::new();
    for &c in bytes {
        match c {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b' ' if key => out.push_str("\\x20"),
            c if !(0x20..0x7f).contains(&c) => out.push_str(&format!("\\x{c:02x}")),
            c => out.push(c as char),
        }
    }
    if out == "-" {
        return "\\x2d".into();
    }
    out
}

pub fn dump(library: &Library) -> String {
    let mut out = String::new();
    let utility = library.names_all().into_iter().filter_map(|n| library.module(n)).filter(|m| m.is_utility());
    for (util, module) in library.all().into_iter().map(|m| (false, m)).chain(utility.map(|m| (true, m))) {
        writeln!(out, "module {}", esc(&module.conf.raw_name, true)).unwrap();
        if util {
            writeln!(out, "utility").unwrap();
        }
        writeln!(out, "type {}", module.sword_type()).unwrap();
        let description =
            module.conf.entries().iter().find(|e| e.key == "Description").map_or(&[][..], |e| &e.raw_value);
        writeln!(out, "description {}", esc(description, false)).unwrap();
        writeln!(out, "unicode {}", module.unicode() as u8).unwrap();
        writeln!(out, "versekeyed {}", module.verse_keyed() as u8).unwrap();
        let mut entries: Vec<_> = module.conf.entries().iter().collect();
        entries.sort_by(|a, b| a.raw_key.cmp(&b.raw_key)); // stable: a key's values stay in order
        for e in entries {
            writeln!(out, "entry {} {}", esc(&e.raw_key, true), esc(&e.raw_value, false)).unwrap();
        }
    }
    out
}

/// The keys asked of every module in the SwordKit comparison: each key of its conf once, in the conf's order, and one
/// it has none of.
fn swordkit_keys(module: &crate::Module) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for e in module.conf.entries() {
        if !keys.contains(&e.key.as_str()) {
            keys.push(&e.key);
        }
    }
    keys.push("NoSuchKey");
    keys
}

/// The modules compared with SwordKit 0.2.0, every one (listed and utility), as queries for the workspace's
/// `tools/swordkit_probe.cpp library`: "module <name>", then "key <key>" for each key asked.
pub fn swordkit_queries(library: &Library) -> String {
    let mut out = String::new();
    for name in library.names_all() {
        let module = library.module(name).unwrap();
        writeln!(out, "module {name}").unwrap();
        for key in swordkit_keys(module) {
            writeln!(out, "key {key}").unwrap();
        }
    }
    out
}

/// What SwordKit 0.2.0's C layer gave for each module, as ebmodules gives it, in the format of the workspace's
/// `tools/swordkit_probe.cpp library`: the flat list (unless `list` is false), and each module's facts
/// (`swx_module_info`), features (`swx_module_has_feature`, for each of `features`) and conf entries
/// (`swx_module_config_entry`; for a key the conf repeats, its other values follow on `also` lines).
pub fn swordkit_dump(library: &Library, features: &[String], list: bool) -> String {
    let text = |v: Option<&str>| v.map_or("-".to_string(), |v| esc(v.as_bytes(), false));
    let mut out = String::new();
    if list {
        for name in library.names() {
            writeln!(out, "list {}", esc(name.as_bytes(), false)).unwrap();
        }
    }
    for name in library.names_all() {
        let m = library.module(name).unwrap();
        writeln!(out, "module {}", esc(name.as_bytes(), false)).unwrap();
        writeln!(out, "source_type {}", text(m.source_type())).unwrap();
        writeln!(out, "versification {}", text(Some(m.versification()))).unwrap();
        writeln!(out, "right_to_left {}", m.right_to_left() as u8).unwrap();
        writeln!(out, "unicode {}", m.unicode() as u8).unwrap();
        writeln!(out, "osis_q_to_tick {}", m.osis_q_to_tick() as u8).unwrap();
        writeln!(out, "verse_keyed {}", m.verse_keyed() as u8).unwrap();
        writeln!(out, "greek_accents {}", m.has_feature("GreekAccents") as u8).unwrap();
        writeln!(out, "hebrew_points {}", m.has_feature("HebrewPoints") as u8).unwrap();
        writeln!(out, "cantillation {}", m.has_feature("Cantillation") as u8).unwrap();
        writeln!(out, "type {}", m.sword_type()).unwrap();
        writeln!(out, "category {}", text(m.category())).unwrap();
        writeln!(out, "description {}", text(Some(m.description()))).unwrap();
        writeln!(out, "language {}", text(m.language())).unwrap();
        writeln!(out, "version {}", text(m.version())).unwrap();
        writeln!(out, "cipher_key {}", text(m.cipher_key())).unwrap();
        for f in features {
            writeln!(out, "feature {f} {}", m.has_feature(f) as u8).unwrap();
        }
        for key in swordkit_keys(m) {
            writeln!(out, "entry {} {}", esc(key.as_bytes(), false), text(m.conf.get(key))).unwrap();
            // a key's other values: SwordKit gave one of them (SWORD's getConfigEntry), not reliably the first
            for value in m.conf.all(key).into_iter().skip(1) {
                writeln!(out, "also {} {}", esc(key.as_bytes(), false), text(Some(value))).unwrap();
            }
        }
    }
    out
}
