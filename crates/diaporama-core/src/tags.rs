//! Identification hors ligne de la musique : tags (lofty), puis nom de fichier. Plan §5.
//!
//! Règle absolue : **ne jamais inventer**. Un champ inconnu reste `None`.

use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::tag::Accessor;
use serde::{Deserialize, Serialize};

/// Provenance d'une proposition (affichée à l'utilisateur avec la confiance).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MusicSource {
    /// Tags du fichier (ID3, APE, Vorbis…).
    Tags,
    /// Déduit d'un nom de fichier « Artiste - Titre.mp3 » : simple supposition.
    FileName,
    /// Saisi ou corrigé par l'utilisateur.
    Manual,
    /// Rien trouvé.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    Partial,
    Low,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicGuess {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub source: MusicSource,
    pub confidence: Confidence,
}

impl MusicGuess {
    pub fn unknown() -> Self {
        Self {
            title: None,
            artist: None,
            source: MusicSource::None,
            confidence: Confidence::None,
        }
    }
}

/// Nettoie une valeur de tag : espaces superflus retirés, chaîne vide convertie en `None`.
/// On ne modifie jamais le contenu autrement (pas de casse, pas de ponctuation) : c'est la
/// valeur de l'utilisateur, affichée telle quelle.
fn clean(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value.and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

/// Lit le titre et l'artiste depuis l'ensemble des tags du fichier (ID3v1/v2, APE, Vorbis…),
/// en gardant la première valeur non vide trouvée pour chaque champ. Toute erreur de lecture
/// (format non reconnu par lofty, fichier illisible) est traitée comme « aucun tag » : cette
/// fonction ne renvoie jamais d'erreur, conformément à la règle « ne jamais inventer » — un
/// fichier illisible n'est pas une raison de deviner, on retombe simplement sur le nom de
/// fichier.
fn read_tags(path: &Path) -> (Option<String>, Option<String>) {
    let tagged_file = match lofty::read_from_path(path) {
        Ok(file) => file,
        Err(_) => return (None, None),
    };

    let mut title = None;
    let mut artist = None;
    for tag in tagged_file.tags() {
        if title.is_none() {
            title = clean(tag.title());
        }
        if artist.is_none() {
            artist = clean(tag.artist());
        }
        if title.is_some() && artist.is_some() {
            break;
        }
    }
    (title, artist)
}

/// Cascade §5.1 lignes 1 à 3 : tags complets (High), tags partiels (Partial, champ manquant à
/// `None`), sinon nom de fichier `Artiste - Titre` (Low) seulement s'il n'y a **aucun** tag,
/// sinon [`MusicGuess::unknown`]. Les valeurs sont nettoyées (espaces) mais jamais complétées.
pub fn guess_from_file(path: &Path) -> MusicGuess {
    let (title, artist) = read_tags(path);

    match (title, artist) {
        (Some(title), Some(artist)) => MusicGuess {
            title: Some(title),
            artist: Some(artist),
            source: MusicSource::Tags,
            confidence: Confidence::High,
        },
        (Some(title), None) => MusicGuess {
            title: Some(title),
            artist: None,
            source: MusicSource::Tags,
            confidence: Confidence::Partial,
        },
        (None, Some(artist)) => MusicGuess {
            title: None,
            artist: Some(artist),
            source: MusicSource::Tags,
            confidence: Confidence::Partial,
        },
        (None, None) => {
            let stem = path.file_stem().and_then(|s| s.to_str());
            if let Some((artist, title)) = stem.and_then(parse_file_name) {
                MusicGuess {
                    title: Some(title),
                    artist: Some(artist),
                    source: MusicSource::FileName,
                    confidence: Confidence::Low,
                }
            } else {
                MusicGuess::unknown()
            }
        }
    }
}

/// Analyse un nom de fichier (sans extension) de la forme `Artiste - Titre` ; `None` sinon.
/// Le séparateur recherché est le premier `" - "` (ou `" – "`, tiret demi-cadratin) rencontré :
/// tout ce qui le précède est l'artiste, tout ce qui le suit (même s'il contient lui-même un
/// tiret) est le titre.
pub fn parse_file_name(stem: &str) -> Option<(String, String)> {
    for sep in [" - ", " – "] {
        if let Some(idx) = stem.find(sep) {
            let artist = stem[..idx].trim();
            let title = stem[idx + sep.len()..].trim();
            if !artist.is_empty() && !title.is_empty() {
                return Some((artist.to_string(), title.to_string()));
            }
        }
    }
    None
}

/// Retire l'accent d'une lettre latine courante (minuscule ou majuscule) ; les ligatures `œ`/`æ`
/// sont développées en deux lettres. Les autres caractères sont laissés inchangés.
fn push_unaccented(out: &mut String, c: char) {
    match c {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' | 'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => {
            out.push('a')
        }
        'ç' | 'Ç' => out.push('c'),
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => out.push('e'),
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => out.push('i'),
        'ñ' | 'Ñ' => out.push('n'),
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Ö' | 'Õ' | 'Ø' => {
            out.push('o')
        }
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => out.push('u'),
        'ý' | 'ÿ' | 'Ý' => out.push('y'),
        'œ' | 'Œ' => out.push_str("oe"),
        'æ' | 'Æ' => out.push_str("ae"),
        other => out.push(other),
    }
}

/// Normalisation pour comparaison floue (casse, accents, ponctuation, « feat. … »). Plan §5.2.
///
/// Minuscules, accents retirés (lettres latines courantes), ponctuation retirée (tout ce qui
/// n'est pas alphanumérique sépare les mots), mots `feat`/`ft`/`featuring` retirés, espaces
/// compactés.
pub fn normalize_for_compare(s: &str) -> String {
    let lowered = s.to_lowercase();
    let mut unaccented = String::with_capacity(lowered.len());
    for c in lowered.chars() {
        push_unaccented(&mut unaccented, c);
    }

    unaccented
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "feat" | "ft" | "featuring"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_file_name_simple() {
        assert_eq!(
            parse_file_name("Daft Punk - One More Time"),
            Some(("Daft Punk".to_string(), "One More Time".to_string()))
        );
    }

    #[test]
    fn parse_file_name_title_with_dash() {
        assert_eq!(
            parse_file_name("Artiste - Partie 1 - Sous-titre"),
            Some(("Artiste".to_string(), "Partie 1 - Sous-titre".to_string()))
        );
    }

    #[test]
    fn parse_file_name_no_separator_is_none() {
        assert_eq!(parse_file_name("MusiqueSansSeparateur"), None);
    }

    #[test]
    fn parse_file_name_empty_side_is_none() {
        assert_eq!(parse_file_name(" - Titre"), None);
        assert_eq!(parse_file_name("Artiste - "), None);
    }

    #[test]
    fn normalize_lowercases_and_strips_accents() {
        assert_eq!(normalize_for_compare("Été Éphémère"), "ete ephemere");
    }

    #[test]
    fn normalize_removes_punctuation() {
        assert_eq!(
            normalize_for_compare("Rock'n'Roll, (Live)!"),
            "rock n roll live"
        );
    }

    #[test]
    fn normalize_removes_feat_variants() {
        assert_eq!(
            normalize_for_compare("Titre (feat. Artiste Invité)"),
            "titre artiste invite"
        );
        assert_eq!(normalize_for_compare("Titre ft. Autre"), "titre autre");
        assert_eq!(
            normalize_for_compare("Titre featuring Autre"),
            "titre autre"
        );
    }

    #[test]
    fn normalize_compacts_whitespace() {
        assert_eq!(
            normalize_for_compare("  Beaucoup    d'espaces  "),
            "beaucoup d espaces"
        );
    }

    #[test]
    fn guess_from_file_missing_file_falls_back_to_filename() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Artiste Test - Titre Test.mp3");
        // Le fichier n'existe pas vraiment : lofty échoue à le lire, donc aucun tag ; le nom de
        // fichier prend le relais (cascade §5.1, ligne 3).
        let guess = guess_from_file(&path);
        assert_eq!(guess.title, Some("Titre Test".to_string()));
        assert_eq!(guess.artist, Some("Artiste Test".to_string()));
        assert_eq!(guess.source, MusicSource::FileName);
        assert_eq!(guess.confidence, Confidence::Low);
    }

    #[test]
    fn guess_from_file_missing_file_no_filename_pattern_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inconnu.mp3");
        let guess = guess_from_file(&path);
        assert_eq!(guess, MusicGuess::unknown());
    }
}
