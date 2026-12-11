plugins {
    id("com.android.application") version "9.5.3" apply false
    // Avec AGP 9, Kotlin est intégré : seul le plugin du compilateur Compose est
    // déclaré, et sa version fixe celle de Kotlin.
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0" apply false
}
