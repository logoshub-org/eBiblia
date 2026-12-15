# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Sorts the verses where ebtext's words and SWORD's stripped text differ (tools/parity_stripped.sh), prints the
# counts per kind with examples, and writes every difference as "kind TAB key TAB ours TAB SWORD's".
#
# usage: sort_stripped.py <module> <ours> <SWORD's> <out.tsv>

import re
import sys
import unicodedata

name, ours_path, sword_path, out_path = sys.argv[1:5]


def unescape(s):
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            n = s[i + 1]
            if n == "x":
                out.append(chr(int(s[i + 2:i + 4], 16)))
                i += 4
                continue
            out.append({"n": "\n", "t": "\t", "r": "\r", "\\": "\\"}.get(n, n))
            i += 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def sword_text(raw):
    # the probe escapes bytes; the text is UTF-8
    b = bytearray()
    i = 0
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


def norm(s):
    return " ".join(s.split())


ours = {}
order = []
for line in open(ours_path, encoding="utf-8"):
    key, text = line.rstrip("\n").split("\t")[:2]
    ours[key] = None if text == "-" else norm(unescape(text).replace("⁠", ""))
    order.append(key)
sword = {}
for line in open(sword_path, encoding="utf-8"):
    parts = line.rstrip("\n").split("\t", 2)
    if len(parts) < 3:
        continue
    key, status, text = parts
    text = "" if text == "-" or status != "0" else sword_text(text)
    sword[key] = norm(text.replace(" [] ", "").replace("\n", " "))


def letters(s):
    return "".join(c for c in s if unicodedata.category(c)[0] in "LNM")


def kind(o, s):
    if o is None:
        return "same" if s == "" else "entry not shown (empty or repeated)"
    if o == s:
        return "same"
    if s == "":
        return "SWORD empty"
    if o == "":
        return "ours empty"
    if o.lower() == s.lower():
        return "case only"
    if letters(o) == letters(s):
        return "punctuation or spacing only"
    if letters(o).lower() == letters(s).lower():
        return "case, punctuation or spacing"
    if s.endswith(o) or letters(s).endswith(letters(o)):
        return "SWORD has text before the verse"
    if s.startswith(o) or letters(s).startswith(letters(o)):
        return "SWORD has text after the verse"
    if letters(o) in letters(s):
        return "SWORD has more text"
    if letters(s) in letters(o):
        return "ours has more text"
    return "other"


counts, examples, rows = {}, {}, []
for key in order:
    o, s = ours.get(key), sword.get(key, "")
    k = kind(o, s)
    counts[k] = counts.get(k, 0) + 1
    if k != "same":
        rows.append((k, key, o if o is not None else "-", s))
        examples.setdefault(k, []).append((key, o, s))
with open(out_path, "w", encoding="utf-8") as f:
    for r in rows:
        f.write("\t".join(x.replace("\t", " ") for x in r) + "\n")
total = sum(counts.values())
differ = total - counts.get("same", 0)
print(f"{'same    ' if differ == 0 else 'DIFFER  '} {name}: {differ} of {total} verses differ")
for k, n in sorted(counts.items(), key=lambda kv: -kv[1]):
    if k == "same":
        continue
    print(f"    {n:6}  {k}")
    for key, o, s in examples[k][:2]:
        print(f"              {key}\n                ours:  {(o or '-')[:150]}\n                SWORD: {s[:150]}")
