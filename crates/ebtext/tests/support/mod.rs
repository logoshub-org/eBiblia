// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What the checks against ebtext's accepted reading share (`tests/fixtures.rs`, `tests/corpus.rs`,
//! `examples/text_parity.rs`): a module's raw entries as `text_parity` writes them for the fixtures, a chapter's or
//! entry's dump, and the saving of a reading (`EBTEXT_SAVE`).

#![allow(dead_code)]

pub mod rules;

use ebtext::{
    dump, encoded, gbf, osis, parse_chapter, plain, tei, thml, ModuleFacts, OsisOptions, ParsedText, Presentation,
    Profile, ScriptureText, SourceType, TextTransforms,
};
use std::path::Path;

/// What a module is, for the parse: a Bible's chapter, a commentary's, or a dictionary's entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bible,
    Commentary,
    Dictionary,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Bible => "bible",
            Kind::Commentary => "commentary",
            Kind::Dictionary => "dictionary",
        }
    }

    pub fn from_driver(driver: &str) -> Kind {
        match driver.to_ascii_lowercase().as_str() {
            "zcom" | "rawcom" => Kind::Commentary,
            "rawld" | "rawld4" | "zld" => Kind::Dictionary,
            _ => Kind::Bible,
        }
    }
}

/// The display options all off (ScriptureViewer's `ScriptureDisplayOptions()`), as the study pages present an entry.
fn display_defaults() -> Presentation {
    Presentation {
        headings: false,
        footnotes: false,
        cross_references: false,
        strongs: false,
        morphology: false,
        red_letter: false,
        verse_per_line: false,
        transforms: TextTransforms::default(),
    }
}

/// A dictionary's entry as PocketSword's study pages parse it (`EBStudyResolver.parse`), and how they present it.
fn parse_entry(raw: &str, module: &str, facts: ModuleFacts) -> (ParsedText, Presentation) {
    let options = OsisOptions { quote_marks: facts.osis_q_to_tick, ..OsisOptions::default() };
    match facts.source_type {
        SourceType::Tei => (tei::parse(raw, Some(module)), Presentation::default()),
        SourceType::Osis => (osis::parse_chapter(&[(0, raw)], options, Profile::Dictionary), display_defaults()),
        SourceType::Plain => (plain::parse(raw, plain::LineBreaks::Reflow), Presentation::default()),
        SourceType::Thml => (thml::parse(raw), Presentation::default()),
        SourceType::Gbf => (gbf::parse(raw, options), display_defaults()),
    }
}

/// `parsed` presented for `options`, checked to come back the same through the encoded layout (`encoded`), and its
/// paragraph spans read alone (`encoded::block_spans`) to be the text's.
pub fn presented(parsed: &ParsedText, options: &Presentation) -> ScriptureText {
    let text = parsed.present(options);
    let bytes = encoded::encode(&text);
    assert_eq!(encoded::decode(&bytes).as_ref(), Ok(&text), "the encoded text read back");
    let blocks: Vec<_> =
        text.spans.iter().filter(|s| matches!(s.attribute, ebtext::Attribute::Block(_))).cloned().collect();
    assert_eq!(encoded::block_spans(&bytes), Ok(blocks), "the paragraph spans read alone");
    text
}

/// Every option on, each verse on its own line, and accents and points taken out: presented and read back through the
/// encoded layout, for the round trip alone.
pub fn round_trip_all_options(parsed: &ParsedText) {
    let all = Presentation {
        strongs: true,
        morphology: true,
        verse_per_line: true,
        transforms: TextTransforms { greek_accents: false, hebrew_points: false, hebrew_cantillation: false },
        ..Presentation::default()
    };
    presented(parsed, &all);
    presented(parsed, &display_defaults());
}

/// A chapter's (or a dictionary's entry's, as verse 0) dump: parsed once, presented as the apps present it, and with the
/// words alone.
pub fn dumped(module: &str, facts: ModuleFacts, kind: Kind, entries: &[(u32, &str)]) -> String {
    let (parsed, shown) = match kind {
        Kind::Dictionary => {
            let (parsed, shown) = parse_entry(entries[0].1, module, facts);
            (Some(parsed), shown)
        }
        _ => (parse_chapter(entries, facts, kind == Kind::Commentary), Presentation::default()),
    };
    let Some(parsed) = parsed else { return "none\n".into() };
    round_trip_all_options(&parsed);
    let mut d = String::from("parsed\n");
    d += &dump::parsed(&parsed);
    d += "shown\n";
    d += &dump::text(&presented(&parsed, &shown));
    d += "words\n";
    d += &dump::text(&presented(&parsed, &Presentation::words_only()));
    d
}

/// A chapter (or an entry: "entry" and its number): book, number, entries.
pub type Unit = (String, usize, Vec<(u32, String)>);

/// A module as `text_parity` writes it for the probe.
pub struct RawModule {
    pub name: String,
    pub source: String,
    pub facts: ModuleFacts,
    pub kind: Kind,
    pub units: Vec<Unit>,
}

impl RawModule {
    pub fn header(&self) -> String {
        format!(
            "module\t{}\t{}\t{}\t{}\n",
            self.name,
            self.source,
            u8::from(self.facts.osis_q_to_tick),
            self.kind.name()
        )
    }

    /// The raw file's lines for one unit.
    pub fn unit(book: &str, n: usize, entries: &[(u32, &str)]) -> Vec<u8> {
        let mut out = format!("chapter\t{book}\t{n}\t{}\n", entries.len()).into_bytes();
        for (verse, text) in entries {
            out.extend(format!("{verse}\t{}\n", text.len()).bytes());
            out.extend(text.bytes());
            out.push(b'\n');
        }
        out
    }

    pub fn parse(bytes: &[u8]) -> RawModule {
        let mut at = 0;
        let line = |at: &mut usize| {
            let end = bytes[*at..].iter().position(|&b| b == b'\n').unwrap() + *at;
            let s = std::str::from_utf8(&bytes[*at..end]).unwrap().to_string();
            *at = end + 1;
            s
        };
        let header: Vec<String> = line(&mut at).split('\t').map(str::to_string).collect();
        let source = header[2].clone();
        let facts = ModuleFacts {
            source_type: SourceType::from_conf((!source.is_empty()).then_some(source.as_str())),
            osis_q_to_tick: header[3] == "1",
        };
        let kind = match header[4].as_str() {
            "commentary" => Kind::Commentary,
            "dictionary" => Kind::Dictionary,
            _ => Kind::Bible,
        };
        let mut units = Vec::new();
        while at < bytes.len() {
            let fields: Vec<String> = line(&mut at).split('\t').map(str::to_string).collect();
            let count: usize = fields[3].parse().unwrap();
            let mut entries = Vec::new();
            for _ in 0..count {
                let e = line(&mut at);
                let (verse, length) = e.split_once('\t').unwrap();
                let length: usize = length.parse().unwrap();
                entries.push((verse.parse().unwrap(), String::from_utf8(bytes[at..at + length].to_vec()).unwrap()));
                at += length + 1;
            }
            units.push((fields[1].clone(), fields[2].parse().unwrap(), entries));
        }
        RawModule { name: header[1].clone(), source, facts, kind, units }
    }

    /// Every unit's dump, each after a line "== book n" (a fixture's saved reading).
    pub fn dumps(&self) -> String {
        let mut out = String::new();
        for (book, n, entries) in &self.units {
            let entries: Vec<(u32, &str)> = entries.iter().map(|(v, t)| (*v, t.as_str())).collect();
            out += &format!("== {book} {n}\n");
            out += &dumped(&self.name, self.facts, self.kind, &entries);
        }
        out
    }
}

/// A USFM Bible's every chapter, each dump after a line "== book chapter" (the USFM fixture's saved reading).
pub fn usfm_dumps(folder: &std::path::Path) -> String {
    let bible = ebtext::usfm::Bible::open(folder).expect("a USFM Bible");
    let mut out = String::new();
    for file in &bible.books {
        let book = bible.book(file);
        for &chapter in &file.chapters {
            out += &format!("== {} {chapter}\n", file.book.osis);
            out += &match book.as_ref().and_then(|b| b.chapter(chapter)) {
                None => "none\n".to_string(),
                Some(parsed) => {
                    round_trip_all_options(&parsed);
                    format!(
                        "parsed\n{}shown\n{}words\n{}",
                        dump::parsed(&parsed),
                        dump::text(&presented(&parsed, &Presentation::default())),
                        dump::text(&presented(&parsed, &Presentation::words_only()))
                    )
                }
            };
        }
    }
    out
}

/// Why a module is not compared: ebsword does not read it (or it is a TEI Bible, which the apps read through SWORD's
/// plain text), or reading it failed.
#[derive(Clone)]
pub enum Unread {
    Refused(String),
    Failed(String),
}

/// A SWORD module's facts from its conf, as `text_parity` writes them in the raw file's header (no units).
pub fn sword_facts(conf: &ebsword::Conf) -> RawModule {
    let source = conf.get("SourceType").unwrap_or("").to_string();
    let facts = ModuleFacts {
        source_type: SourceType::from_conf((!source.is_empty()).then_some(source.as_str())),
        osis_q_to_tick: conf.get("OSISqToTick") != Some("false"),
    };
    let kind = Kind::from_driver(conf.get("ModDrv").unwrap_or(""));
    RawModule { name: conf.name.clone(), source, facts, kind, units: Vec::new() }
}

/// Every chapter of a SWORD Bible or commentary, in its versification's order, or every entry of a dictionary, in the
/// order SWORD walks them ("entry" and its number from 1), as `text_parity` reads them: `each(book, n, the chapter's
/// verse count (0 for an entry), entries)` for each `wanted`.
pub fn each_unit(
    root: &Path,
    conf: ebsword::Conf,
    module: &RawModule,
    wanted: impl Fn(&str, usize) -> bool,
    mut each: impl FnMut(&str, usize, u32, &[(u32, &str)]),
) -> Result<(), Unread> {
    let refused = |e: ebsword::Error| Unread::Refused(format!("cannot open: {e}"));
    if module.kind == Kind::Dictionary {
        let mut lex = ebsword::LexModule::open_conf(root, conf).map_err(refused)?;
        let entries = lex.walk().map_err(refused)?;
        for (i, entry) in entries.iter().enumerate() {
            if wanted("entry", i + 1) {
                each("entry", i + 1, 0, &[(0, &entry.text)]);
            }
        }
        return Ok(());
    }
    if module.facts.source_type == SourceType::Tei {
        return Err(Unread::Refused("cannot open: a TEI Bible is read through SWORD's plain text".into()));
    }
    let mut verses = ebsword::VerseModule::open_conf(root, conf).map_err(refused)?;
    for book in verses.system.books {
        for chapter in 1..=book.chapters() {
            if !wanted(book.osis, chapter) {
                continue;
            }
            let read = verses
                .chapter_of(book, chapter)
                .map_err(|e| Unread::Failed(format!("{} {} {chapter}: {e}", module.name, book.osis)))?;
            let entries: Vec<(u32, &str)> = read
                .entries
                .iter()
                .map(|e| (e.verse as u32, &read.text[e.start as usize..(e.start + e.len) as usize]))
                .collect();
            each(book.osis, chapter, book.verse_counts[chapter - 1] as u32, &entries);
        }
    }
    Ok(())
}

/// Every chapter of a USFM Bible (`ebtext::usfm`) for each `wanted`, with its dump: `each(OSIS book, chapter, dump)`. None: the folder holds no books.
pub fn each_usfm_chapter(
    folder: &Path,
    wanted: impl Fn(&str, u32) -> bool,
    mut each: impl FnMut(&str, u32, String),
) -> Option<()> {
    let bible = ebtext::usfm::Bible::open(folder)?;
    for file in &bible.books {
        let book = bible.book(file);
        for &chapter in &file.chapters {
            if !wanted(file.book.osis, chapter) {
                continue;
            }
            let d = match book.as_ref().and_then(|b| b.chapter(chapter)) {
                None => "none\n".to_string(),
                Some(parsed) => {
                    round_trip_all_options(&parsed);
                    format!(
                        "parsed\n{}shown\n{}words\n{}",
                        dump::parsed(&parsed),
                        dump::text(&presented(&parsed, &Presentation::default())),
                        dump::text(&presented(&parsed, &Presentation::words_only()))
                    )
                }
            };
            each(file.book.osis, chapter, d);
        }
    }
    Some(())
}

/// A chapter's (or entry's) line in what `text_parity` prints and the corpus keeps: "book TAB n TAB hash of its dump".
pub fn hash_line(book: &str, n: impl std::fmt::Display, dump: &str) -> String {
    format!("{book}\t{n}\t{:016x}\n", dump::fnv(dump))
}

/// Checks `ours` against the reading saved at `path`, or with `EBTEXT_SAVE` set, saves it there (gzipped when the path
/// ends in `.gz`, with no name or time in it, so the same reading makes the same file). Err: what differs, or that
/// nothing is saved.
pub fn check_or_save(path: &Path, ours: &str) -> Result<(), String> {
    use std::io::{Read, Write};
    let gz = path.extension().is_some_and(|e| e == "gz");
    if std::env::var_os("EBTEXT_SAVE").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = if gz {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
            e.write_all(ours.as_bytes()).unwrap();
            e.finish().unwrap()
        } else {
            ours.as_bytes().to_vec()
        };
        std::fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        return Ok(());
    }
    let Ok(bytes) = std::fs::read(path) else {
        return Err(format!("no saved reading at {} (save it with EBTEXT_SAVE=1)", path.display()));
    };
    let mut saved = String::new();
    if gz {
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_string(&mut saved)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    } else {
        saved = String::from_utf8(bytes).unwrap();
    }
    if ours == saved {
        return Ok(());
    }
    let line = ours.lines().zip(saved.lines()).position(|(a, b)| a != b);
    let changed = ours.lines().zip(saved.lines()).filter(|(a, b)| a != b).count();
    Err(match line {
        Some(n) => format!(
            "{} lines differ, first line {}\n  now:   {}\n  saved: {}",
            changed,
            n + 1,
            ours.lines().nth(n).unwrap(),
            saved.lines().nth(n).unwrap()
        ),
        None => format!("{} lines now, {} saved", ours.lines().count(), saved.lines().count()),
    })
}
