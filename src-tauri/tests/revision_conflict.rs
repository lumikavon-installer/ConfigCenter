use configcenter::{application::ConfigService,domain::{SaveRequest,new_id,content_hash}};

fn path()->std::path::PathBuf {std::env::temp_dir().join(format!("configcenter-revisions-{}",new_id().unwrap())).join("store.sqlite")}
fn request(space:&str)->SaveRequest {SaveRequest{workspace_id:space.into(),config_id:new_id().unwrap(),name:"revision test".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()}}

#[tokio::test]
async fn each_accepted_update_has_a_new_revision_even_for_identical_bytes() {
    let service=ConfigService::open(&path()).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let mut req=request(&space);
    let first=service.create_config(req.clone()).await.unwrap();
    req.expected_revision=Some(first.revision_id.clone());req.correlation_id=new_id().unwrap();
    let second=service.update_config(req.clone()).await.expect("current-token identical body is an accepted revision");
    assert_ne!(first.revision_id,second.revision_id);
    assert_eq!(second.parent_revision_id,Some(first.revision_id));
    assert_eq!(second.body_hash,content_hash("{}"));
    req.correlation_id=new_id().unwrap();
    assert_eq!(service.update_config(req).await.unwrap_err().code,"REVISION_CONFLICT");
    assert_eq!(service.read_config(&space,&second.config_id).await.unwrap().unwrap(),second);
    service.close().await;
}

#[tokio::test]
async fn two_callers_with_one_base_have_exactly_one_winner() {
    let service=ConfigService::open(&path()).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let mut a=request(&space);let first=service.create_config(a.clone()).await.unwrap();
    a.expected_revision=Some(first.revision_id.clone());a.correlation_id=new_id().unwrap();a.body="[1]".into();
    let mut b=a.clone();b.correlation_id=new_id().unwrap();b.body="[2]".into();
    let (a,b)=tokio::join!(service.update_config(a),service.update_config(b));
    assert_eq!(usize::from(a.is_ok())+usize::from(b.is_ok()),1);
    assert_eq!(a.as_ref().err().or(b.as_ref().err()).unwrap().code,"REVISION_CONFLICT");
    let winner=a.ok().or(b.ok()).unwrap();
    assert_eq!(winner.parent_revision_id,Some(first.revision_id));
    assert_eq!(service.read_config(&space,&winner.config_id).await.unwrap().unwrap(),winner);
    service.close().await;
}

#[tokio::test]
async fn durable_receipt_identifies_the_exact_operation_after_later_writers_and_restart() {
    let path=path();let service=ConfigService::open(&path).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let mut req=request(&space);let first=service.create_config(req.clone()).await.unwrap();
    let correlation=req.correlation_id.clone();
    assert_eq!(service.create_config(req.clone()).await.unwrap_err().code,"OPERATION_REUSED");
    req.expected_revision=Some(first.revision_id.clone());req.correlation_id=new_id().unwrap();
    let second=service.update_config(req.clone()).await.unwrap();
    let outcome=service.read_with_outcome(&space,&req.config_id,Some(&correlation)).await.unwrap();
    let receipt=outcome.outcome.unwrap();
    assert_eq!(receipt.status,"committed");assert_eq!(receipt.revision_id,Some(first.revision_id.clone()));
    assert_eq!(outcome.config.unwrap().revision_id,second.revision_id);
    service.close().await;
    let reopened=ConfigService::open(&path).await.unwrap();
    assert_eq!(reopened.read_with_outcome(&space,&req.config_id,Some(&correlation)).await.unwrap().outcome.unwrap(),receipt);
    assert_eq!(reopened.update_config(req.clone()).await.unwrap_err().code,"OPERATION_REUSED");
    assert_eq!(reopened.read_with_outcome(&new_id().unwrap(),&req.config_id,Some(&correlation)).await.unwrap().outcome.unwrap().status,"unknown");
    assert_eq!(reopened.read_with_outcome(&space,&new_id().unwrap(),Some(&correlation)).await.unwrap().outcome.unwrap().status,"unknown");
    reopened.close().await;
}

#[tokio::test]
async fn confirmed_rejection_becomes_unknown_after_registry_loss_or_eviction() {
    let path=path();let service=ConfigService::open(&path).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let mut bad=request(&space);bad.body="{".into();
    assert_eq!(service.create_config(bad.clone()).await.unwrap_err().code,"INVALID_JSON");
    assert_eq!(service.read_with_outcome(&space,&bad.config_id,Some(&bad.correlation_id)).await.unwrap().outcome.unwrap().status,"rejected");
    for _ in 0..256 {let mut another=request(&space);another.body="{".into();assert!(service.create_config(another).await.is_err());}
    assert_eq!(service.read_with_outcome(&space,&bad.config_id,Some(&bad.correlation_id)).await.unwrap().outcome.unwrap().status,"unknown");
    assert_eq!(service.create_config(bad.clone()).await.unwrap_err().code,"OPERATION_REUSED");
    service.close().await;
    let reopened=ConfigService::open(&path).await.unwrap();
    assert_eq!(reopened.read_with_outcome(&space,&bad.config_id,Some(&bad.correlation_id)).await.unwrap().outcome.unwrap().status,"unknown");
    assert_eq!(reopened.create_config(bad.clone()).await.unwrap_err().code,"OPERATION_REUSED");
    reopened.close().await;
}

#[tokio::test]
async fn pending_operation_survives_caller_cancellation_and_has_a_committed_receipt() {
    let path=path();let service=ConfigService::open(&path).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let req=request(&space);
    // Controlled competing lock, not a second application writer.
    let pool=sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path)).await.unwrap();
    let hold=pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let caller=service.clone();let submitted=req.clone();
    let pending=tokio::spawn(async move{caller.create_config(submitted).await});
    tokio::time::timeout(std::time::Duration::from_secs(2),async {
        loop {if service.read_with_outcome(&space,&req.config_id,Some(&req.correlation_id)).await.unwrap().outcome.unwrap().status=="pending" {break;}tokio::task::yield_now().await;}
    }).await.unwrap();
    pending.abort();let _=pending.await;
    hold.rollback().await.unwrap();pool.close().await;
    let result=tokio::time::timeout(std::time::Duration::from_secs(2),async {
        loop {let result=service.read_with_outcome(&space,&req.config_id,Some(&req.correlation_id)).await.unwrap();if result.outcome.as_ref().unwrap().status=="committed"{break result;}tokio::time::sleep(std::time::Duration::from_millis(10)).await;}
    }).await.unwrap();
    assert_eq!(result.config.unwrap().body,"{}");
    service.close().await;
}
