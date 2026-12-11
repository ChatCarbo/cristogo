//! Bibliothèque de `cristogo-builder` : GTFS -> paquets de données CristoGo.

pub mod build;
pub mod classify;
pub mod gtfs;
pub mod network;
pub mod report;

use anyhow::{Context, Result};
use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Options de construction.
pub struct Options {
    pub gtfs: PathBuf,
    pub out: PathBuf,
    pub start: NaiveDate,
    pub days: u32,
    pub zstd_level: i32,
}

/// Construit tous les paquets dans `opts.out` et renvoie le modèle produit.
pub fn run(opts: &Options) -> Result<build::Model> {
    let t0 = Instant::now();
    let start = opts.start;
    let window = build::Window {
        start,
        days: opts.days,
    };

    eprintln!("Lecture du GTFS {}…", opts.gtfs.display());
    let g = gtfs::Gtfs::load(&opts.gtfs)?;
    eprintln!(
        "  {} lignes, {} arrêts, {} courses, {} horaires ({:.1} s)",
        g.routes.len(),
        g.stops.len(),
        g.trips.len(),
        g.stop_times.len(),
        t0.elapsed().as_secs_f64()
    );

    eprintln!(
        "Construction des paquets du {start} sur {} jours…",
        opts.days
    );
    let model = build::build(&g, window);

    std::fs::create_dir_all(&opts.out)?;
    let generated = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let version = format!("{}-{}", start.format("%Y%m%d"), opts.days);
    let meta = [
        ("version", version.clone()),
        ("generated_at", generated.clone()),
        ("service_start", start.to_string()),
        ("service_days", opts.days.to_string()),
        (
            "source",
            "Île-de-France Mobilités, GTFS, Licence Ouverte Etalab 2.0".to_string(),
        ),
    ];

    let net = opts.out.join("network.sqlite");
    network::write(&net, &g, &model, &meta)?;
    let base = opts.out.join("timetable-base.bin");
    let full = opts.out.join("timetable-full.bin");
    std::fs::write(&base, model.base.to_bytes())?;
    std::fs::write(&full, model.full.to_bytes())?;

    // Vérifie que les paquets se relisent.
    for p in [&base, &full] {
        let bytes = cristogo_raptor::format::AlignedBytes::new(&std::fs::read(p)?);
        cristogo_raptor::Timetable::from_bytes(bytes.as_bytes())
            .with_context(|| format!("relecture de {}", p.display()))?;
    }

    let mut files = Vec::new();
    for p in [&net, &base, &full] {
        files.push(compress(p, opts.zstd_level)?);
    }
    let manifest = serde_json::json!({
        "format": 1,
        "version": version,
        "generated_at": generated,
        "service_start": start.to_string(),
        "service_days": opts.days,
        "attribution": "Données : Île-de-France Mobilités, Licence Ouverte Etalab 2.0",
        "files": files,
    });
    std::fs::write(
        opts.out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;

    let rapport = report::render(&g, &model, window, &files, t0.elapsed());
    std::fs::write(opts.out.join("rapport.md"), &rapport)?;
    eprintln!(
        "Terminé en {:.1} s. Rapport : {}",
        t0.elapsed().as_secs_f64(),
        opts.out.join("rapport.md").display()
    );
    Ok(model)
}

#[derive(serde::Serialize, Clone)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub compressed_name: String,
    pub compressed_size: u64,
    /// Empreinte du fichier décompressé, vérifiée par l'app après décompression.
    pub sha256: String,
    pub compressed_sha256: String,
}

fn compress(path: &Path, level: i32) -> Result<FileInfo> {
    let data = std::fs::read(path)?;
    let z = zstd::encode_all(&data[..], level)?;
    let zpath = PathBuf::from(format!("{}.zst", path.display()));
    std::fs::write(&zpath, &z)?;
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    Ok(FileInfo {
        compressed_name: format!("{name}.zst"),
        name,
        size: data.len() as u64,
        compressed_size: z.len() as u64,
        sha256: hex::encode(Sha256::digest(&data)),
        compressed_sha256: hex::encode(Sha256::digest(&z)),
    })
}
