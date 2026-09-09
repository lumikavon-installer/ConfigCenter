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
