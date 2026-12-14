# Third-party licences of ebversification

ebversification is Logos Hub's (Apache-2.0). Wherever it is built in (eBiblia's native libraries for iOS and Android) it
links Rust's standard library (MIT, its Unicode tables under Unicode-3.0, The Rust Project Developers; see
https://thanks.rust-lang.org) and one crate, unicode-segmentation 1.14.0 (offered under MIT or Apache-2.0, taken under MIT;
Copyright (c) 2015 The Rust Project Developers; kwantam, Manish Goregaokar), with which a reference's book name is cut between
the letters a reader sees (`src/shown.rs`). Its tables are the Unicode Character Database's (Unicode-3.0, Copyright © 1991-2025
Unicode, Inc.). The licence texts are in `crates/ebiblia/THIRD_PARTY_LICENSES.md`.

Its tables are SWORD's data (CrossWire Bible Society, GPL-2.0): the 18 versifications (`src/canon.rs`, from SWORD's
`include/canon*.h`), SWORD's English abbreviations (`include/canon_abbrevs.h`) and the book names and abbreviations of
`locales.d` (`src/locales.rs`). They are taken as facts, not as SWORD's expression.
