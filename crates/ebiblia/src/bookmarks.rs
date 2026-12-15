// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A reader's bookmarks (`ebuserdata::bookmarks`): one file, opened and changed under a lock. An item's id is the app's (a UUID);
//! its dates are the library's clock. A name that may not be used is an answer ("refused"), not a failure.

use ebuserdata::bookmarks::{Bookmarks, Edit, Item, Kind, Refusal};
use ebuserdata::{Error, Reference};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::c_char;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{answer, handle, json_arg, lock, optional_text, text, EbBuffer, Failure, EB_ERR_IO, EB_ERR_UNSUPPORTED};

/// The opaque handle C holds.
pub struct EbBookmarks {
    store: Mutex<Bookmarks>,
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub(crate) fn failure(e: Error) -> Failure {
    let message = e.to_string();
    match e {
        Error::NoSuchItem(_) => Failure::not_found(message),
        Error::ReadOnly => Failure::new(EB_ERR_UNSUPPORTED, message),
        Error::Argument(_) | Error::Refused(_) => Failure::argument(message),
        Error::Io(_) => Failure::new(EB_ERR_IO, message),
    }
}

/// A place as the apps give and get it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Place {
    book: String,
    chapter: u32,
    first_verse: u32,
    last_verse: Option<u32>,
}

impl Place {
    pub(crate) fn reference(&self) -> Result<Reference, Failure> {
        Reference::new(&self.book, self.chapter, self.first_verse, self.last_verse.unwrap_or(self.first_verse))
            .ok_or_else(|| Failure::argument(format!("not a place: {} {}", self.book, self.chapter)))
    }
}

/// A place as the apps get it.
pub(crate) fn place_json(r: &Reference) -> Value {
    json!({ "book": r.book, "chapter": r.chapter, "firstVerse": r.first_verse, "lastVerse": r.last_verse })
}

/// An item as the apps give it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Given {
    id: String,
    #[serde(rename = "type")]
    kind: GivenKind,
    name: String,
    parent: Option<String>,
    colour: Option<String>,
    reference: Option<Place>,
    added: Option<i64>,
    accessed: Option<i64>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum GivenKind {
    Folder,
    Bookmark,
}

impl Given {
    /// The item, its dates `now` when it has none.
    fn item(self, now: i64) -> Result<Item, Failure> {
        let parent = self.parent.as_deref();
        let mut item = match self.kind {
            GivenKind::Folder => Item::folder(&self.id, parent, &self.name, self.colour.as_deref(), now),
            GivenKind::Bookmark => {
                let place = self.reference.as_ref().ok_or_else(|| Failure::argument("a bookmark without its place"))?;
                Item::bookmark(&self.id, parent, &self.name, &place.reference()?, now)
            }
        };
        item.added = self.added.unwrap_or(now);
        item.accessed = self.accessed.unwrap_or(now);
        Ok(item)
    }
}

/// The changes `eb_bookmarks_edit` makes: a bookmark's name and folder, a folder's name and colour.
#[derive(Deserialize)]
struct Changes {
    name: String,
    parent: Option<String>,
    colour: Option<String>,
}

fn item_json(item: &Item) -> Value {
    json!({
        "id": item.id,
        "type": match item.kind { Kind::Folder => "folder", Kind::Bookmark => "bookmark" },
        "name": item.name,
        "parent": item.parent,
        "colour": item.colour,
        "reference": item.reference().as_ref().map(place_json),
        "added": item.added,
        "accessed": item.accessed,
    })
}

fn items_json<'a>(items: impl IntoIterator<Item = &'a Item>) -> Value {
    items.into_iter().map(item_json).collect()
}

/// The item made or changed, or why its name was refused.
fn outcome(result: Result<Item, Error>) -> Result<Value, Failure> {
    match result {
        Ok(item) => Ok(json!({ "item": item_json(&item), "refused": null })),
        Err(Error::Refused(refusal)) => Ok(json!({
            "item": null,
            "refused": match refusal { Refusal::Duplicate => "duplicate", Refusal::Invalid => "invalid" },
        })),
        Err(e) => Err(failure(e)),
    }
}

unsafe fn store<'a>(bookmarks: *const EbBookmarks) -> Result<std::sync::MutexGuard<'a, Bookmarks>, Failure> {
    Ok(lock(&handle(bookmarks, "bookmarks")?.store))
}

/// # Safety
/// `file` and `marks_folder_name` are C strings; `bookmarks` points to a handle's place; `out` to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_open(
    file: *const c_char,
    marks_folder_name: *const c_char,
    bookmarks: *mut *mut EbBookmarks,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let place = bookmarks.as_mut().ok_or_else(|| Failure::argument("no place for the handle"))?;
        *place = std::ptr::null_mut();
        let name = text(marks_folder_name, "name")?;
        let store = Bookmarks::open(Path::new(text(file, "file")?), name, now()).map_err(failure)?;
        *place = Box::into_raw(Box::new(EbBookmarks { store: Mutex::new(store) }));
        Ok(Value::Null)
    })
}

/// # Safety
/// `bookmarks` is null or a handle `eb_bookmarks_open` gave, not used again.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_close(bookmarks: *mut EbBookmarks) {
    if !bookmarks.is_null() {
        drop(Box::from_raw(bookmarks));
    }
}

/// # Safety
/// `bookmarks` is an open handle; `out` points to a buffer.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_read_only(bookmarks: *const EbBookmarks, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(Value::Bool(store(bookmarks)?.read_only())))
}

/// # Safety
/// As `eb_bookmarks_read_only`.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_items(bookmarks: *const EbBookmarks, out: *mut EbBuffer) -> i32 {
    answer(out, || Ok(items_json(store(bookmarks)?.file().items())))
}

/// # Safety
/// As `eb_bookmarks_read_only`; `id` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_item(
    bookmarks: *const EbBookmarks,
    id: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let id = text(id, "id")?;
        Ok(store(bookmarks)?.file().item(id).map_or(Value::Null, item_json))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `folder` is null or a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_children(
    bookmarks: *const EbBookmarks,
    folder: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let folder = optional_text(folder, "folder")?;
        Ok(items_json(store(bookmarks)?.file().children(folder)))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `folder` is null or a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_path(
    bookmarks: *const EbBookmarks,
    folder: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let folder = optional_text(folder, "folder")?;
        Ok(items_json(store(bookmarks)?.file().path(folder)))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `book` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_marks(
    bookmarks: *const EbBookmarks,
    book: *const c_char,
    chapter: i32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let book = text(book, "book")?;
        let marks = store(bookmarks)?.file().marks(book, u32::try_from(chapter).unwrap_or(0));
        Ok(marks.into_iter().map(|m| json!({ "verse": m.verse, "colour": m.colour })).collect::<Value>())
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `item` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_add(
    bookmarks: *const EbBookmarks,
    item: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let item = json_arg::<Given>(item, "item")?.item(now())?;
        outcome(store(bookmarks)?.add(item))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `id` and `changes` are C strings.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_edit(
    bookmarks: *const EbBookmarks,
    id: *const c_char,
    changes: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let id = text(id, "id")?;
        let Changes { name, parent, colour } = json_arg(changes, "changes")?;
        let mut store = store(bookmarks)?;
        let folder = store.file().item(id).is_some_and(Item::is_folder);
        let edit = if folder { Edit::Folder { name, colour } } else { Edit::Bookmark { name, parent } };
        outcome(store.edit(id, edit))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `id` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_opened(
    bookmarks: *const EbBookmarks,
    id: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let id = text(id, "id")?;
        store(bookmarks)?.opened(id, now()).map_err(failure)?;
        Ok(Value::Null)
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `id` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_remove(
    bookmarks: *const EbBookmarks,
    id: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let id = text(id, "id")?;
        Ok(Value::Bool(store(bookmarks)?.remove(id).map_err(failure)?))
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `folder` is null or a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_move(
    bookmarks: *const EbBookmarks,
    folder: *const c_char,
    from: i32,
    to: i32,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let folder = optional_text(folder, "folder")?;
        let index = |n: i32| usize::try_from(n).map_err(|_| Failure::argument(format!("no child {n}")));
        store(bookmarks)?.move_child(folder, index(from)?, index(to)?).map_err(failure)?;
        Ok(Value::Null)
    })
}

/// # Safety
/// As `eb_bookmarks_read_only`; `items` is a C string.
#[no_mangle]
pub unsafe extern "C" fn eb_bookmarks_replace(
    bookmarks: *const EbBookmarks,
    items: *const c_char,
    out: *mut EbBuffer,
) -> i32 {
    answer(out, || {
        let now = now();
        let items = json_arg::<Vec<Given>>(items, "items")?;
        let items = items.into_iter().map(|i| i.item(now)).collect::<Result<_, _>>()?;
        store(bookmarks)?.replace(items).map_err(failure)?;
        Ok(Value::Null)
    })
}
