// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Getting modules from the sources (`docs/SWORD-FORMAT.md` §10): a source's list of modules (`mods.d.tar.gz`), what it
//! offers against what is installed, and installing a module from its package or file by file. The requests go through
//! the platform's `Fetch`.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ebmodules::{InstallError, Installed, Library, Module};

use crate::fetch::{Fetch, FetchError};
use crate::listing;
use crate::sources::{Configuration, Source, Sources};
use crate::version;

#[derive(Debug)]
pub enum Error {
    /// No source of that caption.
    NoSource(String),
    /// The source is FTP, which cannot be fetched.
    Unusable(String),
    /// The source offers the other format (SWORD modules, or USFM Bibles) from the one asked for.
    WrongFormat(String),
    /// The source's list of modules has not been fetched (`Installer::refresh`).
    NotRefreshed(String),
    /// The source does not offer a module of that name.
    NotOffered(String),
    Fetch(FetchError),
    /// The source gave something that cannot be read (a broken `mods.d.tar.gz` or package).
    BadDownload(String),
    /// Neither a package nor the module's files were found on the source.
    Missing(String),
    Library(ebmodules::Error),
    Io(io::Error),
}

impl Error {
    /// The code SwordKit gave the apps for it (SWORD's): -1 cancelled, -2 timed out, -3 access denied, -5 an HTTP
    /// error, -9 no transport, -10 anything else.
    pub fn code(&self) -> i32 {
        match self {
            Error::Fetch(FetchError::Cancelled) => -1,
            Error::Fetch(FetchError::TimedOut) => -2,
            Error::Fetch(FetchError::Denied) => -3,
            Error::Fetch(FetchError::Status(_)) | Error::Missing(_) => -5,
            Error::Fetch(FetchError::Unavailable) | Error::Unusable(_) => -9,
            _ => -10,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoSource(c) => write!(f, "no source {c}"),
            Error::Unusable(c) => write!(f, "{c} uses FTP, which cannot be used"),
            Error::WrongFormat(c) => write!(f, "{c} offers the other format"),
            Error::NotRefreshed(c) => write!(f, "{c}'s list of modules has not been fetched"),
            Error::NotOffered(m) => write!(f, "the source does not offer {m}"),
            Error::Fetch(e) => write!(f, "{e}"),
            Error::BadDownload(e) => write!(f, "the download cannot be read: {e}"),
            Error::Missing(m) => write!(f, "the source has neither a package nor the files of {m}"),
            Error::Library(e) => write!(f, "{e}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

impl From<FetchError> for Error {
    fn from(e: FetchError) -> Error {
        Error::Fetch(e)
    }
}

impl From<ebmodules::Error> for Error {
    fn from(e: ebmodules::Error) -> Error {
        Error::Library(e)
    }
}

/// A module a source offers, against the installed module of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not installed.
    New,
    /// The source's version is newer.
    Updated,
    /// The source's version is older.
    Older,
    Same,
}

#[derive(Debug, Clone)]
pub struct Offered {
    /// As the source's conf describes it.
    pub module: Module,
    pub status: Status,
}

/// What a module's version is taken to be when its conf gives none.
const NO_VERSION: &str = "1.0";

fn compared(module: &Module, installed: &Library) -> Offered {
    let status = match installed.module(module.name()) {
        None => Status::New,
        Some(mine) => {
            let theirs = module.version().unwrap_or(NO_VERSION);
            match version::compare(theirs, mine.version().unwrap_or(NO_VERSION)) {
                std::cmp::Ordering::Greater => Status::Updated,
                std::cmp::Ordering::Less => Status::Older,
                std::cmp::Ordering::Equal => Status::Same,
            }
        }
    };
    Offered { module: module.clone(), status }
}

/// Bytes done and in all, for the whole of one install or refresh.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

/// The sources, their lists of modules (kept beside the sources file, a folder per source), and the platform's fetch.
pub struct Installer {
    sources: Sources,
    configuration: Configuration,
    fetch: Arc<dyn Fetch>,
}

impl Installer {
    /// The installer of the sources kept in `folder` (the configuration's when none are kept: `Sources::open`).
    pub fn open(folder: &Path, configuration: Configuration, fetch: Arc<dyn Fetch>) -> io::Result<Installer> {
        Ok(Installer { sources: Sources::open(folder, &configuration)?, configuration, fetch })
    }

    /// The configuration's sources in place of those kept.
    pub fn reset_sources(&mut self) -> io::Result<()> {
        self.sources = Sources::reset(self.sources.folder(), &self.configuration)?;
        Ok(())
    }

    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    pub fn sources_mut(&mut self) -> &mut Sources {
        &mut self.sources
    }

    /// The platform's fetch.
    pub(crate) fn fetcher(&self) -> &dyn Fetch {
        &*self.fetch
    }

    fn source(&self, caption: &str) -> Result<&Source, Error> {
        self.sources.get(caption).ok_or_else(|| Error::NoSource(caption.to_string()))
    }

    /// The source of SWORD modules of that caption.
    fn sword_source(&self, caption: &str) -> Result<&Source, Error> {
        let source = self.source(caption)?;
        if source.is_sword() {
            Ok(source)
        } else {
            Err(Error::WrongFormat(caption.to_string()))
        }
    }

    fn url(source: &Source, path: &str) -> Result<String, Error> {
        source.url(path).ok_or_else(|| Error::Unusable(source.caption.clone()))
    }

    fn list_folder(&self, source: &Source) -> PathBuf {
        self.sources.folder().join(&source.id)
    }

    /// The sources named in the configuration's lists, fetched now, and the first failure of a list that could not be had
    /// (the others' sources are there all the same). Changes nothing: `merge_sources` does.
    pub fn fetch_source_lists(&self, cancelled: &dyn Fn() -> bool) -> (Vec<Source>, Option<Error>) {
        let mut found = Vec::new();
        let mut failure = None;
        for list in &self.configuration.source_lists {
            let read = self
                .fetch
                .fetch(&list.url, &mut |_, _| {}, cancelled)
                .map_err(Error::Fetch)
                .and_then(|bytes| list.read(&bytes).map_err(|e| Error::BadDownload(format!("{}: {e}", list.url))));
            match read {
                Ok(sources) => found.extend(sources),
                Err(e @ Error::Fetch(FetchError::Cancelled)) => return (found, Some(e)),
                Err(e) => failure = failure.or(Some(e)),
            }
        }
        (found, failure)
    }

    /// Adds the configuration's sources and those found in its lists that are not there yet (`Sources::merge`).
    pub fn merge_sources(&mut self, found: Vec<Source>) -> io::Result<Vec<String>> {
        self.sources.merge(&self.configuration, found)
    }

    /// Fetches a source's list of modules (`mods.d.tar.gz`) and keeps its confs, in place of those kept before.
    pub fn refresh(&self, caption: &str, progress: Progress, cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
        let source = self.sword_source(caption)?;
        let url = Self::url(source, "mods.d.tar.gz")?;
        let bytes = self.fetch.fetch(&url, &mut |done, total| progress(done, total.unwrap_or(0)), cancelled)?;
        let folder = self.list_folder(source);
        let fresh = folder.with_extension("new");
        let _ = fs::remove_dir_all(&fresh);
        fs::create_dir_all(fresh.join("mods.d"))?;
        if let Err(e) = unpack_confs(&bytes, &fresh.join("mods.d")) {
            let _ = fs::remove_dir_all(&fresh);
            return Err(e);
        }
        let _ = fs::remove_dir_all(&folder);
        fs::rename(&fresh, &folder)?;
        Ok(())
    }

    /// The source's modules as a library (its confs only), for their facts and About pages before installing.
    pub fn offered_library(&self, caption: &str) -> Result<Library, Error> {
        let source = self.sword_source(caption)?;
        let folder = self.list_folder(source);
        if !folder.join("mods.d").is_dir() {
            return Err(Error::NotRefreshed(caption.to_string()));
        }
        Ok(Library::open(&folder)?)
    }

    /// The modules a refreshed source offers, by name, each against the installed module of the same name.
    pub fn offered(&self, caption: &str, installed: &Library) -> Result<Vec<Offered>, Error> {
        let offered = self.offered_library(caption)?;
        Ok(offered.all().into_iter().map(|module| compared(module, installed)).collect())
    }

    /// One module a refreshed source offers, against the installed module of the same name.
    pub fn offered_module(&self, caption: &str, name: &str, installed: &Library) -> Result<Offered, Error> {
        let offered = self.offered_library(caption)?;
        let module = offered.module(name).ok_or_else(|| Error::NotOffered(name.to_string()))?;
        Ok(compared(module, installed))
    }

    /// Downloads a module a refreshed source offers and installs it into `library` (as `Library::install_from_folder`
    /// installs: a module eBiblia does not read is refused, an older copy replaced). Its package
    /// (`packages/<Module>.zip`) is asked for first; without one, its files are fetched one by one from the listing of
    /// its folder. Its conf is the source's list's, with the source named in it as SWORD names it
    /// (`InstallSourceCaption`, `InstallSourceID`).
    pub fn install(
        &self,
        caption: &str,
        name: &str,
        library: &mut Library,
        progress: Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Installed>, Error> {
        let source = self.sword_source(caption)?;
        let offered = self.offered_library(caption)?;
        let module = offered.module(name).ok_or_else(|| Error::NotOffered(name.to_string()))?;
        // a module eBiblia does not read is refused before anything is fetched (its files are looked at again once
        // they are in, for a v11n.xml)
        if let Err(refusal) = module.support(None) {
            return Ok(vec![Installed { name: name.to_string(), outcome: Err(InstallError::Refused(refusal)) }]);
        }
        let conf = installed_conf(module, source)?;
        let staging = library.root().join(format!(".ebiblia-fetch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        let result = self.download(source, module, &staging, progress, cancelled).and_then(|()| {
            let mods_d = staging.join("mods.d");
            let _ = fs::remove_dir_all(&mods_d);
            fs::create_dir_all(&mods_d)?;
            let file = module.conf_file.as_ref().and_then(|f| f.file_name()).map(PathBuf::from);
            let file = file.unwrap_or_else(|| PathBuf::from(format!("{}.conf", name.to_lowercase())));
            fs::write(mods_d.join(file), conf)?;
            Ok(library.install_from_folder(&staging)?)
        });
        let _ = fs::remove_dir_all(&staging);
        result
    }

    /// The module's files into `staging`, laid out as a library: from its package, or else one by one.
    fn download(
        &self,
        source: &Source,
        module: &Module,
        staging: &Path,
        progress: Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Error> {
        let package = Self::url(source, &format!("packages/{}.zip", module.name()))?;
        match self.fetch.fetch(&package, &mut |done, total| progress(done, total.unwrap_or(0)), cancelled) {
            Ok(bytes) => {
                let zip = staging.with_extension("zip");
                fs::write(&zip, bytes)?;
                let unpacked = ebmodules::library::unzip(&zip, staging);
                let _ = fs::remove_file(&zip);
                return unpacked.map_err(|e| Error::BadDownload(e.to_string()));
            }
            Err(FetchError::Cancelled) => return Err(Error::Fetch(FetchError::Cancelled)),
            Err(_) => {}
        }
        let folder = module.data_folder().ok_or_else(|| Error::Missing(module.name().to_string()))?;
        let files = self.files_in(source, &folder, 0, cancelled)?;
        if files.is_empty() {
            return Err(Error::Missing(module.name().to_string()));
        }
        let total: u64 = files.iter().map(|(_, size)| size).sum();
        let mut done = 0;
        for (relative, _) in files {
            let url = Self::url(source, &url_path(&relative))?;
            let bytes = self.fetch.fetch(&url, &mut |d, _| progress(done + d, total), cancelled)?;
            done += bytes.len() as u64;
            progress(done, total.max(done));
            let path = staging.join(&relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, bytes)?;
        }
        Ok(())
    }

    /// The files under a module's folder on the source, from its listing (and its subfolders', a few deep), with the
    /// sizes the listing gives.
    fn files_in(
        &self,
        source: &Source,
        folder: &Path,
        depth: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<(PathBuf, u64)>, Error> {
        let url = Self::url(source, &format!("{}/", url_path(folder)))?;
        let html = match self.fetch.fetch(&url, &mut |_, _| {}, cancelled) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(FetchError::Status(_)) => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut files = Vec::new();
        for entry in listing::entries(&html) {
            if entry.name.contains(['/', '\\']) || entry.name == "." || entry.name == ".." {
                continue;
            }
            let path = folder.join(&entry.name);
            if entry.folder {
                if depth < 3 {
                    files.extend(self.files_in(source, &path, depth + 1, cancelled)?);
                }
            } else {
                files.push((path, entry.size));
            }
        }
        Ok(files)
    }
}

/// A relative path as a URL's path, each part percent-encoded where it must be.
fn url_path(path: &Path) -> String {
    let mut out = Vec::new();
    for c in path.components() {
        if let Component::Normal(part) = c {
            let mut encoded = String::new();
            for b in part.to_string_lossy().bytes() {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    encoded.push(b as char);
                } else {
                    encoded.push_str(&format!("%{b:02X}"));
                }
            }
            out.push(encoded);
        }
    }
    out.join("/")
}

/// The module's conf as installed: its section from the source's list, with a blank line before it and the source
/// named after it, as SWORD writes it (`docs/SWORD-FORMAT.md` §10).
fn installed_conf(module: &Module, source: &Source) -> Result<Vec<u8>, Error> {
    let file = module.conf_file.as_ref().ok_or_else(|| Error::NotOffered(module.name().to_string()))?;
    let bytes = fs::read(file)?;
    let section = bytes.get(module.conf.span.clone()).unwrap_or(&bytes);
    let mut out = b"\n".to_vec();
    out.extend_from_slice(section);
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(
        format!("InstallSourceCaption={}\nInstallSourceID={}\n\n", source.caption, source.id).as_bytes(),
    );
    Ok(out)
}

/// The confs of a `mods.d.tar.gz` into `mods_d`: its files directly in `mods.d/`; anything else (other folders, links)
/// left out.
fn unpack_confs(bytes: &[u8], mods_d: &Path) -> Result<(), Error> {
    let bad = |e: io::Error| Error::BadDownload(e.to_string());
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    for entry in archive.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(bad)?.into_owned();
        let parts: Vec<_> = path.components().filter(|c| !matches!(c, Component::CurDir)).collect();
        let [Component::Normal(folder), Component::Normal(name)] = parts.as_slice() else { continue };
        if *folder != "mods.d" {
            continue;
        }
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(bad)?;
        fs::write(mods_d.join(name), data)?;
    }
    Ok(())
}
