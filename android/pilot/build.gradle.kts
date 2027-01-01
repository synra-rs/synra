plugins {
    id("com.android.application")
}

android {
    namespace = "com.synra.pilot"
    compileSdk = 37
    ndkVersion = "28.2.13676358"
    packaging.jniLibs.useLegacyPackaging = true
    defaultConfig {
        applicationId = "com.synra.pilot"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.1-pilot"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk.abiFilters += setOf("arm64-v8a", "x86_64")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].apply {
        java.srcDir("build/generated/bridge/java")
        jniLibs.srcDir("build/generated/bridge/jniLibs")
        res.srcDir("build/generated/bridge/res")
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2025.12.01"))
    implementation("androidx.activity:activity:1.12.2")
    implementation("androidx.core:core:1.16.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
