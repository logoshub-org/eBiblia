// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The text's rules over one module or USFM Bible, as `tests/corpus.rs` checks them against the corpus's `.rules.gz`:
//! a line per text with each rule's hash (`tests/support/rules.rs`), or with `--full <book> <n> <variant>` that text's
//! every dump, each under "## <rule>", to set beside the Swift's (`tools/save_rules.sh --full`) where a line differs.
//!
//! usage: rules_parity <module root> <conf> [--full <book> <n> <variant>]
//!        rules_parity --usfm <folder or zip's unpacked folder> <name> [--full <book> <n> <variant>]

#[path = "../tests/support/mod.rs"]
mod support;

use ebtext::ScriptureText;
use std::io::Write;
use std::path::Path;
use support::rules::{self, SwordWork};
use support::{each_unit, sword_facts, Unread};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let usfm = args.get(1).map(String::as_str) == Some("--usfm");
    let at = if usfm { 4 } else { 3 };
    if args.len() != at && !(args.len() == at + 4 && args[at] == "--full") {
        eprintln!("usage: rules_parity <module root> <conf> [--full <book> <n> <variant>]");
        eprintln!("       rules_parity --usfm <folder> <name> [--full <book> <n> <variant>]");
        std::process::exit(2);
    }
    let full: Option<(String, usize, String)> = (args.len() == at + 4)
        .then(|| (args[at + 1].clone(), args[at + 2].parse().expect("a number"), args[at + 3].clone()));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut each = |book: &str, n: usize, variant: &str, text: Option<&ScriptureText>| match &full {
        Some((b, c, v)) if b == book && *c == n && v == variant => {
            let dumps = text.map_or("none\n".to_string(), rules::full);
            out.write_all(dumps.as_bytes()).unwrap();
        }
        Some(_) => {}
        None => out.write_all(rules::line(book, n, variant, text).as_bytes()).unwrap(),
    };
    if usfm {
        if rules::each_usfm_text(Path::new(&args[2]), &args[3], &mut each).is_none() {
            eprintln!("no books");
            std::process::exit(3);
        }
        return;
    }
    let conf = ebsword::Conf::read(Path::new(&args[2])).expect("conf");
    let module = sword_facts(&conf);
    let work = SwordWork::of(&conf, module.facts);
    let read = each_unit(
        Path::new(&args[1]),
        conf,
        &module,
        |_, _| true,
        |book, n, _, entries| {
            let texts =
                if book == "entry" { work.entry_texts(entries[0].1) } else { work.chapter_texts(book, n, entries) };
            for (variant, text) in texts {
                each(book, n, &variant, text.as_ref());
            }
        },
    );
    if let Err(Unread::Refused(e) | Unread::Failed(e)) = read {
        eprintln!("{e}");
        std::process::exit(3);
    }
}
