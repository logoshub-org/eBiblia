// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The days of a devotional or reading plan a reader has read (`ebuserdata::reading_progress`): one file, opened and changed under
//! a lock. A day is "yyyy-MM-dd", of the Gregorian calendar.

use ebuserdata::reading_progress::{Day, ReadingProgress};
use serde_json::Value;
use std::ffi::c_char;
use std::path::Path;
use std::sync::Mutex;

use crate::bookmarks::failure;
use crate::{answer, handle, lock, text, EbBuffer, Failure};

/// The opaque handle C holds.
pub struct EbReadingProgress {
    days: Mutex<ReadingProgress>,
}

unsafe fn days<'a>(
    reading_progress: *const EbReadingProgress,
) -> Result<std::sync::MutexGuard<'a, ReadingProgress>, Failure> {
    Ok(lock(&handle(reading_progress, "reading progress")?.days))
}

unsafe fn day(p: *const c_char) -> Result<Day, Failure> {
    let given = text(p, "day")?;
    Day::parse(given).ok_or_else(|| Failure::argument(format!("not a day: {given}")))
}

/// # Safety
/// `file` is a C string; `reading_progress` points to a handle's place; `out` to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_open(
    file: *const c_char,
    reading_progress: *mut *mut EbReadingProgress,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let place = reading_progress.as_mut().ok_or_else(|| Failure::argument("no place for the handle"))?;
        *place = std::ptr::null_mut();
        let opened = ReadingProgress::open(Path::new(text(file, "file")?)).map_err(failure)?;
        *place = Box::into_raw(Box::new(EbReadingProgress { days: Mutex::new(opened) }));
        Ok(Value::Null)
    })
}

/// # Safety
/// `reading_progress` is null or a handle `eb_reading_progress_open` gave, not used again.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_close(reading_progress: *mut EbReadingProgress) {
    if !reading_progress.is_null() {
        drop(Box::from_raw(reading_progress));
    }
}

/// # Safety
/// `reading_progress` is an open handle; `out` points to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_read_only(
    reading_progress: *const EbReadingProgress,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || Ok(Value::Bool(days(reading_progress)?.read_only())))
}

/// # Safety
/// As `eb_reading_progress_read_only`; `module` and `day` are C strings.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_is_read(
    reading_progress: *const EbReadingProgress,
    module: *const c_char,
    day: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let (module, day) = (text(module, "module")?, self::day(day)?);
        Ok(Value::Bool(days(reading_progress)?.is_read(module, day)))
    })
}

/// # Safety
/// As `eb_reading_progress_read_only`; `module` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_days(
    reading_progress: *const EbReadingProgress,
    module: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let module = text(module, "module")?;
        Ok(days(reading_progress)?.days(module).iter().map(|d| Value::String(d.to_string())).collect::<Value>())
    })
}

/// # Safety
/// As `eb_reading_progress_read_only`; `module` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_count(
    reading_progress: *const EbReadingProgress,
    module: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let module = text(module, "module")?;
        Ok(Value::from(days(reading_progress)?.count(module)))
    })
}

/// # Safety
/// As `eb_reading_progress_read_only`; `module` and `day` are C strings.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_set(
    reading_progress: *const EbReadingProgress,
    module: *const c_char,
    day: *const c_char,
    read: i32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let (module, day) = (text(module, "module")?, self::day(day)?);
        Ok(Value::Bool(days(reading_progress)?.set_read(module, day, read != 0).map_err(failure)?))
    })
}

/// # Safety
/// As `eb_reading_progress_read_only`; `module` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_reading_progress_clear(
    reading_progress: *const EbReadingProgress,
    module: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let module = text(module, "module")?;
        Ok(Value::Bool(days(reading_progress)?.clear(module).map_err(failure)?))
    })
}
