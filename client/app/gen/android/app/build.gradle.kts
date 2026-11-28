import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

// One version for the whole project: the VERSION file at the repository root.
val projectVersion = rootProject.file("../../../../VERSION").readText().trim()
val versionParts = projectVersion.split(".").map { it.toInt() }
val projectVersionCode = versionParts[0] * 10_000 + versionParts[1] * 100 + versionParts[2]

// Release signing. scripts/setup_signing.py creates the key and this file,
// outside the repository. Without them the release APK is left unsigned.
val signingFile = File(
    System.getenv("EYEROBOT_SIGNING_PROPERTIES")
        ?: "${System.getProperty("user.home")}/.config/eyerobot/signing/keystore.properties"
)
val signing = Properties().apply {
    if (signingFile.exists()) signingFile.inputStream().use { load(it) }
}

android {
    compileSdk = 36
    namespace = "io.github.jwkunz.eyerobot"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "io.github.jwkunz.eyerobot"
        minSdk = 30
        targetSdk = 36
        versionCode = projectVersionCode
        versionName = projectVersion
    }
    signingConfigs {
        if (signingFile.exists()) {
            create("release") {
                // A relative keystore path is relative to the properties file.
                storeFile = signingFile.parentFile.resolve(signing.getProperty("storeFile"))
                storePassword = signing.getProperty("storePassword")
                keyAlias = signing.getProperty("keyAlias")
                keyPassword = signing.getProperty("keyPassword")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    // Where `npm run tauri` works: client/web.
    rootDirRel = "../../../../web"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")