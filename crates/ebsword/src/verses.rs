// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modules keyed by verse: Bibles and commentaries, compressed (zText, zCom) or not (RawText, RawCom). Both kinds hold,
//! per testament, an index with one record per entry in the versification's order, and the text.
//!
//! Compressed: three files, named by the conf's `BlockType`: `ot.bzs` for BOOK, `ot.czs` for CHAPTER (also when no or
//! an unknown `BlockType` is given, as in SWORD), `ot.vzs` for VERSE.
//!
//! | File   | Record (little-endian)                                                                       |
//! |--------|----------------------------------------------------------------------------------------------|
//! | `.bzv` | per index entry, 10 bytes: block (u32), start in the decompressed block (u32), length (u16)  |
//! | `.bzs` | per block, 12 bytes: offset in `.bzz` (u32), compressed size (u32), decompressed size (u32)  |
//! | `.bzz` | the compressed blocks, one after another (`CompressType=ZIP`: a zlib stream each)            |
//!
//! Uncompressed: two files.
//!
//! | File     | Record (little-endian)                                         |
//! |----------|----------------------------------------------------------------|
//! | `ot.vss` | per index entry, 6 bytes: start in `ot` (u32), length (u16)    |
//! | `ot`     | the text                                                       |
//!
//! A chapter read takes its index records in one read. Compressed: it decompresses each block they name once (with
//! `BlockType=BOOK`, one block: the book) and keeps the block read last, so the next chapter of the same book costs no
//! decompression. Uncompressed: it reads the stretch of the text file the chapter's entries span, in one read.

use crate::blocks::{cipher_of, BlockCodec};
use crate::cipher::{decipher_entry, Sapphire};
use crate::conf::{Conf, FileStamps};
use crate::versification::{system, Book, System, Testament};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BLOCK_RECORD: usize = 12;
/// An uncompressed chapter whose entries span more than this is read entry by entry instead of in one stretch.
const MAX_STRETCH: u64 = 16 << 20;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// The conf asks for something this crate does not read (a driver, compression, encoding or versification).
    Unsupported(String),
    /// A locked module without its key: the conf has `CipherKey` with no value, for the user to fill in.
    Locked,
    /// A locked module whose key does not open it (a block does not decompress once deciphered).
    WrongKey,
    NoSuchChapter,
    /// The index or a block is not what it says it is.
    Corrupt(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Unsupported(s) => write!(f, "not supported: {s}"),
            Error::Locked => write!(f, "the module is locked and has no key"),
            Error::WrongKey => write!(f, "the key does not unlock the module"),
            Error::NoSuchChapter => write!(f, "no such chapter"),
            Error::Corrupt(s) => write!(f, "corrupt module: {s}"),
        }
    }
}

impl std::error::Error for Error {}

/// One entry of a chapter: its verse (0 for the chapter's introduction) and where its text is in `Chapter::text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub verse: u16,
    pub start: u32,
    pub len: u32,
    /// The entry is a link: its index record is the previous entry's, so it shares that text (a commentary's note on
    /// a range of verses, "Gen 1:1-2", is one note and links). SWORD's module iterator skips links.
    pub linked: bool,
}

/// A chapter as it crosses to the app: one UTF-8 buffer and three numbers per entry.
#[derive(Debug, Default)]
pub struct Chapter {
    pub text: String,
    pub entries: Vec<Entry>,
}

impl Chapter {
    pub fn verse(&self, verse: u16) -> Option<&str> {
        let e = self.entries.iter().find(|e| e.verse == verse)?;
        Some(&self.text[e.start as usize..(e.start + e.len) as usize])
    }
}

/// An index record: the block (0 when uncompressed), the start and the length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Record {
    block: u32,
    start: u32,
    len: u32,
}

/// What `entries` gives: the text of consecutive entries in one buffer, each entry's (start, length) in it, and whether
/// each is a link to the entry before it.
struct Entries {
    text: Vec<u8>,
    ranges: Vec<(u32, u32)>,
    linked: Vec<bool>,
}

struct BlockRecord {
    offset: u32,
    size: u32,
    full_size: u32,
}

enum Storage {
    Compressed { blocks: Vec<BlockRecord>, codec: Arc<BlockCodec> },
    Raw,
}

struct TestamentFiles {
    index: File,
    record_size: usize,
    index_entries: usize,
    data: File,
    storage: Storage,
}

impl TestamentFiles {
    /// A compressed testament's files, or None when the module has no such testament (a New Testament alone has no ot).
    fn compressed(
        dir: &Path,
        prefix: &str,
        block: char,
        codec: &Arc<BlockCodec>,
        stamps: &mut FileStamps,
    ) -> Result<Option<TestamentFiles>, Error> {
        let bzs = dir.join(format!("{prefix}.{block}zs"));
        if !bzs.exists() {
            return Ok(None);
        }
        for ext in ["zs", "zv", "zz"] {
            stamps.add(&dir.join(format!("{prefix}.{block}{ext}")));
        }
        let raw = std::fs::read(bzs)?;
        let (records, _) = raw.as_chunks::<BLOCK_RECORD>();
        let blocks = records
            .iter()
            .map(|r| BlockRecord { offset: u32le(&r[0..4]), size: u32le(&r[4..8]), full_size: u32le(&r[8..12]) })
            .collect();
        let index = File::open(dir.join(format!("{prefix}.{block}zv")))?;
        let data = File::open(dir.join(format!("{prefix}.{block}zz")))?;
        TestamentFiles::new(index, 10, data, Storage::Compressed { blocks, codec: Arc::clone(codec) }).map(Some)
    }

    fn raw(dir: &Path, prefix: &str, stamps: &mut FileStamps) -> Result<Option<TestamentFiles>, Error> {
        let vss = dir.join(format!("{prefix}.vss"));
        if !vss.exists() {
            return Ok(None);
        }
        stamps.add(&vss);
        stamps.add(&dir.join(prefix));
        TestamentFiles::new(File::open(vss)?, 6, File::open(dir.join(prefix))?, Storage::Raw).map(Some)
    }

    fn new(index: File, record_size: usize, data: File, storage: Storage) -> Result<TestamentFiles, Error> {
        let index_entries = index.metadata()?.len() as usize / record_size;
        Ok(TestamentFiles { index, record_size, index_entries, data, storage })
    }

    fn record(&self, r: &[u8]) -> Record {
        match self.record_size {
            10 => {
                Record { block: u32le(&r[0..4]), start: u32le(&r[4..8]), len: u16::from_le_bytes([r[8], r[9]]) as u32 }
            }
            _ => Record { block: 0, start: u32le(&r[0..4]), len: u16::from_le_bytes([r[4], r[5]]) as u32 },
        }
    }
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// What SWORD does to every entry before handing it over (`SWModule::prepText`, for every driver), here so the text is
/// byte for byte what SwordKit gives the app today. The entry ends at its first zero byte (SWORD's buffer is a C
/// string: a short read leaves zeros). Line breaks before the first text are dropped. After text, a lone line feed
/// becomes a space before the next text, and each further one in a row is kept; a carriage return becomes a line feed
/// (so a Windows line end is one line feed). Then spaces and line feeds at the end go (not tabs; the first byte stays).
pub(crate) fn prep_text(src: &[u8], out: &mut Vec<u8>) {
    let begin = out.len();
    let (mut space, mut cr, mut realdata, mut newlines) = (false, false, false, 0u32);
    for &b in src {
        match b {
            0 => break,
            b'\n' => {
                if !realdata {
                    continue;
                }
                space = !cr;
                cr = false;
                newlines += 1;
                if newlines > 1 {
                    out.push(b'\n');
                }
                continue;
            }
            b'\r' => {
                if !realdata {
                    continue;
                }
                out.push(b'\n');
                space = false;
                cr = true;
                continue;
            }
            _ => {}
        }
        realdata = true;
        newlines = 0;
        if space {
            space = false;
            if b != b' ' {
                out.push(b' ');
            }
        }
        out.push(b);
    }
    while out.len() > begin + 1 && matches!(out.last(), Some(b'\n' | b' ')) {
        out.pop();
    }
}

/// Windows-1252 to UTF-8, as SwordKit decodes a module that is not UTF-8 (and any entry of a UTF-8 module that is not
/// valid UTF-8): Latin-1 but for 0x80-0x9F, where Windows-1252 has curly quotes, dashes and the like; the five bytes it
/// leaves undefined stand for themselves. The table is ebmodules's, shared with the confs.
pub use ebmodules::text::windows1252_to_utf8;

/// Appends `bytes` to `out` as SwordKit decodes them: as they are when `unicode` and valid UTF-8, else as Windows-1252.
pub(crate) fn decode_into(bytes: &[u8], unicode: bool, out: &mut Vec<u8>) {
    if unicode && std::str::from_utf8(bytes).is_ok() {
        out.extend_from_slice(bytes);
    } else {
        windows1252_to_utf8(bytes, out);
    }
}

pub struct VerseModule {
    pub conf: Conf,
    pub system: &'static System,
    ot: Option<TestamentFiles>,
    nt: Option<TestamentFiles>,
    /// The conf says UTF-8. Otherwise (no encoding, or Latin-1) the text is decoded as Windows-1252, as SwordKit does.
    unicode: bool,
    /// An uncompressed module's cipher, applied entry by entry (a compressed module's is in its `BlockCodec`).
    raw_cipher: Option<Box<Sapphire>>,
    /// The block read last: testament, block number, its text.
    cached: Option<(Testament, u32, Arc<[u8]>)>,
    /// How many blocks have been decompressed (for the benchmark).
    pub decompressions: usize,
    stamps: FileStamps,
}

impl VerseModule {
    /// Whether the module's files are still the ones it opened (not installed again since).
    pub fn is_current(&self) -> bool {
        self.stamps.current()
    }

    /// Opens the module whose conf is `conf_path`; `root` is the folder holding `mods.d` and `modules` (the conf's
    /// `DataPath` is relative to it).
    pub fn open(root: &Path, conf_path: &Path) -> Result<VerseModule, Error> {
        VerseModule::open_conf(root, Conf::read(conf_path)?)
    }

    /// Opens a module from its conf, already read; `root` is the library folder its `DataPath` is relative to (SWORD's
    /// `PrefixPath`).
    pub fn open_conf(root: &Path, conf: Conf) -> Result<VerseModule, Error> {
        let unicode = match conf.get("Encoding") {
            None => false, // SWORD's default: Latin-1
            Some(e) if e.eq_ignore_ascii_case("Latin-1") => false,
            Some(e) if e.eq_ignore_ascii_case("UTF-8") => true,
            Some(e) => return Err(Error::Unsupported(format!("Encoding={e}"))),
        };
        let data_path = conf.data_path().ok_or_else(|| Error::Corrupt("no usable DataPath".into()))?;
        let dir: PathBuf = root.join(data_path);
        // A module may bring its own versification as v11n.xml beside its data (SWORD's SWMgr registers it under the
        // module's name, overriding the conf): this crate does not read those, so it leaves the module to SWORD.
        if dir.join("v11n.xml").exists() {
            return Err(Error::Unsupported("its own versification (v11n.xml)".into()));
        }
        let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
        let mut stamps = FileStamps::default();
        let mut raw_cipher = None;
        let (ot, nt) = match driver.as_str() {
            "ztext" | "zcom" => {
                let codec = Arc::new(BlockCodec::from_conf(&conf)?);
                let block = match conf.get("BlockType").map(str::to_ascii_uppercase).as_deref() {
                    Some("BOOK") => 'b',
                    Some("VERSE") => 'v',
                    _ => 'c',
                };
                (
                    TestamentFiles::compressed(&dir, "ot", block, &codec, &mut stamps)?,
                    TestamentFiles::compressed(&dir, "nt", block, &codec, &mut stamps)?,
                )
            }
            "rawtext" | "rawcom" => {
                raw_cipher = cipher_of(&conf)?;
                (TestamentFiles::raw(&dir, "ot", &mut stamps)?, TestamentFiles::raw(&dir, "nt", &mut stamps)?)
            }
            _ => return Err(Error::Unsupported(format!("ModDrv={}", conf.get("ModDrv").unwrap_or("")))),
        };
        let named = conf.get("Versification");
        let system = match system(named) {
            Some(s) => s,
            // A name SWORD does not register ("SynodalP", "AraSVD_sb"): SWORD reads the module as KJV, and osis2mod
            // built it as KJV for the same reason. Read it as KJV only when the index fits KJV exactly; else leave it.
            None => {
                let kjv = system(None).unwrap();
                let sizes = (ot.as_ref().map_or(0, |f| f.index_entries), nt.as_ref().map_or(0, |f| f.index_entries));
                if sizes != (kjv.index_entries(Testament::Old), kjv.index_entries(Testament::New)) {
                    return Err(Error::Unsupported(format!("Versification={}", named.unwrap_or(""))));
                }
                kjv
            }
        };
        Ok(VerseModule { conf, system, ot, nt, unicode, raw_cipher, cached: None, decompressions: 0, stamps })
    }

    /// Whether the conf says UTF-8 (the text is handed over as UTF-8 either way).
    pub fn is_unicode(&self) -> bool {
        self.unicode
    }

    fn files(&mut self, testament: Testament) -> Option<&mut TestamentFiles> {
        match testament {
            Testament::Old => self.ot.as_mut(),
            Testament::New => self.nt.as_mut(),
        }
    }

    /// The number of index entries of a testament (0 when the module lacks it).
    pub fn index_entries(&self, testament: Testament) -> usize {
        let files = match testament {
            Testament::Old => &self.ot,
            Testament::New => &self.nt,
        };
        files.as_ref().map_or(0, |f| f.index_entries)
    }

    /// Reads `count` index records from `first` in one read.
    fn records(&mut self, testament: Testament, first: usize, count: usize) -> Result<Vec<Record>, Error> {
        let empty = Record { block: 0, start: 0, len: 0 };
        let Some(files) = self.files(testament) else { return Ok(vec![empty; count]) };
        // An index may stop before the versification's last entry (FreLXXTheo's ends 90 short): SWORD reads the entries
        // past its end as empty, and so does this (the records stay zero: no text). One longer than the versification
        // (DTN's) has entries no reference reaches.
        let size = files.record_size;
        let mut raw = vec![0u8; count * size];
        let available = files.index_entries.saturating_sub(first).min(count);
        if available > 0 {
            files.index.seek(SeekFrom::Start((first * size) as u64))?;
            files.index.read_exact(&mut raw[..available * size])?;
        }
        Ok(raw.chunks_exact(size).map(|r| files.record(r)).collect())
    }

    /// A block's text, from the cache or decompressed now.
    fn block(&mut self, testament: Testament, number: u32) -> Result<Arc<[u8]>, Error> {
        if let Some((t, n, data)) = &self.cached {
            if *t == testament && *n == number {
                return Ok(Arc::clone(data));
            }
        }
        let files = self.files(testament).ok_or_else(|| Error::Corrupt("no such testament".into()))?;
        let Storage::Compressed { blocks, codec } = &files.storage else {
            return Err(Error::Corrupt("not compressed".into()));
        };
        let record = blocks.get(number as usize).ok_or_else(|| Error::Corrupt(format!("no block {number}")))?;
        let (offset, size, full_size) = (record.offset, record.size, record.full_size);
        let mut compressed = vec![0u8; size as usize];
        files.data.seek(SeekFrom::Start(offset as u64))?;
        files.data.read_exact(&mut compressed)?;
        let text = codec.read(compressed, full_size as usize)?;
        self.decompressions += 1;
        let data: Arc<[u8]> = text.into();
        self.cached = Some((testament, number, Arc::clone(&data)));
        Ok(data)
    }

    /// Bytes `start..start + len` of an uncompressed testament's text file. Past the file's end they are zero, as in
    /// SWORD (MAK's last New Testament entry runs past it), which ends the entry there.
    fn raw_bytes(&mut self, testament: Testament, start: u64, len: u64) -> Result<Vec<u8>, Error> {
        let files = self.files(testament).ok_or_else(|| Error::Corrupt("no such testament".into()))?;
        let mut bytes = Vec::with_capacity(len as usize);
        files.data.seek(SeekFrom::Start(start))?;
        (&mut files.data).take(len).read_to_end(&mut bytes)?;
        bytes.resize(len as usize, 0);
        Ok(bytes)
    }

    /// The text of `count` consecutive index entries from `first`.
    fn entries(&mut self, testament: Testament, first: usize, count: usize) -> Result<Entries, Error> {
        // the record before the first, to tell whether the first is a link
        let before = if first > 0 { self.records(testament, first - 1, 1)?.pop() } else { None };
        let records = self.records(testament, first, count)?;
        let mut linked = Vec::with_capacity(count);
        let mut previous = before;
        for record in &records {
            linked.push(record.len > 0 && previous == Some(*record));
            previous = Some(*record);
        }
        let compressed = matches!(self.files(testament).map(|f| &f.storage), Some(Storage::Compressed { .. }));

        // uncompressed: the stretch of the text file the entries span, read once
        let mut stretch: Option<(u64, Vec<u8>)> = None;
        if !compressed {
            let spans = records.iter().filter(|r| r.len > 0).map(|r| (r.start as u64, r.start as u64 + r.len as u64));
            if let Some((lo, hi)) = spans.fold(None, |acc: Option<(u64, u64)>, (s, e)| {
                Some(acc.map_or((s, e), |(lo, hi)| (lo.min(s), hi.max(e))))
            }) {
                if hi - lo <= MAX_STRETCH {
                    stretch = Some((lo, self.raw_bytes(testament, lo, hi - lo)?));
                }
            }
        }

        let mut text = Vec::new();
        let mut ranges = Vec::with_capacity(count);
        for record in records {
            let at = text.len() as u32;
            if record.len > 0 {
                let (s, e) = (record.start as usize, record.start as usize + record.len as usize);
                let block: Arc<[u8]>;
                let owned: Vec<u8>;
                let slice: &[u8] = if compressed {
                    block = self.block(testament, record.block)?;
                    block
                        .get(s..e)
                        .ok_or_else(|| Error::Corrupt(format!("entry {s}..{e} past block {}", record.block)))?
                } else if let Some((lo, bytes)) = &stretch {
                    &bytes[s - *lo as usize..e - *lo as usize]
                } else {
                    owned = self.raw_bytes(testament, s as u64, record.len as u64)?;
                    &owned
                };
                // UTF-8 as it is when valid; else decoded as Windows-1252 (SwordKit's `decode`)
                let begin = text.len();
                match &self.raw_cipher {
                    Some(cipher) if !compressed => prep_text(&decipher_entry(cipher, slice), &mut text),
                    _ => prep_text(slice, &mut text),
                }
                if !self.unicode || std::str::from_utf8(&text[begin..]).is_err() {
                    let prepared = text.split_off(begin);
                    windows1252_to_utf8(&prepared, &mut text);
                }
            }
            ranges.push((at, text.len() as u32 - at));
        }
        Ok(Entries { text, ranges, linked })
    }

    /// A chapter of a book (by OSIS id, "Ps"): its introduction as verse 0, then its verses.
    pub fn chapter(&mut self, book: &str, chapter: usize) -> Result<Chapter, Error> {
        let (_, b) = self.system.book(book).ok_or(Error::NoSuchChapter)?;
        self.chapter_of(b, chapter)
    }

    pub fn chapter_of(&mut self, book: &'static Book, chapter: usize) -> Result<Chapter, Error> {
        let first = book.entry_of(chapter, 0).ok_or(Error::NoSuchChapter)?;
        let count = book.verse_counts[chapter - 1] as usize + 1;
        let Entries { text, ranges, linked } = self.entries(book.testament, first, count)?;
        let text =
            String::from_utf8(text).map_err(|_| Error::Corrupt(format!("{} {chapter} is not UTF-8", book.osis)))?;
        let entries = ranges
            .into_iter()
            .zip(linked)
            .enumerate()
            .map(|(v, ((start, len), linked))| Entry { verse: v as u16, start, len, linked })
            .collect();
        Ok(Chapter { text, entries })
    }

    /// One index entry by position (headings and introductions included), as UTF-8, and whether it is a link to the
    /// entry before it; for the parity check.
    pub fn raw_entry(&mut self, testament: Testament, index: usize) -> Result<(Vec<u8>, bool), Error> {
        let Entries { text, linked, .. } = self.entries(testament, index, 1)?;
        Ok((text, linked[0]))
    }
}
