//! Mises à jour automatiques, avec l'accord de l'usager (canaux « stable » et « bêta »).
//!
//! Principes : aucune requête automatique tant que l'usager n'a pas choisi un canal (le bouton
//! « Vérifier les mises à jour » vaut accord pour une seule vérification) ; un seul fichier
//! JSON statique servi par les releases (jamais `api.github.com`), au plus une fois par 24 h en
//! automatique et 60 s d'écart entre deux vérifications manuelles ; jamais de retour en arrière.
//! Le greffon officiel `tauri-plugin-updater` n'est utilisé que d'ici (côté Rust) : aucune
//! permission `updater:*` n'est accordée à l'interface, les adresses sont figées ci-dessous et la
//! signature minisign est obligatoire. Ce module contient la logique pure (testée sans réseau) ;
//! l'état (réglages, mise à jour trouvée) est dans `state.rs`.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::state::Backend;
use crate::views::{UpdateInfo, UpdateProgress, UpdateStatus};

/// Clé publique minisign (contenu du fichier `.pub` produit par `npm run tauri signer generate`).
/// Identifiant minisign 48498F3764F73659 ; doit être identique à `plugins.updater.pubkey` de
/// `tauri.conf.json` (test ci-dessous). Vide = mises à jour désactivées (aucune requête).
pub const UPDATER_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ4NDk4RjM3NjRGNzM2NTkKUldSWk52ZGtONDlKU0pQcXRNbC9MNzV6Y0FSZGdKSzNLUzVFVHVwMXdPdk9GbUJYcytreHhwbFQK";

/// Dernière version stable (manifeste joint à chaque release).
pub const STABLE_ENDPOINT: &str =
    "https://github.com/clubphotoal/cpal-diaporama-app/releases/latest/download/manifeste.json";
/// `max(dernière bêta, dernière stable)`, maintenu par le workflow `canaux.yml`.
pub const BETA_ENDPOINT: &str =
    "https://github.com/clubphotoal/cpal-diaporama-app/releases/download/canal-beta/beta.json";

/// Écart minimal entre deux vérifications automatiques.
pub const AUTO_INTERVAL_S: u64 = 24 * 3600;
/// Écart minimal entre deux vérifications manuelles.
pub const MANUAL_INTERVAL_S: u64 = 60;
/// Délai d'attente réseau d'une vérification.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// Délai d'attente du téléchargement de l'installateur.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Longueur maximale des notes conservées (en caractères).
pub const MAX_NOTES_CHARS: usize = 4000;

pub const MSG_NETWORK: &str =
    "Impossible de vérifier les mises à jour pour le moment. Réessayez plus tard.";
pub const MSG_NOT_PUBLISHED: &str =
    "Aucune version n'a été trouvée sur GitHub pour le moment. Réessayez plus tard.";
pub const MSG_TOO_SOON: &str = "Une vérification vient d'avoir lieu. Patientez une minute.";
pub const MSG_INSTALLING: &str = "Une mise à jour est déjà en cours d'installation.";
pub const MSG_NO_UPDATE: &str = "Aucune mise à jour à installer.";
pub const MSG_NOT_INSTALLABLE: &str =
    "L'installation automatique n'est pas offerte sur ce système.";
pub const MSG_RENDERING: &str =
    "Une vidéo est en cours de création : installez la mise à jour une fois qu'elle est terminée.";

/// Choix de l'usager. `Ask` : question pas encore posée (aucune requête).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    #[default]
    Ask,
    Off,
    Stable,
    Beta,
}

impl UpdateMode {
    pub fn as_str(self) -> &'static str {
        match self {
            UpdateMode::Ask => "ask",
            UpdateMode::Off => "off",
            UpdateMode::Stable => "stable",
            UpdateMode::Beta => "beta",
        }
    }

    /// Valeur lue dans les réglages ; toute valeur inconnue vaut `Ask` (aucune requête).
    pub fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("off") => UpdateMode::Off,
            Some("stable") => UpdateMode::Stable,
            Some("beta") => UpdateMode::Beta,
            _ => UpdateMode::Ask,
        }
    }

    /// Le mode autorise des requêtes réseau.
    pub fn is_active(self) -> bool {
        matches!(self, UpdateMode::Stable | UpdateMode::Beta)
    }
}

/// Une clé publique est embarquée.
pub fn has_pubkey() -> bool {
    !UPDATER_PUBKEY.trim().is_empty()
}

/// Les mises à jour existent : installateur distribué (macOS, Windows) et clé publique présente.
pub fn supported() -> bool {
    (cfg!(target_os = "macos") || cfg!(target_os = "windows")) && has_pubkey()
}

/// Canal d'une vérification. Sans canal choisi (`Ask`, `Off`), une vérification manuelle suit
/// celui de la version installée : bêta pour une bêta, stable sinon. Le réglage ne change pas.
pub fn check_channel(mode: UpdateMode, current: &str, manual: bool) -> UpdateMode {
    if mode.is_active() || !manual {
        mode
    } else if is_prerelease(current) {
        UpdateMode::Beta
    } else {
        UpdateMode::Stable
    }
}

/// Secondes Unix actuelles.
pub fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Vérification permise maintenant ? Jamais en mode `Ask`/`Off`. Une horloge revenue en arrière
/// (dernière vérification dans le futur) n'empêche pas la vérification : l'horodatage écrit
/// avant la requête la ramène à l'heure courante.
pub fn should_check(now: u64, last: Option<u64>, mode: UpdateMode, manual: bool) -> bool {
    if !mode.is_active() {
        return false;
    }
    let min = if manual {
        MANUAL_INTERVAL_S
    } else {
        AUTO_INTERVAL_S
    };
    match last {
        None => true,
        Some(last) if last > now => true,
        Some(last) => now - last >= min,
    }
}

/// Adresse figée du canal (`None` pour `Ask`/`Off`). En build de développement seulement,
/// `CPAL_UPDATE_ENDPOINT` la remplace (essais avec un faux serveur local).
pub fn endpoint_for(mode: UpdateMode) -> Option<String> {
    let url = match mode {
        UpdateMode::Stable => STABLE_ENDPOINT,
        UpdateMode::Beta => BETA_ENDPOINT,
        UpdateMode::Ask | UpdateMode::Off => return None,
    };
    #[cfg(debug_assertions)]
    if let Ok(over) = std::env::var("CPAL_UPDATE_ENDPOINT")
        && !over.trim().is_empty()
    {
        return Some(over);
    }
    Some(url.to_string())
}

fn parse_version(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v.trim().trim_start_matches('v')).ok()
}

/// Pré-version (bêta) d'après la version (`1.3.0-beta.1`).
pub fn is_prerelease(version: &str) -> bool {
    parse_version(version).is_some_and(|v| !v.pre.is_empty())
}

/// `candidate` est strictement plus récente que `current` (semver : `1.3.0-beta.1 < 1.3.0`).
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Une version trouvée doit-elle être proposée ? Jamais un retour en arrière ni une bêta sur le
/// canal stable ; la version « ignorée » n'est proposée qu'à la demande de l'usager (`manual`).
pub fn accept_candidate(
    current: &str,
    candidate: &str,
    mode: UpdateMode,
    skipped: Option<&str>,
    manual: bool,
) -> bool {
    if !mode.is_active() || !is_newer(current, candidate) {
        return false;
    }
    if mode == UpdateMode::Stable && is_prerelease(candidate) {
        return false;
    }
    if !manual
        && skipped.is_some_and(|s| s.trim_start_matches('v') == candidate.trim_start_matches('v'))
    {
        return false;
    }
    true
}

/// Notes en texte brut, de taille raisonnable (jamais interprétées comme du HTML par l'interface).
pub fn truncate_notes(notes: &str) -> String {
    let notes = notes.replace("\r\n", "\n").replace('\r', "\n");
    let notes = notes.trim();
    if notes.chars().count() <= MAX_NOTES_CHARS {
        return notes.to_string();
    }
    let cut: String = notes.chars().take(MAX_NOTES_CHARS).collect();
    format!("{}…", cut.trim_end())
}

/// Description affichée de la mise à jour trouvée.
pub fn info_from(update: &tauri_plugin_updater::Update) -> UpdateInfo {
    UpdateInfo {
        version: update.version.clone(),
        prerelease: is_prerelease(&update.version),
        notes: truncate_notes(update.body.as_deref().unwrap_or("")),
        date: update.date.and_then(|d| {
            d.format(&time::format_description::well_known::Rfc3339)
                .ok()
        }),
    }
}

/// Vérification réseau (une seule requête vers le fichier statique du canal). L'horodatage a déjà
/// été écrit par `Backend::claim_update_check` : un échec n'est jamais réessayé avant le créneau
/// suivant. Appelée seulement quand `claim_update_check` a rendu le mode.
pub async fn fetch<R: Runtime>(
    app: &AppHandle<R>,
    mode: UpdateMode,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let Some(endpoint) = endpoint_for(mode) else {
        return Ok(None);
    };
    let url: url::Url = endpoint.parse().map_err(|_| MSG_NETWORK.to_string())?;
    let mut builder = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|e| log_error("adresse refusée", &e))?
        .timeout(CHECK_TIMEOUT);
    if !supported() {
        // Linux est absent du manifeste : on lit la version d'une plateforme publiée, pour
        // information seulement (`install` refuse).
        builder = builder.target("windows-x86_64");
    }
    let updater = builder
        .build()
        .map_err(|e| log_error("préparation impossible", &e))?;
    let found = updater.check().await.map_err(|e| {
        let message = log_error("vérification échouée", &e);
        match e {
            // Réponse reçue, mais pas de manifeste (aucune version publiée sur ce canal).
            tauri_plugin_updater::Error::ReleaseNotFound => MSG_NOT_PUBLISHED.to_string(),
            _ => message,
        }
    })?;
    Ok(found.map(|mut u| {
        // Le délai de 10 s ne vaut que pour la vérification ; le téléchargement a le sien.
        u.timeout = Some(DOWNLOAD_TIMEOUT);
        u
    }))
}

fn log_error(what: &str, e: &dyn std::fmt::Display) -> String {
    tracing::warn!("mises à jour, {what} : {e}");
    MSG_NETWORK.to_string()
}

/// Commande `check_update` : voir le contrat. Retourne l'état après vérification.
pub async fn check<R: Runtime>(
    app: &AppHandle<R>,
    backend: &Arc<Backend>,
    manual: bool,
) -> Result<UpdateStatus, String> {
    let Some(mode) = backend.claim_update_check(now_s(), manual)? else {
        return Ok(backend.update_status());
    };
    tracing::info!(
        "vérification des mises à jour ({}, canal {})",
        if manual { "manuelle" } else { "automatique" },
        mode.as_str()
    );
    let found = fetch(app, mode).await?;
    backend.store_found_update(found, mode, manual);
    Ok(backend.update_status())
}

/// Commande `install_update` : télécharge (signature vérifiée par le greffon) puis installe la
/// mise à jour trouvée par la dernière vérification. Sous Windows l'installateur ferme
/// l'application ; sous macOS l'interface appelle ensuite `restart_app`.
pub async fn install<R: Runtime>(app: &AppHandle<R>, backend: &Arc<Backend>) -> Result<(), String> {
    if !supported() {
        return Err(MSG_NOT_INSTALLABLE.into());
    }
    // Verrou pris jusqu'à la fin : ni rendu ni seconde installation pendant ce temps.
    let _guard = backend.begin_install()?;
    let update = backend.pending_update().ok_or(MSG_NO_UPDATE)?;
    let info = info_from(&update);
    let emit = |p: UpdateProgress| {
        let _ = app.emit("update://progress", p);
    };
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                if last_emit.elapsed() >= Duration::from_millis(100) {
                    last_emit = Instant::now();
                    emit(UpdateProgress {
                        phase: "download",
                        downloaded,
                        total,
                    });
                }
            },
            || {},
        )
        .await
        .map_err(|e| {
            tracing::warn!("mises à jour, téléchargement échoué : {e}");
            "Le téléchargement de la mise à jour a échoué. Réessayez plus tard.".to_string()
        })?;
    emit(UpdateProgress {
        phase: "download",
        downloaded: bytes.len() as u64,
        total: Some(bytes.len() as u64),
    });
    // Le canal a pu changer pendant le téléchargement (la mise à jour trouvée est alors oubliée) :
    // on n'installe pas une bêta en mode stable.
    if backend
        .pending_update()
        .is_none_or(|u| u.version != update.version)
    {
        return Err(MSG_NO_UPDATE.into());
    }
    emit(UpdateProgress {
        phase: "install",
        downloaded: bytes.len() as u64,
        total: Some(bytes.len() as u64),
    });
    // Sous Windows l'installateur ferme le processus : on arrête la vérification du son en
    // cours et on écrit le journal avant.
    backend.cancel_sound_check();
    tracing::info!("mise à jour {} : installation lancée", info.version);
    update.install(&bytes).map_err(|e| {
        tracing::warn!("mises à jour, installation échouée : {e}");
        "L'installation de la mise à jour a échoué.".to_string()
    })?;
    tracing::info!("mise à jour installée");
    backend.mark_update_installed(info);
    emit(UpdateProgress {
        phase: "done",
        downloaded: bytes.len() as u64,
        total: Some(bytes.len() as u64),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Backend;

    const DAY: u64 = AUTO_INTERVAL_S;

    #[test]
    fn no_check_unless_the_user_chose_a_channel() {
        for mode in [UpdateMode::Ask, UpdateMode::Off] {
            assert!(!should_check(1_000_000, None, mode, false));
            assert!(!should_check(1_000_000, None, mode, true));
        }
        assert!(should_check(1_000_000, None, UpdateMode::Stable, false));
        assert!(should_check(1_000_000, None, UpdateMode::Beta, true));
    }

    #[test]
    fn automatic_checks_wait_a_full_day() {
        let last = 1_000_000;
        assert!(!should_check(
            last + DAY - 1,
            Some(last),
            UpdateMode::Stable,
            false
        ));
        assert!(should_check(
            last + DAY,
            Some(last),
            UpdateMode::Stable,
            false
        ));
    }

    #[test]
    fn manual_checks_wait_sixty_seconds() {
        let last = 1_000_000;
        assert!(!should_check(last + 59, Some(last), UpdateMode::Beta, true));
        assert!(should_check(last + 60, Some(last), UpdateMode::Beta, true));
        assert!(!should_check(
            last + 60,
            Some(last),
            UpdateMode::Beta,
            false
        ));
    }

    #[test]
    fn clock_set_back_does_not_block_checks() {
        assert!(should_check(
            100,
            Some(5_000_000),
            UpdateMode::Stable,
            false
        ));
    }

    #[test]
    fn mode_parsing_defaults_to_ask() {
        assert_eq!(UpdateMode::from_setting(None), UpdateMode::Ask);
        assert_eq!(UpdateMode::from_setting(Some("n'importe")), UpdateMode::Ask);
        assert_eq!(UpdateMode::from_setting(Some("off")), UpdateMode::Off);
        assert_eq!(UpdateMode::from_setting(Some("stable")), UpdateMode::Stable);
        assert_eq!(UpdateMode::from_setting(Some("beta")), UpdateMode::Beta);
        for m in [
            UpdateMode::Ask,
            UpdateMode::Off,
            UpdateMode::Stable,
            UpdateMode::Beta,
        ] {
            assert_eq!(UpdateMode::from_setting(Some(m.as_str())), m);
            assert_eq!(serde_json::to_value(m).unwrap(), m.as_str());
        }
    }

    #[test]
    fn endpoints_are_fixed_per_channel() {
        assert_eq!(endpoint_for(UpdateMode::Ask), None);
        assert_eq!(endpoint_for(UpdateMode::Off), None);
        // Sans variable d'environnement, ce sont les constantes (la variable n'est lue qu'en debug).
        if std::env::var("CPAL_UPDATE_ENDPOINT").is_err() {
            assert_eq!(
                endpoint_for(UpdateMode::Stable).as_deref(),
                Some(STABLE_ENDPOINT)
            );
            assert_eq!(
                endpoint_for(UpdateMode::Beta).as_deref(),
                Some(BETA_ENDPOINT)
            );
        }
        assert!(STABLE_ENDPOINT.starts_with("https://github.com/"));
        assert!(BETA_ENDPOINT.starts_with("https://github.com/"));
        assert!(!STABLE_ENDPOINT.contains("api.github.com"));
        assert!(!BETA_ENDPOINT.contains("api.github.com"));
    }

    #[test]
    fn semver_order_never_goes_backwards() {
        assert!(is_newer("1.2.0", "1.3.0"));
        assert!(is_newer("1.3.0-beta.1", "1.3.0"));
        assert!(is_newer("1.3.0-beta.1", "1.3.0-beta.2"));
        assert!(is_newer("1.2.9", "v1.3.0-beta.1"));
        assert!(!is_newer("1.3.0", "1.3.0-beta.1"));
        assert!(!is_newer("1.3.0", "1.3.0"));
        assert!(!is_newer("1.3.0", "1.2.9"));
        assert!(!is_newer("1.3.0", "pas une version"));
        assert!(!is_newer("incompris", "1.3.0"));
    }

    #[test]
    fn prerelease_comes_from_the_version() {
        assert!(is_prerelease("1.3.0-beta.1"));
        assert!(is_prerelease("v1.3.0-rc.2"));
        assert!(!is_prerelease("1.3.0"));
        assert!(!is_prerelease("n'importe quoi"));
    }

    #[test]
    fn candidates_are_filtered() {
        let ok =
            |cur, cand, mode, skipped, manual| accept_candidate(cur, cand, mode, skipped, manual);
        // Stable : une version plus récente passe, une bêta non, un retour en arrière non.
        assert!(ok("1.2.0", "1.3.0", UpdateMode::Stable, None, false));
        assert!(!ok(
            "1.2.0",
            "1.3.0-beta.1",
            UpdateMode::Stable,
            None,
            false
        ));
        assert!(!ok("1.3.0", "1.3.0-beta.1", UpdateMode::Beta, None, true));
        assert!(!ok("1.3.0", "1.3.0", UpdateMode::Beta, None, true));
        // Bêta : bêta plus récente ou stable plus récente.
        assert!(ok("1.2.0", "1.3.0-beta.1", UpdateMode::Beta, None, false));
        assert!(ok("1.3.0-beta.1", "1.3.0", UpdateMode::Beta, None, false));
        // Passer de bêta à stable n'installe rien de plus ancien.
        assert!(!ok("1.4.0-beta.1", "1.3.0", UpdateMode::Stable, None, true));
        // Mode inactif : jamais.
        assert!(!ok("1.2.0", "1.3.0", UpdateMode::Off, None, true));
        assert!(!ok("1.2.0", "1.3.0", UpdateMode::Ask, None, false));
    }

    #[test]
    fn skipped_version_is_hidden_unless_manual() {
        assert!(!accept_candidate(
            "1.2.0",
            "1.3.0",
            UpdateMode::Stable,
            Some("1.3.0"),
            false
        ));
        assert!(!accept_candidate(
            "1.2.0",
            "1.3.0",
            UpdateMode::Stable,
            Some("v1.3.0"),
            false
        ));
        assert!(accept_candidate(
            "1.2.0",
            "1.3.0",
            UpdateMode::Stable,
            Some("1.3.0"),
            true
        ));
        // Une version plus récente que celle ignorée est proposée.
        assert!(accept_candidate(
            "1.2.0",
            "1.4.0",
            UpdateMode::Stable,
            Some("1.3.0"),
            false
        ));
    }

    #[test]
    fn notes_are_plain_text_and_bounded() {
        assert_eq!(truncate_notes("  a\r\nb\r  "), "a\nb");
        assert_eq!(truncate_notes(""), "");
        // Le HTML n'est pas interprété ici : il reste du texte (l'interface l'affiche comme tel).
        assert_eq!(truncate_notes("<b>x</b>"), "<b>x</b>");
        let long = "é".repeat(MAX_NOTES_CHARS + 50);
        let cut = truncate_notes(&long);
        assert_eq!(cut.chars().count(), MAX_NOTES_CHARS + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn unsupported_without_a_public_key() {
        // La clé n'existe pas encore : aucune requête possible.
        assert_eq!(supported(), has_pubkey() && !cfg!(target_os = "linux"));
        if UPDATER_PUBKEY.is_empty() {
            assert!(!supported());
        }
    }

    #[test]
    fn public_key_constant_matches_tauri_conf() {
        // release.yml lit plugins.updater.pubkey ; le code lit UPDATER_PUBKEY : les deux doivent concorder.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let in_conf = conf["plugins"]["updater"]["pubkey"].as_str().unwrap_or("");
        assert_eq!(in_conf.trim(), UPDATER_PUBKEY.trim());
    }

    fn backend(root: &std::path::Path) -> Backend {
        Backend::new(crate::paths::Paths::new(
            root.join("data"),
            root.join("cache"),
        ))
    }

    #[test]
    fn timestamp_is_written_before_the_request_and_throttles_retries() {
        let root = tempfile::tempdir().unwrap();
        let b = backend(root.path());
        // Aucun choix : rien, et aucun horodatage.
        assert_eq!(b.claim_update_check_with(true, 1_000_000, false), Ok(None));
        assert_eq!(b.update_status().last_check, None);

        b.set_update_mode(UpdateMode::Stable);
        // Non pris en charge (Linux, clé absente) : aucune requête.
        assert_eq!(b.claim_update_check_with(false, 1_000_000, false), Ok(None));
        assert_eq!(b.update_status().last_check, None);

        // Première vérification : permise, horodatage déjà enregistré (un échec ne se rejoue pas).
        assert_eq!(
            b.claim_update_check_with(true, 1_000_000, false),
            Ok(Some(UpdateMode::Stable))
        );
        assert_eq!(b.update_status().last_check, Some(1_000_000));
        assert_eq!(b.claim_update_check_with(true, 1_000_100, false), Ok(None));
        assert_eq!(
            b.claim_update_check_with(true, 1_000_030, true),
            Err(MSG_TOO_SOON.to_string())
        );
        assert_eq!(
            b.claim_update_check_with(true, 1_000_060, true),
            Ok(Some(UpdateMode::Stable))
        );
        assert_eq!(
            b.claim_update_check_with(true, 1_000_060 + DAY, false),
            Ok(Some(UpdateMode::Stable))
        );
        // Persisté dans settings.json.
        let saved = std::fs::read_to_string(root.path().join("data/settings.json")).unwrap();
        assert!(saved.contains("update_last_check"));
    }

    #[test]
    fn manual_check_follows_the_installed_version_without_a_channel() {
        for mode in [UpdateMode::Ask, UpdateMode::Off] {
            assert_eq!(check_channel(mode, "1.2.0-beta.1", true), UpdateMode::Beta);
            assert_eq!(check_channel(mode, "1.2.0", true), UpdateMode::Stable);
            assert_eq!(check_channel(mode, "1.2.0", false), mode);
        }
        // Un canal choisi l'emporte toujours.
        assert_eq!(
            check_channel(UpdateMode::Stable, "1.2.0-beta.1", true),
            UpdateMode::Stable
        );
        assert_eq!(
            check_channel(UpdateMode::Beta, "1.2.0", true),
            UpdateMode::Beta
        );
    }

    #[test]
    fn manual_check_is_allowed_when_automatic_updates_are_off() {
        let root = tempfile::tempdir().unwrap();
        let b = backend(root.path());
        b.set_update_mode(UpdateMode::Off);
        let channel = check_channel(UpdateMode::Off, env!("CARGO_PKG_VERSION"), true);
        assert_eq!(b.claim_update_check_with(true, 1_000_000, false), Ok(None));
        assert_eq!(
            b.claim_update_check_with(true, 1_000_000, true),
            Ok(Some(channel))
        );
        // Plancher de 60 s, réglage inchangé, toujours rien d'automatique.
        assert_eq!(
            b.claim_update_check_with(true, 1_000_030, true),
            Err(MSG_TOO_SOON.to_string())
        );
        assert_eq!(b.update_status().mode, UpdateMode::Off);
        assert_eq!(
            b.claim_update_check_with(true, 1_000_000 + 2 * DAY, false),
            Ok(None)
        );
    }

    #[test]
    fn unreadable_settings_are_never_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        // Lecture impossible (erreur d'accès, pas un JSON invalide que le moteur met de côté).
        std::fs::create_dir_all(data.join("settings.json")).unwrap();
        let b = backend(root.path());
        b.set_update_mode(UpdateMode::Beta);
        let _ = b.claim_update_check_with(true, 1_000_000, false);
        assert!(data.join("settings.json").is_dir());
    }

    #[test]
    fn changing_channel_keeps_the_schedule_and_skip_is_validated() {
        let root = tempfile::tempdir().unwrap();
        let b = backend(root.path());
        b.set_update_mode(UpdateMode::Stable);
        b.claim_update_check_with(true, 1_000_000, false).unwrap();
        // Le changement de canal n'efface pas la date : aucun contournement des plafonds.
        b.set_update_mode(UpdateMode::Beta);
        assert_eq!(b.update_status().last_check, Some(1_000_000));
        b.set_update_mode(UpdateMode::Off);
        assert_eq!(b.claim_update_check_with(true, 5, false), Ok(None));
        assert!(b.skip_update("1.9.0").is_ok());
        assert!(b.skip_update("0.0.0-beta.1").is_ok());
        assert!(b.skip_update("n'importe quoi").is_err());
        assert!(b.skip_update("").is_err());
    }

    #[test]
    fn toggling_channels_cannot_bypass_the_floor() {
        let root = tempfile::tempdir().unwrap();
        let b = backend(root.path());
        let mut granted = 0;
        for i in 0..10u64 {
            b.set_update_mode(if i % 2 == 0 {
                UpdateMode::Stable
            } else {
                UpdateMode::Beta
            });
            // Dix changements en moins de 60 s : une seule requête.
            if let Ok(Some(_)) = b.claim_update_check_with(true, 1_000_000 + i, false) {
                granted += 1;
            }
        }
        assert_eq!(granted, 1);
        // Après 60 s, le changement de canal en attente permet une vérification, une seule.
        assert!(matches!(
            b.claim_update_check_with(true, 1_000_100, false),
            Ok(Some(_))
        ));
        assert_eq!(b.claim_update_check_with(true, 1_000_200, false), Ok(None));
    }

    #[test]
    fn installs_exclude_each_other_and_renders() {
        let root = tempfile::tempdir().unwrap();
        let b = std::sync::Arc::new(backend(root.path()));
        {
            let g = b.begin_install().unwrap();
            assert!(b.begin_install().is_err());
            assert!(b.acquire_slot().is_err());
            drop(g);
        }
        assert!(!b.is_installing());
        let slot = b.acquire_slot().unwrap();
        assert!(b.begin_install().is_err());
        assert!(!b.is_installing());
        drop(slot);
        assert!(b.begin_install().is_ok());
    }

    #[test]
    fn public_key_looks_like_a_minisign_key_once_set() {
        use base64::Engine;
        let key = UPDATER_PUBKEY.trim();
        if key.is_empty() {
            return;
        }
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(key)
            .expect("la clé publique doit être le contenu base64 du fichier .pub");
        let text = String::from_utf8(decoded).expect("clé publique non textuelle");
        assert!(
            text.starts_with("untrusted comment: minisign public key"),
            "clé publique minisign attendue"
        );
    }
}
