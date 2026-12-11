plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "net.sidenav.app"
    compileSdk = 36
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "net.sidenav.app"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1"
        // phones only; add x86_64 here (and in cargoBuild) for an emulator
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // sideloaded, not published: the debug key is enough for now
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    buildFeatures { compose = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") { jniLibs.srcDir(layout.buildDirectory.dir("rustJniLibs")) }
    }
}

// Router and search in Rust: ../bridge built with cargo-ndk into build/rustJniLibs/<abi>/libsidenav_bridge.so
val repo = rootDir.parentFile
val cargoBuild by tasks.registering(Exec::class) {
    description = "Builds libsidenav_bridge.so for Android with cargo-ndk"
    workingDir = repo.resolve("bridge")
    val out = layout.buildDirectory.dir("rustJniLibs").get().asFile
    val ndk = androidComponents.sdkComponents.ndkDirectory
    commandLine("cargo", "ndk", "-t", "arm64-v8a", "-P", "26", "-o", out.absolutePath, "build", "--release")
    doFirst { environment("ANDROID_NDK_HOME", ndk.get().asFile.absolutePath) }
    for (crate in listOf("bridge", "router", "search")) {
        inputs.dir(repo.resolve("$crate/src"))
        inputs.file(repo.resolve("$crate/Cargo.toml"))
    }
    outputs.dir(out)
}
tasks.named("preBuild") { dependsOn(cargoBuild) }

dependencies {
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.maplibre)

    testImplementation(libs.junit)
    testImplementation(libs.json)
}
