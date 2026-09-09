use configcenter::{application::ConfigService, domain::{SaveRequest, new_id, content_hash}};

fn dataset() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("configcenter-test-{}", new_id().unwrap())).join("store.sqlite")
}

#[tokio::test]
async fn json_and_unicode_boundaries_preserve_bytes_without_partial_objects() {
    let service=ConfigService::open(&dataset()).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0);
    let valid=["{}","[]","null","true","false","42","-1.2e+30","\"汉字🦀\""," \r\n [1,null] \t"];
    for (i,body) in valid.iter().enumerate(){let saved=service.create_config(request(&space.id,&format!("root-{i}"),body)).await.unwrap();assert_eq!(&saved.body,body);}
    let invalid=[""," \r\n", "\u{feff}{}", r#"{"a":1,"a":2}"#,r#""\uD800""#,r#""\uDC00""#,"01","NaN","{\"x\":}"];
    let count=service.list_configs(&space.id).await.unwrap().len();
    for absent in ["", "00000000000000000000000000000000"]{assert!(service.create_config(request(absent,"missing-space","{}")).await.is_err());}
    for body in invalid {assert!(service.create_config(request(&space.id,"invalid",body)).await.is_err());}
    assert_eq!(service.list_configs(&space.id).await.unwrap().len(),count);
    for name in ["Case","case","é","e\u{301}",&"🦀".repeat(128)] {let saved=service.create_config(request(&space.id,name,"{}")).await.unwrap();assert_eq!(saved.name,name);}
    assert_eq!(service.create_config(request(&space.id,"\u{2003} 中文 \u{2003}","{}")).await.unwrap().name,"中文");
    for name in ["", " \u{2003}", "bad\u{0}name", &"🦀".repeat(129)] {assert_eq!(service.create_config(request(&space.id,name,"{}")).await.unwrap_err().code,"INVALID_NAME");}
    let boundary=format!("\"{}\"","a".repeat(1_048_574));
    assert_eq!(service.create_config(request(&space.id,"byte-limit",&boundary)).await.unwrap().body.len(),1_048_576);
    assert_eq!(service.create_config(request(&space.id,"byte-over",&(boundary+" "))).await.unwrap_err().code,"JSON_LIMIT");
    let depth64=format!("{}0{}","[".repeat(64),"]".repeat(64));
    service.create_config(request(&space.id,"depth64",&depth64)).await.unwrap();
    assert_eq!(service.create_config(request(&space.id,"depth65",&format!("[{depth64}]"))).await.unwrap_err().code,"JSON_LIMIT");
    service.close().await;
}
fn request(workspace_id: &str, name: &str, body: &str) -> SaveRequest {
    SaveRequest { workspace_id: workspace_id.into(), config_id: new_id().unwrap(), name: name.into(), format: "json".into(), body: body.into(), expected_revision: None, correlation_id: new_id().unwrap() }
}

#[tokio::test]
async fn name_uniqueness_is_scoped_to_workspace() {
    let path=dataset();
    let service=ConfigService::open(&path).await.unwrap();
    let first=service.list_workspaces().await.unwrap().remove(0).id;
    service.create_config(request(&first,"same","{}")).await.unwrap();
    service.close().await;
    // Fixture setup only while the application writer is closed.
    let pool=sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path)).await.unwrap();
    let second=new_id().unwrap();
    sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,'second fixture space')").bind(&second).execute(&pool).await.unwrap();
    pool.close().await;
    let service=ConfigService::open(&path).await.unwrap();
    let saved=service.create_config(request(&second,"same","[]")).await.unwrap();
    assert_eq!(saved.workspace_id,second);
    assert_eq!(service.list_configs(&first).await.unwrap().len(),1);
    assert_eq!(service.list_configs(&second).await.unwrap().len(),1);
    service.close().await;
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
