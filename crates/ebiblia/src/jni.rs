// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The JNI glue for Android's Kotlin library (`Android/ebiblia`, `org.logoshub.ebiblia.EbNative`): a native method per C
//! call, which takes Java strings, numbers and handles, calls the C function, and gives its JSON as a `byte[]` (UTF-8),
//! or throws `EbException(status, json)`. Progress is a Kotlin `EbProgress`; the app's HTTP an `EbFetcher`, whose
//! `fetch` is handed an `EbFetchCall`. Written on `jni-sys`, JNI's C interface as it is; built with the `jni` feature.
//!
//! Strings cross as UTF-16 (`GetStringRegion`, `NewString`), not JNI's modified UTF-8, so every character arrives as it
//! is. A Kotlin callback that throws is taken as "stop" (`cancelled`), a failed request (`fetch`) or nothing (`report`),
//! and its exception cleared, so none is pending when the library goes on.

use crate::*;
use jni_sys::{
    jboolean, jbyteArray, jclass, jint, jlong, jmethodID, jobject, jobjectArray, jstring, jvalue, JNIEnv, JavaVM,
};
use std::ffi::{c_char, c_void, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{null, null_mut};

type Env = *mut JNIEnv;

unsafe fn jni<'a>(env: Env) -> &'a jni_sys::JNINativeInterface__1_6 {
    &(**env).v1_6
}

const EXCEPTION: &[u8] = b"org/logoshub/ebiblia/EbException\0";
const FETCH_CALL: &[u8] = b"org/logoshub/ebiblia/EbFetchCall\0";

fn c(s: &[u8]) -> *const c_char {
    s.as_ptr() as *const c_char
}

/// Throws `EbException(status, json)`.
unsafe fn throw(env: Env, status: i32, json: &[u8]) {
    let f = jni(env);
    if (f.ExceptionCheck)(env) {
        return;
    }
    let class = (f.FindClass)(env, c(EXCEPTION));
    if class.is_null() {
        return; // FindClass threw NoClassDefFoundError
    }
    let init = (f.GetMethodID)(env, class, c(b"<init>\0"), c(b"(I[B)V\0"));
    let array = byte_array(env, json);
    if init.is_null() || array.is_null() {
        return;
    }
    let args = [jvalue { i: status }, jvalue { l: array }];
    let exception = (f.NewObjectA)(env, class, init, args.as_ptr());
    if !exception.is_null() {
        (f.Throw)(env, exception);
    }
}

/// Throws an argument failure made here (a string Java gave that C cannot take).
unsafe fn throw_argument(env: Env, message: &str) {
    let json = serde_json::json!({ "error": "argument", "message": message }).to_string();
    throw(env, EB_ERR_ARGUMENT, json.as_bytes());
}

unsafe fn byte_array(env: Env, bytes: &[u8]) -> jbyteArray {
    let f = jni(env);
    let Ok(len) = i32::try_from(bytes.len()) else { return null_mut() };
    let array = (f.NewByteArray)(env, len);
    if !array.is_null() {
        (f.SetByteArrayRegion)(env, array, 0, len, bytes.as_ptr() as *const i8);
    }
    array
}

/// A Java string as Rust's (from its UTF-16, so every character is kept).
unsafe fn rust_string(env: Env, s: jstring) -> String {
    let f = jni(env);
    let len = (f.GetStringLength)(env, s);
    let mut units = vec![0u16; len.max(0) as usize];
    (f.GetStringRegion)(env, s, 0, len, units.as_mut_ptr());
    String::from_utf16_lossy(&units)
}

unsafe fn java_string(env: Env, s: &str) -> jstring {
    let units: Vec<u16> = s.encode_utf16().collect();
    (jni(env).NewString)(env, units.as_ptr(), units.len() as i32)
}

/// A string argument for C: None for Java's null. Err (an exception thrown) for one holding a zero character.
unsafe fn optional(env: Env, s: jstring, what: &str) -> Result<Option<CString>, ()> {
    if s.is_null() {
        return Ok(None);
    }
    match CString::new(rust_string(env, s)) {
        Ok(s) => Ok(Some(s)),
        Err(_) => {
            throw_argument(env, &format!("the {what} holds a zero character"));
            Err(())
        }
    }
}

unsafe fn required(env: Env, s: jstring, what: &str) -> Result<CString, ()> {
    match optional(env, s, what)? {
        Some(s) => Ok(s),
        None => {
            throw_argument(env, &format!("no {what}"));
            Err(())
        }
    }
}

/// A `byte[]` argument's bytes, copied (a chapter's take microseconds). Err (an exception thrown) for null.
unsafe fn rust_bytes(env: Env, array: jbyteArray, what: &str) -> Result<Vec<u8>, ()> {
    if array.is_null() {
        throw_argument(env, &format!("no {what}"));
        return Err(());
    }
    let f = jni(env);
    let len = (f.GetArrayLength)(env, array);
    let mut bytes = vec![0u8; len.max(0) as usize];
    (f.GetByteArrayRegion)(env, array, 0, len, bytes.as_mut_ptr() as *mut i8);
    Ok(bytes)
}

fn ptr(s: &Option<CString>) -> *const c_char {
    s.as_ref().map_or(null(), |s| s.as_ptr())
}

/// Runs a C call and gives its JSON as `byte[]`, or throws `EbException` with it.
unsafe fn give(env: Env, call: impl FnOnce(*mut EbBuffer) -> i32) -> jbyteArray {
    let mut buffer = EbBuffer { data: null_mut(), len: 0 };
    let status = call(&mut buffer);
    let bytes: &[u8] =
        if buffer.data.is_null() { b"null" } else { std::slice::from_raw_parts(buffer.data, buffer.len) };
    let result = if status == EB_OK {
        byte_array(env, bytes)
    } else {
        throw(env, status, bytes);
        null_mut()
    };
    eb_buffer_free(&mut buffer);
    result
}

/// The body of a native method, its panics caught and thrown as `EbException(EB_ERR_PANIC)`.
unsafe fn guarded<T>(env: Env, failed: T, body: impl FnOnce() -> Result<T, ()>) -> T {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(value)) => value,
        Ok(Err(())) => failed,
        Err(_) => {
            throw(env, EB_ERR_PANIC, br#"{"error":"panic","message":"a panic in the JNI glue"}"#);
            failed
        }
    }
}

/// Clears a pending exception a callback threw; true when there was one.
unsafe fn cleared(env: Env) -> bool {
    let f = jni(env);
    if (f.ExceptionCheck)(env) {
        (f.ExceptionClear)(env);
        true
    } else {
        false
    }
}

// ---- Progress: a Kotlin EbProgress, called on the thread that made the call

struct ProgressState {
    env: Env,
    object: jobject,
    report: jmethodID,
    cancelled: jmethodID,
}

/// An `EbProgress` for C over a Kotlin one (or none).
struct JavaProgress {
    _state: Option<Box<ProgressState>>,
    progress: Option<EbProgress>,
}

impl JavaProgress {
    unsafe fn new(env: Env, object: jobject) -> JavaProgress {
        if object.is_null() {
            return JavaProgress { _state: None, progress: None };
        }
        let f = jni(env);
        let class = (f.GetObjectClass)(env, object);
        let report = (f.GetMethodID)(env, class, c(b"report\0"), c(b"(JJ)V\0"));
        let cancelled = (f.GetMethodID)(env, class, c(b"cancelled\0"), c(b"()Z\0"));
        (f.DeleteLocalRef)(env, class);
        if report.is_null() || cancelled.is_null() {
            cleared(env);
            return JavaProgress { _state: None, progress: None };
        }
        let mut state = Box::new(ProgressState { env, object, report, cancelled });
        let context = &mut *state as *mut ProgressState as *mut c_void;
        let progress = EbProgress { context, report: Some(progress_report), cancelled: Some(progress_cancelled) };
        JavaProgress { _state: Some(state), progress: Some(progress) }
    }

    fn as_ptr(&self) -> *const EbProgress {
        self.progress.as_ref().map_or(null(), |p| p as *const EbProgress)
    }
}

unsafe extern "C" fn progress_report(context: *mut c_void, done: u64, total: u64) {
    let s = &*(context as *const ProgressState);
    let args = [jvalue { j: done as jlong }, jvalue { j: total as jlong }];
    (jni(s.env).CallVoidMethodA)(s.env, s.object, s.report, args.as_ptr());
    cleared(s.env);
}

unsafe extern "C" fn progress_cancelled(context: *mut c_void) -> i32 {
    let s = &*(context as *const ProgressState);
    let cancelled = (jni(s.env).CallBooleanMethodA)(s.env, s.object, s.cancelled, null());
    (cancelled || cleared(s.env)) as i32
}

// ---- The app's HTTP: a Kotlin EbFetcher, kept for as long as the installer

struct FetcherState {
    vm: *mut JavaVM,
    object: jobject,
    fetch: jmethodID,
    size: jmethodID,
    call_class: jclass,
    call_init: jmethodID,
    call_close: jmethodID,
}

/// The JNI environment of this thread, attaching it when it is not (the installer is called from Java, so it is).
unsafe fn env_of(vm: *mut JavaVM) -> Option<Env> {
    let mut env: *mut c_void = null_mut();
    let invoke = &(**vm).v1_4;
    if (invoke.GetEnv)(vm, &mut env, jni_sys::JNI_VERSION_1_6) == jni_sys::JNI_OK {
        return Some(env as Env);
    }
    ((invoke.AttachCurrentThread)(vm, &mut env, null_mut()) == jni_sys::JNI_OK).then_some(env as Env)
}

unsafe fn fetcher(env: Env, object: jobject) -> Option<EbFetcher> {
    if object.is_null() {
        return None;
    }
    let f = jni(env);
    let class = (f.GetObjectClass)(env, object);
    let fetch =
        (f.GetMethodID)(env, class, c(b"fetch\0"), c(b"(Ljava/lang/String;Lorg/logoshub/ebiblia/EbFetchCall;)I\0"));
    let size = (f.GetMethodID)(env, class, c(b"size\0"), c(b"(Ljava/lang/String;)J\0"));
    (f.DeleteLocalRef)(env, class);
    // the class is found here, on a thread of the app's, whose class loader knows it
    let call_class = (f.FindClass)(env, c(FETCH_CALL));
    if fetch.is_null() || size.is_null() || call_class.is_null() {
        cleared(env);
        return None;
    }
    let call_init = (f.GetMethodID)(env, call_class, c(b"<init>\0"), c(b"(J)V\0"));
    let call_close = (f.GetMethodID)(env, call_class, c(b"close\0"), c(b"()V\0"));
    let mut vm: *mut JavaVM = null_mut();
    if call_init.is_null() || call_close.is_null() || (f.GetJavaVM)(env, &mut vm) != jni_sys::JNI_OK {
        cleared(env);
        return None;
    }
    let state = Box::new(FetcherState {
        vm,
        object: (f.NewGlobalRef)(env, object),
        fetch,
        size,
        call_class: (f.NewGlobalRef)(env, call_class),
        call_init,
        call_close,
    });
    (f.DeleteLocalRef)(env, call_class);
    Some(EbFetcher {
        context: Box::into_raw(state) as *mut c_void,
        fetch: Some(fetcher_fetch),
        size: Some(fetcher_size),
        release: Some(fetcher_release),
    })
}

/// A Throwable's `toString()`, the exception cleared.
unsafe fn exception_text(env: Env) -> Option<String> {
    let f = jni(env);
    let throwable = (f.ExceptionOccurred)(env);
    if throwable.is_null() {
        return None;
    }
    (f.ExceptionClear)(env);
    let class = (f.GetObjectClass)(env, throwable);
    let to_string = (f.GetMethodID)(env, class, c(b"toString\0"), c(b"()Ljava/lang/String;\0"));
    let text = if to_string.is_null() {
        None
    } else {
        let s = (f.CallObjectMethodA)(env, throwable, to_string, null());
        (!cleared(env) && !s.is_null()).then(|| rust_string(env, s))
    };
    cleared(env);
    Some(text.unwrap_or_else(|| "the fetcher threw".into()))
}

unsafe extern "C" fn fetcher_fetch(context: *mut c_void, url: *const c_char, call: *mut EbFetchCall) -> i32 {
    let s = &*(context as *const FetcherState);
    let Some(env) = env_of(s.vm) else { return EB_FETCH_FAILED };
    let f = jni(env);
    let url = java_string(env, std::ffi::CStr::from_ptr(url).to_str().unwrap_or(""));
    let call_object = (f.NewObjectA)(env, s.call_class, s.call_init, [jvalue { j: call as jlong }].as_ptr());
    if url.is_null() || call_object.is_null() {
        cleared(env);
        return EB_FETCH_FAILED;
    }
    let args = [jvalue { l: url }, jvalue { l: call_object }];
    let mut status = (f.CallIntMethodA)(env, s.object, s.fetch, args.as_ptr());
    if let Some(text) = exception_text(env) {
        if let Ok(message) = CString::new(text.replace('\0', " ")) {
            eb_fetch_fail(call, message.as_ptr());
        }
        status = EB_FETCH_FAILED;
    }
    // the call is over: the Kotlin object no longer reaches it
    (f.CallVoidMethodA)(env, call_object, s.call_close, null());
    cleared(env);
    (f.DeleteLocalRef)(env, call_object);
    (f.DeleteLocalRef)(env, url);
    status
}

unsafe extern "C" fn fetcher_size(context: *mut c_void, url: *const c_char) -> i64 {
    let s = &*(context as *const FetcherState);
    let Some(env) = env_of(s.vm) else { return -1 };
    let f = jni(env);
    let url = java_string(env, std::ffi::CStr::from_ptr(url).to_str().unwrap_or(""));
    if url.is_null() {
        cleared(env);
        return -1;
    }
    let size = (f.CallLongMethodA)(env, s.object, s.size, [jvalue { l: url }].as_ptr());
    let threw = cleared(env);
    (f.DeleteLocalRef)(env, url);
    if threw {
        -1
    } else {
        size
    }
}

unsafe extern "C" fn fetcher_release(context: *mut c_void) {
    let s = Box::from_raw(context as *mut FetcherState);
    if let Some(env) = env_of(s.vm) {
        (jni(env).DeleteGlobalRef)(env, s.object);
        (jni(env).DeleteGlobalRef)(env, s.call_class);
    }
}

// ---- The native methods

macro_rules! arg_type {
    (string) => {
        jstring
    };
    (optional) => {
        jstring
    };
    (handle) => {
        jlong
    };
    (int) => {
        jint
    };
    (boolean) => {
        jboolean
    };
    (progress) => {
        jobject
    };
    (bytes) => {
        jbyteArray
    };
    (long) => {
        jlong
    };
}

macro_rules! arg_value {
    ($env:ident, $arg:ident, string) => {
        required($env, $arg, stringify!($arg))?
    };
    ($env:ident, $arg:ident, optional) => {
        optional($env, $arg, stringify!($arg))?
    };
    ($env:ident, $arg:ident, handle) => {
        $arg
    };
    ($env:ident, $arg:ident, int) => {
        $arg
    };
    ($env:ident, $arg:ident, boolean) => {
        $arg
    };
    ($env:ident, $arg:ident, progress) => {
        JavaProgress::new($env, $arg)
    };
    ($env:ident, $arg:ident, bytes) => {
        rust_bytes($env, $arg, stringify!($arg))?
    };
    ($env:ident, $arg:ident, long) => {
        $arg
    };
}

/// A native method of `EbNative` that gives a call's JSON: `name(args) => |out| the C call`. In the C call a string is
/// `name.as_ptr()`, an optional one `ptr(&name)`, a progress `name.as_ptr()`, a handle `name as _`, bytes
/// `name.as_ptr(), name.len()`.
macro_rules! json_method {
    ($java:ident ( $($arg:ident : $kind:ident),* ) => |$out:ident| $call:expr) => {
        #[no_mangle]
        #[allow(unused_variables)]
        pub unsafe extern "system" fn $java(env: Env, _class: jclass $(, $arg: arg_type!($kind))*) -> jbyteArray {
            guarded(env, null_mut(), || {
                $( let $arg = arg_value!(env, $arg, $kind); )*
                Ok(give(env, |$out| $call))
            })
        }
    };
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_version(env: Env, _class: jclass) -> jstring {
    java_string(env, env!("CARGO_PKG_VERSION"))
}

/// Opens a library: its handle; throws on failure.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_libraryOpen(
    env: Env,
    _class: jclass,
    root: jstring,
    usfm: jstring,
    indexes: jstring,
) -> jlong {
    guarded(env, 0, || {
        let (root, usfm, indexes) =
            (required(env, root, "root")?, optional(env, usfm, "usfm")?, optional(env, indexes, "indexes")?);
        let mut library = null_mut();
        let result = give(env, |out| eb_library_open(root.as_ptr(), ptr(&usfm), ptr(&indexes), &mut library, out));
        if !result.is_null() {
            (jni(env).DeleteLocalRef)(env, result);
        }
        Ok(library as jlong)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_libraryClose(
    _env: Env,
    _class: jclass,
    library: jlong,
) {
    eb_library_close(library as *mut EbLibrary);
}

/// Opens an installer with the app's fetcher (or null): its handle; throws on failure.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_installerOpen(
    env: Env,
    _class: jclass,
    folder: jstring,
    configuration: jstring,
    fetch: jobject,
) -> jlong {
    guarded(env, 0, || {
        let folder = required(env, folder, "folder")?;
        let configuration = optional(env, configuration, "configuration")?;
        let host = fetcher(env, fetch);
        if !fetch.is_null() && host.is_none() {
            throw_argument(env, "the fetcher is not an EbFetcher");
            return Err(());
        }
        let mut installer = null_mut();
        let host_ptr = host.as_ref().map_or(null(), |h| h as *const EbFetcher);
        let result =
            give(env, |out| eb_installer_open(folder.as_ptr(), ptr(&configuration), host_ptr, &mut installer, out));
        if !result.is_null() {
            (jni(env).DeleteLocalRef)(env, result);
        }
        Ok(installer as jlong)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_installerClose(
    _env: Env,
    _class: jclass,
    installer: jlong,
) {
    eb_installer_close(installer as *mut EbInstaller);
}

/// Opens the bookmarks in a file: their handle; throws on failure.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_bookmarksOpen(
    env: Env,
    _class: jclass,
    file: jstring,
    marks_folder_name: jstring,
) -> jlong {
    guarded(env, 0, || {
        let file = required(env, file, "file")?;
        let name = required(env, marks_folder_name, "name")?;
        let mut bookmarks = null_mut();
        let result = give(env, |out| eb_bookmarks_open(file.as_ptr(), name.as_ptr(), &mut bookmarks, out));
        if !result.is_null() {
            (jni(env).DeleteLocalRef)(env, result);
        }
        Ok(bookmarks as jlong)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_bookmarksClose(
    _env: Env,
    _class: jclass,
    bookmarks: jlong,
) {
    eb_bookmarks_close(bookmarks as *mut EbBookmarks);
}

/// Opens the history in a file: its handle; throws on failure.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_historyOpen(
    env: Env,
    _class: jclass,
    file: jstring,
) -> jlong {
    guarded(env, 0, || {
        let file = required(env, file, "file")?;
        let mut history = null_mut();
        let result = give(env, |out| eb_history_open(file.as_ptr(), &mut history, out));
        if !result.is_null() {
            (jni(env).DeleteLocalRef)(env, result);
        }
        Ok(history as jlong)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_historyClose(
    _env: Env,
    _class: jclass,
    history: jlong,
) {
    eb_history_close(history as *mut EbHistory);
}

/// Opens the days read in a file: their handle; throws on failure.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_readingProgressOpen(
    env: Env,
    _class: jclass,
    file: jstring,
) -> jlong {
    guarded(env, 0, || {
        let file = required(env, file, "file")?;
        let mut days = null_mut();
        let result = give(env, |out| eb_reading_progress_open(file.as_ptr(), &mut days, out));
        if !result.is_null() {
            (jni(env).DeleteLocalRef)(env, result);
        }
        Ok(days as jlong)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_readingProgressClose(
    _env: Env,
    _class: jclass,
    days: jlong,
) {
    eb_reading_progress_close(days as *mut EbReadingProgress);
}

json_method!(Java_org_logoshub_ebiblia_EbNative_libraryReload(library: handle) => |out| eb_library_reload(library as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryModules(library: handle) => |out| eb_library_modules(library as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryModule(library: handle, name: string)
    => |out| eb_library_module(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryHasFeature(library: handle, name: string, feature: string)
    => |out| eb_library_has_feature(library as _, name.as_ptr(), feature.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryConfigEntry(library: handle, name: string, key: string)
    => |out| eb_library_config_entry(library as _, name.as_ptr(), key.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryAbout(library: handle, name: string, current: optional)
    => |out| eb_library_about(library as _, name.as_ptr(), ptr(&current), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_librarySetCipherKey(library: handle, name: string, key: optional)
    => |out| eb_library_set_cipher_key(library as _, name.as_ptr(), ptr(&key), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryInstallFolder(library: handle, folder: string)
    => |out| eb_library_install_folder(library as _, folder.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryInstallZip(library: handle, zip: string)
    => |out| eb_library_install_zip(library as _, zip.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryInstallUpload(library: handle, zip: string, file: optional, catalogue: optional)
    => |out| eb_library_install_upload(library as _, zip.as_ptr(), ptr(&file), ptr(&catalogue), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryRemove(library: handle, name: string)
    => |out| eb_library_remove(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryUsfmBibles(library: handle) => |out| eb_library_usfm_bibles(library as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryWork(library: handle, name: string)
    => |out| eb_library_work(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryChapter(library: handle, name: string, book: string, chapter: int)
    => |out| eb_library_chapter(library as _, name.as_ptr(), book.as_ptr(), chapter, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryEntry(library: handle, name: string, key: string)
    => |out| eb_library_entry(library as _, name.as_ptr(), key.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryKeys(library: handle, name: string, matching: optional)
    => |out| eb_library_keys(library as _, name.as_ptr(), ptr(&matching), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryKeyMeaning(library: handle, name: string, key: string)
    => |out| eb_library_key_meaning(library as _, name.as_ptr(), key.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryStudy(library: handle, target: string, settings: optional)
    => |out| eb_library_study(library as _, target.as_ptr(), ptr(&settings), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryStudyCommentary(library: handle, name: string, book: string, chapter: int, verse: int,
    settings: optional) => |out| eb_library_study_commentary(library as _, name.as_ptr(), book.as_ptr(), chapter, verse, ptr(&settings), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryLexicon(library: handle, token: string, preferred: optional)
    => |out| eb_library_lexicon(library as _, token.as_ptr(), ptr(&preferred), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryVerseTexts(library: handle, name: string, book: string, chapter: int)
    => |out| eb_library_verse_texts(library as _, name.as_ptr(), book.as_ptr(), chapter, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryPassage(library: handle, name: string, reference: string,
    from: optional, limit: int, locale: optional)
    => |out| eb_library_passage(library as _, name.as_ptr(), reference.as_ptr(), ptr(&from), limit as u32, ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryText(library: handle, name: string, book: string, chapter: int, options: int)
    => |out| eb_library_text(library as _, name.as_ptr(), book.as_ptr(), chapter, options as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryEntryText(library: handle, name: string, key: string, options: int)
    => |out| eb_library_entry_text(library as _, name.as_ptr(), key.as_ptr(), options as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryCommentaryText(library: handle, name: string, book: string, chapter: int,
    verse: int, options: int)
    => |out| eb_library_commentary_text(library as _, name.as_ptr(), book.as_ptr(), chapter, verse, options as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryVerseText(library: handle, name: string, book: string, chapter: int,
    verse: int, options: int)
    => |out| eb_library_verse_text(library as _, name.as_ptr(), book.as_ptr(), chapter, verse, options as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryUsfmBible(library: handle, name: string)
    => |out| eb_library_usfm_bible(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryStep(library: handle, name: string, reference: string, by: int,
    locale: optional)
    => |out| eb_library_step(library as _, name.as_ptr(), reference.as_ptr(), by, ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryChapters(library: handle, name: string, reference: string,
    locale: optional)
    => |out| eb_library_chapters(library as _, name.as_ptr(), reference.as_ptr(), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryReading(library: handle, name: string, key: string, bible: string,
    locale: optional)
    => |out| eb_library_reading(library as _, name.as_ptr(), key.as_ptr(), bible.as_ptr(), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryHasIndex(library: handle, name: string)
    => |out| eb_library_has_index(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryIndexSize(library: handle, name: string)
    => |out| eb_library_index_size(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryBuildIndex(library: handle, name: string, progress: progress)
    => |out| eb_library_build_index(library as _, name.as_ptr(), progress.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryDeleteIndex(library: handle, name: string)
    => |out| eb_library_delete_index(library as _, name.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_librarySearch(library: handle, name: string, typed: string, how: int,
    range: int, book: optional, locale: optional)
    => |out| eb_library_search(library as _, name.as_ptr(), typed.as_ptr(), how as u32, range, ptr(&book), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_librarySearchMarks(library: handle, name: string, book: string, chapter: int,
    options: int, typed: string, how: int)
    => |out| eb_library_search_marks(library as _, name.as_ptr(), book.as_ptr(), chapter, options as u32, typed.as_ptr(),
        how as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_librarySuggestions(library: handle, name: string, typed: string, how: int,
    limit: int)
    => |out| eb_library_suggestions(library as _, name.as_ptr(), typed.as_ptr(), how as u32, limit.max(0) as u32, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_libraryDidYouMean(library: handle, name: string, typed: string, how: int)
    => |out| eb_library_did_you_mean(library as _, name.as_ptr(), typed.as_ptr(), how as u32, out));

json_method!(Java_org_logoshub_ebiblia_EbNative_versificationSystems() => |out| eb_versification_systems(out));
json_method!(Java_org_logoshub_ebiblia_EbNative_versificationBooks(system: optional, locale: optional)
    => |out| eb_versification_books(ptr(&system), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_locales() => |out| eb_locales(out));
json_method!(Java_org_logoshub_ebiblia_EbNative_localeChoose(preferred: string)
    => |out| eb_locale_choose(preferred.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_verses(reference: string, system: optional, locale: optional)
    => |out| eb_verses(reference.as_ptr(), ptr(&system), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_reference(text: string, locale: optional)
    => |out| eb_reference(text.as_ptr(), ptr(&locale), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_referenceTitle(text: string) => |out| eb_reference_title(text.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_referenceCopyLine(chapter: string, first_verse: int, last_verse: int, module: optional)
    => |out| eb_reference_copy_line(chapter.as_ptr(), first_verse, last_verse, ptr(&module), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_language(code: string) => |out| eb_language(code.as_ptr(), out));

json_method!(Java_org_logoshub_ebiblia_EbNative_installerSources(installer: handle) => |out| eb_installer_sources(installer as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerAddSource(installer: handle, source: string)
    => |out| eb_installer_add_source(installer as _, source.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerRemoveSource(installer: handle, caption: string)
    => |out| eb_installer_remove_source(installer as _, caption.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerResetSources(installer: handle)
    => |out| eb_installer_reset_sources(installer as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerRefreshSources(installer: handle, progress: progress)
    => |out| eb_installer_refresh_sources(installer as _, progress.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerRefresh(installer: handle, caption: string, progress: progress)
    => |out| eb_installer_refresh(installer as _, caption.as_ptr(), progress.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerOffered(installer: handle, caption: string, library: handle)
    => |out| eb_installer_offered(installer as _, caption.as_ptr(), library as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerOfferedModule(installer: handle, caption: string, name: string,
    library: handle)
    => |out| eb_installer_offered_module(installer as _, caption.as_ptr(), name.as_ptr(), library as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerOfferedConfigEntry(installer: handle, caption: string, name: string, key: string)
    => |out| eb_installer_offered_config_entry(installer as _, caption.as_ptr(), name.as_ptr(), key.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerOfferedAbout(installer: handle, caption: string, name: string, current: optional)
    => |out| eb_installer_offered_about(installer as _, caption.as_ptr(), name.as_ptr(), ptr(&current), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerInstall(installer: handle, caption: string, name: string, library: handle, progress: progress)
    => |out| eb_installer_install(installer as _, caption.as_ptr(), name.as_ptr(), library as _, progress.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerUsfmCatalogue(installer: handle, source: string, refresh: boolean, progress: progress)
    => |out| eb_installer_usfm_catalogue(installer as _, source.as_ptr(), refresh as i32, progress.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerUsfmSize(installer: handle, source: string, id: string)
    => |out| eb_installer_usfm_size(installer as _, source.as_ptr(), id.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_installerInstallUsfm(installer: handle, source: string, record: string, library: handle, progress: progress)
    => |out| eb_installer_install_usfm(installer as _, source.as_ptr(), record.as_ptr(), library as _, progress.as_ptr(), out));

json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksReadOnly(bookmarks: handle) => |out| eb_bookmarks_read_only(bookmarks as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksItems(bookmarks: handle) => |out| eb_bookmarks_items(bookmarks as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksItem(bookmarks: handle, id: string) => |out| eb_bookmarks_item(bookmarks as _, id.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksChildren(bookmarks: handle, folder: optional)
    => |out| eb_bookmarks_children(bookmarks as _, ptr(&folder), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksPath(bookmarks: handle, folder: optional) => |out| eb_bookmarks_path(bookmarks as _, ptr(&folder), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksMarks(bookmarks: handle, book: string, chapter: int)
    => |out| eb_bookmarks_marks(bookmarks as _, book.as_ptr(), chapter, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksAdd(bookmarks: handle, item: string) => |out| eb_bookmarks_add(bookmarks as _, item.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksEdit(bookmarks: handle, id: string, changes: string)
    => |out| eb_bookmarks_edit(bookmarks as _, id.as_ptr(), changes.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksOpened(bookmarks: handle, id: string) => |out| eb_bookmarks_opened(bookmarks as _, id.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksRemove(bookmarks: handle, id: string) => |out| eb_bookmarks_remove(bookmarks as _, id.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksMove(bookmarks: handle, folder: optional, from: int, to: int)
    => |out| eb_bookmarks_move(bookmarks as _, ptr(&folder), from, to, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_bookmarksReplace(bookmarks: handle, items: string) => |out| eb_bookmarks_replace(bookmarks as _, items.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_historyReadOnly(history: handle) => |out| eb_history_read_only(history as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_historyEntries(history: handle) => |out| eb_history_entries(history as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_historyAdd(history: handle, reference: string, module: optional)
    => |out| eb_history_add(history as _, reference.as_ptr(), ptr(&module), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_historyRemove(history: handle, index: int) => |out| eb_history_remove(history as _, index, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_historyClear(history: handle) => |out| eb_history_clear(history as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressReadOnly(days: handle) => |out| eb_reading_progress_read_only(days as _, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressIsRead(days: handle, module: string, day: string)
    => |out| eb_reading_progress_is_read(days as _, module.as_ptr(), day.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressDays(days: handle, module: string) => |out| eb_reading_progress_days(days as _, module.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressCount(days: handle, module: string) => |out| eb_reading_progress_count(days as _, module.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressSet(days: handle, module: string, day: string, read: int)
    => |out| eb_reading_progress_set(days as _, module.as_ptr(), day.as_ptr(), read, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_readingProgressClear(days: handle, module: string) => |out| eb_reading_progress_clear(days as _, module.as_ptr(), out));

json_method!(Java_org_logoshub_ebiblia_EbNative_textTap(encoded: bytes, offset: int)
    => |out| eb_text_tap(encoded.as_ptr(), encoded.len(), u32::try_from(offset).unwrap_or(u32::MAX), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textCopied(encoded: bytes, start: long, length: long)
    => |out| eb_text_copied(encoded.as_ptr(), encoded.len(), start, length, out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textCopiedVerse(encoded: bytes, verse: int)
    => |out| eb_text_copied_verse(encoded.as_ptr(), encoded.len(), u32::try_from(verse).unwrap_or(u32::MAX), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textHighlights(encoded: bytes, highlights: string)
    => |out| eb_text_highlights(encoded.as_ptr(), encoded.len(), highlights.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textBlocks(encoded: bytes, sheet: optional)
    => |out| eb_text_blocks(encoded.as_ptr(), encoded.len(), ptr(&sheet), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textProblems(encoded: bytes)
    => |out| eb_text_problems(encoded.as_ptr(), encoded.len(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textJson(encoded: bytes) => |out| eb_text_json(encoded.as_ptr(), encoded.len(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textFromJson(json: string) => |out| eb_text_from_json(json.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_textPrependingHeading(encoded: bytes, heading: string, role: string)
    => |out| eb_text_prepending_heading(encoded.as_ptr(), encoded.len(), heading.as_ptr(), role.as_ptr(), out));
json_method!(Java_org_logoshub_ebiblia_EbNative_styleSheetClassic() => |out| eb_style_sheet_classic(out));

/// A detail pane's sections made one text: `titles` (each a String or null) and `texts` (each a `byte[]`), as many of each.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbNative_textCombined(
    env: Env,
    _class: jclass,
    titles: jobjectArray,
    texts: jobjectArray,
) -> jbyteArray {
    guarded(env, null_mut(), || {
        let f = jni(env);
        if titles.is_null() || texts.is_null() || (f.GetArrayLength)(env, titles) != (f.GetArrayLength)(env, texts) {
            throw_argument(env, "as many titles as texts");
            return Err(());
        }
        let count = (f.GetArrayLength)(env, texts).max(0);
        let (mut names, mut bodies) = (Vec::new(), Vec::new());
        for i in 0..count {
            let title = (f.GetObjectArrayElement)(env, titles, i);
            names.push(optional(env, title, "title")?);
            let text = (f.GetObjectArrayElement)(env, texts, i);
            bodies.push(rust_bytes(env, text, "text")?);
            for local in [title, text] {
                if !local.is_null() {
                    (f.DeleteLocalRef)(env, local);
                }
            }
        }
        let title_ptrs: Vec<*const c_char> = names.iter().map(ptr).collect();
        let text_ptrs: Vec<*const u8> = bodies.iter().map(|b| b.as_ptr()).collect();
        let lengths: Vec<usize> = bodies.iter().map(Vec::len).collect();
        Ok(give(env, |out| {
            eb_text_combined(title_ptrs.as_ptr(), text_ptrs.as_ptr(), lengths.as_ptr(), bodies.len(), out)
        }))
    })
}

// ---- EbFetchCall's native methods: the request the fetcher was handed, while `fetch` runs

/// Adds `length` bytes of `bytes` to the body: true, or false when the reader has cancelled.
#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbFetchCall_appendNative(
    env: Env,
    _class: jclass,
    call: jlong,
    bytes: jbyteArray,
    length: jint,
) -> jboolean {
    guarded(env, false, || {
        let f = jni(env);
        if call == 0 || bytes.is_null() || length < 0 || length > (f.GetArrayLength)(env, bytes) {
            throw_argument(env, "no such bytes, or the request is over");
            return Err(());
        }
        let mut copy = vec![0u8; length as usize];
        (f.GetByteArrayRegion)(env, bytes, 0, length, copy.as_mut_ptr() as *mut i8);
        Ok(eb_fetch_append(call as *mut EbFetchCall, copy.as_ptr(), copy.len()) == EB_OK)
    })
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbFetchCall_progressNative(
    _env: Env,
    _class: jclass,
    call: jlong,
    done: jlong,
    total: jlong,
) {
    if call != 0 {
        eb_fetch_progress(call as *mut EbFetchCall, done.max(0) as u64, total);
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbFetchCall_cancelledNative(
    _env: Env,
    _class: jclass,
    call: jlong,
) -> jboolean {
    call == 0 || eb_fetch_cancelled(call as *const EbFetchCall) != 0
}

#[no_mangle]
pub unsafe extern "system" fn Java_org_logoshub_ebiblia_EbFetchCall_failNative(
    env: Env,
    _class: jclass,
    call: jlong,
    message: jstring,
) {
    if call != 0 && !message.is_null() {
        if let Ok(message) = CString::new(rust_string(env, message).replace('\0', " ")) {
            eb_fetch_fail(call as *mut EbFetchCall, message.as_ptr());
        }
    }
}
