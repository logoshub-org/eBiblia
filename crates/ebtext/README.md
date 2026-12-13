# ebtext

The parsers. A module's markup (OSIS, GBF, ThML, TEI, plain) and a USFM Bible's books are parsed once into a
`ParsedText`, presented for the reader's options and encoded for ScriptureViewer (`docs/ARCHITECTURE.md` §5). The search
indexes the words of the same parse, so a search finds what the reader shows. It depends only on `ebversification`.

A port of ScriptureViewer 0.3.3's parsers (Logos Hub's own, MPL-2.0; this port is Apache-2.0): the tokenizer, the
builder, each format, the model, `TextTransforms` and the reader's options. Beside them, the text's rules, ported from
ScriptureViewer 0.6.0's model (eBiblia's route for ScriptureViewer, in which its model is kept here once and the viewers
draw it): where a tap lands, what a copy gives, which ranges a highlight paints, what validation finds, the JSON form,
the style sheet and a detail pane's text. Only drawing stays in ScriptureViewer. The Unicode classes the parsers ask about are tables generated from Swift's own
data (`tools/gen_unicode.swift`), so a character is classed as ScriptureViewer classes it.

## What it does

- **`parse_chapter`**: a chapter's entries, repeated and empty entries left out as the reader leaves them out, then
  OSIS, GBF, ThML or plain by the conf's `SourceType`. One entry on its own (`osis::parse`, `gbf::parse`, …) for
  dictionaries.
- **USFM Bibles** (`usfm::Bible::open`): the books by their `\id`, in the order of the numbers
  their files' names begin with (the order of `ebversification::UsfmBook` when a file has none), each book's chapters, the
  versification its verses are nearest to (or the one chosen for it) and its features. A book file
  is read plain (`.usfm`, `.sfm`) or gzipped (`.usfm.gz`, `.sfm.gz`). `usfm::Bible::compact` keeps a folder as eBiblia
  stores it: each book gzipped, and a summary (`ebiblia-books.txt`: the files and their sizes, each book's names,
  chapters and last verses, the features) that opens it without reading its books, used only while the folder's book
  files are exactly the ones it lists.
- **`present(&Presentation)`**: the text for a set of options (headings, notes, Strong's, red letter, accents and
  points taken out, …); `Presentation::for_options` takes the `EB_OPTION_*` bits. Offsets are UTF-16 units.
- **`entry_text`**, **`quoted_verse`**: a dictionary's entry as the study pages show it; one verse quoted on its own.
- **`verse_texts`**, **`search_items`**: a chapter's verses as words and Strong's numbers, for the index and result
  rows. A canonical psalm title is its own item; a repeated or linked entry is one item, at its first verse.
- **`encoded`**: a `ScriptureText` as bytes, version 2; `decode`, the whole text read back; `block_spans`, the
  paragraph spans alone, read in place, for a chapter's paragraphs each time it is shown.
- **`dump`**: the model a line per item, for the checks.

The text's rules, each a method or a function over a `ScriptureText` (offsets are UTF-16 units):

- **`tap_target`** (`tap`; `TapFinder` for many taps on one text): what lies at an offset, a `TapTarget` with an open
  kind (`tap::kind`), a key, what else the markup said and where (`TapContext`: the verse, the word, the passage). A
  marker wins over a link, a link over a verse number, a verse number over a word; then the shortest; then the first.
- **`copied_range`**, **`copied_verse`** (`copying`): text as copied, markers and word joiners left out, verse numbers
  set apart, and which verses it touches.
- **`resolve`** (`highlight`): highlights (a verse, or a range) as the ranges to paint.
- **`validation_problems`** (`validation`): what in a text breaks the model's rules, for a provider to check.
- **`to_json`**, **`from_json`** (`json`): the text as JSON, the form a provider that does not write encoded text
  gives.
- **`StyleSheet`** (`style`): each role's look and the raised runs', the classic sheet, `block` for a role,
  `resolve_blocks` for a chapter's paragraphs (`resolve_block_spans` over its paragraph spans alone), the sheet as JSON.
- **`prepending_heading`**, **`verse_range_containing`**, **`reference`**, **`anchor`**, and **`DetailContent::combined`**
  (`detail`): a heading above an entry, a verse's range, a word's durable name, a detail pane's sections as one text.

## Departures from ScriptureViewer 0.3.3

A deliberate change from 0.3.3's text, or from the accepted reading since, is recorded here with its reason; any other
difference is a bug.

- **The paragraph roles are USFM 3's paragraph markers** (USFM 3.0.11), so a reader can tell them apart:
  `ParagraphRole` has every body paragraph (`m`, `pi1`–`pi3`, `mi`, `pc`, `pr`, `po`, `cls`, `pm…`, `ph1`–`ph3`,
  `lit`), every level of title, heading, poetry and list (`mt1`–`mt4`, `ms1`–`ms3`, `s1`–`s4`, `q1`–`q4`, `qm1`–`qm3`,
  `li1`–`li4`, `lim1`–`lim4`), and the introduction's own (`imt…`, `is1`–`is2`, `iot`, `ipi`, `im`, `iq1`–`iq3`,
  `io1`–`io4`, …). 0.3.3 had 19 roles: these paragraphs had none or shared one, and levels stopped at `s2`, `q4`, `li2`.
  A numbered marker's role carries its number (`\s` is `s1`, `mt` is `mt1`); a level past the last clamps. An ordinary
  paragraph (`\p`, OSIS `<p>`) still has no role. ThML's `h4`–`h6` are `s3`, `s4`.
- **Bold italic** (`\bdit`) is a bold span and an italic span (0.3.3: bold). **Superscript** (`\sup`, OSIS
  `<hi type="super">`, ThML `<sup>`) and **ruby** (`\rb`, its `gloss`) are spans (0.3.3: plain text).
- **What is not for publication is hidden**: `\restore`, `\pubinfo`, `\pro` (0.3.3 showed their text).
- **A character style's attributes are not text**, whatever the style (`\pn Abram|x-id="7"\pn*`); 0.3.3 split them
  off only for `\w`, `\ref` and `\jmp`.
- **USFM 3's other paragraph markers are paragraphs**: `ps`, `psi`, `phi`, `k1`, `k2`, the peripherals' divisions
  (`pub`, `pref`, `intro`, `conc`, `glo`, `idx`, `maps`, `cov`, `spine`), `erq`, `erqe`, and the section endings
  `mse`, `s1e`–`s4e`, `ms2e`, `ms3e` at their own level (0.3.3: plain text, or level 1); `efe` is a note.
- **`\nb` goes on in the paragraph before it**: the one open, or at a chapter's start the previous chapter's last
  (0.3.3: a paragraph with no role, closing the open one).
- **An introduction's paragraphs after a verse are not the verse's** (`\ip` and the rest; an essay after a book's last
  verse): shown, but the verse ends before them, so they are not searched or quoted as its words. Where the verse goes on
  in a later paragraph it stays whole.
- **A `\ref` in a note is one of the note's references**, as a `\xt` is, so its verses can be shown (0.3.3 kept its words
  only). One whose target lost its book goes to the reference in its words.

## Departures from ScriptureViewer 0.6.0's rules

The rules answer as ScriptureViewer 0.6.0's Swift does, over every text of the corpus, but where recorded here.

- **Copying splits words at every space.** The Swift split the copied text into lines and words by Swift's characters,
  which are grapheme clusters, so a space followed by a combining mark (a Hebrew point after a space, in
  ChitStrongsHebrew's entry 5973) was not a space to it, and "\r\n" was not a line end; its own Android build, in Kotlin,
  split at every space and line end, as this does.
- **Offsets are not negative.** The model's offsets, lengths and numbers are unsigned, so JSON with a negative or
  fractional one is refused (the Swift read it, and validation then said "a negative start or length").
- **A `sword://` link** is read as the work up to the first "/" and the key after it (to a "?" or "#"), each
  percent-decoded once; the Swift used Foundation's `URL`.
- **The model keeps its order when it is made** (`ScriptureText::new`, `from_json`, the encoded text); the Swift's also
  put spans in order on every assignment. A tap, a copy and a highlight read the spans as they are.
- **Validation allows two things the parsers make**, because a word's number stays the same whatever is shown: a word
  in a canonical heading (a psalm's title, `d`) may lie outside its verse's ranges, since its words are counted in the
  verse they come before; and a verse's word numbers need only rise, not run 0, 1, 2 …, since the words of a reading not
  shown (an OSIS `x-variant`) keep their numbers. The Swift said both were problems, for 1 text in about 20 of a Bible
  with psalm titles (KJV: 464 of 9,512); now every text the parsers make keeps the rules.
- **Not ported**: the `TapResolver` protocol and `TapResponse`, which belong to each platform's viewer, and `TapTarget`'s
  own JSON.

## Checked

Against ebtext's accepted reading, which was established from ScriptureViewer 0.3.3 run unchanged and then accepted
with the departures above (`docs/ARCHITECTURE.md` §8). On every push, `tests/fixtures.rs`: each fixture's dump against
the one saved beside it (`.dump`), byte for byte, and the encoded text's round trip. With the corpus (eBiblia-Corpus, at
`EBIBLIA_CORPUS` or beside the repository), `tests/corpus.rs`: every chapter and entry of its modules, bundled modules
and USFM Bibles (its folders and its copy of eBible.org's zips) against the reading saved in it, a hash of each one's
dump, each through the encoded round trip. The new detail itself is checked by `usfm`'s and `lib`'s unit
tests, from USFM 3's marker descriptions.

The rules: `tests/rules.rs` has the cases of ScriptureViewer's tests of them, and holds every fixture's text to them (a
tap at every offset against reading every span, validation, the JSON's round trip). With the corpus, `tests/corpus.rs`
holds every text the apps get (every chapter and entry, for four sets of the reader's options, and each chapter's first
verse quoted) to ScriptureViewer 0.6.0's own answers, saved in the corpus by `tools/save_rules.sh`
(`expected/<Name>.rules.gz`: a hash of each rule's dump, as `tests/support/rules.rs` and `tools/rules_probe.swift` write
them). A text whose line differs is shown in full by `examples/rules_parity.rs --full`, and the Swift's by
`tools/save_rules.sh --full`; a change is saved as the parsed text's is (`EBTEXT_SAVE=1`) and recorded above.

A change to the reading is saved on purpose: `tools/make_fixtures.sh` for the fixtures, `EBTEXT_SAVE=1` with
`tests/corpus.rs` for the corpus. Review the diff before it is committed (for the corpus, `text_parity --full` shows a
chapter's dump), and record a deliberate change above.

Locally:

- `tools/parity_decoder.sh`: every chapter and entry of the corpus, for four sets of options and each chapter's first
  verse quoted, encoded here and decoded by ScriptureViewer (its working copy, or `--tag` a release), must dump the same
  as ebtext's text. It leaves its work in `target/decoderparity`.
- `tools/parity_stripped.sh`: every verse against SWORD's stripped text; the differences are sorted in
  `docs/SWORD-FORMAT.md` §10b. It leaves its work in `target/textparity`.

## Layout

| Path | What |
|---|---|
| `src/lib.rs` | `parse_chapter`, `entry_text`, `quoted_verse`, `verse_texts`, `search_items`; source types |
| `src/model.rs` | The model: `ScriptureText`, spans, verses, words, notes, gates, `ParsedText`; Strong's and morphology |
| `src/present.rs` | `ParsedText::present`, `Presentation`, `Presentation::for_options` |
| `src/transforms.rs` | Greek accents, Hebrew points and cantillation taken out |
| `src/encoded.rs` | Encoded text: the encoder, the decoder, and the paragraph spans read alone |
| `src/markup.rs`, `src/builder.rs` | The tokenizer (OSIS, ThML, TEI); the shared builder |
| `src/osis.rs`, `src/gbf.rs`, `src/thml.rs`, `src/tei.rs`, `src/plain.rs`, `src/usfm.rs` | The formats |
| `src/usfm_files.rs` | A USFM Bible's files: plain or gzipped books, the summary, compacting a folder |
| `src/unicode.rs`, `src/unicode_tables.rs` | The Unicode classes; the tables, generated |
| `src/dump.rs` | The model written out |
| `src/tap.rs`, `src/copying.rs`, `src/highlight.rs`, `src/validation.rs`, `src/json.rs`, `src/style.rs`, `src/detail.rs` | The text's rules |
| `examples/text_parity.rs` | A module's raw entries and dumps, or its verses as the search reads them |
| `examples/decoder_parity.rs`, `tools/decoder_probe.swift` | The two sides of `parity_decoder.sh`: encoded here, decoded by ScriptureViewer |
| `examples/encoded_fixtures.rs` | ScriptureViewer's encoded fixtures |
| `tests/fixtures.rs`, `tests/support`, `tests/fixtures` | The fixtures (`.raw`) and their accepted reading (`.dump`) |
| `tests/rules.rs`, `tests/fixtures/provider_example.json`, `tests/fixtures/classic-sheet.json` | The rules' cases; a provider's JSON; the classic sheet as ScriptureViewer 0.6.0 wrote it |
| `tests/corpus.rs`, `tests/support/rules.rs` | Every corpus module and USFM Bible against the accepted readings saved in the corpus (the parsed text, and the rules over every text the apps get); every reference its USFM Bibles make, read in their own books |
| `examples/rules_parity.rs` | A module's rules' lines, or one text's every dump |
| `tools/save_rules.sh`, `tools/rules_probe.swift` | ScriptureViewer 0.6.0's answers to the rules over the corpus, saved there |
| `tools/parity_decoder.sh`, `tools/parity_stripped.sh`, `tools/sort_stripped.py`, `tools/make_fixtures.sh` | The comparisons and the fixtures |

## Commands

```
cargo test --release -p ebtext
EBTEXT_SAVE=1 cargo test --release -p ebtext --test corpus   # save the corpus's reading as accepted (review the diff)
crates/ebtext/tools/parity_decoder.sh     # the encoded text against ScriptureViewer's decoder (needs swiftc, ~/source/ScriptureViewer)
crates/ebtext/tools/save_rules.sh --check   # ScriptureViewer 0.6.0's answers to the rules again, against those saved (needs swiftc)
cargo run --release -p ebtext --example rules_parity -- <root> <conf> --full <book> <n> <variant>   # one text's rules in full
crates/ebtext/tools/parity_stripped.sh    # against SWORD's stripped text (needs ~/source/SwordKit, ~/swordbuild)
crates/ebtext/tools/make_fixtures.sh      # remake the fixtures and save their reading as accepted (review the diff)
cargo run --release -p ebtext --example encoded_fixtures -- ~/source/ScriptureViewer   # remake ScriptureViewer's encoded fixtures
swift crates/ebtext/tools/gen_unicode.swift > crates/ebtext/src/unicode_tables.rs      # the Unicode tables
```
