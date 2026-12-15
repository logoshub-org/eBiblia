// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! USFM Bibles (eBible.org's), kept as both apps keep them: a folder per Bible, `<USFM folder>/<id>/`, holding the book
//! files of its download and `ebible.json`, its catalogue record (the apps' `EBUSFMTranslation`, encoded as their Swift
//! encodes it, so the Bibles already installed are listed). This lists, installs and removes them; reading and parsing
//! them is `ebtext::usfm`'s. Written from the apps' code (Logos Hub's: `EBUSFMCatalogue.swift`, `EBAndroidUSFM.swift`,
//! ScriptureViewer's `USFMBible`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The record kept beside an installed Bible.
pub const RECORD_NAME: &str = "ebible.json";

/// One Bible in a repository's catalogue, and the record of an installed one (the apps' `EBUSFMTranslation`; the JSON
/// keys are theirs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsfmRecord {
    /// The repository's id for it, which names its download and its folder ("eng-kjv2006").
    pub id: String,
    /// ISO 639-3 ("eng").
    pub language_code: String,
    /// The language in its own name ("Deutsch"), and in English ("German, Standard").
    pub language_name: String,
    pub language_name_in_english: String,
    pub title: String,
    pub short_title: String,
    pub description: String,
    pub copyright: String,
    /// The licence allows passing it on (eBible's "Redistributable").
    pub redistributable: bool,
    pub update_date: String,
    pub old_testament_books: i64,
    pub new_testament_books: i64,
    pub deuterocanon_books: i64,
    pub right_to_left: bool,
    /// A versification chosen for it (the name of one of SWORD's systems); none for eBible's, which take the nearest to
    /// their books.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen_versification: Option<String>,
    /// The repository it came from; none for a Bible installed before this was recorded (eBible.org's).
    #[serde(default, rename = "repositoryID", skip_serializing_if = "Option::is_none")]
    pub repository_id: Option<String>,
}

impl UsfmRecord {
    /// The record read from JSON; None when it is not one.
    pub fn decode(bytes: &[u8]) -> Option<UsfmRecord> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a record always encodes")
    }

    /// A short name for the reader's module button (the apps' `EBUSFMTranslation.shortName`): an English Bible drops its
    /// language ("eng-kjv2006" is "KJV2006", "engkjv" "KJV"); any other keeps it and drops the separators ("kud_2014" is
    /// "KUD2014").
    pub fn short_name(&self) -> String {
        short_name(&self.id, Some(&self.language_code))
    }
}

/// The apps' `EBUSFMTranslation.shortName`.
pub fn short_name(id: &str, language_code: Option<&str>) -> String {
    let mut short = id.to_string();
    if language_code.is_some_and(|c| c.eq_ignore_ascii_case("eng"))
        && short.to_lowercase().starts_with("eng")
        && short.chars().count() > 3
    {
        short = short.chars().skip(3).collect();
        while short.chars().count() > 1 && (short.starts_with('-') || short.starts_with('_')) {
            short.remove(0);
        }
    } else {
        let joined: String = short.chars().filter(|c| *c != '-' && *c != '_').collect();
        if !joined.is_empty() {
            short = joined;
        }
    }
    short.to_uppercase()
}

/// An installed USFM Bible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsfmBible {
    pub record: UsfmRecord,
    pub folder: PathBuf,
}

impl UsfmBible {
    /// Its folder's name, which the apps call it by ("eng-kjv2006").
    pub fn name(&self) -> &str {
        self.folder.file_name().and_then(|n| n.to_str()).unwrap_or(&self.record.id)
    }

    pub fn title(&self) -> &str {
        if self.record.title.is_empty() {
            self.name()
        } else {
            &self.record.title
        }
    }
}

/// The installed Bibles in `folder`: its folders that hold a record that reads; by title, ignoring case.
pub fn installed(folder: &Path) -> Vec<UsfmBible> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(bytes) = fs::read(path.join(RECORD_NAME)) else { continue };
        if let Some(record) = UsfmRecord::decode(&bytes) {
            found.push(UsfmBible { record, folder: path });
        }
    }
    found.sort_by(|a, b| a.title().to_lowercase().cmp(&b.title().to_lowercase()).then_with(|| a.name().cmp(b.name())));
    found
}

/// The book codes Paratext numbers (ScriptureViewer's `ParatextBook.all`): a file whose `\id` gives one of them is a
/// book of the Bible; front matter (`FRT`), introductions and glossaries are not.
const BOOK_CODES: [&str; 107] = [
    "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI", "1CH", "2CH", "EZR", "NEH",
    "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM", "EZK", "DAN", "HOS", "JOL", "AMO", "OBA", "JON",
    "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC", "MAL", "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO", "2CO", "GAL",
    "EPH", "PHP", "COL", "1TH", "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE", "2PE", "1JN", "2JN", "3JN",
    "JUD", "REV", "TOB", "JDT", "ESG", "WIS", "SIR", "BAR", "LJE", "S3Y", "SUS", "BEL", "1MA", "2MA", "3MA", "4MA",
    "1ES", "2ES", "MAN", "PS2", "ODA", "PSS", "JSA", "JDB", "TBS", "SST", "DNT", "BLT", "EZA", "5EZ", "6EZ", "DAG",
    "PS3", "2BA", "LBA", "JUB", "ENO", "1MQ", "2MQ", "3MQ", "REP", "4BA", "LAO",
];

/// The book a USFM file's text names in its `\id` (its first word, in capitals), when it is a book of the Bible.
fn book_code(text: &str) -> Option<String> {
    let at = text.match_indices("\\id").find(|(i, _)| text[i + 3..].chars().next().is_some_and(char::is_whitespace))?;
    let code = text[at.0 + 3..].split_whitespace().next()?.to_uppercase();
    BOOK_CODES.contains(&code.as_str()).then_some(code)
}

/// The books of the Bible among a folder's files (`.usfm` and `.sfm` directly in it, read as UTF-8, by their `\id`), as
/// ScriptureViewer opens a USFM Bible: one with none is not a Bible. For an unpacked download: an installed Bible's books
/// are gzipped once eBiblia has opened it, and are not counted here.
pub fn books_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut codes = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let usfm = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("usfm") || e.eq_ignore_ascii_case("sfm"));
        if !usfm || !path.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if let Some(code) = book_code(&text) {
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
    }
    codes.sort();
    Ok(codes)
}

/// Why a folder was not installed as a USFM Bible.
#[derive(Debug)]
pub enum UsfmError {
    /// It holds no book of the Bible (ScriptureViewer would not open it).
    NoBooks,
    /// The record's id cannot name a folder (empty, a path, or hidden).
    BadId(String),
    Io(io::Error),
}

impl std::fmt::Display for UsfmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UsfmError::NoBooks => write!(f, "it holds no book of the Bible"),
            UsfmError::BadId(id) => write!(f, "{id:?} cannot name a Bible"),
            UsfmError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for UsfmError {}

impl From<io::Error> for UsfmError {
    fn from(e: io::Error) -> UsfmError {
        UsfmError::Io(e)
    }
}

fn usable_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']) && id != ".."
}

/// Installs an unpacked download (`unpacked`, its book files directly in it) as the Bible `record` names, in `folder`:
/// checked to hold a book of the Bible, its record written into it, and moved to `folder/<id>` in place of an earlier
/// copy. `unpacked` is used up.
pub fn install(folder: &Path, unpacked: &Path, record: &UsfmRecord) -> Result<UsfmBible, UsfmError> {
    if !usable_id(&record.id) {
        return Err(UsfmError::BadId(record.id.clone()));
    }
    if books_in(unpacked)?.is_empty() {
        return Err(UsfmError::NoBooks);
    }
    fs::write(unpacked.join(RECORD_NAME), record.encode())?;
    fs::create_dir_all(folder)?;
    let destination = folder.join(&record.id);
    // the earlier copy is moved aside first, so a failure leaves one of the two
    let old = folder.join(format!(".{}-old-{}", record.id, std::process::id()));
    let had = destination.exists();
    if had {
        let _ = fs::remove_dir_all(&old);
        fs::rename(&destination, &old)?;
    }
    if let Err(e) = move_folder(unpacked, &destination) {
        if had {
            let _ = fs::rename(&old, &destination);
        }
        return Err(e.into());
    }
    if had {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(UsfmBible { record: record.clone(), folder: destination })
}

/// A folder moved, or copied and removed when it is on another volume.
fn move_folder(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            move_folder(&path, &to.join(entry.file_name()))?;
        } else {
            fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    fs::remove_dir_all(from)
}

/// Removes the installed Bible `name` from `folder`; false when there is none.
pub fn remove(folder: &Path, name: &str) -> io::Result<bool> {
    if !usable_id(name) {
        return Ok(false);
    }
    let path = folder.join(name);
    if !path.join(RECORD_NAME).is_file() {
        return Ok(false);
    }
    fs::remove_dir_all(path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        // the apps' examples (EBUSFMTranslation.shortName)
        assert_eq!(short_name("engkjv", Some("eng")), "KJV");
        assert_eq!(short_name("eng-web", Some("eng")), "WEB");
        assert_eq!(short_name("eng-kjv2006", Some("eng")), "KJV2006");
        assert_eq!(short_name("kud_2014", Some("kud")), "KUD2014");
        assert_eq!(short_name("eng", Some("eng")), "ENG");
        assert_eq!(short_name("engwebp", None), "ENGWEBP");
    }

    #[test]
    fn records_as_the_apps_wrote_them() {
        // as Swift's JSONEncoder writes an EBUSFMTranslation (its "/" escaped, a nil left out)
        let swift = br#"{"id":"eng-kjv2006","languageCode":"eng","languageName":"English","languageNameInEnglish":"English","title":"King James Version","shortTitle":"KJV","description":"x","copyright":"public domain","redistributable":true,"updateDate":"2024-01-01","oldTestamentBooks":39,"newTestamentBooks":27,"deuterocanonBooks":0,"rightToLeft":false,"repositoryID":"ebible-usfm","details":"https:\/\/ebible.org\/"}"#;
        let record = UsfmRecord::decode(swift).unwrap();
        assert_eq!(record.repository_id.as_deref(), Some("ebible-usfm"));
        assert_eq!(record.chosen_versification, None);
        assert_eq!(record.old_testament_books, 39);
        let back = String::from_utf8(record.encode()).unwrap();
        assert!(back.contains("\"repositoryID\":\"ebible-usfm\"") && !back.contains("chosenVersification"));
        assert_eq!(UsfmRecord::decode(back.as_bytes()).unwrap(), record);
        assert_eq!(UsfmRecord::decode(b"{}"), None);
    }

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ebiblia-describe-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (file, text) in files {
            fs::write(dir.join(file), text).unwrap();
        }
        dir
    }

    const GENESIS: &str = "\\id GEN - Test Bible\n\\h Genesis\n\\toc1 The First Book of Moses\n\\c 1\n\\v 1 In the beginning God created the heaven and the earth.\n";
    const MATTHEW: &str =
        "\\id MAT - Test Bible\n\\h Matthew\n\\c 1\n\\v 1 The book of the generation of Jesus Christ.\n";
    const TOBIT: &str = "\\id TOB - Test Bible\n\\h Tobit\n\\c 1\n\\v 1 The book of the words of Tobit.\n";

    #[test]
    fn described_by_the_catalogue() {
        let dir = folder("catalogue", &[("02-GENeng-test.usfm", GENESIS)]);
        let mut record = UsfmRecord::decode(br#"{"id":"eng-test","languageCode":"eng","languageName":"English","languageNameInEnglish":"English","title":"From the catalogue","shortTitle":"","description":"","copyright":"","redistributable":true,"updateDate":"","oldTestamentBooks":39,"newTestamentBooks":27,"deuterocanonBooks":0,"rightToLeft":false}"#).unwrap();
        record.repository_id = Some("ebible-usfm".into());
        // the id from the upload's name, and else from the books' file names
        for name in [Some("eng-test_usfm.zip"), None] {
            let d = describe(&dir, name, std::slice::from_ref(&record)).unwrap();
            assert_eq!((d.from, d.record.title.as_str()), (DescribedFrom::Catalogue, "From the catalogue"), "{name:?}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn described_by_copr() {
        // the shape Haiola writes (written for the test)
        let copr = "<!DOCTYPE html><html lang=\"de\"><head><title>Testbibel  </title></head><body>\n\
            <div class=\"main\"><div class=\"toc\"><a href=\"https://ebible.org/deutest\">Die Testbibel</a></div></br>\n\
            <h1 class='x'>Die Testbibel</h1>\n<h2>A Bible written for a test</h2>\n\
            <p>Copyright &copy; 2026 Logos Hub<br />\n\
            Language: <a href='http://www.ethnologue.org/language/deu' target='_blank'>Deutsch (German, Standard)</a><br />\n</p>\n\
            <p><br/>2026-12-02</p><p>This work is licensed under <a href='https://creativecommons.org/licenses/by-sa/4.0/'>CC BY-SA</a>.</p></body></html>";
        let dir =
            folder("copr", &[("copr.htm", copr), ("02-GENdeutest.usfm", GENESIS), ("70-MATdeutest.usfm", MATTHEW)]);
        let d = describe(&dir, Some("deutest_usfm.zip"), &[]).unwrap();
        assert_eq!(d.from, DescribedFrom::Copr);
        let r = d.record;
        assert_eq!(
            (r.id.as_str(), r.title.as_str(), r.description.as_str()),
            ("deutest", "Die Testbibel", "A Bible written for a test")
        );
        assert_eq!(r.copyright, "Copyright © 2026 Logos Hub");
        assert_eq!(
            (r.language_code.as_str(), r.language_name.as_str(), r.language_name_in_english.as_str()),
            ("deu", "Deutsch", "German, Standard")
        );
        assert_eq!((r.update_date.as_str(), r.redistributable), ("2026-12-02", true));
        assert_eq!(
            (r.old_testament_books, r.new_testament_books, r.deuterocanon_books, r.right_to_left),
            (1, 1, 0, false)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn described_by_the_books() {
        let hebrew = "\\id GEN\n\\h \u{05d1}\u{05bc}\u{05b0}\u{05e8}\u{05b5}\u{05d0}\u{05e9}\u{05b4}\u{05c1}\u{05d9}\u{05ea}\n\\c 1\n\\v 1 \u{05d1}\u{05b0}\u{05bc}\u{05e8}\u{05b5}\u{05d0}\u{05e9}\u{05b4}\u{05c1}\u{05d9}\u{05ea} \u{05d1}\u{05b8}\u{05bc}\u{05e8}\u{05b8}\u{05d0}\n";
        let dir = folder(
            "books",
            &[
                ("01GENtst.SFM", GENESIS),
                ("40MATtst.SFM", MATTHEW),
                ("68TOBtst.SFM", TOBIT),
                ("00FRTtst.SFM", "\\id FRT\n"),
            ],
        );
        let d = describe(&dir, None, &[]).unwrap();
        assert_eq!(d.from, DescribedFrom::Books);
        let r = d.record;
        assert_eq!((r.id.as_str(), r.title.as_str(), r.language_code.as_str()), ("tst", "Test Bible", "tst"));
        assert_eq!(
            (r.old_testament_books, r.new_testament_books, r.deuterocanon_books, r.redistributable),
            (1, 1, 1, false)
        );
        let _ = fs::remove_dir_all(&dir);
        // no title they agree on: the id; text in Hebrew letters: right to left
        let dir = folder("hebrew", &[("02-GENhbo-test.usfm", hebrew)]);
        let r = describe(&dir, Some("hbo-test_usfm.zip"), &[]).unwrap().record;
        assert_eq!((r.title.as_str(), r.language_code.as_str(), r.right_to_left), ("hbo-test", "hbo", true));
        let _ = fs::remove_dir_all(&dir);
        let dir = folder("none", &[("00-FRT.usfm", "\\id FRT\n"), ("copr.htm", "<h1>x</h1>")]);
        assert!(matches!(describe(&dir, None, &[]), Err(UsfmError::NoBooks)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn book_codes() {
        assert_eq!(book_code("\\id GEN World English Bible\n\\c 1"), Some("GEN".into()));
        assert_eq!(book_code("\u{feff}\\id jhn\r\n"), Some("JHN".into()));
        assert_eq!(book_code("\\id 4BA"), Some("4BA".into()));
        assert_eq!(book_code("\\id FRT front matter"), None);
        assert_eq!(book_code("\\ide UTF-8\n\\id REV"), Some("REV".into()));
        assert_eq!(book_code("no marker"), None);
    }
}

// ---- Describing a USFM folder that came without a record (Module Maintainer Mode's uploads)

/// Where a description came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescribedFrom {
    /// The repository's catalogue had the Bible's id: its record, as a download would have.
    Catalogue,
    /// The `copr.htm` that eBible.org's tool (Haiola) writes into its zips.
    Copr,
    /// The books alone (a plain Paratext export): little more than the id and the books.
    Books,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub record: UsfmRecord,
    pub from: DescribedFrom,
}

/// One book file's identification: its code, the free text after it on `\id`, and its own names (`\h`, `\toc1`–`\toc3`,
/// `\mt…`), and how much of its text is written right to left.
struct BookFacts {
    code: String,
    stem: String,
    id_text: String,
    names: Vec<String>,
    letters_rtl: usize,
    letters_ltr: usize,
}

/// A letter of a script written right to left (Hebrew, Arabic, Syriac, Thaana, N'Ko, Samaritan, Mandaic, and their
/// presentation forms).
fn right_to_left(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

fn book_facts(path: &Path) -> Option<BookFacts> {
    let text = fs::read_to_string(path).ok()?;
    let code = book_code(&text)?;
    let mut id_text = String::new();
    let mut names = Vec::new();
    let (mut letters_rtl, mut letters_ltr) = (0, 0);
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let (marker, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match marker {
            "\\id" => id_text = rest.split_once(char::is_whitespace).map_or("", |(_, t)| t).trim().to_string(),
            "\\h" | "\\toc1" | "\\toc2" | "\\toc3" | "\\mt" | "\\mt1" | "\\mt2" | "\\mt3" if !rest.is_empty() => {
                names.push(rest.to_string())
            }
            "\\v" => {
                // the verse's words (its number and any markers left out roughly: only letters are counted)
                for c in rest.chars().filter(|c| c.is_alphabetic()) {
                    if right_to_left(c) {
                        letters_rtl += 1;
                    } else {
                        letters_ltr += 1;
                    }
                }
            }
            _ => {}
        }
    }
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    Some(BookFacts { code, stem, id_text, names, letters_rtl, letters_ltr })
}

/// The Bible's id from an upload's file name (`eng-kjv2006_usfm.zip`, eBible's naming), else from its books' file
/// names (`02-GENeng-kjv2006.usfm`: the part after the book's code, as most of them have it), else the folder's name.
fn id_of(file_name: Option<&str>, books: &[BookFacts], folder: &Path) -> String {
    if let Some(name) = file_name {
        let name = Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or(name);
        let stem = name.strip_suffix(".zip").or_else(|| name.strip_suffix(".ZIP")).unwrap_or(name);
        let stem = stem.strip_suffix("_usfm").or_else(|| stem.strip_suffix("_USFM")).unwrap_or(stem);
        if usable_id(stem) {
            return stem.to_string();
        }
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for b in books {
        let Some(at) = b.stem.find(b.code.as_str()) else { continue };
        let rest = &b.stem[at + b.code.len()..];
        if usable_id(rest) && rest.chars().any(|c| c.is_alphanumeric()) {
            match counts.iter_mut().find(|(id, _)| id == rest) {
                Some((_, n)) => *n += 1,
                None => counts.push((rest.to_string(), 1)),
            }
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    if let Some((id, _)) = counts.into_iter().next() {
        return id;
    }
    folder.file_name().map_or("usfm".into(), |n| n.to_string_lossy().trim_end_matches("_usfm").to_string())
}

/// What a `copr.htm` says.
#[derive(Debug, Default, PartialEq, Eq)]
struct Copr {
    title: String,
    description: String,
    copyright: String,
    language_code: String,
    language_name: String,
    language_name_in_english: String,
    redistributable: bool,
    date: String,
}

fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "copy" => Some('©'),
            e if e.starts_with("#x") || e.starts_with("#X") => {
                u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)
            }
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text with its tags removed, entities decoded and white space made single.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    decode_entities(&text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The inside of the first `<tag …>…</tag>` from `from`, and where it ends.
fn element<'a>(html: &'a str, tag: &str, from: usize) -> Option<(&'a str, usize)> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut at = from;
    loop {
        let start = at + lower[at..].find(&open)?;
        let after = start + open.len();
        // "<h1" but not "<h10", "<p" but not "<pre"
        if lower[after..].starts_with(['>', ' ', '\t', '\n', '\r', '/']) {
            let content = after + html[after..].find('>')? + 1;
            let end = content + lower[content..].find(&format!("</{tag}>"))?;
            return Some((&html[content..end], end));
        }
        at = after;
    }
}

/// A Haiola `copr.htm`: the title (the contents link at the top, else `<h1>`, else `<title>`), the description (the first `<h2>`), the copyright (the first
/// paragraph's first line), the language (the Ethnologue link's code and text: "العربية (Arabic)" is the language in its
/// own name and in English), the date (the first in the form 2026-11-15), and whether it may be passed on (public domain,
/// or a Creative Commons licence, as eBible's catalogue has "Redistributable").
fn read_copr(html: &str) -> Copr {
    let mut copr = Copr::default();
    let body_at = html.to_ascii_lowercase().find("<body").unwrap_or(0);
    // the link at the top of the page names the Bible as the catalogue does (Haiola writes the same in `<h1>`, but a
    // page written by hand may not: the World English Bible's `<h1>` is "The World English Bible")
    let lower_html = html.to_ascii_lowercase();
    copr.title = lower_html
        .find("class=\"toc\"")
        .and_then(|at| element(html, "a", at))
        .map(|(t, _)| plain(t))
        .unwrap_or_default();
    if copr.title.is_empty() {
        copr.title = element(html, "h1", body_at).map(|(t, _)| plain(t)).unwrap_or_default();
    }
    if copr.title.is_empty() {
        copr.title = element(html, "title", 0).map(|(t, _)| plain(t)).unwrap_or_default();
    }
    copr.description = element(html, "h2", body_at).map(|(t, _)| plain(t)).unwrap_or_default();
    if let Some((paragraph, _)) = element(html, "p", body_at) {
        let lower = paragraph.to_ascii_lowercase();
        let first_line = lower.find("<br").map_or(paragraph, |i| &paragraph[..i]);
        copr.copyright = plain(first_line);
    }
    let lower = html.to_ascii_lowercase();
    if let Some(at) = lower.find("ethnologue.org/language/") {
        let after = &html[at + "ethnologue.org/language/".len()..];
        copr.language_code = after.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        let link = lower[..at].rfind("<a").unwrap_or(at);
        if let Some((name, _)) = element(html, "a", link) {
            let name = plain(name);
            match (name.rfind('('), name.ends_with(')')) {
                (Some(open), true) => {
                    copr.language_name = name[..open].trim().to_string();
                    copr.language_name_in_english = name[open + 1..name.len() - 1].trim().to_string();
                }
                _ => {
                    copr.language_name = name.clone();
                    copr.language_name_in_english = name;
                }
            }
        }
    }
    copr.redistributable = lower.contains("public domain") || lower.contains("creativecommons.org/licenses/");
    let body = plain(&html[body_at..]);
    copr.date = body
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_digit()))
        .find(|w| {
            let b = w.as_bytes();
            b.len() == 10 && b[4] == b'-' && b[7] == b'-' && w.chars().filter(char::is_ascii_digit).count() == 8
        })
        .unwrap_or_default()
        .to_string();
    copr
}

/// The Old Testament's books, the New's, and the others (the deuterocanon and the rest Paratext numbers), by code.
fn testament_counts(codes: &[String]) -> (i64, i64, i64) {
    let place = |c: &String| BOOK_CODES.iter().position(|b| b == c).unwrap_or(usize::MAX);
    let old = codes.iter().filter(|c| place(c) < 39).count() as i64;
    let new = codes.iter().filter(|c| (39..66).contains(&place(c))).count() as i64;
    (old, new, codes.len() as i64 - old - new)
}

/// A record for an unpacked USFM Bible that came without one (an upload): `catalogue`'s record when it has the Bible's
/// id (from `file_name`, `eng-kjv2006_usfm.zip`, or the books' file names); else what its `copr.htm` says; else what its
/// books say (a title from their `\id` lines when they agree on one that is not a book's name, else the id; a language
/// code from the id when it starts as eBible's ids do, with three letters). The books' counts and the direction of the
/// text's script are the books' own, unless the catalogue's record is used. Refused when it holds no book of the Bible.
pub fn describe(folder: &Path, file_name: Option<&str>, catalogue: &[UsfmRecord]) -> Result<Description, UsfmError> {
    let mut books: Vec<BookFacts> = Vec::new();
    let mut copr_html = None;
    let mut entries: Vec<_> = fs::read_dir(folder)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name == "copr.htm" || name == "copr.html" {
            copr_html = fs::read(&path).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
        } else if (name.ends_with(".usfm") || name.ends_with(".sfm")) && path.is_file() {
            if let Some(facts) = book_facts(&path) {
                if !books.iter().any(|b| b.code == facts.code) {
                    books.push(facts);
                }
            }
        }
    }
    if books.is_empty() {
        return Err(UsfmError::NoBooks);
    }
    let id = id_of(file_name, &books, folder);
    if let Some(record) = catalogue.iter().find(|r| r.id == id) {
        return Ok(Description { record: record.clone(), from: DescribedFrom::Catalogue });
    }
    let codes: Vec<String> = books.iter().map(|b| b.code.clone()).collect();
    let (old, new, other) = testament_counts(&codes);
    let (rtl, ltr) = books.iter().fold((0, 0), |(r, l), b| (r + b.letters_rtl, l + b.letters_ltr));
    let mut record = UsfmRecord {
        id: id.clone(),
        language_code: String::new(),
        language_name: String::new(),
        language_name_in_english: String::new(),
        title: String::new(),
        short_title: String::new(),
        description: String::new(),
        copyright: String::new(),
        redistributable: false,
        update_date: String::new(),
        old_testament_books: old,
        new_testament_books: new,
        deuterocanon_books: other,
        right_to_left: rtl > ltr,
        chosen_versification: None,
        repository_id: None,
    };
    if let Some(copr) = copr_html.as_deref().map(read_copr).filter(|c| !c.title.is_empty()) {
        record.title = copr.title;
        record.description = copr.description;
        record.copyright = copr.copyright;
        record.language_code = copr.language_code;
        record.language_name = copr.language_name;
        record.language_name_in_english = copr.language_name_in_english;
        record.redistributable = copr.redistributable;
        record.update_date = copr.date;
        if record.language_code.is_empty() {
            record.language_code = language_of_id(&id);
        }
        return Ok(Description { record, from: DescribedFrom::Copr });
    }
    // the books: a title the `\id` lines agree on that is not the book's own name
    let titles: Vec<String> = books
        .iter()
        .filter(|b| BOOK_CODES[..66].contains(&b.code.as_str()))
        .map(|b| b.id_text.trim_start_matches(['-', '–', ':', ' ']).trim().to_string())
        .collect();
    let agreed = titles.first().filter(|t| !t.is_empty() && titles.iter().all(|o| o == *t));
    let named_book = |t: &str| books.iter().any(|b| b.names.iter().any(|n| n.eq_ignore_ascii_case(t)));
    record.title = agreed.filter(|t| !named_book(t)).cloned().unwrap_or_else(|| id.clone());
    record.language_code = language_of_id(&id);
    Ok(Description { record, from: DescribedFrom::Books })
}

/// The language code an eBible id starts with ("eng-kjv2006", "grcmt": "eng", "grc"); "" when it starts otherwise.
fn language_of_id(id: &str) -> String {
    let lead: String = id.chars().take_while(|c| c.is_ascii_lowercase()).collect();
    if lead.len() >= 3 {
        lead[..3].to_string()
    } else {
        String::new()
    }
}
