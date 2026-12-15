// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! How a USFM Bible's files are kept on the device. A Bible arrives as plain book files (`.usfm`, `.sfm`); eBiblia
//! keeps each gzipped (`02-GEN….usfm.gz`, about a sixth of the size), with a summary (`ebiblia-books.txt`) of what
//! opening the Bible would otherwise read every book for: each book's file, size, code, names, chapters and last verses,
//! and the Bible's features. A Bible opens from its summary while the summary names exactly the book files there (by
//! name and size); otherwise its books are read, plain or gzipped, as before. `compact` makes a folder so.

use crate::usfm::{BookFile, Features};
use ebversification::UsfmBook;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The summary's name in a Bible's folder.
pub const SUMMARY: &str = "ebiblia-books.txt";
/// The summary's first line, with its format; a summary in another format is not read (and is written again).
const SUMMARY_HEADER: &str = "ebiblia-books 2";

/// Whether a file name is a book file's: `.usfm` or `.sfm`, plain or gzipped (any case).
pub(crate) fn is_book_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let plain = lower.strip_suffix(".gz").unwrap_or(&lower);
    plain.ends_with(".usfm") || plain.ends_with(".sfm")
}

fn is_gzipped(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gz"))
}

/// The same book's other file: `x.usfm.gz` for `x.usfm`, and back.
fn counterpart(path: &Path) -> PathBuf {
    if is_gzipped(path) {
        path.with_extension("")
    } else {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".gz");
        path.with_file_name(name)
    }
}

/// Text as Foundation reads UTF-8: None when it is not UTF-8; a byte-order mark at its start dropped.
pub(crate) fn utf8(bytes: &[u8]) -> Option<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8(bytes.to_vec()).ok()
}

fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let raw = fs::read(path)?;
    if !is_gzipped(path) {
        return Ok(raw);
    }
    let mut out = Vec::with_capacity(raw.len() * 6);
    flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out)?;
    Ok(out)
}

/// A book file's text, plain or gzipped; when the file has gone (compacted, or put back plain, meanwhile), its other
/// form's. None when neither reads as UTF-8.
pub(crate) fn read_book(path: &Path) -> Option<String> {
    let bytes = match read_bytes(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => read_bytes(&counterpart(path)).ok()?,
        Err(_) => return None,
    };
    utf8(&bytes)
}

/// The book files directly in `folder`, with their sizes, in name order.
pub(crate) fn book_files(folder: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut files: Vec<(PathBuf, u64)> = fs::read_dir(folder)?
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name();
            let meta = e.metadata().ok()?;
            (meta.is_file() && is_book_file(&name.to_string_lossy())).then(|| (e.path(), meta.len()))
        })
        .collect();
    files.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
    Ok(files)
}

/// A field as the summary writes it: tabs and line ends made spaces; None as an empty field.
fn field(value: &Option<String>) -> String {
    value.as_deref().unwrap_or("").replace(['\t', '\n', '\r'], " ")
}

fn flags(features: &Features) -> String {
    [
        features.headings,
        features.footnotes,
        features.cross_references,
        features.red_letter,
        features.strongs,
        features.morphology,
    ]
    .iter()
    .map(|&f| if f { "1" } else { "0" })
    .collect::<Vec<_>>()
    .join(" ")
}

/// The summary of `books` (in the Bible's order) and its features, for the book files there now (`files`, every one,
/// books or not, so a file added or changed shows).
fn summary_text(books: &[BookFile], features: &Features, files: &[(PathBuf, u64)]) -> String {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut out = format!("{SUMMARY_HEADER}\nfeatures {}\n", flags(features));
    for (path, size) in files {
        out.push_str(&format!("file\t{}\t{size}\n", name(path)));
    }
    for b in books {
        let chapters: Vec<String> = b.chapters.iter().map(|c| format!("{c}:{}", b.last_verse(*c))).collect();
        out.push_str(&format!(
            "book\t{}\t{}\t{}\t{}\t{}\t{}\n",
            name(&b.path),
            b.book.code,
            field(&b.short_name),
            field(&b.long_name),
            field(&b.abbreviation),
            chapters.join(",")
        ));
    }
    out
}

/// The books and features a folder's summary gives, when it is there, in this format, and names exactly the book files
/// there now (`files`).
pub(crate) fn read_summary(folder: &Path, files: &[(PathBuf, u64)]) -> Option<(Vec<BookFile>, Features)> {
    let text = fs::read_to_string(folder.join(SUMMARY)).ok()?;
    let mut lines = text.lines();
    if lines.next()? != SUMMARY_HEADER {
        return None;
    }
    let mut features = Features::default();
    let mut listed: Vec<(String, u64)> = Vec::new();
    let mut books = Vec::new();
    for line in lines {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.as_slice() {
            [flags] if flags.starts_with("features ") => {
                let f: Vec<bool> = flags["features ".len()..].split(' ').map(|f| f == "1").collect();
                let [headings, footnotes, cross_references, red_letter, strongs, morphology] = f[..] else {
                    return None;
                };
                features = Features { headings, footnotes, cross_references, red_letter, strongs, morphology };
            }
            ["file", name, size] => listed.push((name.to_string(), size.parse().ok()?)),
            ["book", name, code, short, long, abbreviation, chapters] => {
                let known = UsfmBook::by_code(code)?;
                let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
                let mut numbers = Vec::new();
                let mut last_verses = HashMap::new();
                for pair in chapters.split(',').filter(|p| !p.is_empty()) {
                    let (chapter, last) = pair.split_once(':')?;
                    let chapter: u32 = chapter.parse().ok()?;
                    let last: u32 = last.parse().ok()?;
                    numbers.push(chapter);
                    // A chapter with no verses has no entry, as when the book is read.
                    if last > 0 {
                        last_verses.insert(chapter, last);
                    }
                }
                books.push(BookFile {
                    book: known,
                    path: folder.join(name),
                    chapters: numbers,
                    last_verses,
                    short_name: some(short),
                    long_name: some(long),
                    abbreviation: some(abbreviation),
                });
            }
            _ => return None,
        }
    }
    let there: Vec<(String, u64)> = files
        .iter()
        .map(|(p, size)| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), *size))
        .collect();
    crate::usfm::in_order(&mut books);
    (there == listed && !books.is_empty()).then_some((books, features))
}

/// A name for a file being written, unique to this write, beside where it will go.
fn part_name(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    path.with_file_name(name)
}

/// `bytes` written to `path` whole or not at all: written beside it, then renamed over it.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = part_name(path);
    let written = fs::write(&part, bytes).and_then(|_| fs::rename(&part, path));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Each plain book file in `folder` gzipped in its place (the gzipped file written whole first, then the plain one
/// removed, so a book is always there in one form or both); files left by an interrupted write removed. True when a
/// file was gzipped.
pub(crate) fn gzip_books(folder: &Path) -> io::Result<bool> {
    let mut changed = false;
    for entry in fs::read_dir(folder)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".part") && is_book_file(name.split(".gz.").next().unwrap_or("")) {
            let _ = fs::remove_file(entry.path());
        }
    }
    for (path, _) in book_files(folder)? {
        if is_gzipped(&path) {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue, // compacted meanwhile
            Err(e) => return Err(e),
        };
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
        encoder.write_all(&bytes)?;
        write_whole(&counterpart(&path), &encoder.finish()?)?;
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        changed = true;
    }
    Ok(changed)
}

/// The summary written for `books` and `features`, over the book files there now.
pub(crate) fn write_summary(folder: &Path, books: &[BookFile], features: &Features) -> io::Result<()> {
    let files = book_files(folder)?;
    write_whole(&folder.join(SUMMARY), summary_text(books, features, &files).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_file_names() {
        for name in ["02-GEN.usfm", "02-GEN.SFM", "02-GEN.usfm.gz", "x.sfm.GZ"] {
            assert!(is_book_file(name), "{name}");
        }
        for name in ["copr.htm", "ebiblia-books.txt", "x.gz", "x.usfm.gz.1-0.part"] {
            assert!(!is_book_file(name), "{name}");
        }
        assert_eq!(counterpart(Path::new("a/02-GEN.usfm")), Path::new("a/02-GEN.usfm.gz"));
        assert_eq!(counterpart(Path::new("a/02-GEN.usfm.gz")), Path::new("a/02-GEN.usfm"));
    }
}
