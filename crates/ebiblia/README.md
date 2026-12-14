# ebiblia

The one C interface the apps call, and the native library they link: `libebiblia.a` in the XCFramework `CEbiblia` (iOS,
the iOS simulator, macOS) and `libebiblia.so` on Android (arm64-v8a, x86_64), with the JNI glue. It holds all the other
crates. The header, `include/ebiblia.h`, is the contract; each function's comment says what it gives.

## What it does

- **The library** (`eb_library_*`): opened on the SWORD folder, the USFM folder and optionally an index folder. The
  modules and their facts, conf entries, features, the About page, keys for locked modules, installing from a folder,
  a zip or an upload, removing; the USFM Bibles; what a work is by name (`eb_library_work`: a USFM Bible or a SWORD
  module, its title and short name). Read again by itself when a conf changes.
- **The reader's text**: a chapter, a commentary on a verse, a dictionary entry, a quoted verse or a USFM Bible's
  chapter, parsed and presented for the reader's options (`EB_OPTION_*`) and given as encoded text
  (`docs/ARCHITECTURE.md` §5).
- **The text's rules** (`eb_text_*`), each a call over a text's encoded bytes that keeps nothing: where a tap lands, a
  range or a verse as copied, where highlights paint, the paragraphs with a style sheet's rules (PocketSword's, from
  `eb_style_sheet_classic`, or a host's), what breaks the model's rules, the text as JSON and back, a heading put above
  it, and a detail pane's sections made one text (`ebtext`'s rules).
- **Reading**: a chapter in the module's own markup, a dictionary's entry and keys, a chapter's verses as plain text.
- **Study**: the lexicon that explains a Strong's number or a morphology code, what a dictionary's key stands for, the
  chapters a reference or a reading plan's day names; what a tap leads to (`eb_library_study`), ready for the study pane.
- **Languages** (`eb_language`): a code in one spelling, and its English name.
- **The search**: an index per Bible or commentary, built on request with progress and cancelling, kept beside the
  work (`ebiblia-index/<name>`) or in the index folder given, with a stamp so a module installed again is indexed again;
  its size; queries, ranges, "Did you mean …?".
- **Versifications and references**: systems and their books in a locale, the locale for the reader's languages,
  references read into verses, English names; a reference as a tab's title and the line above copied verses
  (`eb_reference_title`, `eb_reference_copy_line`). The locale is named in each call.
- **Downloads** (`eb_installer_*`): the sources of the app's configuration, refreshing, what a source offers by kind and language, installing;
  eBible.org's repositories, catalogue, sizes and installing. The HTTP is the app's: an `eb_fetcher` given when the
  installer opens, whose `fetch` hands the body back through `eb_fetch_append`.
- **The reader's records** (`ebuserdata`): each a file the app names, opened, every change saved as it is made; no
  library is needed. The bookmarks (`eb_bookmarks_*`): their items, the marks of a chapter. The history (`eb_history_*`):
  the places read, most recent first. The reading progress (`eb_reading_progress_*`): the days of each devotional or reading plan read.

How it is shaped:

- **Results** are JSON, or an `eb_table` for the bulky ones (a chapter, a dictionary's keys, a chapter's verses, search
  hits and marks, a text's paragraphs with a style sheet's rules: u32 cells and the UTF-8 text they point into, read in place), in an `eb_buffer` the library owns, freed with
  `eb_buffer_free`. A status: `EB_OK`, or a negative `EB_ERR_*` with `{"error", "message"}`.
- **Threads**: a handle may be used from any thread, by several at once. Each open module has its own lock; installing,
  removing and changing a key use a library of their own; building an index has its own reader. None holds reading up.
- **Panics** are caught in every call and returned as `EB_ERR_PANIC`.
- **JNI** (`src/jni.rs`, the `jni` feature): strings cross as UTF-16, so characters beyond the BMP arrive whole; a
  Kotlin callback that throws is taken as "stop", a failed request or nothing, and its exception cleared.

## Checked

On every push: `tests/ffi.rs` through the C functions as the apps call them (ebsword's fixtures in a temporary
library, a USFM Bible, the text's rules against ebtext's, the search, versifications, a repository served by a fetcher written as the app's, eight
threads reading at once); `tests/header.rs`: every export declared and nothing else, every constant and struct size,
Kotlin's `external fun`s against the JNI exports, and the header compiled as C and C++. Locally,
`tools/test_bindings.sh` and `tools/run_android_tests.sh` run the Swift and Kotlin tests.

## Building

- **Apple** (`tools/build_apple.sh [version]`): the static library for iOS, the iOS simulator (Apple silicon) and macOS
  in `CEbiblia.xcframework`, with the header and the module map `CEbiblia`, `LICENSE` and `THIRD_PARTY_LICENSES.md`;
  zipped, with its checksum for `Package.swift`. iOS 17.
- **Android** (`tools/build_android.sh [version]`): `libebiblia.so` per ABI, linked by the NDK for API 23 with 16 KB
  pages, stripped (the unstripped copies zipped for crash traces); the AARs `org.logoshub:ebiblia` and
  `org.logoshub:ebiblia-okhttp` as a Maven folder, zipped.
- Both use the `ship` profile: link-time optimisation across the crates, `panic = unwind` so each call catches its
  own. The Android library is about 7–8 MB per ABI; the XCFramework's zip about 14 MB.
- **Release**: `.github/workflows/release.yml`, run by hand, takes the version from this crate's `Cargo.toml`, builds
  both, publishes them on the repository's GitHub releases and writes the URL and checksum into `Package.swift` (`tools/update_manifest.py`).

## Layout

| Path | What |
|---|---|
| `include/ebiblia.h` | The C interface, the contract |
| `src/lib.rs` | Buffers, status codes, failures as JSON, panics caught, arguments, progress |
| `src/library.rs` | `eb_library_*`: opening, the modules, facts, About, keys, installing, removing, USFM Bibles, what a work is |
| `src/read.rs` | Chapters, entries, keys, the verses' plain text; the open readers |
| `src/study.rs` | Lexicons, what a key stands for, the chapters a reference or a reading plan names |
| `src/resolver.rs` | `eb_library_study*`: what a tap leads to |
| `src/text.rs` | The reader's texts: parsed, presented and encoded |
| `src/rules.rs` | `eb_text_*`, `eb_style_sheet_classic`: the text's rules over its bytes |
| `src/search.rs` | Building, stamping and searching the indexes |
| `src/versification.rs` | Systems, books, locales, references, English names, a reference as the readers show it |
| `src/installer.rs` | The app's fetcher, `eb_fetch_*`, `eb_installer_*` |
| `src/bookmarks.rs` | `eb_bookmarks_*` |
| `src/history.rs` | `eb_history_*` |
| `src/reading_progress.rs` | `eb_reading_progress_*` |
| `src/jni.rs` | The JNI glue for Android's `EbNative` (the `jni` feature) |
| `tests/ffi.rs` | Every call, as the apps make them |
| `tests/corpus.rs` | Every dictionary's keys and every reading plan in the corpus |
| `tests/header.rs` | The header against the library; the Kotlin natives against the JNI glue |

The Swift package (`Package.swift`, `Apple/`) and the Kotlin libraries (`Android/`) are at the workspace's root;
their API is `docs/API.md`.
