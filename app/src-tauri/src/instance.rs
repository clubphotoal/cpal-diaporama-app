//! Instance unique (audit E2) : verrou de fichier exclusif dans `data_root`, sans plugin Tauri
//! supplémentaire (D-03). Deux instances écriraient dans les mêmes projets et réglages, et la
//! seconde supprimerait au lancement le fichier de travail du rendu de la première.
//!
//! Le verrou est libéré par le système à la fin du processus, même après un arrêt brutal.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

pub const LOCK_FILE: &str = "instance.lock";

/// Message affiché (et la seconde instance se ferme) quand une autre instance tient le verrou.
pub const ALREADY_RUNNING: &str = "CPAL Diaporama est déjà ouvert sur cet ordinateur. Utilisez la fenêtre déjà ouverte : cette seconde fenêtre va se fermer.";

#[derive(Debug)]
pub enum LockError {
    /// Une autre instance tient le verrou.
    Busy,
    /// Verrou impossible à créer (dossier en lecture seule…) : l'application continue sans.
    Io(std::io::Error),
}

/// Verrou tenu tant que cette valeur existe.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    pub fn acquire(data_root: &Path) -> Result<Self, LockError> {
        std::fs::create_dir_all(data_root).map_err(LockError::Io)?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(data_root.join(LOCK_FILE))
            .map_err(LockError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(TryLockError::WouldBlock) => Err(LockError::Busy),
            Err(TryLockError::Error(e)) => Err(LockError::Io(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_instance_is_refused_until_the_first_ends() {
        let dir = tempfile::tempdir().unwrap();
        let first = InstanceLock::acquire(dir.path()).unwrap();
        assert!(matches!(
            InstanceLock::acquire(dir.path()),
            Err(LockError::Busy)
        ));
        drop(first);
        assert!(InstanceLock::acquire(dir.path()).is_ok());
    }

    #[test]
    fn unusable_folder_does_not_report_busy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("fichier");
        std::fs::write(&file, b"x").unwrap();
        assert!(matches!(
            InstanceLock::acquire(&file.join("sous")),
            Err(LockError::Io(_))
        ));
    }
}
