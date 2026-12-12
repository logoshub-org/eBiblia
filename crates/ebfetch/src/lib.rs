// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! eBiblia's downloads: CrossWire's repositories as SwordKit's install manager used them
//! (the sources, CrossWire's master list, each source's list of modules, what a source offers against what is
//! installed, installing from a package or file by file), and eBible.org's USFM Bibles (the repositories, the
//! catalogue, installing into the library's USFM folder), with the HTTP request itself left to the platform.
//! Written from SWORD's behaviour observed as a black box (`docs/SWORD-FORMAT.md` §10, the
//! workspace's `tools/swordkit_install_probe.cpp`) and the servers' own files, not from SWORD's code.

#[cfg(feature = "curl")]
pub mod curl;
pub mod fetch;
pub mod installer;
pub mod listing;
pub mod lists;
pub mod sources;
pub mod usfm;
pub mod version;

#[cfg(feature = "curl")]
pub use curl::CurlFetch;
pub use fetch::{Fetch, FetchError, FolderFetch};
pub use installer::{Error, Installer, Offered, Status};
pub use lists::{by_kind, by_language, Language};
pub use sources::{default_sources, Protocol, Source, Sources, MASTER_LIST_URL};
pub use usfm::{default_repositories, parse_catalogue, parse_repositories, UsfmRepository};
