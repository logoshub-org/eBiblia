#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Runs the Kotlin libraries' tests on a device or emulator, against the real libebiblia.so (built by tools/build_android.sh
# when it is not there): ebsword's fixtures and ebtext's provider example are pushed to /data/local/tmp/ebiblia-test, and the
# test APKs of Android/ebiblia and Android/ebiblia-okhttp installed and run. With an AVD's name, starts that emulator first
# (headless) and stops it after.
#
# Usage: tools/run_android_tests.sh [avd]       e.g. CI_API_34

set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
: "${ANDROID_HOME:=$HOME/Library/Android/sdk}"
if [ -z "${JAVA_HOME:-}" ] && [ -d "/Applications/Android Studio.app/Contents/jbr/Contents/Home" ]; then
	JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
fi
export ANDROID_HOME JAVA_HOME
ADB="$ANDROID_HOME/platform-tools/adb"
STARTED=
if [ -n "${1:-}" ]; then
	"$ANDROID_HOME/emulator/emulator" -avd "$1" -no-window -no-audio -no-boot-anim -no-snapshot-save >/dev/null 2>&1 &
	STARTED=$!
	trap '"$ADB" emu kill >/dev/null 2>&1 || true' EXIT
	"$ADB" wait-for-device
	until [ "$("$ADB" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 2; done
fi
"$ADB" get-state >/dev/null 2>&1 || { echo "no emulator or device: start one, or name an AVD" >&2; exit 1; }

[ -f "$ROOT/build/android/jniLibs/arm64-v8a/libebiblia.so" ] || "$ROOT/tools/build_android.sh"
(cd "$ROOT/Android" && ./gradlew --no-daemon -q :ebiblia:assembleDebugAndroidTest :ebiblia-okhttp:assembleDebugAndroidTest)

"$ADB" shell "rm -rf /data/local/tmp/ebiblia-test; mkdir -p /data/local/tmp/ebiblia-test/crates/ebsword/tests /data/local/tmp/ebiblia-test/crates/ebtext/tests/fixtures"
"$ADB" push "$ROOT/crates/ebsword/tests/fixtures" /data/local/tmp/ebiblia-test/crates/ebsword/tests/ >/dev/null
"$ADB" push "$ROOT/crates/ebtext/tests/fixtures/provider_example.json" /data/local/tmp/ebiblia-test/crates/ebtext/tests/fixtures/ >/dev/null
"$ADB" shell "chmod -R a+rX /data/local/tmp/ebiblia-test"
STATUS=0
for PAIR in "ebiblia/build/outputs/apk/androidTest/debug/ebiblia-debug-androidTest.apk org.logoshub.ebiblia.test" \
            "ebiblia-okhttp/build/outputs/apk/androidTest/debug/ebiblia-okhttp-debug-androidTest.apk org.logoshub.ebiblia.okhttp.test"; do
	set -- $PAIR
	"$ADB" install -r -t "$ROOT/Android/$1" >/dev/null
	OUT=$("$ADB" shell am instrument -w -r "$2/androidx.test.runner.AndroidJUnitRunner")
	echo "== $2"
	echo "$OUT" | grep -E "stack=|^OK|^FAILURES|^Tests run" || true
	echo "$OUT" | grep -q "^OK (" || STATUS=1
done
exit $STATUS
