# ebversification

Versifications, book names and references. SWORD's 18 versification systems (each book's chapters and verses, and
where each verse sits in a module's index), every book's name and abbreviation in SWORD's 57 languages, and references
as readers and modules write them ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4", "Gen.1.1-Gen.1.3", "1. Mose 1:1") read
into verses. Also Paratext's versifications, for USFM Bibles.

## What it does

- **Systems** (`system`, `System`, `Book`): the books in order, their OSIS ids, chapters, verse counts and each verse's
  index entry. ebsword reads modules with these.
- **Book names** (`Locale`): a book's name and abbreviation in a locale, the English name back from a local one, and
  the locale for the reader's languages ("fr-CA" gives `fr`, "zh-Hans-AU" `zh_Hans`), with SWORD's rules.
- **References** (`verses`): a reference read into its verses, in a system, in the locale's words or English, as SWORD
  reads them: abbreviations, a bare number after `,` or `;`, ranges within and across chapters and books, `f` and
  `ff`, OSIS references. Where SWORD's reading is an accident, `verses` reads what was meant: a verse past the end names
  nothing, "Jude 3" is a verse, a list separated by spaces is a list, a word before a book is passed over (each a
  **Quirk** in `docs/SWORD-FORMAT.md` §9). `verses_as_sword` reads as SWORD does, accidents included, for comparing.
- **Paratext's versifications** (`paratext`): the books by USFM code, Paratext's six standard systems (SIL's `.vrs`
  files, MIT, in `data/paratext`), a `.vrs` reader with mappings and excluded verses, and the system a Bible's books fit
  best.

The tables are generated from SWORD's headers and `locales.d` (`tools/gen_canon.py`, `tools/gen_locales.py`): book
lists, names and verse counts are facts, and the verse counts define the module format. The code is written from
SWORD's observed behaviour.

## Checked

On every push, `tests/sword.rs`: every locale's names and 1,478 references against SWORD's saved readings. Locally,
`tools/parity_names.sh` (every book of every system in every locale) and `tools/parity_refs.sh` (every reference in the
corpus's modules, about 42,000) against SWORD, and the workspace's `tools/parity_swordkit.sh` against SwordKit 0.2.0.

## Layout

| Path | What |
|---|---|
| `src/canon.rs` | The 18 systems' tables, generated |
| `src/system.rs` | `System`, `Book`, `Testament`, `system(name)` |
| `src/locales.rs` | SWORD's English abbreviations and the 57 locales, generated |
| `src/names.rs` | `Locale`: book names and abbreviations |
| `src/reference.rs` | `verses`, `verses_as_sword`, `find_book`, `Verse` |
| `src/paratext.rs`, `data/paratext/` | Paratext's versifications and their `.vrs` files |
| `src/bin/books.rs`, `src/bin/refs.rs` | A system's books in a locale; references read, in the probe's format |
| `tools/gen_canon.py`, `tools/gen_locales.py` | Generate the tables from SWORD's sources |
| `tools/ref_probe.cpp` | SWORD's book names and its reading of references |
| `tools/parity_names.sh`, `tools/parity_refs.sh`, `tools/make_fixtures.sh` | Against SWORD; the fixtures |
| `tests/sword.rs`, `tests/fixtures/` | Names and references against SWORD's saved readings |

## Commands

From the workspace root:

```
cargo test --release -p ebversification
crates/ebversification/tools/parity_names.sh   # every locale and system's names against SWORD (needs ~/swordbuild)
crates/ebversification/tools/parity_refs.sh    # every reference in the corpus's modules (after ebsword's parity_corpus.sh)
crates/ebversification/tools/make_fixtures.sh  # remake the fixtures
(cd crates/ebversification && python3 -I tools/gen_canon.py ~/source/sword-git > src/canon.rs && cargo fmt)
(cd crates/ebversification && python3 -I tools/gen_locales.py ~/source/sword-git > src/locales.rs && cargo fmt)
echo "Rom 5, 8:1-4" | target/release/refs en KJV
```
