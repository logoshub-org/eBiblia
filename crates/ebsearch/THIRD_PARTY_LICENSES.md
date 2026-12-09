# Third-party licences of ebsearch

ebsearch is Logos Hub's (Apache-2.0), and links ebtext (Logos Hub's, Apache-2.0; its own notices in
`crates/ebtext/THIRD_PARTY_LICENSES.md`). Wherever it is built in (eBiblia's native libraries for iOS and Android), it
statically links the Rust crates below and Rust's standard library: Tantivy 0.27 without its default features (no zstd,
which is C; no stemmer or stop words), with memory-mapped files and LZ4 (`lz4_flex`, pure Rust), and what Tantivy needs.
Where a crate is offered under several licences, eBiblia takes the one named here; all are compatible with
Apache-2.0. Versions are those in the workspace's `Cargo.lock`; the list is `cargo tree -p ebsearch -e
normal` without the build-time procedural macros, which are not linked. `ebsword` is a dev-dependency of the example
and tests only. datasketches (Apache-2.0) has a NOTICE, which goes with every build: "Apache DataSketches Rust /
Copyright 2025-2026 The Apache Software Foundation / This product includes software developed at The Apache Software
Foundation (http://www.apache.org/)." The licence texts are in `crates/ebiblia/THIRD_PARTY_LICENSES.md`, which goes
with the apps' native libraries.

| Component | Version | Licence taken | Authors |
|---|---|---|---|
| aho-corasick | 1.1.5 | MIT | Andrew Gallant |
| arc-swap | 1.9.5 | MIT | Michal 'vorner' Vaner |
| base64 | 0.23.1 | MIT | Marshall Pierce |
| bitflags | 2.13.2 | MIT | The Rust Project Developers |
| bitpacking | 0.9.3 | MIT | Paul Masurel |
| bon | 3.10.3 | MIT | (the bon authors) |
| byteorder | 1.5.0 | MIT | Andrew Gallant |
| census | 0.4.2 | MIT | Paul Masurel |
| cfg-if | 1.0.5 | MIT | Alex Crichton |
| crc32fast | 1.5.6 | MIT | Sam Rijs, Alex Crichton |
| crossbeam-channel | 0.5.17 | MIT | (the crossbeam-channel authors) |
| crossbeam-deque | 0.8.8 | MIT | (the crossbeam-deque authors) |
| crossbeam-epoch | 0.9.21 | MIT | (the crossbeam-epoch authors) |
| crossbeam-utils | 0.8.23 | MIT | (the crossbeam-utils authors) |
| crunchy | 0.2.4 | MIT | Eira Fransham |
| darling | 0.24.1 | MIT | Ted Driggs |
| darling_core | 0.24.1 | MIT | Ted Driggs |
| datasketches | 0.5.0 | Apache-2.0 | (the datasketches authors) |
| deranged | 0.5.9 | MIT | Jacob Pratt |
| downcast-rs | 2.0.2 | MIT | (the downcast-rs authors) |
| either | 1.19.0 | MIT | (the either authors) |
| erased-serde | 0.4.11 | MIT | David Tolnay |
| errno | 0.3.15 | MIT | Chris Wong, Dan Gohman |
| fastdivide | 0.4.2 | MIT | Paul Masurel |
| fastrand | 2.5.0 | MIT | Stjepan Glavina |
| fnv | 1.0.7 | MIT | Alex Crichton |
| foldhash | 0.2.0 | Zlib | Orson Peters |
| fs4 | 0.13.1 | MIT | Dan Burkert, Al Liu |
| futures-core | 0.3.34 | MIT | (the futures-core authors) |
| futures-task | 0.3.34 | MIT | (the futures-task authors) |
| futures-util | 0.3.34 | MIT | (the futures-util authors) |
| getrandom | 0.3.4 | MIT | The Rand Project Developers |
| getrandom | 0.4.3 | MIT | The Rand Project Developers |
| hashbrown | 0.17.2 | MIT | (the hashbrown authors) |
| htmlescape | 0.3.1 | MIT | Viktor Dahl |
| ident_case | 1.0.1 | MIT | Ted Driggs |
| inventory | 0.3.25 | MIT | David Tolnay |
| itertools | 0.14.0 | MIT | bluss |
| itoa | 1.0.19 | MIT | David Tolnay |
| levenshtein_automata | 0.2.1 | MIT | Paul Masurel |
| libc | 0.2.191 | MIT | (the libc authors) |
| linux-raw-sys | 0.12.1 | MIT | Dan Gohman (Android only, through rustix) |
| log | 0.4.35 | MIT | The Rust Project Developers |
| lru | 0.18.5 | MIT | Jerome Froelich |
| lz4_flex | 0.14.2 | MIT | Pascal Seitz, Arthur Silva, ticki |
| measure_time | 0.9.0 | MIT | Pascal Seitz |
| memchr | 2.8.3 | MIT | Andrew Gallant, bluss |
| memmap2 | 0.9.12 | MIT | Dan Burkert, Yevhenii Reizner, The Contributors |
| minimal-lexical | 0.2.1 | MIT | Alex Huszagh |
| murmurhash32 | 0.4.0 | MIT | Paul Masurel |
| nom | 7.1.3 | MIT | contact@geoffroycouprie.com |
| num-conv | 0.2.2 | MIT | Jacob Pratt |
| num-traits | 0.2.19 | MIT | The Rust Project Developers |
| once_cell | 1.21.4 | MIT | Aleksey Kladov |
| oneshot | 0.1.13 | MIT | Linus Färnstrand |
| ordered-float | 5.5.1 | MIT | Jonathan Reem, Matt Brubeck |
| ownedbytes | 0.9.0 | MIT | Paul Masurel, Pascal Seitz |
| pin-project-lite | 0.2.18 | MIT | (the pin-project-lite authors) |
| powerfmt | 0.2.1 | MIT | Jacob Pratt |
| ppv-lite86 | 0.2.21 | MIT | The CryptoCorrosion Contributors |
| prettyplease | 0.3.0 | MIT | David Tolnay |
| proc-macro2 | 1.0.107 | MIT | David Tolnay, Alex Crichton |
| quote | 1.0.47 | MIT | David Tolnay |
| rand | 0.9.5 | MIT | The Rand Project Developers, The Rust Project Developers |
| rand_chacha | 0.9.0 | MIT | The Rand Project Developers, The Rust Project Developers, The CryptoCorrosion Contributors |
| rand_core | 0.9.5 | MIT | The Rand Project Developers, The Rust Project Developers |
| rayon | 1.12.0 | MIT | (the rayon authors) |
| rayon-core | 1.13.0 | MIT | (the rayon-core authors) |
| regex | 1.13.2 | MIT | The Rust Project Developers, Andrew Gallant |
| regex-automata | 0.4.19 | MIT | The Rust Project Developers, Andrew Gallant |
| regex-syntax | 0.8.12 | MIT | The Rust Project Developers, Andrew Gallant |
| rustc-hash | 2.1.3 | MIT | The Rust Project Developers |
| rustix | 1.1.6 | MIT | Dan Gohman, Jakub Konka |
| serde | 1.0.229 | MIT | Erick Tryzelaar, David Tolnay |
| serde-tuple-vec-map | 1.0.1 | MIT | David Ross |
| serde_core | 1.0.229 | MIT | Erick Tryzelaar, David Tolnay |
| serde_json | 1.0.154 | MIT | (the serde_json authors) |
| sketches-ddsketch | 0.4.2 | Apache-2.0 | Mike Heffner |
| slab | 0.4.12 | MIT | Carl Lerche |
| smallvec | 1.16.6 | MIT | The Servo Project Developers |
| stable_deref_trait | 1.2.1 | MIT | Robert Grosse |
| strsim | 0.11.1 | MIT | Danny Guo, maxbachmann |
| syn | 3.0.10 | MIT | David Tolnay |
| tantivy | 0.27.0 | MIT | Paul Masurel |
| tantivy-bitpacker | 0.27.0 | MIT | Paul Masurel |
| tantivy-columnar | 0.27.0 | MIT | (the tantivy-columnar authors) |
| tantivy-common | 0.27.0 | MIT | Paul Masurel, Pascal Seitz |
| tantivy-fst | 0.5.0 | MIT | Andrew Gallant |
| tantivy-query-grammar | 0.27.0 | MIT | Paul Masurel |
| tantivy-sstable | 0.27.0 | MIT | (the tantivy-sstable authors) |
| tantivy-stacker | 0.27.0 | MIT | (the tantivy-stacker authors) |
| tantivy-tokenizer-api | 0.7.0 | MIT | (the tantivy-tokenizer-api authors) |
| tempfile | 3.27.0 | MIT | Steven Allen, The Rust Project Developers, Ashley Mannix, Jason White |
| thiserror | 2.0.21 | MIT | David Tolnay |
| time | 0.3.55 | MIT | Jacob Pratt, Time contributors |
| time-core | 0.1.9 | MIT | Jacob Pratt, Time contributors |
| tinyvec | 1.13.3 | MIT | Lokathor |
| typeid | 1.0.3 | MIT | David Tolnay |
| typetag | 0.2.23 | MIT | David Tolnay |
| unicode-ident | 1.0.27 | MIT AND Unicode-3.0 | David Tolnay |
| unicode-normalization | 0.1.26 | MIT AND Unicode-3.0 | kwantam, Manish Goregaokar |
| unwrap-infallible | 1.0.0 | MIT | Mikhail Zabaluev |
| utf8-ranges | 1.0.5 | MIT | Andrew Gallant |
| uuid | 1.29.3 | MIT | (the uuid authors) |
| zerocopy | 0.8.66 | MIT | (the zerocopy authors) |
| zmij | 1.0.23 | MIT | David Tolnay |
