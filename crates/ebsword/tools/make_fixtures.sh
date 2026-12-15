#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Makes the test fixtures (tests/fixtures) with SWORD's own tools, and saves SWORD's reading of each beside them
# (tests/fixtures/expected), which tests/fixtures.rs checks ebsword against on every push, without SWORD.
#
#  - Bibles: a few chapters of CrossWire's KJV (distributed "for any purpose"; Genesis 0-2, Psalm 117, John 3,
#    Revelation 22), with three test entries of 1, 2 and 3 bytes as Genesis 3:1-3, imported by imp2vs as
#    KJVZip (zText, ZIP, book blocks), KJVBzip2 (BZIP2, verse blocks), KJVXz (XZ, chapter blocks), KJVLocked (ZIP,
#    enciphered by imp2vs with the key below), KJVRaw (RawText) and KJVRawLocked (RawText, enciphered by
#    encipher_raw: imp2vs does not encipher an uncompressed module).
#  - Dictionaries: src/dictionary.imp (written for the fixtures), imported by imp2ld as DictRaw (RawLD), DictRaw4
#    (RawLD4), DictZip, DictBzip2 and DictXz (zLD); DictLocked (zLD, ZIP, enciphered by mod2zmod) and DictRawLocked
#    (RawLD, enciphered by encipher_raw).
#
# Needs a build of SWORD with bzip2 and xz and its utilities, mod2zmod included (make mod2zmod in its utilities folder):
# SWORD_BUILD (default ~/swordbuild), SWORD_SRC (default ~/source/sword-git, for sword_probe's headers), and the KJV
# module KJV (default ~/source/ScriptureViewer/TestModules/KJV).
#
# Usage: crates/ebsword/tools/make_fixtures.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
KJV=${KJV:-$HOME/source/ScriptureViewer/TestModules/KJV}
U="$SWORD_BUILD/utilities"
FIX="$CRATE/tests/fixtures"
KEY="TestKey-123"
for t in imp2vs imp2ld mod2imp mod2zmod; do
	[ -x "$U/$t" ] || { echo "no $t in $U: set SWORD_BUILD to a build of SWORD with its utilities" >&2; exit 1; }
done
[ -f "$KJV/mods.d/kjv.conf" ] || { echo "no KJV module at $KJV: set KJV" >&2; exit 1; }

(cd "$WS" && cargo build --release --quiet -p ebsword --bins)
PROBE="$WS/target/sword_probe"
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/sword_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/sword_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
ENCIPHER="$WS/target/release/encipher_raw"

rm -rf "$FIX/mods.d" "$FIX/modules" "$FIX/expected"
mkdir -p "$FIX/mods.d" "$FIX/expected"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# The KJV's chapters: mod2imp's export, the chosen chapters kept, the test entries added.
SWORD_PATH="$KJV" "$U/mod2imp" KJV > "$TMP/kjv.imp"
LC_ALL=C awk '/^\$\$\$/ { keep = ($0 ~ /^\$\$\$(Genesis [0-2]:|Psalms 117:|John 3:|Revelation 22:)/) } keep' "$TMP/kjv.imp" > "$FIX/src/kjv-part.imp"
cat "$FIX/src/kjv-part.imp" "$FIX/src/test-entries.imp" > "$TMP/bible.imp"

# conf <Name> <dir under modules/> <ModDrv> [Key=Value ...]
conf() {
	name=$1 dir=$2 drv=$3; shift 3
	lower=$(echo "$name" | tr 'A-Z' 'a-z')
	{
		echo "[$name]"
		echo "DataPath=./modules/$dir"
		echo "ModDrv=$drv"
		echo "Encoding=UTF-8"
		for kv in "$@"; do echo "$kv"; done
		echo "Description=ebsword test fixture ($drv${*:+, $*})"
	} > "$FIX/mods.d/$lower.conf"
}

# bible <Name> <ModDrv> <imp2vs options> [Key=Value ...]
bible() {
	name=$1 drv=$2 opts=$3; shift 3
	lower=$(echo "$name" | tr 'A-Z' 'a-z')
	mkdir -p "$FIX/modules/texts/$lower"
	# shellcheck disable=SC2086
	"$U/imp2vs" "$TMP/bible.imp" -o "$FIX/modules/texts/$lower" $opts > /dev/null
	conf "$name" "texts/$lower/" "$drv" SourceType=OSIS "$@"
}
bible KJVZip zText "-z z -b 4" CompressType=ZIP BlockType=BOOK
bible KJVBzip2 zText "-z b -b 2" CompressType=BZIP2 BlockType=VERSE
bible KJVXz zText "-z x -b 3" CompressType=XZ BlockType=CHAPTER
bible KJVLocked zText "-z z -b 4 -c $KEY" CompressType=ZIP BlockType=BOOK "CipherKey=$KEY"
bible KJVRaw RawText ""
bible KJVRawLocked RawText "" "CipherKey=$KEY"
"$ENCIPHER" rawtext "$FIX/modules/texts/kjvrawlocked" "$KEY" 2> /dev/null

# dict <Name> <ModDrv> <imp2ld options> [Key=Value ...]
dict() {
	name=$1 drv=$2 opts=$3; shift 3
	lower=$(echo "$name" | tr 'A-Z' 'a-z')
	mkdir -p "$FIX/modules/lexdict/$lower"
	# shellcheck disable=SC2086
	"$U/imp2ld" "$FIX/src/dictionary.imp" -o "$FIX/modules/lexdict/$lower/$lower" $opts > /dev/null
	conf "$name" "lexdict/$lower/$lower" "$drv" SourceType=TEI "$@"
}
dict DictRaw RawLD ""
dict DictRaw4 RawLD4 "-4"
dict DictZip zLD "-z z" CompressType=ZIP
dict DictBzip2 zLD "-z b" CompressType=BZIP2
dict DictXz zLD "-z x" CompressType=XZ
dict DictRawLocked RawLD "" "CipherKey=$KEY"
"$ENCIPHER" rawld "$FIX/modules/lexdict/dictrawlocked/dictrawlocked" "$KEY" 2> /dev/null
mkdir -p "$FIX/modules/lexdict/dictlocked"
SWORD_PATH="$FIX" "$U/mod2zmod" DictRaw "$FIX/modules/lexdict/dictlocked/dictlocked" 4 2 0 "$KEY" > /dev/null
conf DictLocked "lexdict/dictlocked/dictlocked" zLD SourceType=TEI CompressType=ZIP "CipherKey=$KEY"

# SWORD's reading of each. A Bible's export keeps only the entries with text (ebsword's must then be empty elsewhere).
for name in KJVZip KJVBzip2 KJVXz KJVLocked KJVRaw KJVRawLocked; do
	SWORD_PATH="$FIX" "$U/mod2imp" "$name" > "$TMP/$name.imp"
	# (an empty entry's text is one empty line)
	LC_ALL=C awk 'function flush() { if (key != "" && text != "\n") printf "%s\n%s", key, text }
		/^\$\$\$/ { flush(); key = $0; text = ""; next }
		{ text = text $0 "\n" }
		END { flush() }' "$TMP/$name.imp" > "$FIX/expected/$name.imp"
done
for name in DictRaw DictRaw4 DictZip DictBzip2 DictXz DictLocked DictRawLocked; do
	for mode in walk keys entries; do
		"$PROBE" "$FIX" "$name" --$mode < "$FIX/src/lookups.txt" > "$FIX/expected/$name.$mode"
	done
done
# SWORD's manager leaves a cache of the confs behind
rm -f "$FIX/mods.d/"*.cache
echo "made $(ls "$FIX/mods.d" | wc -l | tr -d ' ') fixture modules in $FIX"
