#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# The Swift and Kotlin bindings' tests on this Mac: the ebiblia crate built for the Mac with its JNI glue (target/release), the
# Kotlin libraries' tests on the JVM against it (Android/ebiblia, Android/ebiblia-okhttp with MockWebServer), then the
# XCFramework (tools/build_apple.sh) and the Swift package's tests (swift test). On a device or emulator:
# tools/run_android_tests.sh; on an iOS simulator: xcodebuild test -scheme eBiblia -destination '<a simulator>'.
#
# Needs Xcode, a JDK 17 or later (JAVA_HOME; Android Studio's is used when unset) and the Android SDK (ANDROID_HOME).

set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
: "${ANDROID_HOME:=$HOME/Library/Android/sdk}"
if [ -z "${JAVA_HOME:-}" ] && [ -d "/Applications/Android Studio.app/Contents/jbr/Contents/Home" ]; then
	JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
fi
export ANDROID_HOME JAVA_HOME

cargo rustc --manifest-path "$ROOT/Cargo.toml" --locked --release -p ebiblia --features jni --crate-type cdylib
(cd "$ROOT/Android" && ./gradlew --no-daemon -q :ebiblia:testDebugUnitTest :ebiblia-okhttp:testDebugUnitTest)
for f in "$ROOT"/Android/ebiblia/build/test-results/testDebugUnitTest/*.xml "$ROOT"/Android/ebiblia-okhttp/build/test-results/testDebugUnitTest/*.xml; do
	grep -o '<testsuite name="[^"]*" tests="[0-9]*" skipped="[0-9]*" failures="[0-9]*" errors="[0-9]*"' "$f"
done

"$ROOT/tools/build_apple.sh"
(cd "$ROOT" && EBIBLIA_LOCAL=1 swift test)
