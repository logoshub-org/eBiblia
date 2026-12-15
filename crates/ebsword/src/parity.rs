// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What this crate reads, set beside what SWORD reads: the code of the `parity` and `lexdump` tools, and of the tests
//! that check the fixtures against SWORD's output saved beside them.
//!
//! - A Bible or commentary against `mod2imp`'s raw export (every index entry, by key): `compare_verses`.
//! - A dictionary in the formats `tools/sword_probe.cpp` prints SWORD's (newlines and tabs escaped): `lex_walk`,
//!   `lex_keys`, `lex_entries`.

use crate::lex::LexModule;
use crate::verses::{windows1252_to_utf8, Error, VerseModule};
use crate::versification::Testament;
use std::collections::{HashMap, HashSet};

/// How a module's entries compare with SWORD's.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    pub entries: usize,
    pub same: usize,
    /// Entries SWORD does not list (mod2imp leaves a commentary's empty entries and links out), empty in ours.
    pub absent_empty: usize,
    /// Entries SWORD does not list, links in ours.
    pub absent_linked: usize,
    /// An uncompressed module whose index stops short (FarFLB, MAK, Spurious: Malachi 4:6): SWORD's RawVerse reads the
    /// missing record into uninitialised variables and returns whatever lies there; ours is empty.
    pub past_end: usize,
    /// Different only by trailing whitespace SWORD removes.
    pub trailing: usize,
    /// Different only by other whitespace at the edges.
    pub edges: usize,
    /// Every other difference, described.
    pub differ: Vec<String>,
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {} entries; {} the same; {} empty and {} links, not listed by SWORD; {} past the index's end, where SWORD reads at random; {} differ only by trailing whitespace SWORD removes; {} by other edge whitespace; {} otherwise",
            self.name,
            self.entries,
            self.same,
            self.absent_empty,
            self.absent_linked,
            self.past_end,
            self.trailing,
            self.edges,
            self.differ.len()
        )
    }
}

/// Every index entry of `module` against `imp`, the bytes `mod2imp` wrote for it.
pub fn compare_verses(module: &mut VerseModule, imp: &[u8]) -> Result<Report, Error> {
    let theirs = read_imp(imp, module.is_unicode());
    let ours = verse_entries(module)?;
    // By key: mod2imp lists every entry of a Bible, but leaves a commentary's empty entries out, so an entry SWORD does
    // not list must be empty in ours; and every entry SWORD lists must be one of ours.
    let their_text: HashMap<&str, &str> = theirs.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect();
    let our_keys: HashSet<&str> = ours.iter().map(|(k, _)| k.as_str()).collect();
    let mut r = Report { name: module.conf.name.clone(), entries: ours.len(), ..Report::default() };
    for (key, (text, linked, past)) in &ours {
        match their_text.get(key.as_str()) {
            Some(t) if *t == text => r.same += 1,
            Some(_) if *past && text.is_empty() => r.past_end += 1,
            Some(t) if *t == text.trim_end() => r.trailing += 1,
            Some(t) if t.trim() == text.trim() => r.edges += 1,
            Some(t) => r.differ.push(format!("{key}\n  ours:  {:?}\n  SWORD: {:?}", tail(text), tail(t))),
            None if text.is_empty() => r.absent_empty += 1,
            None if *linked => r.absent_linked += 1,
            None => r.differ.push(format!("{key}: not listed by SWORD, ours has {:?}", tail(text))),
        }
    }
    for (k, _) in &theirs {
        if !our_keys.contains(k.as_str()) {
            r.differ.push(format!("{k}: listed by SWORD, not ours"));
        }
    }
    Ok(r)
}

/// Our entries with mod2imp's keys: the module heading once, each testament's heading, then each book's introduction
/// ("Genesis 0:0"), each chapter's ("Genesis 1:0") and its verses. Each: (text, a link, past the end of the index).
type Entries = Vec<(String, (String, bool, bool))>;

fn verse_entries(module: &mut VerseModule) -> Result<Entries, Error> {
    let mut out = Vec::new();
    let text = |m: &mut VerseModule, t: Testament, i: usize| -> Result<(String, bool, bool), Error> {
        let (bytes, linked) = m.raw_entry(t, i)?;
        Ok((String::from_utf8_lossy(&bytes).into_owned(), linked, i >= m.index_entries(t)))
    };
    for testament in [Testament::Old, Testament::New] {
        // SWORD lists no testament the versification has no books in (MT and Leningrad have no New Testament)
        // (a module without a testament's files, WH2006's Old Testament, is listed: every entry empty)
        if !module.system.books.iter().any(|b| b.testament == testament) {
            continue;
        }
        if testament == Testament::Old {
            out.push(("[ Module Heading ]".to_string(), text(module, testament, 0)?));
        }
        out.push((format!("[ Testament {} Heading ]", testament.number()), text(module, testament, 1)?));
        for book in module.system.books.iter().filter(|b| b.testament == testament) {
            out.push((format!("{} 0:0", book.name), text(module, testament, book.entry as usize)?));
            for chapter in 1..=book.chapters() {
                for verse in 0..=book.verse_counts[chapter - 1] as usize {
                    let i = book.entry_of(chapter, verse).unwrap();
                    out.push((format!("{} {chapter}:{verse}", book.name), text(module, testament, i)?));
                }
            }
        }
    }
    Ok(out)
}

/// mod2imp's output: "$$$key" lines, each followed by its entry's text (which may run over several lines). mod2imp
/// writes the raw bytes; they are decoded as SwordKit decodes them (UTF-8 when the module says so and they are valid,
/// else Windows-1252), line by line.
pub fn read_imp(bytes: &[u8], unicode: bool) -> Vec<(String, String)> {
    let mut decoded = Vec::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        if unicode && std::str::from_utf8(line).is_ok() {
            decoded.extend_from_slice(line);
        } else {
            windows1252_to_utf8(line, &mut decoded);
        }
    }
    let content = String::from_utf8(decoded).expect("decoded");
    let mut lines: Vec<&str> = content.split('\n').collect();
    // every entry ends with a newline, and mod2imp writes one more at the end of the file
    for _ in 0..2 {
        if lines.last() == Some(&"") {
            lines.pop();
        }
    }
    let mut out: Vec<(String, Vec<&str>)> = Vec::new();
    for line in lines {
        if let Some(key) = line.strip_prefix("$$$") {
            out.push((key.to_string(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push(line);
        }
    }
    out.into_iter().map(|(k, t)| (k, t.join("\n"))).collect()
}

fn tail(s: &str) -> String {
    let n = s.chars().count();
    if n > 60 {
        "…".to_string() + &s.chars().skip(n - 60).collect::<String>()
    } else {
        s.to_string()
    }
}

fn escaped(s: &str) -> String {
    s.replace('\n', "\\n").replace('\t', "\\t")
}

/// Every entry as SWORD steps through them, a line each: key, a tab, text.
pub fn lex_walk(m: &mut LexModule) -> Result<String, Error> {
    Ok(m.walk()?.iter().map(|e| format!("{}\t{}\n", escaped(&e.key), escaped(&e.text))).collect())
}

/// The keys as SwordKit lists them, a line each.
pub fn lex_keys(m: &mut LexModule) -> Result<String, Error> {
    Ok(m.keys()?.iter().map(|k| format!("{}\n", escaped(k))).collect())
}

/// Each of `lookups` (a key a line) as SwordKit's swx_read_entry finds it, a line each: the key asked, a tab, the key
/// found or "-", a tab, the text.
pub fn lex_entries(m: &mut LexModule, lookups: &str) -> String {
    let mut out = String::new();
    for key in lookups.lines() {
        let key = key.trim_end_matches('\r');
        match if key.is_empty() { Ok(None) } else { m.entry(key) } {
            Ok(Some(e)) => out += &format!("{}\t{}\t{}\n", escaped(key), escaped(&e.key), escaped(&e.text)),
            Ok(None) => out += &format!("{}\t-\t\n", escaped(key)),
            Err(err) => out += &format!("{}\tERROR {err}\t\n", escaped(key)),
        }
    }
    out
}
