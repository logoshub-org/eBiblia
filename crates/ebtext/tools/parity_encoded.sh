#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# The reader's text as the apps get it from the library, encoded and decoded by
# ScriptureViewer 0.4.0's decoder, must equal what ScriptureViewer 0.3.3 made of the same raw text with its own parsers, for
# every chapter of every Bible and commentary, every entry of every dictionary and every chapter of every USFM Bible of the
# local test set, and for four sets of the reader's options (the defaults, everything on, everything on but the marks,
# everything off).
#
# The library's side is examples/encoded_parity.rs (which also writes each module's raw entries); ScriptureViewer's two sides
# are tools/encoded_probe.swift, compiled once with -D ORACLE against ScriptureViewer's 0.3.3 tag (git archive, never the
# working copy) and once against the working copy's ScriptureText (the decoder). Each prints a hash per chapter or entry and
# option set of a dump of every field of the text, its identity included; the two must be the same, and for a USFM Bible
# so must its description (versification, features, book files). For a module that differs, its first differing chapters
# are dumped side by side under target/encodedparity/<module>.
#
# Needs swiftc (Xcode) and ScriptureViewer at SCRIPTUREVIEWER (default ~/source/ScriptureViewer), with the tag 0.3.3.
#
# Usage: crates/ebtext/tools/parity_encoded.sh [<module root or USFM folder> ...]
#   With none: the roots tools/parity_text.sh reads (run it once first: it unpacks the bundled modules and the USFM zips
#   under target/textparity).

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SV=${SCRIPTUREVIEWER:-$HOME/source/ScriptureViewer}
ORACLE_TAG=0.3.3
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
TEXT="$WS/target/textparity"
OUT="$WS/target/encodedparity"
SHOW=${SHOW:-3}   # differing chapters dumped per module

mkdir -p "$OUT"
(cd "$WS" && cargo build --release --quiet -p ebtext --example encoded_parity)
OURS="$WS/target/release/examples/encoded_parity"

# The oracle: ScriptureViewer 0.3.3's portable targets from the tag, each a static library and module
ORACLE="$OUT/oracle"
OLD="$OUT/sv-$ORACLE_TAG"
if [ ! -x "$ORACLE" ] || [ "$CRATE/tools/encoded_probe.swift" -nt "$ORACLE" ]; then
	echo "building ScriptureViewer $ORACLE_TAG (the oracle)"
	rm -rf "$OLD" && mkdir -p "$OLD/src" "$OLD/lib"
	git -C "$SV" archive "$ORACLE_TAG" Sources | tar -x -C "$OLD/src"
	for m in ScriptureText ScriptureTextMarkup ScriptureTextBuilding ScriptureTextOSIS ScriptureTextGBF ScriptureTextThML \
		ScriptureTextTEI ScriptureTextPlain ScriptureTextSource ScriptureTextVersification ScriptureTextUSFM; do
		swiftc -O -parse-as-library -swift-version 6 -package-name ScriptureViewer -module-name "$m" \
			-emit-module -emit-module-path "$OLD/lib/$m.swiftmodule" -emit-library -static -o "$OLD/lib/lib$m.a" \
			-I "$OLD/lib" $(find "$OLD/src/Sources/$m" -name '*.swift' | sort)
	done
	cp "$CRATE/tools/encoded_probe.swift" "$OLD/main.swift"
	swiftc -O -swift-version 5 -D ORACLE -I "$OLD/lib" -L "$OLD/lib" -lScriptureTextUSFM -lScriptureTextVersification \
		-lScriptureTextSource -lScriptureTextPlain -lScriptureTextThML -lScriptureTextTEI -lScriptureTextGBF \
		-lScriptureTextOSIS -lScriptureTextBuilding -lScriptureTextMarkup -lScriptureText "$OLD/main.swift" -o "$ORACLE"
fi

# The decoder: the working copy's ScriptureText
DECODER="$OUT/decoder"
NEW="$OUT/sv-working"
newest=$(find "$SV/Sources/ScriptureText" "$CRATE/tools/encoded_probe.swift" -name '*.swift' -newer "$DECODER" 2>/dev/null | head -1 || true)
if [ ! -x "$DECODER" ] || [ -n "$newest" ]; then
	echo "building ScriptureViewer's working copy ($(git -C "$SV" describe --tags --always --dirty)) (the decoder)"
	rm -rf "$NEW" && mkdir -p "$NEW"
	swiftc -O -parse-as-library -swift-version 6 -package-name ScriptureViewer -module-name ScriptureText \
		-emit-module -emit-module-path "$NEW/ScriptureText.swiftmodule" -emit-library -static -o "$NEW/libScriptureText.a" \
		$(find "$SV/Sources/ScriptureText" -name '*.swift' | sort)
	cp "$CRATE/tools/encoded_probe.swift" "$NEW/main.swift"
	swiftc -O -swift-version 5 -I "$NEW" -L "$NEW" -lScriptureText "$NEW/main.swift" -o "$DECODER"
fi

if [ $# -eq 0 ]; then
	[ -d "$TEXT" ] || { echo "run crates/ebtext/tools/parity_text.sh first (it unpacks the modules)"; exit 2; }
	for d in "$WS/crates/ebsword/tests/fixtures" "$TEXT/bundled" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
	for d in "$CORPUS"/modules/*_usfm "$TEXT"/usfm/*; do [ -d "$d" ] && set -- "$@" "$d"; done
fi

# compare <name> <work> <count of records>, then dump the first differing ones with the given commands
same=0; differ=0; skipped=0; records=0
report() {
	name=$1; work=$2
	n=$(wc -l < "$work.sv" | tr -d ' ')
	records=$((records + n))
	if cmp -s "$work.new" "$work.sv" && { [ ! -f "$work.desc.ours" ] || cmp -s "$work.desc.ours" "$work.desc.sv"; }; then
		same=$((same + 1)); echo "same     $name: $n"
		return 1
	fi
	differ=$((differ + 1))
	if [ -f "$work.desc.ours" ] && ! cmp -s "$work.desc.ours" "$work.desc.sv"; then
		echo "DIFFER   $name: its description ($work.desc.ours, $work.desc.sv)"
	fi
	bad=$(paste "$work.new" "$work.sv" | awk -F'\t' '$1 != $5 || $2 != $6 || $3 != $7 || $4 != $8 { print $5 " " $6 " " $7 }')
	[ -n "$bad" ] && echo "DIFFER   $name: $(echo "$bad" | wc -l | tr -d ' ') of $n ($(echo "$bad" | head -5 | tr '\n' ',' | sed 's/,$//'))"
	echo "$bad" > "$work.bad"
	return 0
}

for root in "$@"; do
	if [ ! -d "$root/mods.d" ]; then
		name=usfm-$(basename "$root")
		work="$OUT/$name"
		if ! "$OURS" --usfm "$root" "$work.enc" "$work.desc.ours" 2> "$work.err"; then
			skipped=$((skipped + 1)); echo "skipped  $name: $(head -1 "$work.err")"; continue
		fi
		"$ORACLE" --usfm "$root" "$work.desc.sv" > "$work.sv"
		"$DECODER" "$work.enc" > "$work.new"
		if report "$name" "$work"; then
			mkdir -p "$work"
			head -"$SHOW" "$work.bad" | while read -r book chapter variant; do
				[ -n "$book" ] || continue
				"$DECODER" "$work.enc" --full "$book" "$chapter" "$variant" > "$work/$book.$chapter.$variant.new"
				"$ORACLE" --usfm "$root" /dev/null --full "$book" "$chapter" "$variant" > "$work/$book.$chapter.$variant.sv"
			done
		fi
		rm -f "$work.enc"
		continue
	fi
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		case "$drv" in ztext|zcom|rawtext|rawcom|rawld|rawld4|zld) ;; *) continue ;; esac
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		work="$OUT/$name"
		set +e
		"$OURS" "$root" "$conf" "$work.raw" "$work.enc" 2> "$work.err"
		status=$?
		set -e
		if [ $status -eq 3 ]; then
			skipped=$((skipped + 1)); echo "skipped  $name: $(head -1 "$work.err")"; continue
		elif [ $status -ne 0 ]; then
			differ=$((differ + 1)); echo "FAILED   $name: $(head -1 "$work.err")"; continue
		fi
		"$ORACLE" "$work.raw" > "$work.sv"
		"$DECODER" "$work.enc" > "$work.new"
		if report "$name" "$work"; then
			mkdir -p "$work"
			head -"$SHOW" "$work.bad" | while read -r book chapter variant; do
				[ -n "$book" ] || continue
				"$DECODER" "$work.enc" --full "$book" "$chapter" "$variant" > "$work/$book.$chapter.$variant.new"
				"$ORACLE" "$work.raw" --full "$book" "$chapter" "$variant" > "$work/$book.$chapter.$variant.sv"
			done
		else
			rm -f "$work.raw"
		fi
		rm -f "$work.enc"
	done
done
echo "$same modules the same, $differ differ, $skipped skipped; $records chapters and entries times option sets"
[ $differ -eq 0 ]
