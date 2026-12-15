// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One module or USFM Bible through the library as the apps get it, for saving ScriptureViewer 0.6.0's answers to the
//! text's rules (`tools/save_rules.sh`): every chapter (or dictionary entry) parsed, presented for four sets of the
//! reader's options and encoded, as `eb_library_text` and `eb_library_entry_text` do (the same functions:
//! `parse_chapter`, `entry_text`, `Presentation::for_options`, the identity), and for a Bible or commentary each
//! chapter's first verse quoted, as `eb_library_verse_text` does (variants `quote-<name>`).
//!
//! The option sets (`VARIANTS`): the reader's defaults (headings, notes, red letter, every mark kept); everything on;
//! everything on but the marks (accents and points taken out where the conf declares them); everything off (the study
//! pages' call).
//!
//! Writes the encoded file: per chapter or entry and option set, a line "book TAB n TAB variant TAB length" and that
//! many bytes and a line end (length "none" when there is no text). Prints, for each, "book TAB n TAB variant TAB hash",
//! the hash (FNV-1a) of ebtext's dump of the text (`ebtext::dump::text`, its identity included), or "none";
//! `tools/rules_probe.swift` reads the encoded file. With `--full <book> <n> <variant>`, prints that one's dump instead.
//!
//! usage: decoder_parity <module root> <conf> <encoded out> [--full <book> <n> <variant>]
//!        decoder_parity --usfm <folder> <encoded out> [--full <book> <n> <variant>]
//! A Bible is named as installed: its folder's name without a trailing `_usfm`. Exit status 3: a module ebsword does
//! not read.

use ebsword::{LexModule, VerseModule};
use ebtext::present::option;
use ebtext::{
    dump, encoded, entry_text, parse_chapter, quoted_verse, ModuleFacts, PassageIdentity, Presentation, Profile,
    ScriptureText, SourceType,
};
use std::io::Write;
use std::path::Path;

/// The option sets, by name.
const VARIANTS: [(&str, u32); 4] = [
    (
        "defaults",
        option::HEADINGS
            | option::FOOTNOTES
            | option::CROSS_REFERENCES
            | option::RED_LETTER
            | option::GREEK_ACCENTS
            | option::HEBREW_POINTS
            | option::CANTILLATION,
    ),
    ("all", 0x3FF),
    ("marks", 0x3FF & !(option::GREEK_ACCENTS | option::HEBREW_POINTS | option::CANTILLATION)),
    ("none", 0),
];

/// The marks a USFM Bible declares, as `eb_library_text` takes them: all.
const USFM_DECLARES: [bool; 3] = [true, true, true];

/// Where the records go, and which one is dumped in full.
struct Out {
    encoded: std::io::BufWriter<std::fs::File>,
    printed: std::io::BufWriter<std::io::StdoutLock<'static>>,
    full: Option<(String, usize, String)>,
}

impl Out {
    fn new(path: &str, args: &[String]) -> Out {
        let full = args
            .iter()
            .position(|a| a == "--full")
            .map(|at| (args[at + 1].clone(), args[at + 2].parse().expect("number"), args[at + 3].clone()));
        Out {
            encoded: std::io::BufWriter::new(std::fs::File::create(path).expect("encoded file")),
            printed: std::io::BufWriter::new(std::io::stdout().lock()),
            full,
        }
    }

    /// One chapter's or entry's text for one option set.
    fn record(&mut self, book: &str, n: usize, variant: &str, text: Option<ScriptureText>) {
        let dumped = text.as_ref().map(dump::text);
        if let Some((b, c, v)) = &self.full {
            if b == book && *c == n && v == variant {
                self.printed.write_all(dumped.as_deref().unwrap_or("none\n").as_bytes()).unwrap();
            }
            return;
        }
        let hash = dumped.as_deref().map_or("none".to_string(), |d| format!("{:016x}", dump::fnv(d)));
        writeln!(self.printed, "{book}\t{n}\t{variant}\t{hash}").unwrap();
        match text {
            None => writeln!(self.encoded, "{book}\t{n}\t{variant}\tnone").unwrap(),
            Some(text) => {
                let bytes = encoded::encode(&text);
                writeln!(self.encoded, "{book}\t{n}\t{variant}\t{}", bytes.len()).unwrap();
                self.encoded.write_all(&bytes).unwrap();
                self.encoded.write_all(b"\n").unwrap();
            }
        }
    }
}

/// ebmodules's `Module::has_feature`: a `Feature`, or a `GlobalOptionFilter` naming it after a markup's prefix.
fn has_feature(conf: &ebsword::Conf, feature: &str) -> bool {
    conf.all("Feature").contains(&feature)
        || conf
            .all("GlobalOptionFilter")
            .iter()
            .any(|f| ["GBF", "ThML", "UTF8", "OSIS", ""].iter().any(|p| f.strip_prefix(p) == Some(feature)))
}

fn is_blank(text: &str) -> bool {
    text.chars().all(|c| ebtext::unicode::is_white_space_or_newline(c as u32))
}

/// `--usfm <folder> <encoded out>`.
fn usfm(args: &[String]) {
    let folder = Path::new(&args[2]);
    let Some(bible) = ebtext::usfm::Bible::open(folder) else {
        eprintln!("no books");
        std::process::exit(3)
    };
    let folder_name = folder.file_name().unwrap().to_string_lossy().to_string();
    let name = match folder_name.to_lowercase().strip_suffix("_usfm") {
        Some(_) => folder_name[..folder_name.len() - 5].to_string(),
        None => folder_name.clone(),
    };
    let versification = bible.versification(None);
    let mut out = Out::new(&args[3], args);
    for file in &bible.books {
        let book = bible.book(file);
        for &chapter in &file.chapters {
            let parsed = book.as_ref().and_then(|b| b.chapter(chapter)).map(|mut parsed| {
                parsed.full.identity = Some(PassageIdentity {
                    work: name.clone(),
                    versification: versification.name.into(),
                    book: file.book.osis.to_string(),
                    chapter: Some(chapter),
                });
                parsed
            });
            for (variant, bits) in VARIANTS {
                let text = parsed.as_ref().map(|p| p.present(&Presentation::for_options(bits, USFM_DECLARES)));
                out.record(file.book.osis, chapter as usize, variant, text);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rest = |at: usize| args.len() == at || (args.len() == at + 4 && args[at] == "--full");
    if args.get(1).map(String::as_str) == Some("--usfm") && rest(4) {
        return usfm(&args);
    }
    if !rest(4) || args.get(1).map(String::as_str) == Some("--usfm") {
        eprintln!("usage: decoder_parity <module root> <conf> <encoded out> [--full <book> <n> <variant>]");
        eprintln!("       decoder_parity --usfm <folder> <encoded out> [--full <book> <n> <variant>]");
        std::process::exit(2);
    }
    let (root, conf_path) = (Path::new(&args[1]), Path::new(&args[2]));
    let conf = ebsword::Conf::read(conf_path).expect("conf");
    let name = conf.name.clone();
    let source = conf.get("SourceType").unwrap_or("").to_string();
    let facts = ModuleFacts {
        source_type: SourceType::from_conf((!source.is_empty()).then_some(source.as_str())),
        osis_q_to_tick: conf.get("OSISqToTick") != Some("false"),
    };
    let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
    let commentary = matches!(driver.as_str(), "zcom" | "rawcom");
    let dictionary = matches!(driver.as_str(), "rawld" | "rawld4" | "zld");
    let versification = match conf.get("Versification") {
        None | Some("") => "KJV".to_string(),
        Some(v) => v.to_string(),
    };
    let declares =
        [has_feature(&conf, "GreekAccents"), has_feature(&conf, "HebrewPoints"), has_feature(&conf, "Cantillation")];
    let cannot = |e: ebsword::Error| -> ! {
        eprintln!("cannot open: {e}");
        std::process::exit(3)
    };
    let mut out = Out::new(&args[3], &args);

    if dictionary {
        let mut module = LexModule::open_conf(root, conf).unwrap_or_else(|e| cannot(e));
        let entries = module.walk().unwrap_or_else(|e| cannot(e));
        for (i, entry) in entries.iter().enumerate() {
            for (variant, bits) in VARIANTS {
                let shown = Presentation::for_options(bits, declares);
                let text = entry_text(&entry.text, &name, facts, Profile::Dictionary, &shown);
                out.record("entry", i + 1, variant, Some(text));
            }
        }
        return;
    }
    if facts.source_type == SourceType::Tei {
        eprintln!("cannot open: a TEI Bible is read through SWORD's plain text");
        std::process::exit(3);
    }
    let mut module = VerseModule::open_conf(root, conf).unwrap_or_else(|e| cannot(e));
    for book in module.system.books {
        for chapter in 1..=book.chapters() {
            let read = module.chapter_of(book, chapter).unwrap_or_else(|e| {
                eprintln!("{name} {} {chapter}: {e}", book.osis);
                std::process::exit(1)
            });
            let entries: Vec<(u32, &str)> = read
                .entries
                .iter()
                .map(|e| (e.verse as u32, &read.text[e.start as usize..(e.start + e.len) as usize]))
                .collect();
            let parsed = parse_chapter(&entries, facts, commentary).map(|mut parsed| {
                parsed.full.identity = Some(PassageIdentity {
                    work: name.clone(),
                    versification: versification.clone(),
                    book: book.osis.to_string(),
                    chapter: Some(chapter as u32),
                });
                parsed
            });
            for (variant, bits) in VARIANTS {
                let text = parsed.as_ref().map(|p| p.present(&Presentation::for_options(bits, declares)));
                out.record(book.osis, chapter, variant, text);
            }
            // the chapter's first verse quoted, as eb_library_verse_text quotes it: its first entry, none when blank
            let first = entries.iter().find(|(v, _)| *v >= 1).map(|(_, text)| *text).filter(|t| !is_blank(t));
            for (variant, bits) in VARIANTS {
                let quoted = first.and_then(|t| quoted_verse(t, facts, &Presentation::for_options(bits, declares)));
                out.record(book.osis, chapter, &format!("quote-{variant}"), quoted);
            }
        }
    }
}
