// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One chapter, an entry a line: verse, a tab, the text (newlines as \n); as `sword_probe --chapter` prints SWORD's.
//! With --links, a linked entry is marked "(link)" after its verse number.
//!
//! usage: chapter <module root> <conf> <OSIS book> <chapter> [--links]

use ebsword::VerseModule;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("usage: chapter <module root> <conf> <OSIS book> <chapter> [--links]");
        std::process::exit(2);
    }
    let mut module = VerseModule::open(Path::new(&args[1]), Path::new(&args[2])).expect("open");
    let chapter = module.chapter(&args[3], args[4].parse().expect("chapter number")).expect("chapter");
    let links = args.get(5).map(String::as_str) == Some("--links");
    for e in &chapter.entries {
        let text = &chapter.text[e.start as usize..(e.start + e.len) as usize];
        let mark = if links && e.linked { " (link)" } else { "" };
        println!("{}{mark}\t{}", e.verse, text.replace('\n', "\\n"));
    }
}
