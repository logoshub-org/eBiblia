// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! eBiblia's one C interface: the library of installed modules and
//! USFM Bibles, reading, the text's rules, versifications and references, downloads through the platform's HTTP, the search, and the reader's
//! records (bookmarks, history, reading progress), for the apps' Swift and Kotlin APIs. The header is `include/ebiblia.h`; its comments are the contract.
//!
//! Every call that gives something back fills an `EbBuffer` and returns a status: `EB_OK` with the result, or a negative
//! code with `{"error": …, "message": …}` (JSON). A result is JSON (UTF-8), except the four bulky ones (a chapter, a
//! dictionary's keys, search hits, a chapter's verses as text), which are a table (`Table`): numbers and UTF-8 text laid
//! out flat, read in place without parsing. The buffer is the library's, 8-byte aligned, freed with
//! `eb_buffer_free`. Every call catches a panic and reports it as `EB_ERR_PANIC`, so nothing unwinds into C. Handles may
//! be used from any thread; long calls (installing, building an index) do not hold the library's lock while they work,
//! so reading goes on meanwhile.

mod bookmarks;
mod history;
mod installer;
#[cfg(feature = "jni")]
mod jni;
mod library;
mod read;
mod reading_progress;
mod resolver;
mod rules;
mod search;
mod study;
mod text;
mod versification;

use serde_json::{json, Value};
use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard};

// everything C sees, for Rust callers and the tests
pub use bookmarks::*;
pub use history::*;
pub use installer::*;
pub use library::*;
pub use read::*;
pub use reading_progress::*;
pub use resolver::*;
pub use rules::*;
pub use search::*;
pub use study::*;
pub use text::*;
pub use versification::*;

pub const EB_OK: i32 = 0;
/// A null or non-UTF-8 argument, JSON that does not read, a number out of range.
pub const EB_ERR_ARGUMENT: i32 = -1;
/// No such module, Bible, chapter, entry, source or file.
pub const EB_ERR_NOT_FOUND: i32 = -2;
/// The module is enciphered and has no key.
pub const EB_ERR_LOCKED: i32 = -3;
/// The key does not open the module.
pub const EB_ERR_WRONG_KEY: i32 = -4;
/// eBiblia does not read it (a driver, versification or format it leaves out), or the call does not apply to it.
pub const EB_ERR_UNSUPPORTED: i32 = -5;
pub const EB_ERR_IO: i32 = -6;
pub const EB_ERR_CANCELLED: i32 = -7;
/// A download failed: `swordCode` (SWORD's code for the failure) and `httpStatus` say how.
pub const EB_ERR_FETCH: i32 = -8;
/// A module's files, a download or an index that cannot be read.
pub const EB_ERR_CORRUPT: i32 = -9;
/// The module has no search index (or one made from an older copy, or in another format): build it first.
pub const EB_ERR_NO_INDEX: i32 = -10;
pub const EB_ERR_PANIC: i32 = -99;

/// Bytes the library made: JSON (UTF-8) or a table. 8-byte aligned. Free with `eb_buffer_free`.
#[repr(C)]
pub struct EbBuffer {
    pub data: *mut u8,
    pub len: usize,
}

/// Every buffer's alignment, so a table's numbers can be read in place.
const ALIGN: usize = 8;

fn layout(len: usize) -> std::alloc::Layout {
    std::alloc::Layout::from_size_align(len.max(1), ALIGN).expect("a buffer's size")
}

impl EbBuffer {
    fn empty() -> EbBuffer {
        EbBuffer { data: std::ptr::null_mut(), len: 0 }
    }

    /// The bytes in a buffer of the library's, aligned.
    fn from_bytes(bytes: &[u8]) -> EbBuffer {
        unsafe {
            let data = std::alloc::alloc(layout(bytes.len()));
            if data.is_null() {
                std::alloc::handle_alloc_error(layout(bytes.len()));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            EbBuffer { data, len: bytes.len() }
        }
    }
}

/// Frees a buffer the library filled, and empties it; an empty one is left as it is.
///
/// # Safety
/// `buffer` is null or points to a buffer this library filled (or emptied), not changed since.
#[no_mangle]
pub unsafe extern "C" fn eb_buffer_free(buffer: *mut EbBuffer) {
    let Some(buffer) = buffer.as_mut() else { return };
    if !buffer.data.is_null() {
        std::alloc::dealloc(buffer.data, layout(buffer.len));
    }
    *buffer = EbBuffer::empty();
}

/// A bulky result laid out flat (the header's `eb_table`): `rows` and `columns` (u32), then `rows × columns` u32 cells,
/// row by row, then the UTF-8 text the string cells point into (a string is two cells: its start in the text and its
/// length in bytes). Little-endian.
pub(crate) struct Table {
    columns: usize,
    cells: Vec<u32>,
    text: Vec<u8>,
}

impl Table {
    pub(crate) fn new(columns: usize) -> Table {
        Table { columns, cells: Vec::new(), text: Vec::new() }
    }

    /// A table whose text is `text` as it is (a chapter's, which its entries point into).
    pub(crate) fn with_text(columns: usize, text: Vec<u8>) -> Table {
        Table { columns, cells: Vec::new(), text }
    }

    /// Text added: its (start, length) cells.
    pub(crate) fn text(&mut self, s: &str) -> [u32; 2] {
        let start = self.text.len() as u32;
        self.text.extend_from_slice(s.as_bytes());
        [start, s.len() as u32]
    }

    pub(crate) fn row(&mut self, cells: &[u32]) {
        debug_assert_eq!(cells.len(), self.columns);
        self.cells.extend_from_slice(cells);
    }

    pub(crate) fn rows(&self) -> usize {
        self.cells.len() / self.columns.max(1)
    }
}

/// What a call gives back, as the bytes of its buffer.
pub(crate) trait Payload {
    fn into_bytes(self) -> Vec<u8>;
}

impl Payload for Value {
    fn into_bytes(self) -> Vec<u8> {
        serde_json::to_vec(&self).unwrap_or_else(|_| b"null".to_vec())
    }
}

impl Payload for Table {
    fn into_bytes(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + 4 * self.cells.len() + self.text.len());
        out.extend_from_slice(&(self.rows() as u32).to_le_bytes());
        out.extend_from_slice(&(self.columns as u32).to_le_bytes());
        for cell in &self.cells {
            out.extend_from_slice(&cell.to_le_bytes());
        }
        out.extend_from_slice(&self.text);
        out
    }
}

/// The library's version ("0.1.0"), a static string.
#[no_mangle]
pub extern "C" fn eb_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// Why a call failed: its status code and the JSON that goes with it.
#[derive(Debug)]
pub(crate) struct Failure {
    code: i32,
    message: String,
    /// More to say: a download's codes.
    extra: Option<Value>,
}

impl Failure {
    pub(crate) fn new(code: i32, message: impl Into<String>) -> Failure {
        Failure { code, message: message.into(), extra: None }
    }

    pub(crate) fn argument(message: impl Into<String>) -> Failure {
        Failure::new(EB_ERR_ARGUMENT, message)
    }

    pub(crate) fn not_found(message: impl Into<String>) -> Failure {
        Failure::new(EB_ERR_NOT_FOUND, message)
    }

    pub(crate) fn with(mut self, extra: Value) -> Failure {
        self.extra = Some(extra);
        self
    }

    fn name(&self) -> &'static str {
        match self.code {
            EB_ERR_ARGUMENT => "argument",
            EB_ERR_NOT_FOUND => "notFound",
            EB_ERR_LOCKED => "locked",
            EB_ERR_WRONG_KEY => "wrongKey",
            EB_ERR_UNSUPPORTED => "unsupported",
            EB_ERR_IO => "io",
            EB_ERR_CANCELLED => "cancelled",
            EB_ERR_FETCH => "fetch",
            EB_ERR_CORRUPT => "corrupt",
            EB_ERR_NO_INDEX => "noIndex",
            _ => "panic",
        }
    }

    fn json(&self) -> Value {
        let mut value = json!({ "error": self.name(), "message": self.message });
        if let (Some(Value::Object(extra)), Value::Object(map)) = (&self.extra, &mut value) {
            map.extend(extra.clone());
        }
        value
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Failure {
        let code = if e.kind() == std::io::ErrorKind::NotFound { EB_ERR_NOT_FOUND } else { EB_ERR_IO };
        Failure::new(code, e.to_string())
    }
}

/// Runs a call: fills `out` with its result (or its failure's JSON) and returns its status. A panic is `EB_ERR_PANIC`.
pub(crate) unsafe fn answer<T: Payload>(out: *mut EbBuffer, body: impl FnOnce() -> Result<T, Failure>) -> i32 {
    let Some(out) = out.as_mut() else { return EB_ERR_ARGUMENT };
    *out = EbBuffer::empty();
    let result = catch_unwind(AssertUnwindSafe(|| body().map(Payload::into_bytes))).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic".into());
        Err(Failure::new(EB_ERR_PANIC, message))
    });
    let (code, bytes) = match result {
        Ok(bytes) => (EB_OK, bytes),
        Err(failure) => (failure.code, failure.json().into_bytes()),
    };
    *out = EbBuffer::from_bytes(&bytes);
    code
}

/// A C string argument, which must be there and be UTF-8.
pub(crate) unsafe fn text<'a>(p: *const c_char, what: &str) -> Result<&'a str, Failure> {
    optional_text(p, what)?.ok_or_else(|| Failure::argument(format!("no {what}")))
}

/// A C string argument that may be null.
pub(crate) unsafe fn optional_text<'a>(p: *const c_char, what: &str) -> Result<Option<&'a str>, Failure> {
    if p.is_null() {
        return Ok(None);
    }
    CStr::from_ptr(p).to_str().map(Some).map_err(|_| Failure::argument(format!("the {what} is not UTF-8")))
}

/// A JSON argument, read into `T`.
pub(crate) unsafe fn json_arg<T: serde::de::DeserializeOwned>(p: *const c_char, what: &str) -> Result<T, Failure> {
    serde_json::from_str(text(p, what)?).map_err(|e| Failure::argument(format!("the {what} does not read: {e}")))
}

/// A handle argument.
pub(crate) unsafe fn handle<'a, T>(p: *const T, what: &str) -> Result<&'a T, Failure> {
    p.as_ref().ok_or_else(|| Failure::argument(format!("no {what}")))
}

/// A lock, taken even when a panic left it poisoned (every call catches its panics, and the state is kept consistent by
/// replacing it whole).
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a long call reports to, and asks whether it should stop: the host's functions and its context. Either may be
/// null.
#[repr(C)]
pub struct EbProgress {
    pub context: *mut std::ffi::c_void,
    /// Done so far and in all (bytes for a download, chapters or books for an index; `total` 0 when not known).
    pub report: Option<unsafe extern "C" fn(context: *mut std::ffi::c_void, done: u64, total: u64)>,
    /// Not zero when the reader has cancelled.
    pub cancelled: Option<unsafe extern "C" fn(context: *mut std::ffi::c_void) -> i32>,
}

/// An `EbProgress` from C, or none.
#[derive(Clone, Copy)]
pub(crate) struct Progress(Option<&'static EbProgress>);

impl Progress {
    pub(crate) unsafe fn from(p: *const EbProgress) -> Progress {
        // it is used only during the call that was given it
        Progress(p.as_ref().map(|r| &*(r as *const EbProgress)))
    }

    pub(crate) fn report(&self, done: u64, total: u64) {
        if let Some(EbProgress { context, report: Some(report), .. }) = self.0 {
            unsafe { report(*context, done, total) }
        }
    }

    pub(crate) fn cancelled(&self) -> bool {
        match self.0 {
            Some(EbProgress { context, cancelled: Some(cancelled), .. }) => unsafe { cancelled(*context) != 0 },
            _ => false,
        }
    }
}
