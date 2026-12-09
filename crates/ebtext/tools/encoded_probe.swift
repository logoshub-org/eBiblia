// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// Both sides of `tools/parity_encoded.sh`, compiled twice:
//
// - With `-D ORACLE`, against ScriptureViewer 0.3.3 (the last release with parsers): reads the raw entries
//   `examples/encoded_parity.rs` wrote and parses and presents them as the apps did with 0.3.3, for each of the four option
//   sets: a Bible's or commentary's chapter through `ScriptureModuleSource.chapter` and `ScriptureModuleSource.presentation`
//   (the reader), and its first verse through `ScriptureModuleSource.verse` (the unlock screen's quote), a dictionary's entry as
//   `EBStudyResolver.parse` (the study pages), a USFM Bible's chapter through
//   `USFMBible` (`--usfm`, which also writes the Bible's description: versification, features, book files).
// - Without it, against the working copy's `ScriptureText` (0.4.0): reads the encoded file `encoded_parity` wrote and decodes
//   each text with `ScriptureText(encoded:)`.
//
// Either prints a line per chapter or entry and option set, "book TAB n TAB variant TAB hash", the hash (FNV-1a) of the text's
// dump (every field of the model, its identity included), or "none"; the two outputs must be the same. With
// `--full <book> <n> <variant>`, that one's dump.
//
// usage: encoded_probe <raw entries | encoded file> [--full <book> <n> <variant>]
//        encoded_probe --usfm <folder> <description out> [--full <book> <n> <variant>]   (the oracle)

import Foundation
import ScriptureText
#if ORACLE
import ScriptureTextGBF
import ScriptureTextOSIS
import ScriptureTextPlain
import ScriptureTextSource
import ScriptureTextTEI
import ScriptureTextThML
import ScriptureTextUSFM
#endif

// MARK: The dump (every field of the model)

func escaped(_ s: String) -> String {
    var out = ""
    for u in s.unicodeScalars {
        switch u {
        case "\\": out += "\\\\"
        case "\n": out += "\\n"
        case "\t": out += "\\t"
        case "\r": out += "\\r"
        default: out.unicodeScalars.append(u)
        }
    }
    return out
}

func strongs(_ n: StrongsNumber) -> String {
    let language: String
    switch n.language {
    case .hebrew?: language = "H"
    case .greek?: language = "G"
    case nil: language = "?"
    }
    return language + String(n.number) + "/" + (n.suffix ?? "")
}

func morph(_ m: MorphologyCode) -> String {
    let scheme: String
    if case .other(let name) = m.scheme { scheme = "other(" + escaped(name) + ")" } else { scheme = m.scheme.name }
    return scheme + "|" + escaped(m.code) + "|" + (m.language.map(escaped) ?? "-")
}

func attribute(_ a: ScriptureText.Attribute) -> String {
    switch a {
    case .block(let role): return "block:" + role.rawValue
    case .verseNumber(let n): return "verseNumber:" + String(n)
    case .redLetter: return "redLetter"
    case .small: return "small"
    case .bold: return "bold"
    case .italic: return "italic"
    case .divineName: return "divineName"
    case .strongs(let n): return "strongs:" + strongs(n)
    case .morph(let m): return "morph:" + morph(m)
    case .word(let d):
        return "word:" + d.strongs.map(strongs).joined(separator: ",") + ";" + d.morphology.map(morph).joined(separator: ",")
            + ";" + d.unrecognised.map(escaped).joined(separator: ",")
    case .footnote(let id): return "footnote:" + escaped(id)
    case .link(let target): return "link:" + escaped(target)
    }
}

func dump(_ t: ScriptureText) -> String {
    var out = "text\t" + escaped(t.text) + "\n"
    if let i = t.identity {
        out += "identity\t" + escaped(i.work) + "\t" + escaped(i.versification) + "\t" + escaped(i.book) + "\t"
            + (i.chapter.map { String($0) } ?? "-") + "\n"
    }
    for s in t.spans { out += "span\t\(s.start)\t\(s.length)\t" + attribute(s.attribute) + "\n" }
    for v in t.verses {
        out += "verse\t\(v.verse)\t\(v.start)\t\(v.length)\t" + (v.lastVerse.map { String($0) } ?? "") + "\t"
            + (v.label.map { "=" + escaped($0) } ?? "") + "\n"
    }
    for w in t.words { out += "word\t\(w.verse)\t\(w.index)\t\(w.start)\t\(w.length)\n" }
    for n in t.notes {
        out += "note\t" + (n.kind == .crossReference ? "crossReference" : "footnote") + "\t" + escaped(n.id) + "\t" + escaped(n.text)
        for r in n.references { out += "\t" + escaped(r) }
        out += "\n"
    }
    return out
}

func fnv(_ s: String) -> String {
    var hash: UInt64 = 0xcbf29ce484222325
    for b in s.utf8 {
        hash ^= UInt64(b)
        hash = hash &* 0x100000001b3
    }
    let hex = String(hash, radix: 16)
    return String(repeating: "0", count: 16 - hex.count) + hex
}

// MARK: Output

let arguments = CommandLine.arguments
var full: (String, Int, String)? = nil
if let at = arguments.firstIndex(of: "--full"), arguments.count == at + 4 {
    full = (arguments[at + 1], Int(arguments[at + 2])!, arguments[at + 3])
}
var output = ""

/// One chapter's or entry's text for one option set.
func emit(_ book: String, _ n: Int, _ variant: String, _ text: ScriptureText?) {
    if let (b, c, v) = full {
        if b == book && c == n && v == variant { output += text.map(dump) ?? "none\n" }
        return
    }
    output += book + "\t" + String(n) + "\t" + variant + "\t" + (text.map { fnv(dump($0)) } ?? "none") + "\n"
}

func finish() -> Never {
    FileHandle.standardOutput.write(output.data(using: .utf8)!)
    exit(0)
}

/// A file read as lines and byte runs.
struct Bytes {
    let bytes: [UInt8]
    var at = 0

    init(_ path: String) {
        guard let data = FileManager.default.contents(atPath: path) else {
            FileHandle.standardError.write("cannot read \(path)\n".data(using: .utf8)!)
            exit(2)
        }
        bytes = [UInt8](data)
    }

    var done: Bool { at >= bytes.count }

    mutating func line() -> String {
        var end = at
        while bytes[end] != 0x0A { end += 1 }
        let s = String(decoding: bytes[at..<end], as: UTF8.self)
        at = end + 1
        return s
    }

    mutating func take(_ length: Int) -> [UInt8] {
        let run = Array(bytes[at..<at + length])
        at += length + 1
        return run
    }
}

#if ORACLE

// MARK: The oracle: ScriptureViewer 0.3.3 as the apps used it

/// The reader's options from the library's bits (`ebtext::present::option`).
func display(_ bits: Int) -> ScriptureDisplayOptions {
    var d = ScriptureDisplayOptions()
    d.headings = bits & 1 != 0
    d.footnotes = bits & 2 != 0
    d.crossReferences = bits & 4 != 0
    d.strongs = bits & 8 != 0
    d.morph = bits & 16 != 0
    d.redLetter = bits & 32 != 0
    d.versePerLine = bits & 64 != 0
    d.greekAccents = bits & 128 != 0
    d.hebrewPoints = bits & 256 != 0
    d.hebrewCantillation = bits & 512 != 0
    return d
}

/// The option sets, as `encoded_parity`'s `VARIANTS`.
let variants: [(String, ScriptureDisplayOptions)] = [
    ("defaults", display(1 | 2 | 4 | 32 | 128 | 256 | 512)),
    ("all", display(0x3FF)),
    ("marks", display(0x3FF & ~(128 | 256 | 512))),
    ("none", display(0)),
]

final class Reader: RawChapterReading {
    var facts: ScriptureModuleFacts
    var chapter: RawChapter?

    init(facts: ScriptureModuleFacts) { self.facts = facts }

    func facts(forModule name: String) -> ScriptureModuleFacts? { facts }
    func rawChapter(forModule name: String, reference: String) -> RawChapter? { chapter }
    func plainChapter(forModule name: String, reference: String) -> RawChapter? { nil }
}

func describe(_ r: VerseReference) -> String {
    r.book + " " + String(r.chapter) + ":" + String(r.verse) + (r.part ?? "")
}

if arguments.count >= 4 && arguments[1] == "--usfm" {
    guard let bible = try? USFMBible(folder: URL(fileURLWithPath: arguments[2])) else {
        FileHandle.standardError.write("no books\n".data(using: .utf8)!)
        exit(3)
    }
    if full == nil {
        var d = ""
        let source: String
        switch bible.versificationSource {
        case .settings: source = "settings"
        case .vrsFile(let file): source = "vrsFile:" + file
        case .bestFit: source = "bestFit"
        case .host: source = "chosen"
        }
        let v = bible.versification
        d += "versification\t" + v.name + "\t" + source + "\n"
        for b in v.books {
            d += "book\t" + b.osisID + "\t" + b.name + "\t" + b.testament.rawValue + "\t"
                + b.versesPerChapter.map { String($0) }.joined(separator: ",") + "\n"
        }
        for m in v.mappings { d += "mapping\t" + describe(m.here) + "\t" + describe(m.original) + "\t" + String(m.count) + "\n" }
        for r in v.excludedVerses { d += "excluded\t" + describe(r) + "\n" }
        let f = bible.features()
        d += "features\t" + [f.headings, f.footnotes, f.crossReferences, f.redLetter, f.strongs, f.morphology]
            .map { $0 ? "1" : "0" }.joined(separator: " ") + "\n"
        for file in bible.books {
            d += "file\t" + file.code + "\t" + file.osisID + "\t" + file.name + "\t" + (file.shortName ?? "-") + "\t"
                + (file.longName ?? "-") + "\t" + (file.abbreviation ?? "-") + "\t"
                + file.chapters.map { String($0) }.joined(separator: ",") + "\n"
        }
        try! d.write(toFile: arguments[3], atomically: true, encoding: .utf8)
    }
    for file in bible.books {
        for chapter in file.chapters {
            if let (b, c, _) = full, b != file.osisID || c != chapter { continue }
            let parsed = bible.chapter(book: file.osisID, chapter: chapter)
            for (name, shown) in variants {
                emit(file.osisID, chapter, name, parsed?.present(bible.presentation(for: shown)))
            }
        }
    }
    finish()
}

var raw = Bytes(arguments[1])
let header = raw.line().components(separatedBy: "\t")
let name = header[1]
var facts = ScriptureModuleFacts(name: name, sourceType: ScriptureSourceType.from(conf: header[2].isEmpty ? nil : header[2]),
                                 versification: header[5])
facts.osisQToTick = header[3] == "1"
facts.declaresGreekAccents = header[6] == "1"
facts.declaresHebrewPoints = header[7] == "1"
facts.declaresCantillation = header[8] == "1"
let kind = header[4]
let reader = Reader(facts: facts)
let source = ScriptureModuleSource(reader: reader)

/// An entry as the study pages parse and present it (PocketSword's `EBStudyResolver.parse`, the dictionary profile), for the
/// reader's options `shown` (the apps passed every option off).
func studyEntry(_ raw: String, _ shown: ScriptureDisplayOptions) -> ScriptureText {
    let options = ScriptureModuleSource.parserOptions(facts: facts)
    let presentation = ScriptureModuleSource.presentation(facts: facts, display: shown)
    switch facts.sourceType {
    case .tei: return TEIParser(options: TEIParser.Options(module: name)).parse(raw).present(Presentation())
    case .osis:
        return OSISParser(options: options, profile: .dictionary).parse([OSISParser.VerseEntry(verse: 0, osis: raw)]).present(presentation)
    case .plain: return PlainTextParser(profile: .dictionary).parse(raw).full
    case .thml: return ThMLParser(options: ThMLParser.Options(module: name), profile: .dictionary).parse(raw).present(Presentation())
    case .gbf: return GBFParser(options: options, profile: .dictionary).parse(raw).present(presentation)
    }
}

while !raw.done {
    let fields = raw.line().components(separatedBy: "\t")
    let book = fields[1]
    let chapter = Int(fields[2])!
    let count = Int(fields[3])!
    var entries: [ChapterEntries.Entry] = []
    for _ in 0..<count {
        let e = raw.line().components(separatedBy: "\t")
        let length = Int(e[1])!
        entries.append(ChapterEntries.Entry(verse: Int(e[0])!, text: String(decoding: raw.take(length), as: UTF8.self)))
    }
    if let (b, c, _) = full, b != book || c != chapter { continue }
    if kind == "dictionary" {
        for (variant, shown) in variants { emit(book, chapter, variant, studyEntry(entries[0].text, shown)) }
    } else {
        reader.chapter = RawChapter(book: book, chapter: chapter, entries: entries)
        let reference = book + " " + String(chapter)
        let parsed = source.chapter(module: name, reference: reference, commentary: kind == "commentary")
        for (variant, shown) in variants {
            emit(book, chapter, variant, parsed?.present(ScriptureModuleSource.presentation(facts: facts, display: shown)))
        }
        // the chapter's first verse quoted, as the unlock screen quoted it
        let first = entries.first { $0.verse >= 1 }?.verse
        for (variant, shown) in variants {
            emit(book, chapter, "quote-" + variant, first.flatMap { source.verse(module: name, chapterReference: reference, verse: $0, display: shown) })
        }
    }
}
finish()

#else

// MARK: The decoder: ScriptureViewer 0.4.0 reading the library's encoded text

var encoded = Bytes(arguments[1])
while !encoded.done {
    let fields = encoded.line().components(separatedBy: "\t")
    let (book, n, variant) = (fields[0], Int(fields[1])!, fields[2])
    if fields[3] == "none" {
        emit(book, n, variant, nil)
        continue
    }
    let bytes = encoded.take(Int(fields[3])!)
    if let (b, c, _) = full, b != book || c != n { continue }
    do {
        emit(book, n, variant, try ScriptureText(encoded: Data(bytes)))
    } catch {
        output += book + "\t" + String(n) + "\t" + variant + "\tfailed: \(error)\n"
    }
}
finish()

#endif
