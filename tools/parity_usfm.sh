#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# ebfetch's eBible.org part against the apps' own behaviour.
#
#   1. The catalogue: eBible.org's translations.csv read by the apps' shared Swift of before they used
#      ebfetch's (PocketSword's Shared/Downloads/Sources/Downloads/EBUSFMTranslation.swift as it last stood, from its
#      history at b70578ce, compiled with tools/usfm_catalogue_probe.swift)
#      and by ebfetch (src/bin/fetchdump.rs catalogue): every record, every field.
#   2. Installing: each Bible below, as the apps install it (its zip unpacked as it is into USFM/<id>/, with its catalogue
#      record as ebible.json) and by ebfetch (fetchdump usfm), from the same copy of eBible.org: every file the same,
#      byte for byte, and the two records the same when read.
#
# The copy of eBible.org (the catalogue and the zips) is the corpus's (EBIBLIA_CORPUS, default eBiblia-Corpus beside
# this repository: web/ebible.org/Scriptures), so every run sees the same bytes. When it is not there it is fetched into
# the corpus once (commit it there); the World English Bible's zip is the one the apps bundle. Needs swiftc (Xcode),
# PocketSword at ~/source/pocketsword.
#
# Usage: tools/parity_usfm.sh

set -eu
WS=$(cd "$(dirname "$0")/.." && pwd)
POCKETSWORD=${POCKETSWORD:-$HOME/source/pocketsword}
CORPUS=${EBIBLIA_CORPUS:-$WS/../eBiblia-Corpus}
[ -d "$CORPUS" ] || { echo "no corpus at $CORPUS: set EBIBLIA_CORPUS" >&2; exit 1; }
CORPUS=$(cd "$CORPUS" && pwd)
OUT="$WS/target/usfmparity"
WEB="$CORPUS/web/ebible.org/Scriptures"
BIBLES="eng-kjv2006 engwebp arb-vd grcbrent grcmt"
mkdir -p "$WEB" "$OUT/probe"
(cd "$WS" && cargo build --release --quiet -p ebfetch --bins)
DUMP="$WS/target/release/fetchdump"
SHARED="$OUT/probe/EBUSFMTranslation.swift"
[ -s "$SHARED" ] || git -C "$POCKETSWORD" show b70578ce:Shared/Downloads/Sources/Downloads/EBUSFMTranslation.swift > "$SHARED"
if [ ! -x "$OUT/usfm_catalogue_probe" ] || [ "$WS/tools/usfm_catalogue_probe.swift" -nt "$OUT/usfm_catalogue_probe" ] || [ "$SHARED" -nt "$OUT/usfm_catalogue_probe" ]; then
	cp "$WS/tools/usfm_catalogue_probe.swift" "$OUT/probe/main.swift"   # top-level code: compiled as main.swift
	swiftc -O -o "$OUT/usfm_catalogue_probe" "$SHARED" "$OUT/probe/main.swift"
fi
[ -f "$WEB/translations.csv" ] || curl -sS -f https://ebible.org/Scriptures/translations.csv -o "$WEB/translations.csv"
for id in $BIBLES; do
	[ -f "$WEB/${id}_usfm.zip" ] && continue
	if [ "$id" = engwebp ]; then cp "$POCKETSWORD/Shared/Resources/engwebp_usfm.zip" "$WEB/"
	else curl -sS -f "https://ebible.org/Scriptures/${id}_usfm.zip" -o "$WEB/${id}_usfm.zip"; fi
done
failed=0

# 1. the catalogue
"$OUT/usfm_catalogue_probe" "$WEB/translations.csv" ebible-usfm > "$OUT/catalogue.app.json"
"$DUMP" catalogue "$WEB/translations.csv" ebible-usfm > "$OUT/catalogue.ours.json"
python3 -I - "$OUT/catalogue.app.json" "$OUT/catalogue.ours.json" <<'PY' || failed=1
import json, sys
app, ours = (json.load(open(p, encoding="utf-8")) for p in sys.argv[1:3])
differ = [(a, o) for a, o in zip(app, ours) if a != o]
print(f"catalogue: {len(app)} Bibles (the apps), {len(ours)} (ours); {len(differ)} differ")
for a, o in differ[:5]:
    print("  ", a["id"], {k: (a.get(k), o.get(k)) for k in set(a) | set(o) if a.get(k) != o.get(k)})
sys.exit(1 if differ or len(app) != len(ours) else 0)
PY

# 2. installing
for id in $BIBLES; do
	app="$OUT/app/USFM"; ours="$OUT/ours/USFM"
	rm -rf "$OUT/app" "$OUT/ours" && mkdir -p "$app/$id" "$ours"
	unzip -q "$WEB/${id}_usfm.zip" -d "$app/$id"
	python3 -I - "$OUT/catalogue.app.json" "$id" "$app/$id/ebible.json" <<'PY'
import json, sys
record = next(r for r in json.load(open(sys.argv[1], encoding="utf-8")) if r["id"] == sys.argv[2])
open(sys.argv[3], "w", encoding="utf-8").write(json.dumps(record))
PY
	result=$("$DUMP" usfm "$CORPUS/web" "$OUT/ours/installer" "$ours" "$id")
	if [ "$result" != "result 0" ]; then echo "DIFFERS: $id not installed by ours: $result"; failed=1; continue; fi
	python3 -I - "$app/$id" "$ours/$id" "$id" <<'PY' || failed=1
import json, os, sys
def files(root):
    out = {}
    for d, _, names in os.walk(root):
        for n in names:
            p = os.path.join(d, n)
            out[os.path.relpath(p, root)] = open(p, "rb").read()
    return out
app, ours, id = files(sys.argv[1]), files(sys.argv[2]), sys.argv[3]
records = json.loads(app.pop("ebible.json")), json.loads(ours.pop("ebible.json"))
bad = sorted(set(app) ^ set(ours)) + sorted(f for f in set(app) & set(ours) if app[f] != ours[f])
same_record = records[0] == records[1]
print(f"{'same' if not bad and same_record else 'DIFFERS'}: installing {id}: {len(ours)} files{'' if not bad else ', differ: ' + ', '.join(bad[:5])}"
      f"{'' if same_record else ', the records differ'}")
sys.exit(1 if bad or not same_record else 0)
PY
done
exit $failed
