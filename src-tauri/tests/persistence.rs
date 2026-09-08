use configcenter::{application::ConfigService, domain::{SaveRequest, new_id, content_hash}};

fn dataset() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("configcenter-test-{}", new_id().unwrap())).join("store.sqlite")
}
fn request(workspace_id: &str, name: &str, body: &str) -> SaveRequest {
    SaveRequest { workspace_id: workspace_id.into(), config_id: new_id().unwrap(), name: name.into(), format: "json".into(), body: body.into(), expected_revision: None, correlation_id: new_id().unwrap() }
}

#[tokio::test]
async fn create_commits_identical_bytes_revision_and_receipt_then_reopens() {
    let path = dataset();
    let service = ConfigService::open(&path).await.unwrap();
    let spaces = service.list_workspaces().await.unwrap();
    assert_eq!(spaces.len(), 1);
    assert!(service.list_configs(&spaces[0].id).await.unwrap().is_empty());
    let req = request(&spaces[0].id, " 原生配置 🦀 ", "{\r\n  \"精度\": 123456789012345678901234567890\r\n}\r\n");
    let saved = service.create_config(req.clone()).await.expect("valid create must commit");
    assert_eq!(saved.body, req.body);
    assert_eq!(saved.name, "原生配置 🦀");
    assert_eq!(saved.config_id, req.config_id);
    assert_eq!(saved.body_hash, content_hash(&req.body));
    assert_eq!(saved.parent_revision_id, None);
    service.verify_initial_receipt(&saved, &req.correlation_id).await.unwrap();
    let evidence = service.connection_evidence().await.unwrap();
    assert_eq!(evidence.journal_mode, "wal");
    assert_eq!((evidence.synchronous, evidence.foreign_keys, evidence.busy_timeout), (2,1,5000));
    assert_eq!(evidence.sqlite_version, "3.51.3");
    service.close().await;
    let reopened = ConfigService::open(&path).await.unwrap();
    let read = reopened.read_config(&spaces[0].id, &saved.config_id).await.unwrap().unwrap();
    assert_eq!(read, saved);
    reopened.verify_initial_receipt(&saved, &req.correlation_id).await.unwrap();
    reopened.close().await;
}

#[tokio::test]
async fn concurrent_duplicate_creates_leave_one_complete_object() {
    let service = ConfigService::open(&dataset()).await.unwrap();
    let space = service.list_workspaces().await.unwrap().remove(0);
    let a=request(&space.id,"same","{}"); let b=request(&space.id,"same","[]");
    let (a,b)=tokio::join!(service.create_config(a),service.create_config(b));
    assert_eq!(usize::from(a.is_ok())+usize::from(b.is_ok()),1);
    assert_eq!(a.err().or(b.err()).unwrap().code,"NAME_CONFLICT");
    assert_eq!(service.list_configs(&space.id).await.unwrap().len(),1);
    service.close().await;
}
