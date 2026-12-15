#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# ebmodules and ebversification against SwordKit 0.2.0 itself, through SwordKit's own C
# layer (tools/swordkit_probe.cpp, linking SwordKit's Core/sword_flat_ext.cpp unchanged, as SwordKit's own
# Tools/run_native_reader_parity.sh builds it on the Mac):
#
#   1. Every library folder (as tools/../crates/ebmodules/tools/parity_library.sh finds them): the flat list
#      (SwordLibrary.moduleNames), and each module's swx_module_info, swx_module_has_feature for every feature any conf
#      names, and swx_module_config_entry for every key of its conf; against src/bin/swordkitdump.rs.
#   2. Every locale (English and SWORD 1.9's 57): the locale swx_init_locale chooses for it, swx_versification_systems,
#      and for every system swx_versification_books (names, testaments, verse counts) and swx_english_book_name; against
#      ebversification's src/bin/books.rs --swordkit.
#   3. References, through swx_parse_passage in KJV, NRSV and Vulg: the forms the apps' tests use
#      (tests/fixtures/app-references.txt), the forms written for ebversification (references-input.txt), and the
#      corpus modules' references when crates/ebversification/tools/parity_refs.sh has gathered them; against
#      src/bin/refs.rs --sword.
#
# Differences are printed and counted per part; the expected ones are SWORD's quirks, in docs/SWORD-FORMAT.md.
#
# Reads the corpus (EBIBLIA_CORPUS, default eBiblia-Corpus beside this repository) as parity_library.sh does.
#
# Needs SwordKit at 0.2.0 (SWORDKIT, default ~/source/SwordKit; its Core, Reader and Vendor unchanged since cfc0f32), and
# a Mac build of SWORD (SWORD_BUILD, default ~/swordbuild) with its sources' locales.d (SWORD_SRC, default
# ~/source/sword-git), the one ebversification's tables are generated from (the apps ship an older locales.d).
#
# Usage: tools/parity_swordkit.sh [library|books|refs ...]   (default: all three)

set -eu
WS=$(cd "$(dirname "$0")/.." && pwd)
SWORDKIT=${SWORDKIT:-$HOME/source/SwordKit}
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] && CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/swordkit"
PROBE="$OUT/swordkit_probe"
mkdir -p "$OUT"

[ -f "$SWORD_BUILD/libsword.dylib" ] || { echo "no libsword.dylib in $SWORD_BUILD" >&2; exit 1; }
git -C "$SWORDKIT" diff --quiet cfc0f32 -- Core Reader/src Reader/include Reader/Cargo.toml Vendor ||
	{ echo "$SWORDKIT differs from 0.2.0 (cfc0f32) in Core, Reader or Vendor" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebmodules -p ebversification --bins)
# SwordKit's C layer links its reader (Reader/, at 0.2.0); built here, so nothing is written into SwordKit
cargo build --release --locked --quiet --manifest-path "$SWORDKIT/Reader/Cargo.toml" --target-dir "$OUT/reader"
if [ ! -x "$PROBE" ] || [ "$WS/tools/swordkit_probe.cpp" -nt "$PROBE" ] || [ "$OUT/reader/release/libswordreader.a" -nt "$PROBE" ]; then
	clang++ -O1 -std=c++14 -w -I "$SWORDKIT/Vendor/sword/include" -I "$SWORDKIT/Core" \
		"$WS/tools/swordkit_probe.cpp" "$SWORDKIT/Core/sword_flat_ext.cpp" "$OUT/reader/release/libswordreader.a" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -lz -o "$PROBE"
fi
R="$WS/target/release"
failed=0

library() {
	set --
	for d in "$CORPUS"/repositories/*; do [ -d "$d/mods.d" ] && set -- "$@" "$d"; done
	for d in "$WS/crates/ebsword/tests/fixtures" "$WS/target/parity/bundled" "$CORPUS/modules"; do
		[ -d "$d" ] || continue
		for m in $(find "$d" -type d -name mods.d | sort); do set -- "$@" "$(dirname "$m")"; done
	done
	# every feature any conf names: Feature values, and GlobalOptionFilter values with and without their markup's prefix
	for root in "$@"; do cat "$root"/mods.d/*.conf 2>/dev/null; done | tr -d '\r' |
		sed -n 's/^Feature=\([A-Za-z0-9]*\)[[:space:]]*$/\1/p; s/^GlobalOptionFilter=\([A-Za-z0-9]*\)[[:space:]]*$/\1/p' |
		awk '{ print; for (i = 1; i <= 4; i++) { p = (i == 1 ? "GBF" : i == 2 ? "ThML" : i == 3 ? "UTF8" : "OSIS");
			if (index($0, p) == 1 && length($0) > length(p)) print substr($0, length(p) + 1) } }' | sort -u > "$OUT/features.txt"
	same=0; differ=0; modules=0
	: > "$OUT/repeated.txt"
	for root in "$@"; do
		tag=$(echo "$root" | sed "s|$HOME/||; s|[/ ]|_|g")
		# a fresh copy of the confs alone, as parity_library.sh reads them (SWORD reads its own cache of confs otherwise)
		copy="$OUT/confs/$tag"
		rm -rf "$copy" && mkdir -p "$copy/mods.d"
		find "$root/mods.d" -maxdepth 1 -type f -name '*.conf' -exec cp -p {} "$copy/mods.d/" \;
		# SWORD's flat list runs past its end when a module is locked (CipherKey= with no key): not asked for then
		nolist=
		if grep -lqE '^CipherKey=[[:space:]]*$' "$copy"/mods.d/*.conf 2>/dev/null; then nolist=--no-list; fi
		"$R/swordkitdump" --queries "$copy" > "$OUT/$tag.queries"
		"$PROBE" library $nolist "$copy" "$OUT/features.txt" < "$OUT/$tag.queries" > "$OUT/$tag.swordkit"
		"$R/swordkitdump" $nolist "$copy" "$OUT/features.txt" > "$OUT/$tag.ours"
		n=$(grep -c '^module ' "$OUT/$tag.ours" || true)
		modules=$((modules + n))
		if python3 -I - "$OUT/$tag.swordkit" "$OUT/$tag.ours" >> "$OUT/repeated.txt" <<'PY2'; then
import sys
# The same, line for line, but for a key the conf repeats: SwordKit gave one of its values (SWORD's getConfigEntry,
# SWORD-FORMAT.md section 2, Quirk), ours is the first, and the others follow on "also" lines.
kit = open(sys.argv[1], "rb").read().split(b"\n")
ours = open(sys.argv[2], "rb").read().split(b"\n")
values, rows, module = {}, [], b""
for line in ours:
    if line.startswith(b"also "):
        key = line.split(b" ", 2)[1]
        values.setdefault((module, key), []).append(line.split(b" ", 2)[2])
        continue
    if line.startswith(b"module "): module = line
    if line.startswith(b"entry "):
        key = line.split(b" ", 2)[1]
        values.setdefault((module, key), []).insert(0, line.split(b" ", 2)[2])
    rows.append((module, line))
if len(kit) != len(rows): sys.exit(1)
# swx_module_info's fields that are a conf entry, read with getConfigEntry too
fields = {b"source_type": b"SourceType", b"versification": b"Versification", b"category": b"Category",
          b"description": b"Description", b"language": b"Lang", b"version": b"Version", b"cipher_key": b"CipherKey"}
for k, (module, o) in zip(kit, rows):
    if k == o: continue
    kf, of = k.split(b" ", 2), o.split(b" ", 2)
    if kf[0] == b"entry" and of[0] == b"entry" and kf[1] == of[1]:
        key, given = kf[1], kf[2]
    elif kf[0] == of[0] and kf[0] in fields:
        key, given = fields[kf[0]], k.split(b" ", 1)[1]
    else:
        sys.exit(1)
    if given not in values.get((module, key), []): sys.exit(1)
    print(f"{module[7:].decode(errors='replace')} {key.decode(errors='replace')}")
PY2
			same=$((same + 1))
		else
			differ=$((differ + 1))
			echo "DIFFERS $root ($n modules): diff $OUT/$tag.swordkit $OUT/$tag.ours"
			diff "$OUT/$tag.swordkit" "$OUT/$tag.ours" | grep -v '^> also ' | head -20
		fi
	done
	echo "library: $same folders the same, $differ differ; $modules modules, $(wc -l < "$OUT/features.txt" | tr -d ' ') features asked;" \
		"$(wc -l < "$OUT/repeated.txt" | tr -d ' ') entries of repeated keys where SwordKit gave another of the key's values (apart)"
	[ "$differ" -eq 0 ] || failed=1
}

SYSTEMS="KJV Leningrad MT KJVA NRSV NRSVA Synodal SynodalProt Vulg German Luther Catholic Catholic2 LXX Orthodox Calvin DarbyFr Segond"

books() {
	locales="en $(sed -n 's/^        name: "\([^"]*\)",$/\1/p' "$WS/crates/ebversification/src/locales.rs")"
	same=0; differ=0
	for loc in $locales; do
		"$PROBE" books "$SWORD_SRC/locales.d" "$loc" $SYSTEMS > "$OUT/books-$loc.swordkit"
		"$R/books" --swordkit "$loc" $SYSTEMS > "$OUT/books-$loc.ours"
		# the English names apart (below): SwordKit's swx_english_book_name gives every name back unchanged
		grep -v '^english ' "$OUT/books-$loc.swordkit" > "$OUT/books-$loc.swordkit.cmp"
		grep -v '^english ' "$OUT/books-$loc.ours" > "$OUT/books-$loc.ours.cmp"
		if cmp -s "$OUT/books-$loc.swordkit.cmp" "$OUT/books-$loc.ours.cmp"; then
			same=$((same + 1))
		else
			differ=$((differ + 1))
			echo "DIFFERS $loc: diff $OUT/books-$loc.swordkit.cmp $OUT/books-$loc.ours.cmp"
			diff "$OUT/books-$loc.swordkit.cmp" "$OUT/books-$loc.ours.cmp" | head -6
		fi
	done
	echo "books: $same locales the same, $differ differ (18 systems each: names, testaments, verse counts; the chosen locale; the systems)"
	[ "$differ" -eq 0 ] || failed=1
	python3 -I - "$OUT" <<'PY2' || failed=1
import glob, sys
def names(path):
    book, english = [], []
    for line in open(path, encoding="utf-8", errors="surrogateescape"):
        f = line.rstrip("\n").split(" ", 2)
        if f[0] == "book": book.append(f[2].split(" ", 1)[1])
        elif f[0] == "english": english.append(f[2])
    return list(zip(book, english))
kit_changed = ours_changed = total = 0
for path in glob.glob(sys.argv[1] + "/books-*.swordkit"):
    kit_changed += sum(n != e for n, e in names(path))
    ours = names(path[:-len(".swordkit")] + ".ours")
    ours_changed += sum(n != e for n, e in ours)
    total += len(ours)
print(f"english names: SwordKit gave {kit_changed} of {total} names back changed; ours gives {ours_changed} SWORD's English name")
sys.exit(1 if kit_changed else 0)
PY2
}

refs() {
	F="$WS/crates/ebversification/tests/fixtures"
	{ cat "$F/app-references.txt" "$F/references-input.txt"; [ -f "$WS/target/refs/inputs.txt" ] && cat "$WS/target/refs/inputs.txt"; } |
		awk '!seen[$0]++' > "$OUT/refs-input.txt"
	for sys in KJV NRSV Vulg; do
		"$PROBE" refs "$SWORD_SRC/locales.d" en "$sys" < "$OUT/refs-input.txt" | grep -v '^locale ' > "$OUT/refs-$sys.swordkit"
		"$R/refs" --sword en "$sys" < "$OUT/refs-input.txt" > "$OUT/refs-$sys.ours"
		python3 -I - "$OUT/refs-$sys.swordkit" "$OUT/refs-$sys.ours" "$F/app-references.txt" "$sys" <<'PY' || failed=1
import re, sys
def read(path):
    d, order, cur = {}, [], None
    for line in open(path, encoding="utf-8", errors="surrogateescape").read().split("\n"):
        if line.startswith("ref "): cur = line[4:]; d[cur] = []; order.append(cur)
        elif line.startswith("verse "): d[cur].append(line[6:])
    return d, order
kit, order = read(sys.argv[1])
ours, _ = read(sys.argv[2])
app = set(open(sys.argv[3], encoding="utf-8").read().split("\n"))
# apart, as parity_refs.sh counts them: lists separated by spaces, which SWORD misreads, and two malformed module
# references; and a word before a book's name that names no book ("Gospel of Matthew 2:1"), where SWORD loses the
# reference (SWORD-FORMAT.md section 9, Quirks; none in the corpus modules' references)
listed = re.compile(r"\d\s+[^\s:;,.\-]")
malformed = {"Isa.10.1-Isa.10-4", "Ps.119.1-Ps.119-24"}
word_before = {"Gospel of Matthew 2:1"}
differ = [r for r in order if kit[r] != ours.get(r)]
lists = [r for r in differ if listed.search(re.sub(r"^\s*[1-4I]+\s*(?=[A-Za-z])", "", r))]
known = [r for r in differ if r not in lists and (r in malformed or r in word_before)]
other = [r for r in differ if r not in lists and r not in known]
n_app = len([r for r in order if r in app])
print(f"refs {sys.argv[4]}: {len(order)} references ({n_app} forms from the apps' tests), {len(order) - len(differ)} the same; "
      f"apart: {len(lists)} space-separated lists, {len(known)} known ({', '.join(map(repr, known))}); {len(other)} differ")
for r in other[:15]:
    print(f"  {r!r}: SwordKit {kit[r][:4]} ({len(kit[r])}), ours {ours.get(r, [])[:4]} ({len(ours.get(r, []))})")
sys.exit(1 if other else 0)
PY
	done
}

for part in ${*:-library books refs}; do
	case $part in
		library) library ;;
		books) books ;;
		refs) refs ;;
		*) echo "no part $part" >&2; exit 2 ;;
	esac
done
exit $failed
