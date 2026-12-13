# SWORD modules: the format as read

What a SWORD module is on disk and how its text is read, as eBiblia's reader (`ebsword`) reads it. Written for eBiblia's
own reader, and for anyone reading SWORD modules without SWORD.

CrossWire's wiki describes some of this, is out of date in places, and points to SWORD's code as the specification. This
document is the specification for eBiblia instead. It is kept current: **a change to how ebsword reads a module changes
this document in the same commit**, and each rule here is checked by ebsword's tests or the corpus comparison (last
section).

Status: 2026-12-01. Checked against SWORD 1.9.0 (svn 4023, `~/swordbuild`): the reading on 65 modules, the library and
the confs on 2,172 modules, book names and references (§11); a verse's plain text on 1,551,894 verses (§10b, 2026-12-02).

**How each rule is marked**

- Unmarked: the format, or what SWORD gives, which any reader must do to read the modules correctly.
- **Quirk:** what SWORD does at an edge, which ebsword matches today (so its output is SWORD's byte for byte), and which a
  reader of our own could reasonably do differently. Each says what the sensible alternative would be.
- **App:** what PocketSword (through SwordKit) does on top of SWORD, not SWORD itself.

Numbers in files are little-endian. "Entry" means one keyed text: a verse (or heading or introduction) of a Bible or
commentary, or a dictionary entry.

## 1. A library

A library is a folder holding `mods.d/` (the confs) and the modules' files, usually under `modules/`. Each conf names
where its module's files are (`DataPath`), relative to the library folder.

**Which confs.** Every file directly in `mods.d` whose name ends in `.conf` (case-sensitive: `x.CONF` is not one;
hidden files such as `.x.conf` are), not files in folders below it. Each section of a conf (§2.1) whose `ModDrv` names a
driver SWORD has is a module: `zText`, `zText4`, `zCom`, `zCom4`, `RawText`, `RawText4`, `RawCom`, `RawCom4`,
`HREFCom`, `RawFiles`, `RawLD`, `RawLD4`, `zLD`, `RawGenBook`, in any case. A section with no driver or another one is
not a module. A conf file may hold several modules (CrossWire's `eusebian.conf` holds two).

**The same name twice.** Within one file, a section of a name already seen is ignored. In two files (read in file-name
order), the later file's section replaces the earlier one's entries key by key, and the earlier one's other keys stay.
**Quirk:** an old conf left beside its replacement (CrossWire's `bulcarigrad.conf` and `bulcarigradnt.conf` both name
BulCarigradNT); a library of our own would take one file.

**Not listed.** A module with `Category=Utility` is kept apart: SWORD does not list it, but finds it by name.
**Observed (SWORD 1.9):** the flat API's list (`getModInfoList`, what SwordKit listed) leaves out one module for each
module locked with no key (`CipherKey=` empty), and with no other module reads past its end and crashes; eBiblia lists
them all.

`DataPath` is taken as given after dropping leading `/` and `\` characters and then a leading `./`. A path containing `..`
is refused. For a Bible or commentary (and RawFiles, HREFCom) it names a folder; for a dictionary or general book, the
files' common path without extension (`./modules/lexdict/rawld4/strongsrealgreek/strongsrealgreek` for
`strongsrealgreek.idx`, `.dat` …), whose folder is the module's folder.

A module whose data folder holds `v11n.xml` brings its own versification, which SWORD registers under the module's name
in place of the conf's. Not described here; ebsword refuses such modules.

### 1.1 Installing and removing

**SWORD, observed:** installing from a folder laid out as a library copies each module's folder whole (for a dictionary
the folder of its common path, with whatever else is in it) and writes its conf under the source's file name, adding
`InstallSourceCaption=local` and `InstallSourceID=local`; it does not remove an older copy, whose files stay and whose
conf, under another name, stays too. Removing deletes every conf naming the module and the module's folder.

**eBiblia (`ebmodules`):** a module it does not read (§8) is refused, with the reason. A module of the same name is
removed first; a key the user entered for it is carried to the new conf when the new one's `CipherKey` is empty. The
folder is copied, then the conf written as it came (its section alone, when the source file holds several), so the
module is listed only once its files are in. Removing deletes the module's conf (only its section, when the file holds
others) and its folder, unless another installed module's files are in it: then only the module's own files (a
dictionary's files of its common path).

## 2. The conf

### 2.1 Lines

Read as bytes, as SWORD 1.9 reads them (observed on 2,107 published confs and on confs written to test each rule,
`crates/ebmodules/tests/fixtures`):

- A UTF-8 byte order mark at the start is skipped. A line ends at a line feed; a carriage return before it belongs to the
  line and is removed with its trailing white space (a lone carriage return does not end a line). A line ends at a zero
  byte.
- A line ending in `\` (after its trailing spaces, tabs and carriage returns are removed) goes on with the next line:
  the backslash is dropped and the next line appended, its leading white space kept, its trailing removed; as often as
  lines end so. The joined text is one line. A continued line is never a comment or a section.
- A line whose first non-blank character is `#` is a comment; a blank line is nothing.
- A line whose first non-blank character is `[` starts a section, named by what follows up to `]` (or the end of the line;
  spaces inside kept). Lines before the first section belong to none.
- Any other line is an entry: the key is the text before the first `=` without its leading white space, the value the
  rest with white space removed at both ends. A line without `=` is a key with an empty value; an empty key is dropped. A
  key may repeat (`GlobalOptionFilter`, `Feature`); an entry repeating an earlier one's key and value is dropped. Keys are
  case-sensitive. **Quirk:** a key keeps its trailing white space, so `Description = x` is not a description.
- **Quirk:** SWORD reads a line in pieces of 254 bytes, dropping a new line's leading white space within its first piece.
  When the last piece, less its trailing white space, is empty or only a backslash, it misreads the backslash: the line
  does not go on, and the backslash stays at the end of the text. So a line of 254 or 255 bytes (508, 509 …, the carriage
  return counted) ending in a backslash, a continuation line that is only `\`, and a new line that is only white space
  and `\`. The next line then starts an entry of its own (in published confs, a sentence of About text read as a key with
  no value). For a value so ended SWORD gives the value without the backslash (§2.3); a key keeps it. Seen in CrossWire's
  HinERV and eBible.org's mri2012eb, benobcv2019eb and hne2024eb. A reader of our own would go on.

Names, keys and values are bytes. As text they are UTF-8 when valid, otherwise Windows-1252 (an older conf is Latin-1;
§5.2), each on its own. A `CipherKey` is used as its bytes.

### 2.2 The keys the reader uses

| Key | Values | Missing means |
|---|---|---|
| `ModDrv` | `zText`, `zCom`, `RawText`, `RawCom` (Bibles, commentaries); `RawLD`, `RawLD4`, `zLD` (dictionaries); others not read (§8). Case-insensitive | not read |
| `DataPath` | §1 | not read |
| `CompressType` | `ZIP`, `BZIP2`, `XZ`, `LZSS` (§6). Case-insensitive | LZSS |
| `BlockType` | `BOOK`, `CHAPTER`, `VERSE` (§3.2). Case-insensitive (3 published modules write `Book`) | CHAPTER |
| `Encoding` | `UTF-8`, `Latin-1`; SWORD also knows `UTF-16` and `SCSU`, which no published module uses | Latin-1 |
| `Versification` | one of the 18 systems (§3.1) | KJV |
| `CipherKey` | the key (§7); present and empty: locked, no key entered | not enciphered |
| `CaseSensitiveKeys` | `true` (§4.3) | false |
| `StrongsPadding` | `false` turns padding off (§4.3) | true |

### 2.3 SWORD's cache of the confs

**Observed (SWORD 1.9):** opening a library, SWORD writes what it read of every conf into `mods.d/modules-conf.cache`
(each conf's name, size and time noted), then reads that file in their place, now and at later opens while the confs are
unchanged. The cache holds each section's keys in sorted order with the confs' comments and blank lines. A value read
with a misread backslash (§2.1) is written with it, and so runs into the line written after it: a blank line in every
published conf seen, which leaves the value without its backslash, but the next key's line in a contrived one ("a" then
"B=b" read back as "a B=b"). Where the cached line is again 254 or 255 bytes the backslash is misread again and stays.
eBiblia reads the confs themselves and does not write a cache; it gives such a value without its backslash. The
repositories' conf archives (`mods.d.tar.gz`) carry such caches, which SWORD uses when their sizes and times match.

### 2.4 The keys the module list uses

A module's facts, as SwordKit gave them to the app (`ebmodules`'s `Module`):

| Fact | From |
|---|---|
| Type | the driver alone: zText, zText4, RawText, RawText4 "Biblical Texts"; zCom, zCom4, RawCom, RawCom4, HREFCom, RawFiles "Commentaries"; RawLD, RawLD4, zLD "Lexicons / Dictionaries"; RawGenBook "Generic Books". Keyed by verse: Bibles and commentaries |
| Description | `Description`, "" when missing; a list shows the name instead of an empty one. **Quirk:** with `Description` repeated, SWORD gives one of the values |
| Category, language, version, source type | `Category`, `Lang`, `Version`, `SourceType` |
| Versification | `Versification`, KJV when missing or empty |
| Right to left | `Direction=RtoL` |
| Unicode | `Encoding` is UTF-8 or SCSU, in any case |
| OSIS quotation marks as ticks | `OSISqToTick` is not `false` |
| Locked | `CipherKey` present and empty; enciphered: `CipherKey` present |
| Declares a feature | a `Feature` entry naming it, or a `GlobalOptionFilter` naming it after one of `GBF`, `ThML`, `UTF8`, `OSIS` or nothing (`OSISStrongs` declares `Strongs`) |

**App:** the lists. Bibles and commentaries by type; dictionaries are dictionary-typed modules whose category is none of
Glossaries, Daily Devotional, Essays, "Cults / Unorthodox / Questionable Material"; devotionals are those whose category
is Daily Devotional. The About page shows, in order: name, description, "locked" when locked, `LCSH`, type, language,
version (and the version a source offers), `SwordVersionDate`, `DistributionLicense`, `DistributionNotes`, `Copyright`
(or `ShortCopyright`), `CopyrightHolder`, `CopyrightDate`, `CopyrightNotes`, the four `CopyrightContact…` entries
together, `TextSource`, the features declared, and `About`. `About`, `Copyright…`, `DistributionNotes` and `TextSource`
are written in a little RTF: `\par` and `\line` end a line, `\tab` is a tab, `\uN?` a character (two for a character
beyond the BMP), `\'xx` a Windows-1252 byte, `\\`, `\{`, `\}` those characters; other control words and braces are
dropped (`ebmodules`'s `rtf.rs`).

## 3. Bibles and commentaries

`zText` and `zCom` are compressed, `RawText` and `RawCom` are not; a Bible and a commentary of the same kind have the same
files. Each testament has its own files, named `ot…` and `nt…`. A module may lack one testament's files (WH2006 has only
the New Testament): every entry of that testament is then empty.

### 3.1 The versification and the index

Every testament's index has one record per entry, in this order:

1. Entry 0: the module heading (read from the Old Testament's index; the New Testament's entry 0 is not used).
2. Entry 1: the testament heading.
3. Then each book of the testament in turn: the book's introduction, then for each chapter its introduction ("verse 0")
   followed by its verses 1 to n.

So the index position of a verse follows from the versification alone: the testament's book list and each book's verse
count per chapter. For the KJV system the Old Testament has 24,115 entries and the New 8,246.

A versification system is an ordered list of books per testament, each with its OSIS id (`Gen`, `Ps`, `1Cor` …) and the
verse count of each chapter. SWORD has 18 systems: KJV, KJVA, NRSV, NRSVA, Leningrad, MT, Synodal, SynodalProt, Vulg,
German, Luther, Catholic, Catholic2, LXX, Orthodox, Calvin, DarbyFr, Segond. A system with no books in a testament (MT and
Leningrad have no New Testament) has no entries there. The tables are SWORD's (facts that define the format),
generated from its headers into `ebversification`'s `canon.rs`.

Edges:

- An index shorter than the system (FreLXXTheo's ends 90 entries short): the missing entries are empty.
- An index longer than the system (DTN's): the extra entries are not reached by any reference.
- **Quirk:** a `Versification` name SWORD does not have (`SynodalP`, `AraSVD_sb`, 11 published modules): SWORD reads the
  module as KJV. ebsword does so only when both index sizes are exactly KJV's, and refuses the module otherwise.

### 3.2 Compressed: zText, zCom

Three files per testament, their names set by `BlockType` (how much text each compressed block holds):

| `BlockType` | Files (Old Testament) |
|---|---|
| `BOOK` | `ot.bzs`, `ot.bzv`, `ot.bzz` |
| `CHAPTER`, missing or anything else | `ot.czs`, `ot.czv`, `ot.czz` |
| `VERSE` | `ot.vzs`, `ot.vzv`, `ot.vzz` |

| File | Content |
|---|---|
| `.?zs` | the blocks: per block, 12 bytes: offset in `.?zz` (u32), stored size (u32), size once decompressed (u32) |
| `.?zv` | the index: per entry, 10 bytes: block number (u32), start in the decompressed block (u32), length (u16) |
| `.?zz` | the blocks as stored, one after another: compressed (§6), and enciphered when locked (§7) |

An entry's text is bytes `start .. start + length` of its block once read. A length of 0 is an entry with no text.
Nearly every published module (2,022 of 2,024 OSIS Bibles) uses `BOOK` blocks, so reading a book decompresses one block.

### 3.3 Uncompressed: RawText, RawCom

| File | Content |
|---|---|
| `ot.vss` | the index: per entry, 6 bytes: start in `ot` (u32), length (u16) |
| `ot` | the text |

Edges:

- Bytes past the end of the text file read as zero bytes (which end the entry, §5). MAK's last entry runs past it.
- **Quirk:** for an entry past the end of a short index (FarFLB, MAK and Spurious: Malachi 4:6), SWORD returns whatever was
  in memory. ebsword gives an empty entry; that is the only behaviour it does not copy.

### 3.4 Links

A commentary's note on a range of verses (Genesis 1:1–2) is stored once: the later verses' index records are identical
to the first's (same block, start and length, length not 0). Such an entry is a link: it has the same text. SWORD's
`mod2imp` lists links and empty entries of a commentary only by leaving them out. ebsword gives a linked entry the shared
text and marks it linked, so the app can show the note once.

### 3.5 Reading an entry

Take the bytes the index names, decipher them if the module is locked and uncompressed (§7), prepare them (§5), decode
them (§5.2).

## 4. Dictionaries, lexicons and devotionals

### 4.1 Files

| Driver | `.idx`: per entry | `.dat`: each entry |
|---|---|---|
| `RawLD` | 6 bytes: start in `.dat` (u32), size (u16) | the key, a line feed, the text |
| `RawLD4` | 8 bytes: start (u32), size (u32) | the key, a line feed, the text |
| `zLD` | 8 bytes: start (u32), size (u32) | the key, a line feed, then block number (u32) and entry number (u32) |

The index is in key order (§4.3). An entry's key runs to the first `\`, line feed, carriage return or zero byte (keys are
usually followed by a carriage return and line feed). Its text starts after the first line feed.

zLD keeps the text in compressed blocks:

| File | Content |
|---|---|
| `.zdx` | per block, 8 bytes: offset in `.zdt` (u32), stored size (u32) |
| `.zdt` | the blocks as stored: compressed (§6), and enciphered when locked (§7) |

A block once read starts with its entry count (u32), then per entry its offset from the block's start (u32) and size
(u32). An entry's text runs from its offset to its first zero byte. An entry number past the count, an offset of 0, or an
offset past the block gives no text.

### 4.2 Links

An entry whose text (in `.dat`) starts with `@LINK` is a link: the rest of its first line after `@LINK ` is the key of the
entry whose text it shares, found as any key is found (§4.3). Links are followed before deciphering (§7). In a zLD the
link is in `.dat` in place of the block numbers. **Observed:** SWORD's `imp2ld -z` writes a link into the compressed text
instead, so SWORD shows such an entry as the text "@LINK G0007"; ebsword does the same.

**Quirk:** SWORD follows links with no limit, so a loop would hang it. ebsword follows at most 16, then gives no text.

### 4.3 Keys: comparing, padding, finding

**Comparing.** Keys are compared byte by byte after upper-casing both, unless `CaseSensitiveKeys=true`. The upper-casing is
SWORD's without ICU (SwordKit's build): each character read from UTF-8 (a malformed sequence becomes U+FFFD; a zero byte
ends the key), mapped through a table of 666 one-to-one upper-case mappings, and written back as UTF-8 (a code point above
U+10FFFF becomes U+FFFD). Characters with no one-to-one mapping stay as they are ("ß" stays "ß"). **Quirk:** the table is
SWORD's; Unicode's simple upper-case mappings would be the natural source for a reader of our own, and the differences
would show in the corpus comparison.

**Padding (Strong's numbers).** Unless `StrongsPadding=false`, a key asked for is padded before it is looked up:

- Only a key of fewer than 9 bytes, made of an optional `G` or `H` (either case), one or more digits, and then nothing,
  or one or two more bytes.
- It becomes the prefix as given, then the number's value zero-padded to 4 digits after a prefix or 5 without ("3056" →
  "03056", "G26" → "G0026", "h430" → "h0430", "0003056" → "03056"); a longer number keeps all its digits ("123456").
- When a letter follows the digits, directly or after `!`, it is kept upper-cased, with its `!` ("123b" → "00123B",
  "123!b" → "00123!B"). Anything else after the digits is dropped ("1.5" → "00001"); a key with more than two bytes after
  the digits is left alone ("12.30", a devotional's date).

**Finding.** A key is found by binary search of the index, comparing as above.

- An exact match gives that entry.
- **Quirk:** with duplicate keys (StrongsRealHebrew's "02200", MCheyne's "03.00"), which one is found depends on the search
  before: SWORD's search probes first where the last search ended. ebsword keeps that state and matches SWORD. A reader of
  our own would choose one rule (the first of them) and accept the difference on those keys.
- **Quirk:** a key that is not there lands on a neighbouring entry, usually the one before where it would sort; SWORD then
  names that entry's key. A reader of our own would say "not found" (which is what the app does with it anyway, below).
- **Quirk:** the key SWORD names for an entry is cut to the entry's index size (RawLD, RawLD4) or that size less one (zLD),
  which only shows on a damaged or empty entry: Daily's first entry, of size 0, is named "".

**Walking.** The entries in order: from the first, each step moves to the next entry whose index record differs from the
current one and is not empty, so duplicates of a record are skipped. This is the module's list of keys.

**App: the app's lookup.** SwordKit (and so the app) looks a key up by trying the key as given, then for a number its forms
without leading zeros and zero-padded to 4 and 5 digits; each is found as above, and the first whose found key equals the
key asked for (trimmed, ASCII lower-cased, a number without leading zeros) is the answer. Otherwise there is no entry.

### 4.4 Reading an entry

RawLD, RawLD4: the record's bytes, stopped at the first zero byte; the text after the key's line; links followed;
deciphered if locked (§7); prepared (§5) and decoded (§5.2). zLD: the block entry the `.dat` record names, links followed
first; prepared and decoded.

## 5. Preparing and decoding text

### 5.1 Preparing

SWORD prepares every entry's text the same way, whatever the driver:

1. The text ends at its first zero byte.
2. Line feeds and carriage returns before the first other byte are dropped.
3. After that, a carriage return becomes a line feed. A lone line feed becomes a space before the next text (no space is
   added when the next byte is already a space); a second and further line feed in a row are each kept as a line feed. So
   a Windows line end is one line feed.
4. Spaces and line feeds at the end are removed (not tabs), but never the first byte.

### 5.2 Decoding

**App:** the text is given to the app as UTF-8: as it is when the conf says `UTF-8` and the entry is valid UTF-8; otherwise
decoded as Windows-1252 (Latin-1, except that 0x80–0x9F are curly quotes, dashes and the like, and the five bytes it leaves
undefined stand for themselves). A dictionary's keys are always decoded this way as if UTF-8 was declared.

## 6. Compression

| `CompressType` | Each block is |
|---|---|
| `ZIP` | a zlib stream (RFC 1950) |
| `BZIP2` | a bzip2 stream (`BZh…`) |
| `XZ` | an xz stream (LZMA2), followed by zero bytes: SWORD stores 1,024 of them (the xz format's stream padding), which a decoder may need dropped first |
| `LZSS` | SWORD's own LZSS variant: not described here; not read (16 published modules, 13 of them liturgical calendars) |

Published modules use ZIP (2,170), none (232) and LZSS (16); none use BZIP2 or XZ (survey of CrossWire's repositories,
2026-11-30), which are read for completeness.

## 7. Locked modules

A module with `CipherKey` is enciphered with Sapphire II, a stream cipher by Michael Paul Johnson (1995, public domain),
keyed with the bytes of the key as the conf gives it (at most 255). A module offered locked has `CipherKey=` with no value
until the user enters the key they were given; the app keeps the key in the conf. Every unit below is deciphered from the
cipher freshly keyed. The index files are never enciphered, nor a dictionary's keys.

| Kind | What is enciphered | How SWORD deciphers it |
|---|---|---|
| zText, zCom, zLD | each block, as stored | the whole block, before decompressing |
| RawText, RawCom | each entry | the entry's bytes plus one zero byte after them, unless that makes 2 bytes or fewer (a 1-byte entry is left as it is); only then is the text stopped at its first zero byte, so the deciphered zero byte follows the text |
| RawLD, RawLD4 | each entry's text, after the key's line | the text stopped at its first zero byte first, then deciphered unless 2 bytes or fewer |

**Quirk:** the raw rules (the added zero byte, which leaves one stray byte after every entry, and the 2-byte limit) are
SWORD's accidents. No published module is a locked raw one, and SWORD's importers never encipher an uncompressed module
(`imp2vs -c` leaves the text as it is, and SWORD then deciphers plain text into nonsense). A reader of our own would
decipher exactly the entry's bytes, or refuse locked raw modules.

A wrong key cannot be told from the right one except by its result: a compressed block does not decompress (ebsword's
`WrongKey`), an uncompressed entry reads as nonsense. Deciphered text is kept in memory only, never written out.

**Sapphire II.** The state is a permutation of 256 cards and five bytes (rotor, ratchet, avalanche, last plain, last
cipher). Keying: the cards start in order; for i from 255 down to 1, card i is swapped with card j, where j is drawn by
repeatedly taking `rsum = cards[rsum] + key[pos]` (pos advancing through the key; on wrapping to the start, `rsum` also
gains the key's length), masking `rsum` to the smallest all-ones mask covering i, and taking the result once it is at
most i (after 11 tries, the value modulo i). Then rotor = card 1, ratchet = card 3, avalanche = card 5, last plain =
card 7, last cipher = card[rsum]. Each byte: ratchet += card[rotor], rotor += 1; the cards at last cipher, ratchet, last
plain and rotor rotate (each takes the next one's card, the last takes the first's); avalanche += card[the first's old
card]; the keystream byte is `card[card[ratchet] + card[rotor]] ^ card[card[card[last plain] + card[last cipher] +
card[avalanche]]]` (all arithmetic modulo 256); then last plain and last cipher are set to the byte's plain and enciphered
values. `crates/ebsword/src/cipher.rs` is this, with a round-trip test, and the fixtures check it against SWORD.

## 8. Not read

Known to exist, not described here, refused by ebsword:

- zText4, zCom4, RawText4, RawCom4: the drivers above with wider index records (2 published Bibles).
- RawGenBook (general books, 108 published modules: a tree of sections); RawFiles (15).
- LZSS compression (§6); modules with their own `v11n.xml` (§1); the UTF-16 and SCSU encodings.

## 9. Book names and references

Not part of the files, but of reading SWORD modules as their links and their readers name verses. `ebversification`
(tables from SWORD's data; behaviour observed through SWORD's API).

**Names.** SWORD's English names are the versification tables' (§3.1): "Genesis", "I Samuel", "Revelation of John". A
locale (`locales.d`, one file per language; SWORD offers those written in UTF-8) gives `[Text]`, the English names (and a
few words) in its language; `[Pref Abbrevs]`, a book's preferred abbreviation by OSIS id; `[Book Abbrevs]`, the
abbreviations a reader may type, in capitals, with the OSIS id each names. A book's name in a locale is its `[Text]`
entry, or the English name. Its abbreviation is its `[Pref Abbrevs]` entry, or else the table's English abbreviation
looked up in `[Text]` as a name is (so a locale that names Ruth "Rut" abbreviates it "Rut"). Where a locale gives a key
twice, the last counts. English has no file. **App:** SwordKit chose the locale for the reader's preferred languages: the
first SWORD has, by its whole name or the part before an underscore.

**Finding a book.** What is typed, trimmed of white space and a final dot, in capitals, is looked up as the beginning of
an abbreviation: the locale's `[Book Abbrevs]` and SWORD's English ones (509) together, in order of their bytes, an entry
of the locale's replacing the English one of the same key. The first that begins so and names a book the system has is the
book ("1 KG" finds "1 KGDMS", 1 Samuel, before "1 KGS"); if the system has none of the books they name, the reference
names nothing. The books' names are found only as entries of these lists.

**Quirk:** SWORD finds an entry that is not all in capitals only when it is typed exactly so: "MEZMURLAR" names nothing in
its Turkish, where "Mezmurlar" is Psalms. eBiblia finds it however it is typed.

**Quirk:** some of the names SWORD writes it does not read back: 161 of the 4,560 (57 locales, the KJVA's 80 books) with
"1:1" after them, where a name has a hyphen ("Hakim-hakim", Judges in Indonesian), a bracket, or a number at its end
("Petri I", 1 Peter in Latin), or the locale's list lacks it. eBiblia reads a book's full name, in the locale or in
English, as that book, unless a longer run of words begins an abbreviation. A name that ends in a number ("Petri I", shown
as "Petri 1") is read so where a space or nothing follows it ("Petri 1 2:3").

**Quirk:** a single letter after a number or a word is read by rules of SWORD's own ("1 S 1:1" is its Sirach 51:30 in the
KJVA). eBiblia looks it up like anything else: 1 Samuel.

**App:** eBiblia shows a name with its Roman numeral as a digit where the numeral is a word of its own ("III John" is "3
John", "IV Maccabees" "4 Maccabees", "Petri I" "Petri 1"), and "Revelation of John" as "Revelation" (`display_name`). It
reads a name in either form.

**Reading a reference.** As SWORD's `parseVerseList` with ranges expanded (as SwordKit called it, with "Gen 1:1" as the
place to start from):

- After a book, a number is a chapter, and `:` or `.` then a number a verse; a book alone is the whole book, a chapter
  alone the whole chapter, "Gen 1:" the chapter. OSIS references read the same way ("Gen.1.1").
- References follow one another after `;`, `,` or a space, each starting where the last left off: a bare number is a
  verse of the last chapter when the last reference named a verse, otherwise a chapter ("Matt 5:3,5,7"; "Psalms 7, 27,
  31"; "Rom 5, 8:1-4").
- A range (`-`) ends at a number read the same way, at chapter:verse, or at another book's chapter and verse ("Gen
  50:26-Exod 1:3"). An end before the start is the start alone. `ff` straight after a verse runs to the end of its
  chapter, `f` one verse on.
- A letter straight after a verse is a part of it, read as the verse ("Acts 5:21b-24"). A `:` or `.` with no number after it
  is punctuation ("Isa 53:5-6."). **Quirk:** SWORD reads a full stop and a space as a chapter's mark even after a verse, or
  before a book ("Isa 53:5-6. 8", "Isa 53. 1 Cor 2"). eBiblia takes it for the end of a sentence.
- **Quirk:** numbers before any book are read from Genesis 1:1 ("3:16" is Genesis 3:16) when SWORD is given no place to
  start from. eBiblia reads them in the book the reference is written in, when it is told (a commentary's "24:2-4; Jud 6:17",
  as TSK writes them), and otherwise as nothing.
- **Quirk:** a chapter or verse past the end runs on into the next chapters and books ("Gen 1:32" is Genesis 2:1, "Ps
  151" in the KJV Proverbs 1, "John 21:25-26" ends in Acts 1:1), and the next number reads from where it landed; verse 0
  steps back to the verse before, chapter 0 to the chapter before; past the end of the system, its last verse. eBiblia
  reads nothing past the end, holds a range to its chapter or book, and reads verse 0 as the chapter's heading (entry 0,
  a psalm's title: BSB links to them as `Ps.120.0`).
- **Quirk:** in a book of one chapter a lone number is a chapter, so "Jude 3" runs on to Revelation 2. eBiblia reads a
  number above 1 there as a verse ("Jude 1" stays the chapter), and 1 too where a range or a list goes on from it ("Jude
  1-4", "Jude 1, 3").
- **Quirk:** an OSIS grain (`Rom.6.23!a`) makes the verse its chapter, and on a range's end the chapter's end. eBiblia
  reads the verse.
- **Quirk:** numbers either side of a space are joined ("1 1:1" is Genesis 11:1; in "Joh 2:24,25 21:17" verse 2521 runs on
  into Revelation), and a number followed by a space and a word is tried as a book ("21 Col"), so lists separated by
  spaces lose most of their references. eBiblia reads them as lists. (The apps split such lists before reading them.)
- **Quirk:** the words before a reference's numbers are its book's name whole, so a word there that names no book
  ("see John 3:16", "cf. John 3:16", "Gospel of Matthew 2:1", "John see 3:16") loses the reference, and what follows
  reads on from the reference before it ("Gen 1:1; see Matt 2:1-3" is Genesis 1:1-3). eBiblia passes over such a word,
  and in its reading as SWORD's too (`verses_as_sword`): none of the corpus modules' 42,062 references has one.

**In a USFM Bible** (eBible.org's; not SWORD's) references are in the Bible's own language: `\xt` in a note, `\r` and `\sr`
under a heading, and `\ref words|TARGET\ref*`, whose target has the book's code ("JHN 1:1-5"). eBiblia reads them the same
way in the Bible's own books and verses, finding a book first by the Bible's names for it (`\toc3`, `\toc2`, `\toc1`, its
code), whole, or by a beginning only one book has. A `\ref` in a note has no place in the text to link from: its target is
one of the note's references, as a `\xt` is (BSB 1 Corinthians 5:13, `\ref 17:7|DEU 17:7\ref*`). The BSB has had targets
that lost their book (`\ref Song of Solomon 1:1–17|1:1-17\ref*`); the link is then to the reference in its words.

A book's USFM code in capitals ("JUD 1:3", "JUD.1.3") is that book and no other: in a Bible without Jude it names nothing,
though "Jud" begins Judges. The one exception is a Bible that writes its own name for another book so. In a SWORD module this
holds for the books outside the 66 only ("PSS 1:1", the Psalms of Solomon), as the 66's codes are abbreviations there; none of
the corpus modules' references has one. "PS2 1:1" is Psalm 151, "PS2:1" Psalm 2.

## 10. Repositories and installing

Not part of a module's files, but of getting them: CrossWire's repositories and SWORD's install manager (`InstallMgr`), as
SwordKit 0.2.0 drove it with the host doing the HTTP (`swx_set_http_fetch`). Observed from outside on 2026-12-02 against
the live repositories and an offline mirror (`tools/swordkit_install_probe.cpp`), for `ebfetch`.

**A repository** is a folder on a web server (the *source*: a host and a directory, `/ftpmirror/pub/sword/raw/`):

- `mods.d.tar.gz`: a gzipped tar of `mods.d/` and every module's conf in it (CrossWire's: 431 files, 2026-12-02).
- `packages/<Module>.zip` (the module's name as its conf section gives it, `packages/FreDidache.zip`): a zip laid out as a
  library, `mods.d/<conf>` and the module's data folder under `modules/`.
- `modules/...`: each module's files where its `DataPath` puts them, served with a directory listing (Apache's index:
  a table, a row per file with `<a href="name">` and its size, `15K`).

**The master list**, `https://crosswire.org/ftpmirror/pub/sword/masterRepoList.conf`: a conf whose `[Repos]` section has an
entry per repository and protocol, `<uid>=<type>=<caption>|<host>|<directory>` (`20220529224400=HTTPSPackagePreference=
CrossWire|crosswire.org|/ftpmirror/pub/sword/raw`); the types are `FTPSource`, `HTTPSource`, `HTTPSSource` and the
package forms `HTTPPackagePreference`, `HTTPSPackagePreference`; `#` marks a line out. On 2026-12-02 it names 11
repositories: nine over HTTPS (on crosswire.org but Xiphos, over HTTP, and eBible.org), and IBT and STEP Bible by FTP only.

**The sources file**, `InstallMgr.conf` in the install manager's folder: `[General]` (`PassiveFTP`, and after a sync
`CAInfo`, `TimeoutMillis`, `UnverifiedPeerAllowed`), and `[Sources]`, an entry per source,
`<type>=<caption>|<host>|<directory>|||<uid>` with the types above; a package entry pairs with the source of the same
caption. SwordKit wrote five sources when the file was missing (CrossWire, eBible.org, CrossWire Beta, the Deutsche
Bibelgesellschaft over HTTPS with package entries under `<uid>-pkg`, and IBT without), and the apps add a source as
`HTTPS` with uid `<host>-<caption>`.

**Syncing with the master list** (`syncConfig`, the apps' "Refresh source list") fetches it and adds its entries to
`[Sources]` beside those already there, each under its own uid, and the `[General]` keys above. **Quirk:** the master
list's HTTPS forms are package entries only, so its repositories become FTP sources (which SwordKit cannot fetch, and the
apps show as unusable) with an orphan HTTPS package entry; only the five sources written at first are usable over HTTPS.

eBiblia keeps its sources in a form of its own (`sources.json`: `API.md`, "The sources' configuration"). It reads an
`InstallMgr.conf` once, when an app that kept one is updated, and the master list when the reader refreshes the sources:
each repository once, over HTTPS where it is offered, else HTTP, one offered only by FTP left out.

**Refreshing a source** (`refreshRemoteSource`) fetches `<directory>mods.d.tar.gz` and unpacks it into the folder
`<uid>/mods.d` beside `InstallMgr.conf` (and into `<uid>-pkg/` for its package entry). **The modules a source offers**
(`getRemoteModInfoList`) are those confs read as a library (§1, §2), each compared with the installed module of the same
name: `*` not installed, `+` the source's is newer, `-` older, a space the same; with each, its version (`Version`, empty
when none), its category (`Category`, or the type when none), its language (`Lang`, `en` when none) and description. Versions (`Version`, `1.0` when there is
none) compare as numbers between dots, each read as its leading integer after any white space (`1a` is 1, `abc` 0, `01`
1, `1-2` 1, `1,1` 1); where one has more numbers and the rest are equal, it is the newer, even by zeros (`1.1.0` is newer
than `1.1`).

**Installing** (`remoteInstallModule`): **Quirk:** SWORD 1.9 first asks for `<directory>packages/<Module>.zip` from every
HTTP and HTTPS source, with or without a package entry (with one, a missing package is asked for twice in a row); it
unpacks it into the library. When that fails, it lists the
module's data folder (`DataPath`, or its folder for a dictionary or general book) and fetches each file listed in it,
reporting progress against the sizes in the listing. Either way the module's conf is the refreshed `mods.d`'s, written
with a blank line before it and two entries after it, `InstallSourceCaption=<caption>` and `InstallSourceID=<uid>`, and a
blank line (seen on `FreDidache`, from a package, and `en_eu`, file by file). It does not remove an older copy
(`ebmodules` does). Removing is `uninstallModule` (§1).

**Errors** are SWORD's codes, which SwordKit passed on: `-1` cancelled, `-2` timed out, `-3` access denied, `-5` an HTTP
error status, `-9` no transport (an FTP source), `-10` anything else.

## 10a. Not yet described

- Full-text search is not part of the format: SWORD builds its own index (CLucene) on the device, and eBiblia will build
  its own (`ebsearch`). Dictionary lookup by key (§4.3) is part of the format and is read today.

## 10b. A verse's plain text

Not the format either, but what a search reads: SWORD's stripped text of a verse (`SWModule::stripText`, which SwordKit
gave the apps' search result rows as `swx_read_stripped`), against the reader's own text of it. eBiblia takes a verse's
plain text from the reader's parse (ScriptureViewer's parsers, ported in `ebtext`): the chapter
parsed as the reader parses it, presented with the words alone (no headings, notes or markers). Observed on 2026-12-02 on
48 Bibles and commentaries, 1,551,894 verses (`crates/ebtext/tools/parity_stripped.sh`, SwordKit 0.2.0's C layer over
SWORD 1.9 with the manager's options as `org_crosswire_sword_SWMgr_newWithPath` leaves them; " [] " taken out and line
ends made spaces, as the apps' search did; runs of white space made one space on both sides): 1,420,151 the same. Where
they differ, SWORD's filtering has a gap the reader does not have (marked **Quirk**), or the two choose differently:

- **Quirk:** an `&` that starts no entity SWORD knows swallows the text up to the next `;` (Wesley's "Ge 9:8, &c. they
  were …" loses everything from "&c." on, in 501 verses; MAK's "Koehler & Amelang (VOB) …"). The reader keeps the `&` and
  what follows (ThML's `&c;` is "&c.").
- **Quirk:** `&lt;` and `&gt;` in the text lose their brackets ("&lt;FO&gt;" is "FO" in FinPR's Matt 6:13; GerBoLut's
  "da(2&gt; er", 20 verses). The reader keeps them.
- **Quirk:** GBF's reference marks stay as written ("#Mt 1:1|", TFG's 4,221 verses); the reader shows the reference.
- **Quirk:** ThML's `<sync type="Strongs">` numbers are in the text as "<G2532>" (TSK, 215 verses); the reader shows them
  only with the Strong's option.
- **Quirk:** emphasised text (`<hi>`, ThML's `<b>` and `<i>`) is set between asterisks, "* Сэла *" (Bela, UyCyr, BSB's
  Hab 3:19, the WEB, Catena, FreCJE, MHCC); the reader writes the text alone.
- **Quirk:** no space where a paragraph or a line ends between two words ("Césarée.Étant", FreCrampon's Acts 21:8); the
  reader writes a line end there.
- **Quirk:** text in a pre-verse region (`<div subType="x-preverse" sID/>` … `eID`) outside a title is printed as a
  heading before the verse, shown only with headings on, even when it is the verse's own: the BSB closes the region in
  the middle of a verse in 66 places (Num 1:33, a list item: "From the sons of Ephraim, …"). The reader takes text in a
  list item or a tagged word begun inside the region as the verse's (ScriptureViewer); other text
  there (the BSB's acrostic letters as paragraphs) stays a heading.
- **Quirk:** a canonical title opened in one entry and closed in the next (GerMenge's Psalms, malformed): the next verse
  loses its text after the `</title>`. The reader closes the title at the end of its entry.
- Quotation marks: the reader writes `<q>`'s marks (`OSISqToTick`, as SWORD's HTML does); the stripped text has none
  (WH2006, 269 verses).
- Accents and points: the stripped text has what the conf's filters take out taken out (WLC's cantillation: every verse);
  the reader's parse keeps every mark, and the reader takes them out when presenting, by the reader's choice
  (ScriptureViewer's `TextTransforms`, not ported).
- Headings: the stripped text keeps the headings and titles in a verse's entry before its text: section headings (FarFLB,
  1,446 verses), canonical psalm titles (the ASV's "A Psalm of David, …", 137), acrostic letters (SloStritar's "Alef.",
  22), and a psalm's title that is its verse 1 (GerMenge, UkrOgienko, UyCyr: about 200 verses). The reader's words alone
  leave headings out, and the reader writes a canonical title before the verse's number, so it is in no verse's words.
- Repeated and empty entries: the stripped text gives each verse its entry; the reader leaves out an entry the same as the
  one read before it (**App:** the apps' reader has always done so) and one with only white space. In Bibles this is
  UyCyr's 501 verses, FarFLB's 198, and placeholders ("[::]", "This verse is excluded."); in commentaries it is most of
  their differences (a note on several verses is one entry, linked, §3.4: MHCC, FreCJE, VulgGlossa, Wesley).
- SWORD's own search without an index (`SWModule::search`, as the flat API gives it; what `swx_search` falls back to
  without CLucene) differs again from its stripped text: its all-words search (`-2`) matches each word anywhere, inside
  other words too ("man" in "woman"), and by default within a window running across neighbouring verses
  (`SEARCHFLAG_STRICTBOUNDARIES` keeps it to the verse); it reads a verse's notes and the headings in its entry; its phrase
  search is literal, punctuation and all; its Strong's search (`-3`, `Word//Lemma./G25/`) matches inside numbers ("G25"
  in "G2532") unless `SEARCHFLAG_MATCHWHOLEENTRY` is given, and then only the number as the module writes it ("G25" is
  not "G0025"). eBiblia's index follows the reader and CLucene's counts on the device instead.
- Smaller: ThML entities beyond the reader's list stay as written in the reader ("&ouml;" in MAK), where SWORD decodes
  them; a GBF Strong's number between a space and punctuation leaves the reader's space before the punctuation
  ("случае , но", RusVZh, 3 verses); a module that holds USFM footnotes as text ("\f * …", FarFLB) shows them in both.

## 11. How it is checked

- `crates/ebsword/tests/fixtures.rs`, on every push without SWORD: 13 modules made by SWORD's tools (every compression and
  block size; locked compressed modules; locked raw modules enciphered entry by entry, with 1-, 2- and 3-byte entries) read
  the same as SWORD read them (`crates/ebsword/tests/fixtures/expected`).
- `crates/ebsword/tools/parity_corpus.sh`, on a Mac with SWORD and the corpus (eBiblia-Corpus): 73 published modules
  (the corpus's and PocketSword's bundled ones) and the 13 fixtures, every Bible and commentary entry and every
  dictionary's walk, keys and lookups, against SWORD; with `--save` it keeps SWORD's reading in the corpus, and
  `crates/ebsword/tests/corpus.rs` checks the same against it wherever the corpus is, without SWORD.
- `crates/ebmodules/tests/sword.rs`, on every push without SWORD: 65 modules in confs written to test each rule of
  §1 and §2.1 (`crates/ebmodules/tests/fixtures`) read as SWORD read them (`…/fixtures/expected`, made by
  `tools/make_fixtures.sh`); `tests/library.rs` installs, removes and unlocks in temporary libraries; a test in ebsword
  checks that what `ebmodules` would install is what ebsword opens.
- `crates/ebmodules/tools/parity_library.sh`, on a Mac with SWORD: 59 library folders, 2,172 modules (2,107 published
  confs from six repositories, the corpus's modules, the fixtures): every module found, its type, description, Unicode flag,
  keying, and every conf entry, against SWORD's reading of a fresh copy of the confs (§2.3).
- `crates/ebversification/tests/sword.rs`, on every push without SWORD: every book's name and preferred abbreviation
  in every locale, and 1,478 references in the KJV and the Vulgate (read as SWORD does, its quirks included), against
  SWORD's saved reading. `tools/parity_names.sh` and `tools/parity_refs.sh`, with SWORD: every locale and system, and
  42,062 references from the corpus's modules in five systems.
- `crates/ebsearch/tools/parity_search.sh`, on a Mac with SWORD and SwordKit 0.2.0: §10b's search, eBiblia's index
  against SWORD's search without an index on 47 modules.
- `crates/ebtext/tools/parity_stripped.sh`, on a Mac with SWORD and SwordKit 0.2.0: §10b, every verse of 48 local
  Bibles and commentaries, the differences sorted and kept.
- When SWORD's behaviour is worked out anew, the module that showed it goes into the fixtures where its licence allows.
