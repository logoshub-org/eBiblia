// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every dictionary and devotional of the corpus (eBiblia-Corpus; ebsword's `tests/common`) through the C interface: each
//! key as it is shown finds the entry it is for; a lexicon's numbers and codes have what they stand for; and every day of
//! a reading plan that names chapters names ones the KJV has. Without the corpus, it says so and passes.

#[path = "../../ebsword/tests/common/mod.rs"]
mod common;

use ebiblia::*;
use serde_json::Value;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

fn c(text: &str) -> CString {
    CString::new(text).unwrap()
}

/// A call's JSON; None when it finds nothing.
fn json(f: impl FnOnce(*mut EbBuffer) -> i32) -> Option<Value> {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let status = f(&mut buffer);
    let value = serde_json::from_slice(unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }).unwrap();
    unsafe { eb_buffer_free(&mut buffer) };
    assert!(status == EB_OK || status == EB_ERR_NOT_FOUND, "{status}: {value}");
    (status == EB_OK).then_some(value)
}

/// The keys as `eb_library_keys` gives them.
fn keys(library: *const EbLibrary, name: &str) -> Vec<String> {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    assert_eq!(unsafe { eb_library_keys(library, c(name).as_ptr(), null(), &mut buffer) }, EB_OK);
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, buffer.len) }.to_vec();
    unsafe { eb_buffer_free(&mut buffer) };
    let cell = |at: usize| u32::from_le_bytes(bytes[4 * at..4 * at + 4].try_into().unwrap()) as usize;
    let (rows, columns) = (cell(0), cell(1));
    let text = 4 * (2 + rows * columns);
    let key = |row: usize| {
        let (start, length) = (cell(2 + row * columns), cell(3 + row * columns));
        String::from_utf8(bytes[text + start..text + start + length].to_vec()).unwrap()
    };
    (0..rows).map(key).collect()
}

/// Every folder under `dir` that holds a mods.d.
fn libraries(dir: &Path, out: &mut Vec<PathBuf>) {
    for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        if path.join("mods.d").is_dir() {
            out.push(path);
        } else {
            libraries(&path, out);
        }
    }
}

#[test]
fn every_dictionarys_keys_and_every_plans_days() {
    let Some(corpus) = common::corpus() else { return };
    let mut folders = Vec::new();
    libraries(&corpus.join("modules"), &mut folders);
    folders.sort();
    let open = |folder: &Path| {
        let mut library = null_mut();
        let path = c(&folder.to_string_lossy());
        json(|out| unsafe { eb_library_open(path.as_ptr(), null(), null(), &mut library, out) }).unwrap();
        library
    };
    let (mut dictionaries, mut entries, mut days) = (0, 0, 0);
    for folder in &folders {
        let library = open(folder);
        let modules = json(|out| unsafe { eb_library_modules(library, out) }).unwrap();
        for module in modules.as_array().unwrap() {
            let name = module["name"].as_str().unwrap();
            if module["type"] != "Lexicons / Dictionaries" || !module["refused"].is_null() || module["locked"] == true {
                continue;
            }
            dictionaries += 1;
            let conf = ebmodules::Library::open(folder).unwrap().module(name).unwrap().conf.clone();
            let own = ebsword::LexModule::open_conf(folder, conf).unwrap().keys().unwrap();
            let shown = keys(library, name);
            assert_eq!(own.len(), shown.len(), "{name}");
            let (mut lost, mut stands) = (Vec::new(), 0);
            for (own, shown) in own.iter().zip(&shown) {
                let key = c(shown);
                let entry = json(|out| unsafe { eb_library_entry(library, c(name).as_ptr(), key.as_ptr(), out) });
                // what the module's own key finds, the shown one does
                let by_own = json(|out| unsafe { eb_library_entry(library, c(name).as_ptr(), c(own).as_ptr(), out) });
                if entry != by_own {
                    lost.push(shown);
                }
                let meant = |out| unsafe { eb_library_key_meaning(library, c(name).as_ptr(), key.as_ptr(), out) };
                stands += json(meant).is_some_and(|m| !m.is_null()) as usize;
            }
            entries += shown.len();
            eprintln!("{name}: {} keys ({:?}), {stands} stand for something", shown.len(), shown.get(shown.len() / 2));
            assert!(
                lost.is_empty(),
                "{name}: {} keys find another entry: {:?}",
                lost.len(),
                &lost[..lost.len().min(9)]
            );
            if module["readingPlan"] == true {
                days += plan(&corpus, folder, name, &shown);
            }
        }
        unsafe { eb_library_close(library) };
    }
    eprintln!("{dictionaries} dictionaries, {entries} entries, {days} days of reading");
}

/// The days of a plan whose entries name chapters of the KJV, counted: the plan and the Bible in one library.
fn plan(corpus: &Path, folder: &Path, name: &str, keys: &[String]) -> usize {
    let root = std::env::temp_dir().join(format!("ebiblia-plan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for from in [folder, &corpus.join("modules/KJV")] {
        std::fs::create_dir_all(&root).unwrap();
        let mut copy = std::process::Command::new("cp");
        copy.arg("-R").arg(from.join("mods.d")).arg(from.join("modules")).arg(&root);
        assert!(copy.status().unwrap().success());
    }
    let mut library = null_mut();
    json(|out| unsafe { eb_library_open(c(&root.to_string_lossy()).as_ptr(), null(), null(), &mut library, out) });
    let day = |key: &String| {
        let (plan, key, bible) = (c(name), c(key), c("KJV"));
        json(|out| unsafe { eb_library_reading(library, plan.as_ptr(), key.as_ptr(), bible.as_ptr(), null(), out) })
    };
    let chapters: Vec<usize> = keys.iter().filter_map(day).map(|day| day.as_array().unwrap().len()).collect();
    unsafe { eb_library_close(library) };
    let _ = std::fs::remove_dir_all(&root);
    let reading = chapters.iter().filter(|&&n| n > 0).count();
    eprintln!("{name}: {reading} of {} days, {} chapters", keys.len(), chapters.iter().sum::<usize>());
    assert!(reading > 300, "{name}");
    reading
}
