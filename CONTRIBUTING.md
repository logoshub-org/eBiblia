# Contributing to eBiblia

Thank you for helping with eBiblia. It is a Rust library, with Swift and Kotlin APIs, for listing, downloading, reading and searching Bibles and study modules (SWORD modules and eBible.org's USFM Bibles), maintained by Logos Hub Ltd. Bug reports, fixes and improvements are all welcome.

## Before you start

- **Bugs and ideas:** open an issue first, so we can agree on the approach before you put time into it. For a bug, say which API you used (Rust, C, Swift or Kotlin), the platform, the module (its name and the repository it came from) and the steps to reproduce it.

- **Larger changes:** discuss them in an issue before opening a pull request, especially a change to the Swift or Kotlin API, the C interface or what is stored on the device.

## The contributor licence agreement

Before we can merge your first pull request, you need to sign the [Contributor Licence Agreement](CLA.md). A bot asks you on the pull request; signing takes one comment, and you only do it once.

You keep the copyright in your work. The agreement gives Logos Hub a licence to include it in eBiblia and to keep distributing the library, and works that use it, under licence terms it may choose in future.

## Licence

eBiblia is licensed under the [Mozilla Public License, version 2.0](LICENSE) (MPL-2.0). Each crate's `THIRD_PARTY_LICENSES.md` lists the third-party components it uses and their licences.

## Building and testing

The steps are in the [README](README.md#building-and-testing). The Rust crates need only Rust 1.89 or later. Before you open a pull request, run from the repository's root:

```
cargo test --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

If you changed the C interface, the Swift API or the Kotlin API, also run `tools/test_bindings.sh` on a Mac (it needs Xcode, the Rust targets for iOS and macOS, and a JDK 17 or later).

The tests run offline from the fixtures in `crates/*/tests/fixtures`. The larger test corpus of real modules is private and optional: without it, those tests print `skipped: no corpus` and pass.

## How the code is organised

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) describes the crates and their boundaries, how the main operations flow and how to make common changes. Then read the `README.md` of the crate you are working in. [docs/SWORD-FORMAT.md](docs/SWORD-FORMAT.md) describes SWORD modules as eBiblia reads them, and [docs/API.md](docs/API.md) the Swift and Kotlin API.

## Rules for changes

- **Clean room.** eBiblia is written from [docs/SWORD-FORMAT.md](docs/SWORD-FORMAT.md), published format descriptions and SWORD's output observed as a black box (running SWORD's tools and comparing their output is fine). Never read, copy or translate the source code of SWORD, rsword or other SWORD readers for a contribution, and say so in the pull request if you have worked on one.

- **File headers.** Every source file starts with the licence identifier, a copyright line and MPL-2.0's notice. A new file you write:

  ```
  // SPDX-License-Identifier: MPL-2.0
  // Copyright (C) 2026 Your Name
  //
  // This Source Code Form is subject to the terms of the Mozilla Public
  // License, v. 2.0. If a copy of the MPL was not distributed with this
  // file, You can obtain one at https://mozilla.org/MPL/2.0/.
  ```

  (with `#` comments where the file's format needs them). When you change an existing file, keep its header; you may add your own copyright line under it for a substantial change. Files from other projects keep their own headers unchanged.

- **Dependencies.** Ask in an issue before adding one. It must be permissive (MIT, BSD, Zlib, Apache-2.0 and the like, not the GPL family), preferably pure Rust so the phone builds need no C toolchain, and it is recorded in the crate's `THIRD_PARTY_LICENSES.md`.

- **Docs.** The docs describe the library as it is, and change in the same pull request as the code: a change to how a module is read changes `docs/SWORD-FORMAT.md`; to a boundary, data flow, the on-device layout, the encoded text or the C contract, `docs/ARCHITECTURE.md`; to the Swift or Kotlin API, `docs/API.md`.

- **Module text.** Never commit modules, text or HTML from SWORD modules or other Bibles that are not freely redistributable. Fixtures are public-domain text or text written for the project.

- **One change per pull request.** Keep unrelated changes in separate pull requests, and say in the description what changed and how you tested it.

## Conduct

Be kind and patient with one another. Discussion should stay on the work; personal attacks and harassment are not accepted, and the maintainers may remove comments or contributors that break this.
