fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "list_workspaces", "list_configs", "read_config", "create_config", "update_config", "exit_app",
        ])
    )).expect("Tauri build metadata failed");
}
