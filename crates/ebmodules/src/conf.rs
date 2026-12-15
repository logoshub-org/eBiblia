// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A module's conf (`docs/SWORD-FORMAT.md` §2): `[Name]`, then `Key=Value` lines. Read as SWORD 1.9 reads it, as observed
//! through its API on 2,103 published confs and on confs made to test each edge (`tools/library_probe.cpp`):
//!
//! - A UTF-8 byte order mark at the start is skipped. Lines end at a line feed; a carriage return before it is dropped
//!   (a lone carriage return does not end a line). A line ends at a zero byte.
//! - A line ending in `\` (after its trailing white space is removed) goes on with the next line: the backslash is dropped
//!   and the next line is appended with its leading white space, as often as lines end so. What follows is one line.
//!   **Quirk:** SWORD misreads the backslash of a line of 254 or 255 bytes (and 508, 509 ...), and of a line that is
//!   only a backslash (`kept_backslash`, which says exactly when): the line does not go on, and the backslash stays at the end of the value.
//!   SWORD then reads its own cache of the conf (`mods.d/modules-conf.cache`), where that backslash joins whatever line
//!   it wrote next, in published confs a blank one. So here such a value ends there, its backslash dropped; the next
//!   line starts a new entry (in a published conf, a key without a value). A reader of our own would go on.
//! - A line whose first non-blank character is `#` is a comment; a blank line is nothing. Neither ends a section.
//! - A line whose first non-blank character is `[` starts a section named by what follows, up to `]` (spaces inside kept).
//!   Lines before the first section belong to none. A section of a name already seen in the file is ignored.
//! - Any other line is an entry: the key is the text before the first `=` without its leading white space (**Quirk:** its
//!   trailing white space is kept, so `Description = x` is not a description); the value is the rest, trimmed at both ends.
//!   A line without `=` is a key with an empty value; an empty key is dropped. A key may repeat (`GlobalOptionFilter`);
//!   a repeat of the same key and value is dropped.
//!
//! Names, keys and values are kept as their bytes and as text: UTF-8 when valid, otherwise Windows-1252 (older confs are
//! Latin-1; `text::decode`), each value on its own.

use std::path::Path;

use crate::text::decode;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    pub raw_key: Vec<u8>,
    pub raw_value: Vec<u8>,
}

/// One section of a conf: one module.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conf {
    pub name: String,
    pub raw_name: Vec<u8>,
    entries: Vec<Entry>,
    /// Where the section is in the conf file it was read from: from the start of its `[Name]` line to the start of the
    /// next section's (or the end).
    pub span: std::ops::Range<usize>,
}

impl Conf {
    /// Every section of a conf file's bytes, in order.
    pub fn sections(bytes: &[u8]) -> Vec<Conf> {
        sections_of_file(bytes)
    }

    /// Every section of the conf file at `path`.
    pub fn read_all(path: &Path) -> std::io::Result<Vec<Conf>> {
        let bytes = std::fs::read(path)?;
        Ok(sections_of_file(&bytes))
    }

    /// The first section of the conf file at `path` (a conf with none gives an empty one).
    pub fn read(path: &Path) -> std::io::Result<Conf> {
        Ok(Conf::read_all(path)?.into_iter().next().unwrap_or_default())
    }

    /// The first section of a conf's text.
    pub fn parse(text: &str) -> Conf {
        sections_of_file(text.as_bytes()).into_iter().next().unwrap_or_default()
    }

    /// A conf from its name and key-value pairs, as SWORD hands over a module's configuration (a key may repeat).
    pub fn from_pairs<'a>(name: &str, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Conf {
        let mut conf = Conf { name: name.to_string(), raw_name: name.as_bytes().to_vec(), ..Conf::default() };
        for (key, value) in pairs {
            conf.push(key.as_bytes(), value.as_bytes());
        }
        conf
    }

    /// Takes in a later section of the same name, as SWORD does with a module named in two conf files: each key the
    /// later one has replaces that key's values here; the others stay. The span is the later one's.
    pub(crate) fn merge(&mut self, later: Conf) {
        self.entries.retain(|e| !later.entries.iter().any(|l| l.raw_key == e.raw_key));
        self.entries.extend(later.entries);
        self.span = later.span;
    }

    fn push(&mut self, key: &[u8], value: &[u8]) {
        if self.entries.iter().any(|e| e.raw_key == key && e.raw_value == value) {
            return;
        }
        self.entries.push(Entry {
            key: decode(key),
            value: decode(value),
            raw_key: key.to_vec(),
            raw_value: value.to_vec(),
        });
    }

    /// The first value of `key`. (**Quirk:** for a key that repeats, SWORD's `getConfigEntry` gives one of its values
    /// that is neither reliably the first nor the last.)
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|e| e.key == key).map(|e| e.value.as_str())
    }

    /// The first value of `key` as the conf's bytes (a cipher key is keyed with these).
    pub fn raw(&self, key: &str) -> Option<&[u8]> {
        self.entries.iter().find(|e| e.key == key).map(|e| e.raw_value.as_slice())
    }

    /// Every value of `key`, in the conf's order.
    pub fn all(&self, key: &str) -> Vec<&str> {
        self.entries.iter().filter(|e| e.key == key).map(|e| e.value.as_str()).collect()
    }

    /// Every entry, in the conf's order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// `DataPath` as SWORD takes it: leading slashes and backslashes dropped, then a leading "./"; None when there is
    /// none, or when it climbs out of the library with "..", which SWORD refuses.
    pub fn data_path(&self) -> Option<&str> {
        let raw = self.get("DataPath")?;
        let p = raw.trim_start_matches(['/', '\\']);
        let p = p.strip_prefix("./").unwrap_or(p);
        if p.contains("..") {
            return None;
        }
        Some(p)
    }
}

/// The sections of a conf file's bytes; spans are offsets into `bytes` as given (a byte order mark included).
pub(crate) fn sections_of_file(bytes: &[u8]) -> Vec<Conf> {
    match bytes.strip_prefix(b"\xEF\xBB\xBF".as_slice()) {
        Some(rest) => parse(rest, 3),
        None => parse(bytes, 0),
    }
}

/// White space as the conf's trimming sees it.
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn trim_end(mut s: &[u8]) -> &[u8] {
    while let [rest @ .., last] = s {
        if !is_space(*last) {
            break;
        }
        s = rest;
    }
    s
}

fn trim_start(mut s: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = s {
        if !is_space(*first) {
            break;
        }
        s = rest;
    }
    s
}

/// Whether SWORD misreads this line's final backslash (observed): it reads a line in pieces of 254 bytes, dropping a
/// new line's leading white space within the first piece, and when the last piece, less its trailing white space, is
/// empty or only a backslash, the backslash stays in the text and the line does not go on. So a line of 254 or 255
/// bytes (or 508, 509 ...) ending in a backslash, a continuation line that is only a backslash, or a new line that is
/// only white space and a backslash. `line` is without its line feed (a carriage return counts).
fn kept_backslash(line: &[u8], new_line: bool) -> bool {
    let start = line.len() - line.len() % 254;
    let last = if start == 0 && new_line { trim_start(line) } else { &line[start..] };
    matches!(trim_end(last), b"" | b"\\")
}

fn parse(bytes: &[u8], offset: usize) -> Vec<Conf> {
    // physical lines: (start offset, the line without its line feed, cut at a zero byte)
    let mut lines: Vec<(usize, &[u8])> = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let end = bytes[start..].iter().position(|&b| b == b'\n').map_or(bytes.len(), |p| start + p);
        let line = &bytes[start..end];
        let line = line.iter().position(|&b| b == 0).map_or(line, |z| &line[..z]);
        lines.push((start, line));
        start = end + 1;
    }

    let mut sections: Vec<Conf> = Vec::new();
    // the section being filled, or None before the first or in a repeated one
    let mut current: Option<usize> = None;
    let mut i = 0;
    while i < lines.len() {
        let (line_start, first) = lines[i];
        i += 1;
        let mut logical = Vec::new();
        // a backslash kept by SWORD's misreading (`kept_backslash`): the value ends there
        let mut kept = false;
        let mut piece = first;
        let mut new_line = true;
        loop {
            let trimmed = trim_end(if new_line { trim_start(piece) } else { piece });
            if trimmed.last() != Some(&b'\\') {
                logical.extend_from_slice(trimmed);
                break;
            }
            if kept_backslash(piece, new_line) {
                logical.extend_from_slice(trimmed);
                kept = true;
                break;
            }
            logical.extend_from_slice(&trimmed[..trimmed.len() - 1]);
            match lines.get(i) {
                Some(&(_, next)) => {
                    piece = next;
                    new_line = false;
                    i += 1;
                }
                None => break,
            }
        }
        let content = trim_start(&logical);
        match content.first() {
            None | Some(b'#') => continue,
            Some(b'[') => {
                if let Some(c) = current {
                    sections[c].span.end = offset + line_start;
                }
                let inner = &content[1..];
                let name = inner.iter().position(|&b| b == b']').map_or(inner, |p| &inner[..p]);
                if sections.iter().any(|s| s.raw_name == name) {
                    current = None;
                    continue;
                }
                sections.push(Conf {
                    name: decode(name),
                    raw_name: name.to_vec(),
                    entries: Vec::new(),
                    span: offset + line_start..offset + bytes.len(),
                });
                current = Some(sections.len() - 1);
            }
            Some(_) => {
                let Some(c) = current else { continue };
                let (key, value) = match content.iter().position(|&b| b == b'=') {
                    Some(p) => {
                        let mut value = trim_end(trim_start(&content[p + 1..]));
                        if kept {
                            value = trim_end(&value[..value.len() - 1]);
                        }
                        (&content[..p], value)
                    }
                    None => (content, &[][..]),
                };
                if !key.is_empty() {
                    sections[c].push(key, value);
                }
            }
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &[u8]) -> Conf {
        sections_of_file(text).into_iter().next().unwrap()
    }

    #[test]
    fn keys_values_and_repeats() {
        let c = one(b"[KJV]\nModDrv=zText\nGlobalOptionFilter=OSISHeadings\nGlobalOptionFilter=OSISFootnotes\nGlobalOptionFilter=OSISHeadings\nKey=a=b\nEmpty=\nnoequals\n=novalue\n");
        assert_eq!(c.name, "KJV");
        assert_eq!(c.get("ModDrv"), Some("zText"));
        assert_eq!(c.all("GlobalOptionFilter"), ["OSISHeadings", "OSISFootnotes"]);
        assert_eq!(c.get("Key"), Some("a=b"));
        assert_eq!(c.get("Empty"), Some(""));
        assert_eq!(c.get("noequals"), Some(""));
        assert_eq!(c.entries().len(), 6);
    }

    #[test]
    fn white_space_around_keys_and_values() {
        let c = one(b"[S]\n  Lead  =  spaced value  \n Description = d\nTabs=\tx\t\n");
        assert_eq!(c.get("Lead  "), Some("spaced value"));
        assert_eq!(c.get("Description "), Some("d"));
        assert_eq!(c.get("Description"), None);
        assert_eq!(c.get("Tabs"), Some("x"));
    }

    #[test]
    fn continuation_lines() {
        let c = one(b"[C]\nA=one \\\n[two] \\\n  three\\\n\nAfter=x\nD=d\\\n# not a comment\nE=x \\ \nF=y\\\t\nG=z\\\\\nH=w\nLast=end \\\n");
        assert_eq!(c.get("A"), Some("one [two]   three"));
        assert_eq!(c.get("After"), Some("x"));
        assert_eq!(c.get("D"), Some("d# not a comment"));
        assert_eq!(c.get("E"), Some("x F=yG=z\\H=w"));
        assert_eq!(c.get("Last"), Some("end"));
        // the misread backslash: a line of only a backslash, or of 254 or 255 bytes
        let c = one(b"[C]\nA=one \\\n \\\ntwo \\\n\\\nThree words \\\nfour\nB=b\n");
        assert_eq!(c.get("A"), Some("one  two"), "a continued ' \\' goes on, a lone '\\' ends the value");
        assert_eq!(c.get("Three words four"), Some(""), "the next line is an entry of its own");
        assert_eq!(c.get("B"), Some("b"));
        let long = |n: usize| format!("[C]\nA={} \\\nnext\n", "x".repeat(n - 4));
        assert_eq!(one(long(253).as_bytes()).get("A").map(str::len), Some(253 - 2 - 1 + 4));
        for n in [254, 255, 508, 509] {
            let c = one(long(n).as_bytes());
            assert_eq!(c.get("A").map(str::len), Some(n - 4), "{n}");
            assert_eq!(c.get("next"), Some(""), "{n}");
        }
        let c = one(b"[C]\nA=a\n  \\\nB=b\n");
        assert_eq!(c.get("\\"), Some(""), "a new line ' \\' is read without its leading space: a lone backslash");
    }

    #[test]
    fn a_later_section_replaces_key_by_key() {
        let mut c = one(b"[D]\nModDrv=zText\nDescription=a\nOnly_a=1\nFeature=x\nFeature=y\n");
        c.merge(one(b"[D]\nDescription=b\nOnly_b=1\nFeature=z\n"));
        assert_eq!(c.get("Description"), Some("b"));
        assert_eq!(c.all("Feature"), ["z"]);
        assert_eq!((c.get("ModDrv"), c.get("Only_a"), c.get("Only_b")), (Some("zText"), Some("1"), Some("1")));
    }

    #[test]
    fn line_ends_bom_and_zero_bytes() {
        let c = one(b"\xEF\xBB\xBF[Crlf]\r\nModDrv=zText\r\nDescription=crlf \\\r\n  next\r\nA=x\x00y\nB=b\n");
        assert_eq!(c.name, "Crlf");
        assert_eq!(c.span, 3..c.span.end);
        assert_eq!(c.get("Description"), Some("crlf   next"));
        assert_eq!(c.get("A"), Some("x"));
        assert_eq!(c.get("B"), Some("b"));
    }

    #[test]
    fn sections_comments_and_names() {
        let all = sections_of_file(
            b"ModDrv=ignored\n  [ Spaced ]  \n# c=1\n  # d=1\n;semi=1\n[Tail] text\nA=1\n[ Spaced ]\nB=2\n[Open\nC=3\n",
        );
        let names: Vec<_> = all.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, [" Spaced ", "Tail", "Open"]);
        assert_eq!(all[0].entries().len(), 1);
        assert_eq!(all[0].get(";semi"), Some("1"));
        assert_eq!(all[1].get("A"), Some("1"));
        assert_eq!(all[1].get("B"), None, "a repeated section is ignored");
        assert_eq!(all[2].get("C"), Some("3"));
    }

    #[test]
    fn spans_cover_each_section() {
        let text = b"[A]\nx=1\n\n[B]\ny=2\n";
        let all = sections_of_file(text);
        assert_eq!(&text[all[0].span.clone()], b"[A]\nx=1\n\n");
        assert_eq!(&text[all[1].span.clone()], b"[B]\ny=2\n");
    }

    #[test]
    fn latin1_values_are_windows_1252_and_kept_as_bytes() {
        let c = one(b"[L]\nDescription=caf\xe9 \x93q\x94\nCipherKey=k\xe9y\n");
        assert_eq!(c.get("Description"), Some("café \u{201C}q\u{201D}"));
        assert_eq!(c.raw("CipherKey"), Some(&b"k\xe9y"[..]));
    }

    #[test]
    fn data_path() {
        let c = Conf::from_pairs("M", [("DataPath", "./modules/texts/ztext/kjv/")]);
        assert_eq!(c.data_path(), Some("modules/texts/ztext/kjv/"));
        let c = Conf::from_pairs("M", [("DataPath", "/\\./x")]);
        assert_eq!(c.data_path(), Some("x"));
        let c = Conf::from_pairs("M", [("DataPath", "./modules/../../etc")]);
        assert_eq!(c.data_path(), None);
    }
}
