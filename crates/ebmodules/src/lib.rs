// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ebmodules: eBiblia's library of installed modules. It finds the modules in a folder
//! (`mods.d/*.conf`), reads their confs as SWORD reads them, and gives what the apps asked of SwordKit: names, kinds,
//! language, version, features, locked or not, config entries, the About page. It installs modules from a folder or a
//! zip, removes them, and keeps the key of a locked one.
//!
//! Written from SWORD's behaviour observed as a black box (`tools/library_probe.cpp`) and from SwordKit's and
//! PocketSword's own code (Logos Hub's); not from SWORD's code.

pub mod about;
pub mod conf;
pub mod languages;
pub mod library;
pub mod module;
pub mod parity;
pub mod rtf;
pub mod text;
pub mod usfm;

pub use about::{about_fields, feature_titles, AboutField, AboutText};
pub use conf::Conf;
pub use library::{Error, InstallError, Installed, Library, Upload};
pub use module::{Driver, Kind, Module, ModuleType, Refusal};
pub use usfm::{UsfmBible, UsfmError, UsfmRecord};
