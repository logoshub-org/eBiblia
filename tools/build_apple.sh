#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds eBiblia's Apple release: the ebiblia crate as a static library (the `ship` profile: link-time
# optimisation) for iOS devices, the iOS simulator on Apple silicon, and macOS (where the Swift package's tests run), in one
# XCFramework whose headers are `ebiblia.h` and a module map (the module `CEbiblia`); the licences beside it; zipped, with the
# checksum Package.swift names.
#
# Output, in build/apple/:
#   CEbiblia.xcframework        what Package.swift uses when EBIBLIA_LOCAL is set
#   CEbiblia.xcframework.zip    the release asset
#   BUILD-INFO.json             what built it, and the zip's checksum for Package.swift
#
# Needs Xcode and the Rust targets aarch64-apple-ios, aarch64-apple-ios-sim and aarch64-apple-darwin.
# Usage: tools/build_apple.sh [version]        e.g. 0.1.0   (a local build: 0.0.0-local)

set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
VERSION=${1:-0.0.0-local}
IOS=17.0
MACOS=14.0
OUT="$ROOT/build/apple"
WORK="$OUT/work"

rm -rf "$OUT"
mkdir -p "$WORK/include"
cp "$ROOT/crates/ebiblia/include/ebiblia.h" "$WORK/include/"
cat > "$WORK/include/module.modulemap" <<'MAP'
module CEbiblia {
	header "ebiblia.h"
	export *
}
MAP

for TARGET in aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin; do
	IPHONEOS_DEPLOYMENT_TARGET=$IOS MACOSX_DEPLOYMENT_TARGET=$MACOS \
		cargo rustc --manifest-path "$ROOT/Cargo.toml" --locked --profile ship -p ebiblia --target "$TARGET" \
		--crate-type staticlib
	mkdir -p "$WORK/$TARGET"
	cp "$ROOT/target/$TARGET/ship/libebiblia.a" "$WORK/$TARGET/libebiblia.a"
	# only the C interface is exported (the JNI glue is Android's)
	if nm -gU "$WORK/$TARGET/libebiblia.a" 2>/dev/null | awk '$2 == "T" {print $3}' | grep -e '^_Java_'; then
		echo "unexpected exports in $TARGET" >&2; exit 1
	fi
done

xcodebuild -create-xcframework \
	-library "$WORK/aarch64-apple-ios/libebiblia.a" -headers "$WORK/include" \
	-library "$WORK/aarch64-apple-ios-sim/libebiblia.a" -headers "$WORK/include" \
	-library "$WORK/aarch64-apple-darwin/libebiblia.a" -headers "$WORK/include" \
	-output "$OUT/CEbiblia.xcframework" >/dev/null
cp "$ROOT/crates/ebiblia/LICENSE" "$ROOT/crates/ebiblia/THIRD_PARTY_LICENSES.md" "$OUT/CEbiblia.xcframework/"
(cd "$OUT" && ditto -c -k --sequesterRsrc --keepParent CEbiblia.xcframework CEbiblia.xcframework.zip)
CHECKSUM=$(swift package compute-checksum "$OUT/CEbiblia.xcframework.zip")
rm -rf "$WORK"

size() { wc -c < "$1" | tr -d ' '; }
cat > "$OUT/BUILD-INFO.json" <<JSON
{
  "ebiblia": "$VERSION",
  "built": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "rustc": "$(rustc --version)",
  "xcode": "$(xcodebuild -version | tr '\n' ' ' | sed 's/ *$//')",
  "deployment-targets": { "ios": "$IOS", "macos": "$MACOS" },
  "zip-bytes": $(size "$OUT/CEbiblia.xcframework.zip"),
  "zip-checksum": "$CHECKSUM"
}
JSON
echo "built $OUT/CEbiblia.xcframework"
echo "asset $OUT/CEbiblia.xcframework.zip"
echo "checksum for Package.swift (CEbiblia): $CHECKSUM"
