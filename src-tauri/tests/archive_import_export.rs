use configcenter::{
    application::ConfigService,
    domain::{CreateWorkspaceRequest, SaveRequest, new_id},
};

fn request(space: &str, name: &str, format: &str, body: &str) -> SaveRequest {
    SaveRequest {
        workspace_id: space.into(),
        config_id: new_id().unwrap(),
        name: name.into(),
        format: format.into(),
        body: body.into(),
        expected_revision: None,
        correlation_id: new_id().unwrap(),
    }
}

#[tokio::test]
async fn export_preview_and_commit_round_trip_across_datasets() {
    let root = std::env::temp_dir().join(format!("configcenter-archive-{}", new_id().unwrap()));
    let source = ConfigService::open(&root.join("source.sqlite"))
        .await
        .unwrap();
    let target = ConfigService::open(&root.join("target.sqlite"))
        .await
        .unwrap();
    let source_default = source.list_workspaces().await.unwrap().remove(0);
    source
        .create_config(request(
            &source_default.id,
            "shared",
            "json",
            "{\"app\":{\"port\":8080}}",
        ))
        .await
        .unwrap();
    let ops = source
        .create_workspace(CreateWorkspaceRequest { name: "Ops".into() })
        .await
        .unwrap();
    source
        .create_config(request(&ops.id, "service", "yaml", "service:\n  port: 1\n"))
        .await
        .unwrap();
    let exported = source.export_archive().await.unwrap();
    assert_eq!(exported.spaces, 2);
    assert_eq!(exported.configs, 2);
    assert_eq!(exported.redacted, 0);

    let preview = target.preview_import(&exported.bytes).await.unwrap();
    assert_eq!(preview.counts.spaces, 2);
    assert_eq!(preview.counts.spaces_created, 1);
    assert_eq!(preview.counts.created, 2);
    assert_eq!(preview.counts.replaced, 0);
    assert_eq!(preview.sha256.len(), 64);
    let result = target.commit_import(&exported.bytes).await.unwrap();
    assert_eq!(result.created, 2);
    assert_eq!(result.replaced, 0);
    assert_eq!(result.spaces_created, 1);

    let target_default = target
        .list_workspaces()
        .await
        .unwrap()
        .into_iter()
        .find(|space| space.name == source_default.name)
        .unwrap();
    let shared = target
        .read_config_by_space_and_name(&target_default.id, "shared")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(shared.body, "{\"app\":{\"port\":8080}}");
    assert_eq!(shared.format, "json");
    let service = target
        .read_config_by_space_and_name("Ops", "service")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(service.format, "yaml");
    assert_eq!(service.body, "service:\n  port: 1\n");

    let updated = target
        .update_config(SaveRequest {
            config_id: shared.config_id.clone(),
            expected_revision: Some(shared.revision_id.clone()),
            ..request(
                &target_default.id,
                "shared",
                "json",
                "{\"app\":{\"port\":9090}}",
            )
        })
        .await
        .unwrap();
    assert_eq!(updated.body, "{\"app\":{\"port\":9090}}");
    let preview = target.preview_import(&exported.bytes).await.unwrap();
    assert_eq!(preview.counts.created, 0);
    assert_eq!(preview.counts.replaced, 2);
    assert_eq!(preview.counts.blocked, 0);
    let result = target.commit_import(&exported.bytes).await.unwrap();
    assert_eq!(result.created, 0);
    assert_eq!(result.replaced, 2);
    let restored = target
        .read_config_by_space_and_name(&target_default.id, "shared")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored.body, "{\"app\":{\"port\":8080}}");
    assert_ne!(restored.revision_id, updated.revision_id);

    let truncated = &exported.bytes[..exported.bytes.len() / 2];
    let error = target.commit_import(truncated).await.unwrap_err();
    assert!(matches!(
        error.code.as_str(),
        "ARCHIVE_INVALID" | "ARCHIVE_LIMIT" | "ARCHIVE_INTEGRITY"
    ));

    source.close().await;
    target.close().await;
    std::fs::remove_dir_all(root).unwrap();
}
