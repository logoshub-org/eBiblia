// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// ScriptureViewer's side of `tools/parity_decoder.sh`, compiled against ScriptureViewer's `ScriptureText` (its decoder):
// reads the encoded file `examples/decoder_parity.rs` wrote, decodes each text with `ScriptureText(encoded:)`, and prints
// what `decoder_parity` prints, a line per chapter or entry and option set, "book TAB n TAB variant TAB hash", the hash
// (FNV-1a) of the decoded text written as `ebtext::dump::text` writes it (every field, its identity included), or "none".
// With `--full <book> <n> <variant>`, that one's dump.
//
// usage: decoder_probe <encoded file> [--full <book> <n> <variant>]

import Foundation
import ScriptureText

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
    case .superscript: return "superscript"
    case .ruby(let gloss): return "ruby:" + escaped(gloss)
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

// MARK: Reading the encoded file

let arguments = CommandLine.arguments
guard arguments.count == 2 || (arguments.count == 6 && arguments[2] == "--full"),
      let data = FileManager.default.contents(atPath: arguments[1]) else {
    FileHandle.standardError.write("usage: decoder_probe <encoded file> [--full <book> <n> <variant>]\n".data(using: .utf8)!)
    exit(2)
}
let full: (String, Int, String)? = arguments.count == 6 ? (arguments[3], Int(arguments[4])!, arguments[5]) : nil
let bytes = [UInt8](data)
var at = 0
var output = ""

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
    if let (b, c, v) = full {
        if b == book && c == n && v == variant { output += failed.map { $0 + "\n" } ?? text.map(dump) ?? "none\n" }
        continue
    }
    output += book + "\t" + String(n) + "\t" + variant + "\t" + (failed ?? text.map { fnv(dump($0)) } ?? "none") + "\n"
}
FileHandle.standardOutput.write(output.data(using: .utf8)!)
