// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! How a verse's text becomes the words the index keeps, and a query's words the same way. The words are the reader's
//! (ScriptureViewer's `ScriptureSearchText.words`, which its own USFM index uses): split at white space, dashes, the
//! Hebrew maqaf and space separators; each ideograph a word of its own; punctuation, symbols and format characters
//! trimmed from a word's edges; lower-cased; a possessive also kept as its word, `before_apostrophe`. Then folded, so a
//! search need not type accents or points: each word is decomposed (NFD) and its combining marks dropped (those with a
//! combining class: Greek accents and breathings, Hebrew points and cantillation, Latin diacritics), so "λογος" finds
//! "λόγος" and "בראשית" finds "בְּרֵאשִׁ֖ית"; Greek's final sigma is sigma, and a printed apostrophe the one typed.

use ebtext::unicode;
use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

/// The tokenizer's name in an index.
pub const TOKENIZER: &str = "ebiblia";

fn is_separator(c: char) -> bool {
    let v = c as u32;
    unicode::is_white_space(v)
        || (0x2012..=0x2015).contains(&v)
        || matches!(v, 0x2E3A | 0x2E3B | 0x05BE)
        || unicode::is_space_separator(v)
}

fn is_edge(c: char) -> bool {
    let v = c as u32;
    unicode::is_punctuation(v) || unicode::is_symbol(v) || unicode::is_format(v)
}

/// A word folded: decomposed, its combining marks dropped, lower-cased, Greek's final sigma written as sigma (a word
/// typed "λογοσ" is "λόγος"), and an apostrophe as it is typed ("father's" is "father’s").
pub fn fold(word: &str) -> String {
    let letters: String = word.nfd().filter(|&c| canonical_combining_class(c) == 0).collect();
    letters.to_lowercase().replace('ς', "σ").replace(['’', 'ʼ'], "'")
}

/// The words of `text` as the index keeps them, each with its byte range in `text`.
pub fn words(text: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut current: Option<usize> = None; // where the word being read starts
    let close = |start: usize, end: usize, out: &mut Vec<(String, usize, usize)>| {
        let raw = &text[start..end];
        let trimmed = raw.trim_matches(is_edge);
        if trimmed.is_empty() {
            return;
        }
        let from = start + (raw.len() - raw.trim_start_matches(is_edge).len());
        let folded = fold(trimmed);
        if !folded.is_empty() {
            out.push((folded, from, from + trimmed.len()));
        }
    };
    for (i, c) in text.char_indices() {
        if is_separator(c) {
            if let Some(start) = current.take() {
                close(start, i, &mut out);
            }
        } else if unicode::is_ideographic(c as u32) {
            if let Some(start) = current.take() {
                close(start, i, &mut out);
            }
            close(i, i + c.len_utf8(), &mut out);
        } else if current.is_none() {
            current = Some(i);
        }
    }
    if let Some(start) = current {
        close(start, text.len(), &mut out);
    }
    out
}

/// Whether a word is in a script written without spaces between words (Thai, Lao, Khmer, Myanmar, Tibetan, Javanese,
/// Balinese, Japanese kana): its letters are all of those scripts. The index keeps such text as the runs between spaces,
/// so a search looks for a word inside them.
pub fn is_unspaced(word: &str) -> bool {
    let unspaced = |c: char| {
        matches!(c as u32,
            0x0E00..=0x0EFF        // Thai, Lao
            | 0x0F00..=0x0FFF      // Tibetan
            | 0x1000..=0x109F | 0xA9E0..=0xA9FF | 0xAA60..=0xAA7F   // Myanmar
            | 0x1780..=0x17FF | 0x19E0..=0x19FF   // Khmer
            | 0x1B00..=0x1B7F      // Balinese
            | 0xA980..=0xA9DF      // Javanese
            | 0x3040..=0x30FF | 0x31F0..=0x31FF) // Hiragana, Katakana
    };
    word.chars().any(unspaced) && word.chars().all(|c| unspaced(c) || !c.is_alphabetic())
}

/// Where `letters` (folded) are inside a word as written, in bytes, each place with the marks on its last letter.
pub fn inside(word: &str, letters: &str) -> Vec<(usize, usize)> {
    // each folded letter's bytes with the place of the letter it comes from
    let mut folded = String::new();
    let mut from: Vec<(usize, usize)> = Vec::new();
    for (at, c) in word.char_indices() {
        let one = fold(c.encode_utf8(&mut [0; 4]));
        if one.is_empty() {
            // a mark: part of the letter before it
            let end = at + c.len_utf8();
            let letter = from.last().map(|l| l.0);
            from.iter_mut().rev().take_while(|l| Some(l.0) == letter).for_each(|l| l.1 = end);
        }
        from.extend(one.bytes().map(|_| (at, at + c.len_utf8())));
        folded += &one;
    }
    folded.match_indices(letters).map(|(at, found)| (from[at].0, from[at + found.len() - 1].1)).collect()
}

/// `word` with what a regular expression would read as syntax escaped.
pub fn regex_escaped(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars() {
        if "\\.+*?()|[]{}^$#&-~\"<>@".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The index's tokenizer: `words`, one position each.
#[derive(Clone, Default)]
pub struct WordTokenizer;

pub struct WordStream {
    tokens: Vec<Token>,
    index: usize,
}

/// A folded word's part before an apostrophe, when letters follow it ("love’s" is also "love"; "o’er" also "o"): indexed at the
/// word's place too, so a search for the word finds its possessive, as CLucene's analysis did (the apps' KJV test:
/// "faith hope love" finds Philemon 1:9's "love’s"). A query's own words are taken whole.
pub fn before_apostrophe(word: &str) -> Option<&str> {
    let (stem, rest) = word.split_once('\'')?;
    (!stem.is_empty() && rest.starts_with(char::is_alphabetic)).then_some(stem)
}

impl Tokenizer for WordTokenizer {
    type TokenStream<'a> = WordStream;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> WordStream {
        let mut tokens = Vec::new();
        for (position, (word, offset_from, offset_to)) in words(text).into_iter().enumerate() {
            let stem = before_apostrophe(&word).map(str::to_string);
            tokens.push(Token { offset_from, offset_to, position, text: word, position_length: 1 });
            if let Some(stem) = stem {
                tokens.push(Token { offset_from, offset_to, position, text: stem, position_length: 1 });
            }
        }
        WordStream { tokens, index: 0 }
    }
}

impl TokenStream for WordStream {
    fn advance(&mut self) -> bool {
        if self.index < self.tokens.len() {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn token(&self) -> &Token {
        &self.tokens[self.index - 1]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.index - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> Vec<String> {
        words(text).into_iter().map(|(w, _, _)| w).collect()
    }

    #[test]
    fn folds_as_the_reader_counts_words() {
        assert_eq!(w("In the beginning, God’s “Word”—and"), ["in", "the", "beginning", "god's", "word", "and"]);
        assert_eq!(w("Ἐν ἀρχῇ ἦν ὁ λόγος"), ["εν", "αρχη", "ην", "ο", "λογοσ"]);
        assert_eq!(w("λογοσ"), w("λόγος"));
        assert_eq!(w("father's"), w("father’s"));
        assert_eq!(w("בְּרֵאשִׁ֖ית בָּרָ֣א עַל־פְּנֵ֣י"), ["בראשית", "ברא", "על", "פני"]);
        assert_eq!(w("起初神創造"), ["起", "初", "神", "創", "造"]);
        assert_eq!(w("Ça été"), ["ca", "ete"]);
        assert_eq!(w(" ... "), Vec::<String>::new());
    }

    #[test]
    fn possessives() {
        assert_eq!(before_apostrophe("love's"), Some("love"));
        assert_eq!(before_apostrophe("o'er"), Some("o"));
        assert_eq!(before_apostrophe("lambs'"), None);
        assert_eq!(before_apostrophe("love"), None);
        let mut stream = WordTokenizer.token_stream("for love’s sake");
        let mut tokens = Vec::new();
        while stream.advance() {
            tokens.push((stream.token().text.clone(), stream.token().position));
        }
        assert_eq!(tokens, [("for".into(), 0), ("love's".into(), 1), ("love".into(), 1), ("sake".into(), 2)]);
    }
}
