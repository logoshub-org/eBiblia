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

val repository = rootProject.projectDir.parentFile
val ebibliaVersion = (findProperty("ebibliaVersion") as String?) ?: "0.0.0-local"

// The app's HTTP for eBiblia's downloads on Android: OkHttp behind EbFetcher. A module of its own so the
// core library has no HTTP dependency (an app may bring its own fetcher).
android {
    namespace = "org.logoshub.ebiblia.okhttp"
    compileSdk = 36
    defaultConfig {
        minSdk = 23
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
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

dependencies {
    api(project(":ebiblia"))
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    testImplementation("org.json:json:20240303")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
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
                artifactId = "ebiblia-okhttp"
                version = ebibliaVersion
                pom {
                    name.set("eBiblia's OkHttp fetcher")
                    description.set("OkHttp as the HTTP of eBiblia's downloads on Android.")
                    licenses {
                        license { name.set("MPL-2.0"); url.set("https://www.mozilla.org/MPL/2.0/") }
                    }
                }
            }
        }
        repositories { maven { name = "release"; url = uri(rootProject.layout.buildDirectory.dir("maven")) } }
    }
}
