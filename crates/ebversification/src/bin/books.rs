// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `books <locale> <versification>`: a system's books with their names and preferred abbreviations in a locale, as
//! `tools/ref_probe.cpp --books` prints SWORD's: "book <OSIS id> <name>\t<abbreviation>".
//!
//! `books --swordkit <language> <versification> ...`: what SwordKit 0.2.0's versification calls gave, in the format of
//! the workspace's `tools/swordkit_probe.cpp books`: the locale chosen for the language, the systems, and each system's
//! books with their testaments, names, verse counts and English names.

use ebversification::canon::SYSTEMS;
use ebversification::{system, Locale, Testament};

fn esc(text: &str) -> String {
    let mut out = String::new();
    for &c in text.as_bytes() {
        match c {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            c if !(0x20..0x7f).contains(&c) => out.push_str(&format!("\\x{c:02x}")),
            c => out.push(c as char),
        }
    }
    out
}

fn swordkit(language: &str, systems: &[String]) {
    let locale = Locale::choose([language]);
    println!("locale {}", locale.name);
    let mut names: Vec<&str> = SYSTEMS.iter().map(|s| s.name).collect();
    names.sort();
    println!("systems {}", names.join(" "));
    for name in systems {
        println!("system {name}");
        // a name SWORD does not know gives the KJV, as swx_versification_books did
        let system = system(Some(name)).or_else(|| system(None)).unwrap();
        for book in system.books {
            let local = locale.book_name(book);
            println!("book {} {} {}", book.osis, (book.testament == Testament::New) as u8, esc(local));
            let counts: Vec<String> = book.verse_counts.iter().map(u8::to_string).collect();
            println!("verses {} {}", book.osis, counts.join(" "));
            println!("english {} {}", book.osis, esc(locale.english_name(local).unwrap_or(local)));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--swordkit" {
        swordkit(&args[2], &args[3..]);
        return;
    }
    if args.len() != 3 {
        eprintln!("usage: books <locale> <versification> | books --swordkit <language> <versification> ...");
        std::process::exit(2);
    }
    let locale = Locale::named(&args[1]).unwrap_or_else(|| {
        eprintln!("no locale {}", args[1]);
        std::process::exit(1);
    });
    let system = system(Some(&args[2])).unwrap_or_else(|| {
        eprintln!("no versification {}", args[2]);
        std::process::exit(1);
    });
    for book in system.books {
        println!("book {} {}\t{}", book.osis, locale.book_name(book), locale.book_abbrev(book));
    }
}
