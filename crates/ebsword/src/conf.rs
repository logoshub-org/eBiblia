// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A module's conf: read by ebmodules's parser (`ebmodules::conf`), as SWORD reads it (`docs/SWORD-FORMAT.md`
//! §2); only what the reader needs is interpreted here.

use std::path::Path;

pub use ebmodules::conf::Conf;

/// What a file was like when a reader opened it: its size and modification time. A module installed again (the same
/// name and folder, new files) no longer matches, so the reader is opened again (`FileStamps::current`).
#[derive(Debug, Default)]
pub struct FileStamps(Vec<(std::path::PathBuf, u64, Option<std::time::SystemTime>)>);

impl FileStamps {
    pub fn add(&mut self, path: &Path) {
        let (len, modified) = match std::fs::metadata(path) {
            Ok(m) => (m.len(), m.modified().ok()),
            Err(_) => (u64::MAX, None),
        };
        self.0.push((path.to_path_buf(), len, modified));
    }

    /// Whether every file is still as it was.
    pub fn current(&self) -> bool {
        self.0.iter().all(|(path, len, modified)| match std::fs::metadata(path) {
            Ok(m) => m.len() == *len && m.modified().ok() == *modified,
            Err(_) => false,
        })
    }
}
