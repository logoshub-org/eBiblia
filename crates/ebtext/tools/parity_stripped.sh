#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# each verse's words as ebtext gives them to the search (examples/text_parity.rs --verses: the
# chapter parsed as the apps' reader parses it, presented with the words alone) against SWORD's stripped text for the
# verse, as SwordKit 0.2.0 gave it to the apps' search result rows (swx_read_stripped through SwordKit's own C layer,
# tools/swordkit_probe.cpp stripped; then " [] " taken out and line ends made spaces, as the apps' EBSearch does).
# Both sides have runs of white space made one space and their ends trimmed, and ebtext's word joiners (U+2060)
# taken out. Each verse that still differs is sorted (tools/sort_stripped.py) and the counts printed per module, with
# examples; every difference is kept in target/textparity/stripped/<module>.tsv.
#
# Needs what tools/parity_swordkit.sh needs (SwordKit at 0.2.0, a Mac build of SWORD).
#
# Usage: crates/ebtext/tools/parity_stripped.sh [<module root> ...]   (default: the corpus's modules and its bundled ones, unpacked under target/textparity/bundled)

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORDKIT=${SWORDKIT:-$HOME/source/SwordKit}
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/textparity/stripped"
SK="$WS/target/swordkit"
PROBE="$SK/swordkit_probe"
mkdir -p "$OUT" "$SK"

[ -f "$SWORD_BUILD/libsword.dylib" ] || { echo "no libsword.dylib in $SWORD_BUILD" >&2; exit 1; }
git -C "$SWORDKIT" diff --quiet cfc0f32 -- Core Reader/src Reader/include Reader/Cargo.toml Vendor ||
	{ echo "$SWORDKIT differs from 0.2.0 (cfc0f32) in Core, Reader or Vendor" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebtext --example text_parity)
OURS="$WS/target/release/examples/text_parity"
cargo build --release --locked --quiet --manifest-path "$SWORDKIT/Reader/Cargo.toml" --target-dir "$SK/reader"
if [ ! -x "$PROBE" ] || [ "$WS/tools/swordkit_probe.cpp" -nt "$PROBE" ] || [ "$SK/reader/release/libswordreader.a" -nt "$PROBE" ]; then
	clang++ -O1 -std=c++14 -w -I "$SWORDKIT/Vendor/sword/include" -I "$SWORDKIT/Core" \
		"$WS/tools/swordkit_probe.cpp" "$SWORDKIT/Core/sword_flat_ext.cpp" "$SK/reader/release/libswordreader.a" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -lz -o "$PROBE"
fi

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
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		case "$drv" in ztext|zcom|rawtext|rawcom) ;; *) continue ;; esac
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		work="$OUT/$name"
		"$OURS" "$root" "$conf" /dev/null --verses > "$work.ours" 2> "$work.err" || { echo "skipped  $name: $(head -1 "$work.err")"; continue; }
		cut -f1 "$work.ours" | "$PROBE" stripped "$root" "$name" > "$work.sword" 2> /dev/null
		python3 -I "$CRATE/tools/sort_stripped.py" "$name" "$work.ours" "$work.sword" "$work.tsv"
	done
done
