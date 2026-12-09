# ebtext

The parsers. A module's markup (OSIS, GBF, ThML, TEI, plain) and a USFM Bible's books are parsed once into a
`ParsedText`, presented for the reader's options and encoded for ScriptureViewer (`docs/ARCHITECTURE.md` §5). The search
indexes the words of the same parse, so a search finds what the reader shows. It depends only on `ebversification`.

A port of ScriptureViewer 0.3.3's parsers (Logos Hub's own, MPL-2.0; this port is Apache-2.0): the tokenizer, the
builder, each format, the model, `TextTransforms` and the reader's options. What only draws (styling, taps, copying,
highlights) stays in ScriptureViewer. The Unicode classes the parsers ask about are tables generated from Swift's own
data (`tools/gen_unicode.swift`), so a character is classed as ScriptureViewer classes it.

## What it does

- **`parse_chapter`**: a chapter's entries, repeated and empty entries left out as the reader leaves them out, then
  OSIS, GBF, ThML or plain by the conf's `SourceType`. One entry on its own (`osis::parse`, `gbf::parse`, …) for
  dictionaries.
- **USFM Bibles** (`usfm::Bible::open`): the books by their `\id` in Paratext's order, each book's chapters, the Bible's
  versification (`Settings.xml`, a `.vrs` file, or the best fit of Paratext's systems) and its features.
- **`present(&Presentation)`**: the text for a set of options (headings, notes, Strong's, red letter, accents and
  points taken out, …); `Presentation::for_options` takes the `EB_OPTION_*` bits. Offsets are UTF-16 units.
- **`entry_text`**, **`quoted_verse`**: a dictionary's entry as the study pages show it; one verse quoted on its own.
- **`verse_texts`**, **`search_items`**: a chapter's verses as words and Strong's numbers, for the index and result
  rows. A canonical psalm title is its own item; a repeated or linked entry is one item, at its first verse.
- **`encoded`**: a `ScriptureText` as bytes, version 1, and a decoder for the tests.
- **`dump`**: the model a line per item, for the comparisons.

## Departures from ScriptureViewer 0.3.3

None. A deliberate change from 0.3.3's text is recorded here with its reason; any other difference is a bug.

## Checked

On every push, `tests/scripture_viewer.rs`: the fixtures read as ScriptureViewer read them, byte for byte, and the
encoded text's round trip. With the corpus (eBiblia-Corpus, at `EBIBLIA_CORPUS` or beside the repository),
`tests/corpus.rs`: every chapter and entry of its modules, bundled modules and USFM Bibles (its folders and its copy of
eBible.org's zips) against ScriptureViewer's reading saved in it, a hash of each chapter's dump. Locally:

- `tools/parity_text.sh`: the same against ScriptureViewer 0.3.3 run unchanged, all the same, showing any difference in
  full; `--save` keeps ScriptureViewer's reading in the corpus for `tests/corpus.rs`.
- `tools/parity_encoded.sh`: the same works for four sets of options, encoded here and decoded by ScriptureViewer
  0.4.0, against 0.3.3's own parse and presentation: all the same.
- `tools/parity_stripped.sh`: every verse against SWORD's stripped text; the differences are sorted in
  `docs/SWORD-FORMAT.md` §10b.

The comparisons leave their work in `target/textparity`.

## Layout

| Path | What |
|---|---|
| `src/lib.rs` | `parse_chapter`, `entry_text`, `quoted_verse`, `verse_texts`, `search_items`; source types |
| `src/model.rs` | The model: `ScriptureText`, spans, verses, words, notes, gates, `ParsedText`; Strong's and morphology |
| `src/present.rs` | `ParsedText::present`, `Presentation`, `Presentation::for_options` |
| `src/transforms.rs` | Greek accents, Hebrew points and cantillation taken out |
| `src/encoded.rs` | Encoded text: the encoder, and a decoder for the tests |
| `src/markup.rs`, `src/builder.rs` | The tokenizer (OSIS, ThML, TEI); the shared builder |
| `src/osis.rs`, `src/gbf.rs`, `src/thml.rs`, `src/tei.rs`, `src/plain.rs`, `src/usfm.rs` | The formats |
| `src/unicode.rs`, `src/unicode_tables.rs` | The Unicode classes; the tables, generated |
| `src/dump.rs` | The model written out |
| `examples/text_parity.rs`, `examples/encoded_parity.rs` | A module dumped or encoded, for the comparisons |
| `examples/encoded_fixtures.rs` | ScriptureViewer's encoded fixtures |
| `tests/scripture_viewer.rs`, `tests/support`, `tests/fixtures` | The fixtures and ScriptureViewer's reading (`.sv`) |
| `tests/corpus.rs` | Every corpus module and USFM Bible against ScriptureViewer's reading saved in the corpus |
| `tools/text_probe.swift`, `tools/encoded_probe.swift` | ScriptureViewer's side of the comparisons |
| `tools/parity_*.sh`, `tools/sort_stripped.py`, `tools/make_fixtures.sh` | The comparisons and the fixtures |

## Commands

```
cargo test --release -p ebtext
crates/ebtext/tools/parity_text.sh        # against ScriptureViewer 0.3.3 (needs swiftc, ~/source/ScriptureViewer)
crates/ebtext/tools/parity_text.sh --save # the same, keeping ScriptureViewer's reading in the corpus
crates/ebtext/tools/parity_encoded.sh     # the reader's text, encoded (after parity_text.sh)
crates/ebtext/tools/parity_stripped.sh    # against SWORD's stripped text (needs ~/source/SwordKit, ~/swordbuild)
crates/ebtext/tools/make_fixtures.sh      # remake the fixtures' expected readings with ScriptureViewer 0.3.3
cargo run --release -p ebtext --example encoded_fixtures -- ~/source/ScriptureViewer   # remake ScriptureViewer's encoded fixtures
swift crates/ebtext/tools/gen_unicode.swift > crates/ebtext/src/unicode_tables.rs      # the Unicode tables
```
