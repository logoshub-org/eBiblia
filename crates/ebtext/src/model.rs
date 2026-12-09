// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! The text model the parsers make, as ScriptureViewer's `ScriptureText` holds it (its `ScriptureTextModel.md`): one
//! string and labelled ranges of it, with every offset in UTF-16 code units, so an offset here means what it means to the
//! apps' viewers. Only what the parsers write is kept; the viewers' own parts (taps, highlights, copying) are not ported.

/// What a paragraph is, named after USFM's paragraph markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParagraphRole {
    Mt,
    Cl,
    Ms,
    Mr,
    S1,
    S2,
    R,
    D,
    Qa,
    Sp,
    Q1,
    Q2,
    Q3,
    Q4,
    Qr,
    Li1,
    Li2,
    Ip,
    Io,
}

impl ParagraphRole {
    /// The USFM marker's name ("s1").
    pub fn name(self) -> &'static str {
        use ParagraphRole::*;
        match self {
            Mt => "mt",
            Cl => "cl",
            Ms => "ms",
            Mr => "mr",
            S1 => "s1",
            S2 => "s2",
            R => "r",
            D => "d",
            Qa => "qa",
            Sp => "sp",
            Q1 => "q1",
            Q2 => "q2",
            Q3 => "q3",
            Q4 => "q4",
            Qr => "qr",
            Li1 => "li1",
            Li2 => "li2",
            Ip => "ip",
            Io => "io",
        }
    }

    /// Bible text, as opposed to editorial additions: only canonical text has word anchors.
    pub fn is_canonical(self) -> bool {
        use ParagraphRole::*;
        matches!(self, D | Q1 | Q2 | Q3 | Q4 | Qr | Li1 | Li2)
    }

    /// The poetry role for an OSIS `level` (out of range clamps).
    pub fn poetry(level: i64) -> ParagraphRole {
        match level {
            i64::MIN..=1 => ParagraphRole::Q1,
            2 => ParagraphRole::Q2,
            3 => ParagraphRole::Q3,
            _ => ParagraphRole::Q4,
        }
    }

    /// The list item's role for a nesting depth (1 is the outermost list).
    pub fn list_item(depth: usize) -> ParagraphRole {
        if depth <= 1 {
            ParagraphRole::Li1
        } else {
            ParagraphRole::Li2
        }
    }
}

/// A Strong's number's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Greek,
    Hebrew,
}

/// A Strong's number: G3056, H7225, H1234a.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StrongsNumber {
    /// None when the source gives bare digits (some ThML).
    pub language: Option<Language>,
    /// Leading zeros are not part of the number.
    pub number: u32,
    /// The letter some lexicons add ("a" in H1234a).
    pub suffix: Option<String>,
}

impl StrongsNumber {
    /// A Strong's number from the text a source writes: `strong:H07225`, `strongs:G3056`, `H7225`, `h7225`, `G 976`,
    /// `3056`, `H1234a`; None for another scheme, no digits (or more than nine), or anything but letters after them.
    pub fn parse(token: &str) -> Option<StrongsNumber> {
        let codes: Vec<char> = token.chars().collect();
        let mut index = 0;
        if let Some(colon) = codes.iter().position(|&c| c == ':') {
            let scheme: String = codes[..colon].iter().collect::<String>().to_lowercase();
            if scheme != "strong" && scheme != "strongs" {
                return None;
            }
            index = colon + 1;
        }
        while index < codes.len() && codes[index] == ' ' {
            index += 1;
        }
        let mut language = None;
        if index < codes.len() {
            match codes[index] {
                'H' | 'h' => {
                    language = Some(Language::Hebrew);
                    index += 1;
                }
                'G' | 'g' => {
                    language = Some(Language::Greek);
                    index += 1;
                }
                _ => {}
            }
        }
        while index < codes.len() && codes[index] == ' ' {
            index += 1;
        }
        let mut number: u64 = 0;
        let mut digits = 0;
        while index < codes.len() && codes[index].is_ascii_digit() {
            number = number.wrapping_mul(10).wrapping_add(codes[index] as u64 - 0x30);
            digits += 1;
            index += 1;
        }
        if digits == 0 || digits > 9 {
            return None;
        }
        let suffix_start = index;
        if codes[index..].iter().any(|c| !c.is_ascii_alphabetic()) {
            return None;
        }
        let suffix = (suffix_start < codes.len()).then(|| codes[suffix_start..].iter().collect::<String>());
        Some(StrongsNumber { language, number: number as u32, suffix })
    }

    /// "H7225", "G3056", "3056" (no language), "H1234a".
    pub fn display(&self) -> String {
        let mut s = match self.language {
            Some(Language::Hebrew) => "H".to_string(),
            Some(Language::Greek) => "G".to_string(),
            None => String::new(),
        };
        s += &self.number.to_string();
        if let Some(suffix) = &self.suffix {
            s += suffix;
        }
        s
    }
}

/// A morphology code's scheme.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Robinson,
    Oshm,
    Packard,
    StrongsMorph,
    UnfoldingWord,
    /// Any other, by its name as written; "" when the source names none.
    Other(String),
}

impl Scheme {
    /// The scheme a source's name stands for, ignoring case.
    pub fn from_name(name: &str) -> Scheme {
        match name.to_lowercase().as_str() {
            "robinson" => Scheme::Robinson,
            "oshm" => Scheme::Oshm,
            "packard" => Scheme::Packard,
            "strongmorph" => Scheme::StrongsMorph,
            "unfoldingword" => Scheme::UnfoldingWord,
            _ => Scheme::Other(name.to_string()),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Scheme::Robinson => "robinson",
            Scheme::Oshm => "oshm",
            Scheme::Packard => "packard",
            Scheme::StrongsMorph => "strongMorph",
            Scheme::UnfoldingWord => "unfoldingWord",
            Scheme::Other(name) => name,
        }
    }
}

/// A morphology code and its scheme.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MorphologyCode {
    pub scheme: Scheme,
    pub code: String,
    /// Where the code names it: "He" in `He,Ncmsa`, "H" in `TH8799`.
    pub language: Option<String>,
}

impl MorphologyCode {
    pub fn new(scheme: Scheme, code: String, language: Option<String>) -> MorphologyCode {
        MorphologyCode { scheme, code, language: language.filter(|l| !l.is_empty()) }
    }

    /// A code from the text a source writes: `robinson:N-NSF`, `strongMorph:TH8799` (8799, language H), `He,Ncmsa`
    /// (unfoldingWord, language He), `N-NSF` (no scheme). None for an empty token.
    pub fn parse(token: &str) -> Option<MorphologyCode> {
        let codes: Vec<char> = token.chars().collect();
        if codes.is_empty() {
            return None;
        }
        let colon = codes.iter().position(|&c| c == ':');
        if let Some(colon) = colon.filter(|&c| c > 0) {
            let scheme = Scheme::from_name(&codes[..colon].iter().collect::<String>());
            let value: Vec<char> = codes[colon + 1..].to_vec();
            if scheme == Scheme::StrongsMorph
                && value.len() >= 3
                && value[0] == 'T'
                && (value[1] == 'G' || value[1] == 'H')
                && value[2].is_ascii_digit()
            {
                return Some(MorphologyCode::new(
                    scheme,
                    value[2..].iter().collect(),
                    Some(value[1..2].iter().collect()),
                ));
            }
            return Some(MorphologyCode::new(scheme, value.iter().collect(), None));
        }
        if codes.len() > 3 && codes[2] == ',' && codes[0].is_ascii_alphabetic() && codes[1].is_ascii_alphabetic() {
            return Some(MorphologyCode::new(
                Scheme::UnfoldingWord,
                codes[3..].iter().collect(),
                Some(codes[..2].iter().collect()),
            ));
        }
        Some(MorphologyCode::new(Scheme::Other(String::new()), token.to_string(), None))
    }
}

/// What a word carries: Strong's numbers, morphology codes, and the lemma tokens neither covers, as they came.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LexicalData {
    pub strongs: Vec<StrongsNumber>,
    pub morphology: Vec<MorphologyCode>,
    pub unrecognised: Vec<String>,
}

impl LexicalData {
    /// The data in OSIS's `lemma` and `morph` attributes, tokens apart by spaces.
    pub fn parse(lemma: Option<&str>, morph: Option<&str>) -> LexicalData {
        let mut data = LexicalData::default();
        if let Some(lemma) = lemma {
            for token in split_spaces(lemma) {
                match StrongsNumber::parse(token) {
                    Some(number) => data.strongs.push(number),
                    None => data.unrecognised.push(token.to_string()),
                }
            }
        }
        if let Some(morph) = morph {
            for token in split_spaces(morph) {
                if let Some(code) = MorphologyCode::parse(token) {
                    data.morphology.push(code);
                }
            }
        }
        data
    }
}

/// The non-empty pieces between spaces (Swift's `split(separator: " ")`).
pub(crate) fn split_spaces(s: &str) -> impl Iterator<Item = &str> {
    s.split(' ').filter(|t| !t.is_empty())
}

/// What a span says its text is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Attribute {
    Block(ParagraphRole),
    VerseNumber(u32),
    RedLetter,
    Small,
    Bold,
    Italic,
    /// A marker showing a Strong's number (`<07225>`).
    Strongs(StrongsNumber),
    /// A marker showing a morphology code (`(N-NSF)`).
    Morph(MorphologyCode),
    /// A word with its lexical data.
    Word(LexicalData),
    Footnote(String),
    Link(String),
    DivineName,
}

impl Attribute {
    /// Whether a tap can land on it (the model orders spans the same way whatever this says; kept for the viewers).
    pub fn is_tappable(&self) -> bool {
        matches!(
            self,
            Attribute::Strongs(_)
                | Attribute::Morph(_)
                | Attribute::Footnote(_)
                | Attribute::Link(_)
                | Attribute::VerseNumber(_)
                | Attribute::Word(_)
        )
    }
}

/// A half-open UTF-16 range with an attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub length: usize,
    pub attribute: Attribute,
}

/// One verse, or a bridge ("1-2"), or a part ("14a").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerseRange {
    pub verse: u32,
    pub start: usize,
    pub length: usize,
    /// The last verse of a bridge; None for one verse.
    pub last_verse: Option<u32>,
    /// The number as printed where it is not the verse or the bridge.
    pub label: Option<String>,
}

impl VerseRange {
    pub fn new(verse: u32, start: usize, length: usize, last_verse: Option<u32>, label: Option<String>) -> VerseRange {
        VerseRange { verse, start, length, last_verse: last_verse.filter(|&l| l > verse), label }
    }
}

/// A word of canonical text: its verse, its place in the verse (from 0) and its UTF-16 range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WordAnchor {
    pub verse: u32,
    pub index: usize,
    pub start: usize,
    pub length: usize,
}

/// A footnote's or cross-reference's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Footnote,
    CrossReference,
}

/// A note's body: kept apart from the text, which holds only its marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub references: Vec<String>,
    pub kind: NoteKind,
}

/// Which chapter a text is (ScriptureViewer's `PassageIdentity`): what saved highlights and notes key on, with the verse
/// and word.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PassageIdentity {
    /// The work: a module's or USFM Bible's name ("KJV").
    pub work: String,
    /// The versification its verse numbers follow ("KJV", "English").
    pub versification: String,
    /// The book's OSIS id ("Gen").
    pub book: String,
    /// The chapter; None for text that is not a chapter.
    pub chapter: Option<u32>,
}

/// A chapter or entry: one string, and ranges of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptureText {
    pub text: String,
    /// In start order, the longer first where two start together, else as given.
    pub spans: Vec<Span>,
    pub verses: Vec<VerseRange>,
    pub notes: Vec<Note>,
    pub words: Vec<WordAnchor>,
    /// Which chapter it is, when the reader of the module says (the parsers leave it None).
    pub identity: Option<PassageIdentity>,
}

impl ScriptureText {
    /// The model with its spans, verses and words put in order, as ScriptureViewer's initialiser puts them.
    pub fn new(
        text: String,
        spans: Vec<Span>,
        verses: Vec<VerseRange>,
        notes: Vec<Note>,
        words: Vec<WordAnchor>,
    ) -> ScriptureText {
        ScriptureText {
            text,
            spans: ordered(spans),
            verses: in_start_order(verses, |v| v.start),
            notes,
            words: in_start_order(words, |w| w.start),
            identity: None,
        }
    }

    /// The text between two UTF-16 offsets.
    pub fn substring(&self, start: usize, length: usize) -> Option<String> {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        (start + length <= units.len()).then(|| String::from_utf16_lossy(&units[start..start + length]))
    }
}

/// Whether spans are in the model's order.
pub fn is_ordered(spans: &[Span]) -> bool {
    spans.windows(2).all(|w| !(w[1].start < w[0].start || (w[1].start == w[0].start && w[1].length > w[0].length)))
}

/// Spans in the model's order: by start, the longer first, else as given.
pub fn ordered(spans: Vec<Span>) -> Vec<Span> {
    if is_ordered(&spans) {
        return spans;
    }
    let mut spans = spans;
    spans.sort_by(|a, b| a.start.cmp(&b.start).then(b.length.cmp(&a.length)));
    spans
}

fn in_start_order<T>(items: Vec<T>, start: impl Fn(&T) -> usize) -> Vec<T> {
    if items.windows(2).all(|w| start(&w[1]) >= start(&w[0])) {
        return items;
    }
    let mut items = items;
    items.sort_by_key(|i| start(i));
    items
}

/// What a gate holds: text one of the reader's options shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GateKind {
    Heading,
    StrongsMarker,
    MorphMarker,
    FootnoteMarker,
    CrossReferenceMarker,
    /// A line end shown only when headings are hidden.
    WithoutHeadings,
    /// A line end shown only when footnotes are hidden.
    WithoutFootnotes,
    /// A line end shown only when cross-references are hidden.
    WithoutCrossReferences,
}

impl GateKind {
    pub fn name(self) -> &'static str {
        match self {
            GateKind::Heading => "heading",
            GateKind::StrongsMarker => "strongsMarker",
            GateKind::MorphMarker => "morphMarker",
            GateKind::FootnoteMarker => "footnoteMarker",
            GateKind::CrossReferenceMarker => "crossReferenceMarker",
            GateKind::WithoutHeadings => "withoutHeadings",
            GateKind::WithoutFootnotes => "withoutFootnotes",
            GateKind::WithoutCrossReferences => "withoutCrossReferences",
        }
    }
}

/// A stretch of `ParsedText::full`'s text that one option shows, in UTF-16 code units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    pub start: usize,
    pub length: usize,
    pub kind: GateKind,
}

/// A text parsed once: everything an option could show, and what each option governs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedText {
    /// Every gate shown, red letter on, verses run on.
    pub full: ScriptureText,
    /// The parts an option shows, in start order.
    pub gates: Vec<Gate>,
    /// Where a verse starts after a space (the space's offset): "verse per line" puts a line end there.
    pub verse_breaks: Vec<usize>,
}
