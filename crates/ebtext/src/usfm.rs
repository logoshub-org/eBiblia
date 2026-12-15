// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! USFM Bibles made into text, as ScriptureViewer's `ScriptureTextUSFM` makes them: a folder of
//! book files, each book indexed by its chapters once, and a chapter parsed through the shared builder the OSIS parser
//! uses, so both formats get the same breaks, verse numbers, word anchors and notes. Chapter 1 also carries the book's
//! titles and introduction, as verse 0.
//!
//! USFM is a stream of point markers, not a tree: a paragraph marker ends the paragraph before it and every character
//! style still open in it; `\v` and `\c` are points (a verse runs to the next `\v`; its number is the first word after
//! the marker: `1-2` a bridge, `3a` a part, `\vp` the printed number); a character style runs to its end marker
//! (`\nd …\nd*`, nested `\+nd`), with attributes after a `|`; a note starts with a caller and is made of parts;
//! milestones carry data not shown, except a quotation by Jesus (`\qt-s |who="Jesus"\*`), which is red letter.

use crate::builder::{has_content, is_markup_space, Builder, SpanHandle};
use crate::model::{Attribute, GateKind, NoteKind, ParagraphRole, ParsedText};
use crate::unicode;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// Tokens

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// `\name` (or `\+name`, nested inside another character style).
    Marker(String),
    /// `\name*`; `\*` has the empty name.
    End(String),
    Text(String),
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-'
}

/// The text as tokens: a marker takes one space or line end after it; a backslash not before a name is text.
fn tokens(source: &str) -> Vec<Token> {
    let codes: Vec<char> = source.chars().collect();
    let n = codes.len();
    let mut result = Vec::new();
    let mut text = String::new();
    let mut index = 0;
    while index < n {
        let c = codes[index];
        if c != '\\' {
            text.push(c);
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if cursor < n && codes[cursor] == '+' {
            cursor += 1;
        }
        let name_start = cursor;
        while cursor < n && is_name_char(codes[cursor]) {
            cursor += 1;
        }
        let name: String = codes[name_start..cursor].iter().collect();
        if cursor < n && codes[cursor] == '*' {
            if !text.is_empty() {
                result.push(Token::Text(std::mem::take(&mut text)));
            }
            result.push(Token::End(name));
            index = cursor + 1;
            continue;
        }
        if cursor == name_start {
            text.push(c);
            index += 1;
            continue;
        }
        if !text.is_empty() {
            result.push(Token::Text(std::mem::take(&mut text)));
        }
        result.push(Token::Marker(name));
        if cursor < n {
            match codes[cursor] {
                ' ' | '\t' | '\n' => cursor += 1,
                '\r' => {
                    cursor += 1;
                    if cursor < n && codes[cursor] == '\n' {
                        cursor += 1;
                    }
                }
                _ => {}
            }
        }
        index = cursor;
    }
    if !text.is_empty() {
        result.push(Token::Text(text));
    }
    result
}

// Markers

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Plain,
    Italic,
    Bold,
    BoldItalic,
    Small,
    Superscript,
    DivineName,
    RedLetter,
    Word,
    Link,
    Ruby,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Identification,
    Chapter,
    Verse,
    Heading(ParagraphRole, bool),
    Paragraph(Option<ParagraphRole>),
    NoBreak,
    BlankLine,
    Character(Style),
    Note(bool),
    NotePart(bool),
    AlternateVerse,
    AlternateChapter,
    PublishedVerse,
    PublishedChapter,
    HiddenCharacter,
    Milestone,
    SidebarStart,
    SidebarEnd,
}

/// What a marker is, by its name (`q2`, `w`, `zaln-s`); numbered markers by their base name, the number as a level
/// (`s2e`, a section's ending, is level 2). Unknown markers are character styles shown as plain text.
fn named(name: &str) -> Marker {
    use Marker::*;
    use ParagraphRole as R;
    if name.ends_with("-s") || name.ends_with("-e") || name == "ts" || name == "zms" {
        return Milestone;
    }
    let digit = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    let base = &name[..digit];
    let numbered = digit < name.len();
    let level = name[digit..].trim_end_matches('e').parse::<i64>().unwrap_or(1);
    let role = |base: &str| R::numbered(base, level).expect("a numbered role");
    match base {
        "id" | "usfm" | "ide" | "sts" | "rem" | "h" | "toc" | "toca" | "periph" | "restore" | "pubinfo" => {
            Identification
        }
        "c" => Chapter,
        "v" => Verse,
        "mt" | "mte" | "imt" | "imte" | "ms" | "s" | "is" => Heading(role(base), false),
        "mse" => Heading(R::Ms1, false),
        "mr" | "imr" => Heading(R::Mr, false),
        "sr" => Heading(R::Sr, false),
        "iot" => Heading(R::Iot, false),
        "r" => Heading(R::R, false),
        "sp" => Heading(R::Sp, true),
        "d" => Heading(R::D, true),
        "qa" => Heading(R::Qa, false),
        "cl" => Heading(R::Cl, false),
        "cd" => Heading(R::Cd, false),
        // ordinary paragraphs; `k1`, `k2` are a concordance's (`\k` alone is a character style)
        "p" | "ps" | "sd" | "tr" | "pb" | "erq" | "erqe" | "pub" | "pref" | "intro" | "conc" | "glo" | "idx"
        | "maps" | "cov" | "spine" => Paragraph(None),
        "k" if numbered => Paragraph(None),
        "m" => Paragraph(Some(R::M)),
        "pi" | "ph" => Paragraph(Some(role(base))),
        "psi" => Paragraph(Some(R::Pi1)),
        "phi" => Paragraph(Some(R::Ph1)),
        "mi" => Paragraph(Some(R::Mi)),
        "pc" => Paragraph(Some(R::Pc)),
        "pr" => Paragraph(Some(R::Pr)),
        "po" => Paragraph(Some(R::Po)),
        "cls" => Paragraph(Some(R::Cls)),
        "pmo" => Paragraph(Some(R::Pmo)),
        "pm" => Paragraph(Some(R::Pm)),
        "pmc" => Paragraph(Some(R::Pmc)),
        "pmr" => Paragraph(Some(R::Pmr)),
        "lit" => Paragraph(Some(R::Lit)),
        "nb" => NoBreak,
        "b" | "ib" => BlankLine,
        "q" | "qm" | "li" | "lim" | "ili" | "iq" | "io" => Paragraph(Some(role(base))),
        "qc" => Paragraph(Some(R::Qc)),
        "qd" => Paragraph(Some(R::Qd)),
        "qr" => Paragraph(Some(R::Qr)),
        "lh" => Paragraph(Some(R::Lh)),
        "lf" => Paragraph(Some(R::Lf)),
        "ip" | "ie" => Paragraph(Some(R::Ip)),
        "ipi" => Paragraph(Some(R::Ipi)),
        "im" => Paragraph(Some(R::Im)),
        "imi" => Paragraph(Some(R::Imi)),
        "ipq" => Paragraph(Some(R::Ipq)),
        "imq" => Paragraph(Some(R::Imq)),
        "ipr" => Paragraph(Some(R::Ipr)),
        "iex" => Paragraph(Some(R::Iex)),
        "add" | "tl" | "it" | "em" | "bk" | "sig" | "qs" => Character(Style::Italic),
        "bd" => Character(Style::Bold),
        "bdit" => Character(Style::BoldItalic),
        "sc" => Character(Style::Small),
        "sup" => Character(Style::Superscript),
        "nd" => Character(Style::DivineName),
        "wj" => Character(Style::RedLetter),
        "w" | "wa" | "wg" | "wh" => Character(Style::Word),
        "ref" | "jmp" => Character(Style::Link),
        "rb" => Character(Style::Ruby),
        "fig" | "cat" | "pro" => HiddenCharacter,
        "f" | "fe" | "ef" | "efe" => Note(false),
        "x" | "ex" => Note(true),
        "fr" | "xo" => NotePart(true),
        "fk" | "fq" | "fqa" | "fl" | "fw" | "fp" | "ft" | "fdc" | "fm" | "xk" | "xq" | "xt" | "xta" | "xop" | "xot"
        | "xnt" | "xdc" => NotePart(false),
        "va" => AlternateVerse,
        "ca" => AlternateChapter,
        "vp" => PublishedVerse,
        "cp" => PublishedChapter,
        "esb" => SidebarStart,
        "esbe" => SidebarEnd,
        _ => Character(Style::Plain),
    }
}

// Helpers

fn trimmed(s: &str) -> String {
    s.trim_matches(|c: char| unicode::is_white_space_or_newline(c as u32)).to_string()
}

fn trimmed_horizontal(s: &str) -> String {
    s.trim_matches(|c: char| unicode::is_horizontal_white_space(c as u32)).to_string()
}

/// `key="value"` pairs; text with no `=` is the default attribute (key ""). A key given twice keeps its last value.
fn attributes(text: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let whole = trimmed(text);
    if whole.is_empty() {
        return result;
    }
    if !whole.contains('=') {
        result.insert(String::new(), whole);
        return result;
    }
    let codes: Vec<char> = whole.chars().collect();
    let mut rest = 0;
    while let Some(equals) = codes[rest..].iter().position(|&c| c == '=').map(|p| p + rest) {
        let key = trimmed_horizontal(&codes[rest..equals].iter().collect::<String>());
        rest = equals + 1;
        let Some(open) = codes[rest..].iter().position(|&c| c == '"').map(|p| p + rest) else { break };
        let close = codes[open + 1..].iter().position(|&c| c == '"').map(|p| p + open + 1).unwrap_or(codes.len());
        result.insert(key, codes[open + 1..close].iter().collect());
        rest = if close < codes.len() { close + 1 } else { codes.len() };
    }
    result
}

/// `text` split at its first `|`.
fn split_at_bar(text: &str) -> Option<(String, String)> {
    text.split_once('|').map(|(a, b)| (a.to_string(), b.to_string()))
}

/// `//` is an optional line break: dropped, except after a colon (a URL); between two words it leaves a space.
fn without_optional_line_breaks(text: &str) -> String {
    let codes: Vec<char> = text.chars().collect();
    let mut result: Vec<char> = Vec::new();
    let mut index = 0;
    while index < codes.len() {
        if !(codes[index] == '/' && index + 1 < codes.len() && codes[index + 1] == '/') {
            result.push(codes[index]);
            index += 1;
            continue;
        }
        let before = result.last().copied();
        if before == Some(':') {
            result.push('/');
            result.push('/');
            index += 2;
            continue;
        }
        index += 2;
        if before.is_none_or(is_markup_space) {
            while index < codes.len() && is_markup_space(codes[index]) {
                index += 1;
            }
        } else if index < codes.len() && !is_markup_space(codes[index]) {
            result.push(' ');
        }
    }
    result.into_iter().collect()
}

/// The first word of `text`, and the text after the one space that ends it.
fn first_word(text: &str) -> (String, String) {
    let codes: Vec<char> = text.chars().collect();
    let mut start = 0;
    while start < codes.len() && is_markup_space(codes[start]) {
        start += 1;
    }
    if start >= codes.len() {
        return (String::new(), String::new());
    }
    let mut end = start;
    while end < codes.len() && !is_markup_space(codes[end]) {
        end += 1;
    }
    let rest = if end < codes.len() { codes[end + 1..].iter().collect() } else { String::new() };
    (codes[start..end].iter().collect(), rest)
}

#[derive(Clone, Debug)]
struct PendingVerse {
    first: u32,
    last: Option<u32>,
    label: Option<String>,
}

/// `5`, `1-2` (a bridge), `3a` or `12-13a` (printed as written).
fn verse_number(word: &str) -> Option<PendingVerse> {
    let codes: Vec<char> = word.chars().collect();
    let digits = codes.iter().take_while(|c| c.is_ascii_digit()).count();
    let first: u32 = codes[..digits].iter().collect::<String>().parse().ok()?;
    let mut rest = digits;
    let mut last = None;
    if rest < codes.len() && (codes[rest] == '-' || codes[rest] == '\u{2013}') {
        let end = rest + 1 + codes[rest + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if let Ok(value) = codes[rest + 1..end].iter().collect::<String>().parse::<u32>() {
            if value > first {
                last = Some(value);
                rest = end;
            }
        }
    }
    Some(PendingVerse { first, last, label: (rest != codes.len()).then(|| word.to_string()) })
}

/// A word's lemma tokens as OSIS writes them (`strong:H0430` for each Strong's number, `lemma.usfm:…` for a lexical
/// form) and its morphology.
fn word_attributes(text: &str) -> (Option<String>, Option<String>) {
    let pairs = attributes(text);
    let mut tokens: Vec<String> = Vec::new();
    if let Some(strong) = pairs.get("strong") {
        for piece in strong.split([',', ' ']) {
            if piece.is_empty() {
                continue;
            }
            let value = trimmed_horizontal(piece);
            if !value.is_empty() {
                tokens.push(if value.contains(':') { value } else { format!("strong:{value}") });
            }
        }
    }
    if let Some(lemma) = pairs.get("lemma").or_else(|| pairs.get("")).filter(|l| !l.is_empty()) {
        tokens.push(format!("lemma.usfm:{lemma}"));
    }
    let morph = pairs.get("x-morph").or_else(|| pairs.get("morph")).filter(|m| !m.is_empty()).cloned();
    ((!tokens.is_empty()).then(|| tokens.join(" ")), morph)
}

/// `\ref Gen 1:1|loc="GEN 1:1"\ref*`, `\jmp text|link-href="…"\jmp*`.
fn link_target(attribute_text: &str, text: &str) -> Option<String> {
    let pairs = attributes(attribute_text);
    if let Some(href) = pairs.get("link-href").filter(|h| !h.is_empty()) {
        return Some(href.clone());
    }
    let location = trimmed(pairs.get("loc").or_else(|| pairs.get("")).map(String::as_str).unwrap_or(text));
    // a target that lost its book (BSB's `\ref Song of Solomon 1:1–17|1:1-17\ref*`): the words are its numbers with the book
    let with_hyphens = text.replace(['\u{2013}', '\u{2014}'], "-");
    let book = trimmed(&with_hyphens).strip_suffix(&location).map(trimmed).unwrap_or_default();
    let lost = location.starts_with(|c: char| c.is_ascii_digit()) && !location.chars().any(char::is_alphabetic);
    let location = if lost && book.chars().any(char::is_alphabetic) { format!("{book} {location}") } else { location };
    (!location.is_empty()).then(|| format!("passage:{location}"))
}

// The builder

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expected {
    VerseNumber,
    ChapterNumber,
    NoteCaller,
}

#[derive(Clone, PartialEq, Eq)]
enum Skip {
    UntilMarker,
    Until(String),
    Milestone,
    Sidebar,
}

/// An introduction's paragraphs after a verse's text (an essay after a book's last verse): the verse ends before them,
/// unless it goes on in a later paragraph.
struct Essay {
    /// Where the verse's own text ended.
    verse_end: usize,
    /// Where the essay ended, once a paragraph of the Bible's text begins.
    over: Option<usize>,
}

struct ParagraphState {
    role: Option<ParagraphRole>,
    handle: Option<SpanHandle>,
}

struct HeadingState {
    role: ParagraphRole,
    handle: Option<SpanHandle>,
    shown: bool,
    gated: bool,
}

struct CharacterFrame {
    name: String,
    style: Style,
    handle: Option<SpanHandle>,
    /// Bold italic's second span (italic).
    second: Option<SpanHandle>,
    in_note: bool,
    attributes: String,
    in_attributes: bool,
    saw_text: bool,
    placeholder: bool,
    text: String,
}

const QUOTATION_FRAME: &str = "\0qt";

struct UsfmBuilder {
    out: Builder,
    in_prelude: bool,
    expected: Option<Expected>,
    pending_verse: Option<PendingVerse>,
    paragraph_opening: bool,
    skip: Option<Skip>,
    published_label: String,
    paragraph: Option<ParagraphState>,
    /// The kind of the last paragraph begun, which `\nb` goes on in.
    last_paragraph_role: Option<ParagraphRole>,
    heading: Option<HeadingState>,
    characters: Vec<CharacterFrame>,
    divine_name_depth: usize,
    quotation_by_jesus: bool,
    milestone_name: String,
    milestone_attributes: String,
    target_text: Option<String>,
    target_attributes: String,
    target_in_attributes: bool,
    note_name: Option<String>,
    note_id: String,
    note_is_cross_reference: bool,
    note_dropping: bool,
    note_ordinal: usize,
    essay: Option<Essay>,
}

impl UsfmBuilder {
    fn new() -> UsfmBuilder {
        let mut out = Builder::new(true);
        out.begin_verse(0, None, None); // text before the first verse: headings, the introduction
        UsfmBuilder {
            out,
            in_prelude: false,
            expected: None,
            pending_verse: None,
            paragraph_opening: false,
            skip: None,
            published_label: String::new(),
            paragraph: None,
            last_paragraph_role: None,
            heading: None,
            characters: Vec::new(),
            divine_name_depth: 0,
            quotation_by_jesus: false,
            milestone_name: String::new(),
            milestone_attributes: String::new(),
            target_text: None,
            target_attributes: String::new(),
            target_in_attributes: false,
            note_name: None,
            note_id: String::new(),
            note_is_cross_reference: false,
            note_dropping: false,
            note_ordinal: 0,
            essay: None,
        }
    }

    fn handle(&mut self, token: &Token) {
        if self.skip.is_some() && self.consume_skipped(token) {
            return;
        }
        match token {
            Token::Text(text) => self.text(text),
            Token::Marker(name) => self.marker(name),
            Token::End(name) => self.end(name),
        }
    }

    fn finish(mut self) -> ParsedText {
        if self.pending_verse.is_some() {
            self.begin_pending_verse();
        }
        self.end_block();
        if let Some(end) = self.end_essay() {
            self.out.end_verse(Some(end));
        }
        self.out.finish_parsed()
    }

    fn consume_skipped(&mut self, token: &Token) -> bool {
        let Some(current) = self.skip.clone() else { return false };
        match current {
            Skip::UntilMarker => {
                if let Token::Text(_) = token {
                    return true;
                }
                self.skip = None;
                false
            }
            Skip::Milestone => match token {
                Token::End(name) => {
                    self.finish_milestone();
                    name.is_empty()
                }
                Token::Text(text) => {
                    self.milestone_attributes += text;
                    true
                }
                Token::Marker(_) => {
                    self.finish_milestone();
                    false
                }
            },
            Skip::Until(name) => match token {
                Token::End(ended) => {
                    if *ended == name {
                        self.finish_skip(&name);
                    }
                    true
                }
                Token::Text(text) => {
                    if name == "vp" {
                        self.published_label += text;
                    }
                    true
                }
                Token::Marker(next) => {
                    if matches!(
                        named(next),
                        Marker::Verse
                            | Marker::Chapter
                            | Marker::Heading(..)
                            | Marker::Paragraph(_)
                            | Marker::BlankLine
                            | Marker::NoBreak
                            | Marker::Note(_)
                    ) {
                        self.finish_skip(&name);
                        return false;
                    }
                    true
                }
            },
            Skip::Sidebar => {
                if let Token::Marker(name) = token {
                    if name == "esbe" {
                        self.skip = None;
                    }
                }
                true
            }
        }
    }

    fn finish_milestone(&mut self) {
        self.skip = None;
        let name = std::mem::take(&mut self.milestone_name);
        let attributes_text = std::mem::take(&mut self.milestone_attributes);
        if !name.starts_with("qt") {
            return;
        }
        if name.ends_with("-s") {
            let who = attributes(&attributes_text).get("who").cloned().unwrap_or_default();
            if !who.to_lowercase().contains("jesus") || self.quotation_by_jesus {
                return;
            }
            self.quotation_by_jesus = true;
            if self.paragraph.is_some() && self.heading.is_none() {
                self.open_character(QUOTATION_FRAME, Style::RedLetter);
            }
        } else if name.ends_with("-e") {
            self.quotation_by_jesus = false;
            if let Some(index) = self.characters.iter().rposition(|c| c.name == QUOTATION_FRAME) {
                while self.characters.len() > index {
                    self.close_top_character();
                }
            }
        }
    }

    fn finish_skip(&mut self, name: &str) {
        if name == "vp" {
            let label = trimmed(&self.published_label);
            if !label.is_empty() {
                if let Some(pending) = self.pending_verse.as_mut() {
                    pending.label = Some(label);
                }
            }
            self.published_label.clear();
        }
        self.skip = None;
    }

    // Text

    fn text(&mut self, original: &str) {
        let mut text = original.to_string();
        if let Some(expecting) = self.expected.take() {
            let (word, rest) = first_word(&text);
            match expecting {
                Expected::VerseNumber => {
                    if let Some(verse) = verse_number(&word) {
                        self.pending_verse = Some(verse);
                        text = rest;
                    }
                }
                Expected::ChapterNumber | Expected::NoteCaller => text = rest,
            }
            if text.is_empty() {
                return;
            }
        }
        if self.paragraph_opening {
            let codes: Vec<char> = text.chars().collect();
            let first = codes.iter().take_while(|&&c| is_markup_space(c)).count();
            if first < codes.len() {
                self.paragraph_opening = false;
                if codes[first] == '\u{B6}' {
                    let after = first + 1 + codes[first + 1..].iter().take_while(|&&c| is_markup_space(c)).count();
                    text = codes[after..].iter().collect();
                    if text.is_empty() {
                        return;
                    }
                }
            }
        }
        if self.pending_verse.is_some() && has_content(&text) {
            self.begin_pending_verse();
        }
        if self.target_text.is_some() {
            if self.target_in_attributes {
                self.target_attributes += &text;
                return;
            }
            if let Some((before, after)) = split_at_bar(&text) {
                self.target_attributes = after;
                self.target_in_attributes = true;
                text = before;
            }
        }
        if let Some(top) = self.characters.last_mut() {
            if matches!(top.style, Style::Word | Style::Link | Style::Ruby) {
                if top.in_attributes {
                    top.attributes += &text;
                    return;
                }
                if let Some((before, after)) = split_at_bar(&text) {
                    top.attributes = after;
                    top.in_attributes = true;
                    text = before;
                    if top.style == Style::Link {
                        top.text += &text; // `content` no longer adds to it
                    }
                    if top.style == Style::Word && !top.saw_text && trimmed(&text) == "-" {
                        top.placeholder = true;
                        return;
                    }
                }
                if top.style == Style::Word && !text.is_empty() {
                    top.saw_text = true;
                }
            } else if top.name != QUOTATION_FRAME {
                // a character style's attributes (`|…` before its end marker) are not text
                if let Some((before, _)) = split_at_bar(&text) {
                    text = before;
                }
            }
        }
        self.content(&text);
    }

    fn content(&mut self, original: &str) {
        if original.is_empty() {
            return;
        }
        let mut raw = if original.contains('~') { original.replace('~', "\u{A0}") } else { original.to_string() };
        if raw.contains("//") {
            raw = without_optional_line_breaks(&raw);
        }
        if self.divine_name_depth > 0 {
            raw = raw.to_uppercase();
        }
        let in_note = self.out.in_note();
        for frame in self.characters.iter_mut() {
            // a note's words are not those of a link the note is in
            if frame.style == Style::Link && !frame.in_attributes && frame.in_note == in_note {
                frame.text += &raw;
            }
        }
        if in_note {
            if !self.note_dropping {
                self.out.append_to_note(&raw);
            }
            if let Some(target) = self.target_text.as_mut() {
                *target += &raw;
            }
            return;
        }
        if self.heading.as_ref().is_some_and(|h| !h.shown) {
            self.out.count_hidden_words(&raw);
            return;
        }
        self.out.emit(&raw);
    }

    // Markers

    fn marker(&mut self, name: &str) {
        let marker = named(name);
        if self.pending_verse.is_some() && marker != Marker::PublishedVerse {
            self.begin_pending_verse();
        }
        self.expected = None;
        self.flush_target();
        match marker {
            Marker::Identification => self.skip = Some(Skip::UntilMarker),
            Marker::Chapter => self.expected = Some(Expected::ChapterNumber),
            Marker::Verse => {
                if self.heading.as_ref().is_some_and(|h| !h.role.is_canonical()) {
                    self.close_heading();
                }
                self.close_short_lived();
                self.expected = Some(Expected::VerseNumber);
            }
            Marker::Heading(role, canonical) => {
                if self.in_prelude && role == ParagraphRole::Cl {
                    self.skip = Some(Skip::UntilMarker);
                    return;
                }
                self.start_heading(role, canonical);
            }
            Marker::Paragraph(role) => self.start_paragraph(role),
            Marker::NoBreak => self.continue_paragraph(),
            Marker::BlankLine => {
                self.end_block();
                self.out.line_break(true, false);
                self.out.line_break(true, false);
            }
            Marker::Character(style) => self.open_character(name, style),
            Marker::Note(cross) => self.open_note(name, cross),
            Marker::NotePart(dropped) => {
                if self.out.in_note() {
                    self.note_dropping = dropped;
                    if name == "xt" {
                        self.target_text = Some(String::new());
                        self.target_attributes.clear();
                        self.target_in_attributes = false;
                    }
                }
            }
            Marker::AlternateVerse => self.skip = Some(Skip::Until("va".into())),
            Marker::AlternateChapter => self.skip = Some(Skip::Until("ca".into())),
            Marker::PublishedVerse => {
                self.published_label.clear();
                self.skip = Some(Skip::Until("vp".into()));
            }
            Marker::PublishedChapter => self.skip = Some(Skip::UntilMarker),
            Marker::HiddenCharacter => self.skip = Some(Skip::Until(name.to_string())),
            Marker::Milestone => {
                self.milestone_name = name.to_string();
                self.milestone_attributes.clear();
                self.skip = Some(Skip::Milestone);
            }
            Marker::SidebarStart => self.skip = Some(Skip::Sidebar),
            Marker::SidebarEnd => {}
        }
    }

    fn end(&mut self, name: &str) {
        if name.is_empty() {
            return;
        }
        match named(name) {
            Marker::Note(_) => {
                if self.out.in_note() && self.note_name.as_deref() == Some(name) {
                    self.close_note();
                }
            }
            Marker::NotePart(_) => {
                if self.out.in_note() {
                    self.flush_target();
                    self.note_dropping = false;
                }
            }
            _ => {
                if let Some(index) = self.characters.iter().rposition(|c| c.name == name) {
                    while self.characters.len() > index {
                        self.close_top_character();
                    }
                }
            }
        }
    }

    // Verses

    fn begin_pending_verse(&mut self) {
        let Some(verse) = self.pending_verse.take() else { return };
        let end = self.end_essay().unwrap_or_else(|| self.out.content_end());
        self.out.end_verse(Some(end));
        self.out.begin_verse(verse.first, verse.last, verse.label);
    }

    /// An introduction's paragraph inside a verse: its words are the editor's, not the verse's.
    fn begin_essay(&mut self) {
        if self.out.current_verse.is_none_or(|v| v == 0) {
            return;
        }
        let end = self.out.content_end();
        match &mut self.essay {
            Some(Essay { over: None, .. }) => return,
            // straight after another, with no words of the verse between
            Some(Essay { over, .. }) if *over == Some(end) => *over = None,
            essay => *essay = Some(Essay { verse_end: end, over: None }),
        }
        self.out.editorial_depth += 1;
    }

    /// A paragraph of the Bible's text begins: the essay is over.
    fn leave_essay(&mut self) {
        if let Some(Essay { over: over @ None, .. }) = &mut self.essay {
            *over = Some(self.out.content_end());
            self.out.editorial_depth -= 1;
        }
    }

    /// Where the verse's own text ended, when an essay is the last of it.
    fn end_essay(&mut self) -> Option<usize> {
        self.leave_essay();
        let essay = self.essay.take()?;
        (essay.over == Some(self.out.content_end())).then_some(essay.verse_end)
    }

    fn close_short_lived(&mut self) {
        self.close_note();
        if let Some(index) = self.characters.iter().position(|c| c.style == Style::Word) {
            while self.characters.len() > index {
                self.close_top_character();
            }
        }
    }

    // Paragraphs and headings

    fn start_paragraph(&mut self, role: Option<ParagraphRole>) {
        self.end_block();
        if role.is_some_and(|r| !r.is_canonical()) {
            self.begin_essay();
        } else {
            self.leave_essay();
        }
        self.out.line_break(true, false);
        self.paragraph_opening = true;
        self.last_paragraph_role = role;
        let handle = role.map(|_| self.out.open_span(true));
        self.paragraph = Some(ParagraphState { role, handle });
        if self.quotation_by_jesus {
            self.open_character(QUOTATION_FRAME, Style::RedLetter);
        }
    }

    /// `\nb`: no break. The paragraph open goes on (its character styles end, as at any paragraph marker); with none
    /// open, the text goes on in the last paragraph's kind, the previous chapter's at a chapter's start.
    fn continue_paragraph(&mut self) {
        if self.paragraph.is_some() && self.heading.is_none() {
            self.close_note();
            while !self.characters.is_empty() {
                self.close_top_character();
            }
        } else {
            self.end_block();
            let role = self.last_paragraph_role;
            let handle = role.map(|_| self.out.open_span(true));
            self.paragraph = Some(ParagraphState { role, handle });
        }
        if self.quotation_by_jesus {
            self.open_character(QUOTATION_FRAME, Style::RedLetter);
        }
    }

    fn start_heading(&mut self, role: ParagraphRole, canonical: bool) {
        self.paragraph_opening = false;
        self.end_block();
        self.out.block_break();
        let gated = !canonical;
        self.out.clear_break_count(gated);
        self.out.heading_depth += 1;
        if !role.is_canonical() {
            self.out.editorial_depth += 1;
        }
        if gated {
            self.out.begin_gate(GateKind::Heading);
        }
        let handle = Some(self.out.open_span(false));
        self.heading = Some(HeadingState { role, handle, shown: true, gated });
    }

    fn close_heading(&mut self) {
        if self.heading.is_none() {
            return;
        }
        while !self.characters.is_empty() {
            self.close_top_character();
        }
        let current = self.heading.take().unwrap();
        if let Some(handle) = current.handle {
            self.out.close_span(handle, Some(Attribute::Block(current.role)));
        }
        self.out.mark_heading_end(current.gated, true);
        if current.gated {
            self.out.end_gate();
        }
        self.out.heading_depth -= 1;
        if !current.role.is_canonical() {
            self.out.editorial_depth -= 1;
        }
        self.out.block_break();
    }

    fn end_paragraph(&mut self) {
        while !self.characters.is_empty() {
            self.close_top_character();
        }
        if let Some(ParagraphState { role: Some(role), handle: Some(handle) }) = self.paragraph.take() {
            self.out.close_span(handle, Some(Attribute::Block(role)));
        }
    }

    fn end_block(&mut self) {
        self.close_note();
        self.close_heading();
        self.end_paragraph();
    }

    // Character styles

    fn open_character(&mut self, name: &str, style: Style) {
        let shown = !self.out.in_note() && self.heading.as_ref().is_none_or(|h| h.shown);
        let spanned = style != Style::Plain;
        if style == Style::Word {
            self.out.word_boundary();
            self.out.word_depth += 1;
        }
        if style == Style::DivineName {
            self.divine_name_depth += 1;
        }
        let handle = (shown && spanned).then(|| self.out.open_span(false));
        let second = (shown && style == Style::BoldItalic).then(|| self.out.open_span(false));
        self.characters.push(CharacterFrame {
            name: name.to_string(),
            style,
            handle,
            second,
            in_note: self.out.in_note(),
            attributes: String::new(),
            in_attributes: false,
            saw_text: false,
            placeholder: false,
            text: String::new(),
        });
    }

    fn close_top_character(&mut self) {
        let Some(frame) = self.characters.pop() else { return };
        match frame.style {
            Style::Word => {
                self.out.word_depth -= 1;
                let (lemma, morph) = word_attributes(&frame.attributes);
                if frame.placeholder {
                    if let Some(handle) = frame.handle {
                        self.out.close_span(handle, None);
                        self.out.emit_word_markers(lemma.as_deref(), morph.as_deref());
                    }
                    return;
                }
                let started = frame.handle.and_then(|h| {
                    self.out.close_span(h, Some(Builder::word_attribute(lemma.as_deref(), morph.as_deref())))
                });
                if started.is_some() {
                    self.out.emit_word_markers(lemma.as_deref(), morph.as_deref());
                }
            }
            Style::Link => {
                let target = link_target(&frame.attributes, &frame.text);
                if frame.in_note && !self.note_dropping {
                    // a note has no spans: the verses its links go to are its references, as a `\xt`'s are
                    if let Some(reference) = target.as_deref().and_then(|t| t.strip_prefix("passage:")) {
                        self.out.add_note_reference(reference.to_string());
                    }
                }
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, target.map(Attribute::Link));
                }
            }
            Style::DivineName => {
                self.divine_name_depth -= 1;
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, Some(Attribute::DivineName));
                }
            }
            Style::Plain => {}
            Style::Ruby => {
                let pairs = attributes(&frame.attributes);
                let gloss = pairs.get("gloss").or_else(|| pairs.get("")).map(|g| trimmed(g)).filter(|g| !g.is_empty());
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, gloss.map(Attribute::Ruby));
                }
            }
            Style::BoldItalic => {
                if let Some(handle) = frame.second {
                    self.out.close_span(handle, Some(Attribute::Italic));
                }
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, Some(Attribute::Bold));
                }
            }
            Style::Italic | Style::Bold | Style::Small | Style::Superscript | Style::RedLetter => {
                let attribute = match frame.style {
                    Style::Italic => Attribute::Italic,
                    Style::Bold => Attribute::Bold,
                    Style::Small => Attribute::Small,
                    Style::Superscript => Attribute::Superscript,
                    _ => Attribute::RedLetter,
                };
                if let Some(handle) = frame.handle {
                    self.out.close_span(handle, Some(attribute));
                }
            }
        }
    }

    // Notes

    fn open_note(&mut self, name: &str, cross_reference: bool) {
        if self.out.in_note() {
            return;
        }
        self.note_ordinal += 1;
        self.note_name = Some(name.to_string());
        self.note_id = format!("{}.{}", self.out.current_verse.unwrap_or(0), self.note_ordinal);
        self.note_is_cross_reference = cross_reference;
        self.note_dropping = false;
        self.out.begin_note();
        self.expected = Some(Expected::NoteCaller);
    }

    /// A `\xt` ended: its text (or its `link-href`) is a reference the note cites.
    fn flush_target(&mut self) {
        let Some(text) = self.target_text.take() else { return };
        let trim = |c: char| unicode::is_white_space_or_newline(c as u32) || matches!(c, '.' | ';' | ',' | ':');
        let mut reference = text.trim_matches(trim).to_string();
        if reference.is_empty() {
            let pairs = attributes(&self.target_attributes);
            reference = pairs.get("link-href").map(|h| h.trim_matches(trim).to_string()).unwrap_or_default();
        }
        if !reference.is_empty() {
            self.out.add_note_reference(reference);
        }
    }

    fn close_note(&mut self) {
        if !self.out.in_note() {
            return;
        }
        self.flush_target();
        while self.characters.last().is_some_and(|c| c.in_note) {
            self.close_top_character();
        }
        if self.heading.as_ref().is_some_and(|h| !h.shown) {
            self.out.discard_note();
        } else {
            let kind = if self.note_is_cross_reference { NoteKind::CrossReference } else { NoteKind::Footnote };
            self.out.finish_note(self.note_id.clone(), kind, true);
        }
        self.note_name = None;
        self.note_dropping = false;
    }
}

// Books

/// One USFM book file, indexed: its code and names, and where each chapter starts.
pub struct Book {
    /// The book's code from `\id` ("GEN").
    pub code: String,
    /// `\toc2`, else `\h`: the name for a list of books.
    pub short_name: Option<String>,
    /// `\toc1`: the book's full title.
    pub long_name: Option<String>,
    /// `\toc3`: its abbreviation.
    pub abbreviation: Option<String>,
    /// The chapter numbers in the file's order.
    pub chapters: Vec<u32>,
    /// Each chapter's highest verse number (the end of a bridge counts), from the `\v` markers.
    pub last_verses: HashMap<u32, u32>,
    prelude: String,
    chapter_texts: HashMap<u32, String>,
}

fn number_at(bytes: &[u8], start: usize) -> Option<(u64, usize)> {
    let mut cursor = start;
    let mut value: u64 = 0;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        if cursor - start < 18 {
            value = value * 10 + (bytes[cursor] - b'0') as u64;
        }
        cursor += 1;
    }
    (cursor > start).then_some((value, cursor))
}

impl Book {
    /// The book in `text`, or None when it has no `\id`.
    pub fn new(text: &str) -> Option<Book> {
        let bytes = text.as_bytes();
        let is_space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
        let mut starts: Vec<(u64, usize)> = Vec::new();
        let mut last_by_chapter: HashMap<u64, u64> = HashMap::new();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] != b'\\' {
                index += 1;
                continue;
            }
            let slash = index;
            let mut cursor = slash + 1;
            index = cursor;
            if cursor >= bytes.len() || (bytes[cursor] != b'c' && bytes[cursor] != b'v') {
                continue;
            }
            let letter = bytes[cursor];
            cursor += 1;
            if cursor >= bytes.len() || !is_space(bytes[cursor]) {
                continue;
            }
            while cursor < bytes.len() && is_space(bytes[cursor]) {
                cursor += 1;
            }
            let Some((value, end)) = number_at(bytes, cursor) else { continue };
            if letter == b'c' {
                starts.push((value, slash));
            } else if let Some(&(chapter, _)) = starts.last() {
                let mut last = value;
                // a bridge: `1-2`
                if end < bytes.len() && bytes[end] == b'-' {
                    if let Some((to, _)) = number_at(bytes, end + 1).filter(|&(to, _)| to > value) {
                        last = to;
                    }
                }
                let kept = last_by_chapter.entry(chapter).or_insert(0);
                *kept = (*kept).max(last);
            }
        }
        // a number beyond u32 is a chapter (or verse) no reader asks for
        let last_verses: HashMap<u32, u32> = last_by_chapter
            .into_iter()
            .filter_map(|(c, v)| Some((u32::try_from(c).ok()?, u32::try_from(v).unwrap_or(u32::MAX))))
            .collect();
        let mut boundaries: Vec<usize> = vec![0];
        boundaries.extend(starts.iter().map(|&(_, at)| at));
        boundaries.push(bytes.len());
        let mut chapter_texts = HashMap::new();
        let mut chapters = Vec::new();
        for (k, &(number, _)) in starts.iter().enumerate() {
            // a number beyond u32 is a chapter no reader asks for; kept apart from the real ones
            let Ok(number) = u32::try_from(number) else { continue };
            if !chapter_texts.contains_key(&number) {
                chapters.push(number);
            }
            chapter_texts.insert(number, text[boundaries[k + 1]..boundaries[k + 2]].to_string());
        }
        let prelude = text[..boundaries[1]].to_string();

        let mut fields: HashMap<String, String> = HashMap::new();
        let mut current: Option<String> = None;
        for token in tokens(&prelude) {
            match token {
                Token::Marker(name) => {
                    if matches!(name.as_str(), "id" | "h" | "toc1" | "toc2" | "toc3" | "cl")
                        && !fields.contains_key(&name)
                    {
                        fields.insert(name.clone(), String::new());
                        current = Some(name);
                    } else {
                        current = None;
                    }
                }
                Token::Text(value) => {
                    if let Some(c) = &current {
                        fields.get_mut(c).unwrap().push_str(&value);
                    }
                }
                Token::End(_) => current = None,
            }
        }
        let field = |name: &str| fields.get(name).map(|v| trimmed(v)).filter(|v| !v.is_empty());
        let id = field("id")?;
        let code = id.split(' ').next().filter(|w| !w.is_empty())?.to_uppercase();
        Some(Book {
            code,
            short_name: field("toc2").or_else(|| field("h")),
            long_name: field("toc1"),
            abbreviation: field("toc3"),
            chapters,
            last_verses,
            prelude,
            chapter_texts,
        })
    }

    /// One chapter, parsed once (to be presented for the reader's options); None when the book has no such chapter.
    pub fn chapter(&self, chapter: u32) -> Option<ParsedText> {
        let text = self.chapter_texts.get(&chapter)?;
        let mut builder = UsfmBuilder::new();
        let previous =
            self.chapters.iter().position(|&c| c == chapter).filter(|&i| i > 0).map(|i| self.chapters[i - 1]);
        builder.last_paragraph_role = previous.and_then(|p| closing_role(&self.chapter_texts[&p]));
        if self.chapters.first() == Some(&chapter) {
            builder.in_prelude = true;
            for token in tokens(&self.prelude) {
                builder.handle(&token);
            }
            builder.in_prelude = false;
        }
        for token in tokens(text) {
            builder.handle(&token);
        }
        Some(builder.finish())
    }
}

/// USFM text with no book around it: every chapter in it, read as one.
/// The kind of the paragraph a chapter's text ends in, which a `\nb` at the next chapter's start goes on in; None for
/// an ordinary paragraph, or a heading last.
fn closing_role(text: &str) -> Option<ParagraphRole> {
    let mut role = None;
    for token in tokens(text) {
        if let Token::Marker(name) = token {
            match named(&name) {
                Marker::Paragraph(r) => role = r,
                Marker::Heading(..) => role = None,
                _ => {}
            }
        }
    }
    role
}

pub fn parse(text: &str) -> ParsedText {
    let mut builder = UsfmBuilder::new();
    for token in tokens(text) {
        builder.handle(&token);
    }
    builder.finish()
}

// Bibles

use ebversification::{System, WorkBook};
pub use ebversification::{Testament, UsfmBook};

/// A book file of a USFM Bible: its book, its path, and what indexing it found.
#[derive(Clone, Debug)]
pub struct BookFile {
    pub book: &'static UsfmBook,
    pub path: PathBuf,
    pub chapters: Vec<u32>,
    /// Each chapter's highest verse number (the end of a bridge counts), from the `\v` markers.
    pub last_verses: HashMap<u32, u32>,
    /// `\toc2`, else `\h`: the name for a list of books.
    pub short_name: Option<String>,
    /// `\toc1`: the book's full title.
    pub long_name: Option<String>,
    /// `\toc3`: its abbreviation.
    pub abbreviation: Option<String>,
}

/// The books in the Bible's order: by the numbers their files' names begin with, which is how the Bible prints them (the
/// deuterocanon between the testaments, or within the Old); in Paratext's order when a file has no number.
pub(crate) fn in_order(books: &mut [BookFile]) {
    let numbered = books.iter().all(|b| b.number().is_some());
    books.sort_by_key(|b| (b.number().filter(|_| numbered), b.book.order()));
}

impl BookFile {
    /// The number its file's name begins with, before the book's code ("41-TOBeng.usfm" 41, "091SA.usfm" 9, and
    /// Paratext's "A4EZA.usfm", which follows 99, 104); None when there is none ("1SA.usfm").
    fn number(&self) -> Option<u32> {
        let name = self.path.file_name()?.to_str()?.to_ascii_uppercase();
        let before = name.find(self.book.code).map_or(name.as_str(), |at| &name[..at]);
        let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        match (digits(before), before.as_bytes()) {
            (0, [letter @ b'A'..=b'Z', digit @ b'0'..=b'9', rest @ ..])
                if !rest.iter().any(u8::is_ascii_alphanumeric) =>
            {
                Some(100 + u32::from(letter - b'A') * 10 + u32::from(digit - b'0'))
            }
            (0, _) => None,
            (n, _) => before[..n].parse().ok(),
        }
    }

    /// A chapter's last verse; 0 for one with no verses.
    pub fn last_verse(&self, chapter: u32) -> u32 {
        self.last_verses.get(&chapter).copied().unwrap_or(0)
    }

    /// Each chapter's last verse, the first chapter first; 0 for one the book does not have.
    pub fn verses_per_chapter(&self) -> Vec<u32> {
        (1..=self.chapters.iter().copied().max().unwrap_or(0)).map(|c| self.last_verse(c)).collect()
    }
}

/// What a Bible's text carries, so a reader is offered only the options that do something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    pub headings: bool,
    pub footnotes: bool,
    pub cross_references: bool,
    pub red_letter: bool,
    pub strongs: bool,
    pub morphology: bool,
}

impl Features {
    fn complete(&self) -> bool {
        self.headings && self.footnotes && self.cross_references && self.red_letter && self.strongs && self.morphology
    }

    fn scan(&mut self, text: &str) {
        let any = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
        self.headings = self.headings || any(&["\\s ", "\\s1", "\\s2", "\\ms", "\\mr ", "\\r "]);
        self.footnotes = self.footnotes || any(&["\\f ", "\\fe ", "\\ef "]);
        self.cross_references = self.cross_references || any(&["\\x ", "\\ex "]);
        self.red_letter = self.red_letter || any(&["\\wj ", "who=\"Jesus\""]);
        self.strongs = self.strongs || text.contains("strong=\"");
        self.morphology = self.morphology || any(&["x-morph=\"", "morph=\""]);
    }
}

/// A USFM Bible: a folder of book files (ScriptureViewer's `USFMBible`): each `.usfm` or `.sfm` file, plain or
/// gzipped (in name order), whose `\id` is a book Paratext numbers, the first file of each code kept, in Paratext's
/// order. How eBiblia keeps the files (gzipped, with a summary that opens the Bible without reading its books) is
/// `usfm_files`'s; `compact` makes a folder so.
pub struct Bible {
    pub folder: PathBuf,
    pub books: Vec<BookFile>,
    /// The features, when the summary gave them.
    known_features: Option<Features>,
}

impl Bible {
    /// Its books as its files hold them, for reading references in them and stepping through them: each chapter's verses up
    /// to its highest number (0 for a chapter it does not have), and what the Bible calls the book, the surest first: its
    /// abbreviation, its short and its full title, and its code.
    pub fn work_books(&self) -> Vec<WorkBook<'_>> {
        let mut books = Vec::with_capacity(self.books.len());
        for file in &self.books {
            let titles = [&file.abbreviation, &file.short_name, &file.long_name];
            books.push(WorkBook {
                name: file.book.name,
                osis: file.book.osis,
                verses: file.verses_per_chapter(),
                own_names: titles.into_iter().flatten().map(String::as_str).chain([file.book.code]).collect(),
            });
        }
        books
    }

    /// The Bible in `folder`, or None when it holds no book: from its summary when that names exactly the book files
    /// there, else by reading each book.
    pub fn open(folder: &Path) -> Option<Bible> {
        let files = crate::usfm_files::book_files(folder).ok()?;
        if let Some((books, features)) = crate::usfm_files::read_summary(folder, &files) {
            return Some(Bible { folder: folder.to_path_buf(), books, known_features: Some(features) });
        }
        Bible::read(folder, files.into_iter().map(|(path, _)| path).collect())
    }

    /// The Bible read from its book files (in name order).
    fn read(folder: &Path, files: Vec<PathBuf>) -> Option<Bible> {
        let mut books: Vec<BookFile> = Vec::new();
        for path in files {
            let Some(text) = crate::usfm_files::read_book(&path) else { continue };
            let Some(book) = Book::new(&text) else { continue };
            let Some(known) = UsfmBook::by_code(&book.code) else { continue };
            if books.iter().any(|b| b.book.code == known.code) {
                continue;
            }
            books.push(BookFile {
                book: known,
                path,
                chapters: book.chapters,
                last_verses: book.last_verses,
                short_name: book.short_name,
                long_name: book.long_name,
                abbreviation: book.abbreviation,
            });
        }
        in_order(&mut books);
        (!books.is_empty()).then(|| Bible { folder: folder.to_path_buf(), books, known_features: None })
    }

    /// Keeps the Bible in `folder` as eBiblia does (`usfm_files`): each plain book file gzipped in its place, and the
    /// summary written. Does nothing when that is so already. Ok(false) when there was nothing to do (or the folder holds
    /// no Bible), Ok(true) when the folder changed. A reader of the folder meanwhile finds each book in one form or the
    /// other.
    pub fn compact(folder: &Path) -> std::io::Result<bool> {
        let files = crate::usfm_files::book_files(folder)?;
        let plain = files.iter().any(|(p, _)| !p.to_string_lossy().to_ascii_lowercase().ends_with(".gz"));
        if !plain && crate::usfm_files::read_summary(folder, &files).is_some() {
            return Ok(false);
        }
        crate::usfm_files::gzip_books(folder)?;
        let Some(bible) =
            Bible::read(folder, crate::usfm_files::book_files(folder)?.into_iter().map(|(p, _)| p).collect())
        else {
            return Ok(false);
        };
        crate::usfm_files::write_summary(folder, &bible.books, &bible.features())?;
        Ok(true)
    }

    /// A book file's book, read and indexed.
    pub fn book(&self, file: &BookFile) -> Option<Book> {
        Book::new(&crate::usfm_files::read_book(&file.path)?)
    }

    /// The versification it follows: the one `chosen` names (one of SWORD's systems), else the nearest to its books. Its name
    /// is what is used of it: the Bible's books, chapters and verses are its own (`work_books`).
    pub fn versification(&self, chosen: Option<&str>) -> &'static System {
        chosen
            .and_then(|name| ebversification::system(Some(name)))
            .unwrap_or_else(|| ebversification::nearest(&self.work_books()))
    }

    /// What the books' text carries: the summary's, else found by reading the files (until every feature is found).
    pub fn features(&self) -> Features {
        if let Some(features) = self.known_features {
            return features;
        }
        let mut features = Features::default();
        for file in &self.books {
            let Some(text) = crate::usfm_files::read_book(&file.path) else { continue };
            features.scan(&text);
            if features.complete() {
                break;
            }
        }
        features
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_links_target() {
        let targets = |usfm: &str| -> Vec<String> {
            let read = parse(usfm).full;
            let links = read.spans.into_iter().filter_map(|s| match s.attribute {
                Attribute::Link(target) => Some(target),
                _ => None,
            });
            links.collect()
        };
        assert_eq!(
            targets("\\r (\\ref John 1:1–5|JHN 1:1-5\\ref*; \\ref Hebrews 11:1\\ref*)"),
            ["passage:JHN 1:1-5", "passage:Hebrews 11:1"]
        );
        // BSB's targets that lost their book: the words name it
        assert_eq!(targets("\\r (\\ref Song of Solomon 1:1–17|1:1-17\\ref*)"), ["passage:Song of Solomon 1:1-17"]);
        assert_eq!(targets("\\p \\ref verse 3|3:3\\ref*"), ["passage:3:3"]);
        assert_eq!(targets("\\p \\ref 3:3|3:3\\ref*"), ["passage:3:3"]);
    }

    #[test]
    fn a_notes_links_are_its_references() {
        let notes = |usfm: &str| -> Vec<(String, Vec<String>)> {
            parse(usfm).full.notes.into_iter().map(|n| (n.text, n.references)).collect()
        };
        let one = |text: &str, references: &[&str]| {
            vec![(text.to_string(), references.iter().map(|r| r.to_string()).collect::<Vec<_>>())]
        };
        // a target names what the words leave out (BSB, 1 Corinthians 5:13)
        assert_eq!(
            notes(
                "\\p \\v 1 Evil.\\f + \\fr 5:13 \\ft See \\ref Deuteronomy 13:5|DEU 13:5\\ref*, \\ref 17:7|DEU 17:7\\ref*; also \\ref Job 1\\ref*.\\f*"
            ),
            one("See Deuteronomy 13:5, 17:7; also Job 1.", &["DEU 13:5", "DEU 17:7", "Job 1"])
        );
        // in a cross-reference's `\xt`, once each
        assert_eq!(
            notes("\\p \\v 1 A\\x - \\xo 1:1 \\xt \\+ref Mark 1:1|MRK 1:1\\+ref*; \\+ref Luke 2|LUK 2\\+ref*\\x*"),
            one("Mark 1:1; Luke 2", &["MRK 1:1", "LUK 2"])
        );
        // a link to the web is not a reference, and a note in a link is not the link's words
        assert_eq!(notes("\\p \\v 1 A\\f + \\ft \\jmp here|link-href=\"https://a.b\"\\jmp*\\f*"), one("here", &[]));
        let read = parse("\\p \\v 1 \\ref Mark 1:1\\f + \\ft Or so\\f*\\ref* b").full;
        assert!(
            read.spans.iter().any(|s| s.attribute == Attribute::Link("passage:Mark 1:1".into())),
            "{:?}",
            read.spans
        );
        assert!(read.notes[0].references.is_empty());
    }

    /// An introduction's paragraphs after a verse are not the verse's words, unless the verse goes on after them.
    #[test]
    fn an_essay_after_a_verse() {
        let read = |usfm: &str| -> (Vec<(u32, String)>, String, Vec<u32>) {
            let parsed = parse(usfm);
            let verses = crate::verse_texts(&parsed.present(&crate::Presentation::words_only()));
            let full = parsed.full;
            (
                verses.into_iter().map(|v| (v.verse, v.text)).collect(),
                full.text,
                full.words.iter().map(|w| w.verse).collect(),
            )
        };
        let one = |verse: u32, text: &str| (verse, text.to_string());
        let (verses, text, words) =
            read("\\p \\v 15 So Job\n\\p \\v 16 died old.\n\\s1 A RECAPITULATION\n\\ip For brevity\\f + \\ft Why\\f*.\n\\iq1 Two.");
        assert_eq!(verses, [one(15, "So Job"), one(16, "died old.")]);
        assert!(text.contains("For brevity") && text.contains("Two."), "shown all the same: {text}");
        assert_eq!(words, [15, 15, 16, 16]);
        let (verses, _, words) = read("\\p \\v 1 One.\n\\iex Between.\n\\p \\v 2 Two.");
        assert_eq!((verses, words), (vec![one(1, "One."), one(2, "Two.")], vec![1, 2]));
        // the verse goes on: none of its own words are lost
        let (verses, _, words) = read("\\p \\v 1 One\n\\iex Between.\n\\p and on.\n\\p \\v 2 Two.");
        assert!(verses[0].1.ends_with("and on."), "{verses:?}");
        assert_eq!(words, [1, 1, 1, 2]);
    }

    #[test]
    fn tokenizes() {
        assert_eq!(
            tokens("\\v 1 In \\w the|strong=\"H1\"\\w*\\+nd x\\+nd*\\qt-s |who=\"Jesus\"\\*a\\b"),
            vec![
                Token::Marker("v".into()),
                Token::Text("1 In ".into()),
                Token::Marker("w".into()),
                Token::Text("the|strong=\"H1\"".into()),
                Token::End("w".into()),
                Token::Marker("nd".into()),
                Token::Text("x".into()),
                Token::End("nd".into()),
                Token::Marker("qt-s".into()),
                Token::Text("|who=\"Jesus\"".into()),
                Token::End("".into()),
                Token::Text("a".into()),
                Token::Marker("b".into()),
            ]
        );
    }

    #[test]
    fn chapters() {
        let book =
            Book::new("\\id GEN test\n\\h Genesis\n\\c 1\n\\p\n\\v 1 In the beginning.\n\\c 2\n\\v 1 Thus.").unwrap();
        assert_eq!(book.code, "GEN");
        assert_eq!(book.chapters, vec![1, 2]);
        let one = book.chapter(1).unwrap();
        assert_eq!(one.full.text, "1In the beginning.");
        assert_eq!(book.chapter(2).unwrap().full.text, "1Thus.");
        assert!(book.chapter(3).is_none());
    }

    /// Each span with `attribute` matching, and its text.
    fn spans(parsed: &ParsedText, keep: impl Fn(&Attribute) -> Option<String>) -> Vec<(String, String)> {
        let t = &parsed.full;
        t.spans
            .iter()
            .filter_map(|s| keep(&s.attribute).map(|a| (a, t.substring(s.start, s.length).unwrap())))
            .collect()
    }

    fn roles(parsed: &ParsedText) -> Vec<(String, String)> {
        spans(parsed, |a| match a {
            Attribute::Block(role) => Some(role.name().to_string()),
            _ => None,
        })
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    // The roles are USFM 3's paragraph markers (USFM 3.0.11): a numbered marker's level is its role's, past the last
    // clamps, an ending marker (`\s2e`) has its level, and an ordinary paragraph (`\p`) has no role.
    #[test]
    fn paragraph_roles() {
        let parsed = parse(
            "\\s1 One\n\\s3 Three\n\\s5 Five\n\\ms2 Major\n\\s2e End\n\\p\n\\v 1 Prose.\n\\m Margin.\n\\pi2 Indented.\n\\mi Mi.\n\
             \\pc Centred.\n\\pr Right.\n\\q1 Line one\n\\q3 Line three\n\\qc Centred line\n\\qm1 Embedded\n\\li3 Item\n\
             \\lh Header\n\\ph Hanging.\n\\psi Old.\n",
        );
        assert_eq!(
            roles(&parsed),
            pairs(&[
                ("s1", "One"),
                ("s3", "Three"),
                ("s4", "Five"),
                ("ms2", "Major"),
                ("s2", "End"),
                ("m", "Margin."),
                ("pi2", "Indented."),
                ("mi", "Mi."),
                ("pc", "Centred."),
                ("pr", "Right."),
                ("q1", "Line one"),
                ("q3", "Line three"),
                ("qc", "Centred line"),
                ("qm1", "Embedded"),
                ("li3", "Item"),
                ("lh", "Header"),
                ("ph1", "Hanging."),
                ("pi1", "Old."),
            ])
        );
        assert!(parsed.full.text.contains("1Prose."));
    }

    #[test]
    fn introduction_roles() {
        let parsed = parse("\\imt1 Title\n\\is1 Intro\n\\ip Para.\n\\iq2 Poem\n\\io2 Outline\n\\c 1\n\\p\n\\v 1 X");
        assert_eq!(
            roles(&parsed),
            pairs(&[("imt1", "Title"), ("is1", "Intro"), ("ip", "Para."), ("iq2", "Poem"), ("io2", "Outline")])
        );
    }

    #[test]
    fn character_styles() {
        let parsed = parse(
            "\\p\n\\v 1 \\bdit Both\\bdit* 1\\sup st\\sup* \\rb 漢|gloss=\"kàn\"\\rb* \\rb 字|zì\\rb* \\pn Abram|x-id=\"7\"\\pn* \
             \\pro hidden\\pro*end.",
        );
        assert_eq!(parsed.full.text, "1Both 1st 漢 字 Abram end.");
        let styles = spans(&parsed, |a| match a {
            Attribute::Bold => Some("bold".into()),
            Attribute::Italic => Some("italic".into()),
            Attribute::Superscript => Some("superscript".into()),
            Attribute::Ruby(gloss) => Some(format!("ruby:{gloss}")),
            _ => None,
        });
        let mut styles = styles;
        styles.sort();
        assert_eq!(
            styles,
            pairs(&[
                ("bold", "Both"),
                ("italic", "Both"),
                ("ruby:kàn", "漢"),
                ("ruby:zì", "字"),
                ("superscript", "st")
            ])
        );
    }

    #[test]
    fn not_for_publication_is_hidden() {
        let parsed = parse("\\restore restored by x\n\\pubinfo info\n\\c 1\n\\p\n\\v 1 Text.");
        assert_eq!(parsed.full.text, "1Text.");
    }

    // `\nb` goes on in the paragraph before it: the open one mid-chapter, the previous chapter's last at a chapter's
    // start.
    #[test]
    fn no_break_goes_on() {
        let book =
            Book::new("\\id PSA\n\\c 1\n\\q2\n\\v 1 Line one\n\\c 2\n\\nb\n\\v 1 goes on\n\\m\n\\v 2 Then \\nb more.")
                .unwrap();
        assert_eq!(roles(&book.chapter(2).unwrap()), pairs(&[("q2", "1goes on"), ("m", "2Then more.")]));
    }

    #[test]
    fn role_names() {
        for &role in ParagraphRole::ALL {
            assert_eq!(ParagraphRole::from_name(role.name()), Some(role));
        }
        assert_eq!(ParagraphRole::numbered("q", 7), Some(ParagraphRole::Q4));
        assert_eq!(ParagraphRole::numbered("q", 0), Some(ParagraphRole::Q1));
        assert_eq!(ParagraphRole::numbered("p", 1), None);
    }
}
