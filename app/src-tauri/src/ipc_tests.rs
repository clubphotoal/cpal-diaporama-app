//! Les commandes appelées comme le fait l'interface (IPC, arguments en camelCase), avec le
//! runtime simulé de Tauri : vérifie les noms de commandes, la conversion des arguments et le
//! format des réponses JSON. (Les commandes qui prennent un `AppHandle` — `app_info`, ouverture de
//! fichiers, rendu — ne sont pas appelables avec le runtime simulé : leur logique est dans
//! `Backend`, couverte par `tests/e2e.rs`.)

use std::sync::Arc;

use crate::commands;
use crate::paths::Paths;
use crate::state::Backend;
use tauri::test::{INVOKE_KEY, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindowBuilder, ipc::InvokeBody};

fn app(root: &std::path::Path) -> tauri::App<tauri::test::MockRuntime> {
    let backend = Arc::new(Backend::new(Paths::new(
        root.join("data"),
        root.join("cache"),
    )));
    tauri::test::mock_builder()
        .manage(backend)
        .invoke_handler(tauri::generate_handler![
            commands::preset_status,
            commands::open_project,
            commands::set_slideshow,
            commands::set_photo_title,
            commands::reorder,
            commands::thumbnail,
            commands::recent_projects,
            commands::set_default_author,
            commands::update_status,
            commands::set_update_mode,
            commands::check_update,
            commands::skip_update,
        ])
        .build(mock_context(noop_assets()))
        .unwrap()
}

fn call(
    window: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    command: &str,
    body: serde_json::Value,
) -> Result<serde_json::Value, serde_json::Value> {
    tauri::test::get_ipc_response(
        window,
        InvokeRequest {
            cmd: command.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            // Origine de l'interface embarquée : sous Windows (WebView2), Tauri la sert depuis
            // http://tauri.localhost ; tauri://localhost y serait une origine distante, refusée.
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|r| r.deserialize().unwrap())
}

#[test]
fn commands_speak_the_json_the_front_expects() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Sortie");
    std::fs::create_dir_all(&folder).unwrap();
    for i in 1..=2 {
        image::RgbImage::new(64, 40)
            .save_with_format(folder.join(format!("{i:04}.jpg")), image::ImageFormat::Jpeg)
            .unwrap();
    }
    let app = app(root.path());
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    let preset = call(&window, "preset_status", serde_json::json!({})).unwrap();
    assert_eq!(
        preset["state"],
        if cfg!(target_os = "linux") {
            "unsupported"
        } else {
            "absent"
        }
    );

    let view = call(
        &window,
        "open_project",
        serde_json::json!({ "folder": folder }),
    )
    .unwrap();
    assert_eq!(view["folder_name"], "Sortie");
    assert_eq!(view["photos"].as_array().unwrap().len(), 2);
    assert_eq!(view["credits_source"], "manual");

    // Arguments camelCase de l'interface -> snake_case Rust.
    call(
        &window,
        "set_slideshow",
        serde_json::json!({ "slideshow": { "title": "T", "author": "A", "subtitle": "" }, "authorConfirmed": false }),
    )
    .unwrap();
    call(
        &window,
        "set_photo_title",
        serde_json::json!({ "file": "0001.jpg", "title": "Un titre" }),
    )
    .unwrap();
    call(
        &window,
        "reorder",
        serde_json::json!({ "files": ["0002.jpg", "0001.jpg"] }),
    )
    .unwrap();
    let thumb = call(
        &window,
        "thumbnail",
        serde_json::json!({ "file": "0001.jpg", "size": 120 }),
    )
    .unwrap();
    assert!(
        thumb
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );

    // Erreurs : chaînes en français.
    let err = call(
        &window,
        "reorder",
        serde_json::json!({ "files": ["0001.jpg"] }),
    )
    .unwrap_err();
    assert!(err.as_str().unwrap().contains("ordre des photos"));
    let err = call(
        &window,
        "thumbnail",
        serde_json::json!({ "file": "../x.jpg", "size": 120 }),
    )
    .unwrap_err();
    assert!(err.as_str().unwrap().contains("invalide"));
    let recents = call(&window, "recent_projects", serde_json::json!({})).unwrap();
    assert_eq!(recents[0]["name"], "Sortie");
    assert_eq!(recents[0]["photo_count"], 2);
}

/// Mises à jour : sans choix de l'usager (ou en mode « off »), aucune requête automatique (le
/// greffon n'est pas même enregistré dans ce runtime simulé : une requête échouerait).
#[test]
fn automatic_checks_never_touch_the_network_unless_a_channel_is_chosen() {
    let root = tempfile::tempdir().unwrap();
    let app = app(root.path());
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    let status = call(&window, "update_status", serde_json::json!({})).unwrap();
    assert_eq!(status["mode"], "ask");
    // Vrai sous macOS et Windows, faux sous Linux : la suite vaut pour tous les systèmes.
    assert_eq!(status["supported"], crate::updates::supported());
    assert_eq!(status["current_version"], env!("CARGO_PKG_VERSION"));
    assert!(status["last_check"].is_null());
    assert!(status["available"].is_null());

    // « ask » : la vérification automatique ne fait rien.
    let s = call(
        &window,
        "check_update",
        serde_json::json!({ "manual": false }),
    )
    .unwrap();
    assert_eq!(s["mode"], "ask");
    assert!(s["last_check"].is_null());

    let s = call(
        &window,
        "set_update_mode",
        serde_json::json!({ "mode": "off" }),
    )
    .unwrap();
    assert_eq!(s["mode"], "off");
    let s = call(
        &window,
        "check_update",
        serde_json::json!({ "manual": false }),
    )
    .unwrap();
    assert_eq!(s["mode"], "off");
    assert!(s["last_check"].is_null());
    assert!(s["available"].is_null());
    // Le choix survit dans settings.json.
    let saved = std::fs::read_to_string(root.path().join("data").join("settings.json")).unwrap();
    assert!(saved.contains("\"update_mode\": \"off\""));

    // Un mode inconnu est refusé par la conversion des arguments.
    assert!(
        call(
            &window,
            "set_update_mode",
            serde_json::json!({ "mode": "nightly" })
        )
        .is_err()
    );

    // « Ignorer » : version valide seulement.
    let s = call(
        &window,
        "skip_update",
        serde_json::json!({ "version": "9.9.9" }),
    )
    .unwrap();
    assert!(s["available"].is_null());
    assert!(call(&window, "skip_update", serde_json::json!({ "version": "" })).is_err());
    assert!(
        call(
            &window,
            "skip_update",
            serde_json::json!({ "version": "<b>x</b>" })
        )
        .is_err()
    );
}

/// « Paramètres » : l'auteur par défaut est nettoyé, enregistré, relu au lancement suivant, retiré si vide.
#[test]
fn default_author_is_persisted() {
    let root = tempfile::tempdir().unwrap();
    let reload = || {
        crate::state::Backend::new(crate::paths::Paths::new(
            root.path().join("data"),
            root.path().join("cache"),
        ))
        .app_info(None)
        .default_author
    };
    assert_eq!(reload(), "");
    let app = app(root.path());
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let set = |author: &str| {
        call(
            &window,
            "set_default_author",
            serde_json::json!({ "author": author }),
        )
        .unwrap()
    };
    assert_eq!(set("  Hélène Tremblay\n"), "Hélène Tremblay");
    assert_eq!(reload(), "Hélène Tremblay");
    assert_eq!(set("   "), "");
    assert_eq!(reload(), "");
}
