#![cfg(target_os = "windows")]
use configcenter::{domain::new_id,vault::{RootProvisioner,VaultPort,WindowsCredentialVault}};
use std::sync::Arc;
use std::sync::{Mutex,atomic::{AtomicBool,AtomicUsize,Ordering},mpsc};
use configcenter::vault::VaultError;
use zeroize::Zeroizing;

// Uses only a random owned credential target. Never enumerates or modifies user credentials.
#[tokio::test]
#[ignore = "explicit native Windows Credential Manager acceptance"]
async fn native_root_reuses_orphan_and_refuses_malformed_or_missing_existing_root() {
    let target=format!("xyz.131494.configcenter/test/{}",new_id().unwrap());
    let vault=Arc::new(WindowsCredentialVault);
    struct Cleanup(String);
    impl Drop for Cleanup {fn drop(&mut self){let _=WindowsCredentialVault.delete_owned(&self.0);}}
    let _cleanup=Cleanup(target.clone());
    let provisioner=Arc::new(RootProvisioner::new(vault.clone(),target.clone()));
    let (a,b)=tokio::join!(provisioner.load(false),provisioner.load(false));
    let a=a.unwrap();let b=b.unwrap();assert!(a.bytes()==b.bytes());
    let restarted=RootProvisioner::new(vault.clone(),target.clone());
    assert!(a.bytes()==restarted.load(true).await.unwrap().bytes());
    assert!(a.bytes()==restarted.load(false).await.unwrap().bytes());
    vault.write(&target,&[7;3]).unwrap();
    assert!(restarted.load(false).await.is_err());
    assert_eq!(vault.read(&target).unwrap().len(),3,"malformed native root must not be overwritten");
    vault.delete_owned(&target).unwrap();
    assert!(restarted.load(true).await.is_err());
    assert!(vault.read(&target).is_err(),"referenced missing root must not be regenerated");
}

struct PausedNativeVault {
    target:String,stage:&'static str,reads:AtomicUsize,writes:AtomicUsize,paused:AtomicBool,
    entered:mpsc::Sender<()>,release:Mutex<mpsc::Receiver<()>>,
}
impl PausedNativeVault{
    fn pause(&self,stage:&str){if self.stage==stage&&!self.paused.swap(true,Ordering::SeqCst){self.entered.send(()).unwrap();self.release.lock().unwrap().recv_timeout(std::time::Duration::from_secs(10)).unwrap();}}
}
impl VaultPort for PausedNativeVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{let count=self.reads.fetch_add(1,Ordering::SeqCst);let result=WindowsCredentialVault.read(&self.target);self.pause(if count==0{"read"}else{"readback"});result}
    fn write(&self,_:&str,blob:&[u8])->Result<(),VaultError>{self.writes.fetch_add(1,Ordering::SeqCst);WindowsCredentialVault.write(&self.target,blob)?;self.pause("write");Ok(())}
}
struct PreSqlNonce(Arc<PausedNativeVault>);
impl configcenter::crypto::NonceSource for PreSqlNonce{
    fn fill(&self,nonce:&mut[u8;12])->Result<(),configcenter::domain::SafeError>{
        self.0.pause("pre-sql");configcenter::crypto::NonceSource::fill(&configcenter::crypto::SystemNonceSource,nonce)
    }
}
#[tokio::test(flavor="multi_thread",worker_threads=4)]
#[ignore = "explicit native Windows Credential Manager concurrent initialization acceptance"]
async fn native_paused_first_requests_share_one_root_and_all_committed_keysets_reopen(){
    use configcenter::{application::ConfigService,domain::SaveRequest,secrets::{SecretRequestService,Declaration,PrivateInput}};
    for stage in ["read","write","readback","pre-sql"] {
        for different_workspaces in [false,true] {
            let suffix=new_id().unwrap();let target=format!("xyz.131494.configcenter/test/{suffix}");
            struct Cleanup(String);impl Drop for Cleanup{fn drop(&mut self){let _=WindowsCredentialVault.delete_owned(&self.0);}}
            let _cleanup=Cleanup(target.clone());
            let directory=std::env::temp_dir().join(format!("configcenter-native-root-{suffix}"));let path=directory.join("store.sqlite");
            let initial=ConfigService::open(&path).await.unwrap();let space=initial.list_workspaces().await.unwrap()[0].id.clone();initial.close().await;
            let other=if different_workspaces {
                let other=new_id().unwrap();let pool=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();
                sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,'second native test workspace')").bind(&other).execute(&pool).await.unwrap();pool.close().await;other
            }else{space.clone()};
            let(entered,notification)=mpsc::channel();let(release,waiter)=mpsc::channel();
            let vault=Arc::new(PausedNativeVault{target:target.clone(),stage,reads:AtomicUsize::new(0),writes:AtomicUsize::new(0),paused:AtomicBool::new(false),entered,release:Mutex::new(waiter)});
            let core=ConfigService::open_with_nonce_source(&path,Arc::new(PreSqlNonce(vault.clone()))).await.unwrap();let secrets=SecretRequestService::new(core.clone(),vault.clone());
            let mut prepared=Vec::new();
            for(index,workspace)in [space,other].into_iter().enumerate(){
                let request=SaveRequest{workspace_id:workspace,config_id:new_id().unwrap(),name:format!("native secret {index}"),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
                let handle=secrets.begin(Declaration{request,fields:vec!["/credential".into()]},index as u64).await.unwrap();secrets.claim(&handle,index as u64).await.unwrap();prepared.push(handle);
            }
            let first_service=secrets.clone();let first_handle=prepared.remove(0);
            let first=tokio::spawn(async move{first_service.submit(PrivateInput{handle:first_handle,values:vec![format!("canary-{}",new_id().unwrap())]},0).await});
            tokio::task::spawn_blocking(move||notification.recv_timeout(std::time::Duration::from_secs(10)).unwrap()).await.unwrap();
            let second_service=secrets.clone();let second_handle=prepared.remove(0);
            let second=tokio::spawn(async move{second_service.submit(PrivateInput{handle:second_handle,values:vec![format!("canary-{}",new_id().unwrap())]},1).await});
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            assert_eq!(vault.reads.load(Ordering::SeqCst),if matches!(stage,"readback"|"pre-sql"){2}else{1},"second request waits for root guard or authoritative writer admission");
            release.send(()).unwrap();first.await.unwrap().unwrap();second.await.unwrap().unwrap();assert_eq!(vault.writes.load(Ordering::SeqCst),1);
            secrets.authenticate_stored().await.unwrap();core.close().await;
            let reopened=ConfigService::open(&path).await.unwrap();let restarted=SecretRequestService::new(reopened.clone(),vault.clone());restarted.authenticate_stored().await.unwrap();
            assert_eq!(vault.writes.load(Ordering::SeqCst),1);reopened.close().await;
            let pool=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();
            let keysets:i64=sqlx::query_scalar("SELECT count(*) FROM keysets").fetch_one(&pool).await.unwrap();assert_eq!(keysets,if different_workspaces{2}else{1});pool.close().await;
            WindowsCredentialVault.delete_owned(&target).unwrap();std::fs::remove_dir_all(directory).unwrap();
        }
    }
}
