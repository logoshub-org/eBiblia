// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installed modules: a folder holding `mods.d/` and the modules' files (`docs/SWORD-FORMAT.md` §1, §2.1).
//!
//! Found as SWORD 1.9 finds them (observed): every file directly in `mods.d` whose name ends in `.conf` (hidden ones
//! too; not `.CONF`, not in subfolders), each section with a driver SWORD has a module. Read in file-name order; a name
//! found again in a later file takes that file's entries key by key, the keys it lacks staying (**Quirk:** an old conf
//! left beside its replacement, as CrossWire's BulCarigradNT; a library of our own would take one file). Modules with
//! `Category=Utility` are kept apart and not listed, as SWORD keeps them, but can be looked up by name.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::conf::Conf;
use crate::module::{Kind, Module, Refusal};
use crate::usfm::{self, UsfmBible, UsfmError, UsfmRecord};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// No module of that name is installed.
    NotInstalled(String),
    /// The module is not enciphered, so it takes no key.
    NotEncrypted(String),
    /// A key the conf cannot hold (a line break, a control character, white space at either end, a final backslash).
    BadKey,
    /// A zip that cannot be read.
    BadZip(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::NotInstalled(n) => write!(f, "{n} is not installed"),
            Error::NotEncrypted(n) => write!(f, "{n} is not enciphered"),
            Error::BadKey => write!(f, "the key cannot be kept in a conf"),
            Error::BadZip(e) => write!(f, "the zip cannot be read: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

/// What became of one module offered for installing.
#[derive(Debug)]
pub struct Installed {
    pub name: String,
    pub outcome: Result<(), InstallError>,
}

#[derive(Debug)]
pub enum InstallError {
    /// eBiblia does not read it; nothing was installed.
    Refused(Refusal),
    /// Its files are not where its conf says.
    Missing,
    Io(io::Error),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::Refused(r) => write!(f, "not read: {r}"),
            InstallError::Missing => write!(f, "its files are missing"),
            InstallError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// What an uploaded zip installed (`Library::install_upload`).
#[derive(Debug)]
pub enum Upload {
    /// SWORD modules, each with its outcome.
    Sword(Vec<Installed>),
    /// A USFM Bible, and where its description came from; or why it was not installed.
    Usfm(Box<Result<(UsfmBible, usfm::DescribedFrom), UsfmError>>),
}

/// The library's conf files as they were when read: a module installed or removed by anyone changes them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Stamp(Vec<(PathBuf, u64, Option<SystemTime>)>);

#[derive(Debug)]
pub struct Library {
    root: PathBuf,
    modules: BTreeMap<String, Module>,
    stamp: Stamp,
    /// Where the USFM Bibles are kept (`Documents/USFM` on iOS, `files/USFM` on Android), when this library has them.
    usfm: Option<PathBuf>,
}

fn mods_d(root: &Path) -> PathBuf {
    root.join("mods.d")
}

/// The conf files of a library, in file-name order.
fn conf_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    match fs::read_dir(mods_d(root)) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if entry.file_name().as_encoded_bytes().ends_with(b".conf") && entry.file_type()?.is_file() {
                    files.push(entry.path());
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    files.sort();
    Ok(files)
}

fn stamp_of(files: &[PathBuf]) -> Stamp {
    Stamp(
        files
            .iter()
            .map(|p| match fs::metadata(p) {
                Ok(m) => (p.clone(), m.len(), m.modified().ok()),
                Err(_) => (p.clone(), u64::MAX, None),
            })
            .collect(),
    )
}

impl Library {
    /// The library in `root`. A folder without `mods.d` is an empty library.
    pub fn open(root: &Path) -> io::Result<Library> {
        let mut library =
            Library { root: root.to_path_buf(), modules: BTreeMap::new(), stamp: Stamp::default(), usfm: None };
        library.reload()?;
        Ok(library)
    }

    /// The library in `root`, with the USFM Bibles kept in `usfm` (`src/usfm.rs`).
    pub fn open_with_usfm(root: &Path, usfm: &Path) -> io::Result<Library> {
        let mut library = Library::open(root)?;
        library.usfm = Some(usfm.to_path_buf());
        Ok(library)
    }

    /// Where the USFM Bibles are kept, when this library has them.
    pub fn usfm_folder(&self) -> Option<&Path> {
        self.usfm.as_deref()
    }

    /// The installed USFM Bibles, by title (read from their folder each time: anyone may have changed it).
    pub fn usfm_bibles(&self) -> Vec<UsfmBible> {
        self.usfm.as_deref().map(usfm::installed).unwrap_or_default()
    }

    /// The installed USFM Bible of that name (its folder's).
    pub fn usfm_bible(&self, name: &str) -> Option<UsfmBible> {
        self.usfm_bibles().into_iter().find(|b| b.name() == name)
    }

    /// Installs a zip uploaded by hand (Module Maintainer Mode): SWORD modules when it holds a `mods.d` (as
    /// `install_from_zip`), else a USFM Bible, its books directly in the zip or in its one folder, described by
    /// `usfm::describe` (from `catalogue` when it has the Bible, else its `copr.htm`, else its books), with `file_name`
    /// the name it was uploaded under (`eng-kjv2006_usfm.zip`).
    pub fn install_upload(
        &mut self,
        zip: &Path,
        file_name: Option<&str>,
        catalogue: &[UsfmRecord],
    ) -> Result<Upload, Error> {
        let staging = self.root.join(format!(".ebiblia-upload-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        let result = unzip(zip, &staging).and_then(|()| {
            if staging.join("mods.d").is_dir() {
                return Ok(Upload::Sword(self.install_from_folder(&staging)?));
            }
            // the books directly in the zip, or in its one folder
            let mut books = staging.clone();
            let entries: Vec<PathBuf> = fs::read_dir(&staging)?.flatten().map(|e| e.path()).collect();
            if let [only] = entries.as_slice() {
                if only.is_dir() {
                    books = only.clone();
                }
            }
            let description = match usfm::describe(&books, file_name, catalogue) {
                Ok(d) => d,
                Err(e) => return Ok(Upload::Usfm(Box::new(Err(e)))),
            };
            Ok(Upload::Usfm(Box::new(self.install_usfm(&books, &description.record).map(|b| (b, description.from)))))
        });
        let _ = fs::remove_dir_all(&staging);
        result
    }

    /// Installs an unpacked USFM download as the Bible `record` names (`usfm::install`): refused when it holds no book
    /// of the Bible; an earlier copy is replaced.
    pub fn install_usfm(&mut self, unpacked: &Path, record: &UsfmRecord) -> Result<UsfmBible, UsfmError> {
        let folder = self.usfm.clone().ok_or_else(|| {
            UsfmError::Io(io::Error::new(io::ErrorKind::NotFound, "this library keeps no USFM Bibles"))
        })?;
        usfm::install(&folder, unpacked, record)
    }

    /// Reads the folder again.
    pub fn reload(&mut self) -> io::Result<()> {
        let files = conf_files(&self.root)?;
        // each name's sections, merged in file order, with the last file that had it
        let mut confs: BTreeMap<String, (Conf, PathBuf)> = BTreeMap::new();
        for file in &files {
            let sections = match fs::read(file) {
                Ok(bytes) => Conf::sections(&bytes),
                Err(_) => continue, // gone, or unreadable: as if it were not there
            };
            for conf in sections {
                match confs.get_mut(&conf.name) {
                    Some((earlier, path)) => {
                        earlier.merge(conf);
                        *path = file.clone();
                    }
                    None => {
                        confs.insert(conf.name.clone(), (conf, file.clone()));
                    }
                }
            }
        }
        self.modules = confs
            .into_iter()
            .filter_map(|(name, (conf, file))| {
                let mut module = Module::from_conf(conf)?;
                module.conf_file = Some(file);
                Some((name, module))
            })
            .collect();
        self.stamp = stamp_of(&files);
        Ok(())
    }

    /// Whether the folder's confs are as they were when read: false once a module was installed, removed or changed by
    /// anyone (then `reload`).
    pub fn is_current(&self) -> bool {
        conf_files(&self.root).is_ok_and(|files| stamp_of(&files) == self.stamp)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The listed modules' names, in byte order (utility modules are not listed).
    pub fn names(&self) -> Vec<&str> {
        self.listed().map(Module::name).collect()
    }

    /// Every module's name, utility modules included, in byte order.
    pub fn names_all(&self) -> Vec<&str> {
        self.modules.keys().map(String::as_str).collect()
    }

    fn listed(&self) -> impl Iterator<Item = &Module> {
        self.modules.values().filter(|m| !m.is_utility())
    }

    /// A module by its name (exactly, as SWORD looks it up), listed or not.
    pub fn module(&self, name: &str) -> Option<&Module> {
        self.modules.get(name)
    }

    /// Every listed module, by name.
    pub fn all(&self) -> Vec<&Module> {
        self.listed().collect()
    }

    /// The listed modules of a kind, by name.
    pub fn modules(&self, kind: Kind) -> Vec<&Module> {
        self.listed().filter(|m| m.is_kind(kind)).collect()
    }

    /// The listed modules that declare a feature ("GreekDef", "HebrewDef", "GreekParse"), by name.
    pub fn with_feature(&self, feature: &str) -> Vec<&Module> {
        self.listed().filter(|m| m.has_feature(feature)).collect()
    }

    // ---- Locked modules

    /// Keeps the key the user entered in the module's conf (`CipherKey`), as SWORD keeps it; None takes it out, leaving
    /// the module locked. Only for an enciphered module (one whose conf has `CipherKey`). A reader open on the module
    /// keeps the key it was opened with, so the module is opened again.
    pub fn set_cipher_key(&mut self, name: &str, key: Option<&str>) -> Result<(), Error> {
        let module = self.module(name).ok_or_else(|| Error::NotInstalled(name.to_string()))?;
        if !module.is_encrypted() {
            return Err(Error::NotEncrypted(name.to_string()));
        }
        let key = key.unwrap_or("");
        let ok = !key.chars().any(char::is_control) && key.trim() == key && !key.ends_with('\\');
        if !ok {
            return Err(Error::BadKey);
        }
        let file = module.conf_file.clone().ok_or_else(|| Error::NotInstalled(name.to_string()))?;
        let bytes = fs::read(&file)?;
        let span = module.conf.span.clone();
        let section = set_entry(&bytes[span.clone()], "CipherKey", key.as_bytes());
        let mut out = bytes[..span.start].to_vec();
        out.extend_from_slice(&section);
        out.extend_from_slice(&bytes[span.end..]);
        write_atomically(&file, &out)?;
        self.reload()?;
        Ok(())
    }

    // ---- Installing and removing

    /// Installs the modules of a folder laid out as a library (`mods.d` and the modules' files, as a module zip unpacked):
    /// for each, its data folder is copied and its conf written. A module already installed under the same name is
    /// removed first, keeping the key the user entered for it when the new conf has none; a module eBiblia does not
    /// read is refused (`docs/SWORD-FORMAT.md` §8). (SWORD's install leaves an older copy's files and conf in place.)
    pub fn install_from_folder(&mut self, source: &Path) -> Result<Vec<Installed>, Error> {
        let offered = Library::open(source)?;
        let mut results = Vec::new();
        for module in offered.modules.values() {
            let outcome = self.install_one(&offered, module);
            results.push(Installed { name: module.name().to_string(), outcome });
        }
        self.reload()?;
        Ok(results)
    }

    fn install_one(&mut self, offered: &Library, module: &Module) -> Result<(), InstallError> {
        module.support(Some(&offered.root)).map_err(InstallError::Refused)?;
        let folder = module.data_folder().ok_or(InstallError::Missing)?;
        let from = offered.root.join(&folder);
        if !from.is_dir() {
            return Err(InstallError::Missing);
        }
        let conf_file = module.conf_file.as_ref().ok_or(InstallError::Missing)?;
        let bytes = fs::read(conf_file).map_err(InstallError::Io)?;
        let alone = Conf::sections(&bytes).len() == 1;
        let mut section = if alone { bytes.clone() } else { bytes[module.conf.span.clone()].to_vec() };

        // a key the user entered for the module installed now goes on
        if let Some(old) = self.module(module.name()) {
            if let (Some(old_key), Some("")) = (old.cipher_key(), module.cipher_key()) {
                if !old_key.is_empty() {
                    section = set_entry(&section, "CipherKey", old.conf.raw("CipherKey").unwrap_or_default());
                }
            }
        }
        if self.module(module.name()).is_some() {
            self.remove(module.name()).map_err(|e| match e {
                Error::Io(e) => InstallError::Io(e),
                e => InstallError::Io(io::Error::other(e.to_string())),
            })?;
        }

        let to = self.root.join(&folder);
        if let Err(e) = copy_folder(&from, &to) {
            let _ = fs::remove_dir_all(&to);
            return Err(InstallError::Io(e));
        }
        // the conf last, so the module is listed only once its files are in
        let file_name = conf_file.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        let dest = self.free_conf_name(&file_name, module.name());
        fs::create_dir_all(mods_d(&self.root)).map_err(InstallError::Io)?;
        write_atomically(&dest, &section).map_err(InstallError::Io)?;
        Ok(())
    }

    /// A conf file name in this library's `mods.d` for a module: the source's, unless taken; then the module's name in
    /// lower case; then that with a number.
    fn free_conf_name(&self, source_name: &std::ffi::OsStr, module: &str) -> PathBuf {
        let dir = mods_d(&self.root);
        let source = dir.join(source_name);
        if !source.exists() && source_name.as_encoded_bytes().ends_with(b".conf") {
            return source;
        }
        let base: String = module
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let mut n = 1;
        loop {
            let candidate = dir.join(if n == 1 { format!("{base}.conf") } else { format!("{base}-{n}.conf") });
            if !candidate.exists() {
                return candidate;
            }
            n += 1;
        }
    }

    /// Installs the modules of a zip laid out as a library (CrossWire's `packages/rawzip/<Module>.zip`, or a module the
    /// user sent): unpacked into a folder of the library's own, installed from there, and the folder removed.
    pub fn install_from_zip(&mut self, zip: &Path) -> Result<Vec<Installed>, Error> {
        let unpacked = self.root.join(format!(".ebiblia-unpack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&unpacked);
        let result = unzip(zip, &unpacked).and_then(|()| self.install_from_folder(&unpacked));
        let _ = fs::remove_dir_all(&unpacked);
        result
    }

    /// Removes a module: its conf (only its own section, when its conf file holds others; every section of that name,
    /// in any file) and its data folder. Where another installed module's files share the folder, only this module's
    /// own files go: for a dictionary those of its common path; for a Bible or commentary none.
    ///
    /// With no SWORD module of that name, the USFM Bible of that name is removed (SWORD modules come first, as the apps
    /// find a Bible by name).
    pub fn remove(&mut self, name: &str) -> Result<(), Error> {
        let Some(module) = self.module(name).cloned() else {
            if let Some(folder) = &self.usfm {
                if usfm::remove(folder, name)? {
                    return Ok(());
                }
            }
            return Err(Error::NotInstalled(name.to_string()));
        };

        if let Some(folder) = module.data_folder() {
            let shared = self
                .modules
                .values()
                .filter(|m| m.name() != name)
                .filter_map(Module::data_folder)
                .any(|other| other.starts_with(&folder) || folder.starts_with(&other));
            let path = self.root.join(&folder);
            let first = folder.components().next().map(|c| c.as_os_str().to_os_string());
            let protected = first.as_deref() == Some(std::ffi::OsStr::new("mods.d"));
            if !shared && !protected {
                match fs::remove_dir_all(&path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
            } else if shared && module.driver.data_path_is_prefix() {
                let prefix = module.conf.data_path().and_then(|p| Path::new(p).file_name().map(|f| f.to_os_string()));
                if let (Some(prefix), Ok(entries)) = (prefix, fs::read_dir(&path)) {
                    let mut dotted = prefix.as_encoded_bytes().to_vec();
                    dotted.push(b'.');
                    for entry in entries.flatten() {
                        if entry.file_name().as_encoded_bytes().starts_with(&dotted) {
                            fs::remove_file(entry.path())?;
                        }
                    }
                }
            }
        }

        for file in conf_files(&self.root)? {
            let Ok(bytes) = fs::read(&file) else { continue };
            let sections = Conf::sections(&bytes);
            let ours: Vec<_> = sections.iter().filter(|s| s.name == name).map(|s| s.span.clone()).collect();
            if ours.is_empty() {
                continue;
            }
            if ours.len() == sections.len() {
                fs::remove_file(&file)?;
            } else {
                let mut out = Vec::with_capacity(bytes.len());
                let mut at = 0;
                for span in ours {
                    out.extend_from_slice(&bytes[at..span.start]);
                    at = span.end;
                }
                out.extend_from_slice(&bytes[at..]);
                write_atomically(&file, &out)?;
            }
        }
        self.reload()?;
        Ok(())
    }
}

/// A section's text with every `key=` line set to `value` (the line's own ending kept); with no such line, one added
/// after the section's last line.
fn set_entry(section: &[u8], key: &str, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(section.len() + value.len());
    let mut found = false;
    for line in section.split_inclusive(|&b| b == b'\n') {
        let body_len = line.len() - line.iter().rev().take_while(|&&b| b == b'\n' || b == b'\r').count();
        let (body, ending) = line.split_at(body_len);
        let content = body.iter().position(|&b| b != b' ' && b != b'\t').map_or(&body[body.len()..], |p| &body[p..]);
        let is_key = content.strip_prefix(key.as_bytes()).is_some_and(|rest| rest.first() == Some(&b'='));
        if is_key {
            out.extend_from_slice(key.as_bytes());
            out.push(b'=');
            out.extend_from_slice(value);
            out.extend_from_slice(ending);
            found = true;
        } else {
            out.extend_from_slice(line);
        }
    }
    if !found {
        if !out.is_empty() && out.last() != Some(&b'\n') {
            out.push(b'\n');
        }
        out.extend_from_slice(key.as_bytes());
        out.push(b'=');
        out.extend_from_slice(value);
        out.push(b'\n');
    }
    out
}

/// Writes a file through a temporary one beside it (whose name does not end in `.conf`) and a rename.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = path.as_os_str().to_os_string();
    temp.push(".writing");
    let temp = PathBuf::from(temp);
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

/// Copies a folder's files and folders (not links) into `to`, which is made.
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Unpacks a zip into `to`: files and folders whose names stay inside it (no absolute paths, no ".."); links and
/// anything else are left out.
pub fn unzip(zip: &Path, to: &Path) -> Result<(), Error> {
    let file = fs::File::open(zip)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| Error::BadZip(e.to_string()))?;
    fs::create_dir_all(to)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| Error::BadZip(e.to_string()))?;
        let Some(relative) = entry.enclosed_name() else { continue };
        let path = to.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
        } else if entry.is_file() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&path)?;
            io::copy(&mut entry, &mut out).map_err(|e| Error::BadZip(e.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::set_entry;

    #[test]
    fn setting_an_entry_keeps_the_rest() {
        assert_eq!(set_entry(b"[M]\r\nCipherKey=\r\nA=1\r\n", "CipherKey", b"k"), b"[M]\r\nCipherKey=k\r\nA=1\r\n");
        assert_eq!(set_entry(b"[M]\nA=1", "CipherKey", b"k"), b"[M]\nA=1\nCipherKey=k\n");
        assert_eq!(
            set_entry(b"[M]\nCipherKeyX=1\n  CipherKey=old\n", "CipherKey", b""),
            b"[M]\nCipherKeyX=1\nCipherKey=\n"
        );
    }
}
