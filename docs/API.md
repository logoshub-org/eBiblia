# The Swift and Kotlin API

eBiblia manages an app's Bibles and study modules. It:

- **downloads and installs** them from CrossWire's SWORD repositories and from eBible.org;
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

## The three parts

| Part | What it does | In PocketSword |
|---|---|---|
| `EbLibrary` | The installed modules: listing, reading, looking up, searching | Library, reader, study pages, dictionary, devotional, search, About |
| `EbInstallManager` | Downloading from CrossWire and eBible.org | Downloads |
| `EbVersification` | Book names, references, the books and chapters of a Bible | Book picker, bookmarks, history, typed references |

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
| Every module, or one kind (Bibles, commentaries, dictionaries, devotionals…) | `allModules`<br>`modules(of:)`<br>`modules(withFeature:)` | `modules()`<br>`modules(kind)` |
| One module's facts: title, language, version, versification, right to left, locked… | `info(forModule:)` | `info(name)` |
| A feature (Strong's, morphology…) or a line of its conf | `hasFeature(_:module:)`<br>`configEntry(_:module:)` | `hasFeature(name, feature)`<br>`configEntry(name, key)` |
| The USFM Bibles | `usfmBibles`<br>`usfmBible(named:)` | `usfmBibles()`<br>`usfmBible(name)` |
| The module's About page | `about(forModule:currentVersion:)` | `about(name, currentVersion)` |
| Install from a zip or folder (bundled modules, manual install); remove | `installModules(fromZip:)`<br>`installModules(fromFolder:)`<br>`remove(module:)` | `installFromZip(zip)`<br>`installFromFolder(folder)`<br>`remove(name)` |
| Unlock a module with its key | `isLocked(module:)`<br>`unlock(moduleNamed:key:)`<br>`adoptCipherKeys(_:)` | `info(name)?.locked`<br>`setCipherKey(name, key)`<br>`adoptCipherKeys(keys)` |
| Read the folders again now | `reload()`<br>`modulesChangedNotification` | `reload()` |

A module's key is kept in its conf. `adoptCipherKeys` moves keys an older app version stored elsewhere into the confs,
once. The About page's titles are localisation keys and its languages are codes: the app sets `EbLibrary.localise` and
`EbLibrary.languageName` to put in its own words.

### Reading a chapter (the reader)

| What | Swift | Kotlin |
|---|---|---|
| A chapter of a Bible or commentary, ready to display | `text(forModule:book:chapter:options:)`<br>`text(forModule:reference:options:)` | `text(name, book, chapter, options)`<br>`text(name, reference, options)` |

The chapter comes back as bytes for ScriptureViewer (`ScriptureText(encoded:)`). It holds everything the reader shows,
already laid out for the reader's switches:

- the text, with its verse numbers, headings and paragraph styles;
- red letter, italics, small capitals and the divine name;
- footnotes and cross-references, with each one's marker in the text and its target verses;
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
| A dictionary's list of words, for its index | `dictionaryKeys(_:)` | `dictionaryKeys(name)` |

A Strong's number is found with or without its leading zeros ("26", "0026"), and a devotional's day by "MM.DD"
("12.25"). Swift gives a dictionary's words capitalised and Kotlin as the module has them. The list is read again each
time it's asked for, in a fraction of a second.

### Plain text (previews, copying, search results)

The words of a verse alone, without numbers, headings, notes or markers: for a search result's line, a cross-reference's
preview, or copying a verse.

| What | Swift | Kotlin |
|---|---|---|
| One verse, or several references at once | `strippedText(forModule:key:)`<br>`passage(forModule:reference:)` | `readStripped(name, key)` |
| A chapter's verses | `verseTexts(forModule:book:chapter:)`<br>`plainChapter(forModule:reference:)` | `verseTexts(name, book, chapter)`<br>`readChapter(name, reference, plain = true)` |

A verse inside a bridge ("Romans 3:1–2") gives the bridge's text. This is the text the search indexes, so a result's
preview shows what was searched.

### Search (the search screen)

A module is searched through its index. The app builds the index the first time the module is searched, with a progress
bar and a cancel button. When the module is updated its index is out of date (`hasSearchIndex` is false) and is built
again.

| What | Swift | Kotlin |
|---|---|---|
| Is there an index; build one; its size; delete it | `hasSearchIndex(_:)`<br>`createSearchIndex(_:progress:cancelled:)`<br>`searchIndexSize(_:)`<br>`deleteSearchIndex(_:)` | `hasSearchIndex(name)`<br>`createSearchIndex(name, cancelled, progress)`<br>`searchIndexSize(name)`<br>`deleteSearchIndex(name)` |
| Search | `search(module:term:range:versification:)` | `search(name, term, range, bookReference, versification)` |
| Words to offer while typing; "did you mean…" | `suggestions(module:query:limit:)`<br>`didYouMean(module:query:)` | `suggestions(name, query, limit)`<br>`didYouMean(name, query)` |

What can be searched for:

- **words:** `love joy` finds either word; `love && joy` finds both (also `AND`, `OR`, `||` and parentheses);
- **a phrase**, in quotes: `"God so loved"`;
- **a word's beginning:** `bless*` finds bless, blessed and blessing;
- **a Strong's number:** `lemma:G26`.

A search covers the whole Bible, the Old or New Testament, or one book. The results are verse references in the reader's
language ("John 3:16", "Johannes 3:16"), in the Bible's order. A hit in a psalm's title is given as the verse the title stands
before, and a hit in a bridge as its first verse. Each result's line is its plain text (above).

### Raw markup (tools and tests)

A chapter's or entry's text as the module stores it, in its own markup (OSIS, GBF, ThML…): `rawChapter(forModule:…)` and
`entry(forModule:key:)` in Swift, `readChapter`, `chapter` and `readEntry` in Kotlin. The app shows `text` and
`entryText`, never these.

## Books and references

`EbVersification` needs no library: its calls are on the type (`EbVersification.books("KJV")`), the same in Swift and
Kotlin.

| What | Swift | Kotlin |
|---|---|---|
| The language books are named in, chosen once from the device's languages; the choices | `chooseLocale(preferredLanguages:)`<br>`locale`<br>`locales` | `chooseLocale(preferredLanguages)`<br>`locale`<br>`locales` |
| A versification's books, chapters and verse counts (the book picker), and their names and abbreviations (`EbVersificationBook`) | `systems`<br>`books(_:)` | `systems`<br>`books(system)` |
| A typed reference ("Jn 3:16-18", "Johannes 3:16") read into its verses | `verses(inReference:versification:)`<br>`verseReferences(forPassage:versification:)` | `verses(reference, versification)`<br>`verseReferences(passage, versification)` |
| A book's English name from its name in the reader's language; SWORD's Roman numerals as digits ("III John" is "3 John") | `englishBookName(_:)`<br>`referenceString(_:)` | `englishBookName(name)`<br>`referenceString(reference)` |
| Paratext's versifications, which USFM Bibles use | `paratextSystems`<br>`paratextSystem(_:)` | `paratextSystems`<br>`paratextSystem(name)` |

References are read both in the chosen language and in English.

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
| 2. The sources: CrossWire's list of repositories, and the user's own | `refreshSourceList()`<br>`sources`<br>`add(_:)`<br>`remove(caption:)`<br>`resetSources()` | `syncConfig()`<br>`sources()`<br>`add(source)`<br>`remove(caption)`<br>`resetSources()` |
| 3. A source's modules, each marked new, updated, older or installed | `refresh(sourceCaption:)`<br>`modules(sourceCaption:comparedWith:)` | `refresh(caption)`<br>`modules(caption, comparedWith)` |
| 4. A module's About page before installing | `about(forRemoteModule:sourceCaption:currentVersion:)`<br>`withRemoteFacts(…)` | `about(module, caption, currentVersion)`<br>`withRemoteModule(…)` |
| 5. Install or uninstall, with progress and a cancel button | `install(module:sourceCaption:into:)`<br>`uninstall(module:from:)`<br>`statusHandler`<br>`cancelHandler` | `install(module, caption, into)`<br>`uninstall(module, from)`<br>`status`<br>`cancelled` |
| eBible.org's Bibles: its catalogue, a Bible's download size, installing one | `usfmRepositories(json:)`<br>`usfmCatalogue(repository:refresh:)`<br>`usfmSize(repository:id:)`<br>`installUSFM(repository:record:into:)` | `EbInstallManager.usfmRepositories(json)`<br>`usfmCatalogue(repository, refresh)`<br>`usfmSize(repository, id)`<br>`installUsfm(repository, record, into)` |

A module eBiblia can't read is refused before anything is downloaded. The download calls return 0 for success, or -1
cancelled or refused, -2 timed out, -3 access denied, -5 an HTTP error, -10 anything else.

## Threads and errors

Any call may be made from any thread, several at once. Installing and building an index take time and run on the calling
thread, so the app calls them off the main thread; reading carries on meanwhile. A failed call throws `EbError` (Swift)
or `EbException` (Kotlin), with a status code (`EB_ERR_*`; Kotlin's `Eb.ERR_*`) and a message. A Kotlin `EbLibrary` or
`EbInstallManager` is closed once the calls running on it have finished.

## Checked

`tools/test_bindings.sh` runs the Swift tests (`EbLibraryTests`, `CEbibliaTests`) and the Kotlin tests on the Mac's JVM
(`EbLibraryTest`, `EbNativeTest`, `OkHttpFetcherTest`) against ebsword's fixture modules. `tools/run_android_tests.sh`
runs the Kotlin tests on a device or emulator.
