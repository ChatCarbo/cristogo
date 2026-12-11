<p align="center"><img src="docs/logo.png" alt="Logo CristoGo" width="160"></p>

# CristoGo

Application Android gratuite, rapide et sobre pour se déplacer sur tout le réseau
Navigo (Île-de-France, zones 1 à 5, Transilien compris). Itinéraires calculés hors
ligne ou composés à la main, avec des lignes, modes et gares à éviter. Aucune
statistique, aucune collecte, aucun service Google.

> Projet en cours de développement : étape 2 (calcul d'itinéraire RAPTOR).

## Organisation

```
Cargo.toml                 workspace Rust
crates/
  cristogo-raptor/         format du paquet horaires et algorithme RAPTOR, sans I/O
  cristogo-builder/        CLI : GTFS IDFM -> paquets de données
.github/workflows/         tests Rust, construction des données
```

À venir : `cristogo-core`, `cristogo-realtime`, `cristogo-ffi` (UniFFI), `android/`
(Kotlin/Compose + MapLibre Native) et `relay/` (Worker Cloudflare).

## Construire les paquets de données

Il faut Rust (https://rustup.rs). Puis :

```sh
curl -L -o IDFM-gtfs.zip https://eu.ftp.opendatasoft.com/stif/GTFS/IDFM-gtfs.zip
cargo run --release -p cristogo-builder -- --gtfs IDFM-gtfs.zip --out out
```

Le dossier `out/` contient :

| Fichier | Contenu |
|---|---|
| `network.sqlite` | lignes, gares (regroupées), recherche FTS5 sans accents, tracés |
| `timetable-base.bin` | horaires métro, RER, Transilien, tram, câble, bus parisiens |
| `timetable-full.bin` | tous les horaires, bus de banlieue compris |
| `*.zst` | versions compressées, publiées pour l'app |
| `manifest.json` | version, jours couverts, tailles et empreintes SHA-256 |
| `rapport.md` | mesures : tailles, lignes ferrées, gares hors forfait Navigo, TER, bus de base |

Options : `--start AAAA-MM-JJ` (premier jour, aujourd'hui par défaut), `--days 14`.

Sur GitHub, le workflow **Données** (onglet Actions, « Run workflow ») fait la même
chose et affiche le rapport dans le résumé de l'exécution.

## Calcul d'itinéraire

`cristogo-raptor` implémente RAPTOR : il donne en une passe les trajets les plus
rapides pour 0, 1, 2… correspondances, avec des lignes, modes et gares à éviter,
et les courses de la veille qui circulent après minuit.

```sh
# temps de calcul sur un vrai paquet (médiane, 95e centile)
cargo run --release -p cristogo-raptor --example mesure -- out/timetable-base.bin
# mesures criterion sur un réseau synthétique
cargo bench -p cristogo-raptor
```

## Tests

```sh
cargo test --workspace
```

Le test `croise` compare RAPTOR à une recherche exhaustive sur 1 000 trajets
tirés au hasard dans des réseaux aléatoires.

## Licence et données

Code sous licence GPL-3.0-or-later (voir `LICENSE`).

Données horaires : Île-de-France Mobilités, publiées sous Licence Ouverte Etalab 2.0.
