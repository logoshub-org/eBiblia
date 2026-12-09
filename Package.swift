// swift-tools-version: 6.0
// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Logos Hub Ltd
import PackageDescription
import Foundation

// eBiblia for Apple platforms: the native library, the ebiblia crate built as an XCFramework
// (CEbiblia: iOS devices, the iOS simulator, macOS for the tests; its C interface as the module CEbiblia), and the Swift over
// it (eBiblia).
//
// The XCFramework is built by tools/build_apple.sh and attached to each release; `release` below names the release and its
// zip's checksum (the script prints it). Until the first release, or with EBIBLIA_LOCAL=1 set, the package uses the local
// build in build/apple/CEbiblia.xcframework.
let release: (url: String, checksum: String)? = (url: "https://github.com/logoshub-org/eBiblia/releases/download/0.3.0/CEbiblia.xcframework.zip", checksum: "ad69f2f579de384503040e3c0146ca74960c09f52a76e04dbd077b534ca64b4f")
let local = ProcessInfo.processInfo.environment["EBIBLIA_LOCAL"] != nil

let ffi: Target = {
    if let release, !local {
        return .binaryTarget(name: "CEbiblia", url: release.url, checksum: release.checksum)
    }
    return .binaryTarget(name: "CEbiblia", path: "build/apple/CEbiblia.xcframework")
}()

let package = Package(
    name: "eBiblia",
    platforms: [
        .iOS(.v17),
        // for the tests, which run on the Mac
        .macOS(.v14),
    ],
    products: [
        .library(name: "eBiblia", targets: ["eBiblia"]),
    ],
    targets: [
        ffi,
        .target(name: "eBiblia", dependencies: ["CEbiblia"], path: "Apple/Sources/eBiblia"),
        .testTarget(name: "eBibliaTests", dependencies: ["eBiblia"], path: "Apple/Tests/eBibliaTests"),
    ],
    swiftLanguageModes: [.v5]
)
