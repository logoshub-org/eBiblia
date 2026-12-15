// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The apps' own reading of a USFM repository's catalogue, for comparing with ebfetch (tools/parity_usfm.sh):
// compiled with PocketSword's shared Shared/Downloads/Sources/Downloads/EBUSFMTranslation.swift, unchanged. Prints the
// records EBUSFMCatalogueText.parse gives, as JSON (an array, keys sorted).
//
// usage: usfm_catalogue_probe <translations.csv> <repository id>

import Foundation

let arguments = CommandLine.arguments
guard arguments.count == 3, let data = FileManager.default.contents(atPath: arguments[1]) else {
    FileHandle.standardError.write("usage: usfm_catalogue_probe <translations.csv> <repository id>\n".data(using: .utf8)!)
    exit(2)
}
let records = EBUSFMCatalogueText.parse(String(decoding: data, as: UTF8.self), repositoryID: arguments[2])
let encoder = JSONEncoder()
encoder.outputFormatting = [.sortedKeys]
FileHandle.standardOutput.write(try! encoder.encode(records))
