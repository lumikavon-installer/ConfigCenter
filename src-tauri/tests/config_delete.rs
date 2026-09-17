use configcenter::{
    application::ConfigService,
    domain::{DeleteConfigRequest, SaveRequest, new_id},
};

fn create_request(space: &str) -> SaveRequest {
    SaveRequest {
        workspace_id: space.into(),
        config_id: new_id().unwrap(),
        name: "api".into(),
        format: "json".into(),
        body: "{}".into(),
        expected_revision: None,
        correlation_id: new_id().unwrap(),
    }
}

#[tokio::test]
async fn soft_delete_hides_configs_and_allows_recreating_the_same_name() {
    let directory =
        std::env::temp_dir().join(format!("configcenter-delete-{}", new_id().unwrap()));
    let service = ConfigService::open(&directory.join("store.sqlite"))
        .await
        .unwrap();
    let space = service.list_workspaces().await.unwrap().remove(0).id;
    let created = service
        .create_config(create_request(&space))
        .await
        .unwrap();
    assert_eq!(
        service
            .delete_config(DeleteConfigRequest {
                workspace_id: space.clone(),
                config_id: created.config_id.clone(),
                expected_revision: new_id().unwrap(),
            })
            .await
            .unwrap_err()
            .code,
        "REVISION_CONFLICT"
    );
    service
        .delete_config(DeleteConfigRequest {
            workspace_id: space.clone(),
            config_id: created.config_id.clone(),
            expected_revision: created.revision_id.clone(),
        })
        .await
        .unwrap();
    assert!(
        service
            .read_config_by_space_and_name(&space, "api")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        service
            .list_configs(&space)
            .await
            .unwrap()
            .iter()
            .all(|config| config.config_id != created.config_id)
    );
    let recreated = service
        .create_config(create_request(&space))
        .await
        .unwrap();
    assert_ne!(recreated.config_id, created.config_id);
    service
        .delete_config(DeleteConfigRequest {
            workspace_id: space.clone(),
            config_id: recreated.config_id.clone(),
            expected_revision: recreated.revision_id.clone(),
        })
        .await
        .unwrap();
    assert_eq!(
        service
            .delete_config(DeleteConfigRequest {
                workspace_id: space,
                config_id: recreated.config_id,
                expected_revision: recreated.revision_id,
            })
            .await
            .unwrap_err()
            .code,
        "NOT_FOUND"
    );
    service.close().await;
    std::fs::remove_dir_all(directory).unwrap();
}
