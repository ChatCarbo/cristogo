<p align="center"><img src="docs/logo.png" alt="Logo CristoGo" width="160"></p>

# CristoGo

Application Android gratuite, rapide et sobre pour se déplacer sur tout le réseau
Navigo (Île-de-France, zones 1 à 5, Transilien compris). Itinéraires calculés hors
ligne ou composés à la main, avec des lignes, modes et gares à éviter. Aucune
statistique, aucune collecte, aucun service Google.

> Projet en cours de développement : étape 3 (première version de l'app Android).

## Organisation

```
Cargo.toml                 workspace Rust
crates/
  cristogo-raptor/         format du paquet horaires et algorithme RAPTOR, sans I/O
  cristogo-builder/        CLI : GTFS IDFM -> paquets de données
  cristogo-core/           réseau (SQLite), recherche de gares, itinéraires
  cristogo-ffi/            façade UniFFI appelée par l'app (Kotlin)
android/                   app Kotlin/Jetpack Compose + MapLibre Native
.github/workflows/         tests Rust, APK Android, construction des données
```

À venir : `cristogo-realtime` (temps réel PRIM) et `relay/` (Worker Cloudflare).

## Construire les paquets de données

Il faut Rust (https://rustup.rs). Puis :

```sh
curl -L -o IDFM-gtfs.zip https://eu.ftp.opendatasoft.com/stif/GTFS/IDFM-gtfs.zip
cargo run --release -p cristogo-builder -- --gtfs IDFM-gtfs.zip --out out
```

Le dossier `out/` contient (tailles du 11/12/2026 : 1,5 Mo + 7,9 Mo compressés) :

| Fichier | Contenu |
|---|---|
| `network.sqlite` | lignes, gares (regroupées), recherche FTS5 sans accents, tracés |
| `timetable.bin` | tous les horaires : métro, RER, Transilien, TER, tram, câble et tous les bus |
| `*.zst` | versions compressées, publiées pour l'app |
| `manifest.json` | version, jours couverts, tailles et empreintes SHA-256 |
| `rapport.md` | mesures : tailles, lignes ferrées, gares hors forfait Navigo, TER, temps de calcul |

Options : `--start AAAA-MM-JJ` (premier jour, aujourd'hui par défaut), `--days 14`.

Sur GitHub, le workflow **Données** (onglet Actions, « Run workflow ») fait la même
chose et affiche le rapport dans le résumé de l'exécution.

## Calcul d'itinéraire

`cristogo-raptor` implémente RAPTOR : il donne en une passe les trajets les plus
rapides pour 0, 1, 2… correspondances, avec des lignes, modes et gares à éviter,
et les courses de la veille qui circulent après minuit.

```sh
# temps de calcul sur un vrai paquet (médiane, 95e centile)
cargo run --release -p cristogo-raptor --example mesure -- out/timetable.bin
# mesures criterion sur un réseau synthétique
cargo bench -p cristogo-raptor
```

## App Android

Outils à installer une fois : Rust, les cibles Android
(`rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`),
`cargo install cargo-ndk`, un JDK 17 et le SDK Android avec le NDK r30
(Android Studio > Settings > Android SDK > SDK Tools > « NDK (Side by side) »).

```sh
# 1. paquets de données (une fois par semaine suffit), écrits dans out/
cargo run --release -p cristogo-builder -- --gtfs IDFM-gtfs.zip --out out
# 2. APK de debug : Gradle compile aussi le cœur Rust et génère les liaisons Kotlin
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/30.0.16248370
cd android && ./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-arm64-v8a-debug.apk
```

Pour aller plus vite en développement, mettre `cristogo.abis=arm64-v8a` dans
`android/gradle.properties`. Android Studio ouvre directement le dossier `android/`.

Sur GitHub, le workflow **Android** produit l'APK de debug à chaque push (onglet
Actions, artefact `apk`).

## Tests

```sh
cargo test --workspace
```

Le test `croise` compare RAPTOR à une recherche exhaustive sur 1 000 trajets
tirés au hasard dans des réseaux aléatoires.

## Licence et données

Code sous licence GPL-3.0-or-later (voir `LICENSE`).

Données horaires : Île-de-France Mobilités, publiées sous Licence Ouverte Etalab 2.0.
