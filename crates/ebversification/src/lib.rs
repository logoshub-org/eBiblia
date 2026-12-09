// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! ebversification: SWORD's 18 versification systems (`canon`, `system`), book names in SWORD's languages, and
//! references typed by the reader; and Paratext's versifications, for USFM Bibles
//! (`paratext`).
//!
//! The tables are SWORD's data (generated from its headers and `locales.d`): facts, and the definition of the module
//! format. The code is written from SWORD's behaviour observed as a black box.

pub mod canon;
pub mod locales;
pub mod names;
pub mod paratext;
pub mod reference;
pub mod system;

pub use names::{locales, Locale, ENGLISH};
pub use reference::{verses, Verse};
pub use system::{system, Book, System, Testament};
