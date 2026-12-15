// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! GBF (General Bible Format) entries, made into text as ScriptureViewer's `GBFParser` makes them: each entry is
//! rewritten as OSIS and parsed by the OSIS parser, so GBF gets the same words, Strong's markers, red letter, notes and
//! paragraph rules.
//!
//!   FI…Fi italic   FO…Fo italic   FB…Fb bold   FR…Fr words of Jesus   TT…Tt book title   TH…Th psalm title
//!   TS…Ts a heading   RF…Rf a footnote   CM a paragraph   CL a line break   CT/CG `<`/`>`   CA123 a character
//!   WG976/WH a Strong's number for the word before it (or after it, when it follows a space)   WT… a morphology code
//!   #Mt 1:1-17| a reference mark   <head>…</head> hidden   anything else: not shown, its text kept
//!
//! Hard-wrapped entries (DTN, TFG) end their lines where the printed edition did: a blank line is a paragraph and one
//! line end a space, except beside a line indented eight spaces or more, which keeps its own line.

use crate::model::ParsedText;
use crate::osis::{self, OsisOptions};
use crate::unicode;
use crate::Profile;

/// How a GBF entry's line ends are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBreaks {
    /// A blank line is a paragraph; a line end inside one is a space.
    Reflow,
    /// Every line end is a line break.
    Preserve,
}

/// A chapter's entries, `(verse, text)` in order, as one stream. A commentary shows each verse on its own line.
pub fn parse_chapter(entries: &[(u32, &str)], options: OsisOptions, profile: Profile) -> ParsedText {
    let converted: Vec<(u32, String)> =
        entries.iter().map(|&(verse, text)| (verse, to_osis(text, LineBreaks::Reflow))).collect();
    let refs: Vec<(u32, &str)> = converted.iter().map(|(v, t)| (*v, t.as_str())).collect();
    let parsed = osis::parse_chapter(&refs, options, profile);
    if profile == Profile::Commentary {
        parsed.with_verses_on_their_own_lines()
    } else {
        parsed
    }
}

/// One entry with no verse around it.
pub fn parse(entry: &str, options: OsisOptions) -> ParsedText {
    osis::parse(&to_osis(entry, LineBreaks::Reflow), options)
}

enum Token {
    Text(String),
    Tag(String),
    Paragraph,
    LineBreak,
}

/// Stands for a paragraph while lines are joined (a private-use code point no module uses).
const PARAGRAPH_MARK: char = '\u{E000}';
const CENTRED_INDENT: usize = 8;

/// The lines of `s`: CR LF, CR and LF each end one; empty lines kept.
pub(crate) fn lines(s: &str) -> Vec<Vec<char>> {
    let codes: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut k = 0;
    while k < codes.len() {
        let c = codes[k];
        if c == '\n' || c == '\r' {
            out.push(codes[start..k].to_vec());
            if c == '\r' && k + 1 < codes.len() && codes[k + 1] == '\n' {
                k += 1;
            }
            start = k + 1;
        }
        k += 1;
    }
    out.push(codes[start..].to_vec());
    out
}

/// The entry as OSIS. Tolerant: an unknown tag is dropped, an unterminated `<` is text.
pub fn to_osis(gbf: &str, line_breaks: LineBreaks) -> String {
    let mut converter = Converter::default();
    for token in tokens(gbf, line_breaks) {
        match token {
            Token::Text(s) => converter.text(&s),
            Token::Paragraph => converter.markup("<milestone type=\"x-p\"/>"),
            Token::LineBreak => converter.markup("<lb/>"),
            Token::Tag(t) => converter.tag(&t),
        }
    }
    converter.render()
}

fn tokens(gbf: &str, line_breaks: LineBreaks) -> Vec<Token> {
    let lines = lines(gbf);
    let mut marked: Vec<char> = Vec::new();
    let mut blank = 0;
    let mut previous_centred = false;
    for (index, line) in lines.iter().enumerate() {
        let line: Vec<char> = line.iter().copied().filter(|&c| c != '\0').collect();
        let is_blank = line.iter().all(|&c| c == ' ' || c == '\t' || c == '\u{A0}');
        let indent = line.iter().take_while(|&&c| c == ' ').count();
        let centred = !is_blank && indent >= CENTRED_INDENT;
        if is_blank && index > 0 {
            blank += 1;
        }
        if index > 0 && (!is_blank || index == lines.len() - 1) {
            let keeps_line = line_breaks == LineBreaks::Preserve || centred || previous_centred;
            marked.push(if blank > 0 {
                PARAGRAPH_MARK
            } else if keeps_line {
                '\n'
            } else {
                ' '
            });
            blank = 0;
        }
        if !is_blank {
            marked.extend_from_slice(&line);
            previous_centred = centred;
        }
    }
    let mut result = Vec::new();
    let mut run = String::new();
    let mut i = 0;
    while i < marked.len() {
        let c = marked[i];
        if c == '<' {
            if let Some(close) = closing_index(&marked, i + 1) {
                if !run.is_empty() {
                    result.push(Token::Text(std::mem::take(&mut run)));
                }
                let tag: String = marked[i + 1..close].iter().filter(|&&c| c != PARAGRAPH_MARK && c != '\n').collect();
                result.push(Token::Tag(tag));
                i = close + 1;
                continue;
            }
        }
        if c == PARAGRAPH_MARK {
            if !run.is_empty() {
                result.push(Token::Text(std::mem::take(&mut run)));
            }
            result.push(Token::Paragraph);
        } else if c == '\n' {
            if !run.is_empty() {
                result.push(Token::Text(std::mem::take(&mut run)));
            }
            result.push(Token::LineBreak);
        } else {
            run.push(c);
        }
        i += 1;
    }
    if !run.is_empty() {
        result.push(Token::Text(run));
    }
    result
}

/// The `>` that ends a tag opened just before `from`, or None when another `<` comes first.
fn closing_index(codes: &[char], from: usize) -> Option<usize> {
    for (j, &c) in codes.iter().enumerate().skip(from) {
        if c == '>' {
            return Some(j);
        }
        if c == '<' {
            return None;
        }
    }
    None
}

#[derive(Clone)]
enum Piece {
    Text(String),
    Markup(String),
    Word { core: String, lemmas: Vec<String>, morphs: Vec<String> },
}

#[derive(Default)]
struct Converter {
    pieces: Vec<Piece>,
    carry_lemmas: Vec<String>,
    carry_morphs: Vec<String>,
    hidden: bool,
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn trimmed_horizontal(s: &[char]) -> String {
    let mut start = 0;
    let mut end = s.len();
    while start < end && unicode::is_horizontal_white_space(s[start] as u32) {
        start += 1;
    }
    while end > start && unicode::is_horizontal_white_space(s[end - 1] as u32) {
        end -= 1;
    }
    s[start..end].iter().collect()
}

impl Converter {
    fn markup(&mut self, s: &str) {
        self.pieces.push(Piece::Markup(s.to_string()));
    }

    fn text(&mut self, s: &str) {
        if s.is_empty() || self.hidden {
            return;
        }
        if !(s.contains('#') && s.contains('|')) {
            self.plain(s);
            return;
        }
        let codes: Vec<char> = s.chars().collect();
        let mut rest = 0;
        while let Some(mark) = next_reference_mark(&codes, rest) {
            if mark.start > rest {
                self.plain(&codes[rest..mark.start].iter().collect::<String>());
            }
            self.markup(&format!("<reference passage=\"{}\">", escaped(&mark.passage)));
            self.pieces.push(Piece::Text(mark.display));
            self.markup("</reference>");
            rest = mark.end;
        }
        if rest < codes.len() {
            self.plain(&codes[rest..].iter().collect::<String>());
        }
    }

    fn plain(&mut self, s: &str) {
        if !self.carry_lemmas.is_empty() || !self.carry_morphs.is_empty() {
            if let Some(split) = first_word(s) {
                if !split.prefix.is_empty() {
                    self.pieces.push(Piece::Text(split.prefix));
                }
                self.pieces.push(Piece::Word {
                    core: split.core,
                    lemmas: std::mem::take(&mut self.carry_lemmas),
                    morphs: std::mem::take(&mut self.carry_morphs),
                });
                if !split.suffix.is_empty() {
                    self.pieces.push(Piece::Text(split.suffix));
                }
                return;
            }
        }
        self.pieces.push(Piece::Text(s.to_string()));
    }

    fn tag(&mut self, t: &str) {
        match t {
            "FI" => self.markup("<transChange type=\"added\">"),
            "Fi" => self.markup("</transChange>"),
            "FO" => self.markup("<hi type=\"italic\">"),
            "FB" => self.markup("<hi type=\"bold\">"),
            "Fo" | "Fb" => self.markup("</hi>"),
            "FR" => self.markup("<q who=\"Jesus\" marker=\"\">"),
            "Fr" => self.markup("</q>"),
            "TT" => self.markup("<title type=\"main\">"),
            "Tt" => self.markup("</title>"),
            "TH" => self.markup("<title type=\"psalm\" canonical=\"true\">"),
            "Th" => self.markup("</title>"),
            "Ts" => self.markup("</title>"),
            "Rf" => self.markup("</note>"),
            "CM" => self.markup("<milestone type=\"x-p\"/>"),
            "CL" => self.markup("<lb/>"),
            "I" | "i" | "em" => self.markup("<hi type=\"italic\">"),
            "/I" | "/i" | "/em" => self.markup("</hi>"),
            "B" | "b" => self.markup("<hi type=\"bold\">"),
            "/B" | "/b" => self.markup("</hi>"),
            "CT" => self.text("<"),
            "CG" => self.text(">"),
            _ => {
                if t.starts_with("TS") {
                    self.markup("<title>");
                } else if t == "RF" || t.starts_with("RF ") {
                    self.markup("<note type=\"x-StudyNote\">");
                } else if let Some(character) = t.strip_prefix("CA").and_then(character_of) {
                    self.text(&character);
                } else if is_strongs_tense(t) {
                    self.number(&format!("T{}", &t[2..]), true, "strongMorph");
                } else if let Some(rest) = t.strip_prefix("WT") {
                    self.number(rest, true, "robinson");
                } else if t.starts_with("WG") || t.starts_with("WH") {
                    self.number(&t[1..], false, "robinson");
                } else if t == "head" || t.starts_with("head ") {
                    self.hidden = true;
                } else if t == "/head" {
                    self.hidden = false;
                }
            }
        }
    }

    /// A Strong's number or a morphology code, put on the word before it (the last text before any closing tags), or
    /// carried to the next word when none is there.
    fn number(&mut self, raw: &str, morph: bool, scheme: &str) {
        let value: String = raw.chars().filter(|&c| !unicode::is_white_space(c as u32)).collect();
        if value.is_empty() {
            return;
        }
        let value = if morph { format!("{scheme}:{value}") } else { format!("strong:{value}") };
        let mut index = self.pieces.len();
        while index > 0 && matches!(&self.pieces[index - 1], Piece::Markup(m) if m.starts_with("</")) {
            index -= 1;
        }
        if index > 0 {
            let index = index - 1;
            match &mut self.pieces[index] {
                Piece::Word { lemmas, morphs, .. } => {
                    if morph {
                        morphs.push(value);
                    } else {
                        lemmas.push(value);
                    }
                    return;
                }
                Piece::Text(t) => {
                    if let Some(split) = last_word(t) {
                        self.pieces.remove(index);
                        let mut at = index;
                        if !split.prefix.is_empty() {
                            self.pieces.insert(at, Piece::Text(split.prefix));
                            at += 1;
                        }
                        let (lemmas, morphs) = if morph { (vec![], vec![value]) } else { (vec![value], vec![]) };
                        self.pieces.insert(at, Piece::Word { core: split.core, lemmas, morphs });
                        at += 1;
                        if !split.suffix.is_empty() {
                            self.pieces.insert(at, Piece::Text(split.suffix));
                        }
                        return;
                    }
                }
                Piece::Markup(_) => {}
            }
        }
        if morph {
            self.carry_morphs.push(value);
        } else {
            self.carry_lemmas.push(value);
        }
    }

    fn render(&self) -> String {
        let mut out = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(s) => out += &escaped(s),
                Piece::Markup(s) => out += s,
                Piece::Word { core, lemmas, morphs } => {
                    out += "<w";
                    if !lemmas.is_empty() {
                        out += &format!(" lemma=\"{}\"", escaped(&lemmas.join(" ")));
                    }
                    if !morphs.is_empty() {
                        out += &format!(" morph=\"{}\"", escaped(&morphs.join(" ")));
                    }
                    out += &format!(">{}</w>", escaped(core));
                }
            }
        }
        out
    }
}

/// `WTG5719`, `WTH8804`: a Strong's tense number, not a Robinson code.
fn is_strongs_tense(tag: &str) -> bool {
    if !(tag.starts_with("WTG") || tag.starts_with("WTH")) {
        return false;
    }
    let rest: Vec<char> = tag[3..].chars().filter(|&c| !unicode::is_white_space(c as u32)).collect();
    !rest.is_empty() && rest.iter().all(|c| c.is_ascii_digit())
}

/// `CA123`: the character with that code, or None.
fn character_of(raw: &str) -> Option<String> {
    let codes: Vec<char> = raw.chars().collect();
    let code = crate::osis::swift_int(&trimmed_horizontal(&codes))?;
    if code < 0 {
        return None;
    }
    char::from_u32(u32::try_from(code).ok()?).map(String::from)
}

struct ReferenceMark {
    start: usize,
    end: usize,
    display: String,
    passage: String,
}

/// `#Mt 4:12 Mr 1:14 Lu 3:19,20|`: the next reference mark at or after `from`, its text, and its references as one
/// list (`Mt 4:12; Mr 1:14; Lu 3:19,20`).
fn next_reference_mark(codes: &[char], from: usize) -> Option<ReferenceMark> {
    let mut search = from;
    loop {
        let hash = codes.get(search..)?.iter().position(|&c| c == '#')? + search;
        let after = hash + 1;
        let bar = codes.get(after..)?.iter().position(|&c| c == '|')? + after;
        let inside = &codes[after..bar];
        let has_number = inside.iter().any(|&c| unicode::is_number(c as u32));
        let clean = !inside.iter().any(|&c| c == '#' || c == PARAGRAPH_MARK || c == '\n');
        if bar - after <= 80 && has_number && clean {
            let display = trimmed_horizontal(inside);
            let passage = separated_references(&display);
            return Some(ReferenceMark { start: hash, end: bar + 1, display, passage });
        }
        search = after;
    }
}

/// A space after a verse number and before the next book's name becomes "; ".
fn separated_references(display: &str) -> String {
    let c: Vec<char> = display.chars().collect();
    let mut out = String::new();
    for i in 0..c.len() {
        if c[i] == ' ' && ends_verse_number(&c, i) && starts_book_reference(&c, i + 1) {
            out += "; ";
        } else {
            out.push(c[i]);
        }
    }
    out
}

fn ends_verse_number(c: &[char], index: usize) -> bool {
    let mut digits = 0;
    let mut k = index as isize - 1;
    while k >= 0 && digits < 4 && unicode::is_decimal_digit(c[k as usize] as u32) {
        digits += 1;
        k -= 1;
    }
    if !(1..=3).contains(&digits) || k < 0 {
        return false;
    }
    matches!(c[k as usize], ':' | ',' | '-')
}

fn starts_book_reference(c: &[char], index: usize) -> bool {
    if index + 1 < c.len() && unicode::is_decimal_digit(c[index] as u32) && c[index + 1] == ' ' {
        return book_then_number(c, index + 2);
    }
    book_then_number(c, index)
}

fn book_then_number(c: &[char], index: usize) -> bool {
    let mut k = index;
    while k < c.len() && c[k].is_ascii_alphabetic() {
        k += 1;
    }
    if k == index {
        return false;
    }
    if k < c.len() && c[k] == '.' {
        k += 1;
    }
    k + 1 < c.len() && c[k] == ' ' && unicode::is_decimal_digit(c[k + 1] as u32)
}

struct WordSplit {
    prefix: String,
    core: String,
    suffix: String,
}

fn is_edge(c: char) -> bool {
    let v = c as u32;
    unicode::is_white_space(v) || unicode::is_punctuation(v) || unicode::is_symbol(v) || c == PARAGRAPH_MARK
}

fn is_break(c: char) -> bool {
    unicode::is_white_space(c as u32) || c == PARAGRAPH_MARK
}

/// The word that ends `s`, when `s` ends in the word or its punctuation but not in a space.
fn last_word(s: &str) -> Option<WordSplit> {
    let c: Vec<char> = s.chars().collect();
    let &last = c.last()?;
    if is_break(last) {
        return None;
    }
    let mut end = c.len();
    while end > 0 && is_edge(c[end - 1]) {
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    let mut start = end;
    while start > 0 && !is_break(c[start - 1]) {
        start -= 1;
    }
    while start < end && is_edge(c[start]) {
        start += 1;
    }
    if start >= end {
        return None;
    }
    Some(WordSplit {
        prefix: c[..start].iter().collect(),
        core: c[start..end].iter().collect(),
        suffix: c[end..].iter().collect(),
    })
}

/// The first word of `s`.
fn first_word(s: &str) -> Option<WordSplit> {
    let c: Vec<char> = s.chars().collect();
    let mut start = 0;
    while start < c.len() && is_edge(c[start]) {
        start += 1;
    }
    if start >= c.len() {
        return None;
    }
    let mut end = start;
    while end < c.len() && !is_break(c[end]) {
        end += 1;
    }
    let mut core = end;
    while core > start && is_edge(c[core - 1]) {
        core -= 1;
    }
    Some(WordSplit {
        prefix: c[..start].iter().collect(),
        core: c[start..core].iter().collect(),
        suffix: c[core..].iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts() {
        assert_eq!(
            to_osis("In the beginning<WH07225> God<FI>was<Fi>", LineBreaks::Reflow),
            "In the <w lemma=\"strong:H07225\">beginning</w> God<transChange type=\"added\">was</transChange>"
        );
        // a number after a space belongs to the word after it
        assert_eq!(to_osis(", <WG 1223> волею", LineBreaks::Reflow), ",  <w lemma=\"strong:G1223\">волею</w>");
        assert_eq!(
            to_osis("see #Mt 4:12 Mr 1:14|.", LineBreaks::Reflow),
            "see <reference passage=\"Mt 4:12; Mr 1:14\">Mt 4:12 Mr 1:14</reference>."
        );
        assert_eq!(to_osis("a<WTG5719>", LineBreaks::Reflow), "<w morph=\"strongMorph:TG5719\">a</w>");
        assert_eq!(to_osis("one\n\ntwo\nthree", LineBreaks::Reflow), "one<milestone type=\"x-p\"/>two three");
    }
}
