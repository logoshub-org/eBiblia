// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! One module or USFM Bible through the library as the apps get it: every chapter (or
//! dictionary entry) parsed, presented for four sets of the reader's options and encoded, as `eb_library_text` and
//! `eb_library_entry_text` do (the same functions: `parse_chapter`, `entry_text`, `Presentation::for_options`, the
//! identity), for `tools/parity_encoded.sh` to decode with ScriptureViewer's new decoder and compare with ScriptureViewer
//! 0.3.3's own parse and presentation of the same raw entries (`tools/encoded_probe.swift`).
//!
//! The option sets (`VARIANTS`): the reader's defaults (headings, notes, red letter, every mark kept); everything on;
//! everything on but the marks (accents and points taken out where the conf declares them); everything off (the study
//! pages' call). For a Bible or commentary, also each chapter's first verse quoted (`eb_library_verse_text`, the unlock
//! screen's), as variants `quote-<name>`.
//!
//! usage: encoded_parity <module root> <conf> <raw entries out> <encoded out>
//!        encoded_parity --usfm <folder> <encoded out> <description out>
//! The raw entries are written as `text_parity` writes them, with the header also giving the module's versification
//! and the marks it declares; the encoded file holds, per chapter or entry and option set, a line "book TAB n TAB
//! variant TAB length" and that many bytes and a line end (length "none" when there is no text). For a USFM Bible, the
//! description is its versification, features and book files, as lines (`describe`). A Bible is named as installed:
//! its folder's name without a trailing `_usfm`, as ScriptureViewer names it. Exit status 3: a module ebsword does not
//! read.

#[path = "../tests/support/mod.rs"]
mod support;

use ebsword::{LexModule, VerseModule};
use ebtext::present::option;
use ebtext::{
    encoded, entry_text, parse_chapter, quoted_verse, ModuleFacts, PassageIdentity, Presentation, Profile, SourceType,
};
use std::io::Write;
use std::path::Path;
use support::{Kind, RawModule};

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

/// A record of the encoded file.
fn record(out: &mut impl Write, book: &str, n: usize, variant: &str, bytes: Option<Vec<u8>>) {
    match bytes {
        None => writeln!(out, "{book}\t{n}\t{variant}\tnone").unwrap(),
        Some(bytes) => {
            writeln!(out, "{book}\t{n}\t{variant}\t{}", bytes.len()).unwrap();
            out.write_all(&bytes).unwrap();
            out.write_all(b"\n").unwrap();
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

/// A verse reference as the description writes it.
fn reference(r: &ebversification::paratext::VerseRef) -> String {
    format!("{} {}:{}{}", r.book, r.chapter, r.verse, r.part.as_deref().unwrap_or(""))
}

/// `--usfm <folder> <encoded out> <description out>`.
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
    let (versification, source) = bible.versification(None);

    let mut d = String::new();
    let source = match source {
        ebtext::usfm::VersificationSource::Settings => "settings".to_string(),
        ebtext::usfm::VersificationSource::VrsFile(file) => format!("vrsFile:{file}"),
        ebtext::usfm::VersificationSource::BestFit => "bestFit".to_string(),
        ebtext::usfm::VersificationSource::Chosen => "chosen".to_string(),
    };
    d += &format!("versification\t{}\t{source}\n", versification.name);
    for b in &versification.books {
        let testament = if b.testament == ebtext::usfm::Testament::New { "new" } else { "old" };
        let verses: Vec<String> = b.verses_per_chapter.iter().map(|v| v.to_string()).collect();
        d += &format!("book\t{}\t{}\t{testament}\t{}\n", b.osis, b.name, verses.join(","));
    }
    for m in &versification.mappings {
        d += &format!("mapping\t{}\t{}\t{}\n", reference(&m.here), reference(&m.original), m.count);
    }
    for r in &versification.excluded {
        d += &format!("excluded\t{}\n", reference(r));
    }
    let f = bible.features();
    let flags = [f.headings, f.footnotes, f.cross_references, f.red_letter, f.strongs, f.morphology];
    d += &format!("features\t{}\n", flags.map(|b| if b { "1" } else { "0" }).join(" "));
    for file in &bible.books {
        let chapters: Vec<String> = file.chapters.iter().map(|c| c.to_string()).collect();
        let or = |s: &Option<String>| s.clone().unwrap_or_else(|| "-".to_string());
        d += &format!(
            "file\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            file.book.code,
            file.book.osis,
            file.book.name,
            or(&file.short_name),
            or(&file.long_name),
            or(&file.abbreviation),
            chapters.join(",")
        );
    }
    std::fs::write(&args[4], d).expect("description");

    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[3]).expect("encoded file"));
    for file in &bible.books {
        let book = bible.book(file);
        for &chapter in &file.chapters {
            let parsed = book.as_ref().and_then(|b| b.chapter(chapter)).map(|mut parsed| {
                parsed.full.identity = Some(PassageIdentity {
                    work: name.clone(),
                    versification: versification.name.clone(),
                    book: file.book.osis.to_string(),
                    chapter: Some(chapter),
                });
                parsed
            });
            for (variant, bits) in VARIANTS {
                let bytes = parsed
                    .as_ref()
                    .map(|p| encoded::encode(&p.present(&Presentation::for_options(bits, [true, true, true]))));
                record(&mut out, file.book.osis, chapter as usize, variant, bytes);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--usfm") && args.len() == 5 {
        return usfm(&args);
    }
    if args.len() != 5 {
        eprintln!("usage: encoded_parity <module root> <conf> <raw entries out> <encoded out>");
        eprintln!("       encoded_parity --usfm <folder> <encoded out> <description out>");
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
    let kind = Kind::from_driver(conf.get("ModDrv").unwrap_or(""));
    let versification = match conf.get("Versification") {
        None | Some("") => "KJV".to_string(),
        Some(v) => v.to_string(),
    };
    let declares =
        [has_feature(&conf, "GreekAccents"), has_feature(&conf, "HebrewPoints"), has_feature(&conf, "Cantillation")];
    let module = RawModule { name: name.clone(), source, facts, kind, units: Vec::new() };
    let cannot = |e: ebsword::Error| -> ! {
        eprintln!("cannot open: {e}");
        std::process::exit(3)
    };

    let mut raw = std::io::BufWriter::new(std::fs::File::create(&args[3]).expect("raw entries file"));
    // text_parity's header, then the versification and the marks declared
    let header = module.header();
    let flag = |b: bool| if b { "1" } else { "0" };
    writeln!(
        raw,
        "{}\t{versification}\t{}\t{}\t{}",
        header.trim_end(),
        flag(declares[0]),
        flag(declares[1]),
        flag(declares[2])
    )
    .unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[4]).expect("encoded file"));

    if kind == Kind::Dictionary {
        let mut module = LexModule::open_conf(root, conf).unwrap_or_else(|e| cannot(e));
        let entries = module.walk().unwrap_or_else(|e| cannot(e));
        for (i, entry) in entries.iter().enumerate() {
            raw.write_all(&RawModule::unit("entry", i + 1, &[(0, &entry.text)])).unwrap();
            for (variant, bits) in VARIANTS {
                let shown = Presentation::for_options(bits, declares);
                let text = entry_text(&entry.text, &name, facts, Profile::Dictionary, &shown);
                record(&mut out, "entry", i + 1, variant, Some(encoded::encode(&text)));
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
            raw.write_all(&RawModule::unit(book.osis, chapter, &entries)).unwrap();
            let parsed = parse_chapter(&entries, facts, kind == Kind::Commentary).map(|mut parsed| {
                parsed.full.identity = Some(PassageIdentity {
                    work: name.clone(),
                    versification: versification.clone(),
                    book: book.osis.to_string(),
                    chapter: Some(chapter as u32),
                });
                parsed
            });
            for (variant, bits) in VARIANTS {
                let bytes =
                    parsed.as_ref().map(|p| encoded::encode(&p.present(&Presentation::for_options(bits, declares))));
                record(&mut out, book.osis, chapter, variant, bytes);
            }
            // the chapter's first verse quoted, as eb_library_verse_text quotes it: its first entry, none when that is blank
            let first = entries.iter().find(|(v, _)| *v >= 1).map(|(_, text)| *text);
            let first = first.filter(|t| !t.chars().all(|c| ebtext::unicode::is_white_space_or_newline(c as u32)));
            for (variant, bits) in VARIANTS {
                let quoted = first.and_then(|t| quoted_verse(t, facts, &Presentation::for_options(bits, declares)));
                record(&mut out, book.osis, chapter, &format!("quote-{variant}"), quoted.map(|q| encoded::encode(&q)));
            }
        }
    }
}
