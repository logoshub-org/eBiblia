// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// eBiblia's C interface (the `ebiblia` crate): the installed SWORD modules and USFM Bibles, reading them, versifications
// and references, downloads through the app's own HTTP, and the search, without SWORD or CLucene. The Swift and Kotlin
// APIs are built on this; the apps call those.
//
// Conventions:
// - Strings are UTF-8 and end with a zero byte. A string argument marked "or null" may be null.
// - Every call that gives something back fills an eb_buffer and returns a status: EB_OK with the result, or a negative
//   EB_ERR_* with {"error": "<name>", "message": "..."} (JSON) and, for a
//   download, "swordCode" (SWORD's code for the failure: -1 cancelled, -2 timed out, -3 denied, -5 an HTTP error,
//   -9 no transport, -10 anything else) and "httpStatus". The buffer is the library's: free it with eb_buffer_free,
//   whatever the status. A result is JSON (UTF-8, no zero byte at the end; keys camelCase; a missing value null), but
//   for the four bulky calls (eb_library_chapter, eb_library_keys, eb_library_verse_texts, eb_library_search), whose
//   result is an eb_table: numbers and text laid out flat, read in place without parsing.
// - Handles (eb_library, eb_installer) may be used from any thread, by several at once. Long calls (installing,
//   building an index, refreshing a source) run on the calling thread, so call them off the main thread; they do not
//   hold the library up, so reading goes on meanwhile. A handle must not be closed while a call on it runs.
// - Every call catches a panic inside the library and reports it as EB_ERR_PANIC; nothing unwinds into the caller.
//
// The JSON objects that recur:
//   module:  {"name", "title" (the description, or the name), "description", "type" (SWORD's: "Biblical Texts",
//            "Commentaries", "Lexicons / Dictionaries", "Generic Books"), "kind" ("bible", "commentary",
//            "devotional", "dictionary" or null: the apps' lists), "category", "language", "version",
//            "sourceType", "versification" ("KJV" when the conf names none), "rightToLeft", "unicode",
//            "osisQToTick", "verseKeyed", "encrypted", "locked" (enciphered, no key entered),
//            "declaresGreekAccents", "declaresHebrewPoints", "declaresCantillation", "utility",
//            "refused" (why eBiblia does not read it, or null)}
//   bible:   an installed USFM Bible: {"name" (its folder's), "title", "shortName", "folder", "record"}
//   record:  a USFM Bible's catalogue record, with the apps' EBUSFMTranslation keys ("id", "languageCode", "title",
//            ...)
//   about:   [{"title" (a localisation key, "AboutModuleName"), "kind" ("plain", "rtf": RTF made plain text,
//            "language": a code for the app to name, "features"), "text", "features" (localisation keys, for
//            "features"), "block" (the text starts a line of its own)}]

#ifndef EBIBLIA_H
#define EBIBLIA_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---- Status codes --------------------------------------------------------------------------------------------- */

#define EB_OK 0
#define EB_ERR_ARGUMENT (-1)     // a null or non-UTF-8 argument, JSON that does not read, a number out of range
#define EB_ERR_NOT_FOUND (-2)    // no such module, Bible, chapter, entry, source or file
#define EB_ERR_LOCKED (-3)       // the module is enciphered and has no key
#define EB_ERR_WRONG_KEY (-4)    // the key does not open the module
#define EB_ERR_UNSUPPORTED (-5)  // eBiblia does not read it, or the call does not apply to it
#define EB_ERR_IO (-6)
#define EB_ERR_CANCELLED (-7)
#define EB_ERR_FETCH (-8)        // a download failed ("swordCode", "httpStatus")
#define EB_ERR_CORRUPT (-9)      // a module's files, a download or an index that cannot be read
#define EB_ERR_NO_INDEX (-10)    // the module has no current search index: build it first
#define EB_ERR_PANIC (-99)

/* ---- Buffers ----------------------------------------------------------------------------------------------------- */

/// The library's bytes, 8-byte aligned.
typedef struct eb_buffer {
	uint8_t *data;
	size_t len;
} eb_buffer;

/// Frees a buffer the library filled, and empties it; an empty one is left as it is.
void eb_buffer_free(eb_buffer *buffer);

/// A bulky result, laid out flat in its buffer: this header, then `rows * columns` uint32_t cells, row by row, then the
/// UTF-8 text the string cells point into. A string is two cells: its start in the text and its length in bytes (no zero
/// byte after it). Little-endian (as every platform eBiblia is built for). Each call names its columns (EB_CHAPTER_*,
/// EB_KEY_*, EB_VERSE_*, EB_HIT_*).
typedef struct eb_table {
	uint32_t rows;
	uint32_t columns;
} eb_table;

/// A cell of a table in `buffer`.
static inline uint32_t eb_table_cell(const eb_buffer *buffer, uint32_t row, uint32_t column) {
	const eb_table *table = (const eb_table *)(const void *)buffer->data; // 8-byte aligned
	return ((const uint32_t *)(table + 1))[(size_t)row * table->columns + column];
}

/// The text of a table in `buffer`, which its string cells point into.
static inline const char *eb_table_text(const eb_buffer *buffer) {
	const eb_table *table = (const eb_table *)(const void *)buffer->data; // 8-byte aligned
	return (const char *)((const uint32_t *)(table + 1) + (size_t)table->rows * table->columns);
}

/// The library's version ("0.1.0"), a static string.
const char *eb_version(void);

/* ---- Progress and cancelling ------------------------------------------------------------------------------------ */

/// What a long call reports to and asks whether to stop; either function may be null, and so may the pointer given.
/// Called on the thread that made the call, during it.
typedef struct eb_progress {
	void *context;
	/// Done so far and in all: bytes for a download, chapters (SWORD) or books (USFM) for an index; total 0 when not
	/// known.
	void (*report)(void *context, uint64_t done, uint64_t total);
	/// Not zero when the reader has cancelled.
	int32_t (*cancelled)(void *context);
} eb_progress;

/* ---- The library ------------------------------------------------------------------------------------------------ */

typedef struct eb_library eb_library;

/// Opens the library in `root` (holding mods.d and modules), with the USFM Bibles kept in `usfm_folder` (or null:
/// none) and the search indexes in `index_folder` (or null: no search). Fills `library`; {"modules": count}.
int32_t eb_library_open(const char *root, const char *usfm_folder, const char *index_folder, eb_library **library,
		eb_buffer *out);

/// Closes a library; the handle must not be used again.
void eb_library_close(eb_library *library);

/// Reads the library's folders again (it also does so by itself when a conf has changed). null.
int32_t eb_library_reload(const eb_library *library, eb_buffer *out);

/// The listed SWORD modules (not utility ones), by name: [module].
int32_t eb_library_modules(const eb_library *library, eb_buffer *out);

/// One SWORD module, listed or not: module.
int32_t eb_library_module(const eb_library *library, const char *name, eb_buffer *out);

/// Whether a module declares a feature ("GreekDef", "StrongsNumbers", ...): a Feature entry, or a GlobalOptionFilter
/// for it. true or false.
int32_t eb_library_has_feature(const eb_library *library, const char *name, const char *feature, eb_buffer *out);

/// A value from a module's conf (the first, where a key repeats): a string, or null when the conf has none.
int32_t eb_library_config_entry(const eb_library *library, const char *name, const char *key, eb_buffer *out);

/// A module's About page: about. `current_version` (or null) is shown as the version installed beside the module's.
int32_t eb_library_about(const eb_library *library, const char *name, const char *current_version, eb_buffer *out);

/// Keeps the key the reader entered for an enciphered module in its conf (`key` null takes it out, leaving the module
/// locked); the module is opened with it at the next read. null. EB_ERR_UNSUPPORTED for a module not enciphered,
/// EB_ERR_ARGUMENT for a key a conf cannot hold.
int32_t eb_library_set_cipher_key(const eb_library *library, const char *name, const char *key, eb_buffer *out);

/// Installs the modules of a folder laid out as a library (mods.d and the modules' files), each replacing an installed
/// one of its name: [{"name", "installed", "error" ("refused", "missing", "io"), "message"}].
int32_t eb_library_install_folder(const eb_library *library, const char *folder, eb_buffer *out);

/// Installs the modules of a zip laid out as a library; as eb_library_install_folder.
int32_t eb_library_install_zip(const eb_library *library, const char *zip, eb_buffer *out);

/// Installs a zip uploaded by hand (Module Maintainer Mode): SWORD modules when it holds a mods.d, else a USFM Bible,
/// described from `catalogue` (a JSON array of records, or null), its copr.htm, or its books; `file_name` (or null) is
/// the name it was uploaded under. {"sword": [...]} as eb_library_install_folder, or {"usfm": bible, "describedFrom":
/// "catalogue" | "copr" | "books"}; a USFM Bible refused is EB_ERR_UNSUPPORTED.
int32_t eb_library_install_upload(const eb_library *library, const char *zip, const char *file_name,
		const char *catalogue, eb_buffer *out);

/// Removes a module (or, with no SWORD module of that name, the USFM Bible) and its search index. null.
int32_t eb_library_remove(const eb_library *library, const char *name, eb_buffer *out);

/// The installed USFM Bibles, by title: [bible].
int32_t eb_library_usfm_bibles(const eb_library *library, eb_buffer *out);

/* ---- Reading ------------------------------------------------------------------------------------------------------ */

/// A chapter of a Bible or commentary in the module's own markup, for ScriptureViewer: an eb_table of its entries from
/// verse 0 (the chapter's introduction), its text the chapter's; a linked entry shares the one before's text (a note on
/// several verses). `book` is an OSIS id ("Ps"). EB_ERR_LOCKED, EB_ERR_WRONG_KEY for a locked module.
int32_t eb_library_chapter(const eb_library *library, const char *name, const char *book, int32_t chapter,
		eb_buffer *out);

#define EB_CHAPTER_VERSE 0         // the verse; 0 for the chapter's introduction
#define EB_CHAPTER_TEXT 1          // the entry's text (start, length)
#define EB_CHAPTER_LINKED 3        // 1 when the entry shares the one before's text
#define EB_CHAPTER_COLUMNS 4

/// A dictionary's entry, found as SWORD finds it (case aside; Strong's numbers with or without their zeros): {"key"
/// (as the module names it), "text"}.
int32_t eb_library_entry(const eb_library *library, const char *name, const char *key, eb_buffer *out);

/// Every key of a dictionary, in the module's order: an eb_table of strings. A large dictionary takes a moment.
int32_t eb_library_keys(const eb_library *library, const char *name, eb_buffer *out);

#define EB_KEY_TEXT 0              // the key (start, length)
#define EB_KEY_COLUMNS 2

/// A chapter's verses as plain text, the words alone (no headings, notes or markers), as the search reads them, for
/// its result rows: an eb_table, a psalm's canonical title its own row. From a SWORD Bible or commentary, or a USFM
/// Bible.
int32_t eb_library_verse_texts(const eb_library *library, const char *name, const char *book, int32_t chapter,
		eb_buffer *out);

#define EB_VERSE_VERSE 0           // the verse; for a title, the verse it stands before (0 when none follows)
#define EB_VERSE_LAST_VERSE 1      // the last verse of a bridge; 0 for none
#define EB_VERSE_TITLE 2           // 1 for a psalm's canonical title
#define EB_VERSE_TEXT 3            // the text (start, length)
#define EB_VERSE_COLUMNS 5

/* ---- Texts for the reader ---------------------------------------------------------------------------------------- */

// A text parsed and presented for the reader, as "encoded text" (ScriptureViewer's ScriptureText(encoded:) reads it;
// the layout is version 2 of docs/ARCHITECTURE.md §5, "Encoded text"): little-endian, read in place; "EBTX", a version,
// a table of sections (the text in UTF-16, its spans, verses, notes, word anchors, strings, lexical data, the notes'
// references, the passage's identity). `options` is the reader's choice, a sum of EB_OPTION_*: what to show, and which
// marks to keep. A module's accents and points are taken out only when its conf declares the filter
// (GlobalOptionFilter=UTF8GreekAccents and the like) and the option to keep them is off; a USFM Bible's as chosen.

#define EB_OPTION_HEADINGS 1
#define EB_OPTION_FOOTNOTES 2
#define EB_OPTION_CROSS_REFERENCES 4
#define EB_OPTION_STRONGS 8
#define EB_OPTION_MORPHOLOGY 16
#define EB_OPTION_RED_LETTER 32
#define EB_OPTION_VERSE_PER_LINE 64
#define EB_OPTION_GREEK_ACCENTS 128      // keep them
#define EB_OPTION_HEBREW_POINTS 256      // keep them
#define EB_OPTION_CANTILLATION 512       // keep them

/// A chapter of a Bible or commentary (a SWORD module's, or a USFM Bible's by its name), parsed and presented: encoded
/// text. As the apps' reader reads a chapter: its introduction (verse 0) first; an empty entry, and one the same as the
/// entry before it (a linked or repeated entry), left out; a commentary's verse numbers each on a line of its own. Its
/// identity is the work, its versification, the book and the chapter. `book` is an OSIS id. EB_ERR_UNSUPPORTED for a
/// module in TEI; EB_ERR_LOCKED, EB_ERR_WRONG_KEY for a locked one.
int32_t eb_library_text(const eb_library *library, const char *name, const char *book, int32_t chapter, uint32_t options,
		eb_buffer *out);

/// A dictionary's (or devotional's) entry, found as eb_library_entry finds it, parsed and presented as the apps' study
/// pages show an entry (OSIS and GBF for `options`; TEI and ThML with headings, notes and red letter, whatever
/// `options` says; plain text as it is): encoded text, with no identity.
int32_t eb_library_entry_text(const eb_library *library, const char *name, const char *key, uint32_t options,
		eb_buffer *out);

/// What a commentary says on one verse, for the study pages: the verse's entries (a linked one too) joined by line
/// ends, parsed as eb_library_entry_text parses an entry, as a commentary: encoded text. EB_ERR_NOT_FOUND when it says
/// nothing on the verse.
int32_t eb_library_commentary_text(const eb_library *library, const char *name, const char *book, int32_t chapter,
		int32_t verse, uint32_t options, eb_buffer *out);

/// One verse with no number or heading around it, for a place that quotes a verse (the apps' unlock screen): the
/// verse's first entry parsed on its own (ThML with notes as EB_OPTION_FOOTNOTES says and no markers): encoded text.
/// EB_ERR_NOT_FOUND when the module has no text for the verse; EB_ERR_UNSUPPORTED for TEI.
int32_t eb_library_verse_text(const eb_library *library, const char *name, const char *book, int32_t chapter,
		int32_t verse, uint32_t options, eb_buffer *out);

/// A USFM Bible's books, versification and what its text carries: {"name", "versification": {"name", "source"
/// ("chosen" by its record, "settings" or "vrsFile" its folder declares, "bestFit" for its text), "file" (a .vrs
/// file's name, or null), "books": [{"osis", "name", "newTestament", "versesPerChapter"}], "mappings": [{"here",
/// "original", "count"}], "excluded": [verse]}, "books": [{"code", "osis", "name", "shortName", "longName",
/// "abbreviation", "chapters"}], "features": {"headings", "footnotes", "crossReferences", "redLetter", "strongs",
/// "morphology"}}, a verse {"book", "chapter", "verse", "part"}. The versification's books are the Bible's own; its name,
/// mappings and excluded verses those of a Paratext system (eb_versification_paratext).
int32_t eb_library_usfm_bible(const eb_library *library, const char *name, eb_buffer *out);

/* ---- Search --------------------------------------------------------------------------------------------------------- */

#define EB_RANGE_ALL 0
#define EB_RANGE_OLD_TESTAMENT 1
#define EB_RANGE_NEW_TESTAMENT 2
#define EB_RANGE_BOOK 3            // the book named by `book`, an OSIS id

/// Whether a Bible or commentary (SWORD or USFM) has a current search index: true or false. An index built from an
/// older copy of the module, or in an older format, is not current.
int32_t eb_library_has_index(const eb_library *library, const char *name, eb_buffer *out);

/// The bytes a Bible's or commentary's current search index takes on disk: a number, or null when it has none.
int32_t eb_library_index_size(const eb_library *library, const char *name, eb_buffer *out);

/// Builds a Bible's or commentary's search index in place of any it had (seconds). `progress` (or null) hears the
/// chapters or books done and is asked whether to stop: cancelled, nothing is kept (EB_ERR_CANCELLED). {"entries"}.
int32_t eb_library_build_index(const eb_library *library, const char *name, const eb_progress *progress,
		eb_buffer *out);

/// Deletes a Bible's or commentary's search index. null.
int32_t eb_library_delete_index(const eb_library *library, const char *name, eb_buffer *out);

/// Searches with a query as the apps' search sheets write it (&& all, || any, "a phrase", word* a prefix,
/// lemma:G25 a Strong's number), in a range (EB_RANGE_*; `book` for EB_RANGE_BOOK, else null): an eb_table of hits
/// in the module's order, each book's id once in its text. EB_ERR_NO_INDEX until the index is built.
int32_t eb_library_search(const eb_library *library, const char *name, const char *query, int32_t range,
		const char *book, eb_buffer *out);

#define EB_HIT_BOOK 0              // the book's OSIS id (start, length)
#define EB_HIT_CHAPTER 2
#define EB_HIT_VERSE 3             // for a title, the verse it stands before
#define EB_HIT_LAST_VERSE 4        // the last verse of a bridge; 0 for none
#define EB_HIT_TITLE 5             // 1 for a psalm's title
#define EB_HIT_COLUMNS 6

/// "Did you mean …?": for each word of the query the index lacks, its closest words (at most `limit`): [{"word",
/// "candidates"}].
int32_t eb_library_suggestions(const eb_library *library, const char *name, const char *query, uint32_t limit,
		eb_buffer *out);

/// The query with the closest words put in for those the index lacks: a string, or null when nothing is to change.
int32_t eb_library_did_you_mean(const eb_library *library, const char *name, const char *query, eb_buffer *out);

/* ---- Versifications, book names and references ---------------------------------------------------------------- */
/* A locale is named in each call ("de", "pt_BR"; "fr-CA" is "fr"; null or one SWORD lacks: English). */

/// The versification systems: [string] ("KJV", "NRSV", ...).
int32_t eb_versification_systems(eb_buffer *out);

/// The books of a system (null, or one SWORD does not have: KJV's) named in a locale: {"system", "books": [{"osis",
/// "name", "displayName" ("3 John" for SWORD's "III John"), "abbreviation", "englishName", "newTestament",
/// "versesPerChapter"}]}.
int32_t eb_versification_books(const char *system, const char *locale, eb_buffer *out);

/// Paratext's standard versifications (SIL's), for USFM Bibles: the one named (its code, "eng", or its name,
/// "English", in any case), {"name", "books": [{"osis", "name", "newTestament", "versesPerChapter"}], "mappings":
/// [{"here", "original", "count"}], "excluded": [verse]}, a verse {"book", "chapter", "verse", "part"}; with a null name
/// all six, in Paratext's numbering (Original, Septuagint, Vulgate, English, Russian Protestant, Russian Orthodox).
/// EB_ERR_NOT_FOUND for a name that is none.
int32_t eb_versification_paratext(const char *name, eb_buffer *out);

/// SWORD's locales: [{"name", "description"}], English first.
int32_t eb_locales(eb_buffer *out);

/// The locale for the reader's preferred languages (a JSON array, the first preferred first: ["fr-CA", "en"]): the
/// first SWORD has, by its whole name or a shorter form; English when none. {"name", "description"}.
int32_t eb_locale_choose(const char *preferred, eb_buffer *out);

/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4"), read in a system (or null: KJV) with the
/// book names of a locale and SWORD's English ones: [{"book" (OSIS), "chapter", "verse", "osis" ("John.3.16"),
/// "text" ("John 3:16" in the locale), "displayText" (as the apps show it: "3 John 1:1")}].
int32_t eb_verses(const char *reference, const char *system, const char *locale, eb_buffer *out);

/// SWORD's English name for a book's name in a locale ("1. Mose" in "de" is "Genesis"; an English name is itself): a
/// string, or null when the locale has no such name.
int32_t eb_english_book_name(const char *name, const char *locale, eb_buffer *out);

/* ---- Downloads ----------------------------------------------------------------------------------------------------- */
/* The HTTP is the app's (URLSession, Android's HTTP client): it gives an eb_fetcher when it opens the installer. For
 * each URL the installer calls `fetch` on the calling thread; it gives the body to eb_fetch_append (in one piece or
 * as it arrives), may report progress with eb_fetch_progress, asks eb_fetch_cancelled, and returns a status. */

typedef struct eb_fetch_call eb_fetch_call;

#define EB_FETCH_OK 0              // the body has all been given
#define EB_FETCH_CANCELLED (-1)
#define EB_FETCH_TIMED_OUT (-2)
#define EB_FETCH_DENIED (-3)       // the server refused the request or its certificate
#define EB_FETCH_FAILED (-10)      // anything else (no network, a broken connection); eb_fetch_fail may say what
/* or the HTTP status of an answer that is an error (400 and above) */

typedef struct eb_fetcher {
	void *context;
	/// Fetches `url` completely (following redirects). Must be there.
	int32_t (*fetch)(void *context, const char *url, eb_fetch_call *call);
	/// The size of what `url` would give (an HTTP HEAD), or -1 when the server does not say. May be null.
	int64_t (*size)(void *context, const char *url);
	/// Called once when the installer is closed (or could not be opened), to let go of `context`. May be null.
	void (*release)(void *context);
} eb_fetcher;

/// Adds bytes to the body, in order. EB_OK, or EB_ERR_CANCELLED when the reader has cancelled (stop, and return
/// EB_FETCH_CANCELLED).
int32_t eb_fetch_append(eb_fetch_call *call, const uint8_t *bytes, size_t length);

/// Reports the bytes received so far and in all (`total` below 0 when the server has not said).
void eb_fetch_progress(eb_fetch_call *call, uint64_t done, int64_t total);

/// Not zero when the reader has cancelled: stop, and return EB_FETCH_CANCELLED.
int32_t eb_fetch_cancelled(const eb_fetch_call *call);

/// Says why the request failed, before `fetch` returns EB_FETCH_FAILED.
void eb_fetch_fail(eb_fetch_call *call, const char *message);

typedef struct eb_installer eb_installer;

/// Opens the installer of the sources file in `folder` (InstallMgr.conf, written with the default sources when there
/// is none; each source's list of modules kept beside it), fetching through `fetcher` (copied; or null: nothing can
/// be fetched). Fills `installer`; null.
int32_t eb_installer_open(const char *folder, const eb_fetcher *fetcher, eb_installer **installer, eb_buffer *out);

/// Closes an installer (its fetcher's `release` is called); the handle must not be used again.
void eb_installer_close(eb_installer *installer);

/// The sources, in the file's order: [{"caption", "protocol" ("HTTPS", "HTTP", "FTP"), "host", "directory", "uid",
/// "packagePreference", "usable" (not FTP)}].
int32_t eb_installer_sources(const eb_installer *installer, eb_buffer *out);

/// Adds a source, a JSON object as eb_installer_sources lists them ("uid", "packagePreference" and "usable" may be
/// left out): true, or false when there is one of that caption.
int32_t eb_installer_add_source(const eb_installer *installer, const char *source, eb_buffer *out);

/// Removes the source of that caption and its list of modules: true, or false when there is none.
int32_t eb_installer_remove_source(const eb_installer *installer, const char *caption, eb_buffer *out);

/// Writes the default sources in place of the file's. null.
int32_t eb_installer_reset_sources(const eb_installer *installer, eb_buffer *out);

/// Fetches CrossWire's master list of repositories and adds those not yet sources, over HTTPS where offered (those
/// offered only by FTP are left out): [caption] of those added.
int32_t eb_installer_sync(const eb_installer *installer, const eb_progress *progress, eb_buffer *out);

/// Fetches a source's list of modules (mods.d.tar.gz) in place of the one kept; progress in bytes. null.
int32_t eb_installer_refresh(const eb_installer *installer, const char *caption, const eb_progress *progress,
		eb_buffer *out);

/// The modules a refreshed source offers, by name, each against the copy installed in `library`: [module] with
/// "status": "new", "updated", "older" or "same". EB_ERR_NOT_FOUND before the source is refreshed.
int32_t eb_installer_offered(const eb_installer *installer, const char *caption, const eb_library *library,
		eb_buffer *out);

/// One module a refreshed source offers: module.
int32_t eb_installer_offered_module(const eb_installer *installer, const char *caption, const char *name,
		eb_buffer *out);

/// A value from the conf of a module a refreshed source offers ("InstallSize", "About", ...): a string or null.
int32_t eb_installer_offered_config_entry(const eb_installer *installer, const char *caption, const char *name,
		const char *key, eb_buffer *out);

/// The About page of a module a refreshed source offers: about. `current_version` (or null) is the installed copy's.
int32_t eb_installer_offered_about(const eb_installer *installer, const char *caption, const char *name,
		const char *current_version, eb_buffer *out);

/// Downloads a module a refreshed source offers (its package, or else its files one by one) and installs it into
/// `library`, replacing an older copy; one eBiblia does not read is refused before anything is fetched. Progress in
/// bytes. As eb_library_install_folder.
int32_t eb_installer_install(const eb_installer *installer, const char *caption, const char *name,
		const eb_library *library, const eb_progress *progress, eb_buffer *out);

/// The repositories of USFM Bibles in the apps' Repositories.json (its text), or with null the apps' own list
/// (eBible.org): [{"id", "caption", "format", "homepage", "catalogue", "download", "details"}].
int32_t eb_usfm_repositories(const char *repositories_json, eb_buffer *out);

/// A repository's catalogue (`repository`, one of eb_usfm_repositories' objects): the copy kept from the last
/// download, or a fresh one when there is none or `refresh` is not zero. [record].
int32_t eb_installer_usfm_catalogue(const eb_installer *installer, const char *repository, int32_t refresh,
		const eb_progress *progress, eb_buffer *out);

/// The size in bytes of a Bible's download, when the server says (the fetcher's `size`): a number or null.
int32_t eb_installer_usfm_size(const eb_installer *installer, const char *repository, const char *id,
		eb_buffer *out);

/// Downloads a Bible a repository offers (`record`, one of its catalogue's) and installs it into the library's USFM
/// folder in place of an earlier copy; refused (EB_ERR_UNSUPPORTED) when the download holds no book of the Bible.
/// Progress in bytes. bible.
int32_t eb_installer_install_usfm(const eb_installer *installer, const char *repository, const char *record,
		const eb_library *library, const eb_progress *progress, eb_buffer *out);

#ifdef __cplusplus
}
#endif

#endif
