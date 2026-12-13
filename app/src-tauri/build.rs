fn main() {
    // Windows/MSVC : le manifeste d'application (Common-Controls v6) doit aussi être dans les
    // binaires de test (tests unitaires de la lib et tests d'intégration). Sans lui, le chargeur
    // échoue avec STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139) : tauri-plugin-dialog/rfd importent
    // `TaskDialogIndirect`, absent de comctl32 v5. tauri-build ne l'embarque que dans le binaire
    // de l'application, et `rustc-link-arg-tests` n'atteint pas les tests unitaires de la lib.
    // Méthode documentée par tauri-build : désactiver son manifeste et lier le nôtre (identique à
    // son manifeste par défaut) dans TOUS les binaires du paquet.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let mut attributes = tauri_build::Attributes::new();
    if target_os == "windows" && target_env == "msvc" {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo:rerun-if-changed=windows-app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{dir}\\windows-app.manifest");
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    }
    tauri_build::try_build(attributes).expect("tauri-build");
}
