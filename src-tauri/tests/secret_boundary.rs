use configcenter::secrets::canonical_declarations;
#[test]
fn declarations_bind_absent_object_members_and_array_append_without_plaintext_promotion(){
    assert_eq!(canonical_declarations(r#"{"a/b":{},"list":[]}"#,&["/a~1b/密~0钥".into(),"/list/-".into()]).unwrap(),vec!["/a~1b/密~0钥","/list/0"]);
    for paths in [vec![],vec![""],vec!["/a","/a/b"],vec!["/a","/a"],vec!["/list/01"],vec!["/a~2b"]] {
        assert!(canonical_declarations(r#"{"list":[]}"#,&paths.into_iter().map(String::from).collect::<Vec<_>>()).is_err());
    }
    assert!(canonical_declarations(r#"{"credential":"already exposed"}"#,&["/credential".into()]).is_err());
}

use configcenter::{application::ConfigService,domain::{new_id,SaveRequest},secrets::{SecretRequestService,Declaration,PrivateInput},vault::{VaultPort,VaultError}};
use std::sync::{Arc,Mutex};
use zeroize::Zeroizing;
#[derive(Default)]
struct TestVault(Mutex<Option<Vec<u8>>>);
impl VaultPort for TestVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{self.0.lock().unwrap().clone().map(Zeroizing::new).ok_or(VaultError::NotFound)}
    fn write(&self,_:&str,value:&[u8])->Result<(),VaultError>{*self.0.lock().unwrap()=Some(value.into());Ok(())}
}
#[tokio::test]
async fn secret_commit_reopens_authenticated_refs_and_never_persists_canary(){
    let directory=std::env::temp_dir().join(format!("configcenter-secret-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let core=ConfigService::open(&path).await.unwrap();let vault=Arc::new(TestVault::default());
    let secrets=SecretRequestService::new(core.clone(),vault.clone());
    let request=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"secret".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
    let handle=secrets.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},41).await.unwrap();
    assert!(secrets.claim(&handle,42).await.is_err());
    secrets.claim(&handle,41).await.unwrap();
    let canary=format!("canary-{}",new_id().unwrap());
    let view=secrets.submit(PrivateInput{handle:handle.clone(),values:vec![canary.clone()]},41).await.unwrap();
    assert!(view.body.contains("$configcenter.secretRef"));assert!(!serde_json::to_string(&view).unwrap().contains(&canary));
    assert!(secrets.submit(PrivateInput{handle,values:vec![canary.clone()]},41).await.is_err());
    secrets.authenticate_stored().await.unwrap();
    let update=SaveRequest{body:view.body.clone(),expected_revision:Some(view.revision_id.clone()),correlation_id:new_id().unwrap(),..request.clone()};
    let updated=core.update_config(update.clone()).await.unwrap();
    let forged=SaveRequest{body:updated.body.replace("/credential","/moved"),expected_revision:Some(updated.revision_id),correlation_id:new_id().unwrap(),..update};
    assert!(core.update_config(forged).await.is_err());
    core.close().await;
    let reopened=ConfigService::open(&path).await.unwrap();let restarted=SecretRequestService::new(reopened.clone(),vault.clone());
    restarted.authenticate_stored().await.unwrap();
    *vault.0.lock().unwrap()=None;assert!(restarted.authenticate_stored().await.is_err());assert!(vault.0.lock().unwrap().is_none());
    reopened.close().await;
    for entry in std::fs::read_dir(&directory).unwrap(){let bytes=std::fs::read(entry.unwrap().path()).unwrap();assert!(!bytes.windows(canary.len()).any(|window|window==canary.as_bytes()));}
    std::fs::remove_dir_all(directory).unwrap();
}
