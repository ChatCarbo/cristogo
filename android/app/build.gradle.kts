plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val repoRoot = rootProject.projectDir.parentFile
val abis = (findProperty("cristogo.abis") as String).split(",").map { it.trim() }.filter { it.isNotEmpty() }
val dataDir = File(rootProject.projectDir, findProperty("cristogo.dataDir") as String)
val jniLibsDir = layout.buildDirectory.dir("rust/jniLibs")
val uniffiDir = layout.buildDirectory.dir("generated/uniffi/kotlin")
val dataAssetsDir = layout.buildDirectory.dir("generated/cristogoData")

android {
    namespace = "io.github.chatcarbo.cristogo"
    // Compose 2026.12 exige l'API 37.1 au moins.
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }

    defaultConfig {
        applicationId = "io.github.chatcarbo.cristogo"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    signingConfigs {
        create("release") {
            // Clé de signature hors du dépôt (voir README) ; absente, la release n'est pas signée.
            val ks = File(rootProject.projectDir, "cristogo-release.jks")
            if (ks.exists()) {
                storeFile = ks
                storePassword = System.getenv("KEYSTORE_PASSWORD")
                keyAlias = "cristogo"
                keyPassword = System.getenv("KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            if (File(rootProject.projectDir, "cristogo-release.jks").exists()) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    // Un APK par ABI : plus petit à télécharger (F-Droid et GitHub Releases).
    splits {
        abi {
            isEnable = true
            reset()
            include(*abis.toTypedArray())
            isUniversalApk = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets.named("main") {
        jniLibs.srcDir(jniLibsDir.get().asFile)
        kotlin.directories += uniffiDir.get().asFile.path
        assets.srcDir(dataAssetsDir.get().asFile)
    }

    androidResources {
        // Les paquets sont déjà compressés en zstd.
        noCompress += "zst"
    }

    dependenciesInfo {
        // F-Droid : pas de bloc de dépendances chiffré par Google dans l'APK.
        includeInApk = false
        includeInBundle = false
    }
}

// ---- Cœur Rust ---------------------------------------------------------------

val cargoNdk = tasks.register<Exec>("cargoNdk") {
    description = "Compile cristogo-ffi pour Android avec cargo-ndk"
    workingDir = repoRoot
    val args = mutableListOf("cargo", "ndk")
    abis.forEach { args += listOf("-t", it) }
    args += listOf("-o", jniLibsDir.get().asFile.path, "build", "--profile", "release-android", "-p", "cristogo-ffi")
    commandLine(args)
    inputs.dir(File(repoRoot, "crates"))
    inputs.file(File(repoRoot, "Cargo.lock"))
    outputs.dir(jniLibsDir)
}

val uniffiBindings = tasks.register<Exec>("uniffiBindings") {
    description = "Génère les liaisons Kotlin UniFFI"
    workingDir = repoRoot
    // Bibliothèque de l'hôte, avec ses symboles : la version Android est dépouillée.
    val hostLib = File(repoRoot, "target/debug/" + System.mapLibraryName("cristogo_ffi"))
    commandLine(
        "sh", "-c",
        "cargo build -p cristogo-ffi && cargo run -p cristogo-ffi --bin uniffi-bindgen -- generate " +
            "--library '${hostLib.path}' --language kotlin --no-format --out-dir '${uniffiDir.get().asFile.path}'",
    )
    inputs.dir(File(repoRoot, "crates/cristogo-ffi"))
    outputs.dir(uniffiDir)
}

// ---- Paquets de données ------------------------------------------------------

val copyData = tasks.register<Copy>("copyData") {
    description = "Embarque les paquets de données compressés (cristogo-builder)"
    from(dataDir) {
        include("network.sqlite.zst", "timetable.bin.zst", "manifest.json")
    }
    into(dataAssetsDir.map { it.dir("data") })
    doFirst {
        if (!File(dataDir, "manifest.json").exists()) {
            logger.warn("CristoGo : aucun paquet de données dans ${dataDir.path} ; l'app affichera « données absentes ».")
        }
    }
}

tasks.named("preBuild") { dependsOn(cargoNdk, uniffiBindings, copyData) }

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(composeBom)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.core:core-splashscreen:1.0.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.9.0")
    implementation("org.maplibre.gl:android-sdk:13.8.0")
    // UniFFI passe par JNA (format aar pour embarquer libjnidispatch.so).
    implementation("net.java.dev.jna:jna:5.19.1@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
