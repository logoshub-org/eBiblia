// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! `librarydump <library folder>`: the library as ebmodules reads it, in the format of `tools/library_probe.cpp`
//! (`ebmodules::parity::dump`), to compare with SWORD's reading.

use std::io::Write;
use std::path::Path;

use ebmodules::{parity, Library};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("usage: librarydump <library folder>");
        std::process::exit(2);
    }
    let library = Library::open(Path::new(&args[1])).unwrap_or_else(|e| {
        eprintln!("{}: {e}", args[1]);
        std::process::exit(1);
    });
    std::io::stdout().lock().write_all(parity::dump(&library).as_bytes()).unwrap();
}
