# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# One module: ebsearch against SWORD's search without an index (tools/parity_search.sh). Chooses
# queries from the module's own text (SWORD's stripped text): words of several frequencies, two words together, either
# of two words, a phrase, a word's start (the Fuzzy switch), Strong's numbers, and some in a part of the Bible; writes
# each in ebsearch's syntax (src/query.rs) and as SWORD's own search types for SWORD; runs
# both; and sorts every verse that one finds and the other does not:
#
#   inside a longer word        SWORD's searches match within words ("love" in "beloved"); the index matches words
#   a word's start              the same for the Fuzzy switch: SWORD finds the letters anywhere in a word
#   texts differ (§10b)         the verse's words differ between the reader's text and SWORD's stripped text
#                               (SWORD-FORMAT.md §10b: headings, titles, notes, quotation marks, SWORD's quirks)
#   entry shown once            a repeated or linked entry: one hit, at its first verse
#   accents and points          the index folds them; SWORD's search does not
#   in a heading                SWORD's search reads the headings in a verse's entry; the index does not
#   a Strong's number written another way (G0025): the index keys numbers without leading zeros; SWORD matches text
#   SWORD's search misses it    the words are in SWORD's own text, but its search does not find them
#   in a note                   SWORD's search without an index reads the notes' text; the index (as the reader's own
#                               index, and as CLucene's count on the device) does not
#   other                       to look at
#
# usage: compare_search.py <module> <ours: the search example> <root> <conf> <index folder>
#        <probe> <ours: verses> <SWORD: stripped> <out.tsv> [KJV]

import collections
import subprocess
import sys
import unicodedata

module, ours_bin, root, conf, index_dir, probe, ours_verses, sword_stripped, out_path = sys.argv[1:10]
device_kjv = len(sys.argv) > 10 and sys.argv[10] == "KJV"
quick = len(sys.argv) > 10 and sys.argv[10] == "quick"


def unescape(raw):
    b, i = bytearray(), 0
    while i < len(raw):
        if raw[i] == "\\" and i + 1 < len(raw):
            n = raw[i + 1]
            if n == "x":
                b.append(int(raw[i + 2:i + 4], 16))
                i += 4
                continue
            b.extend({"n": b"\n", "t": b"\t", "r": b"\r", "\\": b"\\"}.get(n, n.encode()))
            i += 2
            continue
        b.extend(raw[i].encode())
        i += 1
    return b.decode("utf-8", "replace")


def fold(s):
    return "".join(c for c in unicodedata.normalize("NFD", s) if not unicodedata.combining(c)).lower().replace("\u2019", "'")


def is_edge(c):
    return unicodedata.category(c)[0] in "PS" or unicodedata.category(c) == "Cf"


def words(text):
    out = []
    for raw in text.replace("־", " ").replace("—", " ").replace("–", " ").split():
        w = raw.strip("".join(c for c in raw if is_edge(c)))
        if w:
            out.append(fold(w))
    return out


ours_text, sword_text, note_text, title_text, heading_text, order = {}, {}, {}, {}, {}, []
for line in open(ours_verses, encoding="utf-8"):
    key, text, notes, title, heading = (line.rstrip("\n").split("\t") + ["", "", ""])[:5]
    ours_text[key] = None if text == "-" else unescape(text)
    note_text[key] = unescape(notes)
    title_text[key] = unescape(title)
    heading_text[key] = unescape(heading)
    order.append(key)
for line in open(sword_stripped, encoding="utf-8"):
    parts = line.rstrip("\n").split("\t", 2)
    if len(parts) == 3:
        sword_text[parts[0]] = "" if parts[1] != "0" or parts[2] == "-" else unescape(parts[2]).replace(" [] ", " ")
position = {k: i for i, k in enumerate(order)}

# the vocabulary: SWORD's words, by how many verses have them
freq = collections.Counter()
originals = {}
for key in order:
    seen = set()
    for raw in sword_text.get(key, "").split():
        w = raw.strip("".join(c for c in raw if is_edge(c)))
        if len(w) >= 3 and any(c.isalpha() for c in w) and "*" not in w and "|" not in w and "\\" not in w:
            f = fold(w)
            if f not in seen:
                seen.add(f)
                freq[f] += 1
                originals.setdefault(f, w)
ranked = [w for w, _ in freq.most_common()]

queries = []   # (label, ours query, [(SWORD type, scope, term)], match kind)
def pick(rank):
    return originals[ranked[rank]] if rank < len(ranked) else None

for rank in ((30, 300, 3000) if len(sys.argv) > 10 and sys.argv[10] == "quick" else (3, 10, 30, 100, 300, 1000, 3000)):
    w = pick(rank)
    if w:
        queries.append((f"word {w}", w, [(-2, "", w)], "word"))
a, b = pick(40), pick(200)
if a and b:
    queries.append((f"all {a} {b}", f"{a} && {b}", [(-2, "", f"{a} {b}")], "word"))
    queries.append((f"any {a} {b}", f"{a} || {b}", [(-2, "", a), (-2, "", b)], "any"))
for k in (1000, 9000, 20000):
    if k < len(order):
        ws = [w for w in sword_text.get(order[k], "").split() if not any(is_edge(c) for c in w)][2:5]
        if len(ws) == 3:
            phrase = " ".join(ws)
            queries.append((f"phrase {phrase}", f'"{phrase}"', [(-1, "", phrase)], "phrase"))
w = pick(100)
if w and len(w) > 5:
    stem = w[:4]
    queries.append((f"start {stem}*", f"{stem}*", [(-2, "", stem)], "start"))
w = pick(30)
if w:
    queries.append((f"ot {w}", f"[ot] {w}", [(-2, "Gen-Mal", w)], "word"))
    queries.append((f"nt {w}", f"[nt] {w}", [(-2, "Matt-Rev", w)], "word"))
    queries.append((f"book {w}", f"[Ps] {w}", [(-2, "Ps", w)], "word"))
for number in ("G25", "G26", "G3056", "G2316", "H430", "H3068", "H1254"):
    if number.startswith("H"):
        zero = "H0" + number[1:]
        ours_q = f"lemma:{number}"
        sword_q = [(-3, "", f"Word//Lemma./{number}/"), (-3, "", f"Word//Lemma./{zero}/")]
    else:
        ours_q = f"lemma:{number}"
        sword_q = [(-3, "", f"Word//Lemma./{number}/")]
    queries.append((f"strongs {number}", ours_q, sword_q, "strongs"))
if device_kjv:
    for q in ("beginning", "Melchizedek", "faith || hope || love"):
        queries.append((f"device {q}", q, [(-2, "", w) for w in q.split(" || ")], "any" if " " in q else "word"))

if quick:
    keep = {"word", "all", "any", "phrase", "start", "strongs"}
    chosen, seen = [], collections.Counter()
    limits = {"word": 3, "all": 1, "any": 1, "phrase": 1, "start": 1, "strongs": 2}
    for q in queries:
        group = q[0].split()[0]
        if group in limits and seen[group] < limits[group] and not (group == "word" and q[0].split()[1] in ()):
            seen[group] += 1
            chosen.append(q)
    queries = chosen

# ours
run = subprocess.run([ours_bin, root, conf, index_dir], input="\n".join(q[1] for q in queries) + "\n",
                     capture_output=True, text=True, check=True)
ours_hits, current = {}, None
for line in run.stdout.splitlines():
    if line.startswith("query "):
        current = line[6:line.rindex(": ")]
        ours_hits[current] = []
    elif current is not None and not line.startswith(("did you mean: ", "  ")):   # what it says when it finds none
        ours_hits[current].append(line)
# SWORD
lines = [f"{t}\t{scope}\t{term}" for q in queries for (t, scope, term) in q[2]]
run = subprocess.run([probe, "search", root, module], input="\n".join(lines) + "\n", capture_output=True, text=True)
sword_hits, current = {}, None
for line in run.stdout.splitlines():
    if line.startswith("search\t"):
        current = line[7:]
        sword_hits[current] = []
    elif line.startswith("hit\t") and current is not None:
        ref = line[4:]
        parts = ref.split(".")
        if len(parts) == 3:
            sword_hits[current].append(f"{parts[0]} {parts[1]}:{parts[2]}")


def classify(key, terms, kind, found_by, title_keys):
    o, s = ours_text.get(key), sword_text.get(key, "")
    if found_by == "SWORD" and key in title_keys:
        return "found as the psalm's title"
    if found_by == "SWORD" and o is None:
        return "entry shown once"
    every = any if kind == "any" else all
    ow, sw = words(o or ""), words(s)
    if kind == "strongs":
        if found_by == "ours":
            return "a Strong's number written another way (G0025): found by the index only"
        return "texts differ (§10b)" if o is None else "other"
    folded_terms = [fold(t) for t in terms]
    if found_by == "SWORD":
        if kind == "start":
            return "a word's start (SWORD anywhere in a word)"
        if every(any(t in w for w in sw) for t in folded_terms) and not every(t in ow for t in folded_terms):
            if every(any(t in w for w in ow) for t in folded_terms):
                return "inside a longer word"
            return "texts differ (§10b)"
        if every(any(t in w for w in ow + words(title_text.get(key, ""))) for t in folded_terms) and title_text.get(key):
            return "inside a longer word (in the psalm's title)"
        if every(any(t in w for w in ow + words(note_text.get(key, ""))) for t in folded_terms):
            return "in a note (SWORD's search reads notes)"
        if every(any(t in w for w in ow + words(heading_text.get(key, "")) + words(note_text.get(key, ""))) for t in folded_terms):
            return "in a heading (SWORD's search reads them; not indexed)"
        return "other"
    # found by ours only
    raw_words = [w.strip("".join(c for c in w if is_edge(c))).lower()
                 for w in (s or "").replace("\u05be", " ").replace("\u2014", " ").replace("\u2013", " ").split()]
    def same(t, w, folded):
        a, b = (fold(t), fold(w)) if folded else (t.lower(), w)
        return b.startswith(a) if kind == "start" else a == b
    if every(any(same(t, w, True) for w in raw_words) for t in terms) and \
            not every(any(same(t, w, False) for w in raw_words) for t in terms):
        return "accents and points"
    if s and every(t.lower() in s.lower() for t in terms):
        return "SWORD's search misses it (the words are in its text)"
    if s == "" or not every(any(t in w for w in sw) for t in folded_terms):
        raw_sword = (s or "").lower()
        if every(t in fold(raw_sword) for t in folded_terms) and not every(t.lower() in raw_sword for t in terms):
            return "accents and points"
        return "texts differ (§10b)"
    return "other"


counts = collections.Counter()
rows = []
total_ours = total_sword = 0
report = []
for label, ours_q, sword_q, kind in queries:
    o = [h for h in ours_hits.get(ours_q, []) if not h.endswith(" title")]
    title_keys = {h[: -len(" title")] for h in ours_hits.get(ours_q, []) if h.endswith(" title")}
    titles = len(ours_hits.get(ours_q, [])) - len(o)
    s = []
    for t, scope, term in sword_q:
        s.extend(sword_hits.get(f"{t}\t{scope}\t{term}", []))
    o_set, s_set = set(o), set(s)
    total_ours += len(o_set)
    total_sword += len(s_set)
    terms = ours_q.split("] ", 1)[-1].replace("&&", " ").replace("||", " ").replace('"', " ").replace("*", " ").split()
    terms = [t for t in terms if not t.startswith(("(", "lemma:")) and not t.endswith(")")]
    if kind == "phrase":
        terms = [" ".join(terms)]
    found = collections.Counter()
    for key, who in [(k, "SWORD") for k in s_set - o_set] + [(k, "ours") for k in o_set - s_set]:
        if kind == "phrase":
            phrase = fold(" ".join(terms))
            if who == "SWORD" and phrase in fold(" ".join(sword_text.get(key, "").split())):
                whole = f" {phrase} " in " " + " ".join(words(ours_text.get(key) or "")) + " "
                why = "other" if whole else "inside a longer word"
            elif who == "SWORD" and phrase in " ".join(words(heading_text.get(key, "") + " " + (ours_text.get(key) or ""))):
                why = "in a heading (SWORD's search reads them; not indexed)"
            else:
                why = "texts differ (§10b)" if (ours_text.get(key) or "") != sword_text.get(key, "") else "other"
            if who == "SWORD" and ours_text.get(key) is None:
                why = "entry shown once"
        else:
            why = classify(key, terms, kind, who, title_keys)
        found[f"{who} only: {why}"] += 1
        counts[f"{who} only: {why}"] += 1
        rows.append((label, who, why, key, ours_text.get(key) or "-", sword_text.get(key, "")))
    line = f"    {label}: ours {len(o_set)}" + (f" (+{titles} titles)" if titles else "") + f", SWORD {len(s_set)}"
    if found:
        line += "; " + ", ".join(f"{n} {k}" for k, n in found.most_common())
    report.append(line)
with open(out_path, "w", encoding="utf-8") as f:
    for r in rows:
        f.write("\t".join(x.replace("\t", " ").replace("\n", " ") for x in r) + "\n")
others = sum(n for k, n in counts.items() if k.endswith(": other"))
print(f"{'same    ' if not rows else ('OTHER   ' if others else 'sorted  ')} {module}: {len(queries)} queries, "
      f"ours {total_ours} hits, SWORD {total_sword}; {len(rows)} differ" + (f", {others} to look at" if others else ""))
for line in report:
    print(line)
