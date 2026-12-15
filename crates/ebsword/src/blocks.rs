// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A compressed module's blocks: how they are stored (`CompressType`), and whether they are enciphered (`CipherKey`).
//! A block is deciphered first, then decompressed.
//!
//! | `CompressType` | A block is                                      | Read with                         |
//! |----------------|-------------------------------------------------|-----------------------------------|
//! | `ZIP`          | a zlib stream                                   | `flate2` (miniz_oxide)            |
//! | `BZIP2`        | a bzip2 stream (`BZh`)                          | `bzip2` (libbz2-rs-sys)           |
//! | `XZ`           | an xz stream (LZMA2)                            | `lzma-rs`                         |
//! | `LZSS`, none   | SWORD's own LZSS (its default): not read here   |                                   |
//!
//! No published module uses BZIP2 or XZ (the survey of 2026-11-30); they are read so that every compression SWORD writes
//! but LZSS opens on both platforms.

use crate::cipher::Sapphire;
use crate::conf::Conf;
use crate::verses::Error;
use std::io::Read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    Zip,
    Bzip2,
    Xz,
}

/// How a module's blocks are read back.
pub(crate) struct BlockCodec {
    compression: Compression,
    cipher: Option<Box<Sapphire>>,
}

impl BlockCodec {
    /// The compression the conf names, and the cipher when it has a key. `CompressType` absent means LZSS, as in SWORD.
    pub(crate) fn from_conf(conf: &Conf) -> Result<BlockCodec, Error> {
        let named = conf.get("CompressType").unwrap_or("LZSS");
        let compression = match named.to_ascii_uppercase().as_str() {
            "ZIP" => Compression::Zip,
            "BZIP2" => Compression::Bzip2,
            "XZ" => Compression::Xz,
            _ => return Err(Error::Unsupported(format!("CompressType={named}"))),
        };
        Ok(BlockCodec { compression, cipher: cipher_of(conf)? })
    }

    /// A block as stored, deciphered and decompressed. A locked module whose key is wrong fails here (the deciphered bytes
    /// are not a valid stream), so the error then says so.
    pub(crate) fn read(&self, mut block: Vec<u8>, full_size: usize) -> Result<Vec<u8>, Error> {
        if let Some(cipher) = &self.cipher {
            cipher.decipher(&mut block);
        }
        let mut text = Vec::with_capacity(full_size);
        let result = match self.compression {
            Compression::Zip => flate2::read::ZlibDecoder::new(&block[..]).read_to_end(&mut text).map(|_| ()),
            Compression::Bzip2 => bzip2::read::BzDecoder::new(&block[..]).read_to_end(&mut text).map(|_| ()),
            // SWORD stores each xz block with zero bytes after the stream (1,024 of them), which the xz format allows as
            // stream padding and lzma-rs does not; a stream ends with its footer's magic "YZ", never a zero byte
            Compression::Xz => {
                let end = block.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
                lzma_rs::xz_decompress(&mut &block[..end], &mut text)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
            }
        };
        match result {
            Ok(()) => Ok(text),
            Err(_) if self.cipher.is_some() => Err(Error::WrongKey),
            Err(e) => Err(Error::Corrupt(format!("a block does not decompress: {e}"))),
        }
    }
}

/// The cipher a module's conf keys, if any: None without `CipherKey`; `Error::Locked` when the key is there but empty
/// (the module is offered locked and the user has not entered a key).
pub(crate) fn cipher_of(conf: &Conf) -> Result<Option<Box<Sapphire>>, Error> {
    // keyed with the key's bytes as the conf holds them (a Latin-1 conf's key is not re-encoded)
    match conf.raw("CipherKey") {
        None => Ok(None),
        Some(key) => Sapphire::new(key).map(|s| Some(Box::new(s))).ok_or(Error::Locked),
    }
}
