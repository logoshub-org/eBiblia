#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Each library folder read by ebmodules (src/bin/librarydump.rs) and by SWORD (tools/library_probe.cpp), compared:
# the modules found, utility ones apart, and for each its type, description, Unicode flag, whether it is keyed by verse,
# and every conf entry. SWORD's own additions (AbsoluteDataPath, PrefixPath) and its flat list's drop-outs are left out
# of the comparison; differences are printed per folder.
#
# Needs a build of SWORD: SWORD_BUILD (default ~/swordbuild) and its sources SWORD_SRC (default ~/source/sword-git).
#
# Usage: crates/ebmodules/tools/parity_library.sh [<library folder> ...]
#   With none: the corpus's (EBIBLIA_CORPUS, default eBiblia-Corpus beside this repository) repositories' confs
#   (repositories/*) and every library under its modules/, its bundled modules (unpacked by ebsword's
#   parity_corpus.sh) and ebsword's fixtures.

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/libparity"
PROBE="$WS/target/library_probe"
mkdir -p "$OUT"

[ -f "$SWORD_BUILD/libsword.dylib" ] || [ -f "$SWORD_BUILD/libsword.so" ] || { echo "no SWORD in $SWORD_BUILD" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebmodules --bins)
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/library_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/library_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
DUMP="$WS/target/release/librarydump"

if [ $# -eq 0 ]; then
	set --
	for d in "$CORPUS"/repositories/*; do [ -d "$d/mods.d" ] && set -- "$@" "$d"; done
	for d in "$WS/crates/ebsword/tests/fixtures" "$WS/target/parity/bundled" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
fi

same=0; differ=0; modules=0
for root in "$@"; do
	tag=$(echo "$root" | sed "s|$HOME/||; s|[/ ]|_|g")
	# SWORD keeps a cache of the confs it has read (mods.d/modules-conf.cache, keyed by each conf's name, size and time)
	# and reads that in their place the next time; a value saved there can read back differently. So both read a fresh
	# copy of the confs alone, with no cache, and the folders compared are left as they were.
	copy="$OUT/confs/$tag"
	rm -rf "$copy" && mkdir -p "$copy/mods.d"
	find "$root/mods.d" -maxdepth 1 -type f -name '*.conf' -exec cp -p {} "$copy/mods.d/" \;
	"$PROBE" "$copy" | grep -Ev '^(get |flatmissing$|entry AbsoluteDataPath |entry PrefixPath )' > "$OUT/$tag.sword"
	"$DUMP" "$copy" > "$OUT/$tag.ours"
	n=$(grep -c '^module ' "$OUT/$tag.sword" || true)
	modules=$((modules + n))
	if cmp -s "$OUT/$tag.sword" "$OUT/$tag.ours"; then
		same=$((same + 1))
	else
		differ=$((differ + 1))
		echo "DIFFERS $root ($n modules): diff $OUT/$tag.sword $OUT/$tag.ours"
		diff "$OUT/$tag.sword" "$OUT/$tag.ours" | head -20
	fi
done
echo "$same folders the same, $differ differ; $modules modules"
[ "$differ" -eq 0 ]
