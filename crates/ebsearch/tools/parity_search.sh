#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# ebsearch against SWORD's own search without an index (there
# is no CLucene for the Mac), on every local Bible and commentary. For each module (tools/compare_search.py): queries
# chosen from its own text and written as the apps write them, our index (examples/search.rs) against SWORD's searches
# of the same meaning (tools/swordkit_probe.cpp search, through SwordKit 0.2.0's flat API over SWORD 1.9), and every
# verse found by one and not the other sorted by why. The bundled KJV is also checked against the counts CLucene gave
# on the device in the apps' own test (SwordSearchIndexTests: beginning 104, Melchizedek 2, faith hope love 608).
# Differences are kept in target/searchparity/<module>.tsv.
#
# Needs what tools/parity_swordkit.sh needs (SwordKit at 0.2.0, a Mac build of SWORD).
#
# Usage: crates/ebsearch/tools/parity_search.sh [<module root> ...]   (default: as ebtext's parity_stripped.sh)

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORDKIT=${SWORDKIT:-$HOME/source/SwordKit}
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/searchparity"
SK="$WS/target/swordkit"
PROBE="$SK/swordkit_probe"
mkdir -p "$OUT" "$SK"

[ -f "$SWORD_BUILD/libsword.dylib" ] || { echo "no libsword.dylib in $SWORD_BUILD" >&2; exit 1; }
git -C "$SWORDKIT" diff --quiet cfc0f32 -- Core Reader/src Reader/include Reader/Cargo.toml Vendor ||
	{ echo "$SWORDKIT differs from 0.2.0 (cfc0f32) in Core, Reader or Vendor" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebsearch --example search -p ebtext --example text_parity)
cargo build --release --locked --quiet --manifest-path "$SWORDKIT/Reader/Cargo.toml" --target-dir "$SK/reader"
if [ ! -x "$PROBE" ] || [ "$WS/tools/swordkit_probe.cpp" -nt "$PROBE" ] || [ "$SK/reader/release/libswordreader.a" -nt "$PROBE" ]; then
	clang++ -O1 -std=c++14 -w -I "$SWORDKIT/Vendor/sword/include" -I "$SWORDKIT/Core" \
		"$WS/tools/swordkit_probe.cpp" "$SWORDKIT/Core/sword_flat_ext.cpp" "$SK/reader/release/libswordreader.a" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -lz -o "$PROBE"
fi
SEARCH="$WS/target/release/examples/search"
TEXT="$WS/target/release/examples/text_parity"

if [ $# -eq 0 ]; then
	# the corpus's bundled modules (PocketSword's), unpacked once
	for z in "$CORPUS"/bundled/*.zip; do
		[ -f "$z" ] || continue
		b="$WS/target/textparity/bundled/$(basename "$z" .zip)"
		[ -d "$b" ] || { mkdir -p "$b" && unzip -q "$z" -d "$b"; }
	done
	set --
	for d in "$WS/target/textparity/bundled" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
fi

for root in "$@"; do
	root=$(cd "$root" && pwd)
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		case "$drv" in ztext|zcom|rawtext|rawcom) ;; *) continue ;; esac
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		work="$OUT/$name"
		"$TEXT" "$root" "$conf" /dev/null --verses > "$work.ours" 2> "$work.err" || { echo "skipped  $name: $(head -1 "$work.err")"; continue; }
		cut -f1 "$work.ours" | "$PROBE" stripped "$root" "$name" > "$work.sword" 2> /dev/null
		device=quick
		case "$root" in "$WS/target/textparity/bundled/"*) [ "$name" = KJV ] && device=KJV ;; esac
		python3 -I "$CRATE/tools/compare_search.py" "$name" "$SEARCH" "$root" "$conf" "$work.index" "$PROBE" \
			"$work.ours" "$work.sword" "$work.tsv" $device
		rm -rf "$work.index"
	done
done
