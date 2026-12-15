// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A dictionary, in the formats `sword_probe` prints SWORD's (newlines and tabs escaped):
//!   --walk     every entry as SWORD steps through them: key, a tab, text
//!   --keys     the keys as SwordKit lists them
//!   --entries  each key read from stdin as SwordKit's swx_read_entry finds it: asked, found key or "-", text
//!
//! usage: lexdump <module root> <conf> --walk | --keys | --entries

use ebsword::parity::{lex_entries, lex_keys, lex_walk};
use ebsword::LexModule;
use std::io::{Read, Write};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: lexdump <module root> <conf> --walk | --keys | --entries");
        std::process::exit(2);
    }
    let mut m = LexModule::open(Path::new(&args[1]), Path::new(&args[2])).unwrap_or_else(|e| {
        eprintln!("cannot open: {e}");
        std::process::exit(1)
    });
    let out = match args[3].as_str() {
        "--walk" => lex_walk(&mut m).expect("walk"),
        "--keys" => lex_keys(&mut m).expect("keys"),
        "--entries" => {
            let mut lookups = String::new();
            std::io::stdin().read_to_string(&mut lookups).expect("stdin");
            lex_entries(&mut m, &lookups)
        }
        _ => {
            eprintln!("unknown mode {}", args[3]);
            std::process::exit(2);
        }
    };
    std::io::stdout().write_all(out.as_bytes()).expect("stdout");
}
