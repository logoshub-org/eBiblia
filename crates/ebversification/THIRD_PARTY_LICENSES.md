# Third-party licences of ebversification

ebversification is Logos Hub's (Apache-2.0). It depends on no other crate; wherever it is built in (eBiblia's
native libraries for iOS and Android) it links Rust's standard library: MIT, its Unicode tables under Unicode-3.0, The Rust
Project Developers (see https://thanks.rust-lang.org). The licence texts are in `crates/ebmodules/THIRD_PARTY_LICENSES.md`.

Its tables are SWORD's data (CrossWire Bible Society, GPL-2.0): the 18 versifications (`src/canon.rs`, from SWORD's
`include/canon*.h`), SWORD's English abbreviations (`include/canon_abbrevs.h`) and the book names and abbreviations of
`locales.d` (`src/locales.rs`). They are taken as facts, not as SWORD's expression.

Paratext's six standard versifications (`data/paratext/*.vrs`, read by `src/paratext.rs`) are SIL's files as they are
(libpalaso, https://github.com/sillsdev/libpalaso, `SIL.Scripture/Resources/<code>.vrs.txt` at commit
b4f7a6da7b868f9ae909e40fb0708f5fd4efd782; byte for byte, which `paratext::tests` checks), under the MIT licence:

```
MIT License

Copyright (c) 2007-2026 SIL Global

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
