#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# SWORD's readings saved for tests/sword.rs (offline):
#  - tests/fixtures/books.txt: book names and preferred abbreviations for every locale, one line per locale and book,
#    across all 18 versifications;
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
	echo "# every locale, every book of any versification: <locale> <OSIS id> <name> <abbreviation>. Made by tools/make_fixtures.sh."
	for loc in $locales; do
		for sys in $systems; do "$PROBE" "$SWORD_SRC/locales.d" "$loc" "$sys" --books; done | awk -v loc="$loc" '!seen[$0]++ { sub(/^book /, ""); print loc " " $0 }'
	done
} > "$FIX/books.txt"
echo "books: $(grep -vc '^#' "$FIX/books.txt")"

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
