#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Every module of the local test set read by ebsword and by SWORD, and compared:
#  - Bibles and commentaries (zText, zCom, RawText, RawCom): every index entry, SWORD's through mod2imp (src/bin/parity.rs);
#  - dictionaries (RawLD, RawLD4, zLD): the walk, the key list and lookups (every key as it is, lower-cased, without its
#    leading zeros, as a bare number, and keys that are not there), SWORD's through tools/sword_probe.cpp (src/bin/lexdump.rs).
# Modules SWORD reads that ebsword refuses (another driver, LZSS, v11n.xml) are listed as refused, not as failures.
# With --save, SWORD's reading of each corpus module is also saved beside it (<root>/expected/, gzipped; a bundled zip's in
# bundled/expected/), and tests/corpus.rs checks ebsword against it on any machine with the corpus, without SWORD.
#
# Needs a Mac (or Linux) build of SWORD with its utilities: SWORD_BUILD (default ~/swordbuild, holding libsword and
# utilities/mod2imp) and its source tree SWORD_SRC (default ~/source/sword-git) for the probe's headers.
#
# Usage: crates/ebsword/tools/parity_corpus.sh [--save] [<module root> ...]
#   A module root holds mods.d/ and modules/. With none given: every root under the corpus's modules/ (EBIBLIA_CORPUS,
#   default eBiblia-Corpus beside this repository), the corpus's bundled/ zips (PocketSword's bundled modules, unpacked
#   under target/parity/bundled) and the test fixtures (crates/ebsword/tests/fixtures).

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/parity"
MOD2IMP="$SWORD_BUILD/utilities/mod2imp"
PROBE="$WS/target/sword_probe"

SAVE=0
[ "${1:-}" = "--save" ] && { SAVE=1; shift; }

[ -x "$MOD2IMP" ] || { echo "no mod2imp in $SWORD_BUILD/utilities: set SWORD_BUILD to a build of SWORD" >&2; exit 1; }
mkdir -p "$OUT"
(cd "$WS" && cargo build --release --quiet -p ebsword --bins)
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/sword_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/sword_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
PARITY="$WS/target/release/parity"
LEXDUMP="$WS/target/release/lexdump"

if [ $# -eq 0 ]; then
	[ -d "$CORPUS/modules" ] || echo "no corpus at $CORPUS: set EBIBLIA_CORPUS; reading the fixtures only" >&2
	BUNDLED="$OUT/bundled"
	for z in "$CORPUS"/bundled/*.zip; do
		[ -f "$z" ] || continue
		base=$(basename "$z" .zip)
		[ -d "$BUNDLED/$base" ] || { mkdir -p "$BUNDLED/$base" && unzip -q "$z" -d "$BUNDLED/$base"; }
	done
	set --
	for d in "$CRATE/tests/fixtures" "$BUNDLED" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
fi

# where SWORD's reading of a module root is saved: beside a corpus module, in bundled/expected for a bundled one; the
# fixtures' own (tests/fixtures/expected) are made by make_fixtures.sh
saved_in() {
	case "$1" in
	"$CORPUS"/modules/*) echo "$1/expected" ;;
	"$BUNDLED"/*) echo "$CORPUS/bundled/expected" ;;
	esac
}
# save <file> <saved name>: gzipped, with no name or time in it, so the same reading makes the same file
save() { [ -z "$dir" ] || gzip -n -9 < "$1" > "$dir/$2.gz"; }

pass=0; fail=0; refused=0
BUNDLED=${BUNDLED:-$OUT/bundled}
for root in "$@"; do
	dir=""
	[ $SAVE = 1 ] && { dir=$(saved_in "$root"); [ -n "$dir" ] && mkdir -p "$dir"; }
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		work="$OUT/$name"
		case "$drv" in
		ztext|zcom|rawtext|rawcom)
			SWORD_PATH="$root" "$MOD2IMP" "$name" > "$work.imp" 2>/dev/null || true
			save "$work.imp" "$name.imp"
			[ -n "$dir" ] && rm -f "$dir/$name.refused"
			if result=$("$PARITY" "$root" "$conf" "$work.imp" 2>&1); then
				pass=$((pass + 1)); echo "same     $result" | head -1
			elif echo "$result" | grep -q "cannot open: not supported"; then
				refused=$((refused + 1)); echo "refused  $name: $(echo "$result" | head -1)"
				[ -n "$dir" ] && echo "$result" | head -1 > "$dir/$name.refused"
			else
				fail=$((fail + 1)); echo "DIFFER   $result" | head -11
			fi
			;;
		rawld|rawld4|zld)
			if ! "$LEXDUMP" "$root" "$conf" --keys > "$work.keys" 2> "$work.err"; then
				if grep -q "not supported" "$work.err"; then
					refused=$((refused + 1)); echo "refused  $name: $(head -1 "$work.err")"
					[ -n "$dir" ] && head -1 "$work.err" > "$dir/$name.refused"
				else
					fail=$((fail + 1)); echo "FAILED   $name: $(head -1 "$work.err")"
				fi
				continue
			fi
			{
				cat "$work.keys"
				tr 'A-Z' 'a-z' < "$work.keys"
				sed -E 's/^([GgHh]?)0+([0-9])/\1\2/' "$work.keys"
				sed -E -n 's/^[GgHh]?0*([0-9]+)$/\1/p' "$work.keys"
				printf 'G99999\nH99999\nno such key\n0\nzzzz\n'
			} > "$work.lookups"
			save "$work.lookups" "$name.lookups"
			[ -n "$dir" ] && rm -f "$dir/$name.refused"
			same=1
			for mode in --walk --keys --entries; do
				"$PROBE" "$root" "$name" $mode < "$work.lookups" > "$work.sword" 2>/dev/null || true
				save "$work.sword" "$name.${mode#--}"
				"$LEXDUMP" "$root" "$conf" $mode < "$work.lookups" > "$work.ours" 2>&1 || true
				cmp -s "$work.sword" "$work.ours" || { same=0; echo "DIFFER   $name $mode"; diff "$work.sword" "$work.ours" | head -6 | cut -c1-160; }
			done
			if [ $same = 1 ]; then
				pass=$((pass + 1)); echo "same     $name: $(wc -l < "$work.keys" | tr -d ' ') keys, $(wc -l < "$work.lookups" | tr -d ' ') lookups"
			else
				fail=$((fail + 1))
			fi
			;;
		*)
			refused=$((refused + 1)); echo "refused  $name: ModDrv=$drv"
			;;
		esac
	done
done
echo "$pass the same as SWORD, $fail different, $refused refused"
[ $fail -eq 0 ]
