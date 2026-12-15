#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# SWORD's readings saved for tests/sword.rs (offline):
#  - tests/fixtures/books.txt: book names and preferred abbreviations for every locale, one line per locale and book,
#    across all 18 versifications;
#  - tests/fixtures/book-lookup.txt: the book each name, its beginnings and its abbreviation find, in every locale;
#  - tests/fixtures/references.txt: each reference of tests/fixtures/references-input.txt (forms written for the purpose
#    and references from public-domain modules) as SWORD expands it in the KJV and the Vulgate: its verse count and an
#    FNV-1a 64 hash of its OSIS ids, each followed by a line feed.
# Needs a build of SWORD: SWORD_BUILD (default ~/swordbuild) and its sources SWORD_SRC (default ~/source/sword-git),
# whose locales.d is read.
#
# Usage: crates/ebversification/tools/make_fixtures.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
PROBE="$WS/target/ref_probe"
FIX="$CRATE/tests/fixtures"
mkdir -p "$WS/target"
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/ref_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/ref_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
systems="KJV Leningrad MT KJVA NRSV NRSVA Synodal SynodalProt Vulg German Luther Catholic Catholic2 LXX Orthodox Calvin DarbyFr Segond"
locales="en $(sed -n 's/^        name: "\([^"]*\)",$/\1/p' "$CRATE/src/locales.rs")"
{
	echo "# SWORD 1.9's book names and preferred abbreviations (tools/ref_probe.cpp --books, locales.d of ~/source/sword-git),"
	echo "# every locale, every book of any versification: <locale> <OSIS id> <name>\\t<abbreviation>. Made by tools/make_fixtures.sh."
	for loc in $locales; do
		for sys in $systems; do "$PROBE" "$SWORD_SRC/locales.d" "$loc" "$sys" --books; done | awk -v loc="$loc" '!seen[$0]++ { sub(/^book /, ""); print loc " " $0 }'
	done
} > "$FIX/books.txt"
echo "books: $(grep -vc '^#' "$FIX/books.txt")"

python3 -I - "$PROBE" "$SWORD_SRC/locales.d" "$FIX/books.txt" > "$FIX/book-lookup.txt" <<'PY'
import collections, re, subprocess, sys
probe, locales, books = sys.argv[1:]
def swords(locale, *options, typed=""):
    return subprocess.run([probe, locales, locale, "KJVA", *options], input=typed, capture_output=True, text=True, check=True).stdout.split("\n")
has = {line.split(" ")[1] for line in swords("en", "--books") if line.startswith("book ")}
names = collections.defaultdict(list)
for line in open(books, encoding="utf-8"):
    if not line.startswith("#"):
        locale, osis, rest = line.rstrip("\n").split(" ", 2)
        if osis in has:
            names[locale].append((osis, *rest.split("\t")))
print("# The book SWORD 1.9 finds for what is typed, with 1:1 after it, in every locale in the KJVA (tools/make_fixtures.sh):")
print("# <locale>\\t<typed>\\t<the book whose name it is, or ->\\t<the book SWORD reads, or - when it does not read chapter 1 verse 1 of one>.")
print("# Typed: each book's name, its first 3, 4 and 5 letters, and its abbreviation; not one whose last word is a single letter, which")
print("# SWORD reads by rules of its own.")
for locale, listed in names.items():
    typed = {}
    for osis, name, abbreviation in listed:
        for text in (name[:3].strip(), name[:4].strip(), name[:5].strip(), abbreviation):
            last = re.split(r"[ .]", text.rstrip("."))[-1]
            if len(last) > 1 or (len(text) == 1 and text.isalpha()):
                typed.setdefault(text, "-")
        typed[name] = osis
    found, at = {}, None
    for line in swords(locale, "--osis", typed="".join(f"{t} 1:1\n" for t in sorted(typed))):
        if line.startswith("ref "):
            at = line[4:-4]
            found[at] = []
        elif line.startswith("verse "):
            found[at].append(line[6:])
    for text in sorted(typed):
        verses = found[text]
        osis = verses[0][:-4] if len(verses) == 1 and verses[0].endswith(".1.1") else "-"
        print("\t".join([locale, text, typed[text], osis]))
PY
echo "looked up: $(grep -vc '^#' "$FIX/book-lookup.txt")"

"$PROBE" "$SWORD_SRC/locales.d" en KJV --osis < "$FIX/references-input.txt" > "$WS/target/refs-kjv.txt"
"$PROBE" "$SWORD_SRC/locales.d" en Vulg --osis < "$FIX/references-input.txt" > "$WS/target/refs-vulg.txt"
python3 -I - "$WS/target/refs-kjv.txt" "$WS/target/refs-vulg.txt" > "$FIX/references.txt" <<'PY'
import sys
def read(path):
    out, cur = [], None
    for line in open(path, encoding="utf-8").read().split("\n"):
        if line.startswith("ref "):
            cur = [line[4:], []]; out.append(cur)
        elif line.startswith("verse "):
            cur[1].append(line[6:])
    return out
def fnv(ids):
    h = 0xcbf29ce484222325
    for b in "".join(i + "\n" for i in ids).encode():
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return "%016x" % h
print("# SWORD 1.9's expansion of each reference of references-input.txt (tools/make_fixtures.sh):")
print("# <reference>\\t<KJV verses>\\t<KJV hash>\\t<Vulg verses>\\t<Vulg hash>; the hash is FNV-1a 64 of the OSIS ids, each with a line feed.")
for (ref, kjv), (_, vulg) in zip(read(sys.argv[1]), read(sys.argv[2])):
    print("\t".join([ref, str(len(kjv)), fnv(kjv), str(len(vulg)), fnv(vulg)]))
PY
echo "references: $(grep -vc '^#' "$FIX/references.txt")"
