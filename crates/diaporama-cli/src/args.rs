//! Analyse des arguments (écrite à la main : deux usages, quelques options).

use std::ffi::OsString;
use std::path::PathBuf;

use diaporama_core::compose::Background;

pub const USAGE: &str = "\
Usage :
  diaporama-cli <dossier-images> <musique> <sortie.mp4> [--preview] [--force]
                [--skip-unreadable] [--credits lightroom|none] [--title T] [--author A] [--subtitle S]
                [--end-text T | --no-end-page] [--background white|black]
  diaporama-cli --project <project.json> <sortie.mp4> [--preview] [--force]
                [--skip-unreadable] [--end-text T | --no-end-page] [--background white|black]

Rend une vidéo synchronisée sur la musique à partir d'un dossier de JPEG exportés par
Lightroom Classic (paramètre « CPAL Diaporama »).

Options :
  --preview            aperçu 960x540 rapide au lieu du rendu final 1080p30
  --force              remplace une vidéo MP4 existante (sans cette option, une sortie qui
                       existe déjà est refusée ; un fichier existant qui n'est pas un MP4 est
                       toujours refusé)
  --skip-unreadable    ignore (avec un avertissement) les photos disparues ou illisibles ;
                       par défaut, la moindre photo manquante ou illisible est une erreur
  --credits MODE       lightroom (défaut) : titres et auteur lus dans les fichiers ;
                       none : aucun titre de photo, auteur à fournir avec --author
  --title T            titre du diaporama (défaut : nom du dossier)
  --author A           auteur du diaporama (défaut : auteur des photos)
  --subtitle S         sous-titre de la page titre (défaut : aucun)
  --end-text T         texte de la page de fin, 3 lignes au plus (« \\n » sépare les lignes ;
                       défaut : « Merci de votre attention »). Le crédit musical, s'il est
                       confirmé, s'y ajoute après un filet
  --no-end-page        pas de page de fin : la vidéo se termine sur 2 s de fond
  --background COULEUR white (défaut) : fond blanc, texte noir ; black : fond noir, texte blanc
                       (toute la vidéo)
  --project FICHIER    utilise un project.json existant (titres, ordre, exclusions, page de fin
                       et fond du projet ; --end-text, --no-end-page et --background les
                       remplacent)
  -h, --help           affiche cette aide

La sortie doit être un fichier .mp4, jamais la musique, une photo ni dans le dossier des
photos (ni un catalogue ou un fichier Lightroom).

Codes de sortie : 0 succès, 1 erreur, 2 usage.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Credits {
    Lightroom,
    None,
}

/// Page de fin et fond demandés en ligne de commande (D-38, D-39) ; ce qui n'est pas donné
/// reste celui du projet (ou le défaut : page de fin activée, fond blanc).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub end_text: Option<String>,
    pub no_end_page: bool,
    pub background: Option<Background>,
}

impl Look {
    /// Applique les options à la présentation du projet.
    pub fn apply(&self, presentation: &mut diaporama_core::project::Presentation) {
        if let Some(text) = &self.end_text {
            presentation.end_page.enabled = true;
            presentation.end_page.text = diaporama_core::project::limit_end_text(text);
        }
        if self.no_end_page {
            presentation.end_page.enabled = false;
        }
        if let Some(background) = self.background {
            presentation.background = background;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Folder {
        folder: PathBuf,
        music: PathBuf,
        output: PathBuf,
        preview: bool,
        force: bool,
        skip_unreadable: bool,
        credits: Credits,
        title: Option<String>,
        author: Option<String>,
        subtitle: Option<String>,
        look: Look,
    },
    Project {
        project: PathBuf,
        output: PathBuf,
        preview: bool,
        force: bool,
        skip_unreadable: bool,
        look: Look,
    },
    Help,
}

/// Valeur d'une option de texte : doit être de l'Unicode valide.
fn text_value(name: &str, value: OsString) -> Result<String, String> {
    value
        .into_string()
        .map_err(|_| format!("La valeur de --{name} n'est pas du texte Unicode valide."))
}

/// Analyse `args` (sans le nom du programme). L'erreur est un message d'usage en français.
/// Les arguments sont des `OsString` (F-12) : un chemin non Unicode est accepté tel quel.
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Result<Command, String> {
    let mut positional: Vec<OsString> = Vec::new();
    let mut preview = false;
    let mut force = false;
    let mut skip_unreadable = false;
    let mut credits: Option<Credits> = None;
    let mut title = None;
    let mut author = None;
    let mut subtitle = None;
    let mut project: Option<OsString> = None;
    let mut look = Look::default();

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        // Un argument non Unicode ne peut pas être une option : c'est un chemin.
        let Some(text) = arg.to_str() else {
            positional.push(arg);
            continue;
        };
        if text == "-h" || text == "--help" {
            return Ok(Command::Help);
        }
        if text == "--" {
            positional.extend(iter.by_ref());
            break;
        }
        let Some(flag) = text.strip_prefix("--") else {
            positional.push(arg);
            continue;
        };
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(OsString::from(v))),
            None => (flag.to_string(), None),
        };
        let name = name.as_str();
        for (switch, slot) in [
            ("preview", &mut preview),
            ("force", &mut force),
            ("skip-unreadable", &mut skip_unreadable),
            ("no-end-page", &mut look.no_end_page),
        ] {
            if name == switch {
                if inline.is_some() {
                    return Err(format!("L'option --{switch} n'a pas de valeur."));
                }
                *slot = true;
            }
        }
        if matches!(
            name,
            "preview" | "force" | "skip-unreadable" | "no-end-page"
        ) {
            continue;
        }
        if !matches!(
            name,
            "credits" | "title" | "author" | "subtitle" | "project" | "end-text" | "background"
        ) {
            return Err(format!("Option inconnue : --{name}"));
        }
        let value = match inline {
            Some(v) => v,
            None => iter
                .next()
                .ok_or_else(|| format!("L'option --{name} attend une valeur."))?,
        };
        if name == "project" {
            project = Some(value);
            continue;
        }
        let value = text_value(name, value)?;
        match name {
            "credits" => {
                credits = Some(match value.as_str() {
                    "lightroom" => Credits::Lightroom,
                    "none" => Credits::None,
                    _ => return Err("--credits attend « lightroom » ou « none ».".into()),
                });
            }
            "title" => title = Some(value),
            "author" => author = Some(value),
            "subtitle" => subtitle = Some(value),
            "end-text" => look.end_text = Some(value.replace("\\n", "\n")),
            _ => {
                look.background = Some(match value.as_str() {
                    "white" => Background::White,
                    "black" => Background::Black,
                    _ => return Err("--background attend « white » ou « black ».".into()),
                });
            }
        }
    }
    if look.no_end_page && look.end_text.is_some() {
        return Err("--end-text et --no-end-page s'excluent.".into());
    }

    if let Some(project) = project {
        if credits.is_some() || title.is_some() || author.is_some() || subtitle.is_some() {
            return Err(
                "Avec --project, --credits, --title, --author et --subtitle ne sont pas admises. \
                 Options admises : --preview, --force, --skip-unreadable, --end-text, \
                 --no-end-page et --background."
                    .into(),
            );
        }
        // Le fichier du projet peut aussi être donné en premier argument positionnel.
        let [output] = <[OsString; 1]>::try_from(positional)
            .map_err(|_| "Avec --project : <sortie.mp4> attendu (un seul argument).".to_string())?;
        return Ok(Command::Project {
            project: project.into(),
            output: output.into(),
            preview,
            force,
            skip_unreadable,
            look,
        });
    }

    let [folder, music, output] = <[OsString; 3]>::try_from(positional)
        .map_err(|_| "Il faut <dossier-images> <musique> <sortie.mp4>.".to_string())?;
    Ok(Command::Folder {
        folder: folder.into(),
        music: music.into(),
        output: output.into(),
        preview,
        force,
        skip_unreadable,
        credits: credits.unwrap_or(Credits::Lightroom),
        title,
        author,
        subtitle,
        look,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn folder_usage_with_options() {
        let cmd = p(&[
            "d",
            "m.mp3",
            "o.mp4",
            "--preview",
            "--credits",
            "none",
            "--title=T",
            "--author",
            "A",
        ])
        .unwrap();
        assert_eq!(
            cmd,
            Command::Folder {
                folder: "d".into(),
                music: "m.mp3".into(),
                output: "o.mp4".into(),
                preview: true,
                force: false,
                skip_unreadable: false,
                credits: Credits::None,
                title: Some("T".into()),
                author: Some("A".into()),
                subtitle: None,
                look: Look::default(),
            }
        );
    }

    #[test]
    fn end_page_and_background_options() {
        let Command::Folder { look, .. } = p(&[
            "d",
            "m",
            "o",
            "--end-text",
            "Fin\\nbonne soirée",
            "--background=black",
        ])
        .unwrap() else {
            panic!("dossier attendu");
        };
        assert_eq!(look.end_text.as_deref(), Some("Fin\nbonne soirée"));
        assert_eq!(look.background, Some(Background::Black));
        assert!(!look.no_end_page);

        let Command::Project { look, .. } =
            p(&["--project", "p.json", "o.mp4", "--no-end-page"]).unwrap()
        else {
            panic!("projet attendu");
        };
        assert!(look.no_end_page && look.end_text.is_none() && look.background.is_none());

        assert!(p(&["d", "m", "o", "--no-end-page", "--end-text", "x"]).is_err());
        assert!(p(&["d", "m", "o", "--background", "rouge"]).is_err());
        assert!(p(&["d", "m", "o", "--no-end-page=1"]).is_err());
        assert!(p(&["d", "m", "o", "--end-text"]).is_err());
    }

    #[test]
    fn look_is_applied_to_the_presentation() {
        use diaporama_core::project::Presentation;
        let mut pres = Presentation::default();
        Look::default().apply(&mut pres);
        assert_eq!(pres, Presentation::default());
        Look {
            end_text: Some("A\nB\nC\nD".into()),
            background: Some(Background::Black),
            ..Look::default()
        }
        .apply(&mut pres);
        assert_eq!(pres.end_page.text, "A\nB\nC");
        assert_eq!(pres.background, Background::Black);
        Look {
            no_end_page: true,
            ..Look::default()
        }
        .apply(&mut pres);
        assert!(!pres.end_page.enabled);
    }

    #[test]
    fn force_and_skip_unreadable_are_switches() {
        let Command::Folder {
            force,
            skip_unreadable,
            ..
        } = p(&["d", "m", "o.mp4", "--force", "--skip-unreadable"]).unwrap()
        else {
            panic!("dossier attendu");
        };
        assert!(force && skip_unreadable);
        let Command::Project {
            force,
            skip_unreadable,
            ..
        } = p(&["--project", "p.json", "o.mp4", "--force"]).unwrap()
        else {
            panic!("projet attendu");
        };
        assert!(force && !skip_unreadable);
        assert!(p(&["d", "m", "o", "--force=1"]).is_err());
        assert!(p(&["d", "m", "o", "--skip-unreadable=oui"]).is_err());
    }

    /// F-12 : un chemin non Unicode est un argument comme un autre, sans panique.
    #[cfg(unix)]
    #[test]
    fn non_unicode_paths_are_accepted() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(b"/tmp/caf\xe9".to_vec());
        let cmd = parse([
            bad.clone(),
            OsString::from("m.mp3"),
            OsString::from("o.mp4"),
        ])
        .unwrap();
        assert!(matches!(cmd, Command::Folder { folder, .. } if folder.as_os_str() == bad));
        // Une valeur de texte non Unicode est refusée proprement.
        assert!(parse([OsString::from("--title"), bad.clone()]).is_err());
        // Le fichier de projet peut être non Unicode.
        let cmd = parse([
            OsString::from("--project"),
            bad.clone(),
            OsString::from("o"),
        ])
        .unwrap();
        assert!(matches!(cmd, Command::Project { project, .. } if project.as_os_str() == bad));
    }

    #[test]
    fn options_may_come_first() {
        assert!(matches!(
            p(&["--preview", "d", "m", "o"]).unwrap(),
            Command::Folder {
                preview: true,
                credits: Credits::Lightroom,
                ..
            }
        ));
    }

    #[test]
    fn project_usage() {
        assert_eq!(
            p(&["--project", "p.json", "o.mp4", "--preview"]).unwrap(),
            Command::Project {
                project: "p.json".into(),
                output: "o.mp4".into(),
                preview: true,
                force: false,
                skip_unreadable: false,
                look: Look::default()
            }
        );
        assert!(p(&["--project", "p.json"]).is_err());
    }

    /// Le message de refus nomme les options refusées et toutes celles qui sont admises.
    #[test]
    fn project_refusal_lists_the_accepted_options() {
        let base = ["--project", "p.json", "o.mp4"];
        let accepted: [&[&str]; 6] = [
            &["--preview"],
            &["--force"],
            &["--skip-unreadable"],
            &["--end-text", "Fin"],
            &["--no-end-page"],
            &["--background", "black"],
        ];
        for refused in [
            ["--credits", "none"],
            ["--title", "x"],
            ["--author", "x"],
            ["--subtitle", "x"],
        ] {
            let message = p(&[&base[..], &refused].concat()).unwrap_err();
            let (no, yes) = message.split_once("Options admises :").unwrap();
            assert!(no.contains(refused[0]), "{message}");
            for option in accepted {
                assert!(yes.contains(option[0]), "{message}");
            }
        }
        for option in accepted {
            assert!(p(&[&base[..], option].concat()).is_ok(), "{option:?}");
        }
    }

    #[test]
    fn errors_and_help() {
        assert!(p(&[]).is_err());
        assert!(p(&["a", "b"]).is_err());
        assert!(p(&["a", "b", "c", "d"]).is_err());
        assert!(
            p(&["a", "b", "c", "--nope"])
                .unwrap_err()
                .contains("--nope")
        );
        assert!(p(&["a", "b", "c", "--credits", "x"]).is_err());
        assert!(p(&["a", "b", "c", "--title"]).is_err());
        assert_eq!(p(&["--help"]).unwrap(), Command::Help);
        assert_eq!(p(&["a", "-h"]).unwrap(), Command::Help);
    }
}
