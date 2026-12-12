# ebmodules

The installed modules. It finds the SWORD modules in a folder and reads their confs exactly as SWORD 1.9 reads them,
gives each module's facts and About page, installs and removes modules, keeps a locked module's key, and keeps the
USFM Bibles beside them.

## What it does

- **Finds the modules** as SWORD does: every `*.conf` directly in `mods.d`, every section with a driver SWORD knows; a
  name in two files takes the later file's entries. `Category=Utility` modules are not listed but can be looked up.
  `Library::is_current` says when the confs have changed; `reload` reads them again.
- **Reads the confs** (`src/conf.rs`) as SWORD gives them, edge cases included (`docs/SWORD-FORMAT.md` §2). Each value
  is kept as bytes and as text (UTF-8, or Windows-1252 for an older Latin-1 conf).
- **A module's facts** (`src/module.rs`): type, description, category, language, version, source type, versification,
  direction, features, the cipher key, and which of the apps' lists it belongs in. `Module::support` says whether
  ebsword reads it, and if not why.
- **Languages** (`src/languages.rs`): a code in one spelling, the same for a conf's and eBible.org's ("de" for "deu" and
  "ger"), and its name in English. The table is IANA's language subtag registry.
- **The About page** (`src/about.rs`): the fields in the apps' order, titled by localisation keys, the conf's RTF as
  plain text (`src/rtf.rs`).
- **Installs** from a folder laid out as a library or a zip of one: data first, then the conf, so a module is listed only
  once its files are in. A module ebsword can't read is refused with the reason. An older copy is removed first and
  the user's key carried over. Zip entries that would land outside the folder, and links, are left out.
- **Removes** a module: its conf (only its own section when the file holds others) and its own files.
- **USFM Bibles** (`src/usfm.rs`): a folder each, with the book files and `ebible.json` (the apps' record);
  listing, installing (refused without a book of the Bible) and removing. Once `ebiblia` has opened a Bible its books
  are gzipped, with `ebiblia-books.txt` beside them (`ebtext::usfm::Bible::compact`).
- **Uploads** (`Library::install_upload`): a zip uploaded by hand is installed as SWORD modules when it holds a
  `mods.d`, otherwise as a USFM Bible, described from the catalogue, its `copr.htm` or its books.
- **Keys**: `set_cipher_key` writes the user's key into the conf (`CipherKey`), leaving the rest byte for byte.

Where it departs from SWORD on purpose: every module is listed (SWORD's list drops one for each module locked with
no key), install replaces an older copy (SWORD leaves it), and remove takes only the module's own section and files.

## Checked

On every push, `tests/sword.rs`: confs written to test each edge, against SWORD's saved reading. Locally,
`tools/parity_library.sh`: every corpus library and the repositories' published confs (about 2,170 modules), every
module, fact and conf entry the same as SWORD's; and the workspace's `tools/parity_swordkit.sh` against SwordKit
0.2.0's C layer.

## Layout

| Path | What |
|---|---|
| `src/conf.rs` | The conf parser |
| `src/library.rs` | `Library`: finding the modules, lists, change detection, keys, installing, removing |
| `src/module.rs` | `Module`: a module's facts; `Driver`, `ModuleType`, `Kind`; what ebsword reads |
| `src/languages.rs`, `src/languages.tsv` | Language codes and English names; the table, generated |
| `tools/make_languages.py` | Makes the table from IANA's registry |
| `src/about.rs`, `src/rtf.rs` | The About page; a conf's RTF as plain text |
| `src/usfm.rs` | USFM Bibles: records, listing, installing, removing, uploads |
| `src/text.rs` | Windows-1252 (shared with ebsword) |
| `src/parity.rs`, `src/bin/librarydump.rs` | A library as read here, in the probe's format |
| `src/bin/swordkitdump.rs` | A library as SwordKit's C layer gave it, for `tools/parity_swordkit.sh` |
| `tests/sword.rs`, `tests/fixtures/` | The conf fixtures and SWORD's reading of them |
| `tests/library.rs` | Installing, removing, keys and lists in temporary libraries |
| `tools/library_probe.cpp` | A library as SWORD reads it |
| `tools/parity_library.sh`, `tools/make_fixtures.sh` | Against SWORD; SWORD's reading of the fixtures saved |

## Commands

From the workspace root:

```
cargo test --release -p ebmodules
crates/ebmodules/tools/parity_library.sh    # every corpus library and the repositories' confs against SWORD (needs ~/swordbuild)
crates/ebmodules/tools/make_fixtures.sh     # remake the fixtures' expected readings (needs ~/swordbuild)
target/release/librarydump <library folder>
```

`parity_library.sh` reads the corpus (eBiblia-Corpus, at `EBIBLIA_CORPUS` or beside the repository): the repositories'
confs (`repositories/`), every library under `modules/` and the bundled modules; and ebsword's fixtures, each on a fresh copy, since SWORD reads its
own cache of the confs in their place (`docs/SWORD-FORMAT.md` §2.3).
