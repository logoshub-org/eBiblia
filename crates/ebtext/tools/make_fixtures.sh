#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Remakes tests/fixtures: each module's raw entries (as examples/text_parity.rs writes them) and ebtext's reading of
# them (<name>.dump: every chapter or entry dumped), which tests/fixtures.rs checks ebtext against on every push:
#   - ebsword's fixtures KJVZip (the chapters with text: CrossWire's KJV, distributed "for any purpose") and DictZip
#     (written for those fixtures);
#   - a USFM Bible written for these tests (tests/fixtures/usfm-sample: a byte-order mark, CR LF line ends, a file that is
#     not a Bible book), every chapter (usfm-sample.dump);
#   - the samples in tests/fixtures/samples (written for these tests, under the crate's licence), in a readable form:
#     "module TAB name TAB SourceType TAB OSISqToTick (0 or 1) TAB bible|commentary|dictionary", then "chapter TAB book
#     TAB n" or "entry TAB n", each followed by its entries, "verse TAB text" a line each, with \n, \r and \t escaped.
#
# A reading saved here is accepted, not checked: a change to one is reviewed in its diff before it is committed.
#
# Usage: crates/ebtext/tools/make_fixtures.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
FIX="$CRATE/tests/fixtures"
EB="$WS/crates/ebsword/tests/fixtures"
(cd "$WS" && cargo build --release --quiet -p ebtext --example text_parity)
OURS="$WS/target/release/examples/text_parity"

"$OURS" "$EB" "$EB/mods.d/kjvzip.conf" "$FIX/KJVZip.raw" --nonempty > /dev/null
"$OURS" "$EB" "$EB/mods.d/dictzip.conf" "$FIX/DictZip.raw" > /dev/null
for sample in "$FIX"/samples/*.txt; do
	python3 -I - "$sample" "$FIX/$(basename "$sample" .txt).raw" <<'PY'
import sys
source, target = sys.argv[1:3]
out = bytearray()
for line in open(source, encoding="utf-8").read().split("\n"):
    if not line:
        continue
    fields = line.split("\t", 1)
    if fields[0] == "module":
        out += (line + "\n").encode()
    elif fields[0] in ("chapter", "entry"):
        out += b"\0" + line.encode() + b"\n"   # the entry count is filled in below
    else:
        verse, text = fields
        text = text.replace("\\r", "\r").replace("\\n", "\n").replace("\\t", "\t").encode()
        out += f"{verse}\t{len(text)}\n".encode() + text + b"\n"
# fill in each chapter's entry count: the entries up to the next marked line
parts = out.split(b"\0")
result = bytearray(parts[0])
for part in parts[1:]:
    head, _, rest = part.partition(b"\n")
    fields = head.decode().split("\t")
    if fields[0] == "entry":
        fields = ["chapter", "entry", fields[1]]
    count, at = 0, 0
    while at < len(rest):
        end = rest.index(b"\n", at)
        length = int(rest[at:end].split(b"\t")[1])
        at = end + 1 + length + 1
        count += 1
    result += ("\t".join(fields) + f"\t{count}\n").encode() + rest
open(target, "wb").write(result)
PY
done
# ebtext's reading of every fixture, saved by tests/fixtures.rs
rm -f "$FIX"/*.dump
(cd "$WS" && EBTEXT_SAVE=1 cargo test --release --quiet -p ebtext --test fixtures)
for dump in "$FIX"/*.dump; do
	echo "$(basename "$dump" .dump): $(grep -c '^== ' "$dump") chapters or entries"
done
