// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! A module's search index: a Tantivy index in a folder of its own, a document per verse (and per psalm title), with
//! the verse's words (`analysis`) and its words' Strong's numbers, and where it is. Built once, from the module's
//! chapters as the reader parses them (`ebtext`), and searched as the apps' search sheets ask (`query`).
//!
//! Kept small, as it is kept on a phone beside the module: each word with the verses that have it and its places in
//! them (for phrases), each Strong's number once with its verses, and the columns that say where a verse is. No counts
//! or lengths for ranking (hits come unranked, in the module's order) and nothing stored.

use crate::analysis::{self, WordTokenizer, TOKENIZER};
use crate::query::{self, Field as QueryField, Node};
use ebtext::{search_items, ParsedText, StrongsNumber, VerseText};
use std::path::{Path, PathBuf};
use tantivy::collector::DocSetCollector;
use tantivy::query::{BooleanQuery, FuzzyTermQuery, Occur, PhraseQuery, Query, RegexQuery, TermQuery};
use tantivy::schema::{Field, IndexRecordOption, NumericOptions, Schema, TextFieldIndexing, TextOptions, FAST};
use tantivy::{doc, Index, IndexReader, IndexWriter, ReloadPolicy, Term};

/// The index's format. An index in another (an older eBiblia's) is built again.
pub const FORMAT: u32 = 5;
const FORMAT_FILE: &str = "ebsearch-format";

/// The memory the writer may use while building (Tantivy needs at least 15 MB per thread; one thread on a phone).
const WRITER_MEMORY: usize = 50_000_000;

#[derive(Debug)]
pub enum Error {
    Index(tantivy::TantivyError),
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Index(e) => write!(f, "search index: {e}"),
            Error::Io(e) => write!(f, "search index: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<tantivy::TantivyError> for Error {
    fn from(e: tantivy::TantivyError) -> Self {
        Error::Index(e)
    }
}

impl From<tantivy::directory::error::OpenDirectoryError> for Error {
    fn from(e: tantivy::directory::error::OpenDirectoryError) -> Self {
        Error::Index(e.into())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// A book as the index knows it: its place in the module's order (the versification's, or Paratext's for USFM), its
/// OSIS id, and its testament.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookRef {
    pub index: u32,
    pub osis: String,
    pub new_testament: bool,
}

/// What a search may look in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Range {
    All,
    OldTestament,
    NewTestament,
    /// One book, by its OSIS id.
    Book(String),
}

/// A word a query has that the index does not, and the index's words closest to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// The word, as the index would keep it.
    pub word: String,
    pub candidates: Vec<String>,
}

/// A word as the index keeps it, made fit to show: Greek's sigma at a word's end written as final sigma.
fn shown(word: &str) -> String {
    match word.strip_suffix('σ') {
        Some(rest) if !rest.is_empty() => format!("{rest}ς"),
        _ => word.to_string(),
    }
}

/// The edit distance between `a` and `b` (letters inserted, deleted, replaced, or two side by side swapped), when it is
/// at most `most`.
fn edit_distance(a: &[char], b: &str, most: usize) -> Option<usize> {
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        let mut best = usize::MAX;
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
            best = best.min(v);
        }
        if best > most {
            return None;
        }
    }
    (d[n][m] <= most).then_some(d[n][m])
}

/// A verse (or a psalm's title) a search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub osis: String,
    pub chapter: u32,
    /// For a title, the verse it stands before.
    pub verse: u32,
    /// The last verse of a bridge.
    pub last_verse: Option<u32>,
    /// A psalm's title, not its verse.
    pub title: bool,
}

#[derive(Clone, Copy)]
struct Fields {
    text: Field,
    lemma: Field,
    book: Field,
    osis: Field,
    testament: Field,
    chapter: Field,
    verse: Field,
    last_verse: Field,
    title: Field,
}

/// The index's fields: the words with their verses and places in them (a phrase's words one after another); the
/// Strong's numbers, the book's OSIS id and the testament with their verses alone; where the verse is, as columns read
/// for each hit (`FAST`). No fieldnorms (nothing is ranked) and nothing stored.
fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let indexing = |tokenizer: &str, record: IndexRecordOption| {
        TextFieldIndexing::default().set_tokenizer(tokenizer).set_index_option(record).set_fieldnorms(false)
    };
    let words = indexing(TOKENIZER, IndexRecordOption::WithFreqsAndPositions);
    let text = b.add_text_field("text", TextOptions::default().set_indexing_options(words));
    let lemma = b.add_text_field(
        "lemma",
        TextOptions::default().set_indexing_options(indexing("raw", IndexRecordOption::Basic)),
    );
    let book = b.add_u64_field("book", FAST);
    let osis = b.add_text_field(
        "osis",
        TextOptions::from(FAST).set_indexing_options(indexing("raw", IndexRecordOption::Basic)),
    );
    let testament = b.add_u64_field("testament", NumericOptions::default().set_indexed().set_fast());
    let chapter = b.add_u64_field("chapter", FAST);
    let verse = b.add_u64_field("verse", FAST);
    let last_verse = b.add_u64_field("last_verse", FAST);
    let title = b.add_u64_field("title", FAST);
    (b.build(), Fields { text, lemma, book, osis, testament, chapter, verse, last_verse, title })
}

fn fields_of(schema: &Schema) -> Result<Fields, Error> {
    let f = |name: &str| schema.get_field(name).map_err(Error::from);
    Ok(Fields {
        text: f("text")?,
        lemma: f("lemma")?,
        book: f("book")?,
        osis: f("osis")?,
        testament: f("testament")?,
        chapter: f("chapter")?,
        verse: f("verse")?,
        last_verse: f("last_verse")?,
        title: f("title")?,
    })
}

/// A Strong's number as the index keys it, once: its language letter and its number, without leading zeros or a
/// sense's letter ("strong:H0430a" is "H430"); the number alone when the text gives no language.
fn strongs_key(number: &StrongsNumber) -> String {
    let letter = match number.language {
        Some(ebtext::Language::Hebrew) => "H",
        Some(ebtext::Language::Greek) => "G",
        None => "",
    };
    format!("{letter}{}", number.number)
}

/// The keys a query's Strong's number finds: its own; for a bare number ("430"), either language's and the bare one.
/// None when it is not a Strong's number.
fn lemma_keys(text: &str) -> Option<Vec<String>> {
    let number = StrongsNumber::parse(text.trim())?;
    Some(match number.language {
        Some(_) => vec![strongs_key(&number)],
        None => ["H", "G", ""].iter().map(|letter| format!("{letter}{}", number.number)).collect(),
    })
}

/// Builds a module's index in a folder of its own (replacing what is there).
pub struct IndexBuilder {
    folder: PathBuf,
    writer: IndexWriter,
    fields: Fields,
    index: Index,
}

impl IndexBuilder {
    pub fn create(folder: &Path) -> Result<IndexBuilder, Error> {
        if folder.exists() {
            std::fs::remove_dir_all(folder)?;
        }
        std::fs::create_dir_all(folder)?;
        let (schema, fields) = schema();
        let index = Index::create_in_dir(folder, schema)?;
        index.tokenizers().register(TOKENIZER, WordTokenizer);
        let writer = index.writer_with_num_threads(1, WRITER_MEMORY)?;
        Ok(IndexBuilder { folder: folder.to_path_buf(), writer, fields, index })
    }

    /// Adds a chapter's verses (and titles): `verse_texts` of the chapter presented with the words alone.
    pub fn add_verses(&mut self, book: &BookRef, chapter: u32, items: &[VerseText]) -> Result<(), Error> {
        let f = self.fields;
        for item in items {
            if item.text.is_empty() && item.strongs.is_empty() {
                continue;
            }
            let mut d = doc!(
                f.text => item.text.as_str(),
                f.book => book.index as u64,
                f.osis => book.osis.as_str(),
                f.testament => if book.new_testament { 2u64 } else { 1u64 },
                f.chapter => chapter as u64,
                f.verse => item.verse as u64,
                f.last_verse => item.last_verse.unwrap_or(0) as u64,
                f.title => u64::from(item.title),
            );
            let mut keys: Vec<String> = Vec::new();
            for number in &item.strongs {
                let key = strongs_key(number);
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            for key in &keys {
                d.add_text(f.lemma, key);
            }
            self.writer.add_document(d)?;
        }
        Ok(())
    }

    /// Adds a chapter parsed once: its verses and titles with the words alone, and every Strong's number in each
    /// (`ebtext::search_items`).
    pub fn add_chapter(&mut self, book: &BookRef, chapter: u32, parsed: &ParsedText) -> Result<(), Error> {
        self.add_verses(book, chapter, &search_items(parsed))
    }

    /// Finishes the index and opens it for searching.
    pub fn finish(mut self) -> Result<SearchIndex, Error> {
        self.writer.commit()?;
        self.writer.wait_merging_threads()?;
        std::fs::write(self.folder.join(FORMAT_FILE), FORMAT.to_string())?;
        SearchIndex::with_index(self.index)
    }
}

/// A module's index, open for searching. Any thread may search it.
pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    fields: Fields,
}

impl SearchIndex {
    /// The index in `folder`; None when there is none, or one in another format (to be built again).
    pub fn open(folder: &Path) -> Result<Option<SearchIndex>, Error> {
        let format = std::fs::read_to_string(folder.join(FORMAT_FILE)).ok();
        if format.as_deref().map(str::trim) != Some(FORMAT.to_string().as_str()) {
            return Ok(None);
        }
        let index = Index::open_in_dir(folder)?;
        index.tokenizers().register(TOKENIZER, WordTokenizer);
        SearchIndex::with_index(index).map(Some)
    }

    fn with_index(index: Index) -> Result<SearchIndex, Error> {
        let fields = fields_of(&index.schema())?;
        let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into()?;
        Ok(SearchIndex { index, reader, fields })
    }

    /// How many verses (and titles) the index holds.
    pub fn len(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The verses `query` finds in `range`, in the module's order (a title before its verse); each verse once.
    pub fn search(&self, query: &str, range: &Range) -> Result<Vec<Hit>, Error> {
        let Some(node) = query::parse(query) else { return Ok(Vec::new()) };
        let Some(mut q) = self.query(&node) else { return Ok(Vec::new()) };
        let f = self.fields;
        q = match range {
            Range::All => q,
            Range::OldTestament | Range::NewTestament => {
                let testament = if *range == Range::NewTestament { 2u64 } else { 1u64 };
                let filter = TermQuery::new(Term::from_field_u64(f.testament, testament), IndexRecordOption::Basic);
                Box::new(BooleanQuery::new(vec![(Occur::Must, q), (Occur::Must, Box::new(filter))]))
            }
            Range::Book(osis) => {
                let filter = TermQuery::new(Term::from_field_text(f.osis, osis), IndexRecordOption::Basic);
                Box::new(BooleanQuery::new(vec![(Occur::Must, q), (Occur::Must, Box::new(filter))]))
            }
        };
        let searcher = self.reader.searcher();
        let found = searcher.search(&*q, &DocSetCollector)?;
        // each segment's columns read once
        let mut keyed: Vec<((u64, u64, u64, u64), Hit)> = Vec::with_capacity(found.len());
        let mut by_segment: Vec<Vec<u32>> = vec![Vec::new(); searcher.segment_readers().len()];
        for address in found {
            by_segment[address.segment_ord as usize].push(address.doc_id);
        }
        for (ord, docs) in by_segment.iter().enumerate() {
            if docs.is_empty() {
                continue;
            }
            let fast = searcher.segment_reader(ord as u32).fast_fields();
            let column = |name: &str| fast.u64(name);
            let (book, chapter, verse, last, title) =
                (column("book")?, column("chapter")?, column("verse")?, column("last_verse")?, column("title")?);
            let osis_column = fast.str("osis")?;
            // the book's id, read once for each book (the hits come book by book)
            let mut books: Vec<(u64, String)> = Vec::new();
            for &doc in docs {
                let get = |c: &tantivy::columnar::Column<u64>| c.first(doc).unwrap_or(0);
                let book_number = get(&book);
                let osis = match books.iter().rev().find(|(b, _)| *b == book_number) {
                    Some((_, osis)) => osis.clone(),
                    None => {
                        let mut osis = String::new();
                        if let Some(column) = &osis_column {
                            if let Some(ord) = column.term_ords(doc).next() {
                                column.ord_to_str(ord, &mut osis)?;
                            }
                        }
                        books.push((book_number, osis.clone()));
                        osis
                    }
                };
                let is_title = get(&title) == 1;
                let hit = Hit {
                    osis,
                    chapter: get(&chapter) as u32,
                    verse: get(&verse) as u32,
                    last_verse: Some(get(&last) as u32).filter(|&l| l > 0),
                    title: is_title,
                };
                // a title sorts before the verse it stands before
                keyed.push(((book_number, get(&chapter), get(&verse), u64::from(!is_title)), hit));
            }
        }
        keyed.sort_by_key(|(k, _)| *k);
        keyed.dedup_by(|a, b| a.0 == b.0);
        Ok(keyed.into_iter().map(|(_, hit)| hit).collect())
    }

    fn query(&self, node: &Node) -> Option<Box<dyn Query>> {
        let f = self.fields;
        match node {
            Node::All(parts) | Node::Any(parts) => {
                let occur = if matches!(node, Node::All(_)) { Occur::Must } else { Occur::Should };
                let clauses: Vec<(Occur, Box<dyn Query>)> =
                    parts.iter().filter_map(|p| self.query(p)).map(|q| (occur, q)).collect();
                match clauses.len() {
                    0 => None,
                    1 => clauses.into_iter().next().map(|(_, q)| q),
                    _ => Some(Box::new(BooleanQuery::new(clauses))),
                }
            }
            Node::Word { field: QueryField::Lemma, text, .. } | Node::Phrase { field: QueryField::Lemma, text } => {
                // a bare number looks in either language (each number is indexed once, `strongs_key`)
                let clauses: Vec<(Occur, Box<dyn Query>)> = lemma_keys(text)?
                    .iter()
                    .map(|key| {
                        let term = TermQuery::new(Term::from_field_text(f.lemma, key), IndexRecordOption::Basic);
                        (Occur::Should, Box::new(term) as Box<dyn Query>)
                    })
                    .collect();
                match clauses.len() {
                    0 => None,
                    1 => clauses.into_iter().next().map(|(_, q)| q),
                    _ => Some(Box::new(BooleanQuery::new(clauses))),
                }
            }
            Node::Word { field: QueryField::Text, text, prefix } => self.words_query(text, *prefix),
            Node::Phrase { field: QueryField::Text, text } => self.words_query(text, false),
        }
    }

    /// One word (a prefix when asked), or words one after another. A word in a script written without spaces between
    /// words (Thai and the like, `analysis::is_unspaced`) is looked for inside the index's words, as the runs between
    /// spaces are what the index keeps; words of such scripts typed apart must all be in the verse.
    fn words_query(&self, text: &str, prefix: bool) -> Option<Box<dyn Query>> {
        let words: Vec<String> = analysis::words(text).into_iter().map(|(w, _, _)| w).collect();
        if !words.is_empty() && words.iter().all(|w| analysis::is_unspaced(w)) {
            let clauses: Vec<(Occur, Box<dyn Query>)> = words
                .iter()
                .filter_map(|w| {
                    RegexQuery::from_pattern(&format!(".*{}.*", analysis::regex_escaped(w)), self.fields.text).ok()
                })
                .map(|q| (Occur::Must, Box::new(q) as Box<dyn Query>))
                .collect();
            return match clauses.len() {
                0 => None,
                1 => clauses.into_iter().next().map(|(_, q)| q),
                _ => Some(Box::new(BooleanQuery::new(clauses))),
            };
        }
        let terms: Vec<Term> = words.iter().map(|w| Term::from_field_text(self.fields.text, w)).collect();
        match terms.len() {
            0 => None,
            1 if prefix => Some(Box::new(FuzzyTermQuery::new_prefix(terms[0].clone(), 0, false))),
            1 => Some(Box::new(TermQuery::new(terms[0].clone(), IndexRecordOption::Basic))),
            _ => Some(Box::new(PhraseQuery::new(terms))),
        }
    }

    /// "Did you mean …?": for each word of `query` that the index does not have
    /// (a word, or a word of a phrase; not a Strong's number, a word's start, or a word of a script written without
    /// spaces), the index's words closest to it, at most `limit`, the closest first and then the most used. Empty when
    /// every word is there. The words given are as the index keeps them (lower-cased, accents and points folded; a final
    /// sigma shown as ς).
    pub fn suggestions(&self, query: &str, limit: usize) -> Result<Vec<Suggestion>, Error> {
        let Some(node) = query::parse(query) else { return Ok(Vec::new()) };
        let mut typed: Vec<String> = Vec::new();
        query::words_of(&node, &mut typed);
        let searcher = self.reader.searcher();
        let mut out: Vec<Suggestion> = Vec::new();
        let mut vocabulary: Option<Vec<(String, u64)>> = None;
        for word in typed {
            for (folded, _, _) in analysis::words(&word) {
                if analysis::is_unspaced(&folded) || out.iter().any(|s| s.word == folded) {
                    continue;
                }
                if searcher.doc_freq(&Term::from_field_text(self.fields.text, &folded))? > 0 {
                    continue;
                }
                if vocabulary.is_none() {
                    vocabulary = Some(self.vocabulary()?);
                }
                let words = vocabulary.as_ref().unwrap();
                let wanted: Vec<char> = folded.chars().collect();
                let most = if wanted.len() <= 4 { 1 } else { 2 };
                let mut close: Vec<(usize, u64, &str)> = words
                    .iter()
                    .filter_map(|(w, n)| {
                        let d = edit_distance(&wanted, w, most)?;
                        Some((d, *n, w.as_str()))
                    })
                    .collect();
                close.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
                let candidates: Vec<String> = close.into_iter().take(limit).map(|(_, _, w)| shown(w)).collect();
                out.push(Suggestion { word: folded, candidates });
            }
        }
        Ok(out)
    }

    /// `query` with each word the index lacks replaced by its closest word: one "Did you mean …?" line. None when every
    /// word is there or one has nothing close.
    pub fn did_you_mean(&self, query: &str) -> Result<Option<String>, Error> {
        let Some(node) = query::parse(query) else { return Ok(None) };
        let suggestions = self.suggestions(query, 1)?;
        if suggestions.is_empty() || suggestions.iter().any(|s| s.candidates.is_empty()) {
            return Ok(None);
        }
        let replace = |word: &str| -> String {
            let folded: Vec<String> = analysis::words(word).into_iter().map(|(w, _, _)| w).collect();
            if !folded.iter().any(|w| suggestions.iter().any(|s| &s.word == w)) {
                return word.to_string(); // a word the index has stays as typed
            }
            folded
                .iter()
                .map(|w| {
                    suggestions.iter().find(|s| &s.word == w).map(|s| s.candidates[0].clone()).unwrap_or(w.clone())
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        Ok(Some(query::to_query(&node, &replace)))
    }

    /// Every word of the text field with how many verses have it (one segment's count after another, summed).
    fn vocabulary(&self) -> Result<Vec<(String, u64)>, Error> {
        let searcher = self.reader.searcher();
        let mut counts: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        for segment in searcher.segment_readers() {
            let inverted = segment.inverted_index(self.fields.text)?;
            let mut stream = inverted.terms().stream()?;
            while stream.advance() {
                if let Ok(word) = std::str::from_utf8(stream.key()) {
                    *counts.entry(word.to_string()).or_default() += stream.value().doc_freq as u64;
                }
            }
        }
        Ok(counts.into_iter().collect())
    }

    /// The Tantivy index itself, for tools.
    pub fn index(&self) -> &Index {
        &self.index
    }
}
