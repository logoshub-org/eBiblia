// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The words of a chapter a search marks: those its terms find, matched as the index matches them, where they are in
//! the text the reader sees. "love" marks "love" and "love’s", not "beloved"; "λογος" marks "λόγος"; `bless*` the whole
//! of "blessing"; a phrase where its words follow one another; a Strong's number the words that carry it. They are
//! marked wherever they stand in the chapter, whether or not their verse has all the search asks for; not in headings
//! and notes, which are not searched.

use crate::analysis;
use crate::query::{self, Search, Term};
use ebtext::{searched_verses, Attribute, ParsedText, Presentation, SearchedVerse, StrongsNumber};

/// Whether an indexed word is found by `word`: itself, or its possessive.
fn is_word(indexed: &str, word: &str) -> bool {
    indexed == word || analysis::before_apostrophe(indexed) == Some(word)
}

/// Whether a word's number is found by `wanted`, which may name no language; a sense's letter aside, as the index keys
/// them.
fn is_number(number: &StrongsNumber, wanted: &StrongsNumber) -> bool {
    number.number == wanted.number && (wanted.language.is_none() || number.language == wanted.language)
}

/// Where `term` is in a verse's text, in bytes.
fn find(term: &Term, text: &str, words: &[(String, usize, usize)], out: &mut Vec<(usize, usize)>) {
    match term {
        Term::Word(word) => {
            out.extend(words.iter().filter(|(w, _, _)| is_word(w, word)).map(|&(_, start, end)| (start, end)));
        }
        Term::Start(letters) => {
            let found = words.iter().filter(|(w, _, _)| w.starts_with(letters.as_str()));
            out.extend(found.map(|&(_, start, end)| (start, end)));
        }
        Term::Phrase(phrase) => {
            let found = words.windows(phrase.len()).filter(|w| w.iter().zip(phrase).all(|(w, p)| is_word(&w.0, p)));
            out.extend(found.map(|w| (w[0].1, w[w.len() - 1].2)));
        }
        Term::Inside(letters) => {
            for &(_, start, end) in words {
                out.extend(
                    analysis::inside(&text[start..end], letters).into_iter().map(|(a, b)| (start + a, start + b)),
                );
            }
        }
        Term::Number(_) => {}
    }
}

/// What `search` marks in a chapter presented for `options`, as (start, length) in UTF-16: in order, apart.
pub fn marks(parsed: &ParsedText, options: &Presentation, search: &Search) -> Vec<(usize, usize)> {
    let Some(node) = query::parse(search) else { return Vec::new() };
    let terms = node.terms();
    let verses: Vec<SearchedVerse> = searched_verses(parsed);
    let mut found: Vec<(usize, usize)> = Vec::new();
    for verse in &verses {
        let words = analysis::words(&verse.text);
        let mut places = Vec::new();
        terms.iter().for_each(|term| find(term, &verse.text, &words, &mut places));
        found.extend(places.into_iter().flat_map(|(start, end)| verse.places(start, end)));
    }
    let numbers: Vec<&StrongsNumber> =
        terms.iter().filter_map(|term| if let Term::Number(number) = term { Some(number) } else { None }).collect();
    if !numbers.is_empty() {
        let carries = |span: &&ebtext::Span| match &span.attribute {
            Attribute::Word(data) => data.strongs.iter().any(|n| numbers.iter().any(|wanted| is_number(n, wanted))),
            _ => false,
        };
        let spans = parsed.full.spans.iter().filter(carries).filter(|span| verses.iter().any(|v| v.holds(span)));
        found.extend(spans.map(|span| (span.start, span.length)));
    }
    parsed.ranges_in_presented(options, found)
}
