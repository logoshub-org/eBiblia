// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `refs [--sword] [--osis] <locale> <versification> < references`: each line's verses as ebversification reads them
//! (with `--sword`, as SWORD does, its accidents included), in the format of `tools/ref_probe.cpp` (without its `osis`
//! lines): "ref <line>", then "verse <book> <chapter>:<verse>" each, or with `--osis` "verse <OSIS id>".

use std::io::{BufRead, Write};

use ebversification::reference::verses_as_sword;
use ebversification::{system, verses, Locale};

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let sword = args.get(1).map(String::as_str) == Some("--sword");
    if sword {
        args.remove(1);
    }
    let osis = args.get(1).map(String::as_str) == Some("--osis");
    if osis {
        args.remove(1);
    }
    if args.len() != 3 {
        eprintln!("usage: refs [--sword] [--osis] <locale> <versification> < references");
        std::process::exit(2);
    }
    let locale = Locale::named(&args[1]).expect("no such locale");
    let system = system(Some(&args[2])).expect("no such versification");
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        writeln!(out, "ref {line}").unwrap();
        let found = if sword { verses_as_sword(&line, system, locale) } else { verses(&line, system, locale) };
        for v in found {
            let text = if osis { v.osis(system) } else { v.text(system, locale) };
            writeln!(out, "verse {text}").unwrap();
        }
    }
}
