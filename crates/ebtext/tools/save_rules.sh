#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Saves ScriptureViewer's answers to the text's rules (taps, copied text, highlights, validation, the JSON form, the classic
# sheet's blocks, a heading prepended, the combined detail, the verse ranges) over every chapter and entry of the corpus, as
# the readings route B's Rust is checked against (eBiblia's E54): the Swift's, while it is there. For each module or USFM
# Bible, examples/decoder_parity.rs encodes every text as the apps get it (four sets of the reader's options, and each
# chapter's first verse quoted), and tools/rules_probe.swift, compiled against ScriptureViewer's ScriptureText, prints a line
# per text with the hash of each rule's answer (the dumps are set out at the top of the probe). The lines are saved beside
# ebtext's own reading of the module, the `.text.gz` tests/corpus.rs checks, as `.rules.gz`:
#   modules/…/<root>/expected/<Name>.rules.gz        a SWORD module of the corpus
#   bundled/expected/<Name>.rules.gz                 a bundled module (its zip)
#   modules/<id>_usfm/expected/usfm.rules.gz         a USFM Bible's folder
#   web/ebible.org/Scriptures/expected/<id>_usfm.rules.gz   eBible.org's zips
# A USFM Bible is named as its folder or zip, without `_usfm` (the text's identity, which some answers include). It also
# writes the classic sheet as JSON to tests/fixtures/classic-sheet.json. A saved reading is accepted, not checked.
#
# The saved readings are now ebtext's accepted ones (tests/corpus.rs, EBTEXT_SAVE=1): they are the Swift's but where ebtext's
# README ("Departures from ScriptureViewer 0.6.0's rules") says otherwise, so --check differs there (ChitStrongsHebrew's copying:
# 4 lines; validation, in the psalms with titles of most Bibles: 6,744 lines), and saving again would put the Swift's
# answers back.
#
# With --check, nothing is saved: each answer is compared with the one saved (that the readings reproduce). With
# `--full <encoded file> <book> <n> <variant>` (an encoded file is kept under target/swiftrules/work when a check differs),
# a text's answers in full.
#
# Needs swiftc (Xcode), ScriptureViewer at SCRIPTUREVIEWER (default ~/source/ScriptureViewer), whose ScriptureText is read
# from the tag (default 0.6.0; --tag <tag>), and the corpus (EBIBLIA_CORPUS, default eBiblia-Corpus beside this repository).
#
# Usage: crates/ebtext/tools/save_rules.sh [--tag <tag>] [--check]
#        crates/ebtext/tools/save_rules.sh [--tag <tag>] --full <encoded file> <book> <n> <variant>

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SV=${SCRIPTUREVIEWER:-$HOME/source/ScriptureViewer}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
OUT="$WS/target/swiftrules"
OURS="$WS/target/release/examples/decoder_parity"
TAG=${TAG:-0.6.0}
CHECK=${CHECK:-}
[ "${1:-}" = "--tag" ] && { TAG=$2; shift 2; }
[ "${1:-}" = "--check" ] && { CHECK=1; shift; }
PROBE="$OUT/probe-$TAG"

# One job, run by xargs below: <kind> <source> <where the reading goes>.
if [ "${1:-}" = "--job" ]; then
	kind=$2; source=$3; expected=$4
	# a job that stops part-way says so (set -e), rather than leaving no line
	trap 'echo "FAILED   $source: stopped"' EXIT
	# a folder of the job's own: the same module name is in the corpus and among the bundled zips
	WORK="$OUT/work/$(printf '%s' "$source" | cksum | cut -d' ' -f1)"
	mkdir -p "$WORK"
	# answer <name> <work> <expected .rules.gz> <decoder_parity's arguments before the encoded file>
	answer() {
		name=$1; work=$2; saved=$3; shift 3
		set +e
		"$OURS" "$@" "$work.enc" > /dev/null 2> "$work.err"
		status=$?
		set -e
		if [ $status -eq 3 ]; then echo "skipped  $name: $(head -1 "$work.err")"; rm -f "$work.enc"; return; fi
		if [ $status -ne 0 ]; then echo "FAILED   $name: $(head -1 "$work.err")"; return; fi
		"$PROBE" "$work.enc" > "$work.rules"
		n=$(wc -l < "$work.rules" | tr -d ' ')
		if grep -q 'failed:' "$work.rules"; then
			echo "FAILED   $name: $(grep -c 'failed:' "$work.rules") texts not decoded"; return
		fi
		if [ -z "$CHECK" ]; then
			mkdir -p "$(dirname "$saved")"
			gzip -n -9 -c "$work.rules" > "$saved.part" && mv "$saved.part" "$saved"
			echo "saved    $name: $n"
		elif [ ! -f "$saved" ]; then
			echo "MISSING  $name: no reading at $saved"; return
		elif gunzip -c "$saved" | cmp -s - "$work.rules"; then
			echo "same     $name: $n"
		else
			echo "DIFFER   $name: $(gunzip -c "$saved" | diff - "$work.rules" | grep -c '^>') of $n lines (encoded text kept at $work.enc)"
			return
		fi
		rm -f "$work.enc" "$work.rules" "$work.err"
	}
	# the confs of a module root whose driver decoder_parity reads
	root() {
		r=$1; dir=$2
		for conf in "$r"/mods.d/*.conf; do
			[ -f "$conf" ] || continue
			drv=$(tr -d '\r' < "$conf" | sed -n 's/^ModDrv=//p' | head -1 | tr 'A-Z' 'a-z')
			case "$drv" in ztext|zcom|rawtext|rawcom|rawld|rawld4|zld) ;; *) continue ;; esac
			name=$(tr -d '\r' < "$conf" | sed -n 's/^\[\(.*\)\].*$/\1/p' | head -1)
			answer "$name" "$WORK/$name" "$dir/$name.rules.gz" "$r" "$conf"
		done
	}
	case "$kind" in
	root) root "$source" "$expected" ;;
	zip-root)
		d="$OUT/unzipped/bundled/$(basename "$source" .zip)"
		[ -d "$d" ] || { mkdir -p "$d" && unzip -q "$source" -d "$d"; }
		root "$d" "$expected" ;;
	usfm) answer "usfm-$(basename "$source")" "$WORK/usfm" "$expected" --usfm "$source" ;;
	zip-usfm)
		d="$OUT/unzipped/usfm/$(basename "$source" .zip)"
		[ -d "$d" ] || { mkdir -p "$d" && unzip -q "$source" -d "$d"; }
		answer "usfm-$(basename "$d")" "$WORK/usfm" "$expected" --usfm "$d" ;;
	esac
	trap - EXIT
	exit 0
fi

[ -d "$CORPUS/modules" ] || { echo "no corpus at $CORPUS: set EBIBLIA_CORPUS" >&2; exit 1; }
CORPUS=$(cd "$CORPUS" && pwd)
mkdir -p "$OUT"
(cd "$WS" && cargo build --release --quiet -p ebtext --example decoder_parity)

# ScriptureViewer's ScriptureText at the tag, and the probe against it
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/rules_probe.swift" -nt "$PROBE" ]; then
	echo "building ScriptureViewer $TAG's ScriptureText and the probe"
	BUILD="$OUT/sv-$TAG"
	rm -rf "$BUILD" && mkdir -p "$BUILD/src"
	git -C "$SV" archive "$TAG" Sources/ScriptureText | tar -x -C "$BUILD/src"
	swiftc -O -parse-as-library -swift-version 6 -package-name ScriptureViewer -module-name ScriptureText \
		-emit-module -emit-module-path "$BUILD/ScriptureText.swiftmodule" -emit-library -static \
		-o "$BUILD/libScriptureText.a" $(find "$BUILD/src" -name '*.swift' | sort)
	cp "$CRATE/tools/rules_probe.swift" "$BUILD/main.swift"
	swiftc -O -swift-version 5 -I "$BUILD" -L "$BUILD" -lScriptureText "$BUILD/main.swift" -o "$PROBE"
fi
echo "rules: ScriptureViewer $TAG"

if [ "${1:-}" = "--full" ]; then
	exec "$PROBE" "$2" --full "$3" "$4" "$5"
fi

# the classic sheet
SHEET="$CRATE/tests/fixtures/classic-sheet.json"
if [ -z "$CHECK" ]; then
	"$PROBE" --sheet > "$SHEET"; echo "saved    the classic sheet"
elif "$PROBE" --sheet | cmp -s - "$SHEET"; then echo "same     the classic sheet"
else echo "DIFFER   the classic sheet"; fi > "$OUT/log"

# the jobs, as tests/corpus.rs finds the modules, a core each
{
	find "$CORPUS/modules" -type d -name mods.d | sort | while read -r m; do
		r=$(dirname "$m"); printf '%s\0%s\0%s\0' root "$r" "$r/expected"
	done
	for z in "$CORPUS"/bundled/*.zip; do printf '%s\0%s\0%s\0' zip-root "$z" "$CORPUS/bundled/expected"; done
	for d in "$CORPUS"/modules/*_usfm; do printf '%s\0%s\0%s\0' usfm "$d" "$d/expected/usfm.rules.gz"; done
	E="$CORPUS/web/ebible.org/Scriptures"
	for z in "$E"/*_usfm.zip; do printf '%s\0%s\0%s\0' zip-usfm "$z" "$E/expected/$(basename "$z" .zip).rules.gz"; done
} | TAG=$TAG CHECK=$CHECK xargs -0 -n 3 -P "$(sysctl -n hw.ncpu 2>/dev/null || nproc)" sh "$0" --job | tee -a "$OUT/log"

sort -o "$OUT/log" "$OUT/log"
saved=$(grep -c '^saved' "$OUT/log" || true)
same=$(grep -c '^same' "$OUT/log" || true)
skipped=$(grep -c '^skipped' "$OUT/log" || true)
bad=$(grep -c -E '^(FAILED|DIFFER|MISSING)' "$OUT/log" || true)
[ -z "$(find "$CORPUS" -name '*.rules.gz.part' | head -1)" ] || { echo "a reading was left part-written"; bad=$((bad + 1)); }
texts=$(awk '/^(saved|same) /{ n += $NF } END { print n + 0 }' "$OUT/log")
echo "$saved saved, $same the same, $skipped skipped, $bad failed or differ; $texts texts (chapters and entries times option sets)"
[ "$bad" -eq 0 ]
