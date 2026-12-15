// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eBiblia's downloads: SWORD modules and USFM Bibles from the sources a JSON configuration names (`sources`), finding
//! more sources in the lists it names, what a source offers against what is installed, and installing it, with the HTTP
//! request itself left to the platform.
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
pub use sources::{Configuration, ListFormat, Offers, Source, SourceList, Sources};
pub use usfm::parse_catalogue;
