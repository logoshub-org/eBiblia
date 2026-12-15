#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Builds eBiblia's Android release: for each ABI (arm64-v8a, x86_64) the ebiblia crate with its JNI glue as
# libebiblia.so (the `ship` profile: link-time optimisation), linked by the NDK for API 23 with 16 KB pages,
# stripped; then the AARs and their Maven files (the Kotlin
# library in Android/ebiblia with its keep rules and the licences, both ABIs' libraries; Android/ebiblia-okhttp).
#
# Output, in build/android-release/:
#   maven/org/logoshub/{ebiblia,ebiblia-okhttp}/<version>/   a Maven repository folder (.aar, .pom, .module, the sources jar)
#   eBiblia-android-<version>-maven.zip                 that folder, zipped: the release asset
#   eBiblia-<version>-symbols.zip                          the unstripped libraries, for reading crash traces (ndk-stack)
#   BUILD-INFO.json                                      what built it, and each library's checksum
#
# Needs the Rust targets aarch64-linux-android and x86_64-linux-android, an NDK (ANDROID_NDK_HOME, or the newest under
# ANDROID_HOME/ndk), ANDROID_HOME, and a JDK 17 or later (JAVA_HOME; Android Studio's is used when unset).
# Usage: tools/build_android.sh [version]        e.g. 0.1.0   (a local build: 0.0.0-local)

set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
VERSION=${1:-0.0.0-local}
API=23
OUT="$ROOT/build/android-release"
: "${ANDROID_HOME:=$HOME/Library/Android/sdk}"
: "${ANDROID_NDK_HOME:=$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}"
if [ -z "${JAVA_HOME:-}" ] && [ -d "/Applications/Android Studio.app/Contents/jbr/Contents/Home" ]; then
	JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
fi
export ANDROID_HOME JAVA_HOME
BIN=$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin | head -1)
[ -x "$BIN/llvm-strip" ] || { echo "no NDK at $ANDROID_NDK_HOME" >&2; exit 1; }

rm -rf "$OUT" "$ROOT/build/android"
mkdir -p "$OUT" "$ROOT/build/android/jniLibs" "$ROOT/build/android/symbols"
for ABI in arm64-v8a x86_64; do
	case $ABI in
		arm64-v8a) TARGET=aarch64-linux-android ;;
		x86_64) TARGET=x86_64-linux-android ;;
	esac
	LINKER_VAR=CARGO_TARGET_$(echo "$TARGET" | tr 'a-z-' 'A-Z_')_LINKER
	env "$LINKER_VAR=$BIN/$TARGET$API-clang" \
		cargo rustc --manifest-path "$ROOT/Cargo.toml" --locked --profile ship -p ebiblia --features jni --target "$TARGET" \
		--crate-type cdylib -- -C link-arg=-Wl,-z,max-page-size=16384
	mkdir -p "$ROOT/build/android/jniLibs/$ABI" "$ROOT/build/android/symbols/$ABI"
	cp "$ROOT/target/$TARGET/ship/libebiblia.so" "$ROOT/build/android/symbols/$ABI/"
	"$BIN/llvm-strip" -o "$ROOT/build/android/jniLibs/$ABI/libebiblia.so" "$ROOT/target/$TARGET/ship/libebiblia.so"
	# only the native methods and the C interface are exported
	if "$BIN/llvm-nm" -D --defined-only "$ROOT/build/android/jniLibs/$ABI/libebiblia.so" | awk '$2 == "T" {print $3}' | grep -v -e '^Java_org_logoshub_ebiblia_' -e '^eb_' -e '^JNI_' | grep .; then
		echo "unexpected exports in $ABI" >&2; exit 1
	fi
done

rm -rf "$ROOT/Android/build/maven"
(cd "$ROOT/Android" && ./gradlew --no-daemon -q -PebibliaJniLibs="$ROOT/build/android/jniLibs" -PebibliaVersion="$VERSION" \
	:ebiblia:publishReleasePublicationToReleaseRepository :ebiblia-okhttp:publishReleasePublicationToReleaseRepository)
cp -R "$ROOT/Android/build/maven" "$OUT/maven"
(cd "$ROOT/build/android/symbols" && zip -qr "$OUT/eBiblia-$VERSION-symbols.zip" .)
(cd "$OUT/maven" && zip -qr "$OUT/eBiblia-android-$VERSION-maven.zip" .)

sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
size() { wc -c < "$1" | tr -d ' '; }
LIBS="$ROOT/build/android/jniLibs"
cat > "$OUT/BUILD-INFO.json" <<JSON
{
  "ebiblia": "$VERSION",
  "built": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "rustc": "$(rustc --version)",
  "ndk": "$(basename "$ANDROID_NDK_HOME")",
  "min-api": $API,
  "libebiblia.so arm64-v8a": { "bytes": $(size "$LIBS/arm64-v8a/libebiblia.so"), "sha256": "$(sha "$LIBS/arm64-v8a/libebiblia.so")" },
  "libebiblia.so x86_64": { "bytes": $(size "$LIBS/x86_64/libebiblia.so"), "sha256": "$(sha "$LIBS/x86_64/libebiblia.so")" },
  "maven-zip-sha256": "$(sha "$OUT/eBiblia-android-$VERSION-maven.zip")"
}
JSON
echo "built $OUT/maven/org/logoshub/ebiblia/$VERSION/ebiblia-$VERSION.aar and ebiblia-okhttp"
echo "asset $OUT/eBiblia-android-$VERSION-maven.zip"
