// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// ScriptureViewer's own reading of a module, for comparing with ebtext (tools/parity_text.sh): compiled with
// ScriptureViewer's portable targets, unchanged. Reads the raw entries `text_parity` wrote and parses them as the apps do:
// a Bible's or commentary's chapter through ScriptureViewer's `ScriptureModuleSource.chapter` (with a `RawChapterReading`
// that hands back those entries), a dictionary's entry as PocketSword's study pages call the parsers
// (`EBStudyResolver.parse`). Prints what `text_parity` prints: a line per chapter or entry with the hash (FNV-1a) of the
// text parsed once and presented two ways, written as ebtext::dump writes it; with `--full <book> <chapter>`, the dump;
// with `--dumps`, every dump, each after a line "== book chapter" (the fixtures' expected readings, tools/make_fixtures.sh).
//
// With `--usfm <folder>`, the same for a USFM Bible, read by ScriptureViewer's `USFMBible`.
//
// usage: text_probe <raw entries> [--full <book> <chapter> | --dumps]
//        text_probe --usfm <folder> [--full <OSIS book> <chapter>]

import Foundation
import ScriptureText
import ScriptureTextGBF
import ScriptureTextOSIS
import ScriptureTextPlain
import ScriptureTextSource
import ScriptureTextTEI
import ScriptureTextThML
import ScriptureTextUSFM

// MARK: The dump (as crates/ebtext/src/dump.rs)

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

func gateName(_ k: GateKind) -> String {
    switch k {
    case .heading: return "heading"
    case .strongsMarker: return "strongsMarker"
    case .morphMarker: return "morphMarker"
    case .footnoteMarker: return "footnoteMarker"
    case .crossReferenceMarker: return "crossReferenceMarker"
    case .withoutHeadings: return "withoutHeadings"
    case .withoutFootnotes: return "withoutFootnotes"
    case .withoutCrossReferences: return "withoutCrossReferences"
    }
}

func dump(_ p: ParsedText) -> String {
    var out = dump(p.full)
    for g in p.gates { out += "gate\t\(g.start)\t\(g.length)\t" + gateName(g.kind) + "\n" }
    out += "breaks\t" + p.verseBreaks.map { String($0) }.joined(separator: ",") + "\n"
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

// MARK: The reader

final class Reader: RawChapterReading {
    var facts: ScriptureModuleFacts
    var chapter: RawChapter?

    init(facts: ScriptureModuleFacts) { self.facts = facts }

    func facts(forModule name: String) -> ScriptureModuleFacts? { facts }
    func rawChapter(forModule name: String, reference: String) -> RawChapter? { chapter }
    func plainChapter(forModule name: String, reference: String) -> RawChapter? { nil }
}

// MARK: A USFM Bible

// `--usfm <folder> [--full <OSIS book> <chapter>]`: every chapter of the Bible in the folder, as ScriptureViewer's
// `USFMBible` reads it (the books in its order, each book's chapters in the file's order).
if CommandLine.arguments.count >= 3 && CommandLine.arguments[1] == "--usfm" {
    let args = CommandLine.arguments
    let full: (String, Int)? = args.count == 6 ? (args[4], Int(args[5])!) : nil
    var words = Presentation()
    words.headings = false
    words.footnotes = false
    words.crossReferences = false
    guard let bible = try? USFMBible(folder: URL(fileURLWithPath: args[2])) else {
        FileHandle.standardError.write("no books\n".data(using: .utf8)!)
        exit(3)
    }
    var output = ""
    for file in bible.books {
        for chapter in file.chapters {
            if let (b, c) = full, b != file.osisID || c != chapter { continue }
            var text = "none\n"
            if let parsed = bible.chapter(book: file.osisID, chapter: chapter) {
                let parsedText: String = dump(parsed)
                let shownText: String = dump(parsed.present(Presentation()))
                let wordsText: String = dump(parsed.present(words))
                text = "parsed\n" + parsedText + "shown\n" + shownText + "words\n" + wordsText
            }
            output += full != nil ? text : file.osisID + "\t" + String(chapter) + "\t" + fnv(text) + "\n"
        }
    }
    FileHandle.standardOutput.write(output.data(using: .utf8)!)
    exit(0)
}

// MARK: Reading the entries

let arguments = CommandLine.arguments
guard arguments.count == 2 || arguments.count == 5 || (arguments.count == 3 && arguments[2] == "--dumps"),
      let data = FileManager.default.contents(atPath: arguments[1]) else {
    FileHandle.standardError.write("usage: text_probe <raw entries> [--full <book> <chapter> | --dumps]\n".data(using: .utf8)!)
    exit(2)
}
let full: (String, Int)? = arguments.count == 5 ? (arguments[3], Int(arguments[4])!) : nil
let dumps = arguments.count == 3
let bytes = [UInt8](data)
var at = 0

func line() -> String {
    var end = at
    while bytes[end] != 0x0A { end += 1 }
    let s = String(decoding: bytes[at..<end], as: UTF8.self)
    at = end + 1
    return s
}

let header = line().components(separatedBy: "\t")
let name = header[1]
var facts = ScriptureModuleFacts(name: name, sourceType: ScriptureSourceType.from(conf: header[2].isEmpty ? nil : header[2]))
facts.osisQToTick = header[3] == "1"
let kind = header[4]
let reader = Reader(facts: facts)
let source = ScriptureModuleSource(reader: reader)
var plain = Presentation()
plain.headings = false
plain.footnotes = false
plain.crossReferences = false
// the study pages' presentation of an OSIS or GBF entry: the display options all off, accents and points kept
let displayDefaults = Presentation(display: ScriptureDisplayOptions(), transforms: TextTransforms())

/// An entry as PocketSword's study pages parse it (EBStudyResolver.parse, with the dictionary profile).
func parseEntry(_ raw: String) -> (ParsedText, Presentation) {
    let options = ScriptureModuleSource.parserOptions(facts: facts)
    switch facts.sourceType {
    case .tei: return (TEIParser(options: TEIParser.Options(module: name)).parse(raw), Presentation())
    case .osis:
        return (OSISParser(options: options, profile: .dictionary).parse([OSISParser.VerseEntry(verse: 0, osis: raw)]), displayDefaults)
    case .plain: return (PlainTextParser(profile: .dictionary).parse(raw), Presentation())
    case .thml: return (ThMLParser(options: ThMLParser.Options(module: name), profile: .dictionary).parse(raw), Presentation())
    case .gbf: return (GBFParser(options: options, profile: .dictionary).parse(raw), displayDefaults)
    }
}

func dumped(_ parsed: ParsedText?, _ shown: Presentation) -> String {
    guard let parsed else { return "none\n" }
    return "parsed\n" + dump(parsed) + "shown\n" + dump(parsed.present(shown)) + "words\n" + dump(parsed.present(plain))
}

var output = ""
while at < bytes.count {
    let fields = line().components(separatedBy: "\t")
    let book = fields[1]
    let chapter = Int(fields[2])!
    let count = Int(fields[3])!
    var entries: [ChapterEntries.Entry] = []
    for _ in 0..<count {
        let e = line().components(separatedBy: "\t")
        let length = Int(e[1])!
        entries.append(ChapterEntries.Entry(verse: Int(e[0])!, text: String(decoding: bytes[at..<at + length], as: UTF8.self)))
        at += length + 1
    }
    if let (b, c) = full, b != book || c != chapter { continue }
    let text: String
    if kind == "dictionary" {
        let (parsed, shown) = parseEntry(entries[0].text)
        text = dumped(parsed, shown)
    } else {
        reader.chapter = RawChapter(book: book, chapter: chapter, entries: entries)
        text = dumped(source.chapter(module: name, reference: book + " " + String(chapter), commentary: kind == "commentary"),
                      Presentation())
    }
    if dumps {
        output += "== " + book + " " + String(chapter) + "\n" + text
    } else if full != nil {
        output += text
    } else {
        output += book + "\t" + String(chapter) + "\t" + fnv(text) + "\n"
    }
}
FileHandle.standardOutput.write(output.data(using: .utf8)!)
