import java.io.File
import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Firebase config, never in git: `npm run firebase -- <google-services.json>` copies it here. Without it debug
// builds still work (push registration is rejected at runtime); release builds fail in checkReleaseInputs.
val googleServicesJson = file("google-services.json")

// Release signing, never in git: keystore.properties (storeFile, password, keyAlias; storeFile may be relative to
// the properties file) lives outside the repository, at $HYDRO_KEYSTORE_PROPERTIES or
// %USERPROFILE%\.hydro-signing\keystore.properties.
val keystorePropertiesFile = File(
    System.getenv("HYDRO_KEYSTORE_PROPERTIES")?.takeIf { it.isNotBlank() }
        ?: File(System.getProperty("user.home"), ".hydro-signing/keystore.properties").path
)
val keystoreProperties = Properties().apply {
    if (keystorePropertiesFile.isFile) {
        keystorePropertiesFile.inputStream().use { load(it) }
    }
}

android {
    compileSdk = 37
    namespace = "ec.perseo.hydro"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "ec.perseo.hydro"
        minSdk = 24
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        create("release") {
            if (keystorePropertiesFile.isFile) {
                val storeFileName = keystoreProperties.getProperty("storeFile").orEmpty()
                val store = File(storeFileName).let { if (it.isAbsolute) it else File(keystorePropertiesFile.parentFile, storeFileName) }
                storeFile = store
                storePassword = keystoreProperties.getProperty("password")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword") ?: keystoreProperties.getProperty("password")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            // network_security_config.xml decides cleartext (Tailscale hydrods) on API 24+; kept in step with it.
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            signingConfig = signingConfigs.getByName("release")
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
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

apply(from = file("tauri.build.gradle.kts"))

if (googleServicesJson.isFile) {
    apply(plugin = "com.google.gms.google-services")
}

// A release APK must carry push and a real signature: fail before compiling anything when either input is missing.
val checkReleaseInputs = tasks.register("checkReleaseInputs") {
    val googleServices = googleServicesJson
    val keystoreProps = keystorePropertiesFile
    val storeFile = android.signingConfigs.getByName("release").storeFile
    doLast {
        val missing = mutableListOf<String>()
        if (!googleServices.isFile) {
            missing += "$googleServices is missing: run `npm run firebase -- <path to google-services.json>` in apps/mobile"
        }
        if (!keystoreProps.isFile) {
            missing += "$keystoreProps is missing: set HYDRO_KEYSTORE_PROPERTIES or create %USERPROFILE%\\.hydro-signing\\keystore.properties (storeFile, password, keyAlias)"
        } else if (storeFile == null || !storeFile.isFile) {
            missing += "the keystore named by storeFile in $keystoreProps was not found ($storeFile)"
        }
        if (missing.isNotEmpty()) {
            throw GradleException("Hydro release build:\n  " + missing.joinToString("\n  "))
        }
    }
}
tasks.matching { it.name.startsWith("pre") && it.name.endsWith("ReleaseBuild") }.configureEach {
    dependsOn(checkReleaseInputs)
}
