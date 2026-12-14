# The Swift and Kotlin API

eBiblia manages an app's Bibles and study modules. It:

- **downloads and installs** them from the sources a JSON file names: CrossWire's and others' SWORD repositories, and
  eBible.org;
- **reads them a chapter at a time** and turns every format into one standard text, ready to display: verses and their
  numbers, headings, paragraphs, red letter, footnotes and cross-references, Strong's numbers and morphology on each word,
  and the links between them;
- **looks up** what a tap needs: a Strong's definition, a dictionary entry, a commentary's note, a cross-reference's verses;
- **names books and reads references** in the reader's language, for navigating by book, chapter and verse;
- **indexes a module's text** so it can be searched by word, phrase, word beginning or Strong's number.

It doesn't draw anything. The app hands each chapter to ScriptureViewer, which draws it and reports taps.

The same API comes in Swift and in Kotlin, with the same calls under each language's naming. Both sit on eBiblia's C
interface (`crates/ebiblia/include/ebiblia.h`).

## Adding it to an app

|  | Swift (iOS 17, macOS 14) | Kotlin (Android API 23; arm64-v8a, x86_64) |
|---|---|---|
| Package | `https://github.com/logoshub-org/eBiblia`, exact version | `org.logoshub:ebiblia`<br>`org.logoshub:ebiblia-okhttp` (downloads through OkHttp) |
| Where from | Swift Package Manager | the release's `eBiblia-android-<version>-maven.zip` |
| In code | `import eBiblia` | `import org.logoshub.ebiblia.*` |

## The parts

| Part | What it does | In PocketSword |
|---|---|---|
| `EbLibrary` | The installed modules: listing, reading, looking up, what a tap leads to, searching | Library, reader, study pages, dictionary, devotional, search, About |
| `EbScriptureText` | A text to show, and its rules: what a tap is on, what a copy gives, where highlights and paragraph styles go | Reader, study pane, dictionary |
| `EbInstallManager` | Downloading from CrossWire and eBible.org | Downloads |
| `EbVersification` | Book names, references, the books and chapters of a Bible | Book picker, bookmarks, history, typed references |
| `EbBookmarks` | The reader's bookmarks and folders, kept in a file | Bookmarks, the verses marked in the reader |
| `EbHistory` | The places the reader has read, kept in a file | History |
| `EbReadingProgress` | The days of a devotional or reading plan read, kept in a file | Devotionals, reading plans |

## The library: `EbLibrary`

The app opens one library when it starts and keeps it. It names the folders where modules are installed:

- **SWORD modules:** the folder holding `mods.d` and `modules`, as SWORD installs them;
- **USFM Bibles** from eBible.org: a folder with one folder per Bible;
- **search indexes**, optionally: when no folder is given, each index is kept beside its module.

```swift
let library = EbLibrary(path: swordFolder, usfmFolder: usfmFolder, indexFolder: indexFolder)   // nil if unreadable
```
```kotlin
val library = EbLibrary(swordFolder, usfmFolder, indexFolder)   // throws if unreadable
```

A module is named by its name ("KJV", "StrongsGreek"), and a USFM Bible by its folder's name; either is read the same way.
The library notices modules installed or removed by anyone and reads its folders again.

### What's installed (library screen, module pickers)

| What | Swift | Kotlin |
|---|---|---|
| Every module; one kind (Bibles, commentaries, dictionaries, devotionals); those with a feature | `modules`<br>`modules(of:)`<br>`modules(withFeature:)` | `modules()`<br>`modules(kind)`<br>`modulesWithFeature(feature)` |
| One module's facts (`EbModuleInfo`): title, kind, language, version, versification, right to left, locked, reading plan… | `info(forModule:)` | `info(name)` |
| A feature (Strong's, morphology…) or a line of its conf | `hasFeature(_:module:)`<br>`configEntry(_:module:)` | `hasFeature(name, feature)`<br>`configEntry(name, key)` |
| The USFM Bibles | `usfmBibles`<br>`usfmBible(named:)` | `usfmBibles()`<br>`usfmBible(name)` |
| What a work is by name (`EbWork`): a USFM Bible or a SWORD module, its title and the short name for a module button ("KJV2006" for eBible.org's "eng-kjv2006") | `work(named:)` | `work(name)` |
| The module's About page | `about(forModule:currentVersion:)` | `about(name, currentVersion)` |
| Install from a zip or folder (bundled modules, manual install); remove | `installFromZip(_:)`<br>`installFromFolder(_:)`<br>`remove(module:)` | `installFromZip(zip)`<br>`installFromFolder(folder)`<br>`remove(name)` |
| Unlock a module with its key | `info(forModule:)?.locked`<br>`setCipherKey(_:module:)`<br>`adoptCipherKeys(_:)` | `info(name)?.locked`<br>`setCipherKey(name, key)`<br>`adoptCipherKeys(keys)` |
| Read the folders again now | `reload()`<br>`modulesChangedNotification` | `reload()` |

A module's key is kept in its conf. `adoptCipherKeys` moves keys an older app version stored elsewhere into the confs,
once. The About page's titles and features are localisation keys, for the app to put in its own words; a field that is a
language is its code, which `EbLanguage.name` names (below).

### Languages

A SWORD module names its language one way ("de") and eBible.org another ("deu"). `EbLanguage` gives both one code and one
name. An `EbModuleInfo`'s language is already in that form.

| What | Swift | Kotlin |
|---|---|---|
| A language's code, in one spelling: "de" for "deu" and "ger" | `EbLanguage.code(_:)` | `EbLanguage.code(code)` |
| Its name for the reader: the phone's, or eBiblia's English one for a language the phone does not know | `EbLanguage.name(_:in:)` | `EbLanguage.name(code, locale)` |
| Its name in itself ("Deutsch"), where the phone has it | `EbLanguage.ownName(_:)` | `EbLanguage.ownName(code)` |

### Reading a chapter (the reader)

| What | Swift | Kotlin |
|---|---|---|
| A chapter of a Bible or commentary, ready to display | `text(forModule:book:chapter:options:)`<br>`text(forModule:reference:options:)` | `text(name, book, chapter, options)`<br>`text(name, reference, options)` |
| The next or previous chapter (`EbWorkChapter`: its reference and last verse) | `step(inModule:from:by:)` | `step(name, reference, by)` |
| The chapters a reference names ("Genesis 4-7"), each once | `chapters(inModule:reference:)` | `chapters(name, reference)` |

Stepping goes through the work's own books and over their boundaries: a module's are its versification's, and a USFM
Bible's are those it has, so a chapter it lacks is passed over. It gives nothing past either end. The reference to step
from may name its book in the chosen language or in English, and the chapter stepped to is given in both.

The chapter comes back as an `EbScriptureText` (below), which ScriptureViewer draws. It holds everything the reader shows,
already laid out for the reader's switches:

- the text, with its verse numbers, headings and paragraph styles;
- red letter, italics, small capitals and the divine name;
- footnotes and cross-references, with each one's marker in the text and the references it makes (a USFM footnote's links included);
- each word's Strong's numbers and morphology codes.

The reader's switches are the options (`EbTextOptions`): headings, footnotes, cross-references, Strong's numbers,
morphology, red letter, a verse per line, and keeping Greek accents, Hebrew points and cantillation. Flipping a switch
means asking for the chapter again.

### Looking things up (study pages, dictionary, devotional)

When the reader taps a Strong's number, a note or a cross-reference, or opens a dictionary or a day's reading:

| What | Swift | Kotlin |
|---|---|---|
| A dictionary entry, a Strong's definition or a devotional's day, ready to display | `entryText(forModule:key:options:)` | `entryText(name, key, options)` |
| What a commentary says on one verse | `commentaryText(forModule:book:chapter:verse:options:)` | `commentaryText(name, book, chapter, verse, options)` |
| One verse alone, to quote it | `verseText(forModule:reference:options:)` | `verseText(name, reference, options)` |
| What a tap leads to, ready for the study pane (`EbStudyAnswer`), below | `study(_:settings:)` | `study(target, settings)` |
| A commentary's verse, as the study pane shows it | `studyCommentary(forModule:book:chapter:verse:settings:)` | `studyCommentary(name, book, chapter, verse, settings)` |
| The installed lexicon that explains a tapped Strong's number or morphology code (`EbLexiconEntry`) | `lexicon(for:preferring:)` | `lexicon(token, preferred)` |
| A dictionary's list of words, for its index: all, or those holding what was typed | `dictionaryKeys(_:matching:)` | `dictionaryKeys(name, matching)` |
| What to show beside a Strong's number or a code in that list | `keyMeaning(_:module:)` | `keyMeaning(name, key)` |
| The chapters a reading plan's day sends the reader to | `readingChapters(forPlan:key:bible:)` | `readingChapters(plan, key, bible)` |

A Strong's number is found with or without its leading zeros ("26", "0026"), and a devotional's day by "MM.DD"
("12.25").

**What a tap leads to.** `study(_:settings:)` (Kotlin `study(target, settings)`) takes a tap target, as
`tapTarget(atUTF16Offset:)` gives it or made by hand (only its kind and key matter: `.strongs` "G3056", `.scripture`
"John 3:16"), and answers with an `EbStudyAnswer`: a `title` and a `text` to show in the study pane, or a `link` to open.
It does for the app what the calls below do one at a time:

| Tapped | Answer |
|---|---|
| A Strong's number or a morphology code | the first lexicon that has it (the reader's choice, then the usual ones, then every other of the kind), a Strong's entry ending with a "Find all occurrences" link (`search://H7225`); or why none does |
| A word with lexical data | each of its numbers, then each of its codes, in one text, each under its number or code |
| A footnote | its words, and under them the verses its references name |
| A cross-reference or a reference | its verses (at most 40), each line starting with its reference as a link (`bible:///John%203:16`), titled by the Bible's name or the reference; with `opensBible`, only the link |
| A dictionary's link | its entry, or that the work is not installed or has no such entry |
| A web, `search:` or `bible:` link | the link, to open |
| A verse number, or anything else | nil (null) |

`EbStudySettings` holds the Bible references are read in (`bible`), the locale they are named in, the reader's lexicons
for each kind (`EbStudyLexicons`), whether to add the search link, `opensBible` (a reading plan's references open the
Bible), and the app's own words for the messages (`EbStudyWords`, English for each left out; `notIn` is "{entry} is not
in {lexicons}.", `notInstalled` "{module} is not installed."). A link in an answer's text is a tap of kind `link`, and is
answered the same way. `studyCommentary(forModule:book:chapter:verse:settings:)` (Kotlin
`studyCommentary(name, book, chapter, verse, settings)`) is a commentary's verse as an answer, titled "MHC John 3:16",
saying `noCommentary` when the commentary is silent there.

**A tapped word.** `lexicon` takes the number or code as the text's word carries it ("strong:H7225", "robinson:N-NSF") and
looks in the modules the app prefers, in that order, then in every other installed one of the kind. Its answer tells three
cases apart:

| Answer | What to show |
|---|---|
| `module` and `key` are there | `entryText` of them, under `title` ("H7225") |
| no `module`, but `modules` lists some | "no entry": the lexicons of this kind are installed and none has it |
| `modules` is empty | an offer to download one with the feature in `feature` ("HebrewDef"); when `feature` is nil (null), no module explains it |

**A dictionary's list.** The words come as they are to be shown ("Aaron", though the module stores "AARON"; a code like
"N-NSF" stays in capitals), and any call that takes a key takes one of them. `matching` ignores capitals and accents. The
list is read again each time it's asked for, in a fraction of a second. `keyMeaning` gives the word a Strong's number
stands for, or a code's meaning; it reads the entry, so ask only for the rows on screen.

**A reading plan** is a devotional whose days are chapters (`info`'s `readingPlan`). `readingChapters` gives the day's
chapters in the Bible the reader has open; the list is empty when the day names none. `EbReadingDay` (Swift
`EbReadingDay(chapters:)`, Kotlin `EbReadingDay.of(chapters)`, nil or null for none) keeps the reader's place in them while the
day is read: the chapter shown (`current`), the steps (`moveToNext`, `moveToPrevious`, `move(to:)` / `moveTo`), where a
chapter is among them (`position`, `includes`: a link in the day's entry starts it there, and the reader going to any other
chapter has left the day), and which have been read to their end (`currentChapterEndReached`). `canComplete` says the day can
be ticked: its last chapter has been read to its end. It is a plain value, written in Swift and in Kotlin, not a call to the
library; nothing of it is saved. Its chapters (`EbWorkChapter`) can also be made by hand, in both languages, from their five
fields (a day the app keeps, or a test's).

### Plain text (previews, copying, search results)

The words of a verse alone, without numbers, headings, notes or markers: for a search result's line, a cross-reference's
preview, or copying a verse.

| What | Swift | Kotlin |
|---|---|---|
| The verses a reference names, each with its words (`EbPassageVerse`): one verse or a list of references | `passage(forModule:reference:from:limit:)` | `passage(name, reference, from, limit)` |
| A chapter's verses | `verseTexts(forModule:book:chapter:)`<br>`plainChapter(forModule:reference:)` | `verseTexts(name, book, chapter)`<br>`readChapter(name, reference, plain = true)` |

`passage` takes a reference as a reader, a cross-reference or a note writes it ("Ps 2:1; 3:4-6, 8; Mt 5:3", "Gen.1.1
Gen.1.2"), whole, and reads it in the Bible's own books: a USFM Bible's by the names that Bible gives them too ("Mak 9:41").
Verses the Bible has no words for are left out. Notes often leave out the book they are in ("8:2; 1Sa 14:9"): give where
the note is (`from`, "Judges 6:17") and those are read in that book; without it, numbers before any book name nothing.

A verse inside a bridge ("Romans 3:1–2") gives the whole bridge, once, named as a bridge. This is the text the search indexes, so a result's
preview shows what was searched.

### Search (the search screen)

A module is searched through its index. The app builds the index the first time the module is searched, with a progress
bar and a cancel button; `createSearchIndex` gives 0, or the failure's status. When the module is updated its index is out of date (`hasSearchIndex` is false) and is built
again.

| What | Swift | Kotlin |
|---|---|---|
| Is there an index; build one; its size; delete it | `hasSearchIndex(_:)`<br>`createSearchIndex(_:progress:cancelled:)`<br>`searchIndexSize(_:)`<br>`deleteSearchIndex(_:)` | `hasSearchIndex(name)`<br>`createSearchIndex(name, cancelled, progress)`<br>`searchIndexSize(name)`<br>`deleteSearchIndex(name)` |
| Search | `search(module:for:in:)` | `search(name, search, range)` |
| Where the words found are in a chapter's text, to mark them | `searchMarks(forModule:book:chapter:options:search:)`<br>`searchMarks(forModule:reference:options:search:)` | `searchMarks(name, book, chapter, options, search)`<br>`searchMarks(name, reference, options, search)` |
| Words to offer while typing; "did you mean…" | `suggestions(module:for:limit:)`<br>`didYouMean(module:for:)` | `suggestions(name, search, limit)`<br>`didYouMean(name, search)` |

A search (`EbSearch`) is what the reader typed, as they typed it, and the choices on the search screen:

| `EbSearch` | What it means |
|---|---|
| `text` | What was typed |
| `words`: all, any or phrase | A verse has all the words, any of them, or all of them one after another |
| `wordStarts` | Each word is the beginning of one: `bless` finds blessed and blessing |
| `strongs` | `G26`, `H0430` or `H430`, and `430` (Hebrew or Greek) are Strong's numbers; any other word is still a word |

The reader can also type more than the choices say: `"God so loved"` for a phrase, `bless*` for a word's beginning, `AND`
or `&&`, `OR` or `||`, parentheses, and `lemma:G26` for a Strong's number. A word is matched whole, whatever its capitals,
accents and points; `love` also finds "love's".

"Find all occurrences" of a Strong's number is `EbSearch("G26", strongs: true)` (Swift), `EbSearch("G26", strongs = true)`
(Kotlin). `didYouMean` gives the typed text with its misspelt words put right, to search with the same choices.

A search covers the whole Bible, the Old or New Testament, or the book of a reference (`EbSearchRange`; "John 3" searches
John). The result is a list of `EbSearchHit`, in the Bible's order (a USFM Bible's is its files'): each verse once, with its
book, chapter and verse and its reference in the reader's language and in English ("Johannes 3:16", "John 3:16"). A bridge
is one hit ("Romans 3:1-2"). A psalm's title is a hit of its own only when its verse is not found too: it has `title` set
and is named as the verse it stands before. Each result's line is its plain text (above); a title's is `passage`'s for verse
0 ("Ps.3.0"). The list is nil (null) when the search cannot be made: there is no index, or no such book.

`searchMarks` gives the words to mark when a result is opened: exactly those the search finds, as ranges of the text `text`
gives for the same options. They are marked all through the chapter; headings and notes are not searched, so nothing in
them is marked.

### Raw markup (tools and tests)

A chapter's or entry's text as the module stores it, in its own markup (OSIS, GBF, ThML…): `rawChapter(forModule:…)` and
`entry(forModule:key:)` in Swift, `readChapter`, `chapter` and `readEntry` in Kotlin. The app shows `text` and
`entryText`, never these.

## The text: `EbScriptureText`

The texts for the reader (`text`, `entryText`, `commentaryText`, `verseText`) are each an `EbScriptureText`: one string,
and ranges of it that say what each part is. Offsets and lengths count UTF-16 units, as `NSString` and Kotlin's `String`
do.

| Part | What it holds |
|---|---|
| `text` | The whole chapter or entry; "\n" between paragraphs |
| `spans` (`Span`: start, length, `Attribute`) | A paragraph's role (`block`, an `EbParagraphRole` named after USFM's markers: `s1`, `q2`, `d` …; an ordinary paragraph has none), a verse number, red letter, small, bold, italic, a Strong's or morphology marker, a word with its lexical data, a footnote's marker, a link, the divine name, raised text, a ruby gloss. In start order, the longer first where two start together |
| `verses` (`VerseRange`) | Each verse's range, from its number to the next verse's; a bridge's `lastVerse`, a printed `label` ("3a") |
| `notes` (`Note`) | Footnotes and cross-references: id, text, the OSIS references they cite, kind |
| `words` (`WordAnchor`) | Every word of Bible text: its verse, its index in the verse, its range |
| `identity` (`EbPassageIdentity`) | The work, versification, book and chapter |

A word is named durably by its verse and index (`EbWordReference`, from `reference(for:)` / `reference(anchor)`): it does
not move when the reader's switches do, so saved highlights and selections key on it. A Strong's number, a morphology code
and a word's lexical data are values (`EbStrongsNumber`, `EbMorphologyCode`, `EbLexicalData`); each one's `token` is what
`lexicon` takes.

**The rules.** What the reader does with a text shown is a call to the library over the text's bytes, which the text
keeps; it takes microseconds, so call it when the reader acts, not while drawing.

| What | Swift | Kotlin |
|---|---|---|
| What a tap at an offset is on (`EbTapTarget`: its kind, key, attributes, where it fell); nil on nothing | `tapTarget(atUTF16Offset:)` | `tapTarget(offset)` |
| A range or a verse as copied (`EbCopiedText`: the words, without markers or notes, and the verses they touch); a verse with a reference line above it | `copiedText(utf16Start:length:)`<br>`copiedText(verse:)`<br>`copiedText(verse:referenceLine:)` | `copiedText(start, length)`<br>`copiedText(verse)`<br>`copiedText(verse, referenceLine)` |
| Where highlights paint (`EbHighlight`: a verse or a range, and its style: a search's, a bookmark's colour) | `resolve(_:)` | `resolve(highlights)` |
| The paragraphs with a style sheet's rules (`EbResolvedBlock`); PocketSword's sheet | `EbStyleSheet.resolveBlocks(in:)`<br>`EbStyleSheet.classic` | `EbStyleSheet.resolveBlocks(text)`<br>`EbStyleSheet.classic` |
| A dictionary's entry under its word | `prependingHeading(_:role:)` | `prependingHeading(heading, role)` |
| A detail pane's sections as one text (`EbDetailContent`) | `combined` | `combined` |
| What breaks the model's rules, for text from another provider | `validationProblems()` | `validationProblems()` |
| The text as JSON, and back (another provider's text) | `json()`<br>`init(json:)` | `json()`<br>`EbScriptureText.fromJson(json)` |
| The text's bytes, and back | `encoded()`<br>`init(encoded:)` | `encoded()`<br>`EbScriptureText.fromEncoded(bytes)` |

**A style sheet** (`EbStyleSheet`) says how each paragraph role looks (size, weight, alignment, indents, space above and
below, in em) and how raised runs look; the platform's theme chooses fonts and colours. The app changes a copy of
`classic` for its own look and passes it to `resolveBlocks`.

**A text the app makes** (a message, a list of links in the study pane) is built from values, in Swift changed as any
value is, in Kotlin with `copy`. Its rules work as on the library's texts: the library encodes it from its JSON when a
rule first needs it. A text with a negative offset, length or number cannot be held: it has nothing to tap, copy or
paint, `encoded()` throws, and `validationProblems()` says so.

## Books and references

`EbVersification` needs no library: its calls are on the type (`EbVersification.books("KJV")`), the same in Swift and
Kotlin.

| What | Swift | Kotlin |
|---|---|---|
| The language books are named in, chosen once from the device's languages; the choices | `chooseLocale(preferredLanguages:)`<br>`locale`<br>`locales` | `chooseLocale(preferredLanguages)`<br>`locale`<br>`locales` |
| A versification's books, chapters and verse counts (the book picker), and their names and abbreviations (`EbVersificationBook`) | `systems`<br>`books(_:)` | `systems`<br>`books(system)` |
| A typed reference ("Jn 3:16-18", "Johannes 3:16") read into its verses (`EbVerse`: its `text` in the chosen language, its `englishText`) | `verses(inReference:versification:)` | `verses(reference, versification)` |
| What a reference written out in full names ("3 John 1:2", "John 3:16-18", "Jude"): its book, in the chosen language and in English, its chapter and verses (`EbReference`) | `reference(_:)` | `reference(text)` |
| A reference as a tab's title shows it ("1 Corinthians 3:16" is "1 Cor 3:16", "1. Mose 3:1" is "1. Mos 3:1") | `titleReference(_:)` | `titleReference(text)` |
| The line above copied verses ("John 3:16–18 KJV"; the reference alone with no module) | `copyReferenceLine(chapter:firstVerse:lastVerse:module:)` | `copyReferenceLine(chapter, firstVerse, lastVerse, module)` |

References are read both in the chosen language and in English, by a book's full name or an abbreviation.

There is one set of versifications, SWORD's 18 (`systems`). A module declares its own. A USFM Bible's books, chapters and
verses are its own files' (`usfmBible(named:)`, `usfmBible(name)`), and its `versification` is the name of the system they
are nearest to. No verse is converted from one system's numbering to another's.

A book has one name in a language, the one to show: "3 John", "Revelation". SWORD's own spelling of it ("III John",
"Revelation of John") is understood wherever a name is given, and never comes back, so the app has nothing to convert.
To keep a reference, keep the book's OSIS id, the chapter and the verse, which are the same in every language.

## Downloads: `EbInstallManager`

The download screens open an install manager on a folder for its lists. The app makes every network request, through the
fetcher it passes in (Swift: `URLSessionFetcher`; Kotlin: `OkHttpFetcher`); eBiblia has no network code of its own.

```swift
let manager = EbInstallManager(directory: folder)
```
```kotlin
val manager = EbInstallManager.open(folder, OkHttpFetcher())
```

Steps, in the order the screens take them:

| Step | Swift | Kotlin |
|---|---|---|
| 1. The user accepts the disclaimer. Until then nothing is fetched. | `disclaimerConfirmed`<br>`confirmDisclaimer()` | `disclaimerConfirmed`<br>`confirmDisclaimer()` |
| 2. The sources, of both formats: the configuration's, those found in its lists, and the user's own | `sources`<br>`refreshSources()`<br>`add(_:)`<br>`remove(caption:)`<br>`resetSources()` | `sources()`<br>`refreshSources()`<br>`add(source)`<br>`remove(caption)`<br>`resetSources()` |
| 3. A SWORD source's modules, by kind and language, each marked new, updated, older or the same | `refresh(sourceCaption:)`<br>`offered(sourceCaption:comparedWith:locale:)` | `refresh(caption)`<br>`offered(caption, comparedWith, locale)` |
| 4. One module before installing: its facts, its About page, a line of its conf | `offeredModule(_:sourceCaption:comparedWith:)`<br>`offeredAbout(module:sourceCaption:currentVersion:)`<br>`offeredConfigEntry(_:module:sourceCaption:)` | `offeredModule(module, caption, comparedWith)`<br>`offeredAbout(module, caption, currentVersion)`<br>`offeredConfigEntry(module, caption, key)` |
| 5. Install or uninstall, with progress and a cancel button | `install(module:sourceCaption:into:)`<br>`uninstall(module:from:)`<br>`statusHandler`<br>`cancelHandler` | `install(module, caption, into)`<br>`uninstall(module, from)`<br>`status`<br>`cancelled` |
| A USFM source's Bibles: its catalogue by language, a Bible's download size, installing one | `usfmCatalogue(source:refresh:locale:)`<br>`usfmSize(source:id:)`<br>`installUsfm(source:record:into:)` | `usfmCatalogue(source, refresh, locale)`<br>`usfmSize(source, id)`<br>`installUsfm(source, record, into)` |

**The lists come ready to show.** `offered` gives an `EbOfferedKind` for each kind the source has, always in the order Bibles,
commentaries, dictionaries, devotionals. Each holds an `EbLanguageGroup` per language, named for the reader and in the order
of those names, and each of those its modules by name (`EbOfferedModule`: the same facts as an installed module's, and its
`status`). Left out are modules of no kind the apps show and those SWORD calls questionable; `offeredModule` still finds
them by name. `offered` gives nil (null) before the source has been refreshed. `usfmCatalogue` gives the same
groups, holding `EbUsfmRecord`s: a Bible as the catalogue describes it, which is also what an installed one keeps
(`EbUsfmBible.record`). The source gives a Bible's addresses (`downloadURL`, `detailsURL`).

### The sources' configuration

No server's address is in the code. An app gives its own JSON when it opens the install manager (`configuration`), or
leaves it out for the library's (`crates/ebfetch/sources.json`: CrossWire's repositories, IBT's and eBible.org's):

```json
{
  "version": 1,
  "sourceLists": [
    {"caption": "CrossWire's list of repositories", "format": "sword-master-list",
     "url": "https://crosswire.org/ftpmirror/pub/sword/masterRepoList.conf"}
  ],
  "sources": [
    {"id": "20081216195755", "caption": "CrossWire (https)", "format": "sword",
     "url": "https://crosswire.org/ftpmirror/pub/sword/raw/"},
    {"id": "ebible-usfm", "caption": "eBible.org", "format": "usfm", "homepage": "https://ebible.org/",
     "catalogue": "https://ebible.org/Scriptures/translations.csv",
     "download": "https://ebible.org/Scriptures/{id}_usfm.zip",
     "details": "https://ebible.org/Scriptures/details.php?id={id}"}
  ]
}
```

- **A source** (`EbSource`) has an `id`, a `caption` and a `format`. `sword` is a repository laid out as CrossWire's:
  `url` is the folder that holds `mods.d.tar.gz`. `usfm` is a source of USFM Bibles: `catalogue` is a CSV with eBible.org's columns, `download` the
  address of one Bible, with `{id}` for its id; `homepage` and `details` (a Bible's page) may be left out.
- **A source list** is where more sources are looked for: `sword-master-list` is CrossWire's `masterRepoList.conf`,
  `sources` another JSON file of this form on a server (its own `sourceLists` are not followed).
- **The user's sources** are kept in the folder's `sources.json`, in the same form: the configuration's the first time, then
  with what `add` and `refreshSources` bring.
- **`refreshSources`** reads the configuration again and fetches its lists. A source not there yet (by id, caption or place) is added,
  also one the user had removed; one with the id of a configuration's source takes its address, so an app update can follow a
  server that moved. When a list can't be had, the call returns its error, and the others' sources are added all the same.
- A source of an unknown format, or without an address it needs, is left out. `add` refuses it (false). Give `add` a source made
  with `EbSource.sword` or `EbSource.usfm`; `indexURL` is what to ask for to see that it answers.

A module eBiblia can't read is in the list with the reason (`info.refused`) and is refused before anything is downloaded. The download calls return 0 for success, or -1
cancelled or refused, -2 timed out, -3 access denied, -5 an HTTP error, -10 anything else.

## Bookmarks: `EbBookmarks`

The app opens its one file of bookmarks and keeps it open. The file is the same on iOS and Android.

```swift
let bookmarks = try EbBookmarks(file: url, marksFolderName: "Marks")
```
```kotlin
val bookmarks = EbBookmarks.open(path, marksFolderName = "Marks")
```

An item (`EbBookmarkItem`) is a folder, with a highlight `colour` or none, or a bookmark, with its place (`reference`, an
`EbPlace`: a book's OSIS id, a chapter, the first and last verse). Its `parent` is its folder's id.

| What | Swift | Kotlin |
|---|---|---|
| Every item; one; what a folder holds, in order; the folders down to one | `items`<br>`item(_:)`<br>`children(of:)`<br>`path(to:)` | `items()`<br>`item(id)`<br>`children(folder)`<br>`path(folder)` |
| The verses of a chapter that are marked, and their colours, for the reader | `marks(book:chapter:)` | `marks(book, chapter)` |
| Adding | `addBookmark(_:name:in:)`<br>`addFolder(name:colour:in:)` | `addBookmark(reference, name, folder)`<br>`addFolder(name, colour, parent)` |
| Changing: a bookmark's name and folder, a folder's name and colour, its place among the others; a bookmark was opened | `editBookmark(_:name:folder:)`<br>`editFolder(_:name:colour:)`<br>`move(in:from:to:)`<br>`opened(_:)` | `editBookmark(id, name, folder)`<br>`editFolder(id, name, colour)`<br>`move(folder, from, to)`<br>`opened(id)` |
| Removing: a folder goes with all it holds | `remove(_:)` | `remove(id)` |
| Every item at once, for a screen that keeps the bookmarks itself | `replace(_:)` | `replace(items)` |

- **The Marks folder** (`EbBookmarks.marksFolder`, `MARKS_FOLDER`) is always there and can't be removed: where a new bookmark goes
  unless another folder is chosen. Bookmarks at the top when the file is opened go into it. The app gives its name.
- **A name that may not be used** is thrown, as `EbBookmarkRefusal` (Swift) or `EbBookmarkRefused` (Kotlin): `duplicate` when
  another item in the folder has it, `invalid` when a folder's holds ":::".
- **A change is saved before it counts.** When it can't be, the call throws and nothing has changed.
- **The file itself:** one from a newer version is not read and never written over (`readOnly`). One that is not bookmarks is kept
  as `<name>-unreadable.json`, and the bookmarks start again. One that can't be read just now, as on a locked iPhone, makes the open
  throw: try again later.

## History: `EbHistory`

The places the reader has read, most recent first, at most 100 (`maxEntries`, `MAX_ENTRIES`), kept in one file the app names
and keeps open, as the bookmarks are.

```swift
let history = try EbHistory(file: url)
try history.add(EbPlace(book: "John", chapter: 3, firstVerse: 16), module: "KJV")
```
```kotlin
val history = EbHistory.open(path)
history.add(EbPlace("John", 3, 16), module = "KJV")
```

An entry (`EbHistoryEntry`) is a place (`reference`, an `EbPlace`), the work it was read in (`module`, or none) and when
(`date`, or none).

| What | Swift | Kotlin |
|---|---|---|
| The entries, most recent first | `entries` | `entries()` |
| The reader is at a place: it goes to the top, dated now. The same place in the same work moves up, not repeated; an entry without a work is the place in any | `add(_:module:)` | `add(reference, module)` |
| Removing one, or all | `remove(at:)`<br>`clear()` | `remove(index)`<br>`clear()` |

Changes are saved before they count, and the file is kept as the bookmarks' is (`readOnly`, `<name>-unreadable.json`, an
open that throws while it can't be read).

## Reading progress: `EbReadingProgress`

The days of a devotional or reading plan the reader has read, for each work by its name, kept in one file the app names
(PocketSword's `EBReadingProgress.json`).

```swift
let readingProgress = try EbReadingProgress(file: url)
try readingProgress.setRead(true, day: EbDay(Date()), module: "MCheyne")
```
```kotlin
val readingProgress = EbReadingProgress.open(path)
readingProgress.setRead(true, EbDay.of(System.currentTimeMillis()), "MCheyne")
```

A day (`EbDay`) is a date of the Gregorian calendar with its year, so each year is read afresh. `EbDay(date, in:)` and
`EbDay.of(timeMillis, timeZone)` give the day a moment falls on in the reader's time zone, whatever calendar the reader uses;
`key` is "2026-11-10", and `entryKey` "11.10", how a devotional keys its entry for the day.

| What | Swift | Kotlin |
|---|---|---|
| Whether a day is read; the days read, in order; how many | `isRead(_:module:)`<br>`days(module:)`<br>`count(module:)` | `isRead(day, module)`<br>`days(module)`<br>`count(module)` |
| Marking a day read or not: true when that changed it | `setRead(_:day:module:)` | `setRead(read, day, module)` |
| Forgetting a work's days, to read it again from the start | `clear(module:)` | `clear(module)` |

Changes are saved before they count, and the file is kept as the bookmarks' is.

## Threads and errors

Any call may be made from any thread, several at once. Installing and building an index take time and run on the calling
thread, so the app calls them off the main thread; reading carries on meanwhile. A failed call throws `EbError` (Swift)
or `EbException` (Kotlin), with a status code (`EB_ERR_*`; Kotlin's `Eb.ERR_*`) and a message. A Kotlin `EbLibrary`,
`EbInstallManager`, `EbBookmarks`, `EbHistory` or `EbReadingProgress` is closed once the calls running on it have finished.

## Checked

`tools/test_bindings.sh` runs the Swift tests (`EbLibraryTests`, `EbScriptureTextTests`, `EbBookmarksTests`, `EbHistoryTests`, `CEbibliaTests`) and the
Kotlin tests on the Mac's JVM (`EbLibraryTest`, `EbScriptureTextTest`, `EbBookmarksTest`, `EbHistoryTest`, `EbNativeTest`, `OkHttpFetcherTest`) against
ebsword's fixture modules. `EbScriptureTextTests` reads every text of the fixture modules and checks it against the library's
own reading of the same bytes, and calls each rule once; the rules themselves are tested in Rust, over the corpus. `tools/run_android_tests.sh`
runs the Kotlin tests on a device or emulator.
