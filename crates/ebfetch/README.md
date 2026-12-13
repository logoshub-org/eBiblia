# ebfetch

Downloads of SWORD modules and USFM Bibles, from the sources a JSON file names (`sources.json` here, or the app's own):
finding more sources in the lists it names, what a source offers against what is installed, installing. No server's
address is in the code. The HTTP request itself is the app's: it gives a `Fetch` (URLSession on iOS, OkHttp on Android).

## What it does

- **`Fetch`** (`src/fetch.rs`): `fetch(url, progress, cancelled)` gives a URL's bytes or a `FetchError` (cancelled,
  timed out, denied, an HTTP status, no transport, other). `FolderFetch` serves a repository from a folder, for tests.
- **Sources** (`src/sources.rs`): a `Configuration` is the sources to start with and the lists to find more in; its form
  is in `docs/API.md`, "The sources' configuration". The reader's `Sources` are kept in the same form, and can be added to
  and removed. A source's `Offers` is a SWORD repository or a USFM catalogue. The sources of an older version's `InstallMgr.conf` carry over.
- **Finding more** (`Installer::fetch_source_lists`, `merge_sources`): each source of the configuration and of its lists
  (CrossWire's master list, or a JSON file of the same form) that is not there yet is added once. One offered only by FTP
  is left out; a list that fails does not stop the others.
- **A source's modules** (`src/installer.rs`): `refresh` fetches `mods.d.tar.gz` and keeps its confs in a folder per
  source; `offered` compares each with the installed module (new, updated, older, same, by SWORD's version comparison);
  `offered_library` gives their facts and About pages before installing, `offered_module` one of them.
- **The lists** (`src/lists.rs`): what a source offers by kind and then by language, and a catalogue's Bibles by language. A
  conf's "de" and eBible.org's "deu" are one language.
- **Installing** (`Installer::install`): a module ebsword can't read is refused before anything is fetched. Its package
  (`packages/<Module>.zip`) first; without one, its folder's listing and each file, with progress. The conf is written
  as SWORD writes it. `ebmodules` installs it. Cancelling leaves nothing behind. Errors carry SWORD's codes.
- **USFM Bibles** (`src/usfm.rs`): a source's catalogue (CSV with eBible.org's columns), a download's size (`Fetch::size`, a
  HEAD), installing a Bible's zip into the USFM folder with its record.
- **`CurlFetch`** (`src/curl.rs`, the `curl` feature, off in the apps' builds): the system's `curl` for each request,
  for the command line and the weekly network tests. No HTTP or TLS code in Rust.

## Checked

On every push, offline: `tests/installer.rs` (a repository made of ebsword's fixtures: refreshing, listing,
installing by package and file by file, versions, cancelling, errors) and `tests/usfm.rs`. Weekly,
`tests/network.rs` against CrossWire and eBible.org through curl. Locally, `tools/parity_fetch.sh` against SwordKit
0.2.0's install manager (the same requests in the same order, every file the same) and `tools/parity_usfm.sh` against
the apps' own eBible.org code, each on the corpus's fixed copy of the site (eBiblia-Corpus's `web/`), fetched into it
when it is not there.

## Layout

| Path | What |
|---|---|
| `src/fetch.rs` | `Fetch`, `FetchError`, `FolderFetch` |
| `src/curl.rs` | `CurlFetch` (the `curl` feature) |
| `sources.json` | The library's own configuration: CrossWire, IBT, eBible.org |
| `src/sources.rs` | `Configuration`, `Sources`, `Source`, `Offers`; reading `InstallMgr.conf` and the master list |
| `src/installer.rs` | `Installer`: refresh, offered, install; `Error`, `Status`, `Offered` |
| `src/listing.rs` | A server's folder listing (Apache's, nginx's) |
| `src/lists.rs` | `by_kind`, `by_language`: what the download screens list |
| `src/version.rs` | Versions compared as SWORD compares them |
| `src/usfm.rs` | USFM sources: the catalogue, installing |
| `src/bin/fetchdump.rs` | The installer on a folder copy of a repository, for `tools/parity_fetch.sh` |
| `tests/installer.rs`, `tests/usfm.rs` | Offline |
| `tests/network.rs` | The live servers through curl (ignored unless asked for) |

## Commands

From the workspace root:

```
cargo test --release -p ebfetch
cargo test --release -p ebfetch --features curl --test network -- --ignored   # the live servers, through curl
tools/parity_fetch.sh    # against SwordKit 0.2.0's install manager (needs ~/source/SwordKit, ~/swordbuild, the corpus)
tools/parity_usfm.sh     # eBible.org against the apps' own code (needs ~/source/pocketsword, swiftc, the corpus)
```
