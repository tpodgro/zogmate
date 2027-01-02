import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

// La version de l'app est celle de tout Zogmate, écrite une seule fois dans Cargo.toml.
val zogmateVersion: String = rootDir.resolve("../Cargo.toml").readLines()
    .first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')

// La clé de signature n'est jamais dans le dépôt.
val signature = Properties().apply {
    val file = File(System.getenv("ZOGMATE_SIGNATURE") ?: rootDir.resolve("signature.properties").path)
    if (file.exists()) file.inputStream().use(::load)
}

android {
    namespace = "com.zogmate"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.zogmate"
        minSdk = 24
        targetSdk = 36
        versionName = zogmateVersion
        val (major, minor, patch) = zogmateVersion.split('.').map { it.toInt() }
        versionCode = (major * 1_000_000 + minor * 1_000 + patch) * 10 +
            (System.getenv("ZOGMATE_ESSAI")?.toInt() ?: 0)
        ndk { abiFilters += (System.getenv("ZOGMATE_ABI") ?: "arm64-v8a,armeabi-v7a,x86_64").split(',') }
        buildConfigField("boolean", "PLAY", "false")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        if (signature.containsKey("fichier")) create("release") {
            storeFile = file(signature.getProperty("fichier"))
            storePassword = signature.getProperty("motdepasse")
            keyAlias = signature.getProperty("alias")
            keyPassword = signature.getProperty("motdepasse")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Sans la clé, une signature d'essai : elle ne peut pas remplacer la vraie app.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
        debug { applicationIdSuffix = ".essai" }
        // L'édition du Play Store : elle ne se met pas à jour toute seule (`src/play`).
        create("play") {
            initWith(getByName("release"))
            buildConfigField("boolean", "PLAY", "true")
            matchingFallbacks += "release"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        // Les dates de Java 8 sur Android 7.
        isCoreLibraryDesugaringEnabled = true
    }
    kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    androidResources { generateLocaleConfig = false }
    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
        // L'APK se télécharge directement : deux fois plus léger avec le cœur compressé.
        jniLibs.useLegacyPackaging = true
    }
    testOptions {
        unitTests {
            isIncludeAndroidResources = true
            all {
                it.maxHeapSize = "2g"
                // D'où viennent les Android de Robolectric, quand Maven Central ne répond pas.
                System.getenv("ROBOLECTRIC_DEPOT")?.let { depot -> it.systemProperty("robolectric.dependency.repo.url", depot) }
            }
        }
    }
    lint {
        warningsAsErrors = false
        abortOnError = true
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
    }
}

// Le Play Store compresse lui-même : le cœur s'y charge sans être recopié, sur des pages de 16 Ko.
androidComponents { onVariants(selector().withBuildType("play")) { it.packaging.jniLibs.useLegacyPackaging.set(false) } }

// Les dessins des flammes sont ceux de l'application Windows et du client web.
val drawings by tasks.registering(Sync::class) {
    from("../../assets") { include("accessoires.json", "flamme.glsl", "badges.json", "badges.webp", "sparks-96.png", "outils/repos.webp", "lieux/*", "jeux/*")
        exclude("**/*.mp3", "**/*-sons.json", "**/mots-*.txt") }
    from("../../installer/notes") { include("*.md", "en/*.md"); into("notes") }
    into(layout.buildDirectory.dir("dessins"))
}
android.sourceSets["main"].assets.srcDir(drawings.map { it.destinationDir })
tasks.named("preBuild") { dependsOn(drawings) }

dependencies {
    val compose = platform("androidx.compose:compose-bom:2025.12.01")
    implementation(compose)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.12.2")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.core:core-splashscreen:1.2.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
    implementation("io.coil-kt.coil3:coil-compose:3.3.0")
    implementation("io.coil-kt.coil3:coil-gif:3.3.0")
    implementation("io.coil-kt.coil3:coil-video:3.3.0")
    implementation("androidx.media3:media3-exoplayer:1.8.0")
    // Scanner le QR code d'un autre appareil.
    implementation("androidx.camera:camera-camera2:1.5.3")
    implementation("androidx.camera:camera-view:1.5.3")
    implementation("com.google.zxing:core:3.5.3")
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")
    debugImplementation("androidx.compose.ui:ui-test-manifest")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    testImplementation(compose)

    androidTestImplementation(compose)
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:rules:1.7.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.3.0")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
}
