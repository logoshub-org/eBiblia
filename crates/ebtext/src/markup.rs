// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The tolerant tokenizer for the XML-shaped markup SWORD modules store (OSIS, ThML, TEI), as ScriptureViewer's
//! `MarkupTokenizer`: tags, quoted attributes, self-closing tags, text and the five predefined entities and numeric
//! references. It never fails: a `<` that starts no markup stays text, and a tag cut off by the end of the input is
//! dropped (real modules hold entries truncated mid-tag). Balance is the builders' concern.

/// A tag's attributes, in the order first given; a name given twice keeps its last value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes(Vec<(String, String)>);

impl Attributes {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    fn set(&mut self, name: String, value: String) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name, value)),
        }
    }
}

/// Receives what the tokenizer reads.
pub trait MarkupSink {
    /// An opening tag; for a self-closing one (`<l sID="x"/>`) no `end_element` follows.
    fn start_element(&mut self, name: &str, attributes: &Attributes, self_closing: bool);
    fn characters(&mut self, text: &str);
    fn end_element(&mut self, name: &str);
}

/// Reads `input` into `sink`.
pub fn tokenize<S: MarkupSink + ?Sized>(input: &str, sink: &mut S) {
    let b: Vec<char> = input.chars().collect();
    Scanner { b: &b }.run(sink);
}

enum Markup {
    Start {
        name: String,
        attributes: Attributes,
        self_closing: bool,
        next: usize,
    },
    End {
        name: String,
        next: usize,
    },
    Cdata {
        text: String,
        next: usize,
    },
    Skipped {
        next: usize,
    },
    /// a `<` that starts no markup: text
    Text,
    Truncated,
}

struct Scanner<'a> {
    b: &'a [char],
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == ':'
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-' || c == '.'
}

impl Scanner<'_> {
    fn string(&self, from: usize, to: usize) -> String {
        self.b[from..to].iter().collect()
    }

    fn run<S: MarkupSink + ?Sized>(&self, sink: &mut S) {
        let n = self.b.len();
        let mut i = 0;
        let mut text_start = 0;
        while i < n {
            if self.b[i] != '<' {
                i += 1;
                continue;
            }
            let markup_at = i;
            let parsed = self.parse_markup(markup_at);
            match parsed {
                Markup::Text => {
                    i += 1;
                    continue;
                }
                Markup::Truncated => {
                    self.flush_text(text_start, markup_at, sink);
                    return;
                }
                _ => {}
            }
            self.flush_text(text_start, markup_at, sink);
            match parsed {
                Markup::Start { name, attributes, self_closing, next } => {
                    sink.start_element(&name, &attributes, self_closing);
                    i = next;
                }
                Markup::End { name, next } => {
                    sink.end_element(&name);
                    i = next;
                }
                Markup::Cdata { text, next } => {
                    if !text.is_empty() {
                        sink.characters(&text);
                    }
                    i = next;
                }
                Markup::Skipped { next } => i = next,
                Markup::Text | Markup::Truncated => {}
            }
            text_start = i;
        }
        self.flush_text(text_start, n, sink);
    }

    fn flush_text<S: MarkupSink + ?Sized>(&self, from: usize, to: usize, sink: &mut S) {
        if to > from {
            sink.characters(&self.decode_entities(from, to));
        }
    }

    fn index_of(&self, c: char, from: usize) -> Option<usize> {
        self.b.get(from..)?.iter().position(|&x| x == c).map(|p| p + from)
    }

    fn find(&self, pattern: &[char], from: usize) -> Option<usize> {
        let n = self.b.len();
        let mut k = from;
        while k + pattern.len() <= n {
            if &self.b[k..k + pattern.len()] == pattern {
                return Some(k);
            }
            k += 1;
        }
        None
    }

    fn parse_markup(&self, start: usize) -> Markup {
        let n = self.b.len();
        if start + 1 >= n {
            return Markup::Text;
        }
        let c = self.b[start + 1];
        if c == '/' {
            return self.parse_end_tag(start);
        }
        if c == '!' || c == '?' {
            return self.parse_declaration(start);
        }
        if is_name_start(c) {
            return self.parse_start_tag(start);
        }
        Markup::Text
    }

    fn parse_end_tag(&self, start: usize) -> Markup {
        let n = self.b.len();
        let mut j = start + 2;
        if j >= n || !is_name_start(self.b[j]) {
            return Markup::Text;
        }
        let name_start = j;
        while j < n && is_name_char(self.b[j]) {
            j += 1;
        }
        let name = self.string(name_start, j);
        while j < n && is_space(self.b[j]) {
            j += 1;
        }
        if j >= n {
            return Markup::Truncated;
        }
        if self.b[j] != '>' {
            return Markup::Text;
        }
        Markup::End { name, next: j + 1 }
    }

    fn parse_start_tag(&self, start: usize) -> Markup {
        let b = self.b;
        let n = b.len();
        let mut j = start + 1;
        let name_start = j;
        while j < n && is_name_char(b[j]) {
            j += 1;
        }
        let name = self.string(name_start, j);
        let mut attributes = Attributes::default();
        loop {
            while j < n && is_space(b[j]) {
                j += 1;
            }
            if j >= n {
                return Markup::Truncated;
            }
            if b[j] == '>' {
                return Markup::Start { name, attributes, self_closing: false, next: j + 1 };
            }
            if b[j] == '/' {
                if j + 1 < n && b[j + 1] == '>' {
                    return Markup::Start { name, attributes, self_closing: true, next: j + 2 };
                }
                j += 1;
                continue;
            }
            let attr_start = j;
            while j < n && !is_space(b[j]) && b[j] != '=' && b[j] != '>' && b[j] != '/' {
                j += 1;
            }
            if j <= attr_start {
                j += 1;
                continue;
            }
            let attr_name = self.string(attr_start, j);
            while j < n && is_space(b[j]) {
                j += 1;
            }
            let mut value = String::new();
            if j < n && b[j] == '=' {
                j += 1;
                while j < n && is_space(b[j]) {
                    j += 1;
                }
                if j >= n {
                    return Markup::Truncated;
                }
                if b[j] == '"' || b[j] == '\'' {
                    let Some(close) = self.index_of(b[j], j + 1) else { return Markup::Truncated };
                    value = self.decode_entities(j + 1, close);
                    j = close + 1;
                } else {
                    let value_start = j;
                    while j < n && !is_space(b[j]) && b[j] != '>' {
                        j += 1;
                    }
                    value = self.decode_entities(value_start, j);
                }
            }
            attributes.set(attr_name, value);
        }
    }

    /// `<!-- -->`, `<?…?>`, `<!DOCTYPE …>` are skipped; `<![CDATA[…]]>` is literal text.
    fn parse_declaration(&self, start: usize) -> Markup {
        let b = self.b;
        let n = b.len();
        if b[start + 1] == '?' {
            return match self.find(&['?', '>'], start + 2) {
                Some(end) => Markup::Skipped { next: end + 2 },
                None => Markup::Truncated,
            };
        }
        if start + 3 < n && b[start + 2] == '-' && b[start + 3] == '-' {
            return match self.find(&['-', '-', '>'], start + 4) {
                Some(end) => Markup::Skipped { next: end + 3 },
                None => Markup::Truncated,
            };
        }
        let cdata: Vec<char> = "<![CDATA[".chars().collect();
        if b.len() >= start + cdata.len() && b[start..start + cdata.len()] == cdata[..] {
            return match self.find(&[']', ']', '>'], start + cdata.len()) {
                Some(end) => Markup::Cdata { text: self.string(start + cdata.len(), end), next: end + 3 },
                None => Markup::Truncated,
            };
        }
        match self.index_of('>', start + 2) {
            Some(end) => Markup::Skipped { next: end + 1 },
            None => Markup::Truncated,
        }
    }

    /// Decodes `&amp; &lt; &gt; &quot; &apos;` and numeric references; anything else passes through, `&` and all.
    fn decode_entities(&self, from: usize, to: usize) -> String {
        let b = self.b;
        if !b[from..to].contains(&'&') {
            return self.string(from, to);
        }
        let mut out = String::new();
        let mut run_start = from;
        let mut k = from;
        while k < to {
            if b[k] == '&' {
                if let Some((scalar, next)) = self.entity(k, to) {
                    out.extend(&b[run_start..k]);
                    out.push(scalar);
                    k = next;
                    run_start = k;
                    continue;
                }
            }
            k += 1;
        }
        out.extend(&b[run_start..to]);
        out
    }

    fn entity(&self, amp: usize, end: usize) -> Option<(char, usize)> {
        let b = self.b;
        let limit = end.min(amp + 12);
        let mut semi = amp + 1;
        while semi < limit && b[semi] != ';' {
            semi += 1;
        }
        if !(semi < limit && b[semi] == ';' && semi > amp + 1) {
            return None;
        }
        let body_start = amp + 1;
        if b[body_start] == '#' {
            let mut digits_start = body_start + 1;
            let mut radix = 10;
            if digits_start < semi && (b[digits_start] == 'x' || b[digits_start] == 'X') {
                radix = 16;
                digits_start += 1;
            }
            if digits_start >= semi {
                return None;
            }
            let mut value: u32 = 0;
            for &c in &b[digits_start..semi] {
                let d = c.to_digit(16).filter(|&d| d < radix)?;
                // to_digit(16) takes ASCII hex digits only, as the oracle's digitValue does
                value = value * radix + d;
                if value > 0x10FFFF {
                    return None;
                }
            }
            return char::from_u32(value).map(|c| (c, semi + 1));
        }
        let scalar = match self.string(body_start, semi).as_str() {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return None,
        };
        Some((scalar, semi + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Events(Vec<String>);

    impl MarkupSink for Events {
        fn start_element(&mut self, name: &str, a: &Attributes, self_closing: bool) {
            let attrs: Vec<String> = a.0.iter().map(|(n, v)| format!("{n}={v}")).collect();
            self.0.push(format!("<{name} {}{}>", attrs.join(" "), if self_closing { "/" } else { "" }));
        }
        fn characters(&mut self, text: &str) {
            self.0.push(format!("[{text}]"));
        }
        fn end_element(&mut self, name: &str) {
            self.0.push(format!("</{name}>"));
        }
    }

    fn events(input: &str) -> String {
        let mut e = Events::default();
        tokenize(input, &mut e);
        e.0.join("")
    }

    #[test]
    fn tolerant() {
        assert_eq!(events("1 < 2 &amp; <w lemma='a&gt;' x=y>b</w>"), "[1 < 2 & ]<w lemma=a> x=y>[b]</w>");
        assert_eq!(events("text <div eID=\""), "[text ]");
        assert_eq!(events("a<l sID=\"1\"/>&#x3b1;&#945;&bogus;&#xD800;"), "[a]<l sID=1/>[αα&bogus;&#xD800;]");
        assert_eq!(events("<!-- c --><![CDATA[<x>]]><?pi?>"), "[<x>]");
        assert_eq!(events("<a b=1 b=2>"), "<a b=2>");
        assert_eq!(events("</w"), "");
    }
}
