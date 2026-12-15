// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Times chapter reads: Psalm 119 cold (the module opened and Psalms decompressed) and warm (Psalms cached), every
//! chapter of Psalms in order, and every chapter of the Bible in order.
//!
//! usage: bench <module root> <conf>

use ebsword::VerseModule;
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: bench <module root> <conf>");
        std::process::exit(2);
    }
    let (root, conf) = (Path::new(&args[1]), Path::new(&args[2]));

    let t = Instant::now();
    let mut module = VerseModule::open(root, conf).expect("open");
    let opened = t.elapsed();
    let t = Instant::now();
    let psalm = module.chapter("Ps", 119).expect("Ps 119");
    let cold = t.elapsed();
    println!("{} ({}): opened in {:.3} ms", module.conf.name, module.system.name, ms(opened));
    println!(
        "Psalm 119 cold: {:.3} ms ({} entries, {} bytes, {} decompression)",
        ms(cold),
        psalm.entries.len(),
        psalm.text.len(),
        module.decompressions
    );

    let runs = 1000;
    let t = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(module.chapter("Ps", 119).expect("Ps 119"));
    }
    println!("Psalm 119 warm: {:.4} ms (mean of {runs})", ms(t.elapsed()) / runs as f64);

    let before = module.decompressions;
    let t = Instant::now();
    for c in 1..=150 {
        std::hint::black_box(module.chapter("Ps", c).expect("Ps"));
    }
    println!("Psalms 1-150 in order: {:.3} ms ({} decompressions)", ms(t.elapsed()), module.decompressions - before);

    let mut module = VerseModule::open(root, conf).expect("open");
    let (mut chapters, mut bytes) = (0, 0);
    let t = Instant::now();
    for book in module.system.books {
        for c in 1..=book.chapters() {
            match module.chapter_of(book, c) {
                Ok(ch) => {
                    chapters += 1;
                    bytes += ch.text.len();
                }
                Err(e) => eprintln!("{} {c}: {e}", book.osis),
            }
        }
    }
    println!(
        "Whole Bible, opened fresh: {chapters} chapters, {:.1} MB of text in {:.1} ms ({} decompressions)",
        bytes as f64 / 1e6,
        ms(t.elapsed()),
        module.decompressions
    );
}

fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}
