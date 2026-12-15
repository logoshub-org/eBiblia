// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modules with no `SourceType` hold plain text, made into text as ScriptureViewer's `PlainTextParser` makes it.
//! Nothing in the text is interpreted; the work is deciding where the paragraphs are. Such text is hard-wrapped, so by
//! default a blank line ends a paragraph and a single line end is a space.

use crate::gbf::lines;
use crate::model::{Attribute, ParsedText, ScriptureText, Span, VerseRange};
use crate::Profile;

/// How plain text's line ends are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreaks {
    /// A blank line separates paragraphs; a line end inside one is a space.
    #[default]
    Reflow,
    /// Every line is its own paragraph.
    Preserve,
}

/// One entry: a dictionary article, a devotional, an "about" text.
pub fn parse(text: &str, line_breaks: LineBreaks) -> ParsedText {
    let mut builder = PlainBuilder::default();
    builder.append_paragraphs(&paragraphs(text, line_breaks));
    ParsedText { full: builder.finish(), ..ParsedText::default() }
}

/// A chapter's entries, `(verse, text)` in order: with the commentary profile each verse's number is on a line of its
/// own, with the chapter profile it runs into the text.
pub fn parse_chapter(entries: &[(u32, &str)], line_breaks: LineBreaks, profile: Profile) -> ParsedText {
    let mut builder = PlainBuilder::default();
    for &(verse, text) in entries {
        let body = paragraphs(text, line_breaks);
        if verse > 0 && profile.builds_verse_ranges() {
            builder.append_verse(verse, &body, profile == Profile::Commentary);
        } else {
            builder.append_paragraphs(&body);
        }
    }
    ParsedText { full: builder.finish(), ..ParsedText::default() }
}

fn paragraphs(raw: &str, line_breaks: LineBreaks) -> Vec<String> {
    let lines: Vec<String> = lines(raw).iter().map(|l| collapsed(l)).collect();
    match line_breaks {
        LineBreaks::Preserve => lines.into_iter().filter(|l| !l.is_empty()).collect(),
        LineBreaks::Reflow => {
            let mut result = Vec::new();
            let mut current: Vec<String> = Vec::new();
            for line in lines {
                if line.is_empty() {
                    if !current.is_empty() {
                        result.push(current.join(" "));
                        current.clear();
                    }
                } else {
                    current.push(line);
                }
            }
            if !current.is_empty() {
                result.push(current.join(" "));
            }
            result
        }
    }
}

/// Runs of spaces and tabs (and no-break spaces, form feeds) become one space, and the ends are trimmed.
fn collapsed(line: &[char]) -> String {
    let mut result = String::new();
    let mut pending_space = false;
    for &c in line {
        if matches!(c, ' ' | '\t' | '\u{A0}' | '\u{0C}') {
            pending_space = true;
        } else {
            if pending_space && !result.is_empty() {
                result.push(' ');
            }
            pending_space = false;
            result.push(c);
        }
    }
    result
}

#[derive(Default)]
struct PlainBuilder {
    text: String,
    length: usize,
    spans: Vec<Span>,
    verses: Vec<VerseRange>,
}

impl PlainBuilder {
    fn append(&mut self, s: &str) {
        self.text += s;
        self.length += s.encode_utf16().count();
    }

    fn start_paragraph(&mut self) {
        if self.length > 0 {
            self.append("\n");
        }
    }

    fn append_paragraphs(&mut self, paragraphs: &[String]) {
        for p in paragraphs {
            self.start_paragraph();
            self.append(p);
        }
    }

    fn append_verse(&mut self, verse: u32, paragraphs: &[String], number_on_own_line: bool) {
        self.start_paragraph();
        let start = self.length;
        let marker = verse.to_string();
        self.append(&marker);
        self.spans.push(Span { start, length: marker.len(), attribute: Attribute::VerseNumber(verse) });
        for (index, p) in paragraphs.iter().enumerate() {
            if index == 0 && !number_on_own_line {
                self.append(p);
            } else {
                self.append("\n");
                self.append(p);
            }
        }
        self.verses.push(VerseRange::new(verse, start, self.length - start, None, None));
    }

    fn finish(self) -> ScriptureText {
        ScriptureText::new(self.text, self.spans, self.verses, Vec::new(), Vec::new())
    }
}
