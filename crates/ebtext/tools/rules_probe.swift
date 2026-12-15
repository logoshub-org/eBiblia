// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// ScriptureViewer's answers to the text's rules, over the encoded file `examples/decoder_parity.rs` writes: the Swift side of
// `tools/save_rules.sh`, compiled against ScriptureViewer's `ScriptureText`. Route B (eBiblia's E54) moves these rules into
// `ebtext`; this saves what the Swift answers, while it is there, for the Rust to be checked against.
//
// For each chapter or entry and option set it decodes the text with `ScriptureText(encoded:)` and prints a line
//
//     book TAB n TAB variant TAB tap TAB copy TAB highlights TAB problems TAB json TAB blocks TAB heading TAB combined TAB verses
//
// each rule's column the FNV-1a hash (64 bits, 16 hex digits) of its dump below; "none" in place of the nine when there is no
// text, "failed: …" when it does not decode. With `--full <book> <n> <variant>`, that one's dumps, each under a line
// "## <rule>".
//
// The dumps. Every line ends in "\n"; strings are escaped as `ebtext::dump` escapes them (`\\`, `\n`, `\t`, `\r`); offsets and
// lengths are UTF-16 units; `n` is the text's length in them; "the verse numbers" are every number a verse range holds (`verse`
// to `endVerse`, a bridge's every verse), each once, ascending.
//
// - tap: `tapTarget(atUTF16Offset:)` at every offset 0 ..< n. A run of offsets whose targets are equal but for the context's
//   offset is one line, "tap TAB from TAB to (exclusive) TAB target"; offsets with no target are not written. The target:
//   kind, key, the context's verse and word index ("-" for none), the context's passage ("-" for none, "=" when it is the
//   text's identity, else `identity`'s fields joined by "/"), the Strong's number (`strongs`), the morphology code (`morph`),
//   the lexical data (as the dump's `word:` attribute, without "word:"), each "-" when absent, then the attributes sorted by
//   name, "name=value" each, all TAB-separated.
// - copy: `copiedText(verse:)` for every verse number, "verse TAB v TAB copied", then for 9999, "verse TAB 9999 TAB none" when
//   nil; then `copiedText(utf16Start:length:)`, "range TAB start TAB length TAB copied", for: every line of the text (from
//   after a "\n", or 0, to the next "\n", or n, the break not included); the ranges (0, n), (-5, 10), (n - 3, 10), (5, 0); and
//   16 ranges from an LCG (UInt64, wrapping: x = x * 6364136223846793005 + 1442695040888963407, from x = n; each range takes
//   two steps, start = (x >> 33) % n after the first and length = 1 + (x >> 33) % min(n, 400) after the second), none when
//   n is 0. Copied: text TAB verses ("first-last", or "-") TAB takesInVerseNumber (1 or 0).
// - highlights: `resolve(_:)` of one list, in this order: `.verse(v)` for every verse number and for 0 and 9999, each
//   `bookmark(colour: "#3366CC")`; then, each `search`, `.range` for every word anchor's range, for (0, 1), (0, n), (n - 1, 1),
//   (n - 1, 2), (-1, 2), (0, 0), for (start - 1, 2) of every verse range, and for (p - 1, 3) and (p, 1) at each of the first
//   eight "\n" (p its offset). A line per resolved range: "hl TAB start TAB length TAB name TAB colour ('-' for none)".
// - problems: `validationProblems()`, "problem TAB p" each.
// - json: `json()`, read back with Foundation's JSONSerialization and written canonically on one line: objects with their keys
//   sorted, `{"k":v,…}`; arrays `[a,…]`; strings quoted and escaped as above (and `"` as `\"`); integers as integers; true,
//   false, null. Then "roundtrip TAB same" when `ScriptureText(json:)` of it equals the text, else "roundtrip TAB " and the
//   hash of its text dump (the identity included).
// - blocks: `ScriptureStyleSheet.classic.resolveBlocks(in:)`, a line each: "block TAB start TAB length TAB role TAB
//   sizeScale TAB bold TAB italic TAB alignment TAB firstLineIndent TAB wrapIndent TAB spaceBefore TAB spaceAfter (the role's
//   style) TAB spaceBefore TAB spaceAfter (resolved)", numbers "%.4f", booleans 1 or 0, the role and alignment by raw value.
// - heading: the text dump of `prependingHeading("  The heading \u{05D0}\u{1F600}  ")`, then of
//   `prependingHeading("Title", role: .mt1)`, then of `prependingHeading(" \n ")`.
// - combined: the text dump of `DetailContent(title: "T", sections: [("First", text), (nil, text), ("", text)]).combined`.
// - verses: `verseRange(containing:)` for every verse number, then 0 and 9999: "range TAB v TAB verse TAB start TAB length", or
//   "range TAB v TAB none".
//
// usage: rules_probe <encoded file> [--full <book> <n> <variant>]
//        rules_probe --sheet   (the classic sheet as JSON, keys sorted)

import Foundation
import ScriptureText

// MARK: The text dump (as crates/ebtext/src/dump.rs)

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

func lexical(_ d: LexicalData) -> String {
    d.strongs.map(strongs).joined(separator: ",") + ";" + d.morphology.map(morph).joined(separator: ",") + ";"
        + d.unrecognised.map(escaped).joined(separator: ",")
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
    case .word(let d): return "word:" + lexical(d)
    case .footnote(let id): return "footnote:" + escaped(id)
    case .link(let target): return "link:" + escaped(target)
    case .superscript: return "superscript"
    case .ruby(let gloss): return "ruby:" + escaped(gloss)
    }
}

func identity(_ i: PassageIdentity) -> String {
    escaped(i.work) + "\t" + escaped(i.versification) + "\t" + escaped(i.book) + "\t" + (i.chapter.map { String($0) } ?? "-")
}

func dump(_ t: ScriptureText) -> String {
    var out = "text\t" + escaped(t.text) + "\n"
    if let i = t.identity { out += "identity\t" + identity(i) + "\n" }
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

// MARK: The rules' dumps

/// Every number a verse range holds, each once, ascending.
func verseNumbers(_ t: ScriptureText) -> [Int] {
    var seen = Set<Int>()
    for v in t.verses { for n in v.verse...v.endVerse { seen.insert(n) } }
    return seen.sorted()
}

func optional(_ n: Int?) -> String { n.map { String($0) } ?? "-" }

func tapLine(_ t: TapTarget, in text: ScriptureText) -> String {
    let passage: String
    if let p = t.context.passage { passage = p == text.identity ? "=" : identity(p).replacingOccurrences(of: "\t", with: "/") } else { passage = "-" }
    var fields = [t.kind.rawValue, escaped(t.key), optional(t.context.verse), optional(t.context.wordIndex), passage,
                  t.strongs.map(strongs) ?? "-", t.morphology.map(morph) ?? "-", t.lexicalData.map(lexical) ?? "-"]
    for name in t.attributes.keys.sorted() { fields.append(escaped(name) + "=" + escaped(t.attributes[name]!)) }
    return fields.joined(separator: "\t")
}

func taps(_ text: ScriptureText) -> String {
    let n = text.text.utf16.count
    var out = ""
    var run: (from: Int, target: TapTarget)? = nil
    func close(_ to: Int) {
        if let r = run { out += "tap\t\(r.from)\t\(to)\t" + tapLine(r.target, in: text) + "\n" }
        run = nil
    }
    for offset in 0..<n {
        guard var target = text.tapTarget(atUTF16Offset: offset) else { close(offset); continue }
        target.context.offset = 0
        if let r = run, r.target == target { continue }
        close(offset)
        run = (offset, target)
    }
    close(n)
    return out
}

func copied(_ c: ScriptureText.CopiedText) -> String {
    escaped(c.text) + "\t" + (c.verses.map { "\($0.lowerBound)-\($0.upperBound)" } ?? "-") + "\t" + (c.takesInVerseNumber ? "1" : "0")
}

/// The offsets of every "\n".
func breaks(_ text: ScriptureText) -> [Int] {
    var out: [Int] = []
    var i = 0
    for u in text.text.utf16 {
        if u == 0x0A { out.append(i) }
        i += 1
    }
    return out
}

func sampledRanges(_ n: Int) -> [(Int, Int)] {
    guard n > 0 else { return [] }
    var x = UInt64(n)
    func next() -> Int {
        x = x &* 6364136223846793005 &+ 1442695040888963407
        return Int(x >> 33)
    }
    var out: [(Int, Int)] = []
    for _ in 0..<16 {
        let start = next() % n
        let length = 1 + next() % min(n, 400)
        out.append((start, length))
    }
    return out
}

func copies(_ text: ScriptureText) -> String {
    let n = text.text.utf16.count
    var out = ""
    for v in verseNumbers(text) {
        out += "verse\t\(v)\t" + (text.copiedText(verse: v).map(copied) ?? "none") + "\n"
    }
    out += "verse\t9999\t" + (text.copiedText(verse: 9999).map(copied) ?? "none") + "\n"
    var ranges: [(Int, Int)] = []
    var lineStart = 0
    for p in breaks(text) {
        ranges.append((lineStart, p - lineStart))
        lineStart = p + 1
    }
    ranges.append((lineStart, n - lineStart))
    ranges += [(0, n), (-5, 10), (n - 3, 10), (5, 0)]
    ranges += sampledRanges(n)
    for (start, length) in ranges {
        out += "range\t\(start)\t\(length)\t" + copied(text.copiedText(utf16Start: start, length: length)) + "\n"
    }
    return out
}

func highlights(_ text: ScriptureText) -> String {
    let n = text.text.utf16.count
    var list: [Highlight] = []
    for v in verseNumbers(text) + [0, 9999] { list.append(Highlight(.verse(v), style: .bookmark(colour: "#3366CC"))) }
    var ranges: [(Int, Int)] = text.words.map { ($0.start, $0.length) }
    ranges += [(0, 1), (0, n), (n - 1, 1), (n - 1, 2), (-1, 2), (0, 0)]
    ranges += text.verses.map { ($0.start - 1, 2) }
    for p in breaks(text).prefix(8) { ranges += [(p - 1, 3), (p, 1)] }
    for (start, length) in ranges { list.append(Highlight(.range(start: start, length: length), style: .search)) }
    return text.resolve(list).map { "hl\t\($0.start)\t\($0.length)\t" + escaped($0.style.name) + "\t" + ($0.style.colour.map(escaped) ?? "-") + "\n" }
        .joined()
}

func problems(_ text: ScriptureText) -> String {
    text.validationProblems().map { "problem\t" + escaped($0) + "\n" }.joined()
}

func canonical(_ value: Any) -> String {
    switch value {
    case let d as [String: Any]:
        return "{" + d.keys.sorted().map { "\"" + jsonEscaped($0) + "\":" + canonical(d[$0]!) }.joined(separator: ",") + "}"
    case let a as [Any]:
        return "[" + a.map(canonical).joined(separator: ",") + "]"
    case let s as String:
        return "\"" + jsonEscaped(s) + "\""
    case let n as NSNumber:
        if CFGetTypeID(n) == CFBooleanGetTypeID() { return n.boolValue ? "true" : "false" }
        if CFNumberIsFloatType(n) { return String(format: "%.4f", n.doubleValue) }
        return String(n.int64Value)
    case is NSNull:
        return "null"
    default:
        fatalError("JSON value \(value)")
    }
}

func jsonEscaped(_ s: String) -> String { escaped(s).replacingOccurrences(of: "\"", with: "\\\"") }

func json(_ text: ScriptureText) -> String {
    let data = try! text.json()
    var out = canonical(try! JSONSerialization.jsonObject(with: data)) + "\n"
    let back = try! ScriptureText(json: data)
    out += "roundtrip\t" + (back == text ? "same" : fnv(dump(back))) + "\n"
    return out
}

func number(_ d: Double) -> String { String(format: "%.4f", d) }

func blocks(_ text: ScriptureText) -> String {
    ScriptureStyleSheet.classic.resolveBlocks(in: text).map { b in
        let s = b.style
        let fields: [String] = ["block", String(b.start), String(b.length), b.role.rawValue, number(s.sizeScale), s.bold ? "1" : "0",
                                s.italic ? "1" : "0", s.alignment.rawValue, number(s.firstLineIndent), number(s.wrapIndent),
                                number(s.spaceBefore), number(s.spaceAfter), number(b.spaceBefore), number(b.spaceAfter)]
        return fields.joined(separator: "\t") + "\n"
    }.joined()
}

func headings(_ text: ScriptureText) -> String {
    dump(text.prependingHeading("  The heading \u{05D0}\u{1F600}  ")) + dump(text.prependingHeading("Title", role: .mt1))
        + dump(text.prependingHeading(" \n "))
}

func combined(_ text: ScriptureText) -> String {
    let detail = DetailContent(title: "T", sections: [.init(title: "First", text: text), .init(title: nil, text: text),
                                                       .init(title: "", text: text)])
    return dump(detail.combined)
}

func verseRanges(_ text: ScriptureText) -> String {
    (verseNumbers(text) + [0, 9999]).map { v in
        guard let r = text.verseRange(containing: v) else { return "range\t\(v)\tnone\n" }
        return "range\t\(v)\t\(r.verse)\t\(r.start)\t\(r.length)\n"
    }.joined()
}

let rules: [(String, (ScriptureText) -> String)] = [
    ("tap", taps), ("copy", copies), ("highlights", highlights), ("problems", problems), ("json", json), ("blocks", blocks),
    ("heading", headings), ("combined", combined), ("verses", verseRanges),
]

// MARK: Reading the encoded file

let arguments = CommandLine.arguments
if arguments.count == 2 && arguments[1] == "--sheet" {
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys, .prettyPrinted, .withoutEscapingSlashes]
    FileHandle.standardOutput.write(try! encoder.encode(ScriptureStyleSheet.classic))
    FileHandle.standardOutput.write("\n".data(using: .utf8)!)
    exit(0)
}
guard arguments.count == 2 || (arguments.count == 6 && arguments[2] == "--full"),
      let data = FileManager.default.contents(atPath: arguments[1]) else {
    FileHandle.standardError.write("usage: rules_probe <encoded file> [--full <book> <n> <variant>] | --sheet\n".data(using: .utf8)!)
    exit(2)
}
let full: (String, Int, String)? = arguments.count == 6 ? (arguments[3], Int(arguments[4])!, arguments[5]) : nil
let bytes = [UInt8](data)
var at = 0
let stdout = FileHandle.standardOutput

func line() -> String {
    var end = at
    while bytes[end] != 0x0A { end += 1 }
    let s = String(decoding: bytes[at..<end], as: UTF8.self)
    at = end + 1
    return s
}

while at < bytes.count {
    let fields = line().components(separatedBy: "\t")
    let (book, n, variant) = (fields[0], Int(fields[1])!, fields[2])
    var text: ScriptureText? = nil
    var failed: String? = nil
    if fields[3] != "none" {
        let length = Int(fields[3])!
        let run = Data(bytes[at..<at + length])
        at += length + 1
        do { text = try ScriptureText(encoded: run) } catch { failed = "failed: \(error)" }
    }
    var out = ""
    if let (b, c, v) = full {
        guard b == book && c == n && v == variant else { continue }
        if let text {
            for (name, rule) in rules { out += "## \(name)\n" + rule(text) }
        } else {
            out = (failed ?? "none") + "\n"
        }
    } else {
        out = book + "\t" + String(n) + "\t" + variant + "\t"
        if let text {
            out += rules.map { fnv($0.1(text)) }.joined(separator: "\t")
        } else {
            out += failed ?? "none"
        }
        out += "\n"
    }
    stdout.write(out.data(using: .utf8)!)
}
