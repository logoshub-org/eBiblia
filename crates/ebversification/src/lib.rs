// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! ebversification: SWORD's 18 versification systems (`canon`, `system`), book names in SWORD's languages, and
//! references typed by the reader; what a reference names, and stepping from it chapter by chapter (`chapters`); and
//! the books USFM names by code (`usfm_books`).
//!
//! The tables are SWORD's data (generated from its headers and `locales.d`): facts, and the definition of the module
//! format. The code is written from SWORD's behaviour observed as a black box.

pub mod canon;
pub mod chapters;
pub mod locales;
pub mod names;
pub mod reference;
pub mod shown;
pub mod system;
pub mod usfm_books;

pub use names::{display_name, locales, Locale, ENGLISH};
pub use reference::{verses, verses_in, Verse};
pub use shown::{copy_reference_line, title_reference};
pub use system::{nearest, system, Book, System, Testament, WorkBook};
pub use usfm_books::UsfmBook;
