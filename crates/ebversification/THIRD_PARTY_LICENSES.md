# Third-party licences of ebversification

ebversification is Logos Hub's (Apache-2.0). It depends on no other crate; wherever it is built in (eBiblia's
native libraries for iOS and Android) it links Rust's standard library: MIT, its Unicode tables under Unicode-3.0, The Rust
Project Developers (see https://thanks.rust-lang.org). The licence texts are in `crates/ebmodules/THIRD_PARTY_LICENSES.md`.

Its tables are SWORD's data (CrossWire Bible Society, GPL-2.0): the 18 versifications (`src/canon.rs`, from SWORD's
`include/canon*.h`), SWORD's English abbreviations (`include/canon_abbrevs.h`) and the book names and abbreviations of
`locales.d` (`src/locales.rs`). They are taken as facts, not as SWORD's expression.
