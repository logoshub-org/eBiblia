#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# SWORD's reading of each conf fixture (tests/fixtures/<library>/mods.d, confs written for the purpose), saved as
# tests/fixtures/expected/<library>.txt for tests/sword.rs, which checks ebmodules against it on every push.
# SWORD reads a copy of each folder, so its conf cache (mods.d/modules-conf.cache) is not written into the fixtures.
#
# Needs a build of SWORD: SWORD_BUILD (default ~/swordbuild) and its sources SWORD_SRC (default ~/source/sword-git).
# Usage: crates/ebmodules/tools/make_fixtures.sh

set -eu
CRATE=$(cd "$(dirname "$0")/.." && pwd)
WS=$(cd "$CRATE/../.." && pwd)
SWORD_BUILD=${SWORD_BUILD:-$HOME/swordbuild}
SWORD_SRC=${SWORD_SRC:-$HOME/source/sword-git}
PROBE="$WS/target/library_probe"
FIX="$CRATE/tests/fixtures"
mkdir -p "$WS/target"
if [ ! -x "$PROBE" ] || [ "$CRATE/tools/library_probe.cpp" -nt "$PROBE" ]; then
	clang++ -O2 -std=c++17 -w -I "$SWORD_SRC/include" -I "$SWORD_BUILD/include" "$CRATE/tools/library_probe.cpp" \
		-L "$SWORD_BUILD" -lsword -Wl,-rpath,"$SWORD_BUILD" -o "$PROBE"
fi
mkdir -p "$FIX/expected"
for lib in "$FIX"/*/mods.d; do
	lib=$(dirname "$lib")
	name=$(basename "$lib")
	copy="$WS/target/conf-fixture/$name"
	rm -rf "$copy" && mkdir -p "$copy" && cp -R "$lib/mods.d" "$copy/"
	"$PROBE" "$copy" | grep -Ev '^(get |flatmissing$|entry AbsoluteDataPath |entry PrefixPath )' > "$FIX/expected/$name.txt"
	echo "$name: $(grep -c '^module ' "$FIX/expected/$name.txt") modules"
done
