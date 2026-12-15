// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The library handle: the installed SWORD modules and USFM Bibles (`ebmodules`), their facts and About pages,
//! keys, installing and removing.

use ebmodules::about::{AboutField, AboutText};
use ebmodules::library::{InstallError, Installed, Upload};
use ebmodules::usfm::DescribedFrom;
use ebmodules::{about_fields, Kind, Library, Module, UsfmBible, UsfmRecord};
use ebsearch::SearchIndex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::c_char;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::read::Opened;
use crate::{answer, handle, json_arg, lock, optional_text, text, EbBuffer, Failure, EB_ERR_CORRUPT};
use crate::{EB_ERR_IO, EB_ERR_UNSUPPORTED};

/// The opaque handle C holds.
pub struct EbLibrary {
    pub(crate) library: Mutex<Library>,
    /// Open readers by module name, each opened again when its files or its conf change.
    pub(crate) readers: Mutex<HashMap<String, Arc<Mutex<Opened>>>>,
    /// Where the search indexes are kept, a folder per module, when the app gave one.
    pub(crate) indexes: Option<PathBuf>,
    /// Open search indexes, by their folder.
    pub(crate) searches: Mutex<HashMap<PathBuf, Arc<SearchIndex>>>,
    /// One build at a time of each index, by its folder.
    pub(crate) building: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    /// One install or removal at a time; each works on a library of its own over the same folders, so readers are not
    /// held up meanwhile, and the shared one reads the folder again after.
    installing: Mutex<()>,
    /// Open USFM Bibles, by name (`text.rs`), each opened again when its folder changes.
    pub(crate) usfm: crate::text::UsfmCache,
}

impl EbLibrary {
    /// The library, read again first when anyone has installed or removed a module since.
    pub(crate) fn current(&self) -> MutexGuard<'_, Library> {
        let mut library = lock(&self.library);
        if !library.is_current() {
            let _ = library.reload();
        }
        library
    }

    /// A SWORD module by name, as the library has it now.
    pub(crate) fn module(&self, name: &str) -> Result<Module, Failure> {
        self.current().module(name).cloned().ok_or_else(|| Failure::not_found(format!("no module {name}")))
    }

    pub(crate) fn root(&self) -> PathBuf {
        lock(&self.library).root().to_path_buf()
    }

    /// Runs `body` on a library of its own over the same folders (one change at a time, while readers go on with the
    /// shared one), then reads the shared one again. The caller forgets what was open of the modules it changed.
    pub(crate) fn change_with<T>(&self, body: impl FnOnce(&mut Library) -> Result<T, Failure>) -> Result<T, Failure> {
        let _one = lock(&self.installing);
        let mut own = self.working_copy()?;
        let result = body(&mut own);
        lock(&self.library).reload()?;
        result
    }

    pub(crate) fn working_copy(&self) -> Result<Library, Failure> {
        let (root, usfm) = {
            let library = lock(&self.library);
            (library.root().to_path_buf(), library.usfm_folder().map(Path::to_path_buf))
        };
        Ok(match usfm {
            Some(usfm) => Library::open_with_usfm(&root, &usfm)?,
            None => Library::open(&root)?,
        })
    }

    /// Lets go of a module's open reader and search indexes, and marks its index stale (it was installed again,
    /// removed, or given another key): the stamp alone would miss a copy whose files keep their sizes and times.
    pub(crate) fn forget(&self, name: &str) {
        lock(&self.readers).remove(name);
        lock(&self.usfm).remove(name);
        let folders = crate::search::index_folders(self, name);
        let mut searches = lock(&self.searches);
        for folder in folders {
            searches.remove(&folder);
            crate::search::mark_stale(&folder);
        }
    }

    /// The SWORD module of that name, or else the USFM Bible (SWORD modules come first, as the apps find a Bible by
    /// name).
    pub(crate) fn work(&self, name: &str) -> Result<Work, Failure> {
        let library = self.current();
        if let Some(module) = library.module(name) {
            return Ok(Work::Sword(Box::new(module.clone())));
        }
        library
            .usfm_bible(name)
            .map(|b| Work::Usfm(Box::new(b)))
            .ok_or_else(|| Failure::not_found(format!("no module or Bible {name}")))
    }
}

/// A SWORD module or a USFM Bible.
pub(crate) enum Work {
    Sword(Box<Module>),
    Usfm(Box<UsfmBible>),
}

pub(crate) fn library_failure(e: ebmodules::Error) -> Failure {
    use ebmodules::Error;
    match e {
        Error::Io(e) => e.into(),
        Error::NotInstalled(n) => Failure::not_found(format!("{n} is not installed")),
        Error::NotEncrypted(n) => Failure::new(EB_ERR_UNSUPPORTED, format!("{n} is not enciphered")),
        Error::BadKey => Failure::argument("the key cannot be kept in a conf"),
        Error::BadZip(e) => Failure::new(EB_ERR_CORRUPT, format!("the zip cannot be read: {e}")),
    }
}

pub(crate) fn usfm_failure(e: ebmodules::UsfmError) -> Failure {
    match e {
        ebmodules::UsfmError::Io(e) => e.into(),
        other => Failure::new(EB_ERR_UNSUPPORTED, other.to_string()),
    }
}

fn module_kind(module: &Module) -> Option<&'static str> {
    ebfetch::lists::KINDS.into_iter().find(|kind| module.is_kind(*kind)).map(kind_name)
}

pub(crate) fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Bible => "bible",
        Kind::Commentary => "commentary",
        Kind::Dictionary => "dictionary",
        Kind::Devotional => "devotional",
    }
}

/// A module's facts, as the lists, the readers and the About page need them. `root` is the library it is installed in,
/// to look at its files; None for one a source offers.
pub(crate) fn module_json(module: &Module, root: Option<&Path>) -> Value {
    json!({
        "name": module.name(),
        "title": module.title(),
        "description": module.description(),
        "type": module.sword_type(),
        "kind": module_kind(module),
        "category": module.category(),
        "language": module.language_code(),
        "version": module.version(),
        "sourceType": module.source_type(),
        "versification": module.versification(),
        "rightToLeft": module.right_to_left(),
        "unicode": module.unicode(),
        "osisQToTick": module.osis_q_to_tick(),
        "verseKeyed": module.verse_keyed(),
        "encrypted": module.is_encrypted(),
        "locked": module.is_locked(),
        "declaresGreekAccents": module.has_feature("GreekAccents"),
        "declaresHebrewPoints": module.has_feature("HebrewPoints"),
        "declaresCantillation": module.has_feature("Cantillation"),
        "readingPlan": module.is_reading_plan(),
        "installSize": module.install_size(),
        "utility": module.is_utility(),
        "refused": module.support(root).err().map(|r| r.0),
    })
}

/// An installed USFM Bible: its name (its folder's), title, short name and catalogue record.
pub(crate) fn bible_json(bible: &UsfmBible) -> Value {
    json!({
        "name": bible.name(),
        "title": bible.title(),
        "shortName": bible.record.short_name(),
        "folder": bible.folder.to_string_lossy(),
        "record": bible.record,
    })
}

pub(crate) fn about_json(fields: &[AboutField]) -> Value {
    Value::Array(
        fields
            .iter()
            .map(|field| {
                let (kind, text, features) = match &field.text {
                    AboutText::Plain(t) => ("plain", t.as_str(), None),
                    AboutText::FromRtf(t) => ("rtf", t.as_str(), None),
                    AboutText::Language(t) => ("language", t.as_str(), None),
                    AboutText::Features(f) => ("features", "", Some(f)),
                };
                let mut value = json!({ "title": field.title, "kind": kind, "text": text, "block": field.block });
                if let Some(features) = features {
                    value["features"] = json!(features);
                }
                value
            })
            .collect(),
    )
}

pub(crate) fn installed_json(results: &[Installed]) -> Value {
    Value::Array(
        results
            .iter()
            .map(|r| match &r.outcome {
                Ok(()) => json!({ "name": r.name, "installed": true }),
                Err(e) => {
                    let error = match e {
                        InstallError::Refused(_) => "refused",
                        InstallError::Missing => "missing",
                        InstallError::Io(_) => "io",
                    };
                    json!({ "name": r.name, "installed": false, "error": error, "message": e.to_string() })
                }
            })
            .collect(),
    )
}

fn forget_installed(library: &EbLibrary, results: &[Installed]) {
    for result in results {
        library.forget(&result.name);
    }
}

/// Opens the library in `root` (holding `mods.d` and `modules`), with the USFM Bibles kept in `usfm_folder` (null
/// for none) and the search indexes in `index_folder` (null: each beside its module or Bible).
///
/// # Safety
/// The strings are null or C strings; `library` and `out` are valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_open(
    root: *const c_char,
    usfm_folder: *const c_char,
    index_folder: *const c_char,
    library: *mut *mut EbLibrary,
    out: *mut EbBuffer,
) -> i32 {
    if let Some(library) = library.as_mut() {
        *library = std::ptr::null_mut();
    }
    answer(out, || {
        let slot = library.as_mut().ok_or_else(|| Failure::argument("no place for the library"))?;
        let root = Path::new(text(root, "library folder")?);
        let opened = match optional_text(usfm_folder, "USFM folder")? {
            Some(usfm) => Library::open_with_usfm(root, Path::new(usfm))?,
            None => Library::open(root)?,
        };
        let count = opened.names().len();
        let handle = EbLibrary {
            library: Mutex::new(opened),
            readers: Mutex::new(HashMap::new()),
            indexes: optional_text(index_folder, "index folder")?.map(PathBuf::from),
            searches: Mutex::new(HashMap::new()),
            building: Mutex::new(HashMap::new()),
            installing: Mutex::new(()),
            usfm: Mutex::new(HashMap::new()),
        };
        *slot = Box::into_raw(Box::new(handle));
        Ok(json!({ "modules": count }))
    })
}

/// Closes a library; the handle must not be used again (nor while another call on it runs).
///
/// # Safety
/// `library` is null or a handle from `eb_library_open`, not closed before.
#[no_mangle]
pub unsafe extern "C" fn eb_library_close(library: *mut EbLibrary) {
    if !library.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(Box::from_raw(library))));
    }
}

/// Reads the library's folders again (the library also does so by itself when a conf has changed).
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_reload(library: *const EbLibrary, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        lock(&library.library).reload()?;
        lock(&library.readers).clear();
        lock(&library.searches).clear();
        Ok(Value::Null)
    })
}

/// The listed SWORD modules (not utility ones), by name: an array of module objects (see the header).
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_modules(library: *const EbLibrary, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let current = library.current();
        let root = current.root().to_path_buf();
        Ok(Value::Array(current.all().into_iter().map(|m| module_json(m, Some(&root))).collect()))
    })
}

/// One SWORD module's object, listed or not.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_module(library: *const EbLibrary, name: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let module = library.module(text(name, "module name")?)?;
        Ok(module_json(&module, Some(&library.root())))
    })
}

/// Whether a module declares a feature ("GreekDef", "StrongsNumbers", ...): true or false.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `feature` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_has_feature(
    library: *const EbLibrary,
    name: *const c_char,
    feature: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let module = library.module(text(name, "module name")?)?;
        Ok(Value::Bool(module.has_feature(text(feature, "feature")?)))
    })
}

/// A value from a module's conf (the first, where a key repeats): a string, or null when the conf has none.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` and `key` C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_config_entry(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let module = library.module(text(name, "module name")?)?;
        Ok(json!(module.conf.get(text(key, "key")?)))
    })
}

/// A module's About page: an array of fields in the page's order (see the header). `current_version` (null for none)
/// is shown as the version installed beside the module's own.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings or null; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_about(
    library: *const EbLibrary,
    name: *const c_char,
    current_version: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let module = library.module(text(name, "module name")?)?;
        Ok(about_json(&about_fields(&module, optional_text(current_version, "version")?)))
    })
}

/// Keeps the key the reader entered for an enciphered module in its conf (null takes it out, leaving the module
/// locked). The module is opened again with it at the next read.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings or null; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_set_cipher_key(
    library: *const EbLibrary,
    name: *const c_char,
    key: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "module name")?;
        let key = optional_text(key, "key")?;
        library.change_with(|own| own.set_cipher_key(name, key).map_err(library_failure))?;
        library.forget(name);
        Ok(Value::Null)
    })
}

/// Installs the modules of a folder laid out as a library (`mods.d` and the modules' files): an array of
/// `{"name", "installed", "error", "message"}`, one per module (a module eBiblia does not read is refused, "error":
/// "refused").
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `folder` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_install_folder(
    library: *const EbLibrary,
    folder: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let folder = Path::new(text(folder, "folder")?);
        let results = library.change_with(|own| own.install_from_folder(folder).map_err(library_failure))?;
        forget_installed(library, &results);
        Ok(installed_json(&results))
    })
}

/// Installs the modules of a zip laid out as a library; as `eb_library_install_folder`.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `zip` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_install_zip(
    library: *const EbLibrary,
    zip: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let zip = Path::new(text(zip, "zip")?);
        let results = library.change_with(|own| own.install_from_zip(zip).map_err(library_failure))?;
        forget_installed(library, &results);
        Ok(installed_json(&results))
    })
}

/// Installs a zip uploaded by hand (Module Maintainer Mode): SWORD modules when it holds a `mods.d`, else a USFM
/// Bible, described from `catalogue` (a JSON array of catalogue records, or null), its `copr.htm`, or its books.
/// `{"sword": [...]}` as `eb_library_install_folder`, or `{"usfm": <Bible>, "describedFrom": "catalogue" | "copr" |
/// "books"}`; a USFM Bible refused is `EB_ERR_UNSUPPORTED`.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; the strings are C strings or null; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_install_upload(
    library: *const EbLibrary,
    zip: *const c_char,
    file_name: *const c_char,
    catalogue: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let zip = Path::new(text(zip, "zip")?);
        let file_name = optional_text(file_name, "file name")?;
        let catalogue: Vec<UsfmRecord> =
            if catalogue.is_null() { Vec::new() } else { json_arg(catalogue, "catalogue")? };
        let upload =
            library.change_with(|own| own.install_upload(zip, file_name, &catalogue).map_err(library_failure))?;
        match upload {
            Upload::Sword(results) => {
                forget_installed(library, &results);
                Ok(json!({ "sword": installed_json(&results) }))
            }
            Upload::Usfm(result) => {
                let (bible, from) = (*result).map_err(usfm_failure)?;
                library.forget(bible.name());
                let from = match from {
                    DescribedFrom::Catalogue => "catalogue",
                    DescribedFrom::Copr => "copr",
                    DescribedFrom::Books => "books",
                };
                Ok(json!({ "usfm": bible_json(&bible), "describedFrom": from }))
            }
        }
    })
}

/// Removes a module (or, with no SWORD module of that name, the USFM Bible), and its search index.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_remove(library: *const EbLibrary, name: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "module name")?;
        let folder = crate::search::work_index_folder(library, &library.work(name)?);
        // before it goes, while its index can still be found beside it
        library.forget(name);
        library.change_with(|own| own.remove(name).map_err(library_failure))?;
        if let Some(folder) = folder {
            crate::search::remove_index(&folder).map_err(|e| Failure::new(EB_ERR_IO, e.to_string()))?;
        }
        Ok(Value::Null)
    })
}

/// What a work of that name is, as a reader's module button and the lists name it: `{"name", "usfm", "title",
/// "shortName"}`. A SWORD module comes first, as everywhere a work is found by name: `usfm` false, its title (the
/// description, or the name) and its name as the short name. Else an installed USFM Bible: `usfm` true, its title and
/// its short name ("KJV2006" for eBible.org's "eng-kjv2006"). Null when neither is installed.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `name` is a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_work(library: *const EbLibrary, name: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        let name = text(name, "name")?;
        Ok(match library.work(name) {
            Ok(Work::Sword(module)) => {
                json!({ "name": module.name(), "usfm": false, "title": module.title(), "shortName": module.name() })
            }
            Ok(Work::Usfm(bible)) => {
                json!({ "name": bible.name(), "usfm": true, "title": bible.title(), "shortName": bible.record.short_name() })
            }
            Err(_) => Value::Null,
        })
    })
}

/// The installed USFM Bibles, by title: an array of `{"name", "title", "shortName", "folder", "record"}`.
///
/// # Safety
/// `library` is a handle from `eb_library_open`; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_library_usfm_bibles(library: *const EbLibrary, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let library = handle(library, "library")?;
        Ok(Value::Array(library.current().usfm_bibles().iter().map(bible_json).collect()))
    })
}
