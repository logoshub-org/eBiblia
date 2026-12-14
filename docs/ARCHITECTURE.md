# eBiblia architecture

eBiblia is a Rust library, with a C interface and Swift and Kotlin APIs, that reads SWORD modules and eBible.org USFM
Bibles where they are installed, keeps the list of them, downloads and installs them through the app's own HTTP, knows
the versifications and reads references, parses each chapter for the reader, and searches with a Tantivy index per
work. It contains no SWORD code. Reading, confs, versification, downloads and search are checked against an oracle
(SWORD 1.9 or SwordKit 0.2.0); the encoded text against ScriptureViewer's decoder; the parsed text, which has no
outside oracle, against its own reviewed reading (§8).

This is the map: what the parts are, how they fit, the rules they keep and where to make a change. A crate's own
`README.md` has its detail; `SWORD-FORMAT.md` is the format as read; `API.md` is the Swift and Kotlin API.

Keep it current: a change to a boundary, a data flow, an invariant, the files on the device or the C contract changes
this document in the same commit.

## 1. Around it

```
 the app (SwiftUI / Compose)
     │  hands each text to ─────────►  ScriptureViewer (draws it)
     ▼
 eBiblia (Swift)  /  org.logoshub.ebiblia (Kotlin)      Apple/, Android/
     │  reads the encoded text into EbScriptureText, and calls the text's rules over its bytes
     │  JSON, a table or encoded text per call; the app's HTTP plugs in as a fetcher
     ▼
 ebiblia.h ── ebiblia (Rust staticlib / .so)
     ▼
 the crates (below)  ──reads/writes──►  module folders on the device

 Oracles, used only to check it, never linked in:
   SWORD 1.9 (~/swordbuild), SwordKit 0.2.0 (frozen), ScriptureViewer's decoder (~/source/ScriptureViewer)
```

Drawing is not eBiblia's job. It gives the app each chapter already parsed and presented, as an `EbScriptureText`: the
encoded text (§5) read into Swift's or Kotlin's own values, keeping its bytes for the text's rules. ScriptureViewer has no
parsers; its 0.6.0, which the apps use until it moves onto eBiblia's model, decodes the bytes itself (`encoded()`).
Modules stay in SWORD's format.

## 2. The crates

| Crate | Depends on | Owns |
|---|---|---|
| `ebversification` | nothing | Versification tables, book names per locale, reading references, the chapters a reference names, stepping from chapter to chapter, a reference as the readers show it (a tab's title, the line above copied verses); USFM's books, and the system a USFM Bible is nearest to |
| `ebmodules` | nothing | The conf parser, the module list and facts, language codes and names, the About page, install and remove, USFM Bibles on disk, cipher keys in confs |
| `ebsword` | ebmodules, ebversification | Reading module data: decompressing, deciphering, preparing entries, dictionary lookup |
| `ebfetch` | ebmodules | The sources of SWORD modules and USFM Bibles (a JSON configuration, `sources.json`), finding more in its lists, refreshing, comparing versions, installing; USFM catalogues and downloads; the download lists by kind and language; the `Fetch` trait |
| `ebtext` | ebversification | The parsers (OSIS, GBF, ThML, TEI, plain, USFM) → `ParsedText`; presenting it (`present`); encoding it (§5); the search's words and Strong's numbers; a USFM Bible's files kept compact (books gzipped, a summary); the text's rules, ported from ScriptureViewer 0.6.0's model: taps, copying, highlights, validation, the JSON form, the style sheet and its resolution of a chapter's paragraphs, a detail pane's text (each a C call over a text's encoded bytes, `eb_text_*`, which `EbScriptureText` makes in Swift and Kotlin) |
| `ebsearch` | ebtext | Word analysis, the Tantivy schema, building, reading what was typed, searching, marking, suggestions |
| `ebuserdata` | nothing | The reader's own records, each a JSON file the app names: bookmarks and folders (`bookmarks`), the places read (`history`), the days of a devotional or reading plan read (`reading_progress`); their rules, and saving them (`saving`) |
| `ebiblia` | all of them | The C ABI, handles, threads, results, the index layout and stamps, the bridge to the app's HTTP, the JNI glue |

Where they meet:

- **One conf parser.** ebsword reads confs through ebmodules. `ebmodules::Module::support` says whether ebsword reads a
  module, and a test checks the two agree.
- **ebsearch does not read modules.** `ebiblia` reads a chapter with ebsword, parses it with ebtext and hands the verses to
  `IndexBuilder`. USFM Bibles are indexed from their folder (`index_usfm`).
- **One spelling of a language.** `ebmodules::languages` gives a SWORD conf's code and eBible.org's the same one ("de" for
  "deu"), so both fall in one group in a list. Its table is IANA's language subtag registry. Names for the reader are the
  phone's; eBiblia's, in English, are for the languages the phone does not know.
- **ebuserdata knows nothing of Bibles.** A place is a book's OSIS id, a chapter and verses; a work is its name; a day
  is a Gregorian date. The app reads and names places with the versification calls, and turns its calendar's dates into
  days. The records are the reader's, not the library's: they need no library handle, and the text and the modules know
  nothing of them.
- **ebfetch installs through ebmodules**, so a module from a repository, a zip or an upload lands on disk the same way.

Above the crates:

- **`Apple/`** (the Swift package `eBiblia`, from the root `Package.swift`): `EbCall` makes a C call and decodes it,
  `EbTable` reads a table in place, `URLSessionFetcher` is the app's HTTP; `EbLibrary`, `EbInstallManager`,
  `EbVersification`, `EbSearch`, `EbLanguage`, `EbBookmarks`, `EbHistory`, `EbReadingProgress` and `EbText.swift` are the API.
- **`Android/ebiblia`**: `EbNative` has an `external fun` per C call (its JNI glue is `crates/ebiblia/src/jni.rs`, the
  `jni` feature); `EbTable`, `EbLibrary`, `EbInstallManager`, `EbVersification`, `EbSearch`, `EbLanguage`, `EbBookmarks`, `EbHistory`, `EbReadingProgress` and `EbText.kt` mirror the Swift side.
  **`Android/ebiblia-okhttp`**: `OkHttpFetcher`.

## 3. How the main operations flow

### A chapter for the reader

```
app ─ EbLibrary.text(forModule: "KJV", reference: "John 3", options: [.headings, .footnotes, …])
    ─► eb_library_text(lib, "KJV", "John", 3, EB_OPTION_*)
         `ebiblia` reads the chapter's entries (a USFM Bible: its book file)
         ebtext::parse_chapter (by the conf's SourceType) → ParsedText
             → present(Presentation::for_options(...)) → ScriptureText → encoded::encode
         ◄─ eb_buffer: encoded text
    ◄─ EbScriptureText (the bytes read in Swift or Kotlin, and kept)
app ─► ScriptureViewer draws it
```

A change of option is a new call. What the reader does with a text shown (a tap, a copy, highlights, the paragraphs
with a style sheet) is a method of `EbScriptureText`, a call over the bytes it kept (`eb_text_*`, §6), which reads them
and keeps nothing; a text the app makes itself (a message, a list of links) is encoded from its JSON when a rule first
needs it. A dictionary entry (`eb_library_entry_text`), a commentary on one verse
(`eb_library_commentary_text`) and a quoted verse (`eb_library_verse_text`) go the same way.

### Raw entries and plain text

`eb_library_chapter` gives a chapter's entries in the module's own markup, as SWORD prepares them (a table: verse, text
start and length, linked flag). It is for tools and tests. Plain text (`passage`, result rows) goes
through `ebtext::verse_texts`: the words alone, exactly as the reader shows them. That is not SWORD's stripped text;
`SWORD-FORMAT.md` §10b lists the differences.

`eb_library_passage` reads a whole reference in the work's own books and gives each verse with its words. The books
are `ebversification::WorkBook`s: a module's versification's, or a USFM Bible's own chapters and verses with its own names
for them (`\toc1` to `\toc3`, its codes), which come before SWORD's names and abbreviations (`Bible::work_books`); a USFM code in capitals is its book or none. Where the
reference is written may be given, for one that names no book first.

### Looking up a word, a dictionary's keys, a reading plan's day

`crates/ebiblia/src/study.rs`, over ebsword's entries:

- `eb_library_lexicon(lib, "strong:H7225", preferred)`: what the token is (a Strong's number, a Robinson, Packard or OSHM
  code) says which feature a module must declare to explain it (`GreekDef`, `HebrewDef`, `GreekParse`, `HebrewParse`). The
  preferred modules are looked in, then every other installed one with the feature. The answer says which were looked in, so
  "no such entry" and "no such module" are told apart.
- `eb_library_keys` gives keys in the form to be shown ("Aaron" for the stored "AARON"); every call that takes a key
  finds an entry by that form. `eb_library_key_meaning` reads one entry for the text beside its key.
- `eb_library_chapters` gives the chapters a reference names in a work's books; `eb_library_reading` those that a reading
  plan's day links to, in the Bible given.

The reader's place within a day (`EbReadingDay`: the chapter shown, which were read to their end) is a plain value written in
Swift and in Kotlin over those chapters, with nothing saved; it holds no rule of the text, so it does not cross the C interface.

### What a tap leads to

`crates/ebiblia/src/resolver.rs`: `eb_library_study(lib, target, settings)` takes a tap target in its JSON form
(`ebtext::json::read_tap_target`: only the kind and the key are needed) and the app's settings (the Bible references are
read in, the locale, the reader's lexicons, whether references open the Bible, the app's words), and answers
`{"title", "text", "link"}`: a text in the form `eb_text_json` gives, or a link to open. It is made from the calls above
and the reader's: a number or code from `find_lexicon` and `shown_entry_text`, a word's parts made one text by
`DetailContent::combined`, a reference's verses from `read::passage` with each reference a `bible:///` link,
`eb_library_study_commentary` from `commentary_verse_text`. The words it shows are the app's, English when it gives none,
so that each platform's study pane shows the same thing for the same tap.

### The module list

`eb_library_open(sword_folder, usfm_folder, index_folder?)` reads every conf in `mods.d` and every USFM Bible folder.
Before each call it checks whether the confs changed (`Library::is_current`) and reads them again if so, so another
process or the installer can change the folder safely.

### Installing from a repository

```
eb_installer_open(dir, config, fetcher)
                                    sources from dir's sources.json, or at first the configuration's (the app's JSON, or ebfetch's)
eb_installer_refresh_sources()      the configuration's lists (CrossWire's master list) → sources not there yet, added
eb_installer_refresh(source)        mods.d.tar.gz → the confs, kept under dir, a folder per source
eb_installer_offered(source, lib)   by kind and language, each module against the installed one: new, updated, older, same
eb_installer_install(module, ...)   refused before fetching if ebsword can't read it
                                    → packages/<Module>.zip, or the folder listing and each file
                                    → ebmodules installs it (older copy replaced, the user's key kept)
```

Each URL goes through the app's fetcher. Its `fetch` runs on the calling thread, passes the body back through
`eb_fetch_append` (all at once or as it arrives), reports progress with `eb_fetch_progress` and checks
`eb_fetch_cancelled`. A source of USFM Bibles (`eb_installer_usfm_*`) works the same way: a CSV catalogue, then a zip
unpacked into the USFM folder with an `ebible.json` record. The first time `ebiblia` opens the Bible it keeps it compact
(§4): each book gzipped, with a summary that opens it without reading its books.

### Search

```
eb_library_build_index(lib, "KJV", progress)
   each chapter: ebsword reads → ebtext parses → search_items → IndexBuilder.add_verses → write the stamp
eb_library_search(lib, "KJV", "faith love", how, range)
   stamp current? → open the index (cached) → query::parse → terms → Tantivy → hits in the module's order → eb_table
eb_library_search_marks(lib, "KJV", "1Cor", 13, options, "faith love", how)
   the chapter parsed → query::parse → the same terms looked for in its verses' words → moved to where present puts them
```

A search is what the reader typed and the choices they made, never a query the app writes; `ebsearch::query` is the one
reading of it, so what is marked is what was found.

What a "verse" is in the index: a bridge is one document; a canonical psalm title is its own document, flagged as a
title; a repeated or linked entry is one document at its first verse. Headings, notes and markers are not indexed.
Possessives are also indexed as their root word, and Strong's numbers on unrendered words are indexed. The index
keeps each word's verses and places (for phrases) and each Strong's number once, with no ranking data and nothing
stored, to keep it small on a phone.

## 4. On the device

| What | Where | Written by |
|---|---|---|
| SWORD confs | `<sword>/mods.d/*.conf` | ebmodules |
| SWORD module data | `<sword>/<DataPath>` (for example `modules/texts/ztext/<name>/`) | ebmodules |
| A module's index | `<module data folder>/ebiblia-index/<name>/` and `<name>.stamp` | `ebiblia` |
| A USFM Bible | `<usfm>/<id>/`: the book files and `ebible.json` | ebmodules |
| A USFM Bible kept compact | `<usfm>/<id>/`: each book gzipped (`*.usfm.gz`) and `ebiblia-books.txt` | `ebiblia`, when it first opens the Bible (`usfm::Bible::compact`); its index is rebuilt once after, as its files changed |
| A USFM Bible's index | `<usfm>/<id>/ebiblia-index/<id>/` and its stamp | `ebiblia` |
| Indexes in a folder the app names | `<index>/sword/<name>/`, `<index>/usfm/<name>/` | `ebiblia` |
| The sources | `<installer dir>/sources.json` (an older version's `InstallMgr.conf` is read once, when it is not there) | ebfetch |
| A source's offered confs | `<installer dir>/<source id>/mods.d/` | ebfetch |
| A USFM source's catalogue | `<installer dir>/catalogue-<source id>.csv` | ebfetch |
| The bookmarks | the file the app names (PocketSword's `EBBookmarks.json`); one that cannot be read is kept as `<name>-unreadable.json` | ebuserdata |
| The history | the file the app names (`EBHistory.json` in PocketSword, which kept it in its settings before); as the bookmarks | ebuserdata |
| The reading progress | the file the app names (PocketSword's `EBReadingProgress.json`); as the bookmarks | ebuserdata |

A cipher key is kept in the module's conf (`CipherKey=`), as SWORD keeps it. Deciphered text is never written.

An index's stamp lists the module's files with their sizes and times, and `ebsearch::FORMAT`. A stamp that doesn't
match means no index (`EB_ERR_NO_INDEX`) and the app builds it again. An index lives in its module's folder, so
removing or replacing the module removes it.

## 5. Encoded text

The reader's texts cross from Rust to Swift and Kotlin as **encoded text**: a `ScriptureText` laid out as bytes and read
in place. `ebtext::encoded` writes it; eBiblia's own readers (`Apple/Sources/eBiblia/EbEncodedText.swift`,
`Android/.../EbEncodedText.kt`) read it into `EbScriptureText`, field for field, which keeps the bytes. It is also what
the text's rules take (`eb_text_*`, §6), handed back with each call. ScriptureViewer 0.6.0's `ScriptureText(encoded:)`
reads it too, until ScriptureViewer moves onto eBiblia's model. This is version 2.

**Layout.** Little-endian. Every section starts at a multiple of 8 from the start.

- **Header** (16 bytes): `EBTX`; the version (u16, 2); flags (u16, 0); the number of sections (u32); 0 (u32). Then the
  section table: for each section its id, offset and length in bytes (three u32).
- **TEXT** (1): the text in UTF-16LE. Every offset and length elsewhere counts UTF-16 units of it.
- **SPANS** (2): the count (u32), then four columns of that many: `start` (u32), `length` (u32), `value` (u32), `kind`
  (u16):

  | Kind | Span | Value |
  |---|---|---|
  | 1 | a paragraph role | its name, a string: USFM 3's paragraph marker (`q2`, `pi1`, `s1`; `ParagraphRole::name`) |
  | 2 | a verse number | the verse |
  | 3, 4, 5, 6, 12 | red letter, small capitals, bold, italic, the divine name | 0 |
  | 7 | a Strong's number marker | a number of LEX |
  | 8 | a morphology marker | a code of LEX |
  | 9 | a word with lexical data | a datum of LEX |
  | 10 | a footnote's marker | its id, a string |
  | 11 | a link | its target, a string |
  | 13 | superscript | 0 |
  | 14 | ruby | its gloss, a string |

- **VERSES** (3): the count, then per verse five u32: the verse, its start and length, the last verse of a bridge (0 for
  none), its label (a string, or none).
- **NOTES** (4): the count, then per note five u32: its id and text (strings); its kind (0 a footnote, 1 a cross
  reference); its references, a range of REFS (first, count).
- **WORDS** (5): the count, then per word four u32: the verse, the word's index in it, its start and length.
- **STRINGS** (6): the count (u32); where each string starts and where the last ends (count + 1 u32, byte offsets into
  the blob); the UTF-8 blob. Each distinct string is stored once and named by its index.
- **LEX** (7): four counts (u32: numbers, codes, data, list); the Strong's numbers, three u32 each (the language: 0 none,
  1 Greek, 2 Hebrew; the number; the suffix, a string or none); the morphology codes, four u32 each (the scheme: 0
  another, named by the next field, 1 Robinson, 2 OSHM, 3 Packard, 4 Strong's tense numbers, 5 unfoldingWord; the other
  scheme's name, a string or none; the code, a string; the language, a string or none); the words' data, six u32 each
  (its numbers, its codes and its unrecognised tokens, each a range of the list); the list (u32 indexes and strings).
- **REFS** (8): the count, then that many strings: the notes' references.
- **IDENTITY** (9), when the text has one: four u32: the work, the versification and the book (strings), and the chapter
  (none for none).

"None" is `u32::MAX` (`encoded::NONE`).

**Changing it.** A reader skips a section it doesn't know, draws a span of a kind it doesn't know as plain text, and a
role it doesn't know as an ordinary paragraph, so a new section, span kind or role keeps the version. Changing what is already there raises the version; a reader refuses a
version it doesn't know. The encoder, eBiblia's two readers and ScriptureViewer's decoder change together, with the
version in all.

**Checked by** `encoded`'s round trip on every fixture (`cargo test`); eBiblia's readers in Swift and on the JVM
(`tools/test_bindings.sh`): every text of the fixture modules and the provider's example, read and written back as JSON,
must be the library's JSON of the same bytes, and encoded again, the same bytes; ScriptureViewer's decoder on fixtures the library
writes (`examples/encoded_fixtures.rs`), in Swift and in Kotlin; over the corpus, every chapter and entry's round trip,
in `tests/corpus.rs`; and `parity_decoder.sh`: every chapter and entry of the corpus, for four sets of options,
encoded here and decoded by ScriptureViewer, must dump the same as ebtext's own text.

## 6. The C interface (`crates/ebiblia/include/ebiblia.h`)

The header is the contract; each function's comment there is authoritative. In outline:

- **Handles.** `eb_library_*` take a library handle; `eb_installer_*` an installer handle holding the app's
  `eb_fetcher` (`fetch`, `size`, `release`); `eb_bookmarks_*`, `eb_history_*` and `eb_reading_progress_*` the open record. Versification calls need no handle. The locale is passed in each call:
  there is no process-wide state. A book's name crosses in one form, the one shown ("3 John"), in the locale and in
  English; SWORD's spelling ("III John") is understood and never given.
- **Results.** A status (`EB_OK` or a negative `EB_ERR_*`) and an `eb_buffer` the library owns, freed with
  `eb_buffer_free`. Small results are JSON (camelCase keys). The bulky ones are an `eb_table` (u32 cells row by row,
  then the UTF-8 text they point into; columns `EB_CHAPTER_*`, `EB_KEY_*`, `EB_VERSE_*`, `EB_HIT_*`, `EB_MARK_*`,
  `EB_BLOCK_*`): a chapter, a dictionary's keys, a chapter's verse texts, search hits, a search's marks, and a text's
  paragraphs with a style sheet's rules, which is asked each time a text is shown (a double is two cells, its bits). The reader's texts are encoded text (§5), the options
  `EB_OPTION_*` bits; so are a text made from JSON, one with a heading put above and a detail pane's sections made one. A failure is `{"error", "message"}`, a download's also `swordCode` and `httpStatus`.
- **The text's rules.** `eb_text_*` take a text's encoded bytes as a pointer and a length (a detail pane's sections, an
  array of each) and read them with `encoded::decode`; they keep nothing, so there is no handle to free and any thread
  may call. A tap's target, a copy, highlights and blocks are JSON; a style sheet crosses as JSON, once per chapter
  shown or theme changed (`eb_style_sheet_classic` gives PocketSword's). Bytes that are not encoded text are
  `EB_ERR_ARGUMENT`. Through JNI the bytes are a `byte[]`, copied for the call.
- **Errors.** `EB_ERR_ARGUMENT`, `NOT_FOUND`, `LOCKED`, `WRONG_KEY`, `UNSUPPORTED`, `IO`, `CANCELLED`, `FETCH`,
  `CORRUPT`, `NO_INDEX`, and `PANIC`: every call catches panics, so nothing unwinds into C (the `ship` profile keeps
  `panic = unwind` for this).
- **Threads.** Any handle from any thread, several at once. Each open module has its own lock; install, remove and
  setting a key use a separate `Library` over the same folders, one at a time; index building has its own reader. So no
  long operation blocks reading. Long calls run on the calling thread, with progress and cancelling.
- **Kept in step** by `tests/header.rs`: every export declared and nothing else exported; every constant (Kotlin's `Eb`
  too) and struct size; a Kotlin `external fun` for every C call, matching a JNI export; the header compiles as C and
  C++.

## 7. Invariants

Don't break these without the owner's agreement.

1. **Reading is byte for byte what SWORD returns**, entry preparation and decoding included. Each deliberate departure
   is marked **Quirk** in `SWORD-FORMAT.md`, with its reason.
2. **Confs and the module list match SWORD 1.9**, edge cases included. The only departures are where SWORD would harm
   the app: every module is listed; install replaces the old copy; remove takes only the module's own section and files.
3. **The reader's text and the search's are one parse.** `ebtext` is the only parser; the search indexes the words the
   reader shows. Its reading of the fixtures and the corpus is the accepted one (§8): a change to it is deliberate,
   reviewed and saved, with its reason in ebtext's README.
4. **What eBiblia can't read is refused at install, with the reason, before anything is downloaded**: LZSS, the `*4`
   drivers, RawFiles, modules with their own `v11n.xml`, general books (RawGenBook). Such modules already installed are
   still listed and can be removed.
5. **An index is rebuilt when what it was built from changes.** A change to analysis, the schema, what is indexed or
   ebtext's output bumps `ebsearch::FORMAT`.
6. **No TLS or HTTP code in the apps' builds.** The app does the HTTP. ebfetch's `curl` feature is for the command line
   and the weekly tests only.
7. **Pure Rust, no C toolchain for the phones.** zip, bzip2 and xz are pure Rust; Tantivy is built without zstd.
8. **No module text that isn't freely redistributable is committed.**
9. **Clean-room.** New code is written from `SWORD-FORMAT.md`, published descriptions and SWORD's observed output, never
   from SWORD's or rsword's source. Data (versification tables, locales) is generated, with a note of where it came from.
10. **A reader's records are never lost.** A change to the bookmarks, the history or the reading progress is written whole beside
   its file, then moved over it; a newer version's file is not written over; one that is not of its kind is kept; one
   that cannot be read now fails the open.

## 8. How it is checked

Each layer against an oracle where there is one, not against our own expectations. The parsed text has none: it is
checked against its accepted reading (below).

The corpus is the separate, private `eBiblia-Corpus` repository: real SWORD modules and USFM Bibles (`modules/`),
PocketSword's bundled modules (`bundled/`), the repositories' confs (`repositories/`), fixed copies of the parts of
crosswire.org and ebible.org the fetch comparisons use (`web/`), and each module's readings saved beside it
(`expected/`): SWORD's (`parity_corpus.sh --save`) and ebtext's accepted reading (`EBTEXT_SAVE=1`, below). The tests and the scripts find it at
`EBIBLIA_CORPUS`, or beside this repository (`../eBiblia-Corpus`); without it, the tests that need it skip.

| Layer | Oracle | Every push (offline) | Locally (needs the oracle and the corpus) |
|---|---|---|---|
| Reading (`ebsword`) | SWORD 1.9 | `tests/fixtures.rs`: 13 fixture modules and SWORD's reading; with the corpus, `tests/corpus.rs`: every corpus module and SWORD's saved reading | `parity_corpus.sh` |
| Confs, module list | SWORD 1.9; SwordKit's C layer | `tests/sword.rs` | `parity_library.sh`, `tools/parity_swordkit.sh` |
| Versification, references | SWORD 1.9; SwordKit's C layer | `tests/sword.rs`: references, and every book's names in every locale; with the corpus, ebtext's `tests/corpus.rs`: every reference its USFM Bibles make | `parity_names.sh`, `parity_refs.sh`, `tools/parity_swordkit.sh` |
| Downloads | SwordKit's install manager; the apps' eBible.org code | `tests/installer.rs`, `tests/usfm.rs` | `tools/parity_fetch.sh`, `tools/parity_usfm.sh` (on the corpus's `web/`); weekly `tests/network.rs` |
| Parsed text (`ebtext`) | its accepted reading (below); SWORD's stripped text | `tests/fixtures.rs`; with the corpus, `tests/corpus.rs`: every corpus module and USFM Bible and its saved reading, and the encoded round trip | `parity_stripped.sh` |
| The text's rules (`ebtext`) | ScriptureViewer 0.6.0's model, its answers saved (below) | `tests/rules.rs`: the Swift tests' cases, and every fixture held to the rules; with the corpus, `tests/corpus.rs`: every text the apps get and the Swift's saved answers | `tools/save_rules.sh --check` (the Swift's answers again) |
| The encoded text | ScriptureViewer's decoder | `encoded`'s round trip; ScriptureViewer's decoder tests on the fixtures the library writes | `parity_decoder.sh` (the working copy, or `--tag` the release the apps pin); eBiblia's readers' round trips, `tools/test_bindings.sh` |
| Search | SWORD's search without an index | `tests/search.rs` | `parity_search.sh` |
| The reader's records (`ebuserdata`) | the bookmarks' file PocketSword wrote before eBiblia kept it, and its earlier days-read file, the same on both platforms; the cases of its Swift tests | `tests/bookmarks.rs`, `tests/history.rs`, `tests/reading_progress.rs` | |
| C interface | the crates | `tests/ffi.rs`, `tests/header.rs`; with the corpus, `tests/corpus.rs`: every dictionary's shown keys find their own entries, and every reading plan's days | |
| Swift, Kotlin | the C interface | | `tools/test_bindings.sh`, `tools/run_android_tests.sh` |

**The parsed text's accepted reading.** No other program parses modules as ebtext does, so its reading of the fixtures
(`tests/fixtures/*.dump`) and of every chapter and entry of the corpus (`expected/*.text.gz`) is saved and is the
reference: the tests fail on any difference from it. A change to it is deliberate: `tools/make_fixtures.sh`, or
`EBTEXT_SAVE=1` with `tests/corpus.rs`, saves the new reading; its diff is reviewed, and the change and its reason are
recorded in ebtext's README. A difference no one meant is a bug. The reading came from ScriptureViewer 0.3.3's parsers,
which ebtext ports: it matched 0.3.3 run unchanged over the whole corpus, and the detail added since (ebtext's README)
was checked to differ from 0.3.3 in nothing else, and inspected drawn by ScriptureViewer, before it was saved.

**The rules' accepted reading.** ebtext's rules (taps, copying, highlights, validation, the JSON form, the style sheet's
blocks, a heading prepended, a detail pane's text, a verse's range) were ScriptureViewer 0.6.0's, in Swift, and its
answers over the corpus were saved before they were ported (`tools/save_rules.sh`, `tools/rules_probe.swift`): for every
text the apps get (every chapter and entry for four sets of the reader's options, and each chapter's first verse quoted),
a hash of each rule's dump, `expected/*.rules.gz` beside the parsed text's. `tests/corpus.rs` holds ebtext's answers to
them as it holds the parsed text; a change to them is saved, reviewed and recorded as that is. Where ebtext answers
otherwise than the Swift on purpose, ebtext's README says why.

The commands are in `CLAUDE.md`. CI runs `cargo test`, `fmt` and `clippy` on Linux on every push.

## 9. Making changes

"Fixtures" means a small module made with SWORD's tools and SWORD's saved reading of it, in the crate's
`tests/fixtures`.

**Read a new kind of module** (a compression, a driver):
1. `ebsword`: `src/blocks.rs` for a compression, `src/verses.rs` or `src/lex.rs` for a driver.
2. `ebmodules` `src/module.rs`: mark it supported in `Module::support` (ebsword's agreement test fails until both match).
3. `SWORD-FORMAT.md`: describe it, in the same change.
4. A fixture with `crates/ebsword/tools/make_fixtures.sh`; then `parity_corpus.sh`.

**Change how confs or the module list are read:** `ebmodules` (`src/conf.rs`, `src/library.rs`, `src/module.rs`) and
`SWORD-FORMAT.md` §1–2; run `parity_library.sh` and `tools/parity_swordkit.sh`.

**Add a download source** of a format the library reads: an entry in `crates/ebfetch/sources.json`, or in the app's own
configuration; no code.

**Add a format of source:** a variant of `Offers` in `ebfetch`'s `src/sources.rs` and a module beside `src/usfm.rs`, reaching the network only through `Fetch` and
installing through `ebmodules`; offline tests serving it from a folder (`FolderFetch`) and a case in `tests/network.rs`;
then a C call (below).

**Add a C call:**
1. The function in the right `crates/ebiblia/src/*.rs`, inside `src/lib.rs`'s panic catch and error handling.
2. Its declaration and contract comment in `include/ebiblia.h`.
3. The Kotlin `external fun` in `EbNative.kt` and the JNI export in `src/jni.rs`.
4. The Swift and Kotlin wrappers (`EbLibrary`, `EbInstallManager`, `EbVersification`, `EbBookmarks`, `EbHistory`, `EbReadingProgress`, or for a rule of
   the text `EbScriptureText`), and `API.md`.
5. Tests in `tests/ffi.rs`, `EbLibraryTests` (Swift) and `EbLibraryTest` (Kotlin), or `EbScriptureTextTests` and
   `EbScriptureTextTest`. `tests/header.rs` fails until 2
   and 3 agree. A new JSON field is backward compatible; a new table column changes the constants in all three places.

**Change how text is parsed or presented:** `ebtext` (`src/`, `src/present.rs`, `src/transforms.rs`); add or change a
fixture for it; run `cargo test`. Where the reading changes on purpose, save it (`tools/make_fixtures.sh`; with the
corpus, `EBTEXT_SAVE=1 cargo test --release -p ebtext --test corpus`), review the diff, and record the change and its
reason in ebtext's README; any other change is a bug. If the indexed text changes, bump `ebsearch::FORMAT`.

**Change the encoded text:** `ebtext::encoded`, §5, eBiblia's two readers (`EbEncodedText.swift`, `EbEncodedText.kt`)
and ScriptureViewer's decoder together, raising the version for any change to what is there; run `tools/test_bindings.sh`; remake ScriptureViewer's fixtures (`examples/encoded_fixtures.rs`) and run its tests, then
`parity_decoder.sh` against its working copy. The apps pin both exactly; before a release, run it with `--tag` for the
ScriptureViewer release they pin.

**Change a record's file (the bookmarks, the history, the reading progress):** its module in `ebuserdata` and the crate's README,
"The files". A field an older app can leave out keeps the version; anything else raises it, and older apps then leave the
file alone.

**Change the search:** `ebsearch` (`src/analysis.rs`, `src/index.rs`, `src/query.rs`, `src/marks.rs`); bump `FORMAT` if the stored
index changes; run `tests/search.rs`, `tests/corpus.rs` and `parity_search.sh`. How a word is matched is in two places that
must agree: `SearchIndex::query` and `marks::find`.

**Add a dependency:** permissive (MIT, BSD, Zlib, Apache-2.0), preferably pure Rust; record it in the crate's
`THIRD_PARTY_LICENSES.md`.

**Release:** 
Set the version in crates/ebiblia/Cargo.toml and CLAUDE.md's Status
e.g.
```
sed -i '' 's/^version = "0.6.0"/version = "0.7.0"/' crates/ebiblia/Cargo.toml
sed -i '' 's/^Version 0.6.0 /Version 0.7.0 /' CLAUDE.md
```

cargo test --release
cargo fmt --check && cargo clippy --all-targets -- -D warnings
tools/test_bindings.sh
```
commit and push
```
git add crates/ebiblia/Cargo.toml Cargo.lock CLAUDE.md
git commit -m "Version 0.7.0"
git push
```
run `release.yml`
```
gh workflow run release.yml 
```

It builds with `tools/build_apple.sh` and `tools/build_android.sh` (the `ship` profile, fat LTO), publishes the XCFramework and the Android Maven zip on GitHub, and commits the URL and checksum in `Package.swift`, tagged with the version. 

pull the workflow's commit of Package.swift and BUILD-INFO.json
```
git pull 
```

## 10. Known limits

- General books (RawGenBook), modules with their own `v11n.xml`, the `*4` drivers, RawFiles and LZSS are not read.
- Search needs an index, and matches whole words or prefixes, never text inside a word.
- Speed has been measured on a Mac, the iOS simulator and the Android emulator, not yet on phones.
