// The Android plugin brings an older Kotlin along. This one counts.
buildscript {
    dependencies {
        classpath(libs.kotlin)
    }
}

plugins {
    alias(libs.plugins.android) apply false
    alias(libs.plugins.compose) apply false
    alias(libs.plugins.ksp) apply false
    alias(libs.plugins.openapi) apply false
    alias(libs.plugins.room) apply false
    alias(libs.plugins.serialization) apply false
}
