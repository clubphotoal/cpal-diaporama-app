//! Garde-fous de la sortie vidéo, **dans le moteur** (audit 2026-11-30, E1, E2, M-1) : quelle que
//! soit la couche appelante (application, CLI, future interface), `render()` ne peut ni écraser
//! un fichier qui n'est pas un MP4, ni écrire dans le dossier des photos ou sur la musique, ni
//! supprimer un fichier qui n'a pas été créé par lui.
//!
//! - [`check_output`] : extension `.mp4` obligatoire, liste de refus explicite (catalogue et
//!   fichiers Lightroom, photos), cible existante acceptée seulement si c'est un MP4 (signature
//!   `ftyp`), refus de la musique, de toute photo et de tout le dossier source (sous-dossiers
//!   compris), en chemins canoniques.
//! - [`part_path`] : le fichier de travail est `<sortie>.cpal-part` ; son extension (`cpal-part`)
//!   n'est pas `part` : ni le `.part` d'un navigateur, ni le nettoyage des `*.part` d'une autre
//!   application du club (CPAL Video) ne peuvent le toucher.
//! - [`remove_part_file`] : ne supprime qu'un fichier de ce nom, précisément désigné.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::photos::PhotoItem;

/// Suffixe du fichier de travail (ajouté au nom complet de la sortie).
pub const PART_SUFFIX: &str = ".cpal-part";

/// Extensions qu'aucune sortie ne peut porter (en plus de l'obligation d'être `.mp4`) : catalogue
/// et fichiers Lightroom, métadonnées, négatifs et photos.
pub const PROTECTED_EXTENSIONS: [&str; 8] = [
    "lrcat",
    "lrcat-data",
    "lrdata",
    "lrtemplate",
    "lrlibrary",
    "xmp",
    "dng",
    "jpg",
];

/// Refus d'une sortie : le message est en français et destiné à l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct OutputRefused(pub String);

/// Chemin du fichier de travail de `output` : `<sortie>.cpal-part`, dans le même dossier.
pub fn part_path(output: &Path) -> PathBuf {
    let mut name = output
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(PART_SUFFIX);
    output.with_file_name(name)
}

/// Vrai si `path` porte le nom d'un fichier de travail de ce moteur ([`PART_SUFFIX`]).
pub fn is_own_part_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.len() > PART_SUFFIX.len() && n.ends_with(PART_SUFFIX))
}

/// Supprime **ce** fichier de travail, et rien d'autre : le chemin doit porter le suffixe
/// [`PART_SUFFIX`] et désigner un fichier ordinaire (jamais un lien symbolique ni un dossier).
/// Renvoie `Ok(true)` si le fichier a été supprimé, `Ok(false)` s'il n'existait pas ou si le
/// chemin n'est pas un fichier de travail du moteur (E2 : plus aucun nettoyage par motif).
pub fn remove_part_file(path: &Path) -> std::io::Result<bool> {
    if !is_own_part_name(path) {
        return Ok(false);
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {
            std::fs::remove_file(path)?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Chemin canonique, même si la fin n'existe pas encore. Les composants sont parcourus de gauche
/// à droite : chaque composant existant est canonisé (liens symboliques résolus, casse du disque,
/// `/var` -> `/private/var`), `..` remonte d'un cran sur le chemin déjà résolu, `.` est ignoré, et
/// les composants qui n'existent pas encore sont ajoutés tels quels. Le résultat ne dépend donc
/// pas de la façon dont le système traite `dossier_absent/..` (erreur sous Linux, tolérée ailleurs).
fn canonical_lenient(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut result = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            Component::Normal(part) => {
                result.push(part);
                if let Ok(canon) = result.canonicalize() {
                    result = canon;
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// Vrai si `path` commence par la signature d'un MP4 (`ftyp` aux octets 4 à 8).
pub fn is_mp4_file(path: &Path) -> std::io::Result<bool> {
    let mut head = [0u8; 8];
    let mut file = std::fs::File::open(path)?;
    match file.read_exact(&mut head) {
        Ok(()) => Ok(&head[4..8] == b"ftyp"),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

fn refuse<T>(message: impl Into<String>) -> Result<T, OutputRefused> {
    Err(OutputRefused(message.into()))
}

/// Contrôle la sortie `output` d'un rendu qui lira `music` et `photos` (voir la note de module).
/// À appeler **avant** toute écriture ; `render()` l'appelle toujours.
pub fn check_output(
    output: &Path,
    music: &Path,
    photos: &[PhotoItem],
) -> Result<(), OutputRefused> {
    let name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() {
        return refuse("Le nom du fichier vidéo est vide.");
    }

    let lower = name.to_lowercase();
    let extension = Path::new(&lower)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if PROTECTED_EXTENSIONS.contains(&extension) {
        return refuse(format!(
            "Refus d'écrire « {name} » : l'extension .{extension} est réservée à Lightroom et aux photos. Choisissez un nom de vidéo en .mp4."
        ));
    }
    if extension != "mp4" {
        return refuse(format!(
            "Refus d'écrire « {name} » : la vidéo doit porter l'extension .mp4."
        ));
    }

    if let Ok(meta) = std::fs::symlink_metadata(output) {
        if meta.file_type().is_symlink() {
            // On ne suit jamais un lien : il pourrait désigner un catalogue.
            return refuse(format!(
                "Refus d'écrire « {name} » : c'est un lien symbolique. Choisissez un autre nom."
            ));
        }
        if !meta.is_file() {
            return refuse(format!(
                "Refus d'écrire « {name} » : ce n'est pas un fichier. Choisissez un autre nom."
            ));
        }
        match is_mp4_file(output) {
            Ok(true) => {}
            Ok(false) => {
                return refuse(format!(
                    "Refus d'écraser « {name} » : ce fichier existe et n'est pas une vidéo MP4. Choisissez un autre nom."
                ));
            }
            Err(e) => {
                return refuse(format!(
                    "Refus d'écraser « {name} » : le fichier existant est illisible ({e})."
                ));
            }
        }
    }

    // Le fichier de travail est écrit par ffmpeg avec `-y` : jamais à travers un lien ni sur un
    // dossier. (Un fichier ordinaire du même nom est un reste de ce moteur : il est remplacé.)
    if let Ok(meta) = std::fs::symlink_metadata(part_path(output))
        && !meta.file_type().is_file()
    {
        return refuse(format!(
            "Refus d'écrire : « {name}{PART_SUFFIX} » existe et n'est pas un fichier ordinaire."
        ));
    }

    let target = canonical_lenient(output);
    let part = canonical_lenient(&part_path(output));
    let music_canon = canonical_lenient(music);
    if target == music_canon || part == music_canon {
        return refuse("Refus d'écrire la vidéo sur le fichier de musique.");
    }

    let mut source_dirs: Vec<PathBuf> = Vec::new();
    for photo in photos {
        let photo_canon = canonical_lenient(&photo.path);
        if target == photo_canon || part == photo_canon {
            return refuse(format!(
                "Refus d'écrire la vidéo sur la photo « {} ».",
                photo.path.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        if let Some(parent) = photo_canon.parent()
            && !source_dirs.iter().any(|d| d == parent)
        {
            source_dirs.push(parent.to_path_buf());
        }
    }
    for dir in &source_dirs {
        if target.starts_with(dir) || part.starts_with(dir) {
            return refuse(format!(
                "Refus d'écrire la vidéo dans le dossier des photos ou l'un de ses sous-dossiers ({}) : choisissez un autre dossier.",
                dir.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn photo(path: PathBuf) -> PhotoItem {
        PhotoItem {
            path,
            width: 1,
            height: 1,
            orientation: 1,
            taken: None,
            id: None,
            author: None,
            title: None,
        }
    }

    fn mp4_stub(path: &Path) {
        std::fs::write(path, b"\0\0\0\x18ftypisom\0\0\0\0isomiso2").unwrap();
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        photos: Vec<PhotoItem>,
        music: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("export/sous")).unwrap();
        std::fs::create_dir_all(root.join("sortie")).unwrap();
        let p = root.join("export/0001.jpg");
        std::fs::write(&p, b"jpeg").unwrap();
        let music = root.join("musique/m.mp3");
        std::fs::create_dir_all(music.parent().unwrap()).unwrap();
        std::fs::write(&music, b"mp3").unwrap();
        Fixture {
            _dir: dir,
            root,
            photos: vec![photo(p)],
            music,
        }
    }

    fn refused(f: &Fixture, output: &Path) -> String {
        check_output(output, &f.music, &f.photos)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn accepts_a_new_mp4_outside_the_source_folder() {
        let f = fixture();
        assert!(check_output(&f.root.join("sortie/v.mp4"), &f.music, &f.photos).is_ok());
        // Dossier de sortie pas encore créé.
        assert!(check_output(&f.root.join("neuf/a/v.MP4"), &f.music, &f.photos).is_ok());
    }

    #[test]
    fn refuses_a_dotdot_path_through_a_missing_folder_back_into_the_source() {
        let f = fixture();
        let out = f.root.join("export/absent/../autre/v.mp4");
        assert!(refused(&f, &out).contains("Refus"));
        // Même chemin lexical qui ressort du dossier source : accepté.
        let ok = f.root.join("export/absent/../../sortie/v.mp4");
        assert!(check_output(&ok, &f.music, &f.photos).is_ok());
    }

    #[test]
    fn accepts_overwriting_an_existing_mp4() {
        let f = fixture();
        let out = f.root.join("sortie/v.mp4");
        mp4_stub(&out);
        assert!(check_output(&out, &f.music, &f.photos).is_ok());
    }

    #[test]
    fn refuses_protected_and_non_mp4_extensions() {
        let f = fixture();
        for name in [
            "Test.lrcat",
            "Test.lrcat-data",
            "x.lrdata",
            "p.lrtemplate",
            "b.lrlibrary",
            "a.xmp",
            "a.dng",
            "a.jpg",
            "A.JPG",
            "v.mov",
            "sans_extension",
        ] {
            let message = refused(&f, &f.root.join("sortie").join(name));
            assert!(message.contains("Refus"), "{name}: {message}");
        }
    }

    #[test]
    fn refuses_an_existing_target_that_is_not_an_mp4() {
        let f = fixture();
        let out = f.root.join("sortie/faux.mp4");
        std::fs::write(&out, b"SQLite format 3\0 contenu du catalogue").unwrap();
        assert!(refused(&f, &out).contains("n'est pas une vidéo MP4"));
        assert_eq!(
            std::fs::read(&out).unwrap(),
            b"SQLite format 3\0 contenu du catalogue"
        );
        // Fichier vide ou trop court : jamais écrasé non plus.
        let tiny = f.root.join("sortie/vide.mp4");
        std::fs::write(&tiny, b"").unwrap();
        assert!(refused(&f, &tiny).contains("n'est pas une vidéo MP4"));
        // Dossier portant le nom.
        let dir = f.root.join("sortie/dossier.mp4");
        std::fs::create_dir(&dir).unwrap();
        assert!(refused(&f, &dir).contains("pas un fichier"));
    }

    #[test]
    fn refuses_the_music_a_photo_and_the_source_folder() {
        let f = fixture();
        // Musique : même chemin (extension changée pour passer le contrôle d'extension).
        let music_mp4 = f.root.join("musique/m.mp4");
        mp4_stub(&music_mp4);
        let job_music = &music_mp4;
        assert!(
            check_output(&f.root.join("musique/m.mp4"), job_music, &f.photos)
                .unwrap_err()
                .to_string()
                .contains("musique")
        );
        // Photo (mêmes chemins, passés pour des `.mp4`).
        let photo_mp4 = f.root.join("export/photo.mp4");
        mp4_stub(&photo_mp4);
        let photos = vec![photo(photo_mp4.clone())];
        assert!(
            check_output(&photo_mp4, &f.music, &photos)
                .unwrap_err()
                .to_string()
                .contains("photo")
        );
        // Dossier source, sous-dossier, `..`.
        for out in [
            f.root.join("export/v.mp4"),
            f.root.join("export/sous/v.mp4"),
            f.root.join("export/sous/../v.mp4"),
            f.root.join("export/nouveau/profond/v.mp4"),
            f.root.join("sortie/../export/v.mp4"),
        ] {
            assert!(
                refused(&f, &out).contains("dossier des photos"),
                "{}",
                out.display()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks_into_the_source_folder_and_symlinked_targets() {
        let f = fixture();
        // Dossier de sortie qui est un lien vers le dossier source.
        std::os::unix::fs::symlink(f.root.join("export"), f.root.join("lien")).unwrap();
        assert!(refused(&f, &f.root.join("lien/v.mp4")).contains("dossier des photos"));
        // Cible qui est un lien vers un fichier du dossier source.
        let target = f.root.join("sortie/v.mp4");
        std::os::unix::fs::symlink(&f.photos[0].path, &target).unwrap();
        assert!(refused(&f, &target).contains("lien symbolique"));
    }

    #[test]
    fn part_path_uses_the_own_marker_and_removal_is_exact() {
        let f = fixture();
        let out = f.root.join("sortie/v.mp4");
        let part = part_path(&out);
        assert_eq!(part.file_name().unwrap(), "v.mp4.cpal-part");
        assert!(is_own_part_name(&part));
        // L'autre application du club supprime tous les `*.part` de son dossier de sortie.
        assert_ne!(part.extension().unwrap(), "part");
        assert!(!part.to_string_lossy().ends_with(".part"));

        // Les fichiers d'autrui ne sont jamais supprimés, même désignés précisément.
        let foreign = f.root.join("sortie/telechargement.zip.part");
        let plain = f.root.join("sortie/v.mp4.part");
        std::fs::write(&foreign, b"x").unwrap();
        std::fs::write(&plain, b"x").unwrap();
        assert!(!remove_part_file(&foreign).unwrap());
        assert!(!remove_part_file(&plain).unwrap());
        assert!(foreign.exists() && plain.exists());

        // Le nôtre : supprimé ; absent : Ok(false).
        std::fs::write(&part, b"x").unwrap();
        assert!(remove_part_file(&part).unwrap());
        assert!(!part.exists());
        assert!(!remove_part_file(&part).unwrap());
        // Un dossier de ce nom n'est pas touché.
        std::fs::create_dir(&part).unwrap();
        assert!(!remove_part_file(&part).unwrap());
        assert!(part.is_dir());
    }
}
