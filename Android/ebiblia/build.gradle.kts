// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("maven-publish")
}

// The native library is built by tools/build_android.sh (ebiblia with its JNI glue, one .so per ABI); Gradle packages what it
// leaves in build/android/jniLibs/<abi>/, or in the folder -PebibliaJniLibs names.
val repository = rootProject.projectDir.parentFile
val jniLibs = (findProperty("ebibliaJniLibs") as String?)?.let { file(it) } ?: File(repository, "build/android/jniLibs")
val ebibliaVersion = (findProperty("ebibliaVersion") as String?) ?: "0.0.0-local"

android {
    namespace = "org.logoshub.ebiblia"
    compileSdk = 36
    defaultConfig {
        minSdk = 23
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // the native library finds classes and methods by name: a minifying app must not rename them
        consumerProguardFiles("consumer-rules.pro")
    }
    sourceSets["main"].jniLibs.srcDir(jniLibs)
    // the licence and the notices travel inside the library
    sourceSets["main"].resources.srcDir(layout.buildDirectory.dir("generated/licences"))
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // The unit tests run on this computer's JVM against the host build of the library (target/release, built with the
    // jni feature by tools/test_bindings.sh) and eBiblia's own test fixtures.
    testOptions {
        targetSdk = 36
        unitTests.all {
            it.systemProperty("java.library.path", File(repository, "target/release").path)
            it.systemProperty("ebiblia.repository", repository.path)
            it.jvmArgs("--enable-native-access=ALL-UNNAMED")
        }
    }
    // the same tests run on a device or emulator against the real library (tools/run_android_tests.sh)
    sourceSets["androidTest"].java.srcDir("src/test/kotlin")
    publishing { singleVariant("release") { withSourcesJar() } }
}

val copyLicences by tasks.registering(Copy::class) {
    from(File(repository, "crates/ebiblia/LICENSE"), File(repository, "crates/ebiblia/THIRD_PARTY_LICENSES.md"))
    into(layout.buildDirectory.dir("generated/licences/META-INF/org.logoshub.ebiblia"))
}
tasks.matching { it.name.startsWith("process") && it.name.endsWith("JavaRes") }.configureEach { dependsOn(copyLicences) }
tasks.matching { it.name.endsWith("SourcesJar") || it.name.startsWith("extract") }.configureEach { mustRunAfter(copyLicences) }

dependencies {
    // Android's own org.json is a stub on the JVM the unit tests run on
    testImplementation("org.json:json:20240303")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
}

kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

afterEvaluate {
    publishing {
        publications {
            register<MavenPublication>("release") {
                from(components["release"])
                groupId = "org.logoshub"
                artifactId = "ebiblia"
                version = ebibliaVersion
                pom {
                    name.set("eBiblia for Android")
                    description.set("eBiblia's native library (SWORD modules, USFM Bibles, downloads, search) behind JNI, for Android: arm64-v8a and x86_64.")
                    licenses {
                        license { name.set("MPL-2.0"); url.set("https://www.mozilla.org/MPL/2.0/") }
                    }
                }
            }
        }
        repositories { maven { name = "release"; url = uri(rootProject.layout.buildDirectory.dir("maven")) } }
    }
}
