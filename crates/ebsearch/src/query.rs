// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A search as the reader asks for it (`Search`): what they typed, and how it is taken (all the words, any of them, or
//! one phrase; whole words or their beginnings; Strong's numbers). Read once (`parse`) into the terms the index is
//! searched for (`index`) and a chapter's words are marked by (`marks`), so a result marks what was found.
//!
//! What is typed may say more than the choices do: `"a phrase"`, `bless*` for a word's beginning, `AND` or `&&`, `OR` or
//! `||`, parentheses, `lemma:G26` for a Strong's number. `&&` binds more tightly than `||`. Quotes and parentheses left
//! open, and operators with nothing beside them, are tolerated.

use crate::analysis;
use ebtext::StrongsNumber;
use std::ops::Range;

/// How the words typed side by side are taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Words {
    /// A verse has all of them.
    #[default]
    All,
    /// A verse has any of them.
    Any,
    /// A verse has them one after another: all that is typed is one phrase, its quotes and operators aside.
    Phrase,
}

/// A search: what the reader typed and how it is taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search<'a> {
    pub text: &'a str,
    pub words: Words,
    /// Each word is a word's beginning, as if typed with `*`; not a phrase's.
    pub word_starts: bool,
    /// A word that is a Strong's number ("G26", "h0430"; "430" in either language) is that number, as if typed with
    /// `lemma:`. Numbers are not in a phrase: `Words::Phrase` is then `Words::All`.
    pub strongs: bool,
}

impl<'a> Search<'a> {
    /// All of the words typed.
    pub fn new(text: &'a str) -> Search<'a> {
        Search { text, ..Search::default() }
    }

    fn one_phrase(&self) -> bool {
        self.words == Words::Phrase && !self.strongs
    }
}

/// Something to look for. Its words are as the index keeps them (`analysis::words`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    Word(String),
    /// A word's beginning.
    Start(String),
    /// Letters inside a word, in a script written without spaces between words (`analysis::is_unspaced`).
    Inside(String),
    /// Words one after another: two or more.
    Phrase(Vec<String>),
    Number(StrongsNumber),
}

/// A search, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    All(Vec<Node>),
    Any(Vec<Node>),
    Term(Term),
}

impl Node {
    /// Every term in it, as typed.
    pub fn terms(&self) -> Vec<&Term> {
        match self {
            Node::All(parts) | Node::Any(parts) => parts.iter().flat_map(Node::terms).collect(),
            Node::Term(term) => vec![term],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Lexeme {
    Open,
    Close,
    And,
    Or,
    /// What is between quotes, by its place in the text.
    Phrase(Range<usize>),
    Word(Range<usize>),
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '“' | '”' | '„' | '‟' | '«' | '»')
}

fn lex(text: &str) -> Vec<Lexeme> {
    let double = |at: usize| text[at..].starts_with("&&") || text[at..].starts_with("||");
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let after = at + c.len_utf8();
        at = if c.is_whitespace() {
            after
        } else if c == '(' || c == ')' {
            out.push(if c == '(' { Lexeme::Open } else { Lexeme::Close });
            after
        } else if double(at) {
            out.push(if c == '&' { Lexeme::And } else { Lexeme::Or });
            at + 2
        } else if is_quote(c) {
            let close = text[after..].char_indices().find(|&(_, c)| is_quote(c));
            let end = close.map_or(text.len(), |(i, _)| after + i);
            out.push(Lexeme::Phrase(after..end));
            close.map_or(end, |(_, c)| end + c.len_utf8())
        } else {
            let ends =
                |&(i, c): &(usize, char)| c.is_whitespace() || c == '(' || c == ')' || is_quote(c) || double(at + i);
            let end = text[at..].char_indices().find(ends).map_or(text.len(), |(i, _)| at + i);
            out.push(match &text[at..end] {
                "AND" => Lexeme::And,
                "OR" => Lexeme::Or,
                _ => Lexeme::Word(at..end),
            });
            end
        };
    }
    out
}

/// What a word typed on its own is.
enum Typed<'a> {
    Number(StrongsNumber),
    Start(&'a str),
    Whole(&'a str),
}

fn typed<'a>(word: &'a str, search: &Search) -> Typed<'a> {
    let letters = word.trim_end_matches('*');
    let numbered = match letters.split_once(':') {
        Some((field, number)) if field.eq_ignore_ascii_case("lemma") => Some(number),
        _ => search.strongs.then_some(letters),
    };
    match numbered.and_then(StrongsNumber::parse) {
        Some(number) => Typed::Number(number),
        None if search.word_starts || letters.len() < word.len() => Typed::Start(letters),
        None => Typed::Whole(letters),
    }
}

/// Words one after another, or one word (its beginning, when `start`). Words of a script written without spaces typed
/// apart must all be in the verse. None when there are no words.
fn words_node(text: &str, start: bool) -> Option<Node> {
    let mut words: Vec<String> = analysis::words(text).into_iter().map(|(w, _, _)| w).collect();
    if words.iter().all(|w| analysis::is_unspaced(w)) {
        return join(Node::All, words.into_iter().map(|w| Node::Term(Term::Inside(w))).collect());
    }
    Some(Node::Term(match words.len() {
        1 if start => Term::Start(words.remove(0)),
        1 => Term::Word(words.remove(0)),
        _ => Term::Phrase(words),
    }))
}

fn join(all_or_any: fn(Vec<Node>) -> Node, mut parts: Vec<Node>) -> Option<Node> {
    match parts.len() {
        0 | 1 => parts.pop(),
        _ => Some(all_or_any(parts)),
    }
}

struct Parser<'a> {
    search: &'a Search<'a>,
    lexemes: Vec<Lexeme>,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Lexeme> {
        self.lexemes.get(self.at)
    }

    /// Whether the next is joined to what is before it by `operator`, written or, when `beside`, by standing beside it.
    fn joined(&mut self, operator: Lexeme, beside: bool) -> bool {
        match self.peek() {
            Some(next) if *next == operator => {
                self.at += 1;
                true
            }
            Some(Lexeme::And | Lexeme::Or | Lexeme::Close) | None => false,
            Some(_) => beside,
        }
    }

    fn any(&mut self) -> Option<Node> {
        let beside = self.search.words == Words::Any;
        let mut parts: Vec<Node> = self.all().into_iter().collect();
        while self.joined(Lexeme::Or, beside) {
            parts.extend(self.all());
        }
        join(Node::Any, parts)
    }

    fn all(&mut self) -> Option<Node> {
        let beside = self.search.words != Words::Any;
        let mut parts: Vec<Node> = self.one().into_iter().collect();
        while self.joined(Lexeme::And, beside) {
            parts.extend(self.one());
        }
        join(Node::All, parts)
    }

    fn one(&mut self) -> Option<Node> {
        let lexeme = self.peek()?.clone();
        let text = self.search.text;
        match lexeme {
            // an operator with nothing before it, or nothing in the parentheses
            Lexeme::And | Lexeme::Or | Lexeme::Close => None,
            Lexeme::Open => {
                self.at += 1;
                let inner = self.any();
                if self.peek() == Some(&Lexeme::Close) {
                    self.at += 1;
                }
                inner
            }
            Lexeme::Phrase(at) => {
                self.at += 1;
                words_node(&text[at], false)
            }
            Lexeme::Word(at) => {
                self.at += 1;
                match typed(&text[at], self.search) {
                    Typed::Number(number) => Some(Node::Term(Term::Number(number))),
                    Typed::Start(letters) => words_node(letters, true),
                    Typed::Whole(letters) => words_node(letters, false),
                }
            }
        }
    }
}

/// A search read; None when it has nothing to look for.
pub fn parse(search: &Search) -> Option<Node> {
    if search.one_phrase() {
        return words_node(&search.text.replace(is_quote, " "), false);
    }
    let mut parser = Parser { search, lexemes: lex(search.text), at: 0 };
    let mut parts = Vec::new();
    while parser.at < parser.lexemes.len() {
        let before = parser.at;
        parts.extend(parser.any());
        if parser.at == before {
            parser.at += 1; // a stray close
        }
    }
    join(if search.words == Words::Any { Node::Any } else { Node::All }, parts)
}

/// The whole words a search looks for (not a word's beginning, nor a Strong's number), as the index would keep each, and
/// where it is in what was typed.
pub fn whole_words(search: &Search) -> Vec<(String, Range<usize>)> {
    let text = search.text;
    let places: Vec<Range<usize>> = if search.one_phrase() {
        let mut from = 0;
        let quotes = text.char_indices().filter(|&(_, c)| is_quote(c)).map(|(i, c)| (i, i + c.len_utf8()));
        let mut places = Vec::new();
        for (quote, after) in quotes.chain([(text.len(), text.len())]) {
            places.push(from..quote);
            from = after;
        }
        places
    } else {
        let whole = |lexeme| match lexeme {
            Lexeme::Phrase(at) => Some(at),
            Lexeme::Word(at) => matches!(typed(&text[at.clone()], search), Typed::Whole(_)).then_some(at),
            _ => None,
        };
        lex(text).into_iter().filter_map(whole).collect()
    };
    let words = |at: Range<usize>| {
        let found = analysis::words(&text[at.clone()]).into_iter();
        found.map(move |(word, start, end)| (word, at.start + start..at.start + end))
    };
    places.into_iter().flat_map(words).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(parts: Vec<Node>) -> Option<Node> {
        Some(Node::All(parts))
    }

    fn any(parts: Vec<Node>) -> Option<Node> {
        Some(Node::Any(parts))
    }

    fn word(text: &str) -> Node {
        Node::Term(Term::Word(text.into()))
    }

    fn start(text: &str) -> Node {
        Node::Term(Term::Start(text.into()))
    }

    fn phrase(text: &str) -> Node {
        Node::Term(Term::Phrase(text.split(' ').map(str::to_string).collect()))
    }

    fn number(text: &str) -> Node {
        Node::Term(Term::Number(StrongsNumber::parse(text).unwrap()))
    }

    fn read(text: &str, words: Words) -> Option<Node> {
        parse(&Search { text, words, ..Search::default() })
    }

    fn starts(text: &str, words: Words) -> Option<Node> {
        parse(&Search { text, words, word_starts: true, strongs: false })
    }

    fn strongs(text: &str, words: Words) -> Option<Node> {
        parse(&Search { text, words, word_starts: false, strongs: true })
    }

    /// The cases the apps' own rules were tested with (PocketSword's `EBSearchQueryTests`).
    #[test]
    fn what_the_reader_typed_and_chose() {
        use Words::{All, Any, Phrase};
        assert_eq!(read("begotten", All), Some(word("begotten")));
        assert_eq!(read("God love", All), all(vec![word("god"), word("love")]));
        assert_eq!(read("God begotten", Any), any(vec![word("god"), word("begotten")]));
        assert_eq!(read("\"only begotten\"", All), Some(phrase("only begotten")));
        assert_eq!(read("only begotten", Phrase), Some(phrase("only begotten")));
        assert_eq!(starts("begot", All), Some(start("begot")));
        assert_eq!(starts("God love", All), all(vec![start("god"), start("love")]));
        assert_eq!(starts("\"only begotten\" son", All), all(vec![phrase("only begotten"), start("son")]));
        assert_eq!(starts("only begotten", Phrase), Some(phrase("only begotten")));
        assert_eq!(strongs("G26", All), Some(number("G26")));
        assert_eq!(strongs("G26 G25", All), all(vec![number("G26"), number("G25")]));
        assert_eq!(strongs("H0430", All), strongs("H430", All), "with or without the Hebrew zero");
        assert_eq!(strongs("G26 G25", Phrase), strongs("G26 G25", All), "numbers are not a phrase");
        assert_eq!(read("", All), None);
        assert_eq!(read("  a  b ", All), all(vec![word("a"), word("b")]));
        assert_eq!(read("ὁ θεός אל", All), all(vec![word("ο"), word("θεοσ"), word("אל")]));
        assert_eq!(read("  \"\"  ", Phrase), None);
        assert_eq!(read("\"only begotten\"", Phrase), Some(phrase("only begotten")));
    }

    /// Where the apps' rules were odd: an operator typed was taken as a word, `“ ”` as letters, and a Strong's search
    /// looked for its numbers as words too.
    #[test]
    fn what_is_typed_says_more_than_the_choices() {
        use Words::{All, Any, Phrase};
        assert_eq!(read("love OR joy", All), any(vec![word("love"), word("joy")]));
        assert_eq!(read("love||joy", All), any(vec![word("love"), word("joy")]));
        assert_eq!(read("love && joy", Any), all(vec![word("love"), word("joy")]));
        assert_eq!(read("love or joy", All), all(vec![word("love"), word("or"), word("joy")]), "in capitals only");
        assert_eq!(read("a b || c", All), any(vec![Node::All(vec![word("a"), word("b")]), word("c")]));
        assert_eq!(read("a (b || c)", All), all(vec![word("a"), Node::Any(vec![word("b"), word("c")])]));
        assert_eq!(read("a b && c", Any), any(vec![word("a"), Node::All(vec![word("b"), word("c")])]));
        assert_eq!(read("“only begotten” son", All), all(vec![phrase("only begotten"), word("son")]));
        assert_eq!(read("„also geliebt“", All), Some(phrase("also geliebt")));
        assert_eq!(read("love && joy", Phrase), Some(phrase("love joy")));
        assert_eq!(read("bless* God", All), all(vec![start("bless"), word("god")]));
        assert_eq!(read("lemma:G26 love", All), all(vec![number("G26"), word("love")]));
        assert_eq!(strongs("G26 love", All), all(vec![number("G26"), word("love")]), "a word is a word");
        assert_eq!(strongs("26", All), Some(number("26")));
        assert_eq!(read("G26", All), Some(word("g26")));
    }

    #[test]
    fn tolerant() {
        use Words::{All, Any};
        assert_eq!(read("(a && b", All), all(vec![word("a"), word("b")]));
        assert_eq!(read("a) && b", All), all(vec![word("a"), word("b")]));
        assert_eq!(read("a) b", Any), any(vec![word("a"), word("b")]));
        assert_eq!(read("()", All), None);
        assert_eq!(read("a () b", All), all(vec![word("a"), word("b")]));
        assert_eq!(read("\"an unclosed phrase", All), Some(phrase("an unclosed phrase")));
        assert_eq!(read("God — love", All), all(vec![word("god"), word("love")]), "punctuation is not a word");
        assert_eq!(read("love &&", All), Some(word("love")));
        assert_eq!(read("|| && love", All), Some(word("love")));
        assert_eq!(read("&& *", All), None);
        assert_eq!(read("\"\"", All), None);
    }

    #[test]
    fn scripts_written_without_spaces() {
        let inside = |text: &str| Node::Term(Term::Inside(analysis::fold(text)));
        assert_eq!(read("รัก", Words::All), Some(inside("รัก")));
        assert_eq!(read("\"รัก โลก\"", Words::All), all(vec![inside("รัก"), inside("โลก")]));
        assert_eq!(read("神創", Words::All), Some(phrase("神 創")));
    }

    #[test]
    fn whole_words_and_where_they_are() {
        let found = |text: &str, words: Words| -> Vec<(String, String)> {
            let search = Search { text, words, word_starts: false, strongs: true };
            whole_words(&search).into_iter().map(|(word, at)| (word, text[at].to_string())).collect()
        };
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs.iter().map(|&(a, b)| (a.to_string(), b.to_string())).collect()
        };
        assert_eq!(
            found("(Grace, G26) || “the Λόγος” bless* lemma:H430 AND peace", Words::All),
            pairs(&[("grace", "Grace"), ("the", "the"), ("λογοσ", "Λόγος"), ("peace", "peace")])
        );
        let phrase = Search { text: "“so Loved”", words: Words::Phrase, ..Search::default() };
        assert_eq!(whole_words(&phrase).iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>(), ["so", "loved"]);
    }
}
