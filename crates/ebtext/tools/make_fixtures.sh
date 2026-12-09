#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# Remakes tests/fixtures: each module's raw entries (as examples/text_parity.rs writes them for the probe) and
# ScriptureViewer's reading of them (tools/text_probe.swift --dumps, ScriptureViewer run unchanged), which
# tests/scripture_viewer.rs checks ebtext against on every push:
#   - ebsword's fixtures KJVZip (the chapters with text: CrossWire's KJV, distributed "for any purpose") and DictZip
#     (written for those fixtures);
#   - a USFM Bible written for these tests (tests/fixtures/usfm-sample: a byte-order mark, CR LF line ends, a file that is
#     not a Bible book), read by ScriptureViewer's USFMBible (text_probe --usfm), every chapter;
#   - the samples in tests/fixtures/samples (written for these tests, under the crate's licence), in a readable form:
#     "module TAB name TAB SourceType TAB OSISqToTick (0 or 1) TAB bible|commentary|dictionary", then "chapter TAB book
#     TAB n" or "entry TAB n", each followed by its entries, "verse TAB text" a line each, with \n, \r and \t escaped.
#
# Needs what tools/parity_text.sh needs (swiftc, ScriptureViewer with its tag 0.3.3).
#
# Usage: crates/ebtext/tools/make_fixtures.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
FIX="$CRATE/tests/fixtures"
EB="$WS/crates/ebsword/tests/fixtures"
"$CRATE/tools/parity_text.sh" --build
PROBE="$WS/target/textparity/text_probe"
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
# the USFM sample (written for these tests): every chapter, as ScriptureViewer's USFMBible reads it
"$PROBE" --usfm "$FIX/usfm-sample" | while IFS="$(printf '\t')" read -r book chapter hash; do
	echo "== $book $chapter"
	"$PROBE" --usfm "$FIX/usfm-sample" --full "$book" "$chapter"
done > "$FIX/usfm-sample.sv"
echo "usfm-sample: $(grep -c '^== ' "$FIX/usfm-sample.sv") chapters"
for raw in "$FIX"/*.raw; do
	"$PROBE" "$raw" --dumps > "${raw%.raw}.sv"
	echo "$(basename "$raw" .raw): $(grep -c '^== ' "${raw%.raw}.sv") chapters or entries"
done
