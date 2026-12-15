// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ebsword: eBiblia's reader of SWORD modules, byte for byte what SWORD reads.
//!
//! Bibles and commentaries (zText, zCom, RawText, RawCom) a chapter at a time, as one UTF-8 buffer plus (verse, start,
//! length) per entry, with the chapter's introduction as verse 0 (`VerseModule`); dictionaries, lexicons and devotionals
//! (RawLD, RawLD4, zLD) by key (`LexModule`). SWORD's 18 versifications; ZIP, BZIP2 or XZ compression, or none; any block
//! size; UTF-8 or Latin-1; locked modules read with their key (`cipher`).

pub mod blocks;
pub mod cipher;
pub mod conf;
pub mod lex;
pub mod parity;
pub mod upper;
pub mod verses;

/// The versification tables and their types, from ebversification.
pub use ebversification::{canon, system as versification};

pub use conf::Conf;
pub use lex::{LexEntry, LexModule};
pub use verses::{Chapter, Entry, Error, VerseModule};
pub use versification::{system, Book, System, Testament};
