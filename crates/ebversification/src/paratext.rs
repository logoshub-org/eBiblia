// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Paratext's versifications, for USFM Bibles (ported from ScriptureViewer's
//! `ScriptureTextVersification` 0.3.3, Logos Hub's own): the books USFM names by code, Paratext's six standard systems
//! (SIL's `.vrs` files, MIT, embedded as they are in `data/paratext`), a reader of `.vrs` files, and the system a Bible's
//! text fits best. A USFM Bible's own versification (its books as its files hold them, with a system's mappings) is
//! made from these by `ebtext::usfm::Bible`.
//!
//! The `.vrs` format is line-based text:
//!
//! ```text
//! # Versification  "English"                a comment; the first one names the system
//! GEN 1:31 2:25 3:24 …                       a book: each chapter and its last verse
//! GEN 32:1-32 = GEN 32:2-33                  verses here = the same verses in the Original
//! ESG 4:17 = ESG 4:17a                       a verse can map to part of a verse
//! -ACT 8:37                                  a verse this system does not have
//! ```
//!
//! Mappings follow Paratext: the left range sets how many verses map, the right side where the first goes, and a later
//! line for the same verse replaces an earlier one. A range whose end is before its start is one verse. Lines starting
//! `&` or `*`, and anything unreadable, are skipped.

use crate::system::Testament;
use std::sync::OnceLock;

/// A book by its USFM code, with the OSIS id eBiblia uses everywhere else and its English name (SWORD's, where SWORD
/// has the book, so a USFM Bible and a SWORD module name a book alike; Paratext's for the books only Paratext has).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParatextBook {
    /// The three-letter code ("GEN", "1SA").
    pub code: &'static str,
    pub osis: &'static str,
    pub name: &'static str,
    pub testament: Testament,
}

impl ParatextBook {
    /// The book with this code, in any case.
    pub fn by_code(code: &str) -> Option<&'static ParatextBook> {
        let code = code.to_uppercase();
        BOOKS.iter().find(|b| b.code == code)
    }

    /// The book with this OSIS id.
    pub fn by_osis(osis: &str) -> Option<&'static ParatextBook> {
        BOOKS.iter().find(|b| b.osis == osis)
    }

    /// Its place in Paratext's order.
    pub fn order(&self) -> usize {
        BOOKS.iter().position(|b| b.code == self.code).unwrap_or(usize::MAX)
    }
}

const fn ot(code: &'static str, osis: &'static str, name: &'static str) -> ParatextBook {
    ParatextBook { code, osis, name, testament: Testament::Old }
}

const fn nt(code: &'static str, osis: &'static str, name: &'static str) -> ParatextBook {
    ParatextBook { code, osis, name, testament: Testament::New }
}

/// The books in Paratext's order (its book numbering, which eBible's file names follow): the 66, then the deuterocanon
/// and the other books the standard versifications use.
pub static BOOKS: &[ParatextBook] = &[
    ot("GEN", "Gen", "Genesis"),
    ot("EXO", "Exod", "Exodus"),
    ot("LEV", "Lev", "Leviticus"),
    ot("NUM", "Num", "Numbers"),
    ot("DEU", "Deut", "Deuteronomy"),
    ot("JOS", "Josh", "Joshua"),
    ot("JDG", "Judg", "Judges"),
    ot("RUT", "Ruth", "Ruth"),
    ot("1SA", "1Sam", "I Samuel"),
    ot("2SA", "2Sam", "II Samuel"),
    ot("1KI", "1Kgs", "I Kings"),
    ot("2KI", "2Kgs", "II Kings"),
    ot("1CH", "1Chr", "I Chronicles"),
    ot("2CH", "2Chr", "II Chronicles"),
    ot("EZR", "Ezra", "Ezra"),
    ot("NEH", "Neh", "Nehemiah"),
    ot("EST", "Esth", "Esther"),
    ot("JOB", "Job", "Job"),
    ot("PSA", "Ps", "Psalms"),
    ot("PRO", "Prov", "Proverbs"),
    ot("ECC", "Eccl", "Ecclesiastes"),
    ot("SNG", "Song", "Song of Solomon"),
    ot("ISA", "Isa", "Isaiah"),
    ot("JER", "Jer", "Jeremiah"),
    ot("LAM", "Lam", "Lamentations"),
    ot("EZK", "Ezek", "Ezekiel"),
    ot("DAN", "Dan", "Daniel"),
    ot("HOS", "Hos", "Hosea"),
    ot("JOL", "Joel", "Joel"),
    ot("AMO", "Amos", "Amos"),
    ot("OBA", "Obad", "Obadiah"),
    ot("JON", "Jonah", "Jonah"),
    ot("MIC", "Mic", "Micah"),
    ot("NAM", "Nah", "Nahum"),
    ot("HAB", "Hab", "Habakkuk"),
    ot("ZEP", "Zeph", "Zephaniah"),
    ot("HAG", "Hag", "Haggai"),
    ot("ZEC", "Zech", "Zechariah"),
    ot("MAL", "Mal", "Malachi"),
    nt("MAT", "Matt", "Matthew"),
    nt("MRK", "Mark", "Mark"),
    nt("LUK", "Luke", "Luke"),
    nt("JHN", "John", "John"),
    nt("ACT", "Acts", "Acts"),
    nt("ROM", "Rom", "Romans"),
    nt("1CO", "1Cor", "I Corinthians"),
    nt("2CO", "2Cor", "II Corinthians"),
    nt("GAL", "Gal", "Galatians"),
    nt("EPH", "Eph", "Ephesians"),
    nt("PHP", "Phil", "Philippians"),
    nt("COL", "Col", "Colossians"),
    nt("1TH", "1Thess", "I Thessalonians"),
    nt("2TH", "2Thess", "II Thessalonians"),
    nt("1TI", "1Tim", "I Timothy"),
    nt("2TI", "2Tim", "II Timothy"),
    nt("TIT", "Titus", "Titus"),
    nt("PHM", "Phlm", "Philemon"),
    nt("HEB", "Heb", "Hebrews"),
    nt("JAS", "Jas", "James"),
    nt("1PE", "1Pet", "I Peter"),
    nt("2PE", "2Pet", "II Peter"),
    nt("1JN", "1John", "I John"),
    nt("2JN", "2John", "II John"),
    nt("3JN", "3John", "III John"),
    nt("JUD", "Jude", "Jude"),
    nt("REV", "Rev", "Revelation of John"),
    ot("TOB", "Tob", "Tobit"),
    ot("JDT", "Jdt", "Judith"),
    ot("ESG", "EsthGr", "Esther (Greek)"),
    ot("WIS", "Wis", "Wisdom"),
    ot("SIR", "Sir", "Sirach"),
    ot("BAR", "Bar", "Baruch"),
    ot("LJE", "EpJer", "Epistle of Jeremiah"),
    ot("S3Y", "PrAzar", "Prayer of Azariah"),
    ot("SUS", "Sus", "Susanna"),
    ot("BEL", "Bel", "Bel and the Dragon"),
    ot("1MA", "1Macc", "I Maccabees"),
    ot("2MA", "2Macc", "II Maccabees"),
    ot("3MA", "3Macc", "III Maccabees"),
    ot("4MA", "4Macc", "IV Maccabees"),
    ot("1ES", "1Esd", "I Esdras"),
    ot("2ES", "2Esd", "II Esdras"),
    ot("MAN", "PrMan", "Prayer of Manasses"),
    ot("PS2", "AddPs", "Additional Psalm"),
    ot("ODA", "Odes", "Odes"),
    ot("PSS", "PssSol", "Psalms of Solomon"),
    ot("JSA", "JoshA", "Joshua A"),
    ot("JDB", "JudgB", "Judges B"),
    ot("TBS", "TobS", "Tobit S"),
    ot("SST", "SusTh", "Susanna (Theodotion)"),
    ot("DNT", "DanTh", "Daniel (Theodotion)"),
    ot("BLT", "BelTh", "Bel (Theodotion)"),
    ot("EZA", "4Ezra", "Apocalypse of Ezra"),
    ot("5EZ", "5Ezra", "5 Ezra"),
    ot("6EZ", "6Ezra", "6 Ezra"),
    ot("DAG", "DanGr", "Daniel (Greek)"),
    ot("JUB", "Jub", "Jubilees"),
    ot("ENO", "1En", "I Enoch"),
    nt("LAO", "EpLao", "Laodiceans"),
];

/// One verse, numbered by some versification: the book's OSIS id, the chapter, the verse (0 for text before verse 1),
/// and a part letter where a system splits a verse ("ESG 4:17a").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VerseRef {
    pub book: String,
    pub chapter: i64,
    pub verse: i64,
    pub part: Option<String>,
}

/// `count` verses from `here` are the same number of verses from `original`, in the Original versification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub here: VerseRef,
    pub original: VerseRef,
    /// At least 1.
    pub count: i64,
}

/// A book of a versification: its name, OSIS id, the verses in each chapter (first chapter first; their count is the
/// number of chapters), and its testament.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersificationBook {
    pub name: String,
    pub osis: String,
    pub verses_per_chapter: Vec<i64>,
    pub testament: Testament,
}

impl VersificationBook {
    /// The verses in a chapter (from 1); 0 for one the book does not have.
    pub fn verse_count(&self, chapter: i64) -> i64 {
        usize::try_from(chapter - 1).ok().and_then(|i| self.verses_per_chapter.get(i)).copied().unwrap_or(0)
    }
}

/// A versification as plain data (ScriptureViewer's `Versification`): its books in order with their verses, and where
/// its verses are in the Original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Versification {
    /// "English", "Original", or a `.vrs` file's own name.
    pub name: String,
    pub books: Vec<VersificationBook>,
    /// In the order given; a later mapping of the same verse wins.
    pub mappings: Vec<Mapping>,
    /// Verses inside the system's chapters that it does not have.
    pub excluded: Vec<VerseRef>,
}

impl Versification {
    /// The index of the book with this name or OSIS id; a name written another common way ("1 Corinthians" for
    /// "I Corinthians", "Revelation" for "Revelation of John") is found too.
    pub fn book_index(&self, name: &str) -> Option<usize> {
        if let Some(exact) = self.books.iter().position(|b| b.name == name || b.osis == name) {
            return Some(exact);
        }
        let plain = plain_book_name(name);
        self.books.iter().position(|b| plain_book_name(&b.name) == plain)
    }
}

/// A book's name with a leading Roman numeral as a digit and without " of John".
fn plain_book_name(name: &str) -> String {
    let mut plain = if let Some(rest) = name.strip_prefix("III ") {
        format!("3 {rest}")
    } else if let Some(rest) = name.strip_prefix("II ") {
        format!("2 {rest}")
    } else if let Some(rest) = name.strip_prefix("I ") {
        format!("1 {rest}")
    } else {
        name.to_string()
    };
    if let Some(rest) = plain.strip_suffix(" of John") {
        plain = rest.to_string();
    }
    plain
}

// The reader

/// Tab or a space separator (Unicode's Zs, which is fixed): Foundation's `CharacterSet.whitespaces`.
fn is_horizontal_white_space(c: char) -> bool {
    matches!(c, '\t' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// The non-empty pieces of `s` between `separator`s; with `keep_empty`, the empty ones too.
fn pieces(s: &str, separator: char, keep_empty: bool) -> Vec<&str> {
    s.split(separator).filter(|p| keep_empty || !p.is_empty()).collect()
}

/// A number as Swift's `Int(_:)` reads one: an optional sign and ASCII digits, nothing else.
fn int(s: &str) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// The system in a `.vrs` file's text; `name` overrides the one its first comment gives.
pub fn read_vrs(text: &str, name: Option<&str>) -> Versification {
    let mut books = Vec::new();
    let mut mappings = Vec::new();
    let mut excluded = Vec::new();
    let mut file_name: Option<String> = None;
    // a line ends at LF, VT, FF, CR, NEL, or the line or paragraph separator; empty lines are left out
    let lines =
        text.split(['\n', '\u{0B}', '\u{0C}', '\r', '\u{85}', '\u{2028}', '\u{2029}']).filter(|l| !l.is_empty());
    for raw in lines {
        if file_name.is_none() {
            file_name = system_name(raw);
        }
        let line = raw.split('#').next().unwrap_or("").trim_matches(is_horizontal_white_space);
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('-') {
            if let Some(run) = verse_run(rest) {
                excluded.push(run.0);
            }
        } else if line.starts_with('&') || line.starts_with('*') {
            continue;
        } else if line.contains('=') {
            let sides = pieces(line, '=', true);
            if sides.len() == 2 {
                if let (Some(here), Some(original)) = (verse_run(sides[0]), verse_run(sides[1])) {
                    mappings.push(Mapping { here: here.0, original: original.0, count: here.1.max(1) });
                }
            }
        } else if let Some(book) = book_line(line) {
            books.push(book);
        }
    }
    Versification { name: name.map(str::to_string).or(file_name).unwrap_or_default(), books, mappings, excluded }
}

/// `English` from `# Versification  "English"`.
fn system_name(line: &str) -> Option<String> {
    if !line.starts_with('#') || !line.contains("Versification") {
        return None;
    }
    let parts = pieces(line, '"', true);
    (parts.len() >= 3).then(|| parts[1].to_string())
}

/// `GEN 1:31 2:25 …`: the verses of each chapter; a chapter the line skips has none.
fn book_line(line: &str) -> Option<VersificationBook> {
    let fields = pieces(line, ' ', false);
    if fields.len() < 2 || fields[0].chars().count() != 3 {
        return None;
    }
    let mut verses: Vec<i64> = Vec::new();
    for field in &fields[1..] {
        let pair = pieces(field, ':', false);
        if pair.len() != 2 {
            return None;
        }
        let (chapter, last) = (int(pair[0])?, int(pair[1])?);
        if chapter < 1 {
            return None;
        }
        while (verses.len() as i64) < chapter {
            verses.push(0);
        }
        verses[(chapter - 1) as usize] = last;
    }
    let code = fields[0];
    let known = ParatextBook::by_code(code);
    Some(VersificationBook {
        name: known.map_or(code, |b| b.name).to_string(),
        osis: known.map_or(code, |b| b.osis).to_string(),
        verses_per_chapter: verses,
        testament: known.map_or(Testament::Old, |b| b.testament),
    })
}

/// `GEN 32:1-32`, `ESG 4:17a`: the first verse and how many verses the range has.
fn verse_run(text: &str) -> Option<(VerseRef, i64)> {
    let fields = pieces(text, ' ', false);
    if fields.len() != 2 || fields[0].chars().count() != 3 {
        return None;
    }
    let chapter_verse = pieces(fields[1], ':', false);
    if chapter_verse.len() != 2 {
        return None;
    }
    let chapter = int(chapter_verse[0])?;
    let range = pieces(chapter_verse[1], '-', false);
    let (verse, part) = verse_and_part(range.first()?)?;
    let mut count = 1;
    if range.len() == 2 {
        if let Some((last, _)) = verse_and_part(range[1]) {
            if last > verse {
                count = last - verse + 1;
            }
        }
    }
    let code = fields[0];
    let book = ParatextBook::by_code(code).map_or(code, |b| b.osis).to_string();
    Some((VerseRef { book, chapter, verse, part }, count))
}

/// `17a`: 17 and "a".
fn verse_and_part(text: &str) -> Option<(i64, Option<String>)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let verse: i64 = text[..digits].parse().ok()?;
    let rest = &text[digits..];
    if !rest.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some((verse, (!rest.is_empty()).then(|| rest.to_string())))
}

// The six systems

const ORIGINAL: &str = include_str!("../data/paratext/org.vrs");
const ENGLISH: &str = include_str!("../data/paratext/eng.vrs");
const SEPTUAGINT: &str = include_str!("../data/paratext/lxx.vrs");
const VULGATE: &str = include_str!("../data/paratext/vul.vrs");
const RUSSIAN_PROTESTANT: &str = include_str!("../data/paratext/rsc.vrs");
const RUSSIAN_ORTHODOX: &str = include_str!("../data/paratext/rso.vrs");

/// Paratext's six systems, in Paratext's numbering (Original 1, Septuagint 2, Vulgate 3, English 4, Russian Protestant
/// 5, Russian Orthodox 6), each read once.
pub fn systems() -> &'static [Versification; 6] {
    static SYSTEMS: OnceLock<[Versification; 6]> = OnceLock::new();
    SYSTEMS.get_or_init(|| {
        [ORIGINAL, SEPTUAGINT, VULGATE, ENGLISH, RUSSIAN_PROTESTANT, RUSSIAN_ORTHODOX].map(|text| read_vrs(text, None))
    })
}

/// A system by its file code ("eng", "org", "lxx", "vul", "rsc", "rso") or its name ("English"), in any case.
pub fn system(name: &str) -> Option<&'static Versification> {
    let [original, septuagint, vulgate, english, protestant, orthodox] = systems();
    match name.to_lowercase().as_str() {
        "org" | "original" => Some(original),
        "eng" | "english" => Some(english),
        "lxx" | "septuagint" => Some(septuagint),
        "vul" | "vulgate" => Some(vulgate),
        "rsc" | "russian protestant" | "russianprotestant" => Some(protestant),
        "rso" | "russian orthodox" | "russianorthodox" => Some(orthodox),
        _ => None,
    }
}

/// A Bible's book as its text has it: its OSIS id, its chapters, and each chapter's last verse.
pub struct BookShape<'a> {
    pub osis: &'a str,
    pub chapters: &'a [u32],
    /// The last verse of each chapter in `chapters` (0 for none).
    pub last_verse: &'a dyn Fn(u32) -> i64,
}

/// The system a Bible's books fit best (an idea of SIL's Haiola, written again): the fewest verses the system does not
/// have (a whole book it lacks counts every verse), then the fewest it has that the books lack. English first, so it
/// wins a tie. Only a guess for a text that follows no system exactly.
pub fn best_fit(books: &[BookShape]) -> &'static Versification {
    let [original, septuagint, vulgate, english, protestant, orthodox] = systems();
    let mut best = english;
    let (mut best_extra, mut best_missing) = (i64::MAX, i64::MAX);
    for system in [english, original, septuagint, vulgate, protestant, orthodox] {
        let (mut extra, mut missing) = (0i64, 0i64);
        for book in books {
            let Some(index) = system.book_index(book.osis) else {
                // a chapter the file repeats counts once, as the apps' table of last verses keyed by chapter has it
                let mut seen = Vec::new();
                for &chapter in book.chapters {
                    if !seen.contains(&chapter) {
                        seen.push(chapter);
                        extra += (book.last_verse)(chapter);
                    }
                }
                continue;
            };
            let shape = &system.books[index];
            for &chapter in book.chapters {
                let text = (book.last_verse)(chapter);
                let expected = shape.verse_count(chapter as i64);
                extra += (text - expected).max(0);
                missing += (expected - text).max(0);
            }
        }
        if extra < best_extra || (extra == best_extra && missing < best_missing) {
            best_extra = extra;
            best_missing = missing;
            best = system;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
    }

    #[test]
    fn the_embedded_files_are_upstreams_bytes() {
        // SIL's libpalaso b4f7a6d, as ScriptureViewer's tests record them
        for (text, size, hash) in [
            (ORIGINAL, 11817, 0x790f92f53590e677),
            (ENGLISH, 18787, 0x713e9241b4dba7e3),
            (SEPTUAGINT, 29247, 0x48d4a9c763747a54),
            (VULGATE, 30174, 0x1d6e09cd71cde6ad),
            (RUSSIAN_PROTESTANT, 14322, 0xc6b295000dbe9a8a),
            (RUSSIAN_ORTHODOX, 19635, 0x98e1289ad233056e),
        ] {
            assert_eq!((text.len(), fnv(text.as_bytes())), (size, hash));
        }
    }

    #[test]
    fn each_system_has_its_name_and_books() {
        let names: Vec<(&str, usize)> = systems().iter().map(|s| (s.name.as_str(), s.books.len())).collect();
        assert_eq!(
            names,
            [
                ("Original", 95),
                ("Septuagint", 89),
                ("Vulgate", 89),
                ("English", 92),
                ("Russian Protestant", 66),
                ("Russian Orthodox", 79)
            ]
        );
        let english = system("eng").unwrap();
        assert_eq!(english.mappings.len(), 269);
        assert_eq!(system("Septuagint").unwrap().excluded.len(), 304);
        assert_eq!(system("Russian Orthodox").unwrap().name, "Russian Orthodox");
        let genesis = &english.books[0];
        assert_eq!((genesis.osis.as_str(), genesis.name.as_str()), ("Gen", "Genesis"));
        assert_eq!((genesis.verses_per_chapter.len(), genesis.verse_count(1)), (50, 31));
        let matthew = &english.books[english.book_index("Matt").unwrap()];
        assert_eq!(matthew.testament, Testament::New);
        assert_eq!(english.book_index("1 Corinthians"), english.book_index("1Cor"));
        assert_eq!(english.book_index("Revelation"), english.book_index("Rev"));
    }

    #[test]
    fn reads_a_vrs_file() {
        let read = read_vrs(
            "# Versification  \"Mine\"\r\nGEN 1:31 3:24 # a comment\nPSA 3:9\n\
             GEN 32:1-32 = GEN 32:2-33\nESG 4:17 = ESG 4:17a\nDAG 3:52-23 = DAG 3:1\n-ACT 8:37\n&GEN 1:1 = GEN 1:2\nXX\n",
            None,
        );
        assert_eq!(read.name, "Mine");
        assert_eq!(read.books.len(), 2);
        assert_eq!(read.books[0].verses_per_chapter, vec![31, 0, 24]);
        let verse = |book: &str, chapter, verse, part: Option<&str>| VerseRef {
            book: book.into(),
            chapter,
            verse,
            part: part.map(str::to_string),
        };
        assert_eq!(
            read.mappings,
            vec![
                Mapping { here: verse("Gen", 32, 1, None), original: verse("Gen", 32, 2, None), count: 32 },
                Mapping { here: verse("EsthGr", 4, 17, None), original: verse("EsthGr", 4, 17, Some("a")), count: 1 },
                Mapping { here: verse("DanGr", 3, 52, None), original: verse("DanGr", 3, 1, None), count: 1 },
            ]
        );
        assert_eq!(read.excluded, vec![verse("Acts", 8, 37, None)]);
        assert_eq!(read_vrs("GEN 1:-\n", Some("x")).books.len(), 0);
    }

    #[test]
    fn best_fit() {
        let last = |_: u32| 9;
        let psalms = [3u32];
        let books = [BookShape { osis: "Ps", chapters: &psalms, last_verse: &last }];
        // Psalm 3 has 8 verses in English and 9 in the Original
        assert_eq!(super::best_fit(&books).name, "Original");
    }
}
