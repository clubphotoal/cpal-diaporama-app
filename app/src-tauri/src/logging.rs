//! Journaux : `<données>/CPAL Diaporama/logs/`, rotation quotidienne, 7 fichiers, niveau info.
//! Au niveau info, l'application n'écrit ni titre de photo ni nom d'auteur. Le répertoire
//! personnel de l'utilisateur est remplacé par « ~ » dans chaque ligne (M-4), y compris dans les
//! messages d'ffmpeg (lancé avec `-loglevel warning`) : un journal joint à une demande d'aide ne
//! révèle pas le nom de session. Les noms de fichiers du membre peuvent en revanche apparaître
//! dans une erreur d'ffmpeg ou d'écriture.

use std::io::Write;
use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;

/// Remplace `home` (et sa variante à barres obliques) par `~`. Sans effet si `home` est vide ou
/// réduit à une racine.
pub fn redact(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_string();
    }
    let mut out = text.replace(home, "~");
    let slashed = home.replace('\\', "/");
    if slashed != home {
        out = out.replace(&slashed, "~");
    }
    out
}

/// Écrivain qui masque le répertoire personnel avant d'écrire. `tracing-subscriber` formate
/// chaque événement dans un tampon et l'écrit d'un seul bloc : un chemin n'est jamais coupé.
struct Redacting<W> {
    inner: W,
    home: Option<String>,
}

impl<W: Write> Write for Redacting<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match &self.home {
            Some(home) => {
                let text = String::from_utf8_lossy(buf);
                self.inner.write_all(redact(&text, home).as_bytes())?;
            }
            None => self.inner.write_all(buf)?,
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[derive(Clone)]
struct MakeRedacting {
    inner: tracing_appender::non_blocking::NonBlocking,
    home: Option<String>,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for MakeRedacting {
    type Writer = Redacting<tracing_appender::non_blocking::NonBlocking>;

    fn make_writer(&'a self) -> Self::Writer {
        Redacting {
            inner: self.inner.clone(),
            home: self.home.clone(),
        }
    }
}

/// Initialise les journaux ; renvoie le garde à conserver jusqu'à la fin du programme.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    std::fs::create_dir_all(log_dir).ok()?;
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .max_log_files(7)
        .filename_prefix("cpal-diaporama")
        .filename_suffix("log")
        .build(log_dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let writer = MakeRedacting {
        inner: writer,
        home: dirs::home_dir().map(|h| h.to_string_lossy().into_owned()),
    };
    let subscriber = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .finish();
    tracing::subscriber::set_global_default(subscriber).ok()?;

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panique : {info}");
        previous(info);
    }));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "démarrage");
    Some(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_directory_becomes_a_tilde() {
        assert_eq!(
            redact("Input #1 from '/Users/marie/Musique/a.mp3'", "/Users/marie"),
            "Input #1 from '~/Musique/a.mp3'"
        );
        assert_eq!(
            redact(
                r"C:\Users\marie\AppData et C:/Users/marie/x",
                r"C:\Users\marie"
            ),
            r"~\AppData et ~/x"
        );
        assert_eq!(redact("rien", ""), "rien");
        assert_eq!(redact("/a/b", "/"), "/a/b");
    }

    #[test]
    fn the_writer_redacts_every_line() {
        let mut out = Vec::new();
        {
            let mut w = Redacting {
                inner: &mut out,
                home: Some("/home/marie".into()),
            };
            w.write_all(b"ouvert /home/marie/Photos\n").unwrap();
        }
        assert_eq!(String::from_utf8(out).unwrap(), "ouvert ~/Photos\n");
    }
}
