#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Every reference in the corpus's modules, read by ebversification as SWORD reads it (src/bin/refs.rs --sword) and by
# SWORD (tools/ref_probe.cpp), in several versifications, compared. The references are the scripRef passages and texts
# and the osisRef targets in the exports ebsword's tools/parity_corpus.sh leaves in target/parity (run that first),
# with a few forms written for the purpose (tests/fixtures/references-input.txt).
#
# Differences counted apart, not failures: lists whose numbers are separated by spaces ("Joh 2:24,25 21:17"), which
# SWORD reads by joining the numbers (src/reference.rs, Quirk), and two malformed module references.
#
# Usage: crates/ebversification/tools/parity_refs.sh [versification ...]   (default: KJV NRSV Vulg LXX Synodal)

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
PROBE="$WS/target/ref_probe"
OUT="$WS/target/refs"
mkdir -p "$OUT"
[ -d "$WS/target/parity" ] || { echo "no target/parity: run crates/ebsword/tools/parity_corpus.sh first" >&2; exit 1; }
(cd "$WS" && cargo build --release --quiet -p ebversification --bins)
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/ref_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/ref_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
python3 -I - "$WS/target/parity" "$CRATE/tests/fixtures/references-input.txt" > "$OUT/inputs.txt" <<'PY'
import glob, html, os, re, sys
pats = [re.compile(rb'<scripRef[^>]*?passage="([^"]*)"', re.I),
        re.compile(rb'<scripRef(?![^>]*passage=)[^>]*>(.*?)</scripRef>', re.I | re.S),
        re.compile(rb'osisRef="([^"]*)"')]
seen, out = set(), []
for line in open(sys.argv[2], encoding="utf-8").read().splitlines():
    if line not in seen: seen.add(line); out.append(line)
for f in sorted(glob.glob(os.path.join(sys.argv[1], "*.imp")) + glob.glob(os.path.join(sys.argv[1], "*.sword"))):
    data = open(f, "rb").read()
    for p in pats:
        for m in p.finditer(data):
            s = re.sub(rb"<[^>]*>", b"", m.group(1))
            try: t = html.unescape(s.decode("utf-8"))
            except UnicodeDecodeError: t = s.decode("latin-1")
            t = " ".join(t.split())
            if t.startswith("Bible:"): t = t[6:]
            if not t or re.match(r"^[A-Za-z][\w.]*:\D", t) or re.match(r"^(Strong|strong|lemma|x-|[GH]\d)", t): continue
            if t not in seen: seen.add(t); out.append(t)
print("\n".join(out))
PY
failed=0
for sys in ${*:-KJV NRSV Vulg LXX Synodal}; do
	"$PROBE" "$SWORD_SRC/locales.d" en "$sys" --osis < "$OUT/inputs.txt" > "$OUT/sword-$sys.txt"
	python3 -I - "$OUT/sword-$sys.txt" "$sys" "$WS/target/release/refs" "$OUT/inputs.txt" <<'PY' || failed=1
import re, subprocess, sys
def read(text):
    d, order, cur = {}, [], None
    for line in text.split("\n"):
        if line.startswith("ref "): cur = line[4:]; d[cur] = []; order.append(cur)
        elif line.startswith("verse "): d[cur].append(line[6:])
    return d, order
sword, order = read(open(sys.argv[1], encoding="utf-8").read())
ours_text = subprocess.run([sys.argv[3], "--sword", "--osis", "en", sys.argv[2]], stdin=open(sys.argv[4], "rb"), capture_output=True, check=True).stdout.decode()
ours, _ = read(ours_text)
listed = re.compile(r"\d\s+[^\s:;,.\-]")
malformed = {"Isa.10.1-Isa.10-4", "Ps.119.1-Ps.119-24"}
bad = [r for r in order if sword[r] != ours.get(r)]
lists = [r for r in bad if listed.search(re.sub(r"^\s*[1-4I]+\s*(?=[A-Za-z])", "", r))]
known = [r for r in bad if r in malformed and r not in lists]
other = [r for r in bad if r not in lists and r not in known]
print(f"{sys.argv[2]}: {len(order)} references, {len(order) - len(bad)} the same; {len(lists)} space-separated lists and {len(known)} malformed, apart; {len(other)} differ")
for r in other[:10]:
    print(f"  {r!r}: SWORD {len(sword[r])} verses, ours {len(ours.get(r, []))}")
sys.exit(1 if other else 0)
PY
done
exit $failed
