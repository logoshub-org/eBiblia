#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# ScriptureViewer's decoder against ebtext, over every chapter of every Bible and commentary, every entry of every
# dictionary and every chapter of every USFM Bible of the local test set, for four sets of the reader's options and each
# chapter's first verse quoted. The library's side is examples/decoder_parity.rs: it encodes each text as the apps get
# it and prints the hash of ebtext's dump of it. ScriptureViewer's side is tools/decoder_probe.swift, compiled against
# ScriptureViewer's ScriptureText: it decodes the encoded file and prints the hash of the same dump of what it decoded.
# The two must be the same. For a module that differs, its first differing texts are dumped side by side under
# target/decoderparity/<module>.
#
# Needs swiftc (Xcode) and ScriptureViewer at SCRIPTUREVIEWER (default ~/source/ScriptureViewer). Its decoder is read
# from the working copy, or with --tag <tag>, from that tag (git archive), as the apps pin it.
#
# Usage: crates/ebtext/tools/parity_decoder.sh [--tag <tag>] [<module root or USFM folder> ...]
#   With none: the corpus's modules (EBIBLIA_CORPUS, default eBiblia-Corpus beside this repository), its bundled zips and
#   its copy of eBible.org's USFM zips (unpacked under target/decoderparity), its modules/*_usfm folders, and ebsword's
#   fixtures.

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SV=${SCRIPTUREVIEWER:-$HOME/source/ScriptureViewer}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/decoderparity"
SHOW=${SHOW:-3}   # differing texts dumped per module
TAG=""
[ "${1:-}" = "--tag" ] && { TAG=$2; shift 2; }

mkdir -p "$OUT"
(cd "$WS" && cargo build --release --quiet -p ebtext --example decoder_parity)
OURS="$WS/target/release/examples/decoder_parity"

# ScriptureViewer's ScriptureText (the decoder), from the working copy or the tag
if [ -n "$TAG" ]; then
	DECODER="$OUT/decoder-$TAG"; BUILD="$OUT/sv-$TAG"
	SOURCES="$BUILD/src/Sources/ScriptureText"
	stale=$([ -x "$DECODER" ] && [ ! "$CRATE/tools/decoder_probe.swift" -nt "$DECODER" ] || echo 1)
	label="ScriptureViewer $TAG"
else
	DECODER="$OUT/decoder-working"; BUILD="$OUT/sv-working"
	SOURCES="$SV/Sources/ScriptureText"
	stale=$([ -x "$DECODER" ] && [ -z "$(find "$SOURCES" "$CRATE/tools/decoder_probe.swift" -name '*.swift' -newer "$DECODER" | head -1)" ] || echo 1)
	label="ScriptureViewer's working copy ($(git -C "$SV" describe --tags --always --dirty))"
fi
if [ -n "$stale" ]; then
	echo "building $label (the decoder)"
	rm -rf "$BUILD" && mkdir -p "$BUILD/src"
	[ -n "$TAG" ] && git -C "$SV" archive "$TAG" Sources/ScriptureText | tar -x -C "$BUILD/src"
	swiftc -O -parse-as-library -swift-version 6 -package-name ScriptureViewer -module-name ScriptureText \
		-emit-module -emit-module-path "$BUILD/ScriptureText.swiftmodule" -emit-library -static \
		-o "$BUILD/libScriptureText.a" $(find "$SOURCES" -name '*.swift' | sort)
	cp "$CRATE/tools/decoder_probe.swift" "$BUILD/main.swift"
	swiftc -O -swift-version 5 -I "$BUILD" -L "$BUILD" -lScriptureText "$BUILD/main.swift" -o "$DECODER"
fi
echo "decoder: $label"

if [ $# -eq 0 ]; then
	[ -d "$CORPUS/modules" ] || echo "no corpus at $CORPUS: set EBIBLIA_CORPUS; reading the fixtures only" >&2
	for z in "$CORPUS"/bundled/*.zip "$CORPUS"/web/ebible.org/Scriptures/*_usfm.zip; do
		[ -f "$z" ] || continue
		case "$z" in */bundled/*) d="$OUT/bundled/$(basename "$z" .zip)" ;; *) d="$OUT/usfm/$(basename "$z" .zip)" ;; esac
		[ -d "$d" ] || { mkdir -p "$d" && unzip -q "$z" -d "$d"; }
	done
	for d in "$WS/crates/ebsword/tests/fixtures" "$OUT/bundled" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
	for d in "$CORPUS"/modules/*_usfm "$OUT"/usfm/*; do [ -d "$d" ] && set -- "$@" "$d"; done
fi

same=0; differ=0; skipped=0; records=0
# check <name> <work> <ours: the arguments before the encoded file>
check() {
	name=$1; work=$2; shift 2
	set +e
	"$OURS" "$@" "$work.enc" > "$work.ours" 2> "$work.err"
	status=$?
	set -e
	if [ $status -eq 3 ]; then
		skipped=$((skipped + 1)); echo "skipped  $name: $(head -1 "$work.err")"; return
	elif [ $status -ne 0 ]; then
		differ=$((differ + 1)); echo "FAILED   $name: $(head -1 "$work.err")"; return
	fi
	"$DECODER" "$work.enc" > "$work.sv"
	n=$(wc -l < "$work.ours" | tr -d ' ')
	records=$((records + n))
	if cmp -s "$work.ours" "$work.sv"; then
		same=$((same + 1)); echo "same     $name: $n"
		rm -f "$work.enc"
		return
	fi
	differ=$((differ + 1))
	bad=$(paste "$work.ours" "$work.sv" | awk -F'\t' '$4 != $8 { print $1 " " $2 " " $3 }')
	echo "DIFFER   $name: $(echo "$bad" | wc -l | tr -d ' ') of $n ($(echo "$bad" | head -5 | tr '\n' ',' | sed 's/,$//'))"
	mkdir -p "$work"
	echo "$bad" | head -"$SHOW" | while read -r book n variant; do
		[ -n "$book" ] || continue
		"$OURS" "$@" /dev/null --full "$book" "$n" "$variant" > "$work/$book.$n.$variant.ours"
		"$DECODER" "$work.enc" --full "$book" "$n" "$variant" > "$work/$book.$n.$variant.sv"
	done
}

for root in "$@"; do
	if [ ! -d "$root/mods.d" ]; then
		check "usfm-$(basename "$root")" "$OUT/usfm-$(basename "$root")" --usfm "$root"
		continue
	fi
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		case "$drv" in ztext|zcom|rawtext|rawcom|rawld|rawld4|zld) ;; *) continue ;; esac
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		check "$name" "$OUT/$name" "$root" "$conf"
	done
done
echo "$same modules the same, $differ differ, $skipped skipped; $records chapters and entries times option sets"
[ $differ -eq 0 ]
