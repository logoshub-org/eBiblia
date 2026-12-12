# ebsearch

The search. An index per Bible or commentary, built once on the device, of each verse's words and Strong's numbers as
the reader shows them (`ebtext`), searched for what the reader typed, taken as they chose. On Tantivy (MIT, pure Rust,
without zstd).

## What it does

- **Building** (`IndexBuilder`): a document per verse or bridge, with its words, Strong's numbers, book, chapter and
  verse. A canonical psalm title is its own document; a repeated or linked entry is one document at its first verse;
  headings, notes and markers are not indexed. SWORD modules are given chapter by chapter (`add_chapter`); a USFM Bible
  is indexed from its folder (`index_usfm`). The index records its format (`FORMAT`); one in another format is built
  again.
- **Small**, as it is kept on a phone beside the module: each word with its verses and its places in them, so a
  phrase is answered from the index alone, without reading chapters; each Strong's number once with its verses (a bare
  query, "430", looks in either language); no counts or lengths for ranking (hits are unranked, in the module's order);
  nothing stored (a hit's book OSIS id is read from its column). The KJV with Strong's takes 2.4 MB, the BSB 2.3, the
  LXX 2.6, the TSK 3.4; the KJV's "the LORD" is answered in about a millisecond on a Mac.
- **Words** (`analysis`): the reader's words, lower-cased, accents and points folded, so "λογος" finds "λόγος" and
  unpointed Hebrew finds pointed. A possessive is also indexed as its word ("love’s" is found by "love"), and is found
  whichever apostrophe is typed.
- **Strong's numbers** from the whole parse, including markers on words the translation doesn't render.
- **A search** (`Search`): what was typed; all its words, any, or one phrase; each a word's beginning or not; Strong's
  numbers or not. What is typed may say more: a phrase in quotes, `word*` for a word's beginning, `&&` or `AND`, `||` or
  `OR`, parentheses, `lemma:G26`. A Strong's number matches without leading zeros or a sense letter.
- **Marks** (`marks`): where the words a search finds are in a chapter as the reader sees it, matched as the index matches
  them.
- **Ranges** (`Range`): all, Old Testament, New Testament, one book. Hits in the module's order, each verse once.
- **Scripts without spaces** (Thai, Lao, Khmer, Myanmar, Tibetan, Japanese kana, …): a word is looked for inside the
  runs between spaces.
- **"Did you mean …?"**: `suggestions(search, limit)` gives the closest indexed words for each word the index lacks;
  `did_you_mean(search)` what was typed with them put in.

## Checked

On every push, `tests/search.rs`: ebsword's KJV fixture and ebtext's USFM sample indexed and searched (words, all,
any, phrases, prefixes, Strong's numbers, ranges, order, titles, headings not found, an index reopened, one in another
format refused; marks with the reader's options off and on). With the corpus here, `tests/corpus.rs`: in every chapter of
its Bibles and commentaries, the words marks are looked for among are the indexed ones, and one of them is marked. Locally, `tools/parity_search.sh`: 47 Bibles and commentaries, 385 queries each, against SWORD's
search without an index, every difference sorted by rule (SWORD matches inside words and reads notes and headings; the
index folds accents). A whole Bible indexes in about a second on a Mac, into about 2.5 MB; queries take milliseconds.

## Layout

| Path | What |
|---|---|
| `src/lib.rs` | `index_usfm` |
| `src/index.rs` | `IndexBuilder`, `SearchIndex`, `Range`, `Hit`, the schema, `FORMAT` |
| `src/analysis.rs` | The words, folded; Tantivy's tokenizer |
| `src/query.rs` | `Search`, and what was typed read into terms |
| `src/marks.rs` | A search's words in a chapter |
| `examples/search.rs` | A module or USFM Bible indexed, timed and searched |
| `tests/search.rs`, `tests/corpus.rs` | The fixtures indexed and searched; the corpus's chapters marked |
| `tools/parity_search.sh`, `tools/compare_search.py` | Against SWORD's search, the differences sorted (in `target/searchparity`) |

## Commands

```
cargo test --release -p ebsearch
cargo run --release -p ebsearch --example search -- <module root> <conf> <index folder> [query ...]
cargo run --release -p ebsearch --example search -- --usfm <folder> <index folder> [--range ot|nt|<book>] [query ...]
crates/ebsearch/tools/parity_search.sh   # against SWORD's search (needs ~/source/SwordKit, ~/swordbuild)
```
