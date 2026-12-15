#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# ebfetch against SwordKit 0.2.0's install manager (tools/swordkit_install_probe.cpp, SwordKit's own C
# layer over SWORD), on the same offline copy of CrossWire's repository, so both see the same bytes:
#
#   1. refreshing the source (the requests made), and the modules it offers against an empty library and against one
#      with older, newer and the same versions installed (name, status, version, category, language, description);
#   2. installing each of a few small modules, from its package and then file by file (a copy of the repository
#      without packages): the requests made, and every file installed, byte for byte.
#
# The copy is the corpus's (EBIBLIA_CORPUS, default eBiblia-Corpus beside this repository: web/crosswire.org), so every
# run sees the same bytes: CrossWire's mods.d.tar.gz, and for each module below its package and its folder's files and
# listings. When it is not there it is fetched into the corpus once from crosswire.org (commit it there); delete it to
# fetch it again.
#
# Expected differences, printed and not counted: a general book (FreDidache) is refused by eBiblia before anything is
# fetched; with a package entry SWORD asks for a missing package twice, eBiblia once.
#
# Needs what tools/parity_swordkit.sh needs (SwordKit at 0.2.0, a Mac build of SWORD) and, the first time, the network.
#
# Usage: tools/parity_fetch.sh

set -eu
WS=$(cd "$(dirname "$0")/.." && pwd)
SWORDKIT=${SWORDKIT:-$HOME/source/SwordKit}
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] || { echo "no corpus at $CORPUS: set EBIBLIA_CORPUS" >&2; exit 1; }
CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/fetchparity"
WEB="$CORPUS/web"
SK="$WS/target/swordkit"
PROBE="$SK/swordkit_install_probe"
MODULES="en_eu KLViklingon_en Spurious Swe1917Of ScotsGaelic FreDidache"
HOST=crosswire.org
DIR=ftpmirror/pub/sword/raw
mkdir -p "$OUT" "$SK"

[ -f "$SWORD_BUILD/libsword.dylib" ] || { echo "no libsword.dylib in $SWORD_BUILD" >&2; exit 1; }
git -C "$SWORDKIT" diff --quiet cfc0f32 -- Core Reader/src Reader/include Reader/Cargo.toml Vendor ||
	{ echo "$SWORDKIT differs from 0.2.0 (cfc0f32) in Core, Reader or Vendor" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebfetch --bins)
cargo build --release --locked --quiet --manifest-path "$SWORDKIT/Reader/Cargo.toml" --target-dir "$SK/reader"
if [ ! -x "$PROBE" ] || [ "$WS/tools/swordkit_install_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O1 -std=c++14 -w -I "$SWORDKIT/Vendor/sword/include" -I "$SWORDKIT/Core" \
		"$WS/tools/swordkit_install_probe.cpp" "$SWORDKIT/Core/sword_flat_ext.cpp" "$SK/reader/release/libswordreader.a" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -lz -o "$PROBE"
fi
DUMP="$WS/target/release/fetchdump"

# the copy of the repository, fetched once
if [ ! -f "$WEB/$HOST/$DIR/mods.d.tar.gz" ]; then
	python3 -I - "$WEB" "$HOST" "$DIR" $MODULES <<'PY'
import io, os, re, sys, tarfile, urllib.request
root, host, base, modules = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
def get(path):
    with urllib.request.urlopen(f"https://{host}/{base}/{path}", timeout=120) as r: return r.read()
def save(path, data):
    p = os.path.join(root, host, base, path)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "wb").write(data)
tarball = get("mods.d.tar.gz"); save("mods.d.tar.gz", tarball)
confs = {}
with tarfile.open(fileobj=io.BytesIO(tarball)) as t:
    for m in t.getmembers():
        if m.isfile() and m.name.startswith("mods.d/"):
            text = t.extractfile(m).read().decode("utf-8", "replace")
            name = re.search(r"^\[([^\]]+)\]", text, re.M)
            if name: confs[name.group(1)] = text
def folder(path, depth=0):
    listing = get(path + "/"); save(path + "/index.html", listing)
    for href in re.findall(rb'<a href="([^"?/][^"]*)"', listing):
        href = href.decode()
        if href.endswith("/"):
            if depth < 3: folder(path + "/" + href[:-1], depth + 1)
        else:
            save(path + "/" + href, get(path + "/" + href))
for m in modules:
    save(f"packages/{m}.zip", get(f"packages/{m}.zip"))
    data = re.search(r"^DataPath=\.?/?(.*?)\s*$", confs[m], re.M).group(1)
    driver = re.search(r"^ModDrv=(\S+)", confs[m], re.M).group(1).lower()
    # a dictionary's or general book's DataPath ends in its files' common name
    folder(data.rstrip("/") if driver in ("ztext", "zcom", "rawtext", "rawcom") else os.path.dirname(data))
print(f"fetched the copy of the repository for {len(modules)} modules")
PY
fi
# the same without packages
rm -rf "$OUT/web-nopkg" && mkdir -p "$OUT/web-nopkg/$HOST/$DIR"
for f in "$WEB/$HOST/$DIR"/*; do [ "$(basename "$f")" = packages ] || ln -s "$f" "$OUT/web-nopkg/$HOST/$DIR/"; done

failed=0
sources() { # a sources file with the one source, as SwordKit wrote it
	rm -rf "$1" && mkdir -p "$1"
	printf '[General]\nPassiveFTP=true\n\n[Sources]\nHTTPSSource=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755\nHTTPSPackagePreference=CrossWire (https)|crosswire.org|/ftpmirror/pub/sword/raw/|||20081216195755-pkg\n' > "$1/InstallMgr.conf"
}
kit() { FETCH_ROOT="$1" "$PROBE" "$2" "$3" "CrossWire (https)" "$4" ${5:-} | grep -v '^status '; }
ours() { "$DUMP" "$3" "$1" "$2" "CrossWire (https)" "$4" ${5:-}; }
same() { # <what> <file> <file>
	if cmp -s "$2" "$3"; then echo "same: $1"; else echo "DIFFERS: $1: diff $2 $3"; diff "$2" "$3" | head -10; failed=1; fi
}

# 1. refreshing, and the lists
sources "$OUT/kit"; sources "$OUT/ours"
FETCH_ROOT="$WEB" "$PROBE" refresh "$OUT/kit" "CrossWire (https)" | grep -v '^status ' > "$OUT/refresh.kit"
"$DUMP" "$OUT/ours" "$WEB" refresh "CrossWire (https)" > "$OUT/refresh.ours"
same "refreshing" "$OUT/refresh.kit" "$OUT/refresh.ours"
lists() { # <library> <tag>
	FETCH_ROOT="$WEB" "$PROBE" list "$OUT/kit" "CrossWire (https)" "$1" | grep -v '^status ' | sort > "$OUT/list-$2.kit"
	"$DUMP" "$OUT/ours" "$WEB" list "CrossWire (https)" "$1" | sort > "$OUT/list-$2.ours"
	same "the list against $2 ($(wc -l < "$OUT/list-$2.kit" | tr -d ' ') modules)" "$OUT/list-$2.kit" "$OUT/list-$2.ours"
}
rm -rf "$OUT/lib-empty" && mkdir -p "$OUT/lib-empty/mods.d"
lists "$OUT/lib-empty" "an empty library"
# installed copies with versions older, newer and the same as the source's, and with none
rm -rf "$OUT/lib-versions" && mkdir -p "$OUT/lib-versions/mods.d"
python3 -I - "$OUT/kit/20081216195755/mods.d" "$OUT/lib-versions/mods.d" <<'PY'
import os, re, sys
src, dst = sys.argv[1], sys.argv[2]
versions = ["0.1", "99", None, "", "abc", "1.0.0"]
names = sorted(os.listdir(src))
for i, f in enumerate(names[:60]):
    text = open(os.path.join(src, f), "rb").read().decode("utf-8", "surrogateescape")
    v = versions[i % (len(versions) + 1)] if i % (len(versions) + 1) < len(versions) else "same"
    if v != "same":
        text = re.sub(r"^Version=.*\n?", "", text, flags=re.M)
        if v is not None: text = text.rstrip("\n") + f"\nVersion={v}\n"
    open(os.path.join(dst, f), "wb").write(text.encode("utf-8", "surrogateescape"))
PY
lists "$OUT/lib-versions" "60 modules installed at other versions"

# 2. installing, from packages and file by file
for web in web web-nopkg; do
	root="$WEB"; [ $web = web-nopkg ] && root="$OUT/web-nopkg"
	for m in $MODULES; do
		for side in kit ours; do
			rm -rf "$OUT/lib-$side" && mkdir -p "$OUT/lib-$side/mods.d"
			if [ $side = kit ]; then
				# uniq: with a package entry, SWORD asks for a missing package twice in a row (SWORD-FORMAT.md §10)
				FETCH_ROOT="$root" "$PROBE" install "$OUT/kit" "CrossWire (https)" "$OUT/lib-$side" "$m" | grep -v '^status ' | uniq > "$OUT/install.$side"
			else
				"$DUMP" "$OUT/ours" "$root" install "CrossWire (https)" "$OUT/lib-$side" "$m" > "$OUT/install.$side"
			fi
			(cd "$OUT/lib-$side" && find . -type f ! -name modules-conf.cache | sort | while read -r f; do echo "$f $(shasum < "$f" | cut -c1-16)"; done) >> "$OUT/install.$side"
		done
		if [ "$m" = FreDidache ]; then
			if grep -q '^refused ' "$OUT/install.ours" && ! grep -q '^fetch ' "$OUT/install.ours"; then
				echo "expected: $m ($web) refused by eBiblia before fetching: $(grep '^refused ' "$OUT/install.ours" | cut -c9-)"
			else
				echo "DIFFERS: $m was not refused before fetching"; failed=1
			fi
		else
			same "installing $m ($web)" "$OUT/install.kit" "$OUT/install.ours"
		fi
	done
done
exit $failed
