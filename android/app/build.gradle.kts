import org.openapitools.generator.gradle.plugin.tasks.GenerateTask

plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
    alias(libs.plugins.ksp)
    alias(libs.plugins.openapi)
    alias(libs.plugins.room)
    alias(libs.plugins.serialization)
}

android {
    namespace = "app.raffdrive"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    defaultConfig {
        // For ever: a phone sees another ID as another app. The server knows it too, as the address
        // that leads back to the app after a login.
        applicationId = "app.raffdrive"
        minSdk = 26
        targetSdk = 37
        // Every upload to a store needs a higher number, so the release workflow counts them.
        versionCode = System.getenv("RAFF_BUILD")?.toInt() ?: 1
        // The one of the server. `./ship versions` tells whether the next release has a new app at all.
        versionName = Regex("""(?m)^version = "(.+)"$""")
            .find(rootDir.resolve("../server/Cargo.toml").readText())!!.groupValues[1]
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // The key is not in this project. Without one the app is built, but no phone takes it.
            signingConfig = System.getenv("RAFF_KEYSTORE")?.let { file ->
                signingConfigs.create("release") {
                    storeFile = File(file)
                    storePassword = System.getenv("RAFF_KEYSTORE_PASSWORD")
                    keyAlias = "raff"
                    keyPassword = System.getenv("RAFF_KEYSTORE_PASSWORD")
                }
            }
        }
    }
    // Lets people choose a language for this app alone, from Android 13 on.
    androidResources { generateLocaleConfig = true }
    // Dates follow the language of our words, so every language has to be there.
    bundle { language { enableSplit = false } }
    buildFeatures {
        aidl = true
        compose = true
        buildConfig = true
    }
    lint {
        warningsAsErrors = true
        // A new version of a library comes when we choose it, not in the middle of something else.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
    }
    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

kotlin {
    jvmToolchain(17)
    compilerOptions {
        allWarningsAsErrors = true
    }
}

room3 {
    schemaDirectory("$projectDir/schemas")
}

// What the server answers, made from the same description as the website's code. The questions are
// our own, in Api.kt: the ready-made ones are 15,000 lines more.
openApiGenerate {
    generatorName = "kotlin"
    library = "jvm-okhttp4"
    inputSpec = rootDir.resolve("../web/openapi.json")
    packageName = "app.raffdrive.api"
    skipValidateSpec = true // it wants a sentence for every answer without content
    generateModelTests = false
    generateModelDocumentation = false
    globalProperties = mapOf("models" to "")
    typeMappings = mapOf("java.util.UUID" to "kotlin.String", "UUID" to "kotlin.String", "file" to "kotlin.String")
    configOptions = mapOf(
        "serializationLibrary" to "kotlinx_serialization",
        "dateLibrary" to "string",
        "enumPropertyNaming" to "original",
        "sourceFolder" to ""
    )
}

androidComponents.onVariants { variant ->
    val api = tasks.named<GenerateTask>("openApiGenerate")
    variant.sources.kotlin?.addGeneratedSourceDirectory(api, GenerateTask::outputDir)
}

// Exactly what is in the finished app, for the search for known security holes and licences.
// After a change of a library: ./gradlew :app:dependencies --write-locks
configurations.configureEach { if (name == "releaseRuntimeClasspath") resolutionStrategy.activateDependencyLocking() }

// One style of writing. `./gradlew format` puts it right.
val ktlint = configurations.create("ktlint")
for ((name, options) in mapOf("style" to emptyList(), "format" to listOf("--format"))) {
    tasks.register<JavaExec>(name) {
        classpath = ktlint
        mainClass = "com.pinterest.ktlint.Main"
        args = options + listOf("--log-level=error", "src/**/*.kt", "*.kts")
    }
}

dependencies {
    ktlint(libs.ktlint)

    implementation(platform(libs.compose.bom))
    implementation(libs.activity)
    implementation(libs.browser)
    implementation(libs.coil)
    implementation(libs.coil.gif)
    implementation(libs.coil.okhttp)
    implementation(libs.exif)
    implementation(libs.icons)
    implementation(libs.lifecycle)
    implementation(libs.markdown)
    implementation(libs.markdown.code)
    implementation(libs.material)
    implementation(libs.media.okhttp)
    implementation(libs.media.player)
    implementation(libs.media.surface)
    implementation(libs.navigation)
    implementation(libs.okhttp)
    implementation(libs.okhttp.coroutines)
    implementation(libs.push)
    implementation(libs.push.google)
    implementation(libs.room)
    implementation(libs.serialization)
    implementation(libs.splash)
    implementation(libs.sqlite)
    implementation(libs.work)
    implementation(libs.zoom)
    ksp(libs.room.compiler)
    // We do not use it ourselves. Media3 asks for one with a known hole (GHSA-xxph-c9ww-hj94).
    constraints { implementation(libs.guava) }

    testImplementation(libs.junit)
    testImplementation(libs.okhttp.server)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.okhttp.server)
    androidTestImplementation(libs.test.compose)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.uiautomator)
    debugImplementation(libs.test.manifest)
}
