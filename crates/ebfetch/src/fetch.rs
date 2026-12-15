// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The HTTP request itself, which the platform makes: URLSession on iOS, Android's HTTP client,
//! through `ebiblia`. Everything else about downloading is this crate's.

use std::path::{Path, PathBuf};

/// Why a request gave no bytes. The codes SwordKit passed on from SWORD are kept for the apps' messages
/// (`Error::code`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The reader cancelled.
    Cancelled,
    TimedOut,
    /// The server refused the request (401, 403) or the certificate.
    Denied,
    /// The server answered with an error status (404, 500).
    Status(u16),
    /// No such transport: an FTP source.
    Unavailable,
    /// Anything else (no network, a broken connection).
    Other(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Cancelled => write!(f, "cancelled"),
            FetchError::TimedOut => write!(f, "timed out"),
            FetchError::Denied => write!(f, "access denied"),
            FetchError::Status(s) => write!(f, "HTTP status {s}"),
            FetchError::Unavailable => write!(f, "this kind of source cannot be used"),
            FetchError::Other(e) => write!(f, "{e}"),
        }
    }
}

/// Bytes of one request so far, and in all when the server said.
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>);

/// Fetches one URL completely into memory. `progress` is told the bytes so far (and the total, when known) as they
/// arrive; `cancelled` is asked from time to time, and a request it answers true for ends with `Cancelled`.
pub trait Fetch: Send + Sync {
    fn fetch(&self, url: &str, progress: Progress, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, FetchError>;

    /// The size of what `url` would give, without fetching it (an HTTP HEAD), for showing before a download; None when
    /// the server does not say or the platform does not ask.
    fn size(&self, _url: &str) -> Option<u64> {
        None
    }
}

/// A repository served from a folder (for the tests and the offline comparisons): a URL's host and path under `root`
/// (`https://crosswire.org/a/b` is `root/crosswire.org/a/b`), a folder by its `index.html`. A missing file is HTTP 404.
pub struct FolderFetch {
    pub root: PathBuf,
}

impl FolderFetch {
    pub fn new(root: &Path) -> FolderFetch {
        FolderFetch { root: root.to_path_buf() }
    }
}

impl Fetch for FolderFetch {
    fn fetch(&self, url: &str, progress: Progress, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, FetchError> {
        if cancelled() {
            return Err(FetchError::Cancelled);
        }
        let Some((_, rest)) = url.split_once("://") else { return Err(FetchError::Other(format!("not a URL: {url}"))) };
        if rest.split('/').any(|part| part == "..") {
            return Err(FetchError::Status(404));
        }
        let mut path = self.root.join(rest);
        if path.is_dir() {
            path = path.join("index.html");
        }
        let bytes = std::fs::read(&path).map_err(|_| FetchError::Status(404))?;
        progress(bytes.len() as u64, Some(bytes.len() as u64));
        Ok(bytes)
    }

    fn size(&self, url: &str) -> Option<u64> {
        let (_, rest) = url.split_once("://")?;
        std::fs::metadata(self.root.join(rest)).ok().filter(|m| m.is_file()).map(|m| m.len())
    }
}
