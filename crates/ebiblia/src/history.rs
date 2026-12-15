// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A reader's history (`ebuserdata::history`): one file, opened and changed under a lock. An entry's date is the library's
//! clock.

use ebuserdata::history::{Entry, History};
use serde_json::{json, Value};
use std::ffi::c_char;
use std::path::Path;
use std::sync::Mutex;

use crate::bookmarks::{failure, now, place_json, Place};
use crate::{answer, handle, json_arg, lock, optional_text, text, EbBuffer, Failure};

/// The opaque handle C holds.
pub struct EbHistory {
    history: Mutex<History>,
}

fn entry_json(entry: &Entry) -> Value {
    json!({ "reference": place_json(&entry.reference), "module": entry.module, "date": entry.date })
}

unsafe fn history<'a>(history: *const EbHistory) -> Result<std::sync::MutexGuard<'a, History>, Failure> {
    Ok(lock(&handle(history, "history")?.history))
}

/// # Safety
/// `file` is a C string; `history` points to a handle's place; `out` to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_history_open(file: *const c_char, history: *mut *mut EbHistory, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let place = history.as_mut().ok_or_else(|| Failure::argument("no place for the handle"))?;
        *place = std::ptr::null_mut();
        let opened = History::open(Path::new(text(file, "file")?)).map_err(failure)?;
        *place = Box::into_raw(Box::new(EbHistory { history: Mutex::new(opened) }));
        Ok(Value::Null)
    })
}

/// # Safety
/// `history` is null or a handle `eb_history_open` gave, not used again.
#[no_mangle]
pub unsafe extern "C" fn eb_history_close(history: *mut EbHistory) {
    if !history.is_null() {
        drop(Box::from_raw(history));
    }
}

/// # Safety
/// `history` is an open handle; `out` points to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_history_read_only(history: *const EbHistory, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(Value::Bool(self::history(history)?.read_only())))
}

/// # Safety
/// As `eb_history_read_only`.
#[no_mangle]
pub unsafe extern "C" fn eb_history_entries(history: *const EbHistory, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(self::history(history)?.entries().iter().map(entry_json).collect::<Value>()))
}

/// # Safety
/// As `eb_history_read_only`; `reference` is a C string, `module` null or one.
#[no_mangle]
pub unsafe extern "C" fn eb_history_add(
    history: *const EbHistory,
    reference: *const c_char,
    module: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let reference = json_arg::<Place>(reference, "reference")?.reference()?;
        let module = optional_text(module, "module")?;
        self::history(history)?.add(reference, module, now()).map_err(failure)?;
        Ok(Value::Null)
    })
}

/// # Safety
/// As `eb_history_read_only`.
#[no_mangle]
pub unsafe extern "C" fn eb_history_remove(history: *const EbHistory, index: i32, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        let index = usize::try_from(index).map_err(|_| Failure::argument(format!("no entry {index}")))?;
        self::history(history)?.remove(index).map_err(failure)?;
        Ok(Value::Null)
    })
}

/// # Safety
/// As `eb_history_read_only`.
#[no_mangle]
pub unsafe extern "C" fn eb_history_clear(history: *const EbHistory, out: *mut EbBuffer) -> i32 {
    answer(out, || {
        self::history(history)?.clear().map_err(failure)?;
        Ok(Value::Null)
    })
}
