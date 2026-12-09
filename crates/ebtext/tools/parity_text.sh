#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# ebtext against ScriptureViewer, run unchanged, over every chapter of every Bible and
# commentary and every entry of every dictionary of the local test set. Each module is read by ebsword
# (examples/text_parity.rs, which also writes its raw entries), and the same entries are parsed by ScriptureViewer as the
# apps parse them (tools/text_probe.swift, compiled with ScriptureViewer's portable targets): a chapter through
# ScriptureModuleSource.chapter, a dictionary's entry as PocketSword's study pages call the parsers. Each, parsed once and
# presented two ways, must dump the same byte for byte. For a module that differs, its first differing chapters or
# entries are dumped side by side under target/textparity/<module>.
#
# Needs swiftc (Xcode) and ScriptureViewer at SCRIPTUREVIEWER (default ~/source/ScriptureViewer). Its parsers are read from
# the tag 0.3.3 (git archive), the last release that has them (0.4.0 takes the library's text instead), never
# from the working copy.
#
# With --save, ScriptureViewer's reading (its line per chapter or entry: book, number and the hash of its dump) of each
# corpus module and USFM Bible is also saved in the corpus, gzipped: <root>/expected/<Name>.sv.gz for a module,
# <folder>/expected/usfm.sv.gz for a USFM Bible, bundled/expected/ for a bundled module and
# web/ebible.org/Scriptures/expected/<id>_usfm.sv.gz for an eBible.org zip. tests/corpus.rs checks ebtext against them
# on any machine with the corpus, without ScriptureViewer.
#
# Usage: crates/ebtext/tools/parity_text.sh [--build | --save] [<module root> ...]
#   --build: only build the probe (target/textparity/text_probe), for tools/make_fixtures.sh.
#   With none: the module roots parity_corpus.sh reads (the corpus's modules, EBIBLIA_CORPUS, default eBiblia-Corpus
#   beside this repository; its bundled zips, unpacked under target/textparity/bundled; ebsword's fixtures), and the USFM
#   Bibles: the corpus's modules/*_usfm folders and its copy of eBible.org's zips (web/ebible.org/Scriptures, unpacked
#   under target/textparity/usfm). A folder without mods.d
#   is read as a USFM Bible: every chapter of every book, through ScriptureViewer's USFMBible.

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SV=${SCRIPTUREVIEWER:-$HOME/source/ScriptureViewer}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/textparity"
LIBS="$OUT/swift"
PROBE="$OUT/text_probe"
SHOW=${SHOW:-3}   # differing chapters dumped per module
ORACLE_TAG=0.3.3
SRC="$OUT/sv-$ORACLE_TAG"

mkdir -p "$LIBS"
(cd "$WS" && cargo build --release --quiet -p ebtext --example text_parity)
OURS="$WS/target/release/examples/text_parity"

# ScriptureViewer's portable targets, each a static library and module, in dependency order
if [ ! -x "$PROBE" ] || [ ! -d "$SRC/Sources" ] || [ "$CRATE/tools/text_probe.swift" -nt "$PROBE" ]; then
	echo "building ScriptureViewer $ORACLE_TAG and the probe"
	rm -rf "$SRC" && mkdir -p "$SRC"
	git -C "$SV" archive "$ORACLE_TAG" Sources | tar -x -C "$SRC"
	for m in ScriptureText ScriptureTextMarkup ScriptureTextBuilding ScriptureTextOSIS ScriptureTextGBF ScriptureTextThML \
		ScriptureTextTEI ScriptureTextPlain ScriptureTextSource ScriptureTextVersification ScriptureTextUSFM; do
		swiftc -O -parse-as-library -swift-version 6 -package-name ScriptureViewer -module-name "$m" \
			-emit-module -emit-module-path "$LIBS/$m.swiftmodule" -emit-library -static -o "$LIBS/lib$m.a" \
			-I "$LIBS" $(find "$SRC/Sources/$m" -name '*.swift' | sort)
	done
	cp "$CRATE/tools/text_probe.swift" "$OUT/main.swift"
	swiftc -O -swift-version 5 -I "$LIBS" -L "$LIBS" -lScriptureTextUSFM -lScriptureTextVersification -lScriptureTextSource -lScriptureTextPlain -lScriptureTextThML \
		-lScriptureTextTEI -lScriptureTextGBF -lScriptureTextOSIS -lScriptureTextBuilding -lScriptureTextMarkup \
		-lScriptureText "$OUT/main.swift" -o "$PROBE"
fi

[ "${1:-}" = "--build" ] && exit 0
SAVE=0
[ "${1:-}" = "--save" ] && { SAVE=1; shift; }
BUNDLED="$OUT/bundled"
USFM="$OUT/usfm"
EBIBLE="$CORPUS/web/ebible.org/Scriptures"

if [ $# -eq 0 ]; then
	[ -d "$CORPUS/modules" ] || echo "no corpus at $CORPUS: set EBIBLIA_CORPUS; reading the fixtures only" >&2
	# the corpus's bundled modules (PocketSword's), unpacked once
	for z in "$CORPUS"/bundled/*.zip; do
		[ -f "$z" ] || continue
		base=$(basename "$z" .zip)
		[ -d "$BUNDLED/$base" ] || { mkdir -p "$BUNDLED/$base" && unzip -q "$z" -d "$BUNDLED/$base"; }
	done
	# eBible.org's USFM Bibles: the corpus's folders, and its copy of eBible.org's zips, unpacked once
	for z in "$EBIBLE"/*_usfm.zip; do
		[ -f "$z" ] || continue
		base=$(basename "$z" .zip)
		[ -d "$USFM/$base" ] || { mkdir -p "$USFM/$base" && unzip -q "$z" -d "$USFM/$base"; }
	done
	set --
	for d in "$WS/crates/ebsword/tests/fixtures" "$BUNDLED" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
	for d in "$CORPUS"/modules/*_usfm "$USFM"/*; do [ -d "$d" ] && set -- "$@" "$d"; done
fi

# where ScriptureViewer's reading of a module root or USFM folder is saved (nothing for the fixtures: they have their own)
saved_in() {
	case "$1" in
	"$CORPUS"/modules/*) echo "$1/expected" ;;
	"$BUNDLED"/*) echo "$CORPUS/bundled/expected" ;;
	"$USFM"/*) echo "$EBIBLE/expected" ;;
	esac
}
# save <file> <saved name>: gzipped, with no name or time in it, so the same reading makes the same file
save() { [ -z "$dir" ] || gzip -n -9 < "$1" > "$dir/$2.gz"; }

same=0; differ=0; skipped=0; chapters=0
for root in "$@"; do
	dir=""
	[ $SAVE = 1 ] && { dir=$(saved_in "$root"); [ -n "$dir" ] && mkdir -p "$dir"; }
	if [ ! -d "$root/mods.d" ]; then
		# a USFM Bible's folder
		name=usfm-$(basename "$root")
		work="$OUT/$name"
		if ! "$OURS" --usfm "$root" > "$work.ours" 2> "$work.err"; then
			skipped=$((skipped + 1)); echo "skipped  $name: $(head -1 "$work.err")"; continue
		fi
		"$PROBE" --usfm "$root" > "$work.sv"
		case "$root" in "$USFM"/*) save "$work.sv" "$(basename "$root").sv" ;; *) save "$work.sv" usfm.sv ;; esac
		n=$(wc -l < "$work.ours" | tr -d ' ')
		chapters=$((chapters + n))
		if cmp -s "$work.ours" "$work.sv"; then
			same=$((same + 1)); echo "same     $name: $n"
		else
			differ=$((differ + 1))
			bad=$(diff "$work.ours" "$work.sv" | grep '^[<>]' | cut -c3- | cut -f1,2 | sort -u | tr '\t' ' ')
			echo "DIFFER   $name: $(echo "$bad" | wc -l | tr -d ' ') chapters ($(echo "$bad" | head -5 | tr '\n' ',' | sed 's/,$//'))"
			mkdir -p "$work"
			echo "$bad" | head -"$SHOW" | while read -r book chapter; do
				"$OURS" --usfm "$root" --full "$book" "$chapter" > "$work/$book.$chapter.ours"
				"$PROBE" --usfm "$root" --full "$book" "$chapter" > "$work/$book.$chapter.sv"
			done
		fi
		continue
	fi
	for conf in "$root"/mods.d/*.conf; do
		[ -f "$conf" ] || continue
		drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
		case "$drv" in ztext|zcom|rawtext|rawcom|rawld|rawld4|zld) ;; *) continue ;; esac
		name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
		work="$OUT/$name"
		set +e
		"$OURS" "$root" "$conf" "$work.raw" > "$work.ours" 2> "$work.err"
		status=$?
		set -e
		if [ $status -eq 3 ]; then
			skipped=$((skipped + 1)); echo "skipped  $name: $(head -1 "$work.err")"; continue
		elif [ $status -ne 0 ]; then
			differ=$((differ + 1)); echo "FAILED   $name: $(head -1 "$work.err")"; continue
		fi
		"$PROBE" "$work.raw" > "$work.sv"
		save "$work.sv" "$name.sv"
		n=$(wc -l < "$work.ours" | tr -d ' ')
		chapters=$((chapters + n))
		if cmp -s "$work.ours" "$work.sv"; then
			same=$((same + 1)); echo "same     $name: $n"
		else
			differ=$((differ + 1))
			bad=$(paste "$work.ours" "$work.sv" | awk -F'\t' '$3 != $6 { print $1 " " $2 }')
			echo "DIFFER   $name: $(echo "$bad" | wc -l | tr -d ' ') of $n chapters ($(echo "$bad" | head -5 | tr '\n' ',' | sed 's/,$//'))"
			mkdir -p "$work"
			echo "$bad" | head -"$SHOW" | while read -r book chapter; do
				"$OURS" "$root" "$conf" /dev/null --full "$book" "$chapter" > "$work/$book.$chapter.ours"
				"$PROBE" "$work.raw" --full "$book" "$chapter" > "$work/$book.$chapter.sv"
			done
		fi
		rm -f "$work.raw"
	done
done
echo "$same modules the same, $differ differ, $skipped skipped; $chapters chapters and entries"
[ $differ -eq 0 ]
