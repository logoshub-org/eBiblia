# ebuserdata

A reader's own records, the same on iOS and Android: their bookmarks and the folders they are in, the places they have
read, and the days of a devotional or reading plan they have read. Each is a JSON file at a path the app gives. It knows
nothing of Bibles: a place is a book's OSIS id, a chapter and verses, a work is its name, and a day is a Gregorian date,
as the app gives them.

## What it does

- **Saving** (`src/saving.rs`), the same for every record:
  - Every change is written beside the file and moved over it before it counts, so one that cannot be written changes
    nothing.
  - A file that is not of its kind is set aside (`<name>-unreadable.json`), and the record starts again.
  - A newer version's file is neither read nor written (`read_only`).
  - A file that is there but cannot be read now (a locked device) is an error, so nothing is written over it.
- **`bookmarks`** (`src/bookmarks/`): `File` is what the file holds, and the questions and changes asked of it: a folder's
  children, the path to a folder, the verses of a chapter that are marked and in which colour, adding, changing, moving,
  removing. A folder may not hold two items of one name, nor be named with `:::`. `Bookmarks` keeps a `File` at a path. The
  **Marks folder** (id `marks`) is always there, first and yellow when it is made; bookmarks found at the top when the
  file is opened go into it.
- **`history`** (`src/history.rs`): `History`, the places read, most recent first, at most 100. A place read goes to the
  top; the same place in the same work moves up and is not repeated, and an entry without a work (one an earlier app
  wrote) is the place in any.
- **`reading_progress`** (`src/reading_progress.rs`): `ReadingProgress`, the days of each devotional or reading plan read. A day keeps its year, so each year is
  read afresh. Marking a day as it already is writes nothing.

## The files

Each has a version. Keys are in alphabetical order, indented by two with a space each side of a colon, as Foundation's
JSON writes them; a missing value is left out.

**The bookmarks**, version 1 (PocketSword's `EBBookmarks.json`):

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
OSIS's own `John.3.16-John.3.18`). Where the app knows no OSIS id for a book, its name stands there instead. Dates are UTC
to the second.

A file is mended as it is read: an item whose folder is not there, or is in itself, goes to the top; of two with one id the
first stays; a bookmark without a place is dropped.

**The history**, version 1:

```json
{
  "entries" : [
    {
      "date" : "2027-01-15T08:00:00Z",
      "module" : "KJV",
      "ref" : "John.3.16"
    }
  ],
  "version" : 1
}
```

Most recent first. `ref` is as a bookmark's; `module` and `date` may be missing. As it is read, an entry whose place cannot
be read is dropped (a date that cannot be read is dropped from its entry), a place the second time is dropped, and past
100 the oldest go.

**The reading progress**, version 1 (PocketSword's `EBReadingProgress.json`, in the form its earlier `EBDevotionalProgress.json` had):

```json
{
  "modules" : {
    "MCheyne" : [
      "2026-11-10",
      "2026-11-11"
    ]
  },
  "version" : 1
}
```

Each work's days, in order; a work with none is left out. As it is read, a day that cannot be read is dropped.

A field added later to any of them must be one that an older app can leave out; anything else raises the version, and
older apps then leave the file alone.

## Checked

`tests/bookmarks.rs`, `tests/history.rs`, `tests/reading_progress.rs`: each record's rules, the cases of the Swift code the apps
had before, and the store over real folders. `tests/fixtures/bookmarks-written-by-0.5.json` was written by that code, byte
for byte the same on iOS and Android; `reading-progress-written-by-swift.json` and `reading-progress-empty.json` by its code for the days read.
Each is read and written back the same.

## Layout

| Path | What |
|---|---|
| `src/saving.rs` | `Error`, `ReadError`; reading a file's version, writing its JSON, opening and saving a file |
| `src/bookmarks/file.rs` | `File`, `Item`, `Mark`, `Refusal` |
| `src/bookmarks/store.rs` | `Bookmarks`, `Edit` |
| `src/history.rs` | `History`, `Entry`; reading and writing its file |
| `src/reading_progress.rs` | `ReadingProgress`, `Day`; reading and writing its file |
| `src/reference.rs` | `Reference`: `Gen.1.3-5` |
| `src/date.rs` | The files' dates |
