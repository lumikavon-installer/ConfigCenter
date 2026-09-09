use configcenter::secrets::canonical_declarations;
#[test]
fn declarations_bind_absent_object_members_and_array_append_without_plaintext_promotion(){
    assert_eq!(canonical_declarations(r#"{"a/b":{},"list":[]}"#,&["/a~1b/密~0钥".into(),"/list/-".into()]).unwrap(),vec!["/a~1b/密~0钥","/list/0"]);
    for paths in [vec![],vec![""],vec!["/a","/a/b"],vec!["/a","/a"],vec!["/list/01"],vec!["/a~2b"]] {
        assert!(canonical_declarations(r#"{"list":[]}"#,&paths.into_iter().map(String::from).collect::<Vec<_>>()).is_err());
    }
    assert!(canonical_declarations(r#"{"credential":"already exposed"}"#,&["/credential".into()]).is_err());
    assert_eq!(canonical_declarations(r#"{"list":[]}"#,&["/list/0".into(),"/list/1".into()]).unwrap(),vec!["/list/0","/list/1"]);
    assert!(canonical_declarations("{}",&(0..65).map(|i|format!("/{i}")).collect::<Vec<_>>()).is_err());
    assert_eq!(canonical_declarations("{}",&["/é".into(),"/e\u{301}".into()]).unwrap().len(),2,"Unicode keys retain exact identity");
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
    let original=vault.0.lock().unwrap().clone();
    *vault.0.lock().unwrap()=Some(vec![99;32]);
    assert!(matches!(restarted.authenticate_stored().await,Err(error) if error.code=="AUTH_FAILED"));
    assert_eq!(reopened.read_config(&request.workspace_id,&request.config_id).await.unwrap().unwrap().body,view.body);
    *vault.0.lock().unwrap()=original;restarted.authenticate_stored().await.unwrap();
    *vault.0.lock().unwrap()=None;assert!(restarted.authenticate_stored().await.is_err());assert!(vault.0.lock().unwrap().is_none());
    reopened.close().await;
    for entry in std::fs::read_dir(&directory).unwrap(){let bytes=std::fs::read(entry.unwrap().path()).unwrap();assert!(!bytes.windows(canary.len()).any(|window|window==canary.as_bytes()));}
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn all_fields_history_cancellation_and_single_use_are_enforced(){
    let directory=std::env::temp_dir().join(format!("configcenter-boundaries-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let core=ConfigService::open(&path).await.unwrap();let vault=Arc::new(TestVault::default());let secrets=SecretRequestService::new(core.clone(),vault.clone());
    let base=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"multi".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
    let fields=(0..64).map(|i|format!("/字段{i}")).collect::<Vec<_>>();
    for values in [vec![],vec![String::new();64],vec!["value".into();63],vec!["x".repeat(65537);64]]{
        let request=SaveRequest{correlation_id:new_id().unwrap(),..base.clone()};
        let handle=secrets.begin(Declaration{request,fields:fields.clone()},5).await.unwrap();secrets.claim(&handle,5).await.unwrap();
        assert!(secrets.submit(PrivateInput{handle:handle.clone(),values},5).await.is_err());
        assert!(secrets.claim(&handle,5).await.is_err());assert!(core.read_config(&base.workspace_id,&base.config_id).await.unwrap().is_none());
    }
    assert!(vault.0.lock().unwrap().is_none(),"invalid values must not initialize native root");
    let handle=secrets.begin(Declaration{request:base.clone(),fields:fields.clone()},5).await.unwrap();secrets.claim(&handle,5).await.unwrap();
    assert!(secrets.cancel(&handle,6).await.is_err());secrets.cancel(&handle,5).await.unwrap();
    assert!(secrets.submit(PrivateInput{handle,values:vec![" ".into();64]},5).await.is_err());
    let handle=secrets.begin(Declaration{request:base.clone(),fields:fields.clone()},5).await.unwrap();secrets.claim(&handle,5).await.unwrap();
    let view=secrets.submit(PrivateInput{handle,values:vec![" ".into();64]},5).await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&view.body).unwrap().as_object().unwrap().len(),64);secrets.authenticate_stored().await.unwrap();
    let old=SaveRequest{config_id:new_id().unwrap(),name:"history".into(),body:r#"{"previous":{"credential":"old"},"scalar":"old"}"#.into(),correlation_id:new_id().unwrap(),..base.clone()};
    let first=core.create_config(old.clone()).await.unwrap();
    let last=core.update_config(SaveRequest{body:"{}".into(),expected_revision:Some(first.revision_id),correlation_id:new_id().unwrap(),..old.clone()}).await.unwrap();
    for (body,field) in [(r#"{"previous":{}}"#,"/previous/credential"),(r#"{"scalar":{}}"#,"/scalar/new"),("{}","/previous")] {
        let result=secrets.begin(Declaration{request:SaveRequest{body:body.into(),expected_revision:Some(last.revision_id.clone()),correlation_id:new_id().unwrap(),..old.clone()},fields:vec![field.into()]},5).await;
        assert!(matches!(result,Err(error) if error.code=="HISTORICAL_PLAINTEXT"));
    }
    let request=SaveRequest{config_id:new_id().unwrap(),name:"stale".into(),correlation_id:new_id().unwrap(),..base};
    let handle=secrets.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},5).await.unwrap();secrets.claim(&handle,5).await.unwrap();
    core.create_config(SaveRequest{correlation_id:new_id().unwrap(),..request}).await.unwrap();
    assert!(secrets.submit(PrivateInput{handle,values:vec!["private".into()]},5).await.is_err());
    core.close().await;
    let reopened=ConfigService::open(&path).await.unwrap();let restored=SecretRequestService::new(reopened.clone(),vault);
    let attempt=restored.begin(Declaration{request:SaveRequest{body:r#"{"previous":{}}"#.into(),expected_revision:Some(last.revision_id),correlation_id:new_id().unwrap(),..old},fields:vec!["/previous/credential".into()]},5).await;
    assert!(matches!(attempt,Err(error) if error.code=="HISTORICAL_PLAINTEXT"));reopened.close().await;std::fs::remove_dir_all(directory).unwrap();
}

struct FailedVault(VaultError);
#[tokio::test]
async fn corrupted_wrapped_key_and_one_of_many_fields_fail_closed_without_mutation(){
    let directory=std::env::temp_dir().join(format!("configcenter-auth-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let core=ConfigService::open(&path).await.unwrap();let service=SecretRequestService::new(core.clone(),Arc::new(TestVault::default()));
    let request=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"authenticate all".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
    let handle=service.begin(Declaration{request:request.clone(),fields:vec!["/first".into(),"/last".into()]},1).await.unwrap();service.claim(&handle,1).await.unwrap();
    let view=service.submit(PrivateInput{handle,values:vec!["first private".into(),"last private".into()]},1).await.unwrap();
    let db=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();
    // Deliberate owned-file corruption bypasses immutable triggers only in this fixture.
    for(drop_trigger,select,update)in [
        ("DROP TRIGGER keysets_no_update","SELECT id,wrapped_dek FROM keysets ORDER BY id DESC LIMIT 1","UPDATE keysets SET wrapped_dek=? WHERE id=?"),
        ("DROP TRIGGER ciphertext_no_update","SELECT id,ciphertext FROM secret_ciphertexts ORDER BY id DESC LIMIT 1","UPDATE secret_ciphertexts SET ciphertext=? WHERE id=?")]{
        sqlx::query(drop_trigger).execute(&db).await.unwrap();
        let(id,original):(String,Vec<u8>)=sqlx::query_as(select).fetch_one(&db).await.unwrap();
        let mut damaged=original.clone();*damaged.last_mut().unwrap()^=1;
        sqlx::query(update).bind(damaged).bind(&id).execute(&db).await.unwrap();
        for _ in 0..2{assert!(matches!(service.authenticate_stored().await,Err(error) if error.code=="AUTH_FAILED"));}
        let after=core.read_config(&request.workspace_id,&request.config_id).await.unwrap().unwrap();assert_eq!(after.body,view.body);assert_eq!(after.revision_id,view.revision_id);
        sqlx::query(update).bind(original).bind(id).execute(&db).await.unwrap();service.authenticate_stored().await.unwrap();
    }
    db.close().await;core.close().await;std::fs::remove_dir_all(directory).unwrap();
}
impl VaultPort for FailedVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{Err(self.0)}
    fn write(&self,_:&str,_:&[u8])->Result<(),VaultError>{panic!("failed native read must not initiate root replacement")}
}
#[tokio::test]
async fn all_vault_port_failures_preserve_business_state_and_require_fresh_input(){
    let directory=std::env::temp_dir().join(format!("configcenter-vault-errors-{}",new_id().unwrap()));
    let core=ConfigService::open(&directory.join("store.sqlite")).await.unwrap();let space=core.list_workspaces().await.unwrap()[0].id.clone();
    for (failure,code) in [(VaultError::Locked,"VAULT_LOCKED"),(VaultError::Unavailable,"VAULT_UNAVAILABLE"),(VaultError::Denied,"VAULT_DENIED"),(VaultError::Cancelled,"VAULT_CANCELLED"),(VaultError::Malformed,"VAULT_UNAVAILABLE")]{
        let service=SecretRequestService::new(core.clone(),Arc::new(FailedVault(failure)));
        let request=SaveRequest{workspace_id:space.clone(),config_id:new_id().unwrap(),name:"failure".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
        let handle=service.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},1).await.unwrap();service.claim(&handle,1).await.unwrap();
        let canary=format!("PRIVATE_{}",new_id().unwrap());
        let error=service.submit(PrivateInput{handle:handle.clone(),values:vec![canary.clone()]},1).await.unwrap_err();
        assert_eq!(error.code,code);assert!(!serde_json::to_string(&error).unwrap().contains(&canary));
        assert!(service.claim(&handle,1).await.is_err());assert!(core.read_config(&space,&request.config_id).await.unwrap().is_none());
    }
    assert!(core.list_configs(&space).await.unwrap().is_empty());core.close().await;std::fs::remove_dir_all(directory).unwrap();
}

struct FixedNonce;
#[tokio::test]
async fn utf8_value_budget_and_live_request_capacity_are_bounded(){
    let directory=std::env::temp_dir().join(format!("configcenter-capacity-{}",new_id().unwrap()));
    let core=ConfigService::open(&directory.join("store.sqlite")).await.unwrap();let vault=Arc::new(TestVault::default());let secrets=SecretRequestService::new(core.clone(),vault.clone());
    let base=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"capacity".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
    let mut handles=Vec::new();
    for _ in 0..64{handles.push(secrets.begin(Declaration{request:base.clone(),fields:vec!["/field".into()]},1).await.unwrap());}
    assert!(matches!(secrets.begin(Declaration{request:base.clone(),fields:vec!["/field".into()]},1).await,Err(error) if error.code=="DB_BUSY"));
    for handle in handles{secrets.cancel(&handle,1).await.unwrap();assert!(secrets.cancel(&handle,1).await.is_err());}
    let handle=secrets.begin(Declaration{request:base.clone(),fields:(0..64).map(|i|format!("/{i}")).collect()},1).await.unwrap();secrets.claim(&handle,1).await.unwrap();
    assert!(matches!(secrets.submit(PrivateInput{handle,values:vec!["é".repeat(32768);64]},1).await,Err(error) if error.code=="DB_BUSY"));
    assert!(vault.0.lock().unwrap().is_none());
    for (index,value) in ["é".repeat(32768)+"x","é".repeat(32768)].into_iter().enumerate(){
        let handle=secrets.begin(Declaration{request:SaveRequest{correlation_id:new_id().unwrap(),..base.clone()},fields:vec!["/field".into()]},1).await.unwrap();secrets.claim(&handle,1).await.unwrap();
        let result=secrets.submit(PrivateInput{handle,values:vec![value]},1).await;
        if index==0{assert!(matches!(result,Err(error) if error.code=="SECRET_INPUT"));}else{result.unwrap();}
    }
    secrets.authenticate_stored().await.unwrap();core.close().await;std::fs::remove_dir_all(directory).unwrap();
}
impl configcenter::crypto::NonceSource for FixedNonce{fn fill(&self,nonce:&mut[u8;12])->Result<(),configcenter::domain::SafeError>{*nonce=[4;12];Ok(())}}
#[tokio::test]
async fn committed_root_and_dek_reservations_block_cross_keyset_and_field_reuse(){
    let directory=std::env::temp_dir().join(format!("configcenter-committed-nonce-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let initial=ConfigService::open(&path).await.unwrap();let space=initial.list_workspaces().await.unwrap()[0].id.clone();initial.close().await;
    let other=new_id().unwrap();let db=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,'other')").bind(&other).execute(&db).await.unwrap();db.close().await;
    let core=ConfigService::open_with_nonce_source(&path,Arc::new(FixedNonce)).await.unwrap();let secrets=SecretRequestService::new(core.clone(),Arc::new(TestVault::default()));
    for(index,workspace)in [space.clone(),space.clone(),other.clone()].into_iter().enumerate(){
        let request=SaveRequest{workspace_id:workspace,config_id:new_id().unwrap(),name:format!("nonce {index}"),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
        let handle=secrets.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},1).await.unwrap();secrets.claim(&handle,1).await.unwrap();
        let result=secrets.submit(PrivateInput{handle,values:vec!["canary".into()]},1).await;
        if index==0{assert!(result.is_ok());}else{assert!(matches!(result,Err(error) if error.code=="RNG_ERROR"));assert!(core.read_config(&request.workspace_id,&request.config_id).await.unwrap().is_none());}
    }
    secrets.authenticate_stored().await.unwrap();assert_eq!(core.list_configs(&space).await.unwrap().len(),1);assert!(core.list_configs(&other).await.unwrap().is_empty());
    core.close().await;std::fs::remove_dir_all(directory).unwrap();
}
