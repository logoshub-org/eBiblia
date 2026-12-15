// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Compares every index entry this crate reads with SWORD's, as `mod2imp` exports them (raw, in index order).
//!
//! usage: parity <module root> <conf> <mod2imp output>
//!   SWORD_PATH=<module root> mod2imp <Module> > module.imp

use ebsword::parity::compare_verses;
use ebsword::VerseModule;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: parity <module root> <conf> <mod2imp output>");
        std::process::exit(2);
    }
    let mut module = VerseModule::open(Path::new(&args[1]), Path::new(&args[2])).unwrap_or_else(|e| {
        eprintln!("cannot open: {e}");
        std::process::exit(1)
    });
    let imp = std::fs::read(&args[3]).expect("cannot read the mod2imp output");
    let report = compare_verses(&mut module, &imp).unwrap_or_else(|e| {
        eprintln!("cannot read: {e}");
        std::process::exit(1)
    });
    println!("{report}");
    for d in report.differ.iter().take(10) {
        println!("{d}");
    }
    std::process::exit(if report.differ.is_empty() { 0 } else { 1 });
}
