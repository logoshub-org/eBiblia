// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The text's rules over the corpus, as the corpus keeps them (`<Name>.rules.gz`): for every text `examples/decoder_parity.rs`
//! encodes (every chapter or entry, for four sets of the reader's options, and a Bible's or commentary's first verse of
//! each chapter quoted), a line "book TAB n TAB variant" and the hash of each rule's dump. The dumps are exactly those
//! `tools/rules_probe.swift` sets out and wrote from ScriptureViewer 0.6.0, which saved the readings first (route B's
//! step 1, eBiblia's E54), so these lines are the Rust's answers checked against the Swift's.

use ebtext::present::option;
use ebtext::{
    dump, encoded, entry_text, parse_chapter, quoted_verse, Attribute, DetailContent, DetailSection, Highlight,
    HighlightStyle, HighlightTarget, ModuleFacts, ParagraphRole, PassageIdentity, Presentation, Profile, ScriptureText,
    StyleSheet, TapFinder, TapTarget,
};
use std::fmt::Write;

/// The option sets, by name, as `decoder_parity` has them.
pub const VARIANTS: [(&str, u32); 4] = [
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
pub const USFM_DECLARES: [bool; 3] = [true, true, true];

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

/// What the rules need of a SWORD module's conf, as `decoder_parity` reads it.
pub struct SwordWork {
    pub name: String,
    pub facts: ModuleFacts,
    pub commentary: bool,
    pub versification: String,
    pub declares: [bool; 3],
}

impl SwordWork {
    pub fn of(conf: &ebsword::Conf, facts: ModuleFacts) -> SwordWork {
        let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
        SwordWork {
            name: conf.name.clone(),
            facts,
            commentary: matches!(driver.as_str(), "zcom" | "rawcom"),
            versification: match conf.get("Versification") {
                None | Some("") => "KJV".to_string(),
                Some(v) => v.to_string(),
            },
            declares: [
                has_feature(conf, "GreekAccents"),
                has_feature(conf, "HebrewPoints"),
                has_feature(conf, "Cantillation"),
            ],
        }
    }

    /// A dictionary's entry's texts, by variant (`each_unit`'s entries: one, verse 0).
    pub fn entry_texts(&self, raw: &str) -> Vec<(String, Option<ScriptureText>)> {
        VARIANTS
            .iter()
            .map(|&(variant, bits)| {
                let shown = Presentation::for_options(bits, self.declares);
                (variant.to_string(), Some(entry_text(raw, &self.name, self.facts, Profile::Dictionary, &shown)))
            })
            .collect()
    }

    /// A Bible's or commentary's chapter's texts, by variant: the chapter for each option set, then its first verse
    /// quoted.
    pub fn chapter_texts(
        &self,
        book: &str,
        chapter: usize,
        entries: &[(u32, &str)],
    ) -> Vec<(String, Option<ScriptureText>)> {
        let parsed = parse_chapter(entries, self.facts, self.commentary).map(|mut parsed| {
            parsed.full.identity = Some(PassageIdentity {
                work: self.name.clone(),
                versification: self.versification.clone(),
                book: book.to_string(),
                chapter: Some(chapter as u32),
            });
            parsed
        });
        let mut out = Vec::new();
        for (variant, bits) in VARIANTS {
            let text = parsed.as_ref().map(|p| p.present(&Presentation::for_options(bits, self.declares)));
            out.push((variant.to_string(), text));
        }
        // as eb_library_verse_text quotes it: the first entry, none when blank
        let first = entries.iter().find(|(v, _)| *v >= 1).map(|(_, text)| *text).filter(|t| !is_blank(t));
        for (variant, bits) in VARIANTS {
            let quoted =
                first.and_then(|t| quoted_verse(t, self.facts, &Presentation::for_options(bits, self.declares)));
            out.push((format!("quote-{variant}"), quoted));
        }
        out
    }
}

/// A USFM Bible's every chapter's texts, by variant: `each(book, chapter, variant, text)`. `name` is the Bible's as
/// installed (its folder's or zip's name without `_usfm`). None: the folder holds no books.
pub fn each_usfm_text(
    folder: &std::path::Path,
    name: &str,
    mut each: impl FnMut(&str, usize, &str, Option<&ScriptureText>),
) -> Option<()> {
    let bible = ebtext::usfm::Bible::open(folder)?;
    let versification = bible.versification(None);
    for file in &bible.books {
        let book = bible.book(file);
        for &chapter in &file.chapters {
            let parsed = book.as_ref().and_then(|b| b.chapter(chapter)).map(|mut parsed| {
                parsed.full.identity = Some(PassageIdentity {
                    work: name.to_string(),
                    versification: versification.name.into(),
                    book: file.book.osis.to_string(),
                    chapter: Some(chapter),
                });
                parsed
            });
            for (variant, bits) in VARIANTS {
                let text = parsed.as_ref().map(|p| p.present(&Presentation::for_options(bits, USFM_DECLARES)));
                each(file.book.osis, chapter as usize, variant, text.as_ref());
            }
        }
    }
    Some(())
}

/// A USFM Bible's name as installed: its folder's or zip's name without a trailing `_usfm`.
pub fn usfm_name(path: &std::path::Path) -> String {
    let zipped = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let stem = if zipped { path.file_stem() } else { path.file_name() }.unwrap().to_string_lossy().to_string();
    match stem.to_lowercase().strip_suffix("_usfm") {
        Some(_) => stem[..stem.len() - 5].to_string(),
        None => stem,
    }
}

/// A rule's dump of one text.
pub type Dump = fn(&ScriptureText) -> String;

/// The rules, by name, in the line's order.
pub const RULES: [(&str, Dump); 9] = [
    ("tap", taps),
    ("copy", copies),
    ("highlights", highlights),
    ("problems", problems),
    ("json", json),
    ("blocks", blocks),
    ("heading", headings),
    ("combined", combined),
    ("verses", verse_ranges),
];

/// One text's line: each rule's hash, or "none". The text goes through the encoded bytes first, as the Swift read it.
pub fn line(book: &str, n: usize, variant: &str, text: Option<&ScriptureText>) -> String {
    let Some(text) = text else { return format!("{book}\t{n}\t{variant}\tnone\n") };
    let text = encoded::decode(&encoded::encode(text)).expect("the encoded text reads back");
    let hashes: Vec<String> = RULES.iter().map(|(_, rule)| format!("{:016x}", dump::fnv(&rule(&text)))).collect();
    format!("{book}\t{n}\t{variant}\t{}\n", hashes.join("\t"))
}

/// Every rule's dump of one text, each under "## <rule>" (`rules_probe --full`'s form).
pub fn full(text: &ScriptureText) -> String {
    let text = encoded::decode(&encoded::encode(text)).expect("the encoded text reads back");
    RULES.iter().map(|(name, rule)| format!("## {name}\n{}", rule(&text))).collect()
}

// The dumps.

/// Every number a verse range holds, each once, ascending.
fn verse_numbers(t: &ScriptureText) -> Vec<u32> {
    let mut all: Vec<u32> = t.verses.iter().flat_map(|v| v.verse..=v.end_verse()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn optional(n: Option<impl ToString>) -> String {
    n.map_or("-".to_string(), |n| n.to_string())
}

/// A value's form in the text dump, without its kind's prefix.
fn without_prefix(a: Attribute) -> String {
    let s = dump::attribute(&a);
    s.split_once(':').map_or(s.clone(), |(_, rest)| rest.to_string())
}

fn identity(i: &PassageIdentity) -> String {
    let chapter = optional(i.chapter);
    format!("{}\t{}\t{}\t{chapter}", dump::escaped(&i.work), dump::escaped(&i.versification), dump::escaped(&i.book))
}

fn tap_line(t: &TapTarget, text: &ScriptureText) -> String {
    let passage = match &t.context.passage {
        None => "-".to_string(),
        Some(p) if Some(p) == text.identity.as_ref() => "=".to_string(),
        Some(p) => identity(p).replace('\t', "/"),
    };
    let mut fields = vec![
        t.kind.clone(),
        dump::escaped(&t.key),
        optional(t.context.verse),
        optional(t.context.word_index),
        passage,
        t.strongs.clone().map_or("-".into(), |n| without_prefix(Attribute::Strongs(n))),
        t.morphology.clone().map_or("-".into(), |m| without_prefix(Attribute::Morph(m))),
        t.lexical_data.clone().map_or("-".into(), |d| without_prefix(Attribute::Word(d))),
    ];
    for (name, value) in &t.attributes {
        fields.push(format!("{}={}", dump::escaped(name), dump::escaped(value)));
    }
    fields.join("\t")
}

pub fn taps(text: &ScriptureText) -> String {
    let n = text.utf16_length();
    let finder = TapFinder::new(text);
    let mut out = String::new();
    let mut run: Option<(usize, TapTarget)> = None;
    let close = |run: &mut Option<(usize, TapTarget)>, to: usize, out: &mut String| {
        if let Some((from, target)) = run.take() {
            let _ = writeln!(out, "tap\t{from}\t{to}\t{}", tap_line(&target, text));
        }
    };
    for offset in 0..n {
        let Some(mut target) = finder.at(offset) else {
            close(&mut run, offset, &mut out);
            continue;
        };
        target.context.offset = 0;
        if run.as_ref().is_some_and(|(_, t)| *t == target) {
            continue;
        }
        close(&mut run, offset, &mut out);
        run = Some((offset, target));
    }
    close(&mut run, n, &mut out);
    out
}

fn copied(c: &ebtext::CopiedText) -> String {
    let verses = c.verses.as_ref().map_or("-".to_string(), |r| format!("{}-{}", r.start(), r.end()));
    format!("{}\t{verses}\t{}", dump::escaped(&c.text), u8::from(c.takes_in_verse_number))
}

/// The offsets of every "\n".
fn breaks(text: &ScriptureText) -> Vec<i64> {
    text.text.encode_utf16().enumerate().filter(|(_, u)| *u == 0x0A).map(|(i, _)| i as i64).collect()
}

fn sampled_ranges(n: i64) -> Vec<(i64, i64)> {
    if n <= 0 {
        return Vec::new();
    }
    let mut x = n as u64;
    let mut next = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) as i64
    };
    (0..16)
        .map(|_| {
            let start = next() % n;
            let length = 1 + next() % n.min(400);
            (start, length)
        })
        .collect()
}

pub fn copies(text: &ScriptureText) -> String {
    let n = text.utf16_length() as i64;
    let mut out = String::new();
    for v in verse_numbers(text).into_iter().chain([9999]) {
        let _ = writeln!(out, "verse\t{v}\t{}", text.copied_verse(v).map_or("none".to_string(), |c| copied(&c)));
    }
    let mut ranges = Vec::new();
    let mut line_start = 0;
    for p in breaks(text) {
        ranges.push((line_start, p - line_start));
        line_start = p + 1;
    }
    ranges.push((line_start, n - line_start));
    ranges.extend([(0, n), (-5, 10), (n - 3, 10), (5, 0)]);
    ranges.extend(sampled_ranges(n));
    for (start, length) in ranges {
        let _ = writeln!(out, "range\t{start}\t{length}\t{}", copied(&text.copied_range(start, length)));
    }
    out
}

pub fn highlights(text: &ScriptureText) -> String {
    let n = text.utf16_length() as i64;
    let mut list: Vec<Highlight> = verse_numbers(text)
        .into_iter()
        .chain([0, 9999])
        .map(|v| Highlight { target: HighlightTarget::Verse(v), style: HighlightStyle::bookmark(Some("#3366CC")) })
        .collect();
    let mut ranges: Vec<(i64, i64)> = text.words.iter().map(|w| (w.start as i64, w.length as i64)).collect();
    ranges.extend([(0, 1), (0, n), (n - 1, 1), (n - 1, 2), (-1, 2), (0, 0)]);
    ranges.extend(text.verses.iter().map(|v| (v.start as i64 - 1, 2)));
    for p in breaks(text).into_iter().take(8) {
        ranges.extend([(p - 1, 3), (p, 1)]);
    }
    list.extend(ranges.into_iter().map(|(start, length)| Highlight {
        target: HighlightTarget::Range { start, length },
        style: HighlightStyle::search(),
    }));
    let mut out = String::new();
    for r in text.resolve(&list) {
        let colour = r.style.colour.as_deref().map_or("-".to_string(), dump::escaped);
        let _ = writeln!(out, "hl\t{}\t{}\t{}\t{colour}", r.start, r.length, dump::escaped(&r.style.name));
    }
    out
}

pub fn problems(text: &ScriptureText) -> String {
    text.validation_problems().iter().map(|p| format!("problem\t{}\n", dump::escaped(p))).collect()
}

/// A JSON value on one line, keys sorted, as the probe writes what Foundation reads.
fn canonical(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            let fields: Vec<String> =
                keys.into_iter().map(|k| format!("\"{}\":{}", json_escaped(k), canonical(&o[k]))).collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        Value::String(s) => format!("\"{}\"", json_escaped(s)),
        Value::Number(n) if n.is_f64() => format!("{:.4}", n.as_f64().unwrap()),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
    }
}

fn json_escaped(s: &str) -> String {
    dump::escaped(s).replace('"', "\\\"")
}

pub fn json(text: &ScriptureText) -> String {
    let json = text.to_json();
    let mut out = canonical(&serde_json::from_str(&json).expect("the JSON parses")) + "\n";
    let back = ScriptureText::from_json(&json).expect("the JSON reads back");
    let same = if back == *text { "same".to_string() } else { format!("{:016x}", dump::fnv(&dump::text(&back))) };
    out += &format!("roundtrip\t{same}\n");
    out
}

fn number(d: f64) -> String {
    format!("{d:.4}")
}

pub fn blocks(text: &ScriptureText) -> String {
    let mut out = String::new();
    for b in StyleSheet::classic().resolve_blocks(text) {
        let s = b.style;
        let fields = [
            "block".to_string(),
            b.start.to_string(),
            b.length.to_string(),
            b.role.name().to_string(),
            number(s.size_scale),
            u8::from(s.bold).to_string(),
            u8::from(s.italic).to_string(),
            s.alignment.name().to_string(),
            number(s.first_line_indent),
            number(s.wrap_indent),
            number(s.space_before),
            number(s.space_after),
            number(b.space_before),
            number(b.space_after),
        ];
        out += &fields.join("\t");
        out += "\n";
    }
    out
}

pub fn headings(text: &ScriptureText) -> String {
    dump::text(&text.prepending_heading("  The heading \u{05D0}\u{1F600}  ", ParagraphRole::S1))
        + &dump::text(&text.prepending_heading("Title", ParagraphRole::Mt1))
        + &dump::text(&text.prepending_heading(" \n ", ParagraphRole::S1))
}

pub fn combined(text: &ScriptureText) -> String {
    let section = |title: Option<&str>| DetailSection { title: title.map(str::to_string), text: text.clone() };
    let detail =
        DetailContent { title: "T".into(), sections: vec![section(Some("First")), section(None), section(Some(""))] };
    dump::text(&detail.combined())
}

pub fn verse_ranges(text: &ScriptureText) -> String {
    let mut out = String::new();
    for v in verse_numbers(text).into_iter().chain([0, 9999]) {
        match text.verse_range_containing(v) {
            Some(r) => {
                let _ = writeln!(out, "range\t{v}\t{}\t{}\t{}", r.verse, r.start, r.length);
            }
            None => {
                let _ = writeln!(out, "range\t{v}\tnone");
            }
        }
    }
    out
}
