# eBiblia

A Rust library for listing, downloading, and reading Bibles and study modules from CrossWire's and eBible.org's libraries and other libraries which support those formats. It indexes content locally for fast, multilingual search, keeps the reader's bookmarks, and includes Swift and Kotlin APIs for mobile integration.


## Crates

| Crate | What it is |
|---|---|
| [`ebsword`](crates/ebsword) | The SWORD module reader: Bibles and commentaries by chapter, dictionaries by key |
| [`ebmodules`](crates/ebmodules) | The installed modules and USFM Bibles, their confs read as SWORD reads them, the About page, installing and removing |
| [`ebversification`](crates/ebversification) | SWORD's versifications, book names in its 57 languages, references read as SWORD reads them |
| [`ebfetch`](crates/ebfetch) | Downloads, through the platform's HTTP: CrossWire's repositories (the sources, each source's modules, installing) and eBible.org's USFM Bibles |
| [`ebtext`](crates/ebtext) | The parsers (OSIS, GBF, ThML, TEI, plain, USFM): the reader's text, presented for its options and encoded, and the search's; the text's rules (taps, copying, highlights, the style sheet) |
| [`ebsearch`](crates/ebsearch) | The search: an index per module on Tantivy of the verses' words and Strong's numbers, searched for what the reader typed |
| [`ebuserdata`](crates/ebuserdata) | The reader's own records, each kept in a JSON file: bookmarks and folders, the history, the reading progress of a devotional or reading plan |
| [`ebiblia`](crates/ebiblia) | The one C interface the apps call (`include/ebiblia.h`): the library, reading, the reader's texts, versifications, downloads through the app's HTTP, the search, the reader's records; results as JSON, tables or encoded text |
| [`Package.swift`](Package.swift), [`Apple/`](Apple) | The Swift package: the XCFramework (`tools/build_apple.sh`) and `eBiblia` (calls, the text model and its rules, errors, progress, the URLSession fetcher) |
| [`Android/`](Android) | The Kotlin libraries: `ebiblia` (the JNI over the C interface, the text model and its rules, the `.so` per ABI; `tools/build_android.sh`) and `ebiblia-okhttp` (the OkHttp fetcher) |


## Using it

- **Swift:** add `https://github.com/logoshub-org/eBiblia` as a package and `import eBiblia`.
- **Kotlin:** `org.logoshub:ebiblia` and `org.logoshub:ebiblia-okhttp`, from the release's Maven zip.


## Docs

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): how it fits together, and how to change it
- [`docs/API.md`](docs/API.md): the Swift and Kotlin API
- [`docs/SWORD-FORMAT.md`](docs/SWORD-FORMAT.md): SWORD modules, as read


## Building and testing

Run these from the repository's root folder; run from a crate's folder, they cover only that crate.

```
cargo test --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

- `cargo test` runs every crate's tests, offline, using the fixtures in `crates/*/tests/fixtures`.
- `cargo fmt --check` checks that the code is formatted the way `rustfmt` would format it, and changes nothing.
  `cargo fmt` fixes the formatting.
- `cargo clippy` runs Rust's linter over the code, tests and examples, and fails on any warning.

CI runs all three on every push.

### Test data

- **Fixtures:** small modules made for the tests, in `crates/*/tests/fixtures`. They are part of this repository, so
  the tests above always run them.
- **The corpus:** real SWORD modules and USFM Bibles, each with SWORD's reading of it and the accepted one of ours, in the
  separate, private `eBiblia-Corpus` repository (ask for an invitation). Clone it beside this one
  (`../eBiblia-Corpus`), or anywhere else and point to it:

  ```
  export EBIBLIA_CORPUS=/path/to/eBiblia-Corpus
  ```

  `cargo test` then also checks every module of the corpus. Without it, those tests print `skipped: no corpus` and
  pass. The comparison scripts in `crates/*/tools` read the corpus from the same place.


## License

This project is licensed under the [Mozilla Public License 2.0](LICENSE) (MPL-2.0). It may be combined into a larger work under
the GNU GPL (MPL-2.0 sections 1.12 and 3.3); Exhibit B is never attached.
