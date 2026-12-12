// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd

//! Downloads (`ebfetch`): CrossWire's sources and their modules, and eBible.org's USFM Bibles, through the app's
//! HTTP. The app gives an `EbFetcher` when it opens the installer; for each URL the installer calls
//! its `fetch` on the calling thread, which hands the body back through `eb_fetch_append` (in one piece or as it
//! arrives), reports progress with `eb_fetch_progress`, asks `eb_fetch_cancelled`, and returns a status.

use ebfetch::UsfmRepository;
use ebfetch::{by_kind, by_language, Error, Fetch, FetchError, Installer, Language, Offered, Protocol, Source, Status};
use ebmodules::{about_fields, Library, Module, UsfmRecord};
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CString};
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::library::{about_json, bible_json, kind_name, library_failure, module_json, EbLibrary};
use crate::{answer, handle, json_arg, optional_text, text, EbBuffer, EbProgress, Failure, Progress};
use crate::{EB_ERR_CANCELLED, EB_ERR_CORRUPT, EB_ERR_FETCH, EB_ERR_UNSUPPORTED};

/// The host's `fetch` returns this when the body has all been given.
pub const EB_FETCH_OK: i32 = 0;
pub const EB_FETCH_CANCELLED: i32 = -1;
pub const EB_FETCH_TIMED_OUT: i32 = -2;
/// The server refused the request or its certificate.
pub const EB_FETCH_DENIED: i32 = -3;
/// Anything else (no network, a broken connection); `eb_fetch_fail` may say what.
pub const EB_FETCH_FAILED: i32 = -10;

/// The app's HTTP: its functions and their context. `fetch` must be there; `size` and `release` may be null.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EbFetcher {
    pub context: *mut c_void,
    /// Fetches `url` completely, giving its body to `eb_fetch_append`. Returns `EB_FETCH_OK`, another `EB_FETCH_*`, or
    /// the HTTP status of an answer that is an error (400 and above). Called on the thread that called the installer.
    pub fetch: Option<unsafe extern "C" fn(context: *mut c_void, url: *const c_char, call: *mut EbFetchCall) -> i32>,
    /// The size of what `url` would give (an HTTP HEAD), or -1 when the server does not say.
    pub size: Option<unsafe extern "C" fn(context: *mut c_void, url: *const c_char) -> i64>,
    /// Called once when the installer is closed, to let go of `context`.
    pub release: Option<unsafe extern "C" fn(context: *mut c_void)>,
}

/// The host's fetcher as `ebfetch` asks for one.
struct HostFetch(EbFetcher);

// The host promises its functions may be called from any thread that calls the installer (the header says so).
unsafe impl Send for HostFetch {}
unsafe impl Sync for HostFetch {}

impl Drop for HostFetch {
    fn drop(&mut self) {
        if let Some(release) = self.0.release {
            unsafe { release(self.0.context) }
        }
    }
}

/// One request in progress, which the host's `fetch` is given: where the body goes, and whom to tell.
pub struct EbFetchCall<'a> {
    body: Vec<u8>,
    progress: ebfetch::fetch::Progress<'a>,
    cancelled: &'a dyn Fn() -> bool,
    message: Option<String>,
}

impl Fetch for HostFetch {
    fn fetch(
        &self,
        url: &str,
        progress: ebfetch::fetch::Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, FetchError> {
        let Some(fetch) = self.0.fetch else { return Err(FetchError::Unavailable) };
        let url = CString::new(url).map_err(|_| FetchError::Other("a URL with a zero byte".into()))?;
        let mut call = EbFetchCall { body: Vec::new(), progress, cancelled, message: None };
        let status = unsafe { fetch(self.0.context, url.as_ptr(), &mut call) };
        match status {
            EB_FETCH_OK if cancelled() => Err(FetchError::Cancelled),
            EB_FETCH_OK => Ok(call.body),
            EB_FETCH_CANCELLED => Err(FetchError::Cancelled),
            EB_FETCH_TIMED_OUT => Err(FetchError::TimedOut),
            EB_FETCH_DENIED => Err(FetchError::Denied),
            401 | 403 => Err(FetchError::Denied),
            400..=599 => Err(FetchError::Status(status as u16)),
            _ => Err(FetchError::Other(call.message.unwrap_or_else(|| format!("the request failed ({status})")))),
        }
    }

    fn size(&self, url: &str) -> Option<u64> {
        let size = self.0.size?;
        let url = CString::new(url).ok()?;
        u64::try_from(unsafe { size(self.0.context, url.as_ptr()) }).ok()
    }
}

/// Adds bytes to the body (in order). Returns `EB_OK`, or `EB_ERR_CANCELLED` when the reader has cancelled (stop and
/// return `EB_FETCH_CANCELLED`).
///
/// # Safety
/// `call` is the one `fetch` was given, during that call; `bytes` points to `length` bytes (or is null when it is 0).
#[no_mangle]
pub unsafe extern "C" fn eb_fetch_append(call: *mut EbFetchCall, bytes: *const u8, length: usize) -> i32 {
    let Some(call) = call.as_mut() else { return crate::EB_ERR_ARGUMENT };
    if length > 0 {
        if bytes.is_null() {
            return crate::EB_ERR_ARGUMENT;
        }
        call.body.extend_from_slice(std::slice::from_raw_parts(bytes, length));
    }
    if (call.cancelled)() {
        EB_ERR_CANCELLED
    } else {
        crate::EB_OK
    }
}

/// Reports the bytes received so far, and in all (`total` below 0 when the server has not said).
///
/// # Safety
/// `call` is the one `fetch` was given, during that call.
#[no_mangle]
pub unsafe extern "C" fn eb_fetch_progress(call: *mut EbFetchCall, done: u64, total: i64) {
    if let Some(call) = call.as_mut() {
        let total = u64::try_from(total).ok();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (call.progress)(done, total)));
    }
}

/// Not zero when the reader has cancelled: stop and return `EB_FETCH_CANCELLED`.
///
/// # Safety
/// `call` is the one `fetch` was given, during that call.
#[no_mangle]
pub unsafe extern "C" fn eb_fetch_cancelled(call: *const EbFetchCall) -> i32 {
    match call.as_ref() {
        Some(call) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (call.cancelled)() as i32)).unwrap_or(1),
        None => 1,
    }
}

/// Says why the request failed, before `fetch` returns `EB_FETCH_FAILED` (for the logs and the message shown).
///
/// # Safety
/// `call` is the one `fetch` was given, during that call; `message` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_fetch_fail(call: *mut EbFetchCall, message: *const c_char) {
    if let (Some(call), Ok(Some(message))) = (call.as_mut(), optional_text(message, "message")) {
        call.message = Some(message.to_string());
    }
}

/// The opaque handle C holds.
pub struct EbInstaller {
    installer: RwLock<Installer>,
}

impl EbInstaller {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Installer> {
        self.installer.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Installer> {
        self.installer.write().unwrap_or_else(|e| e.into_inner())
    }
}

pub(crate) fn fetch_failure(e: Error) -> Failure {
    let code = e.code();
    let message = e.to_string();
    let failure = match e {
        Error::Fetch(FetchError::Cancelled) => return Failure::new(EB_ERR_CANCELLED, message),
        Error::NoSource(_) | Error::NotOffered(_) | Error::NotRefreshed(_) => Failure::not_found(message),
        Error::Unusable(_) | Error::Fetch(FetchError::Unavailable) => Failure::new(EB_ERR_UNSUPPORTED, message),
        Error::BadDownload(_) => Failure::new(EB_ERR_CORRUPT, message),
        Error::Library(e) => library_failure(e),
        Error::Io(e) => e.into(),
        Error::Fetch(FetchError::Status(status)) => {
            return Failure::new(EB_ERR_FETCH, message).with(json!({ "swordCode": code, "httpStatus": status }))
        }
        Error::Fetch(_) | Error::Missing(_) => Failure::new(EB_ERR_FETCH, message),
    };
    failure.with(json!({ "swordCode": code }))
}

fn source_json(source: &Source) -> Value {
    json!({
        "caption": source.caption,
        "protocol": source.protocol.name(),
        "host": source.host,
        "directory": source.directory,
        "uid": source.uid,
        "packagePreference": source.package_preference,
        "usable": source.protocol != Protocol::Ftp,
    })
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::New => "new",
        Status::Updated => "updated",
        Status::Older => "older",
        Status::Same => "same",
    }
}

/// A progress for `ebfetch`'s calls.
fn reporter(progress: Progress) -> impl FnMut(u64, u64) {
    move |done, total| progress.report(done, total)
}

/// Opens the installer of the sources file in `folder` (`InstallMgr.conf`, written with the default sources when there
/// is none; each source's list of modules kept beside it), fetching through `fetcher` (copied; may be null: nothing
/// can be fetched).
///
/// # Safety
/// `folder` is a C string; `fetcher` null or valid; `installer` and `out` are valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_open(
    folder: *const c_char,
    fetcher: *const EbFetcher,
    installer: *mut *mut EbInstaller,
    out: *mut EbBuffer,
) -> i32 {
    if let Some(installer) = installer.as_mut() {
        *installer = std::ptr::null_mut();
    }
    // taken before anything can fail, so `release` is called whatever happens
    let host = fetcher.as_ref().map(|f| HostFetch(*f));
    answer(out, || {
        let slot = installer.as_mut().ok_or_else(|| Failure::argument("no place for the installer"))?;
        let folder = Path::new(text(folder, "folder")?);
        let fetch: Arc<dyn Fetch> = match host {
            Some(host) => Arc::new(host),
            None => {
                Arc::new(HostFetch(EbFetcher { context: std::ptr::null_mut(), fetch: None, size: None, release: None }))
            }
        };
        let opened = Installer::open(folder, fetch)?;
        *slot = Box::into_raw(Box::new(EbInstaller { installer: RwLock::new(opened) }));
        Ok(Value::Null)
    })
}

/// Closes an installer (its fetcher's `release` is called); the handle must not be used again.
///
/// # Safety
/// `installer` is null or a handle from `eb_installer_open`, not closed before.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_close(installer: *mut EbInstaller) {
    if !installer.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(Box::from_raw(installer))));
    }
}

/// The sources, in the file's order: an array of `{"caption", "protocol" ("HTTPS", "HTTP", "FTP"), "host",
/// "directory", "uid", "packagePreference", "usable"}`.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_sources(installer: *const EbInstaller, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        Ok(Value::Array(installer.read().sources().list().iter().map(source_json).collect()))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewSource {
    caption: String,
    protocol: String,
    host: String,
    directory: String,
    #[serde(default)]
    uid: Option<String>,
    #[serde(default)]
    package_preference: bool,
}

/// Adds a source, given as a JSON object as `eb_installer_sources` lists them ("uid", "packagePreference" and "usable"
/// may be left out; the uid is then made from the caption): true, or false when there is one of that caption.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `source` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_add_source(
    installer: *const EbInstaller,
    source: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let new: NewSource = json_arg(source, "source")?;
        let protocol =
            Protocol::parse(&new.protocol).ok_or_else(|| Failure::argument(format!("no protocol {}", new.protocol)))?;
        let uid = new.uid.filter(|u| !u.is_empty()).unwrap_or_else(|| {
            new.caption.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
        });
        let source = Source {
            caption: new.caption,
            protocol,
            host: new.host,
            directory: new.directory,
            uid,
            package_preference: new.package_preference,
        };
        Ok(Value::Bool(installer.write().sources_mut().add(source)?))
    })
}

/// Removes the source of that caption, and its list of modules: true, or false when there is none.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `caption` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_remove_source(
    installer: *const EbInstaller,
    caption: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let caption = text(caption, "caption")?;
        Ok(Value::Bool(installer.write().sources_mut().remove(caption)?))
    })
}

/// Writes the default sources in place of the file's.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_reset_sources(installer: *const EbInstaller, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let mut installer = installer.write();
        let folder = installer.sources().folder().to_path_buf();
        *installer.sources_mut() = ebfetch::Sources::reset(&folder)?;
        Ok(Value::Null)
    })
}

/// Fetches CrossWire's master list of repositories and adds those not yet sources: an array of the captions added.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `progress` null or valid for the call; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_sync(
    installer: *const EbInstaller,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let added = installer.write().sync_master_list(&|| progress.cancelled()).map_err(fetch_failure)?;
        Ok(json!(added))
    })
}

/// Fetches a source's list of modules (`mods.d.tar.gz`), in place of the one kept; progress in bytes.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `caption` a C string; `progress` null or valid for the call;
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_refresh(
    installer: *const EbInstaller,
    caption: *const c_char,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let caption = text(caption, "caption")?;
        installer.read().refresh(caption, &mut reporter(progress), &|| progress.cancelled()).map_err(fetch_failure)?;
        Ok(Value::Null)
    })
}

/// A module a source offers, against the installed copy: its object with "status", and "locked" only when a key is still
/// to be entered (installing over an unlocked copy keeps its key).
fn offered_json(offered: &Offered, installed: &Library) -> Value {
    let mut value = module_json(&offered.module, None);
    value["status"] = json!(status_name(offered.status));
    let unlocked_here = |m: &Module| m.is_encrypted() && !m.is_locked();
    if installed.module(offered.module.name()).is_some_and(unlocked_here) {
        value["locked"] = json!(false);
    }
    value
}

fn languages_json<T>(languages: &[Language<T>], works: &str, work: impl Fn(&T) -> Value) -> Value {
    let language = |l: &Language<T>| {
        json!({
            "code": l.code, "name": l.name, "ownName": l.own_name, works: l.works.iter().map(&work).collect::<Vec<_>>(),
        })
    };
    Value::Array(languages.iter().map(language).collect())
}

/// What a refreshed source offers, for a download screen: an array of `{"kind", "languages": [{"code", "name", "ownName",
/// "modules": [module]}]}`, Bibles first, then commentaries, dictionaries and devotionals (a kind it has none of left
/// out); the languages by their English names, one for each however the confs write it, and the modules by name. Each
/// module is against the copy installed in `library`: "status" is "new", "updated", "older" or "same", and "locked" is
/// false when the copy has its key. Left out: the modules of no kind the apps show, and those SWORD calls questionable.
/// A module eBiblia does not read is there, with why ("refused").
///
/// # Safety
/// The handles are from `eb_installer_open` and `eb_library_open`; `caption` a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_offered(
    installer: *const EbInstaller,
    caption: *const c_char,
    library: *const EbLibrary,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let library = handle(library, "library")?;
        let caption = text(caption, "caption")?;
        let installed = library.current();
        let offered = installer.read().offered(caption, &installed).map_err(fetch_failure)?;
        let kinds = by_kind(offered).into_iter().map(|(kind, languages)| {
            let languages = languages_json(&languages, "modules", |o| offered_json(o, &installed));
            json!({ "kind": kind_name(kind), "languages": languages })
        });
        Ok(Value::Array(kinds.collect()))
    })
}

/// A module a refreshed source offers, by name.
fn offered_module(installer: &EbInstaller, caption: &str, name: &str) -> Result<Module, Failure> {
    let offered = installer.read().offered_library(caption).map_err(fetch_failure)?;
    let module = offered.module(name).cloned();
    module.ok_or_else(|| Failure::not_found(format!("the source does not offer {name}")))
}

/// One module a refreshed source offers, any it has: its object against the copy installed in `library`, as
/// `eb_installer_offered` gives it.
///
/// # Safety
/// The handles are from `eb_installer_open` and `eb_library_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_offered_module(
    installer: *const EbInstaller,
    caption: *const c_char,
    name: *const c_char,
    library: *const EbLibrary,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let library = handle(library, "library")?;
        let (caption, name) = (text(caption, "caption")?, text(name, "module name")?);
        let installed = library.current();
        let offered = installer.read().offered_module(caption, name, &installed).map_err(fetch_failure)?;
        Ok(offered_json(&offered, &installed))
    })
}

/// A value from the conf of a module a refreshed source offers ("InstallSize", "About", ...): a string or null.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_offered_config_entry(
    installer: *const EbInstaller,
    caption: *const c_char,
    name: *const c_char,
    key: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let module = offered_module(installer, text(caption, "caption")?, text(name, "module name")?)?;
        Ok(json!(module.conf.get(text(key, "key")?)))
    })
}

/// The About page of a module a refreshed source offers, as `eb_library_about` gives an installed one's;
/// `current_version` (null for none) is the installed copy's.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; the strings are C strings or null; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_offered_about(
    installer: *const EbInstaller,
    caption: *const c_char,
    name: *const c_char,
    current_version: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let module = offered_module(installer, text(caption, "caption")?, text(name, "module name")?)?;
        Ok(about_json(&about_fields(&module, optional_text(current_version, "version")?)))
    })
}

/// Downloads a module a refreshed source offers and installs it into `library` (a module eBiblia does not read is
/// refused before anything is fetched; an older copy is replaced); progress in bytes. As `eb_library_install_folder`:
/// an array of `{"name", "installed", "error", "message"}`.
///
/// # Safety
/// The handles are from `eb_installer_open` and `eb_library_open`; the strings are C strings; `progress` null or valid
/// for the call; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_install(
    installer: *const EbInstaller,
    caption: *const c_char,
    name: *const c_char,
    library: *const EbLibrary,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let library = handle(library, "library")?;
        let (caption, name) = (text(caption, "caption")?, text(name, "module name")?);
        let results = library.change_with(|own| {
            installer
                .read()
                .install(caption, name, own, &mut reporter(progress), &|| progress.cancelled())
                .map_err(fetch_failure)
        })?;
        for result in &results {
            library.forget(&result.name);
        }
        Ok(crate::library::installed_json(&results))
    })
}

/// The repositories of USFM Bibles: those in the apps' `Repositories.json` (its text, `{"version": 1,
/// "repositories": [...]}`), or with null the apps' own list (eBible.org): an array of `{"id", "caption", "format",
/// "homepage", "catalogue", "download", "details"}`.
///
/// # Safety
/// `repositories_json` is null or a C string; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_usfm_repositories(repositories_json: *const c_char, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let list = match optional_text(repositories_json, "repositories")? {
            Some(json) => ebfetch::parse_repositories(json.as_bytes()),
            None => ebfetch::default_repositories(),
        };
        Ok(json!(list))
    })
}

/// A repository's catalogue: the copy kept from the last download, or a fresh one when there is none or `refresh` is
/// not zero. `repository` is one of `eb_usfm_repositories`' objects. An array of `{"code", "name", "ownName", "bibles":
/// [record]}`: the languages by their English names, with the names most of the catalogue's records give them ("ownName"
/// null when none does), and each one's Bibles by title.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; `repository` a C string; `progress` null or valid for the call;
/// `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_usfm_catalogue(
    installer: *const EbInstaller,
    repository: *const c_char,
    refresh: i32,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let repository: UsfmRepository = json_arg(repository, "repository")?;
        let catalogue = installer
            .read()
            .usfm_catalogue(&repository, refresh != 0, &|| progress.cancelled())
            .map_err(fetch_failure)?;
        Ok(languages_json(&by_language(catalogue), "bibles", |record| json!(record)))
    })
}

/// The size in bytes of a Bible's download, when the server says (through the fetcher's `size`): a number or null.
///
/// # Safety
/// `installer` is a handle from `eb_installer_open`; the strings are C strings; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_usfm_size(
    installer: *const EbInstaller,
    repository: *const c_char,
    id: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let repository: UsfmRepository = json_arg(repository, "repository")?;
        Ok(json!(installer.read().usfm_download_size(&repository, text(id, "id")?)))
    })
}

/// Downloads a Bible a repository's catalogue offers (`record`, one of `eb_installer_usfm_catalogue`'s) and installs
/// it into the library's USFM folder in place of an earlier copy; refused (`EB_ERR_UNSUPPORTED`) when the download
/// holds no book of the Bible. Progress in bytes. The Bible's object, as `eb_library_usfm_bibles` lists them.
///
/// # Safety
/// The handles are from `eb_installer_open` and `eb_library_open`; the strings are C strings; `progress` null or valid
/// for the call; `out` is valid.
#[no_mangle]
pub unsafe extern "C" fn eb_installer_install_usfm(
    installer: *const EbInstaller,
    repository: *const c_char,
    record: *const c_char,
    library: *const EbLibrary,
    progress: *const EbProgress,
    out: *mut EbBuffer,
) -> i32 {
    let progress = Progress::from(progress);
    answer(out, || {
        let installer = handle(installer, "installer")?;
        let library = handle(library, "library")?;
        let repository: UsfmRepository = json_arg(repository, "repository")?;
        let record: UsfmRecord = json_arg(record, "record")?;
        let bible = library.change_with(|own| {
            installer
                .read()
                .install_usfm(&repository, &record, own, &mut reporter(progress), &|| progress.cancelled())
                .map_err(|e| match e {
                    Error::Library(e) => library_failure(e),
                    other => fetch_failure(other),
                })
        })?;
        library.forget(bible.name());
        Ok(bible_json(&bible))
    })
}
