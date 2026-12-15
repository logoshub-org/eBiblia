// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// eBiblia's C interface (the `ebiblia` crate): the installed SWORD modules and USFM Bibles, reading them, the text's
// rules, versifications and references, downloads through the app's own HTTP, the search, and the reader's records
// (bookmarks, history, reading progress), without SWORD or CLucene.
// The Swift and Kotlin APIs are built on this; the apps call those.
//
// Conventions:
// - Strings are UTF-8 and end with a zero byte. A string argument marked "or null" may be null.
// - Every call that gives something back fills an eb_buffer and returns a status: EB_OK with the result, or a negative
//   EB_ERR_* with {"error": "<name>", "message": "..."} (JSON) and, for a
//   download, "swordCode" (SWORD's code for the failure: -1 cancelled, -2 timed out, -3 denied, -5 an HTTP error,
//   -9 no transport, -10 anything else) and "httpStatus". The buffer is the library's: free it with eb_buffer_free,
//   whatever the status. A result is JSON (UTF-8, no zero byte at the end; keys camelCase; a missing value null), but
//   for the bulky calls (eb_library_chapter, eb_library_keys, eb_library_verse_texts, eb_library_search,
//   eb_library_search_marks) and eb_text_blocks, asked each time a text is shown, whose result is an eb_table: numbers and text laid out flat, read in place without parsing.
// - Handles (eb_library, eb_installer, eb_bookmarks, eb_history, eb_reading_progress) may be used from any thread, by several at
//   once. Long calls (installing, building an index, refreshing a source) run on the calling thread, so call them off the
//   main thread; they do not hold the library up, so reading goes on meanwhile. A handle must not be closed while a call on it runs.
// - Every call catches a panic inside the library and reports it as EB_ERR_PANIC; nothing unwinds into the caller.
//
// The JSON objects that recur:
//   module:  {"name", "title" (the description, or the name), "description", "type" (SWORD's: "Biblical Texts",
//            "Commentaries", "Lexicons / Dictionaries", "Generic Books"), "kind" ("bible", "commentary",
//            "devotional", "dictionary" or null: the apps' lists), "category", "language" (one code for each
//            language, as eb_language gives it; "en" when the conf names none), "version",
//            "sourceType", "versification" ("KJV" when the conf names none), "rightToLeft", "unicode",
//            "osisQToTick", "verseKeyed", "encrypted", "locked" (enciphered, no key entered),
//            "declaresGreekAccents", "declaresHebrewPoints", "declaresCantillation",
//            "readingPlan" (a devotional whose days are chapters to read), "installSize" (bytes, or null), "utility",
//            "refused" (why eBiblia does not read it, or null)}
//   bible:   an installed USFM Bible: {"name" (its folder's), "title", "shortName", "folder", "record"}
//   record:  a USFM Bible's catalogue record, with the apps' EBUSFMTranslation keys ("id", "languageCode", "title",
//            ...)
//   chapter: a chapter of a work: {"book" (OSIS), "chapter", "lastVerse", "text" (its reference in the locale,
//            "3 John 1"), "englishText" (in English)}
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
/// EB_KEY_*, EB_VERSE_*, EB_HIT_*, EB_MARK_*, EB_BLOCK_*).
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

/// What a work of that name is, as a reader's module button and the lists name it: {"name", "usfm", "title",
/// "shortName"}. A SWORD module comes first, as everywhere a work is found by name: "usfm" false, its title and its name
/// as the short name. Else an installed USFM Bible: "usfm" true, its title and its short name ("KJV2006" for eBible.org's
/// "eng-kjv2006"). Null when neither is installed.
int32_t eb_library_work(const eb_library *library, const char *name, eb_buffer *out);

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

/// The keys of a dictionary, in the module's order, as they are shown ("Aaron" for a module's "AARON"; a number or a code
/// as it is): an eb_table of strings. With `matching` (or null: all), those that hold it, case and accents aside. Every
/// call that takes a key takes one of these.
int32_t eb_library_keys(const eb_library *library, const char *name, const char *matching, eb_buffer *out);

#define EB_KEY_TEXT 0              // the key (start, length)
#define EB_KEY_COLUMNS 2

/// What a dictionary's key stands for, to show beside it in a list: the word a Strong's number ("03588") numbers, or the
/// first line of what a module of morphology codes says of a code ("Noun, Nominative, Singular, Feminine"). A string;
/// null for any other key. The entry is read, so ask only for the keys on screen.
int32_t eb_library_key_meaning(const eb_library *library, const char *name, const char *key, eb_buffer *out);

/// The installed lexicon that explains a Strong's number or a morphology code, as a text's word carries it
/// ("strong:H7225", "G3056", "robinson:N-NSF"); its entry is then eb_library_entry_text's. {"title" (as it is shown:
/// "H7225", "N-NSF"; bare digits are Greek), "feature" (what the modules that explain it declare: "GreekDef",
/// "HebrewDef", "GreekParse", "HebrewParse"; null when no module explains its kind), "modules" (the installed ones
/// looked in: the `preferred`, a JSON array of names or null, then every other that declares the feature), "module" and
/// "key" (the first that has it, and its key there; both null when none has)}. So an empty "modules" is no lexicon
/// installed, and a null "module" beside others no such entry. null for a token that is neither.
int32_t eb_library_lexicon(const eb_library *library, const char *token, const char *preferred, eb_buffer *out);

/* The study resolver: what a tap leads to, found in the installed modules and USFM Bibles.
 *
 *   settings:  {"bible" (the Bible the reader has open: references are read in it), "locale" (references are named in it;
 *              null: English), "lexicons": {"strongsGreek", "strongsHebrew", "morphologyGreek", "morphologyHebrew"} (the
 *              reader's choices, best first, each an array of names: the usual ones follow, then every other that
 *              explains the kind, by name), "searchLink" (a Strong's entry ends with a link, "findAllOccurrences", that searches for
 *              the number: "search://H7225"; true when left out), "opensBible" (a reference is a link to open the Bible there, as a
 *              reading plan's are, not its verses), "words" (the app's own for the messages, each in English when left
 *              out: "findAllOccurrences", "noGreekStrongsLexicon", "noHebrewStrongsLexicon", "noGreekMorphologyLexicon",
 *              "noHebrewMorphologyLexicon", "morphologyNotExplained", "notIn" ("{entry} is not in {lexicons}."),
 *              "notInstalled" ("{module} is not installed."), "noCommentary")}, every key of it optional; or null.
 *   answer:    {"title", "text" (to show, in the form eb_text_json gives, or null), "link" (to open: "bible:///John%203:16",
 *              "search://G3056", a web address; or null)}.
 *
 * A Strong's number or a morphology code: the first lexicon that has it, or why none does. A word: each of its numbers,
 * then each of its codes, in one text, each under its number or code in bold, titled by them joined with " · ". A note:
 * its words, and under them the verses its references name, untitled. A cross-reference or a reference: its verses in the
 * settings' Bible (a reference's own work when that is installed), at most 40, each on a line of its own, its reference a
 * link to it ("bible:///" and the reference as shown, escaped); a cross-reference is titled by the Bible's name (a USFM
 * Bible's short name), a reference by itself. With "opensBible", a reference is only that link, to its first verse. A
 * reference that names no book is in the book and chapter it is written in. A dictionary's link: its entry, or why there
 * is none. A link of the schemes http, https, search or bible: itself, to open. */

/// What a tap on `target` (a tap target as eb_text_tap gives it, or one made by hand: only "kind" and "key" are needed)
/// leads to: answer, or null when it leads nowhere (a verse number, a note with no words, a passage with no verses).
int32_t eb_library_study(const eb_library *library, const char *target, const char *settings, eb_buffer *out);

/// What a commentary says on one verse (`book` an OSIS id), as answer: titled "MHC John 3:16" (the reference in the
/// settings' locale), the text eb_library_commentary_text gives, or the "noCommentary" words when it says nothing there.
/// null when there is no such module or book.
int32_t eb_library_study_commentary(const eb_library *library, const char *name, const char *book, int32_t chapter,
		int32_t verse, const char *settings, eb_buffer *out);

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

/// The verses a reference names in a Bible or commentary, each with its words, in the reference's order: an array of
/// {"verse": {as eb_verses}, "lastVerse", "text"}, the words alone, as eb_library_verse_texts gives them. The whole
/// reference is read at once ("Ps 2:1; 3:4-6, 8; Mt 5:3", "Gen.1.1 Gen.1.2", "1 Thessalonians 1"), in the work's own
/// books: a SWORD module's are its versification's, named in the locale (null: English) or in English; a USFM Bible's its
/// own, also by its own names for them. `from` is where the reference is written ("Judges 6:17"; null: not known): what
/// numbers before any book are in. A bridge is given once, whole: "lastVerse" is its last verse (else null), its "verse"
/// its first, named "John 3:16-17"; verse 0 (a link to a psalm's title) is the title. A verse the work has no words for is
/// left out; at most `limit` are given (0: all). EB_ERR_UNSUPPORTED for a dictionary.
int32_t eb_library_passage(const eb_library *library, const char *name, const char *reference, const char *from,
		uint32_t limit, const char *locale, eb_buffer *out);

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

/// A USFM Bible's books, the versification it follows and what its text carries: {"name", "versification", "books":
/// [{"code", "osis", "name", "shortName", "longName", "abbreviation", "newTestament", "versesPerChapter", "chapters"}],
/// "features": {"headings", "footnotes", "crossReferences", "redLetter", "strongs", "morphology"}}. The books are the Bible's
/// own, each chapter's verses up to its highest number (0 for one it does not have); the versification is the name of one of
/// SWORD's systems (eb_versification_systems): the one its record chooses, else the nearest to its books.
int32_t eb_library_usfm_bible(const eb_library *library, const char *name, eb_buffer *out);

/// The chapter `by` chapters on from a reference's ("John 3", "John 3:16"; -1 the one before, 0 the chapter itself) in a
/// Bible or commentary's books, over the books' boundaries: a SWORD module's are its versification's, a USFM Bible's its
/// own, over the chapters it lacks. The reference's book is named in the locale (null: English), in English, by its OSIS
/// id, or in another of SWORD's languages. chapter; null past either end, and when the reference names no chapter or a
/// book the work does not have. EB_ERR_UNSUPPORTED for a dictionary.
int32_t eb_library_step(const eb_library *library, const char *name, const char *reference, int32_t by,
		const char *locale, eb_buffer *out);

/// The chapters of a Bible or commentary a reference names ("Genesis 4-7", "Ps 1; 3:2"), read as eb_library_passage reads
/// it: [chapter], each once, in the order it names them.
int32_t eb_library_chapters(const eb_library *library, const char *name, const char *reference, const char *locale,
		eb_buffer *out);

/// The chapters of a Bible the entry of a reading plan (`name`) for a day (`key`, "11.10") sends the reader to, those its
/// links name: [chapter], each once, in their order; empty for an entry that names none. EB_ERR_NOT_FOUND when the plan
/// has no such day.
int32_t eb_library_reading(const eb_library *library, const char *name, const char *key, const char *bible,
		const char *locale, eb_buffer *out);

/* ---- The text's rules ------------------------------------------------------------------------------------------------ */

// Each rule of the text is a call over a text's encoded bytes, as the calls above give them (`bytes`, `len`): it reads
// them and keeps nothing, so there is no handle and any thread may call. Bytes that are not encoded text are
// EB_ERR_ARGUMENT. Offsets and lengths count UTF-16 units of the text, as the model's do.
//
// The JSON objects these give:
//   target:      what a tap landed on: {"kind" ("strongs", "morph", "footnote", "crossReference", "scripture", "entry",
//                "verse", "word", "link"), "key", "attributes" ({string: string}: a link's "work" and "entry", a note's
//                "text" and "references", a Strong's number's "language", a code's "scheme", "code" and "language", a
//                word's "lemma" and "morph"), "context": {"offset", "verse", "wordIndex", "passage" (identity)}, "strongs"
//                (a "strongs" target's number), "morphology" (a "morph" target's code), "lexicalData" (a "word"
//                target's)}; what is not there is null
//   copied:      text as copied: {"text" (the words: notes' letters, markers and word joiners left out, verse numbers
//                plain and set apart by a space), "verses": {"first", "last"} (the verses it touches; null for a text
//                with none), "takesInVerseNumber"}
//   identity, a Strong's number, a code and lexical data are as in the text's JSON (eb_text_json): {"work",
//   "versification", "book", "chapter"}, {"language": "greek" or "hebrew", "number", "suffix"}, {"scheme", "code",
//   "language"}, {"strongs": [...], "morphology": [...], "unrecognised": [string]}, a value left out when there is none.

/// Where a tap at `offset` lands: target, the most specific of what lies there (a marker over a link, a link over a
/// verse number, a verse number over a word); null when nothing there can be tapped.
int32_t eb_text_tap(const uint8_t *bytes, size_t len, uint32_t offset, eb_buffer *out);

/// A range of the text as copied: copied. The range is clipped to the text; one with nothing in it copies as nothing.
int32_t eb_text_copied(const uint8_t *bytes, size_t len, int64_t start, int64_t length, eb_buffer *out);

/// One verse as copied: copied, or null when the text has no such verse. A verse of a bridge copies the bridge; a verse
/// in parts (14a, 14b) from its first part to the end of its last.
int32_t eb_text_copied_verse(const uint8_t *bytes, size_t len, uint32_t verse, eb_buffer *out);

/// Where highlights paint: `highlights` is [{"verse"} or {"start", "length"}, with "style": {"name" ("search",
/// "bookmark"), "colour" (#RRGGBB, or null)}]; the answer is [{"start", "length", "style"}], in their order. A verse is
/// painted from its number to its end (a bridge's whole, a verse in parts every part); a verse the text does not hold,
/// and a range not wholly inside the text or empty, paint nothing.
int32_t eb_text_highlights(const uint8_t *bytes, size_t len, const char *highlights, eb_buffer *out);

/// The text's paragraphs with a style sheet's rules (`sheet` as eb_style_sheet_classic gives it, or null for that
/// sheet): an eb_table (EB_BLOCK_*), in order. A role's rules are the sheet's for that role (a role it does not name has
/// the plain rules); the spaces are after the rules for paragraphs that follow one another: two paragraphs one directly
/// after the other have one gap, the larger of the first's space below and the second's above, carried below the first;
/// none when they have the same role. Only the paragraphs are read of the text, as this is asked each time it is shown.
int32_t eb_text_blocks(const uint8_t *bytes, size_t len, const char *sheet, eb_buffer *out);

#define EB_BLOCK_START 0           // the paragraph's start (UTF-16)
#define EB_BLOCK_LENGTH 1          // and its length
#define EB_BLOCK_ROLE 2            // its role's name, "q1" (start, length)
#define EB_BLOCK_SPACE_BEFORE 4    // the space above it in em: a double's IEEE 754 bits (low 32, high 32)
#define EB_BLOCK_SPACE_AFTER 6     // the space below it in em, the same
#define EB_BLOCK_COLUMNS 8

/// What in the text breaks the model's rules (crates/ebtext/src/validation.rs), for a provider to check what it makes:
/// [string], a line each, the first 100 at most; empty when it keeps them all.
int32_t eb_text_problems(const uint8_t *bytes, size_t len, eb_buffer *out);

/// The text as JSON: {"text", "spans": [{"start", "length", "kind", and the one value its kind carries: "role",
/// "verse", "number", "code", "lexical", "id", "target" or "gloss"}], "verses": [{"verse", "start", "length",
/// "lastVerse", "label"}], "notes": [{"id", "text", "references", "kind"}], "words": [{"verse", "index", "start",
/// "length"}], "identity"}: ebtext's JSON form (crates/ebtext/src/json.rs), which eb_text_from_json reads.
int32_t eb_text_json(const uint8_t *bytes, size_t len, eb_buffer *out);

/// A text from JSON in eb_text_json's form (another provider's text, for the same viewer): encoded text. A span of a kind
/// not known, or a block of a role not known, is left out; EB_ERR_ARGUMENT for JSON that is not a text.
int32_t eb_text_from_json(const char *json, eb_buffer *out);

/// The text with `heading` on a line of its own above it, in the paragraph role named `role` ("s1"): encoded text.
/// Everything that points into the text moves down; a heading blank once trimmed changes nothing. EB_ERR_ARGUMENT for a
/// role not known.
int32_t eb_text_prepending_heading(const uint8_t *bytes, size_t len, const char *heading, const char *role,
		eb_buffer *out);

/// A detail pane's `count` sections made one text: each a title (or null) and a text's bytes (`texts[i]`, `lengths[i]`).
/// Each title that is not empty is a bold line above its text, a blank line between sections; notes are named "d1",
/// "d2" ..., and verses and words left out. Encoded text.
int32_t eb_text_combined(const char *const *titles, const uint8_t *const *texts, const size_t *lengths, size_t count,
		eb_buffer *out);

/// PocketSword's style sheet as JSON: {"blocks": {role: {"sizeScale", "bold", "italic", "alignment" ("leading",
/// "center", "trailing"), "firstLineIndent", "wrapIndent", "spaceBefore", "spaceAfter"}}, "lineHeight", "verseNumber",
/// "lexicalMarker", "footnoteMarker", "superscript" (each {"sizeScale", "raise", "italic", "color" ("text", "marker",
/// "redLetter", "link")}), "smallScale", "divineNameScale", "rubyScale"}. Lengths are in em. A host changes it and gives it to
/// eb_text_blocks.
int32_t eb_style_sheet_classic(eb_buffer *out);

/* ---- Search --------------------------------------------------------------------------------------------------------- */

#define EB_RANGE_ALL 0
#define EB_RANGE_OLD_TESTAMENT 1
#define EB_RANGE_NEW_TESTAMENT 2
#define EB_RANGE_BOOK 3            // the book of the reference `book`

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

// A search is what the reader typed (`typed`) and how it is taken (`how`, a sum): a verse has all the words (0), any of
// them, or all of them as one phrase. What is typed may say more: "a phrase", bless* a word's beginning, AND or &&, OR or
// ||, parentheses, lemma:G26 a Strong's number.
#define EB_SEARCH_ANY_WORD 1
#define EB_SEARCH_PHRASE 2         // not with EB_SEARCH_ANY_WORD; with EB_SEARCH_STRONGS, all the words
#define EB_SEARCH_WORD_STARTS 4    // each word is a word's beginning; not a phrase's
#define EB_SEARCH_STRONGS 8        // "G26", "h0430", "430" (either language) are Strong's numbers; other words are words

/// Searches a Bible or commentary in a range (EB_RANGE_*; for EB_RANGE_BOOK `book` is a reference, "John 3" or "Jn 3",
/// read in the work's own books, in the locale or in English; else null): an eb_table of hits in the work's order. A verse
/// is one hit; a psalm's title is one of its own only when its verse is not found too. References are in the locale (null:
/// English), a bridge whole ("John 3:16-17"). EB_ERR_NO_INDEX until the index is built; EB_ERR_NOT_FOUND for a book the
/// work does not have.
int32_t eb_library_search(const eb_library *library, const char *name, const char *typed, uint32_t how, int32_t range,
		const char *book, const char *locale, eb_buffer *out);

#define EB_HIT_BOOK 0              // the book's OSIS id (start, length)
#define EB_HIT_CHAPTER 2
#define EB_HIT_VERSE 3             // for a title, the verse it stands before
#define EB_HIT_LAST_VERSE 4        // the last verse of a bridge; 0 for none
#define EB_HIT_TITLE 5             // 1 for a psalm's title
#define EB_HIT_TEXT 6              // the reference in the locale (start, length)
#define EB_HIT_ENGLISH_TEXT 8      // ... and in English (start, length)
#define EB_HIT_COLUMNS 10

/// The words a search marks in a chapter as eb_library_text gives it for the same `options`: an eb_table of where each is
/// in the text, in UTF-16, in order. They are the words the search finds a verse by, wherever they stand in the chapter:
/// a word's possessive but not a longer word, the whole of a word whose beginning was typed, a phrase where its words
/// follow one another, the words that carry a Strong's number; nothing in headings and notes. No index is needed.
int32_t eb_library_search_marks(const eb_library *library, const char *name, const char *book, int32_t chapter,
		uint32_t options, const char *typed, uint32_t how, eb_buffer *out);

#define EB_MARK_START 0
#define EB_MARK_LENGTH 1
#define EB_MARK_COLUMNS 2

/// "Did you mean …?": for each whole word of a search the index lacks, its closest words (at most `limit`): [{"word",
/// "candidates"}].
int32_t eb_library_suggestions(const eb_library *library, const char *name, const char *typed, uint32_t how,
		uint32_t limit, eb_buffer *out);

/// What was typed with the closest words put in for those the index lacks, the rest as it was, to search the same way: a
/// string, or null when nothing is to change.
int32_t eb_library_did_you_mean(const eb_library *library, const char *name, const char *typed, uint32_t how,
		eb_buffer *out);

/* ---- Versifications, book names and references ---------------------------------------------------------------- */
/* A locale is named in each call ("de", "pt_BR"; "fr-CA" is "fr"; null or one SWORD lacks: English).
 * A book has one name in a language, the one shown: "3 John" for SWORD's "III John", "Revelation" for its "Revelation of
 * John". SWORD's spelling is understood wherever a name is given. */

/// The versification systems: [string] ("KJV", "NRSV", ...).
int32_t eb_versification_systems(eb_buffer *out);

/// The books of a system (null, or one SWORD does not have: KJV's) named in a locale: {"system", "books": [{"osis",
/// "name", "abbreviation", "englishName", "newTestament", "versesPerChapter"}]}.
int32_t eb_versification_books(const char *system, const char *locale, eb_buffer *out);

/// A language's code in one spelling and its name in English: {"code", "name"}: "de" and "German" for "deu", "ger" or "de".
/// For a code of no language known, the code as it is and a null name.
int32_t eb_language(const char *code, eb_buffer *out);

/// SWORD's locales: [{"name", "description"}], English first.
int32_t eb_locales(eb_buffer *out);

/// The locale for the reader's preferred languages (a JSON array, the first preferred first: ["fr-CA", "en"]): the
/// first SWORD has, by its whole name or a shorter form; English when none. {"name", "description"}.
int32_t eb_locale_choose(const char *preferred, eb_buffer *out);

/// The verses a reference names ("Jn 3:16", "1 Cor 13", "Rom 5, 8:1-4"), read in a system (or null: KJV) with the
/// book names of a locale and SWORD's English ones: [{"book" (OSIS), "chapter", "verse", "osis" ("John.3.16"),
/// "text" ("John 3:16" in the locale), "englishText" (in English)}]. Numbers before a book name nothing.
/// eb_library_passage gives the verses of a work, with their words.
int32_t eb_verses(const char *reference, const char *system, const char *locale, eb_buffer *out);

/// What a reference names, its book written out in full ("3 John 1:2", "John 3:16-18", "1. Mose 3", "Jude"): {"book"
/// (OSIS), "name", "englishName", "chapter", "verse", "lastVerse"}, the book named in the locale and in English; null for
/// what it does not say ("lastVerse" when it names one verse). The book may be named in the locale, in English or another
/// of SWORD's languages, or by its OSIS id. Null when no versification has the book, or what follows it is not a chapter
/// and verses. eb_verses reads what a reader types.
int32_t eb_reference(const char *text, const char *locale, eb_buffer *out);

/// A reference as a tab's title shows it, as a JSON string: the book cut to three letters (as a reader sees letters, a
/// letter with its marks one), keeping a number before it ("1 Corinthians 3:16" is "1 Cor 3:16", "1. Mose 3:1" is
/// "1. Mos 3:1"); a book of three letters or fewer whole; text with no space (the app's name) as it is.
int32_t eb_reference_title(const char *text, eb_buffer *out);

/// The line put above copied verses, as a JSON string: "John 3:16 KJV", "John 3:16–18 KJV" (an en dash), or the reference
/// alone when module is null. chapter is the chapter's reference as shown ("3 John 1").
int32_t eb_reference_copy_line(const char *chapter, int32_t first_verse, int32_t last_verse, const char *module, eb_buffer *out);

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

/// Opens the installer of the sources kept in `folder` (sources.json; each source's list of modules beside it),
/// fetching through `fetcher` (copied; or null: nothing can be fetched). `configuration` is the app's JSON (or null:
/// the library's own), {"version": 1, "sourceLists": [{"caption", "format" ("sword-master-list": CrossWire's
/// masterRepoList.conf; "sources": a file of this form), "url"}], "sources": [source]}: the sources when none are kept
/// yet, and the lists eb_installer_refresh_sources looks in for more. One that cannot be read is refused
/// (EB_ERR_ARGUMENT); a source or list in it of an unknown format, or without what it needs, is left out. Fills
/// `installer`; null.
int32_t eb_installer_open(const char *folder, const char *configuration, const eb_fetcher *fetcher,
		eb_installer **installer, eb_buffer *out);

/// Closes an installer (its fetcher's `release` is called); the handle must not be used again.
void eb_installer_close(eb_installer *installer);

/// The sources, in the file's order: [source], a source being {"id", "caption", "format", "usable" (not FTP)} and, when
/// "format" is "sword" (a repository of SWORD modules), "url" (its folder, holding mods.d.tar.gz); when it is "usfm" (USFM
/// Bibles), "catalogue" (CSV, as eBible.org's), "download" (with "{id}" for a Bible's id) and, if it has them,
/// "homepage" and "details" (a Bible's page, with "{id}").
int32_t eb_installer_sources(const eb_installer *installer, eb_buffer *out);

/// Adds a source of either format ("id" and "usable" may be left out): true, or false when there is one of that
/// caption. One without what its format needs is refused (EB_ERR_ARGUMENT).
int32_t eb_installer_add_source(const eb_installer *installer, const char *source, eb_buffer *out);

/// Removes the source of that caption and its list of modules: true, or false when there is none.
int32_t eb_installer_remove_source(const eb_installer *installer, const char *caption, eb_buffer *out);

/// Writes the configuration's sources in place of those kept. null.
int32_t eb_installer_reset_sources(const eb_installer *installer, eb_buffer *out);

/// Brings in new sources: the configuration's, and those its lists name (fetched now; one offered only by FTP is left
/// out), each added when it is not there yet (by id, caption or place); one the configuration has under the same id
/// takes its address. [caption] of those added. When a list cannot be had this fails with that list's error, the others'
/// sources being added all the same.
int32_t eb_installer_refresh_sources(const eb_installer *installer, const eb_progress *progress, eb_buffer *out);

/// Fetches a source's list of modules (mods.d.tar.gz) in place of the one kept; progress in bytes. null.
int32_t eb_installer_refresh(const eb_installer *installer, const char *caption, const eb_progress *progress,
		eb_buffer *out);

/// What a refreshed source offers, for a download screen: [{"kind", "languages": [{"code", "name", "ownName" (null),
/// "modules": [module]}]}]: Bibles, commentaries, dictionaries and devotionals, in that order (a kind it has none of left
/// out), the languages by their English names and the modules by name. Each module is against the copy installed in
/// `library`: "status" is "new", "updated", "older" or "same", and "locked" false when the copy has its key. Modules of no
/// kind, and SWORD's "Cults / Unorthodox / Questionable Material", are left out; one eBiblia does not read is there,
/// "refused". EB_ERR_NOT_FOUND before the source is refreshed.
int32_t eb_installer_offered(const eb_installer *installer, const char *caption, const eb_library *library,
		eb_buffer *out);

/// One module a refreshed source offers, of any kind: module, with "status" and "locked" as in eb_installer_offered.
int32_t eb_installer_offered_module(const eb_installer *installer, const char *caption, const char *name,
		const eb_library *library, eb_buffer *out);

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

/// The catalogue of a source of USFM Bibles (`source`, one of eb_installer_sources'): the copy kept from the last
/// download, or a fresh one when there is none or `refresh` is not zero. [{"code", "name" (in English), "ownName" (or
/// null), "bibles": [record]}]: the languages by their English names, each one's Bibles by title.
int32_t eb_installer_usfm_catalogue(const eb_installer *installer, const char *source, int32_t refresh,
		const eb_progress *progress, eb_buffer *out);

/// The size in bytes of a Bible's download, when the server says (the fetcher's `size`): a number or null.
int32_t eb_installer_usfm_size(const eb_installer *installer, const char *source, const char *id,
		eb_buffer *out);

/// Downloads a Bible a source offers (`record`, one of its catalogue's) and installs it into the library's USFM
/// folder in place of an earlier copy; refused (EB_ERR_UNSUPPORTED) when the download holds no book of the Bible.
/// Progress in bytes. bible.
int32_t eb_installer_install_usfm(const eb_installer *installer, const char *source, const char *record,
		const eb_library *library, const eb_progress *progress, eb_buffer *out);

/* ---- Bookmarks ------------------------------------------------------------------------------------------------------ */
/* A reader's bookmarks and the folders they are in, kept in one JSON file. Every change is written before it counts: one that
 * cannot be (EB_ERR_IO) leaves the bookmarks and the file as they were. No handle of the library is needed: a place is a
 * book's OSIS id, a chapter and verses, as the app gives them.
 *
 *   item:      {"id" (the app's: a UUID), "type" ("folder", "bookmark"), "name", "parent" (its folder's id; null at the top),
 *              "colour" (a folder's highlight colour, "#RRGGBB", or null), "reference" (a bookmark's: {"book", "chapter",
 *              "firstVerse", "lastVerse"}), "added", "accessed" (seconds since 1970)}
 *   outcome:   {"item": item, "refused": null}, or {"item": null, "refused": "duplicate" (another item in the folder has
 *              the name) or "invalid" (a folder's name holds ":::")}: nothing was changed
 *
 * The Marks folder, whose id is "marks", is always there, and cannot be removed. Bookmarks found at the top when the file is
 * opened go into it. */

typedef struct eb_bookmarks eb_bookmarks;

/// Opens the bookmarks in `file`, and makes the Marks folder when it is not there, named `marks_folder_name`: first, and
/// yellow. No file: they start with that folder. One that is not bookmarks is kept
/// beside its place (<name>-unreadable.json) and they start again. One that is there but cannot be read now is a failure
/// (EB_ERR_IO), and is left as it is. A newer version's file is neither read nor changed
/// (eb_bookmarks_read_only). Fills `bookmarks`; null.
int32_t eb_bookmarks_open(const char *file, const char *marks_folder_name, eb_bookmarks **bookmarks, eb_buffer *out);

/// Closes the bookmarks; the handle must not be used again.
void eb_bookmarks_close(eb_bookmarks *bookmarks);

/// Whether the file is a newer version's: there are no items, and a change fails (EB_ERR_UNSUPPORTED). true or false.
int32_t eb_bookmarks_read_only(const eb_bookmarks *bookmarks, eb_buffer *out);

/// Every item, in the file's order, in which a folder's children keep theirs: [item].
int32_t eb_bookmarks_items(const eb_bookmarks *bookmarks, eb_buffer *out);

/// One item, or null.
int32_t eb_bookmarks_item(const eb_bookmarks *bookmarks, const char *id, eb_buffer *out);

/// What a folder holds (or null: the top), in order: [item].
int32_t eb_bookmarks_children(const eb_bookmarks *bookmarks, const char *folder, eb_buffer *out);

/// The folders from the top down to `folder`, itself included: [item]. Empty for the top (null).
int32_t eb_bookmarks_path(const eb_bookmarks *bookmarks, const char *folder, eb_buffer *out);

/// The verses of a chapter that bookmarks mark: [{"verse", "colour" (its folder's, or null)}], each verse once, in the
/// colour of the first bookmark that marks it.
int32_t eb_bookmarks_marks(const eb_bookmarks *bookmarks, const char *book, int32_t chapter, eb_buffer *out);

/// Adds `item` (without dates: now) at the end of its folder: outcome. EB_ERR_NOT_FOUND when the folder is not there.
int32_t eb_bookmarks_add(const eb_bookmarks *bookmarks, const char *item, eb_buffer *out);

/// Changes an item: a bookmark's {"name", "parent"}, a folder's {"name", "colour"}: outcome. One that changes folder goes
/// to the end of it.
int32_t eb_bookmarks_edit(const eb_bookmarks *bookmarks, const char *id, const char *changes, eb_buffer *out);

/// A bookmark was opened: "accessed" is now. null.
int32_t eb_bookmarks_opened(const eb_bookmarks *bookmarks, const char *id, eb_buffer *out);

/// Removes an item, and with a folder all it holds: true, or false for the Marks folder, which stays.
int32_t eb_bookmarks_remove(const eb_bookmarks *bookmarks, const char *id, eb_buffer *out);

/// Moves a child of `folder` (or null: the top) from one place among its children to another; a place that is not there
/// changes nothing. null.
int32_t eb_bookmarks_move(const eb_bookmarks *bookmarks, const char *folder, int32_t from, int32_t to, eb_buffer *out);

/// Takes these items, [item], in place of all there are, for a screen that keeps the bookmarks itself. One whose folder
/// is not there goes to the top, and of two with one id the first stays. null.
int32_t eb_bookmarks_replace(const eb_bookmarks *bookmarks, const char *items, eb_buffer *out);

/* ---- History -------------------------------------------------------------------------------------------------------- */
/* The places a reader has read, most recent first, at most 100, kept in one JSON file. Every change is written before it
 * counts: one that cannot be (EB_ERR_IO) leaves the history and the file as they were. A place is as the bookmarks' are.
 *
 *   entry:     {"reference": {"book", "chapter", "firstVerse", "lastVerse"}, "module" (the work it was read in, or null),
 *              "date" (seconds since 1970, or null)} */

typedef struct eb_history eb_history;

/// Opens the history in `file`; none there, it is empty. One that is not a history is kept beside its place
/// (<name>-unreadable.json) and it starts again. One that is there but cannot be read now is a failure (EB_ERR_IO), and is
/// left as it is. A newer version's file is neither read nor changed (eb_history_read_only). Fills `history`; null.
int32_t eb_history_open(const char *file, eb_history **history, eb_buffer *out);

/// Closes the history; the handle must not be used again.
void eb_history_close(eb_history *history);

/// Whether the file is a newer version's: there are no entries, and a change fails (EB_ERR_UNSUPPORTED). true or false.
int32_t eb_history_read_only(const eb_history *history, eb_buffer *out);

/// The entries, most recent first: [entry].
int32_t eb_history_entries(const eb_history *history, eb_buffer *out);

/// The reader is at `reference` ({"book", "chapter", "firstVerse", "lastVerse" (or null)}) in `module` (or null), now: it
/// goes to the top. The same place in the same work moves up and is not repeated (an entry without a work is the place in
/// any); past 100, the oldest goes. null.
int32_t eb_history_add(const eb_history *history, const char *reference, const char *module, eb_buffer *out);

/// Removes the entry at `index` (0 the most recent); EB_ERR_ARGUMENT when there is none. null.
int32_t eb_history_remove(const eb_history *history, int32_t index, eb_buffer *out);

/// Removes every entry. null.
int32_t eb_history_clear(const eb_history *history, eb_buffer *out);


/* ---- Reading progress ----------------------------------------------------------------------------------------------- */
/* The days of a devotional or reading plan a reader has read, for each work (`module`, its name), kept in one JSON file.
 * A day is "yyyy-MM-dd", of the Gregorian calendar, with its year: each year is read afresh. Every change is written before
 * it counts: one that cannot be (EB_ERR_IO) leaves the days and the file as they were. */

typedef struct eb_reading_progress eb_reading_progress;

/// Opens the reading progress in `file`; none there, none are read. One that is not reading progress is kept beside its place
/// (<name>-unreadable.json) and they start again. One that is there but cannot be read now is a failure (EB_ERR_IO), and is
/// left as it is. A newer version's file is neither read nor changed (eb_reading_progress_read_only). Fills `reading_progress`; null.
int32_t eb_reading_progress_open(const char *file, eb_reading_progress **reading_progress, eb_buffer *out);

/// Closes the reading progress; the handle must not be used again.
void eb_reading_progress_close(eb_reading_progress *reading_progress);

/// Whether the file is a newer version's: no day is read, and a change fails (EB_ERR_UNSUPPORTED). true or false.
int32_t eb_reading_progress_read_only(const eb_reading_progress *reading_progress, eb_buffer *out);

/// Whether `day` of `module` is read: true or false. EB_ERR_ARGUMENT when `day` is not one.
int32_t eb_reading_progress_is_read(const eb_reading_progress *reading_progress, const char *module, const char *day, eb_buffer *out);

/// The days of `module` read, in order: ["yyyy-MM-dd"].
int32_t eb_reading_progress_days(const eb_reading_progress *reading_progress, const char *module, eb_buffer *out);

/// How many days of `module` are read: a number.
int32_t eb_reading_progress_count(const eb_reading_progress *reading_progress, const char *module, eb_buffer *out);

/// Marks `day` of `module` read (`read` not 0) or not: true when that changed it; a day already so is not written again.
int32_t eb_reading_progress_set(const eb_reading_progress *reading_progress, const char *module, const char *day, int32_t read, eb_buffer *out);

/// Forgets every day read of `module`, so that it can be read again from the start: true when there were any.
int32_t eb_reading_progress_clear(const eb_reading_progress *reading_progress, const char *module, eb_buffer *out);

#ifdef __cplusplus
}
#endif

#endif
