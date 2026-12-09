# ebsword's test fixtures

Small SWORD modules made by `tools/make_fixtures.sh` with SWORD's own tools (`imp2vs`, `imp2ld`, `mod2zmod`), and SWORD's
reading of each (`expected/`, from `mod2imp` and `tools/sword_probe.cpp`), which `tests/fixtures.rs` checks ebsword against.
Do not edit them by hand: run the script again.

| Path | What |
|---|---|
| `mods.d/`, `modules/` | 13 modules: 6 Bibles (KJV…) and 7 dictionaries (Dict…), in every compression ebsword reads, locked and not |
| `expected/` | SWORD's reading: a Bible's entries that have text (`.imp`); a dictionary's walk, keys and lookups |
| `src/kjv-part.imp` | Genesis 0–2, Psalm 117, John 3 and Revelation 22 from CrossWire's KJV module (version 2.9, as in ScriptureViewer's `TestModules`), which CrossWire distributes "for any purpose" |
| `src/test-entries.imp` | Three test entries of 1, 2 and 3 bytes, as Genesis 3:1–3 (not the KJV's text) |
| `src/dictionary.imp` | A dictionary written for these fixtures (Logos Hub, under the crate's licence) |
| `src/lookups.txt` | The keys looked up |

The locked modules' key is `TestKey-123`.
