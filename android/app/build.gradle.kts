plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "net.sidenav.app"
    // Compose 1.13 needs API 37.1 or later to compile against; targetSdk stays separate
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "net.sidenav.app"
        minSdk = 26
        targetSdk = 36
        // CI sets these from the run number and the tag, so each build installs over the previous one
        versionCode = providers.environmentVariable("SIDENAV_VERSION_CODE").orNull?.toInt() ?: 1
        versionName = providers.environmentVariable("SIDENAV_VERSION_NAME").orNull ?: "0.1"
        // map catalog for the .snr format this app reads (router/src/format.rs VERSION), published by the Site workflow
        val snr = Regex("""pub const VERSION: u32 = (\d+);""")
            .find(rootDir.parentFile.resolve("router/src/format.rs").readText())!!.groupValues[1]
        buildConfigField("String", "CORRECTIONS_URL", "\"https://engrin.github.io/sidenav/corrections.toml\"")
        buildConfigField("String", "MAPS_CATALOG", "\"https://engrin.github.io/sidenav/maps/snr$snr.json\"")
        // phones; debug builds add x86_64 for the emulator (see buildTypes and cargoBuild)
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    // One release key for local and CI builds (an APK only installs over one with the same signature).
    // From the environment: .env locally, repository secrets in CI. Without it, release falls back to the debug key.
    val keystore = providers.environmentVariable("SIDENAV_KEYSTORE").orNull
    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = providers.environmentVariable("SIDENAV_KEYSTORE_PASSWORD").get()
                keyAlias = providers.environmentVariable("SIDENAV_KEY_ALIAS").get()
                keyPassword = storePassword
            }
        }
    }

    buildTypes {
        debug {
            ndk { abiFilters += listOf("x86_64") }
        }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName(if (keystore != null) "release" else "debug")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

// Router and search in Rust: ../bridge built with cargo-ndk into <abi>/libsidenav_bridge.so, handed to AGP as a
// generated jniLibs directory (AGP 9 wants that through the Variant API, which also wires the task dependency).
abstract class CargoNdk @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:OutputDirectory abstract val outDir: DirectoryProperty
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:Internal abstract val crateDir: DirectoryProperty
    @get:Internal abstract val ndkDir: DirectoryProperty
    @get:Input abstract val abis: ListProperty<String>

    @TaskAction
    fun build() {
        exec.exec {
            workingDir(crateDir.get().asFile)
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.absolutePath)
            commandLine(
                listOf("cargo", "ndk") + abis.get().flatMap { listOf("-t", it) } +
                    listOf("-P", "26", "-o", outDir.get().asFile.absolutePath, "build", "--release"),
            )
        }
    }
}

val repo: File = rootDir.parentFile
// release: phones only; debug: also x86_64, so the router runs natively in the emulator
fun cargoBuild(name: String, abiList: List<String>) = tasks.register<CargoNdk>(name) {
    description = "Builds libsidenav_bridge.so for ${abiList.joinToString()} with cargo-ndk"
    crateDir.set(repo.resolve("bridge"))
    ndkDir.set(androidComponents.sdkComponents.ndkDirectory)
    abis.set(abiList)
    for (crate in listOf("bridge", "router", "search")) {
        sources.from(repo.resolve("$crate/src"), repo.resolve("$crate/Cargo.toml"), repo.resolve("$crate/Cargo.lock"))
    }
}
val cargoBuildRelease = cargoBuild("cargoBuildRelease", listOf("arm64-v8a"))
val cargoBuildDebug = cargoBuild("cargoBuildDebug", listOf("arm64-v8a", "x86_64"))
androidComponents {
    onVariants { v ->
        val task = if (v.buildType == "debug") cargoBuildDebug else cargoBuildRelease
        v.sources.jniLibs?.addGeneratedSourceDirectory(task, CargoNdk::outDir)
    }
}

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
