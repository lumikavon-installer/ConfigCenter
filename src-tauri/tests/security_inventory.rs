use std::collections::BTreeSet;
#[path = "../src/evidence.rs"]
mod evidence;
#[test]
fn canary_scanner_detects_each_encoding_and_accepts_clean_output() {
    let canary = format!(
        "random-{}-密\"\\\n",
        configcenter::domain::new_id().unwrap()
    );
    let utf16: Vec<u16> = canary.encode_utf16().collect();
    let variants = vec![
        canary.as_bytes().to_vec(),
        utf16.iter().flat_map(|c| c.to_le_bytes()).collect(),
        utf16.iter().flat_map(|c| c.to_be_bytes()).collect(),
        serde_json::to_vec(&canary).unwrap(),
        utf16
            .iter()
            .map(|c| format!("\\u{c:04x}"))
            .collect::<String>()
            .into_bytes(),
        utf16
            .iter()
            .map(|c| format!("\\u{c:04X}"))
            .collect::<String>()
            .into_bytes(),
    ];
    for variant in variants {
        let mut output = b"prefix".to_vec();
        output.extend(variant);
        output.extend(b"suffix");
        assert!(evidence::contains_private(&output, &canary));
    }
    assert!(!evidence::contains_private(
        br#"{"body":"reference only"}"#,
        &canary
    ));
}
const MAIN: [&str; 27] = [
    "list_workspaces",
    "get_workspace",
    "create_workspace",
    "rename_workspace",
    "delete_workspace",
    "list_configs",
    "read_config",
    "create_config",
    "update_config",
    "delete_config",
    "get_local_http_status",
    "start_local_http_interface",
    "stop_local_http_interface",
    "test_local_http_request",
    "confirm_exit",
    "cancel_exit_confirmation",
    "begin_secret_save",
    "open_devtools",
    "show_context_menu",
    "get_desktop_settings",
    "update_desktop_settings",
    "sync_preferences",
    "get_access_token",
    "update_access_token",
    "export_configs",
    "preview_import",
    "commit_import",
];
const PRIVATE: [&str; 3] = [
    "claim_secret_request",
    "submit_secret_save",
    "cancel_secret_save",
];
fn quoted(text: &str) -> BTreeSet<String> {
    text.split('"')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_owned())
        .collect()
}
#[test]
fn production_manifest_handler_and_capabilities_have_exact_authority() {
    let expected = MAIN
        .into_iter()
        .chain(PRIVATE)
        .map(String::from)
        .collect::<BTreeSet<_>>();
    let build = include_str!("../build.rs")
        .split("} else {")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap();
    assert_eq!(quoted(build), expected);
    let source = include_str!("../src/lib.rs").replace("\r\n", "\n");
    let runtime = source.split("pub fn run()").nth(1).unwrap();
    let handler=runtime.split("#[cfg(not(feature = \"native-test\"))]").nth(1).unwrap().split("tauri::generate_handler![").nth(1).unwrap().split(']').next().unwrap();
    assert_eq!(
        handler
            .split(',')
            .map(|s| s.trim().to_owned())
            .collect::<BTreeSet<_>>(),
        expected
    );
    for (bytes, label, commands) in [
        (
            include_str!("../capabilities/main.json"),
            "main",
            MAIN.as_slice(),
        ),
        (
            include_str!("../capabilities/secret-entry.json"),
            "secret-entry",
            PRIVATE.as_slice(),
        ),
    ] {
        let cap: serde_json::Value = serde_json::from_str(bytes).unwrap();
        assert_eq!(cap["windows"], serde_json::json!([label]));
        assert_eq!(cap["webviews"], serde_json::json!([label]));
        assert!(cap.get("remote").is_none());
        let permissions = cap["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect::<BTreeSet<_>>();
        let mut expected = commands
            .iter()
            .map(|s| format!("allow-{}", s.replace('_', "-")))
            .collect::<BTreeSet<_>>();
        if label == "main" {
            expected.extend([
                "core:event:allow-listen".into(),
                "core:event:allow-unlisten".into(),
                // 自绘标题栏仅操作本窗口：最小化 / 最大化切换 / 关闭 / 查询最大化。
                "core:window:allow-minimize".into(),
                "core:window:allow-toggle-maximize".into(),
                "core:window:allow-close".into(),
                "core:window:allow-is-maximized".into(),
                "core:window:allow-start-dragging".into(),
                "core:window:allow-start-resize-dragging".into(),
            ]);
        }
        assert_eq!(permissions, expected);
    }
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(
        conf["app"]["security"]["capabilities"],
        serde_json::json!(["main", "secret-entry"])
    );
}
#[test]
fn test_drivers_are_compile_gated_and_fixture_is_not_a_default_binary() {
    let manifest = include_str!("../Cargo.toml");
    let fixture = manifest
        .split("name = \"crash_fixture\"")
        .nth(1)
        .unwrap()
        .split("[features]")
        .next()
        .unwrap();
    assert!(fixture.contains("required-features = [\"native-test\"]"));
    assert!(manifest.contains("default = [\"custom-protocol\"]"));
    assert!(include_str!("../src/lib.rs").contains(
        "compile_error!(\"native-test controls must never be compiled into release artifacts\")"
    ));
    assert!(!include_str!("../capabilities/main.json").contains("native-test"));
    assert!(!include_str!("../capabilities/secret-entry.json").contains("native-test"));
    let source: String = include_str!("../src/lib.rs").chars().filter(|character|!character.is_whitespace()).collect();
    assert_eq!(source.matches(".emit(").count(), 1);
    assert!(
        source.contains(".emit(\"configcenter:close-requested\",())"),
        "close request uses a constant unit payload"
    );
}
