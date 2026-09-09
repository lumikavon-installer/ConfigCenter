fn main() {
    #[cfg(all(feature = "native-test", not(debug_assertions)))]
    compile_error!("native-test is forbidden in release builds");
    let commands: &'static [&'static str] = if std::env::var_os("CARGO_FEATURE_NATIVE_TEST").is_some() {
        &["list_workspaces", "list_configs", "read_config", "create_config", "update_config", "exit_app", "begin_secret_save", "claim_secret_request", "submit_secret_save", "cancel_secret_save", "native_test_report"]
    } else { &["list_workspaces", "list_configs", "read_config", "create_config", "update_config", "exit_app", "begin_secret_save", "claim_secret_request", "submit_secret_save", "cancel_secret_save"] };
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(commands)
    )).expect("Tauri build metadata failed");
}
