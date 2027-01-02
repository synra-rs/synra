plugins {
    id("com.android.application")
}

// cargo bumpp updates the workspace version. Reserve three digits per minor and patch.
val workspaceManifest = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml"))
    .asText.get().substringAfter("[workspace.package]").substringBefore("\n[")
val synraVersion = Regex("""(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"""")
    .find(workspaceManifest)?.groupValues?.get(1) ?: error("Missing numeric Synra version")
val (major, minor, patch) = synraVersion.split('.').map(String::toInt)
require(major in 0..2099 && minor in 0..999 && patch in 0..999)

android {
    namespace = "com.synra.app"
    compileSdk = 37
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.synra.app"
        minSdk = 26
        targetSdk = 37
        versionCode = major * 1_000_000 + minor * 1_000 + patch
        versionName = synraVersion
        ndk.abiFilters += setOf("arm64-v8a", "x86_64")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    packaging.jniLibs.useLegacyPackaging = true
    buildTypes {
        debug { applicationIdSuffix = ".nativepreview" }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

androidComponents.onVariants { variant ->
    variant.androidTest?.sources?.assets?.addStaticSourceDirectory("build/generated/synra/fixtures")
    variant.sources.java?.addStaticSourceDirectory("build/generated/synra/java")
    variant.sources.kotlin?.addStaticSourceDirectory("build/generated/synra/kotlin")
    variant.sources.jniLibs?.addStaticSourceDirectory("build/generated/synra/${variant.buildType}")
}

dependencies {
    implementation("androidx.activity:activity:1.12.2")
    implementation("androidx.core:core:1.16.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
