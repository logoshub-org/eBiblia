// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! A query as the apps' search sheets write it (PocketSword's `EBSearchQuery`, CLucene's syntax as the apps use it):
//! words joined by `&&` (all) or `||` (any), `AND` and `OR` the same; a phrase in quotes; a trailing `*` for a word's
//! prefix (the Fuzzy switch); `lemma:` before a Strong's number; parentheses. Words side by side with no operator are
//! any of them, as in CLucene. `&&` binds more tightly than `||`. Unbalanced parentheses and quotes are tolerated.

/// Where a word is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Text,
    Lemma,
}

/// A query, parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    All(Vec<Node>),
    Any(Vec<Node>),
    /// A word as typed (folded when the query is made); `prefix` when it ended in `*`.
    Word {
        field: Field,
        text: String,
        prefix: bool,
    },
    /// Words in quotes, one after another.
    Phrase {
        field: Field,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Lexeme {
    Open,
    Close,
    And,
    Or,
    Phrase(Field, String),
    Word(Field, String),
}

fn field_of(word: &str) -> (Field, &str) {
    match word.split_once(':') {
        Some((name, rest)) if name.eq_ignore_ascii_case("lemma") => (Field::Lemma, rest),
        _ => (Field::Text, word),
    }
}

fn lex(query: &str) -> Vec<Lexeme> {
    let chars: Vec<char> = query.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let is_quote = |c: char| matches!(c, '"' | '“' | '”');
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            out.push(Lexeme::Open);
            i += 1;
        } else if c == ')' {
            out.push(Lexeme::Close);
            i += 1;
        } else if (c == '&' || c == '|') && chars.get(i + 1) == Some(&c) {
            out.push(if c == '&' { Lexeme::And } else { Lexeme::Or });
            i += 2;
        } else if is_quote(c) {
            let end = chars[i + 1..].iter().position(|&c| is_quote(c)).map(|p| p + i + 1).unwrap_or(chars.len());
            out.push(Lexeme::Phrase(Field::Text, chars[i + 1..end].iter().collect()));
            i = end + 1;
        } else {
            let start = i;
            while i < chars.len() {
                let c = chars[i];
                let operator = (c == '&' || c == '|') && chars.get(i + 1) == Some(&c);
                if c.is_whitespace() || c == '(' || c == ')' || is_quote(c) || operator {
                    break;
                }
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            // `lemma:"…"`: a phrase in a field
            if word.ends_with(':') && i < chars.len() && is_quote(chars[i]) {
                let (field, _) = field_of(&word);
                let end = chars[i + 1..].iter().position(|&c| is_quote(c)).map(|p| p + i + 1).unwrap_or(chars.len());
                out.push(Lexeme::Phrase(field, chars[i + 1..end].iter().collect()));
                i = end + 1;
                continue;
            }
            match word.as_str() {
                "AND" => out.push(Lexeme::And),
                "OR" => out.push(Lexeme::Or),
                _ => {
                    let (field, text) = field_of(&word);
                    out.push(Lexeme::Word(field, text.to_string()));
                }
            }
        }
    }
    out
}

struct Parser {
    lexemes: Vec<Lexeme>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Lexeme> {
        self.lexemes.get(self.at)
    }

    fn any(&mut self) -> Option<Node> {
        let mut parts = Vec::new();
        parts.extend(self.all());
        loop {
            match self.peek() {
                Some(Lexeme::Or) => {
                    self.at += 1;
                    parts.extend(self.all());
                }
                Some(Lexeme::Close) | None => break,
                // words side by side: any of them
                Some(_) => parts.extend(self.all()),
            }
        }
        match parts.len() {
            0 => None,
            1 => parts.pop(),
            _ => Some(Node::Any(parts)),
        }
    }

    fn all(&mut self) -> Option<Node> {
        let mut parts = Vec::new();
        parts.extend(self.primary());
        while self.peek() == Some(&Lexeme::And) {
            self.at += 1;
            parts.extend(self.primary());
        }
        match parts.len() {
            0 => None,
            1 => parts.pop(),
            _ => Some(Node::All(parts)),
        }
    }

    fn primary(&mut self) -> Option<Node> {
        let lexeme = self.peek()?.clone();
        self.at += 1;
        match lexeme {
            Lexeme::Open => {
                let inner = self.any();
                if self.peek() == Some(&Lexeme::Close) {
                    self.at += 1;
                }
                inner
            }
            Lexeme::Phrase(field, text) => Some(Node::Phrase { field, text }),
            Lexeme::Word(field, text) => {
                let prefix = text.ends_with('*');
                let text = text.trim_end_matches('*').to_string();
                (!text.is_empty()).then_some(Node::Word { field, text, prefix })
            }
            // an operator with nothing before it, or a stray close
            Lexeme::And | Lexeme::Or | Lexeme::Close => None,
        }
    }
}

/// The words a query looks for as text, as typed: words and phrases, not Strong's numbers or a word's start.
pub fn words_of(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::All(parts) | Node::Any(parts) => parts.iter().for_each(|p| words_of(p, out)),
        Node::Word { field: Field::Text, text, prefix: false } | Node::Phrase { field: Field::Text, text } => {
            out.push(text.clone())
        }
        _ => {}
    }
}

/// A query written back in the apps' syntax, each text word or phrase passed through `replace`.
pub fn to_query(node: &Node, replace: &dyn Fn(&str) -> String) -> String {
    let joined = |parts: &[Node], op: &str| {
        parts
            .iter()
            .map(|p| match p {
                Node::All(_) | Node::Any(_) => format!("({})", to_query(p, replace)),
                _ => to_query(p, replace),
            })
            .collect::<Vec<_>>()
            .join(op)
    };
    match node {
        Node::All(parts) => joined(parts, " && "),
        Node::Any(parts) => joined(parts, " || "),
        Node::Word { field: Field::Lemma, text, prefix } => format!("lemma:{text}{}", if *prefix { "*" } else { "" }),
        Node::Word { field: Field::Text, text, prefix: true } => format!("{text}*"),
        Node::Word { field: Field::Text, text, prefix: false } => replace(text),
        Node::Phrase { field: Field::Lemma, text } => format!("lemma:\"{text}\""),
        Node::Phrase { field: Field::Text, text } => format!("\"{}\"", replace(text)),
    }
}

/// A query parsed; None when it has nothing to look for.
pub fn parse(query: &str) -> Option<Node> {
    let mut parser = Parser { lexemes: lex(query), at: 0 };
    let mut parts = Vec::new();
    while parser.at < parser.lexemes.len() {
        match parser.any() {
            Some(node) => parts.push(node),
            None => parser.at += 1, // a stray close
        }
    }
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(Node::Any(parts)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str) -> Node {
        Node::Word { field: Field::Text, text: text.into(), prefix: false }
    }

    fn lemma(text: &str) -> Node {
        Node::Word { field: Field::Lemma, text: text.into(), prefix: false }
    }

    #[test]
    fn the_apps_queries() {
        // all words, any word, a phrase, fuzzy: as EBSearchQuery writes them
        assert_eq!(parse("love && world"), Some(Node::All(vec![word("love"), word("world")])));
        assert_eq!(parse("love || world"), Some(Node::Any(vec![word("love"), word("world")])));
        assert_eq!(
            parse("\"so loved the world\""),
            Some(Node::Phrase { field: Field::Text, text: "so loved the world".into() })
        );
        assert_eq!(
            parse("bless* && \"the world\""),
            Some(Node::All(vec![
                Node::Word { field: Field::Text, text: "bless".into(), prefix: true },
                Node::Phrase { field: Field::Text, text: "the world".into() }
            ]))
        );
        // a Strong's search
        assert_eq!(
            parse("(lemma:H430 || lemma:H0430 || H0430) && (lemma:G3056 || G3056)"),
            Some(Node::All(vec![
                Node::Any(vec![lemma("H430"), lemma("H0430"), word("H0430")]),
                Node::Any(vec![lemma("G3056"), word("G3056")]),
            ]))
        );
        assert_eq!(parse("lemma:H0430 || lemma:H430"), Some(Node::Any(vec![lemma("H0430"), lemma("H430")])));
    }

    #[test]
    fn tolerant() {
        assert_eq!(parse("a b"), Some(Node::Any(vec![word("a"), word("b")])));
        assert_eq!(parse("a && b || c"), Some(Node::Any(vec![Node::All(vec![word("a"), word("b")]), word("c")])));
        assert_eq!(parse("(a && b"), Some(Node::All(vec![word("a"), word("b")])));
        assert_eq!(parse("a) && b"), Some(Node::Any(vec![word("a"), word("b")])));
        assert_eq!(
            parse("\"unclosed phrase"),
            Some(Node::Phrase { field: Field::Text, text: "unclosed phrase".into() })
        );
        assert_eq!(parse("&& *"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("\"\""), Some(Node::Phrase { field: Field::Text, text: "".into() }));
    }
}
