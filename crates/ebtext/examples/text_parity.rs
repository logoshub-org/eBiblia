// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One module through ebtext, for the checks. Reads the module with ebsword (a dev-dependency: this tool is never part
//! of the library), writes its raw entries (the fixtures' `.raw`, `tools/make_fixtures.sh`), and prints a line per
//! chapter, as `tests/corpus.rs` saves them, "book TAB chapter TAB hash", or for a dictionary per entry,
//! "entry TAB n TAB hash" (n from 1, in the order SWORD walks them): the hash (FNV-1a) of the dump (`ebtext::dump`)
//! of the text parsed once and presented two ways (`tests/support`):
//!  - a Bible's or commentary's chapter: parsed as the apps' reader parses it (`ebtext::parse_chapter`), presented
//!    with the reader's default options and with the words alone;
//!  - a dictionary's entry: parsed as the apps' study pages parse it (PocketSword's `EBStudyResolver.parse`: TEI with the
//!    module's name, OSIS and GBF as one entry, ThML and plain text as they are), presented as they present it (the
//!    display options all off; accents and points kept, as ebtext does not take them out) and with the words alone.
//!
//! With `--full <book> <chapter>` (or `--full entry <n>`), prints that one's dump instead. With `--verses` (a Bible or
//! commentary), prints each verse of the versification as the search reads it instead, "Book chapter:verse TAB text"
//! (`ebtext::verse_texts` of the words alone, the parts of a verse joined by a space, text escaped), or "-" for a
//! verse with no text (an entry left out as empty or repeated), then a tab and the text of its notes, and a tab and its
//! psalm title's text (the title before it), and a tab and its headings' text (those before it, or in it), for
//! comparing with
//! SWORD's stripped text and search (`tools/parity_stripped.sh`, ebsearch's `tools/parity_search.sh`). With `--nonempty`, only the chapters with text are written and printed (for fixtures).
//!
//! With `--usfm <folder>`, every chapter of the USFM Bible in the folder (`ebtext::usfm`).
//!
//! usage: text_parity <module root> <conf> <raw entries out> [--full <book> <chapter> | --verses | --nonempty]
//!        text_parity --usfm <folder> [--full <OSIS book> <chapter>]
//! Exit status 3: a module ebsword does not read.

#[path = "../tests/support/mod.rs"]
mod support;

use ebtext::{dump, parse_chapter, verse_texts, Presentation};
use std::io::Write;
use std::path::Path;
use support::{dumped, each_unit, each_usfm_chapter, hash_line, sword_facts, Kind, RawModule, Unread};

/// `--usfm <folder> [--full <OSIS book> <chapter>]`: every chapter of a USFM Bible.
fn usfm(args: &[String]) {
    let full = (args.len() == 6).then(|| (args[4].clone(), args[5].parse::<u32>().expect("chapter number")));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let wanted = |book: &str, chapter: u32| full.as_ref().is_none_or(|(b, c)| b == book && *c == chapter);
    let read = each_usfm_chapter(Path::new(&args[2]), wanted, |book, chapter, d| {
        let line = if full.is_some() { d } else { hash_line(book, chapter, &d) };
        out.write_all(line.as_bytes()).unwrap();
    });
    if read.is_none() {
        eprintln!("no books");
        std::process::exit(3)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--usfm") && (args.len() == 3 || args.len() == 6) {
        return usfm(&args);
    }
    let flag = args.get(4).map(String::as_str);
    let valid = match args.len() {
        4 => true,
        5 => matches!(flag, Some("--verses") | Some("--nonempty")),
        7 => flag == Some("--full"),
        _ => false,
    };
    if !valid {
        eprintln!("usage: text_parity <module root> <conf> <raw entries out> [--full <book> <chapter> | --verses | --nonempty]");
        std::process::exit(2);
    }
    let full = (args.len() == 7).then(|| (args[5].clone(), args[6].parse::<usize>().expect("number")));
    let wanted = |book: &str, n: usize| full.as_ref().is_none_or(|(b, c)| b == book && *c == n);
    let verses = flag == Some("--verses");
    let nonempty = flag == Some("--nonempty");
    let (root, conf_path) = (Path::new(&args[1]), Path::new(&args[2]));
    let conf = ebsword::Conf::read(conf_path).expect("conf");
    let module = sword_facts(&conf);
    let (name, facts, kind) = (module.name.clone(), module.facts, module.kind);
    let mut raw = std::io::BufWriter::new(std::fs::File::create(&args[3]).expect("raw entries file"));
    raw.write_all(module.header().as_bytes()).unwrap();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let read = each_unit(root, conf, &module, wanted, |book, chapter, verse_count, entries| {
        if nonempty && kind != Kind::Dictionary && entries.iter().all(|(_, t)| t.is_empty()) {
            return;
        }
        if verses {
            let parsed = parse_chapter(entries, facts, kind == Kind::Commentary);
            // each verse's notes, by where their markers are
            let mut notes: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
            if let Some(p) = &parsed {
                for span in &p.full.spans {
                    let ebtext::Attribute::Footnote(id) = &span.attribute else { continue };
                    let at = p.full.verses.partition_point(|v| v.start <= span.start);
                    let (Some(range), Some(note)) =
                        (at.checked_sub(1).map(|i| &p.full.verses[i]), p.full.notes.iter().find(|n| &n.id == id))
                    else {
                        continue;
                    };
                    let text = notes.entry(range.verse).or_default();
                    text.push(' ');
                    text.push_str(&note.text);
                }
            }
            // each verse's headings (the text the Headings option shows), with the verse that follows them
            let mut headings: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
            if let Some(p) = &parsed {
                let units: Vec<u16> = p.full.text.encode_utf16().collect();
                for gate in p.gates.iter().filter(|g| g.kind == ebtext::GateKind::Heading) {
                    let end = gate.start + gate.length;
                    let Some(range) = p.full.verses.iter().find(|v| v.start + v.length > gate.start || v.start >= end)
                    else {
                        continue;
                    };
                    let text = String::from_utf16_lossy(&units[gate.start..end.min(units.len())]);
                    let entry = headings.entry(range.verse).or_default();
                    entry.push(' ');
                    entry.push_str(text.trim());
                }
            }
            let texts = parsed.map(|p| verse_texts(&p.present(&Presentation::words_only()))).unwrap_or_default();
            for verse in 1..=verse_count {
                let parts: Vec<&str> =
                    texts.iter().filter(|t| t.verse == verse && !t.title).map(|t| t.text.as_str()).collect();
                let text = if parts.is_empty() { "-".to_string() } else { dump::escaped(&parts.join(" ")) };
                let note = notes.get(&verse).map(|n| dump::escaped(n.trim())).unwrap_or_default();
                let title: Vec<&str> =
                    texts.iter().filter(|t| t.verse == verse && t.title).map(|t| t.text.as_str()).collect();
                let heading = headings.get(&verse).map(|h| dump::escaped(h.trim())).unwrap_or_default();
                println!("{} {chapter}:{verse}\t{text}\t{note}\t{}\t{heading}", book, dump::escaped(&title.join(" ")));
            }
            return;
        }
        raw.write_all(&RawModule::unit(book, chapter, entries)).unwrap();
        let d = dumped(&name, facts, kind, entries);
        let line = if full.is_some() { d } else { hash_line(book, chapter, &d) };
        out.write_all(line.as_bytes()).unwrap();
    });
    match read {
        Ok(()) => {}
        Err(Unread::Refused(e)) => {
            eprintln!("{e}");
            std::process::exit(3)
        }
        Err(Unread::Failed(e)) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}
