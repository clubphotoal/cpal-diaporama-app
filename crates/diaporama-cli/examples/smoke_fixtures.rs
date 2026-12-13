//! Génère les données synthétiques du test de fumée de la CI (`tools/smoke-test.sh`) : un dossier
//! d'export Lightroom factice (JPEG unis avec XMP/IPTC) et une musique (sinusoïde WAV de 26 s).
//! Aucun média réel n'est versionné ni utilisé.
//!
//! Usage : `cargo run --release -p diaporama-cli --example smoke_fixtures -- <dossier-de-sortie>`
//! (crée `<sortie>/Sortie de fumée/` et `<sortie>/musique.wav`).

#![allow(dead_code)]

#[path = "../../diaporama-core/tests/common/lightroom_export.rs"]
mod lightroom_export;

use std::path::PathBuf;

fn main() {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage : smoke_fixtures <dossier-de-sortie>");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&out).expect("création du dossier de sortie");
    lightroom_export::build_lightroom_export(&out.join("Sortie de fumée"));
    // 6 photos x 4 s = 24 s au minimum.
    lightroom_export::write_sine_wav(&out.join("musique.wav"), 26, 44_100);
    println!("Données de test écrites dans {}", out.display());
}
