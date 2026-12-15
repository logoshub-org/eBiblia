// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Modules keyed by a word or number: dictionaries, lexicons and devotionals (RawLD, RawLD4, zLD). The index lists the
//! entries in key order; each index record points into a data file where the entry starts with its key and a line feed.
//!
//! | Driver | `.idx` record (little-endian)            | `.dat` entry                                          |
//! |--------|------------------------------------------|-------------------------------------------------------|
//! | RawLD  | 6 bytes: start in `.dat` (u32), size (u16) | key, line feed, text                                |
//! | RawLD4 | 8 bytes: start (u32), size (u32)           | key, line feed, text                                |
//! | zLD    | 8 bytes: start (u32), size (u32)           | key, line feed, block (u32) and entry (u32)         |
//!
//! zLD keeps the text in compressed blocks: `.zdx` has 8 bytes a block (start in `.zdt`, size), `.zdt` the blocks; a
//! block once decompressed starts with its entry count (u32) and an (offset, size) pair (u32, u32) per entry, the text
//! of each ending at a zero byte. An entry whose text starts with "@LINK " is a link: the rest of its first line is the
//! key of the entry whose text it shares.
//!
//! Finding a key follows SWORD exactly (`RawStr::findOffset`, `zStr::findKeyIndex`, `SWLD::strongsPad`), because the
//! app's lookups and lists (SwordKit's `swx_read_entry`, `swx_dictionary_keys`) are defined by what SWORD does: keys are
//! compared after SWORD's upper-casing (unless `CaseSensitiveKeys=true`); a number is padded to Strong's width first
//! ("3056" to "03056", "G3056" stays four digits after the letter; unless `StrongsPadding=false`); a key not found
//! lands on a neighbouring entry, which SwordKit then rejects.

use crate::blocks::{cipher_of, BlockCodec};
use crate::cipher::Sapphire;
use crate::conf::{Conf, FileStamps};
use crate::upper::TO_UPPER;
use crate::verses::{decode_into, prep_text, Error};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An entry's key as SWORD names it and its text, as bytes (not yet decoded).
type KeyAndText = (Vec<u8>, Vec<u8>);

/// How many links an entry may go through before it is taken as empty (SWORD has no limit: a loop would hang it).
const MAX_LINKS: usize = 16;

enum Store {
    /// RawLD (6-byte records) and RawLD4 (8): the text is in `.dat`.
    Raw { record_size: usize },
    /// zLD: `.dat` holds keys and block references; the text is in compressed blocks.
    Compressed { zdx: Vec<u8>, zdt: File, codec: BlockCodec, cached: Option<(u32, Arc<[u8]>)> },
}

pub struct LexModule {
    pub conf: Conf,
    store: Store,
    idx: Vec<u8>,
    dat: File,
    unicode: bool,
    case_sensitive: bool,
    /// A RawLD or RawLD4 module's cipher, applied to each entry's text (a zLD module's is in its `BlockCodec`).
    raw_cipher: Option<Box<Sapphire>>,
    strongs_padding: bool,
    /// Where the last search ended: SWORD's next search probes there first (`lastoff`). With duplicate keys this
    /// decides which of them is found, so walking steps past them as SWORD does.
    lastoff: Option<i64>,
    stamps: FileStamps,
}

/// An entry found by key: the key as SWORD names it (upper-cased unless the module's keys are case sensitive) and its
/// text, both UTF-8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexEntry {
    pub key: String,
    pub text: String,
}

impl LexModule {
    /// Opens the module whose conf is `conf_path`; `root` holds `mods.d` and `modules`. The conf's `DataPath` names the
    /// files without their extension ("./modules/lexdict/rawld4/strongsrealgreek/strongsrealgreek").
    pub fn open(root: &Path, conf_path: &Path) -> Result<LexModule, Error> {
        LexModule::open_conf(root, Conf::read(conf_path)?)
    }

    /// Opens a module from its conf, already read; `root` is the library folder its `DataPath` is relative to (SWORD's
    /// `PrefixPath`).
    pub fn open_conf(root: &Path, conf: Conf) -> Result<LexModule, Error> {
        let unicode = match conf.get("Encoding") {
            None => false,
            Some(e) if e.eq_ignore_ascii_case("Latin-1") => false,
            Some(e) if e.eq_ignore_ascii_case("UTF-8") => true,
            Some(e) => return Err(Error::Unsupported(format!("Encoding={e}"))),
        };
        let data_path = conf.data_path().ok_or_else(|| Error::Corrupt("no usable DataPath".into()))?;
        let base: PathBuf = root.join(data_path);
        let file = |ext: &str| -> PathBuf {
            let mut p = base.clone().into_os_string();
            p.push(ext);
            PathBuf::from(p)
        };
        let driver = conf.get("ModDrv").unwrap_or("").to_ascii_lowercase();
        let store = match driver.as_str() {
            "rawld" => Store::Raw { record_size: 6 },
            "rawld4" => Store::Raw { record_size: 8 },
            "zld" => {
                let codec = BlockCodec::from_conf(&conf)?;
                Store::Compressed {
                    zdx: std::fs::read(file(".zdx"))?,
                    zdt: File::open(file(".zdt"))?,
                    codec,
                    cached: None,
                }
            }
            _ => return Err(Error::Unsupported(format!("ModDrv={}", conf.get("ModDrv").unwrap_or("")))),
        };
        let mut stamps = FileStamps::default();
        for ext in [".idx", ".dat"] {
            stamps.add(&file(ext));
        }
        if matches!(store, Store::Compressed { .. }) {
            stamps.add(&file(".zdx"));
            stamps.add(&file(".zdt"));
        }
        let idx = std::fs::read(file(".idx"))?;
        let dat = File::open(file(".dat"))?;
        let case_sensitive = conf.get("CaseSensitiveKeys") == Some("true");
        let strongs_padding = conf.get("StrongsPadding").is_none_or(|v| v == "true");
        let raw_cipher = if matches!(store, Store::Raw { .. }) { cipher_of(&conf)? } else { None };
        Ok(LexModule {
            conf,
            store,
            idx,
            dat,
            unicode,
            case_sensitive,
            strongs_padding,
            raw_cipher,
            lastoff: None,
            stamps,
        })
    }

    /// Whether the module's files are still the ones it opened (not installed again since).
    pub fn is_current(&self) -> bool {
        self.stamps.current()
    }

    fn record_size(&self) -> usize {
        match self.store {
            Store::Raw { record_size } => record_size,
            Store::Compressed { .. } => 8,
        }
    }

    /// How many index entries the module has.
    pub fn len(&self) -> usize {
        self.idx.len() / self.record_size()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_unicode(&self) -> bool {
        self.unicode
    }

    /// The index record at `i`: start and size in `.dat`; None past the end.
    fn record(&self, i: usize) -> Option<(u32, u32)> {
        let rs = self.record_size();
        let r = self.idx.get(i * rs..(i + 1) * rs)?;
        let start = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        let size = if rs == 6 {
            u16::from_le_bytes([r[4], r[5]]) as u32
        } else {
            u32::from_le_bytes([r[4], r[5], r[6], r[7]])
        };
        Some((start, size))
    }

    fn read_dat(&mut self, start: u64, len: usize) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::with_capacity(len);
        self.dat.seek(SeekFrom::Start(start))?;
        (&mut self.dat).take(len as u64).read_to_end(&mut bytes)?;
        bytes.resize(len, 0);
        Ok(bytes)
    }

    /// The key an entry starts with: to a backslash, line feed, carriage return or zero byte (the end of the file reads
    /// as zeros), upper-cased as SWORD compares it.
    fn key_at_offset(&mut self, start: u32) -> Result<Vec<u8>, Error> {
        let mut key = Vec::new();
        let mut at = start as u64;
        loop {
            let chunk = self.read_dat(at, 256)?;
            match chunk.iter().position(|&b| matches!(b, b'\\' | b'\n' | b'\r' | 0)) {
                Some(end) => {
                    key.extend_from_slice(&chunk[..end]);
                    break;
                }
                None => {
                    key.extend_from_slice(&chunk);
                    at += 256;
                }
            }
        }
        Ok(if self.case_sensitive { key } else { sword_upper(&key) })
    }

    /// The key of index entry `i` as SWORD compares and names it (empty past the end).
    fn key_at(&mut self, i: usize) -> Result<Vec<u8>, Error> {
        match self.record(i) {
            Some((start, _)) => self.key_at_offset(start),
            None => Ok(Vec::new()),
        }
    }

    /// SWORD's search (`RawStr::findOffset` / `zStr::findKeyIndex`): the index of `key` (already padded), or a
    /// neighbour; then `away` distinct non-empty entries on. The status is 0, or -1 when SWORD reports an error.
    fn find(&mut self, key: &[u8], mut away: i64) -> Result<(i8, usize), Error> {
        let n = self.len() as i64;
        if n == 0 {
            return Ok((-1, 0));
        }
        let maxoff = n - 1;
        let mut retval: i8 = 0;
        let mut tryoff: i64 = 0;
        let mut away_from_substr_check = false;
        if !key.is_empty() {
            let key = if self.case_sensitive { key.to_vec() } else { sword_upper(key) };
            let keylen = key.len();
            let (mut headoff, mut tailoff) = (0i64, maxoff);
            let mut substr = false;
            let mut quitflag = 0;
            let maxbuf = self.key_at(maxoff as usize)?;
            while headoff < tailoff {
                tryoff = match self.lastoff.take() {
                    Some(last) => last,
                    None => headoff + (tailoff - headoff) / 2,
                };
                let trybuf = self.key_at(tryoff as usize)?;
                if trybuf.is_empty() && tryoff != 0 {
                    // an extra empty entry at the end of the index (not the first)
                    tryoff += if tryoff * 2 > maxoff { -1 } else { 1 };
                    retval = -1;
                    break;
                }
                let diff = key.as_slice().cmp(trybuf.as_slice());
                if diff == std::cmp::Ordering::Equal {
                    break;
                }
                if trybuf.starts_with(&key) {
                    substr = true;
                }
                if diff == std::cmp::Ordering::Less {
                    tailoff = if tryoff == headoff { headoff } else { tryoff };
                } else {
                    headoff = tryoff;
                }
                if tailoff == headoff + 1 {
                    if quitflag > 0 {
                        headoff = tailoff;
                    }
                    quitflag += 1;
                }
            }
            if headoff >= tailoff {
                tryoff = headoff;
                let max_prefix = &maxbuf[..keylen.min(maxbuf.len())];
                // strncmp(key, maxbuf, keylen) < 0
                if !substr && (tryoff != maxoff || key.as_slice() < max_prefix) {
                    away_from_substr_check = true;
                    away -= 1; // prefer the previous entry over the next
                }
            }
        }
        let (mut start, mut size) = match self.record(tryoff as usize) {
            Some(r) => r,
            None => {
                retval = -1;
                (0, 0)
            }
        };
        while away != 0 {
            let (laststart, lastsize, lasttry) = (start, size, tryoff);
            tryoff += if away > 0 { 1 } else { -1 };
            if tryoff + away < -1 || tryoff + away > maxoff + 1 || tryoff < 0 {
                if !away_from_substr_check {
                    retval = -1;
                }
                tryoff = lasttry;
                break;
            }
            // a record past the end leaves SWORD's values as they were
            if let Some(r) = self.record(tryoff as usize) {
                (start, size) = r;
            }
            if (laststart != start || lastsize != size) && size != 0 {
                away += if away < 0 { 1 } else { -1 };
            }
        }
        self.lastoff = Some(tryoff);
        Ok((retval, tryoff as usize))
    }

    /// The entry SWORD reads for a key it is given (`getEntry`): padded, searched, read with its links resolved.
    /// None when SWORD reports an error. The key returned is the one SWORD names (the entry it landed on).
    fn lookup(&mut self, key: &[u8]) -> Result<Option<KeyAndText>, Error> {
        let padded = if self.strongs_padding { strongs_pad(key) } else { key.to_vec() };
        let (status, i) = self.find(&padded, 0)?;
        if status != 0 {
            return Ok(None);
        }
        Ok(Some(self.read_entry(i)?))
    }

    /// Index entry `i` as SWORD reads it (`readText` / `getText`): the key it names and the text, links resolved, the
    /// text prepared as SWORD prepares it (neither yet decoded). The key is cut to the size of the entry finally read
    /// (RawLD: its size; zLD: its size less one), as SWORD cuts it: Daily's first entry, a header of size 0, is named "".
    fn read_entry(&mut self, i: usize) -> Result<(Vec<u8>, Vec<u8>), Error> {
        let mut key = self.key_at(i)?;
        let (final_size, text) = self.text_at(i)?;
        let limit = match self.store {
            Store::Raw { .. } => Some(final_size as usize),
            Store::Compressed { .. } => final_size.checked_sub(1).map(|n| n as usize),
        };
        if let Some(limit) = limit {
            key.truncate(limit);
        }
        Ok((key, text))
    }

    /// The text of index entry `i`, links resolved, and the size of the record finally read.
    fn text_at(&mut self, mut i: usize) -> Result<(u32, Vec<u8>), Error> {
        let mut last_size = 0;
        for _ in 0..MAX_LINKS {
            let Some((start, size)) = self.record(i) else { return Ok((last_size, Vec::new())) };
            last_size = size;
            let mut buf = self.read_dat(start as u64, size as usize)?;
            if let Some(z) = buf.iter().position(|&b| b == 0) {
                if matches!(self.store, Store::Raw { .. }) {
                    buf.truncate(z); // a C string (zLD's block numbers may hold zeros: cut later)
                }
            }
            // skip the key and its line feed (to the first zero byte or line feed)
            let after = buf.iter().position(|&b| b == b'\n' || b == 0).map_or(buf.len(), |p| {
                if buf[p] == b'\n' {
                    p + 1
                } else {
                    p
                }
            });
            let rest = &buf[after..];
            if rest.starts_with(b"@LINK") {
                let line_end = rest.iter().position(|&b| b == b'\n' || b == 0).unwrap_or(rest.len());
                let target = rest.get(6..line_end).unwrap_or(&[]).to_vec();
                let (_, j) = self.find(&target, 0)?;
                i = j;
                continue;
            }
            let raw: Vec<u8> = match &mut self.store {
                // the text, already stopped at its first zero byte, deciphered when more than 2 bytes (see `cipher`)
                Store::Raw { .. } => {
                    let mut text = rest.to_vec();
                    if let Some(cipher) = self.raw_cipher.as_ref().filter(|_| text.len() > 2) {
                        cipher.decipher(&mut text);
                    }
                    text
                }
                Store::Compressed { .. } => {
                    if rest.len() < 8 {
                        return Ok((size, Vec::new()));
                    }
                    let block = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
                    let entry = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]);
                    self.block_entry(block, entry)?
                }
            };
            let mut out = Vec::with_capacity(raw.len());
            prep_text(&raw, &mut out);
            return Ok((size, out));
        }
        Ok((last_size, Vec::new()))
    }

    /// Entry `entry` of compressed block `block` (zLD), to its zero byte.
    fn block_entry(&mut self, block: u32, entry: u32) -> Result<Vec<u8>, Error> {
        let Store::Compressed { zdx, zdt, codec, cached } = &mut self.store else { return Ok(Vec::new()) };
        let data = match cached {
            Some((b, d)) if *b == block => Arc::clone(d),
            _ => {
                let at = block as usize * 8;
                let Some(r) = zdx.get(at..at + 8) else { return Ok(Vec::new()) };
                let start = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
                let size = u32::from_le_bytes([r[4], r[5], r[6], r[7]]);
                let mut compressed = vec![0u8; size as usize];
                zdt.seek(SeekFrom::Start(start as u64))?;
                zdt.read_exact(&mut compressed)?;
                let d: Arc<[u8]> = codec.read(compressed, 0)?.into();
                *cached = Some((block, Arc::clone(&d)));
                d
            }
        };
        let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let count = u32_at(0).unwrap_or(0);
        if entry >= count {
            return Ok(Vec::new());
        }
        let meta = 4 + entry as usize * 8;
        let offset = u32_at(meta).unwrap_or(0) as usize;
        if offset == 0 || offset >= data.len() {
            return Ok(Vec::new());
        }
        let tail = &data[offset..];
        Ok(tail[..tail.iter().position(|&b| b == 0).unwrap_or(tail.len())].to_vec())
    }

    fn decode(&self, bytes: &[u8], unicode: bool) -> String {
        let mut out = Vec::with_capacity(bytes.len());
        decode_into(bytes, unicode, &mut out);
        String::from_utf8(out).expect("decoded")
    }

    /// The entry for `key` as SwordKit's `swx_read_entry` finds it: the key as given, and for a number its forms without
    /// and with zeros ("3588", "03588"), each looked up as SWORD does; the first whose found key equals the one asked
    /// for, compared case-blind and, for numbers, without leading zeros. None when there is none.
    pub fn entry(&mut self, key: &str) -> Result<Option<LexEntry>, Error> {
        let wanted = normalised_key(key);
        if key.is_empty() {
            return Ok(None);
        }
        let mut candidates = vec![key.to_string()];
        if !wanted.is_empty() && wanted.bytes().all(|b| b.is_ascii_digit()) {
            candidates.push(wanted.clone());
            for width in 4..=5 {
                if wanted.len() < width {
                    candidates.push("0".repeat(width - wanted.len()) + &wanted);
                }
            }
        }
        for candidate in candidates {
            let Some((found, text)) = self.lookup(candidate.as_bytes())? else { continue };
            let found = self.decode(&found, true);
            if normalised_key(&found) != wanted {
                continue; // the search landed on a neighbouring entry
            }
            let text = self.decode(&text, self.unicode);
            return Ok(Some(LexEntry { key: found, text }));
        }
        Ok(None)
    }

    /// Every entry as `mod2imp` walks the module: from the top a step at a time, each step searching for the current
    /// key and moving to the next entry with a different, non-empty record; at each, the key SWORD names and the text
    /// it reads for that key. The calls are SWORD's, in its order, since each search starts where the last one ended.
    pub fn walk(&mut self) -> Result<Vec<LexEntry>, Error> {
        let mut out = Vec::new();
        // `*module = TOP`: an empty key finds the first entry, which is read and names the key
        let (mut status, i) = self.find(b"", 0)?;
        let mut key = if status == 0 { self.read_entry(i)?.0 } else { Vec::new() };
        let mut steps = 0;
        while status == 0 && steps <= self.len() {
            steps += 1;
            // `getRawEntry`: the named key looked up again
            let text = self.lookup(&key)?.map(|(_, t)| t).unwrap_or_default();
            out.push(LexEntry { key: self.decode(&key, true), text: self.decode(&text, self.unicode) });
            (status, key) = self.step(&key)?;
        }
        Ok(out)
    }

    /// The keys as SwordKit's `swx_dictionary_keys` lists them: the same walk without reading each entry again.
    pub fn keys(&mut self) -> Result<Vec<String>, Error> {
        let mut out = Vec::new();
        let (mut status, i) = self.find(b"", 0)?;
        let mut key = if status == 0 { self.read_entry(i)?.0 } else { Vec::new() };
        let mut steps = 0;
        while status == 0 && steps <= self.len() {
            steps += 1;
            out.push(self.decode(&key, true));
            (status, key) = self.step(&key)?;
        }
        Ok(out)
    }

    /// SWORD's `increment`: from the entry named `key`, the next one, read as SWORD reads it; its status and the key it
    /// names (the old key when there is none).
    fn step(&mut self, key: &[u8]) -> Result<(i8, Vec<u8>), Error> {
        let padded = if self.strongs_padding { strongs_pad(key) } else { key.to_vec() };
        let (status, next) = self.find(&padded, 1)?;
        if status != 0 {
            return Ok((status, key.to_vec()));
        }
        Ok((status, self.read_entry(next)?.0))
    }
}

/// SwordKit's `normalisedKey`: trimmed, lower-cased (ASCII), and a number without its leading zeros.
pub fn normalised_key(key: &str) -> String {
    let k = key.trim_matches([' ', '\t', '\r', '\n']).to_ascii_lowercase();
    if !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()) {
        let t = k.trim_start_matches('0');
        return if t.is_empty() { "0".into() } else { t.into() };
    }
    k
}

/// SWORD's `SWLD::strongsPad`: a key under 9 bytes that is a number (after an optional G or H), perhaps followed by "!"
/// and a letter, or by up to two other bytes, becomes the number zero-padded to five digits (four after a G or H),
/// keeping the prefix as given and a final letter upper-cased (after its "!").
pub fn strongs_pad(key: &[u8]) -> Vec<u8> {
    let key = &key[..key.iter().position(|&b| b == 0).unwrap_or(key.len())];
    if key.is_empty() || key.len() >= 9 {
        return key.to_vec();
    }
    let (prefix, body) = match key[0] {
        b'G' | b'H' | b'g' | b'h' => (Some(key[0]), &key[1..]),
        _ => (None, key),
    };
    let len = body.len();
    let size = body.iter().take_while(|b| b.is_ascii_digit()).count();
    if size == 0 || !(size == len || size + 1 == len || size + 2 == len) {
        return key.to_vec();
    }
    let mut check = size;
    let mut bang = false;
    if body.get(check) == Some(&b'!') {
        bang = true;
        check += 1;
    }
    let sub_letter = body.get(check).filter(|b| b.is_ascii_alphabetic()).map(|b| b.to_ascii_uppercase());
    let number: u64 = std::str::from_utf8(&body[..size]).unwrap().parse().unwrap_or(0);
    let mut out = Vec::new();
    if let Some(p) = prefix {
        out.push(p);
    }
    out.extend_from_slice(if prefix.is_some() { format!("{number:04}") } else { format!("{number:05}") }.as_bytes());
    if let Some(letter) = sub_letter {
        if bang {
            out.push(b'!');
        }
        out.push(letter);
    }
    out
}

/// SWORD's upper-casing of keys without ICU (`StringMgr::upperUTF8`): each code point, read by SWORD's lenient UTF-8
/// reader (a malformed sequence becomes U+FFFD), through SWORD's one-to-one table (`swtoupperdata.h`).
pub fn sword_upper(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() && bytes[i] != 0 {
        let (mut ch, used) = uni_char_from_utf8(&bytes[i..]);
        i += used;
        if ch == 0 {
            ch = 0xFFFD;
        }
        let ch = match TO_UPPER.binary_search_by_key(&ch, |&(lower, _)| lower) {
            Ok(k) => TO_UPPER[k].1,
            Err(_) => ch,
        };
        utf8_from_uni_char(ch, &mut out);
    }
    out
}

/// SWORD's `getUniCharFromUTF8` with validation skipped: the code point (0 for a malformed sequence) and the bytes used.
fn uni_char_from_utf8(b: &[u8]) -> (u32, usize) {
    let first = b[0];
    if first & 0x80 == 0 {
        return (first as u32, 1);
    }
    if first >> 6 == 2 {
        return (0, 1);
    }
    let subsequent = if first & 0x20 == 0 {
        1
    } else if first & 0x10 == 0 {
        2
    } else if first & 0x08 == 0 {
        3
    } else if first & 0x04 == 0 {
        4
    } else if first & 0x02 == 0 {
        5
    } else if first & 0x01 == 0 {
        6
    } else {
        7
    };
    let mut ch = (first & (0xFFu8.checked_shr(subsequent as u32 + 1).unwrap_or(0))) as u32;
    for k in 1..=subsequent {
        match b.get(k) {
            Some(&c) if c >> 6 == 2 => ch = (ch << 6) | (c & 63) as u32,
            _ => return (0, k),
        }
    }
    (ch, subsequent + 1)
}

/// SWORD's `getUTF8FromUniChar`: above U+10FFFF becomes U+FFFD.
fn utf8_from_uni_char(mut c: u32, out: &mut Vec<u8>) {
    if c > 0x10FFFF {
        c = 0xFFFD;
    }
    if c < 0x80 {
        out.push(c as u8);
    } else if c < 0x800 {
        out.extend_from_slice(&[0xC0 | (c >> 6) as u8 & 0x1F, 0x80 | (c & 0x3F) as u8]);
    } else if c < 0x10000 {
        out.extend_from_slice(&[
            0xE0 | (c >> 12) as u8 & 0x0F,
            0x80 | ((c >> 6) & 0x3F) as u8,
            0x80 | (c & 0x3F) as u8,
        ]);
    } else {
        out.extend_from_slice(&[
            0xF0 | (c >> 18) as u8 & 0x07,
            0x80 | ((c >> 12) & 0x3F) as u8,
            0x80 | ((c >> 6) & 0x3F) as u8,
            0x80 | (c & 0x3F) as u8,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding() {
        let p = |k: &str| String::from_utf8(strongs_pad(k.as_bytes())).unwrap();
        assert_eq!(p("3056"), "03056");
        assert_eq!(p("G3056"), "G3056");
        assert_eq!(p("g26"), "g0026");
        assert_eq!(p("H430"), "H0430");
        assert_eq!(p("123b"), "00123B");
        assert_eq!(p("123!b"), "00123!B");
        assert_eq!(p("LOVE"), "LOVE");
        assert_eq!(p("12.30"), "12.30"); // a devotional date: two digits and three more bytes, left alone
        assert_eq!(p("1.5"), "00001"); // one digit and two more: SWORD pads the number and drops the rest
        assert_eq!(p("123456789"), "123456789");
    }

    #[test]
    fn upper() {
        assert_eq!(sword_upper("grace ἀγάπη ß".as_bytes()), "GRACE ἈΓΆΠΗ ß".as_bytes());
        assert_eq!(sword_upper(&[b'a', 0x80, b'b']), "A\u{FFFD}B".as_bytes());
    }

    #[test]
    fn normalising() {
        assert_eq!(normalised_key(" 03056 "), "3056");
        assert_eq!(normalised_key("G3056"), "g3056");
        assert_eq!(normalised_key("000"), "0");
    }
}
