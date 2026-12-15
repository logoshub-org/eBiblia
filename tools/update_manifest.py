#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# Copyright (C) 2026 Logos Hub Ltd
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
#
# Writes a release's download URL and checksum for CEbiblia.xcframework.zip into Package.swift (the release workflow runs
# this; run it by hand to test), as SwordKit's Tools/update_manifest.py does for its binaries.
#
#   tools/update_manifest.py --repo owner/eBiblia --version 0.1.0 --checksum <hex> [--package Package.swift]
#
# It is safe to run again: the `release` line is found whatever it holds now.
import argparse
import re
import sys

LINE = re.compile(r'^let release: \(url: String, checksum: String\)\? = .*$', re.M)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, help="owner/name on GitHub")
    ap.add_argument("--version", required=True, help="eBiblia version, e.g. 0.1.0")
    ap.add_argument("--checksum", required=True, help="swift package compute-checksum of CEbiblia.xcframework.zip")
    ap.add_argument("--package", default="Package.swift")
    a = ap.parse_args()
    if not re.match(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$", a.repo):
        sys.exit("--repo must be owner/name")
    if not re.match(r"^[0-9]+\.[0-9]+\.[0-9]+$", a.version):
        sys.exit("--version must be like 0.1.0")
    if not re.match(r"^[0-9a-f]{64}$", a.checksum):
        sys.exit("--checksum must be 64 lowercase hex digits")
    url = "https://github.com/%s/releases/download/%s/CEbiblia.xcframework.zip" % (a.repo, a.version)
    text = open(a.package).read()
    new, count = LINE.subn('let release: (url: String, checksum: String)? = (url: "%s", checksum: "%s")' % (url, a.checksum), text)
    if count != 1:
        sys.exit("Package.swift: expected one `let release` line, found %d" % count)
    open(a.package, "w").write(new)


main()
