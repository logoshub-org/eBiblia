# ebbookmarks

A reader's bookmarks and the folders they are in: the rules for changing them, and the JSON file they are kept in, the
same on iOS and Android. It knows nothing of Bibles: a place is a book's OSIS id, a chapter and verses, as the app gives
them.

## What it does

- **`File`** (`src/file.rs`): what the file holds, and the questions and changes asked of it: a folder's children, the
  path to a folder, the verses of a chapter that are marked and in which colour, adding, changing, moving, removing. A
  folder may not hold two items of one name, nor be named with `:::`.
- **`Store`** (`src/store.rs`): a file at a path. Every change is written beside the file and moved over it before it
  counts, so one that cannot be written changes nothing.
  - A file that is not bookmarks is set aside (`<name>-unreadable.json`), and they start again.
  - A newer version's file is neither read nor written.
  - A file that is there but cannot be read now (a locked device) is an error, so nothing is written over it.
- **The Marks folder** (id `marks`) is always there, first and yellow when it is made. Bookmarks found at the top when the
  file is opened go into it.

## The file

Version 1. Keys are in alphabetical order, dates are UTC to the second, a missing value is left out.

```json
{
  "items" : [
    {
      "accessed" : "2027-01-15T08:00:00Z",
      "added" : "2027-01-15T08:00:00Z",
      "colour" : "#FFFF00",
      "id" : "marks",
      "name" : "Marks",
      "type" : "folder"
    },
    {
      "accessed" : "2027-01-15T08:00:00Z",
      "added" : "2027-01-15T08:00:00Z",
      "id" : "3F0C2B7E-91D4-4C55-8E0A-7A2D5B9C1E64",
      "name" : "God so loved the world",
      "parent" : "marks",
      "ref" : "John.3.16",
      "type" : "bookmark"
    }
  ],
  "version" : 1
}
```

This is the Marks folder with one bookmark in it, John 3:16. A bookmark's `parent` is its folder's id. Its `ref` is the place:
the book's OSIS id, the chapter and the verse (`John.3.16`), or a run of verses in one chapter (`John.3.16-18`, shorter than
OSIS's own `John.3.16-John.3.18`). Where the app knows no OSIS id for a book, its name stands there instead.

A file is mended as it is read: an item whose folder is not there, or is in itself, goes to the top; of two with one id the
first stays; a bookmark without a place is dropped. A field added later must be one that an older app can leave out;
anything else raises the version, and older apps then leave the file alone.

## Checked

`tests/bookmarks.rs`: the file's rules, the cases of the Swift code the apps had before, and the store over real folders.
`tests/fixtures/written-by-0.5.json` was written by that code, byte for byte the same on iOS and Android, and is read and
written back the same.

## Layout

| Path | What |
|---|---|
| `src/file.rs` | `File`, `Item`, `Mark`, `Refusal`; reading and writing the JSON |
| `src/store.rs` | `Store`, `Edit`, `Error` |
| `src/reference.rs` | `Reference`: `Gen.1.3-5` |
| `src/date.rs` | The file's dates |
