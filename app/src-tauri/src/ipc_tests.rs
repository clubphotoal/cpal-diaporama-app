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
