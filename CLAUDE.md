# eBiblia

A Rust library for listing, downloading, reading and searching Bibles and study modules: SWORD modules from CrossWire-style repositories and USFM Bibles from eBible.org. It has a C interface and Swift and Kotlin APIs, and is the library PocketSword (iOS and Android) is built on. It parses each chapter for the reader and gives it, with the
text's rules, as `EbScriptureText` for ScriptureViewer to draw.

## Status

Version 0.8.1 (the `ebiblia` crate's `Cargo.toml` holds the number). It reads SWORD Bibles, commentaries, dictionaries and devotionals, and eBible.org's USFM Bibles; it lists, downloads and installs them; it parses and presents text for the reader; it has the study look-ups, reading plans, references, a search index for each work, what a tap leads to, and the reader's bookmarks, history and reading progress. General books (RawGenBook) are refused at install. There is one set of versifications, SWORD's 18 systems, and no verse is converted between them. The API may still change where that makes it more logical. What is left to do is in `planning/PLAN.md`.

## Read first

1. `docs/ARCHITECTURE.md`: the crates and their boundaries, how the main operations flow, what is on the device, the encoded text, the C contract, the invariants, how each layer is checked, and how to make common changes.
2. The `README.md` of the crate you are working in.
3. As needed: `docs/SWORD-FORMAT.md` (SWORD modules as read; each SWORD edge behaviour marked **Quirk**) and `docs/API.md` (the Swift and Kotlin API).

## Keeping the docs current

- A change to how a module is read changes `docs/SWORD-FORMAT.md` in the same change.
- A change to a boundary, a data flow, an invariant, the on-device layout, the encoded text or the C contract changes `docs/ARCHITECTURE.md` in the same change.
- A change to the Swift or Kotlin API changes `docs/API.md`.
- A change to what is indexed bumps `ebsearch::FORMAT`, so existing indexes are rebuilt.
- The docs describe the library as it is. Plans, status and history are in `planning/` (`PLAN.md`, `DECISIONS.md` with E1 onwards, `history/`), which is local only: `.git/info/exclude` keeps it out of git, and it is never committed. A new decision gets an E-number in `planning/DECISIONS.md`; what is left to do goes in `planning/PLAN.md`, and an item is removed when it is done.

## Rules

- The owner makes every commit and staging change: don't run git add, commit, mv, reset or push. Keep unrelated changes apart so they can be committed separately.
- Correctness over speed; don't trade testing for dates. Don't adopt deprecated technology.
- Clean-room: new code is written from `docs/SWORD-FORMAT.md`, published format descriptions and SWORD's output observed as a black box (running SWORD's tools and comparing is fine), never from SWORD's or rsword's source. Data (versification tables, book names) comes from generated tables with a note of where it came from.
- Dependencies are permissive (MIT, BSD, Zlib, Apache-2.0), not the GPL family, and preferably pure Rust, so the phone builds need no C toolchain. Record each in the crate's `THIRD_PARTY_LICENSES.md`.
- File headers: `// SPDX-License-Identifier: MPL-2.0`, `// Copyright (C) 2026 Logos Hub Ltd`, then MPL-2.0's Exhibit A notice ("This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. …"), with the comment marks the file's language uses. All of eBiblia is MPL-2.0, with a `LICENSE` per crate, in `Apple/`, `Android/` and at the root. Never attach MPL-2.0's Exhibit B: eBiblia is combined into GPL apps.
- Module text that is not freely redistributable is never committed. Tests run offline from fixtures in `crates/*/tests/fixtures` (public-domain or our own text, made with SWORD's tools, SWORD's reading saved beside them).

## Names

- **eBiblia** where people see it (the repository, the Swift package and module, prose); **`ebiblia`** where a tool wants lower case (Gradle modules, Maven artifacts, the Kotlin package `org.logoshub.ebiblia`, the header `ebiblia.h`, folders on disk such as `ebiblia-index`).
- Crates are `eb` and what they hold: `ebsword`, `ebmodules`, `ebversification`, `ebfetch`, `ebtext`, `ebsearch`, `ebuserdata`; `ebiblia`, the C interface the apps link, is named for the library. The native library keeps its crate's name
  (`libebiblia`); the XCFramework and its module are `CEbiblia`.
- The API: `EbLibrary`, every other type `Eb…`; C functions `eb_*`, constants `EB_*`.
- macOS ignores case and Linux doesn't: a path in the wrong case works on the Mac and fails in CI.

## Build and test

The Rust crates need only Rust 1.89 or later. The Apple build needs a Mac with Xcode and the Rust targets `aarch64-apple-ios`,
`aarch64-apple-ios-sim` and `aarch64-apple-darwin`; the Android build needs `aarch64-linux-android` and
`x86_64-linux-android`, the Android SDK and NDK (`ANDROID_HOME`) and a JDK 17 or later (Android Studio's is found by itself).

To start: `cargo test --release`. Before a change is finished: the first three commands below, and `tools/test_bindings.sh`
when the C interface, Swift or Kotlin is touched.

```
cargo test --release                          # offline: the fixtures, and the corpus tests when the corpus is here
cargo fmt --check
cargo clippy --all-targets -- -D warnings
tools/test_bindings.sh                        # the Swift package's tests and the Kotlin tests on the JVM, on the Mac
tools/run_android_tests.sh [avd]              # the Kotlin tests on a device or emulator, against the shipped library
tools/build_apple.sh [version]                # the XCFramework and its release zip and checksum, in build/apple
tools/build_android.sh [version]              # the Android libraries and the AARs as a Maven folder, in build/android-release
cargo test --release -p ebfetch --features curl --test network -- --ignored   # the live servers through curl
```

Against the oracles (local only; each needs what it names):

```
crates/ebsword/tools/parity_corpus.sh         # every corpus module against SWORD (~/swordbuild); --save keeps SWORD's reading in the corpus
crates/ebsword/tools/make_fixtures.sh         # remake ebsword's fixtures (mod2zmod: make mod2zmod in ~/swordbuild/utilities)
crates/ebmodules/tools/parity_library.sh      # every corpus library and the repositories' confs against SWORD
crates/ebmodules/tools/make_fixtures.sh       # remake the conf fixtures' expected readings
crates/ebversification/tools/parity_names.sh  # every locale's book names against SWORD
crates/ebversification/tools/parity_refs.sh   # every reference in the corpus's modules against SWORD (after parity_corpus.sh)
crates/ebversification/tools/make_fixtures.sh # remake its fixtures
tools/parity_swordkit.sh                      # ebmodules and ebversification against SwordKit's C layer (~/source/SwordKit); exits 1 on known differences
tools/parity_fetch.sh                         # ebfetch against SwordKit's install manager (the corpus's copy of CrossWire)
tools/parity_usfm.sh                          # ebfetch's eBible.org part against the apps' earlier code (from ~/source/pocketsword's history, swiftc; the corpus's copy of eBible.org)
crates/ebtext/tools/save_rules.sh             # ScriptureViewer 0.6.0's answers to the text's rules over the corpus, saved there; --check, --full
crates/ebtext/tools/parity_stripped.sh        # every local Bible's verses against SWORD's stripped text
crates/ebtext/tools/make_fixtures.sh          # remake ebtext's fixtures and save their reading as accepted (review the diff)
EBTEXT_SAVE=1 cargo test --release -p ebtext --test corpus   # save ebtext's reading of the corpus as accepted (review the diff)
crates/ebsearch/tools/parity_search.sh        # every local Bible's search against SWORD's
cargo run --release -p ebtext --example viewer_fixtures -- <ScriptureViewer>   # remake ScriptureViewer's fixtures (the text's JSON)
cargo run --release -p ebtext --example rules_parity -- <root> <conf> --full <book> <n> <variant>   # one text's rules in full (ebtext's side of save_rules.sh --full)
cargo run --release -p ebsearch --example search -- <root> <conf> <index folder> [query ...]
```

`Package.swift` takes the published release's XCFramework; `EBIBLIA_LOCAL=1` makes it use the local one in `build/apple`. The
Android build makes version `0.0.0-local` in `build/android-release/maven` when none is given. An app that uses the local
builds needs them made again after any change here.

CI (`.github/workflows/ci.yml`) runs the first three on Linux on every push; `weekly.yml` the network tests;
`release.yml`, run by hand, takes the version from the `ebiblia` crate's `Cargo.toml`, builds and publishes a release on
GitHub and writes it into `Package.swift`.

## Around it

- `~/source/pocketsword`: the apps (Swift and SwiftUI, Kotlin and Compose), which use eBiblia and ScriptureViewer.
- `~/source/ScriptureViewer`: the two native viewers (UIKit, and Android's views), which draw eBiblia's
  `EbScriptureText`. It has no parsers and no model of its own; its fixtures are the text's JSON
  (`examples/viewer_fixtures.rs`), so a change to that JSON changes both. Its 0.6.0 (the tag) is the Swift model whose
  answers to the text's rules `save_rules.sh` saved.
- `~/source/SwordKit`: an oracle, frozen. Don't change it.
- `~/swordbuild` (built from `~/source/sword-git`): SWORD 1.9.0 and its utilities (`mod2imp`, `imp2vs`, `imp2ld`,
  `mod2zmod`), the black-box oracle.
- `~/source/eBiblia-Corpus` (the private `eBiblia-Corpus` repository; elsewhere, `EBIBLIA_CORPUS`): the test corpus,
  real modules and USFM Bibles with SWORD's and ebtext's accepted readings of each, the bundled modules, the
  repositories' confs, and fixed copies of the parts of crosswire.org and ebible.org the fetch comparisons use. Never
  committed here.
- `~/source/pocketsword-dumps`: a survey of the published modules (`module-survey/`).
