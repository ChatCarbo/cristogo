# JNA et liaisons UniFFI : appelées par réflexion depuis le code natif.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class io.github.chatcarbo.cristogo.core.** { *; }
-dontwarn java.awt.**
# MapLibre
-keep class org.maplibre.** { *; }
