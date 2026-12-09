#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# Every locale's book names and preferred abbreviations, in every versification, from ebversification (src/bin/books.rs)
# and from SWORD (tools/ref_probe.cpp --books), compared. Needs a build of SWORD: SWORD_BUILD (default ~/swordbuild) and
# its sources SWORD_SRC (default ~/source/sword-git), whose locales.d is the one read.
#
# Usage: crates/ebversification/tools/parity_names.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
PROBE="$WS/target/ref_probe"
OUT="$WS/target/names"
mkdir -p "$OUT"
(cd "$WS" && cargo build --release --quiet -p ebversification --bins)
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/ref_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/ref_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
systems="KJV Leningrad MT KJVA NRSV NRSVA Synodal SynodalProt Vulg German Luther Catholic Catholic2 LXX Orthodox Calvin DarbyFr Segond"
locales="en $(sed -n 's/^        name: "\([^"]*\)",$/\1/p' "$CRATE/src/locales.rs")"
same=0; differ=0
for loc in $locales; do
	for sys in $systems; do
		"$PROBE" "$SWORD_SRC/locales.d" "$loc" "$sys" --books > "$OUT/sword.txt"
		"$WS/target/release/books" "$loc" "$sys" > "$OUT/ours.txt"
		if cmp -s "$OUT/sword.txt" "$OUT/ours.txt"; then
			same=$((same + 1))
		else
			differ=$((differ + 1))
			echo "DIFFERS $loc $sys"
			diff "$OUT/sword.txt" "$OUT/ours.txt" | head -6
		fi
	done
done
echo "$same the same, $differ differ"
[ "$differ" -eq 0 ]
