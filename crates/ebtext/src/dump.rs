// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The model written out as text, a line per item, for the checks: the fixtures' and the corpus's saved readings are
//! these dumps, or hashes of them (`tests/support`), and `tools/rules_probe.swift` writes ScriptureViewer 0.6.0's
//! decoded text in exactly this form. Fields are apart by tabs; text has `\`, line ends and tabs escaped.

use crate::model::{Attribute, Language, MorphologyCode, NoteKind, ParsedText, Scheme, ScriptureText, StrongsNumber};
use std::fmt::Write;

pub fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            '\r' => out += "\\r",
            _ => out.push(c),
        }
    }
    out
}

fn strongs(n: &StrongsNumber) -> String {
    let language = match n.language {
        Some(Language::Hebrew) => "H",
        Some(Language::Greek) => "G",
        None => "?",
    };
    format!("{language}{}/{}", n.number, n.suffix.as_deref().unwrap_or(""))
}

fn morph(m: &MorphologyCode) -> String {
    let scheme = match &m.scheme {
        Scheme::Other(name) => format!("other({})", escaped(name)),
        s => s.name().to_string(),
    };
    format!("{scheme}|{}|{}", escaped(&m.code), m.language.as_deref().map(escaped).unwrap_or_else(|| "-".into()))
}

pub fn attribute(a: &Attribute) -> String {
    match a {
        Attribute::Block(role) => format!("block:{}", role.name()),
        Attribute::VerseNumber(n) => format!("verseNumber:{n}"),
        Attribute::RedLetter => "redLetter".into(),
        Attribute::Small => "small".into(),
        Attribute::Bold => "bold".into(),
        Attribute::Italic => "italic".into(),
        Attribute::DivineName => "divineName".into(),
        Attribute::Strongs(n) => format!("strongs:{}", strongs(n)),
        Attribute::Morph(m) => format!("morph:{}", morph(m)),
        Attribute::Word(d) => format!(
            "word:{};{};{}",
            d.strongs.iter().map(strongs).collect::<Vec<_>>().join(","),
            d.morphology.iter().map(morph).collect::<Vec<_>>().join(","),
            d.unrecognised.iter().map(|u| escaped(u)).collect::<Vec<_>>().join(",")
        ),
        Attribute::Footnote(id) => format!("footnote:{}", escaped(id)),
        Attribute::Link(target) => format!("link:{}", escaped(target)),
        Attribute::Superscript => "superscript".into(),
        Attribute::Ruby(gloss) => format!("ruby:{}", escaped(gloss)),
    }
}

/// A model, a line per item.
pub fn text(t: &ScriptureText) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "text\t{}", escaped(&t.text));
    if let Some(i) = &t.identity {
        let chapter = i.chapter.map_or("-".to_string(), |c| c.to_string());
        let _ = writeln!(
            out,
            "identity\t{}\t{}\t{}\t{chapter}",
            escaped(&i.work),
            escaped(&i.versification),
            escaped(&i.book)
        );
    }
    for s in &t.spans {
        let _ = writeln!(out, "span\t{}\t{}\t{}", s.start, s.length, attribute(&s.attribute));
    }
    for v in &t.verses {
        let last = v.last_verse.map(|l| l.to_string()).unwrap_or_default();
        let label = v.label.as_deref().map(|l| format!("={}", escaped(l))).unwrap_or_default();
        let _ = writeln!(out, "verse\t{}\t{}\t{}\t{last}\t{label}", v.verse, v.start, v.length);
    }
    for w in &t.words {
        let _ = writeln!(out, "word\t{}\t{}\t{}\t{}", w.verse, w.index, w.start, w.length);
    }
    for n in &t.notes {
        let kind = if n.kind == NoteKind::CrossReference { "crossReference" } else { "footnote" };
        let mut line = format!("note\t{kind}\t{}\t{}", escaped(&n.id), escaped(&n.text));
        for r in &n.references {
            line += "\t";
            line += &escaped(r);
        }
        let _ = writeln!(out, "{line}");
    }
    out
}

/// A parsed text: its full model, gates and verse breaks.
pub fn parsed(p: &ParsedText) -> String {
    let mut out = text(&p.full);
    for g in &p.gates {
        let _ = writeln!(out, "gate\t{}\t{}\t{}", g.start, g.length, g.kind.name());
    }
    let breaks: Vec<String> = p.verse_breaks.iter().map(|b| b.to_string()).collect();
    let _ = writeln!(out, "breaks\t{}", breaks.join(","));
    out
}

/// FNV-1a, 64 bits, of the text's UTF-8.
pub fn fnv(s: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
