//! Tests d'intégration de `tags.rs` : cascade §5.1 sur de vrais MP3 (tags ID3 écrits par
//! ffmpeg), pas seulement sur le secours « nom de fichier » déjà couvert par les tests
//! unitaires de `src/tags.rs`.
use std::path::{Path, PathBuf};

use diaporama_core::tags::{self, Confidence, MusicSource};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio")
}

#[test]
fn full_tags_give_high_confidence() {
    let path = fixtures_dir().join("tags_complets.mp3");
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess.title, Some("Titre Complet".to_string()));
    assert_eq!(guess.artist, Some("Artiste Complet".to_string()));
    assert_eq!(guess.source, MusicSource::Tags);
    assert_eq!(guess.confidence, Confidence::High);
}

#[test]
fn title_only_tag_gives_partial_confidence_with_artist_none() {
    let path = fixtures_dir().join("tags_partiels_titre.mp3");
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess.title, Some("Titre Seul".to_string()));
    assert_eq!(guess.artist, None);
    assert_eq!(guess.source, MusicSource::Tags);
    assert_eq!(guess.confidence, Confidence::Partial);
}

#[test]
fn artist_only_tag_gives_partial_confidence_with_title_none() {
    let path = fixtures_dir().join("tags_partiels_artiste.mp3");
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess.title, None);
    assert_eq!(guess.artist, Some("Artiste Seul".to_string()));
    assert_eq!(guess.source, MusicSource::Tags);
    assert_eq!(guess.confidence, Confidence::Partial);
}

#[test]
fn no_tags_and_no_filename_pattern_is_unknown() {
    let path = fixtures_dir().join("tags_absents.mp3");
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess, diaporama_core::tags::MusicGuess::unknown());
}

#[test]
fn no_tags_but_filename_pattern_falls_back_to_filename() {
    let path = fixtures_dir().join("Artiste Test - Titre Test.mp3");
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess.title, Some("Titre Test".to_string()));
    assert_eq!(guess.artist, Some("Artiste Test".to_string()));
    assert_eq!(guess.source, MusicSource::FileName);
    assert_eq!(guess.confidence, Confidence::Low);
}

#[test]
fn fake_mp3_text_file_falls_back_gracefully_without_panicking() {
    let path = fixtures_dir().join("faux.mp3");
    // Pas de tags lisibles (lofty échoue), pas de motif « Artiste - Titre » dans le nom :
    // doit retomber sur « non identifié », jamais paniquer ni inventer une valeur.
    let guess = tags::guess_from_file(&path);
    assert_eq!(guess, diaporama_core::tags::MusicGuess::unknown());
}

#[test]
fn truncated_mp3_does_not_panic() {
    let path = fixtures_dir().join("tronque.mp3");
    // Le fichier d'origine avait des tags complets ; lofty lit généralement les tags ID3 même
    // sur un fichier tronqué (ils sont en tête de fichier) — on vérifie seulement l'absence de
    // panique et la cohérence de la cascade, pas une valeur précise.
    let guess = tags::guess_from_file(&path);
    if let Some(title) = &guess.title {
        assert!(!title.trim().is_empty());
    }
}
