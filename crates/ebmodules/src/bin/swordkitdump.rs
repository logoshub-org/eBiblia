// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `swordkitdump --queries <library folder>`: the queries for the workspace's `tools/swordkit_probe.cpp library`.
//! `swordkitdump [--no-list] <library folder> <features file>`: what SwordKit 0.2.0's C layer gave for the library, as
//! ebmodules gives it, in the probe's format (`ebmodules::parity::swordkit_dump`).

use std::io::Write;
use std::path::Path;

use ebmodules::{parity, Library};

fn open(folder: &str) -> Library {
    Library::open(Path::new(folder)).unwrap_or_else(|e| {
        eprintln!("{folder}: {e}");
        std::process::exit(1);
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = std::io::stdout().lock();
    if args.len() == 2 && args[0] == "--queries" {
        stdout.write_all(parity::swordkit_queries(&open(&args[1])).as_bytes()).unwrap();
        return;
    }
    let list = !(args.first().map(String::as_str) == Some("--no-list"));
    if !list {
        args.remove(0);
    }
    if args.len() != 2 {
        eprintln!("usage: swordkitdump --queries <library folder> | swordkitdump [--no-list] <library folder> <features file>");
        std::process::exit(2);
    }
    let features: Vec<String> = std::fs::read_to_string(&args[1])
        .unwrap_or_else(|e| {
            eprintln!("{}: {e}", args[1]);
            std::process::exit(1);
        })
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    stdout.write_all(parity::swordkit_dump(&open(&args[0]), &features, list).as_bytes()).unwrap();
}
