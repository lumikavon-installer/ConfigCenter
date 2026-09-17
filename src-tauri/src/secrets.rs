//! Declaration and private preparation. No private input has Debug or Serialize.
use crate::{application::ConfigService,crypto::*,domain::*,vault::{RootProvisioner,VaultPort}};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{collections::{HashMap,HashSet},sync::{Arc,atomic::{AtomicU64,Ordering}},time::{Duration,Instant}};
use tokio::sync::{Mutex,OwnedRwLockReadGuard,RwLock,Semaphore};
use zeroize::Zeroize;

fn boundary()->SafeError{SafeError::new("SECRET_BOUNDARY")}
fn escape(value:&str)->String{value.replace('~',"~0").replace('/',"~1")}
fn tokens(path:&str)->Result<Vec<String>,SafeError>{
    if !path.starts_with('/')||path.len()>4096{return Err(boundary());}
    path[1..].split('/').map(|part|{
        let mut value=String::new();let mut chars=part.chars();
        while let Some(c)=chars.next(){if c=='~'{value.push(match chars.next(){Some('0')=>'~',Some('1')=>'/',_=>return Err(boundary())});}else{value.push(c);}}
        Ok(value)
    }).collect()
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::vault::VaultError;
    struct ExistingVault;
    impl VaultPort for ExistingVault{
        fn read(&self,_:&str)->Result<zeroize::Zeroizing<Vec<u8>>,VaultError>{Ok(zeroize::Zeroizing::new(vec![3;32]))}
        fn write(&self,_:&str,_:&[u8])->Result<(),VaultError>{panic!("valid orphan must not be overwritten")}
    }
    struct PausedNonce{calls:std::sync::atomic::AtomicUsize,entered:std::sync::mpsc::Sender<()>,release:std::sync::Mutex<std::sync::mpsc::Receiver<()>>}
    impl NonceSource for PausedNonce{
        fn fill(&self,nonce:&mut[u8;12])->Result<(),SafeError>{
            if self.calls.fetch_add(1,Ordering::SeqCst)==1{self.entered.send(()).unwrap();self.release.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();}
            SystemNonceSource.fill(nonce)
        }
    }
    #[tokio::test(flavor="multi_thread",worker_threads=4)]
    async fn cancel_epoch_and_expiry_rechecked_after_crypto_before_business_commit(){
        for race in ["cancel","epoch","expiry"]{
            let directory=std::env::temp_dir().join(format!("configcenter-secret-race-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
            let(entered,notice)=std::sync::mpsc::channel();let(release,waiter)=std::sync::mpsc::channel();
            let core=ConfigService::open_with_nonce_source(&path,Arc::new(PausedNonce{calls:std::sync::atomic::AtomicUsize::new(0),entered,release:std::sync::Mutex::new(waiter)})).await.unwrap();
            let secrets=SecretRequestService::new(core.clone(),Arc::new(ExistingVault));
            let request=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"race".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
            let handle=secrets.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},1).await.unwrap();secrets.claim(&handle,1).await.unwrap();
            let owned=secrets.clone();let submitted=handle.clone();let task=tokio::spawn(async move{owned.submit(PrivateInput{handle:submitted,values:vec!["canary-private".into()]},1).await});
            tokio::task::spawn_blocking(move||notice.recv_timeout(Duration::from_secs(10)).unwrap()).await.unwrap();
            match race {
                "cancel"=>secrets.cancel(&handle,1).await.unwrap(),
                "epoch"=>{secrets.invalidate_all().await;},
                _=>{let sessions=secrets.sessions.lock().await;let session=sessions.get(&handle).unwrap();session.validity.lock().await.created=Instant::now()-Duration::from_secs(301);},
            }
            release.send(()).unwrap();let result=task.await.unwrap();assert!(matches!(result,Err(error) if error.code=="SECRET_STALE"));
            assert!(core.read_config(&request.workspace_id,&request.config_id).await.unwrap().is_none());
            let db=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();
            assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM crypto_nonce_reservations").fetch_one(&db).await.unwrap(),2);
            assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM keysets").fetch_one(&db).await.unwrap(),0);db.close().await;
            core.close().await;std::fs::remove_dir_all(directory).unwrap();
        }
    }
    #[tokio::test(flavor="multi_thread",worker_threads=4)]
    async fn queued_secret_commit_rejects_cancel_and_expiry_and_serializes_lock_invalidation(){
        for race in ["cancel","epoch","expiry"]{
            let directory=std::env::temp_dir().join(format!("configcenter-queued-secret-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
            let core=ConfigService::open(&path).await.unwrap();let barrier=Arc::new(PreparedBarrier{ready:tokio::sync::Notify::new(),release:tokio::sync::Notify::new()});
            let mut secrets=SecretRequestService::new(core.clone(),Arc::new(ExistingVault));secrets.before_enqueue=Some(barrier.clone());
            let request=SaveRequest{workspace_id:core.list_workspaces().await.unwrap()[0].id.clone(),config_id:new_id().unwrap(),name:"queued race".into(),format:"json".into(),body:"{}".into(),expected_revision:None,correlation_id:new_id().unwrap()};
            let handle=secrets.begin(Declaration{request:request.clone(),fields:vec!["/credential".into()]},1).await.unwrap();secrets.claim(&handle,1).await.unwrap();
            let owned=secrets.clone();let submitted=handle.clone();let task=tokio::spawn(async move{owned.submit(PrivateInput{handle:submitted,values:vec!["private queued".into()]},1).await});
            barrier.ready.notified().await;
            let db=sqlx::SqlitePool::connect(&format!("sqlite:{}",path.display())).await.unwrap();let mut lock=db.acquire().await.unwrap();sqlx::query("BEGIN IMMEDIATE").execute(&mut *lock).await.unwrap();
            barrier.release.notify_one();tokio::time::sleep(Duration::from_millis(100)).await;assert!(!task.is_finished());
            let invalidation=match race{
                "cancel"=>{secrets.cancel(&handle,1).await.unwrap();None},
                "epoch"=>{let owned=secrets.clone();let task=tokio::spawn(async move{owned.invalidate_all().await;});tokio::task::yield_now().await;assert!(!task.is_finished());Some(task)},
                _=>{let sessions=secrets.sessions.lock().await;sessions.get(&handle).unwrap().validity.lock().await.created=Instant::now()-Duration::from_secs(301);None}
            };
            sqlx::query("ROLLBACK").execute(&mut *lock).await.unwrap();drop(lock);
            if let Some(task)=invalidation{task.await.unwrap();}
            let result=task.await.unwrap();
            if race=="epoch" {
                // Invalidation observed a commit already admitted by its shared permit, so it
                // waits for the atomic write rather than reporting staleness before it lands.
                assert!(result.is_ok());assert!(core.read_config(&request.workspace_id,&request.config_id).await.unwrap().is_some());
                assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM keysets").fetch_one(&db).await.unwrap(),1);
            }else{
                assert!(matches!(result,Err(error) if error.code=="SECRET_STALE"));assert!(core.read_config(&request.workspace_id,&request.config_id).await.unwrap().is_none());
                assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM keysets").fetch_one(&db).await.unwrap(),0);
            }
            assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM crypto_nonce_reservations").fetch_one(&db).await.unwrap(),2);
            db.close().await;core.close().await;std::fs::remove_dir_all(directory).unwrap();
        }
    }
}
fn array_index(value:&str)->Result<usize,SafeError>{
    if value.is_empty()||(value.len()>1&&value.starts_with('0'))||!value.bytes().all(|c|c.is_ascii_digit()){return Err(boundary());}
    value.parse().map_err(|_|boundary())
}
pub fn canonical_declarations(body:&str,paths:&[String])->Result<Vec<String>,SafeError>{
    validate_reference_json(body)?;
    if paths.is_empty()||paths.len()>64{return Err(boundary());}
    let mut tree:Value=serde_json::from_str(body).map_err(|_|boundary())?;
    let mut result=Vec::new();let mut seen=HashSet::new();let mut original=HashSet::new();
    for path in paths {
        if !original.insert(path){return Err(boundary());}
        let mut parts=tokens(path)?;let last=parts.pop().ok_or_else(boundary)?;
        let parent_path=parts.iter().map(|s|format!("/{}",escape(s))).collect::<String>();
        let parent=tree.pointer(&parent_path).ok_or_else(boundary)?;
        let last=match parent {
            Value::Object(object)=>{if last=="$configcenter.secretRef"||object.contains_key(&last){return Err(SafeError::new("DRAFT_PLAINTEXT"));}last},
            Value::Array(array)=>{let index=if last=="-"{array.len()}else{array_index(&last)?};if index!=array.len(){return Err(SafeError::new("DRAFT_PLAINTEXT"));}index.to_string()},
            _=>return Err(boundary()),
        };
        let canonical=format!("{parent_path}/{}",escape(&last));
        if !seen.insert(canonical.clone())||result.iter().any(|old:&String|old.starts_with(&(canonical.clone()+"/"))||canonical.starts_with(&(old.clone()+"/"))){return Err(boundary());}
        insert_reference(&mut tree,&canonical,Value::Null)?;
        result.push(canonical);
    }
    Ok(result)
}
pub(crate) fn insert_reference(tree:&mut Value,path:&str,value:Value)->Result<(),SafeError>{
    let mut parts=tokens(path)?;let last=parts.pop().ok_or_else(boundary)?;
    let parent=parts.iter().map(|s|format!("/{}",escape(s))).collect::<String>();
    match tree.pointer_mut(&parent).ok_or_else(boundary)? {
        Value::Object(map)=>{if map.contains_key(&last){return Err(boundary());}map.insert(last,value);},
        Value::Array(array)=>{if array_index(&last)?!=array.len(){return Err(boundary());}array.push(value);},
        _=>return Err(boundary()),
    }Ok(())
}
pub(crate) fn references(body:&str)->Result<HashMap<String,Value>,SafeError>{
    validate_reference_json(body)?;let tree:Value=serde_json::from_str(body).map_err(|_|boundary())?;
    fn visit(node:&Value,path:String,refs:&mut HashMap<String,Value>)->Result<(),SafeError>{
        match node {
            Value::Object(map) if map.contains_key("$configcenter.secretRef")=>{
                if map.len()!=1{return Err(boundary());}refs.insert(path,node.clone());
            },
            Value::Object(map)=>for(k,v)in map{visit(v,format!("{path}/{}",escape(k)),refs)?;},
            Value::Array(array)=>for(i,v)in array.iter().enumerate(){visit(v,format!("{path}/{i}"),refs)?;},_=>{},
        }Ok(())
    }
    let mut refs=HashMap::new();visit(&tree,String::new(),&mut refs)?;Ok(refs)
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct Declaration {pub request:SaveRequest,pub fields:Vec<String>}
#[derive(Clone,Serialize)]
#[serde(rename_all="camelCase")]
pub struct ClaimedRequest {pub handle:String,pub name:String,pub fields:Vec<String>}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateInput {pub handle:String,pub values:Vec<String>}
impl Drop for PrivateInput{fn drop(&mut self){self.values.zeroize();}}
#[derive(PartialEq,Eq)]
pub(crate) enum RequestStatus{Open,Preparing,Committing,Cancelled,Finished}
pub(crate) struct Validity {pub status:RequestStatus,pub created:Instant,pub epoch:u64}
pub(crate) struct Session {request:SaveRequest,fields:Vec<String>,owner:u64,claimed:bool,validity:Arc<Mutex<Validity>>}
pub(crate) struct PreparedField {pub reference:SecretRef,pub envelope:AeadEnvelope}
pub(crate) struct PreparedSecrets {pub keyset:String,pub wrap:Option<AeadEnvelope>,pub fields:Vec<PreparedField>,pub validity:Arc<Mutex<Validity>>,pub epoch:Arc<AtomicU64>,_commit_permit:OwnedRwLockReadGuard<()>}
#[cfg(test)]
struct PreparedBarrier{ready:tokio::sync::Notify,release:tokio::sync::Notify}
#[derive(Clone)]
pub struct SecretRequestService {core:ConfigService,root:Arc<RootProvisioner>,sessions:Arc<Mutex<HashMap<String,Session>>>,epoch:Arc<AtomicU64>,commit_gate:Arc<RwLock<()>>,budget:Arc<Semaphore>,#[cfg(test)] before_enqueue:Option<Arc<PreparedBarrier>>}
impl SecretRequestService {
    pub async fn authenticate_stored(&self)->Result<(),SafeError>{
        if !self.core.repository.has_keysets().await?{return Ok(());}
        let root=self.root.load(true).await?;
        let mut keys=HashMap::new();
        for workspace in self.core.list_workspaces().await? {
            if let Some(keyset)=self.core.repository.read_keyset(&workspace.id).await? {
                let aad=encode_aad(WRAP,&AadContext{dataset:self.core.dataset_id(),workspace:&workspace.id,config:None,path:None,keyset:&keyset.id,generation:None})?;
                let key=SecretKey::from_authenticated(authenticate(root.bytes(),&keyset.nonce,&keyset.wrapped,&aad)?)?;
                keys.insert(keyset.id,key);
            }
        }
        // Authenticate all saved fields privately; no plaintext-returning application method.
        for field in self.core.repository.encrypted_fields().await? {
            let key=keys.get(&field.keyset).ok_or_else(||SafeError::new("AUTH_FAILED"))?;
            let aad=encode_aad(FIELD,&AadContext{dataset:self.core.dataset_id(),workspace:&field.workspace,config:Some(&field.config),path:Some(&field.path),keyset:&field.keyset,generation:Some(field.generation)})?;
            let _private=authenticate(key.bytes(),&field.nonce,&field.ciphertext,&aad)?;
        }Ok(())
    }
    pub fn new(core:ConfigService,vault:Arc<dyn VaultPort>)->Self{
        let target=format!("xyz.131494.configcenter/{}/root/1",core.dataset_id());
        Self{core,root:Arc::new(RootProvisioner::new(vault,target)),sessions:Arc::new(Mutex::new(HashMap::new())),epoch:Arc::new(AtomicU64::new(1)),commit_gate:Arc::new(RwLock::new(())),budget:Arc::new(Semaphore::new(8*1024*1024)),#[cfg(test)] before_enqueue:None}
    }
    pub async fn begin(&self,mut declaration:Declaration,owner:u64)->Result<String,SafeError>{
        let request=&mut declaration.request;
        request.name=validate_name(&request.name)?;
        if !valid_id(&request.config_id)||!valid_id(&request.workspace_id)||!valid_id(&request.correlation_id)||request.format!="json"||request.expected_revision.as_deref().is_some_and(|id|!valid_id(id)){return Err(boundary());}
        let fields=canonical_declarations(&request.body,&declaration.fields)?;
        self.core.repository.check_declarations(request,&fields).await?;
        let mut sessions=self.sessions.lock().await;
        sessions.retain(|_,s|s.validity.try_lock().map_or(true,|v|v.status!=RequestStatus::Open||v.created.elapsed()<Duration::from_secs(300)));
        if sessions.len()>=64{return Err(SafeError::new("DB_BUSY"));}
        let handle=new_id()?;sessions.insert(handle.clone(),Session{request:request.clone(),fields,owner,claimed:false,validity:Arc::new(Mutex::new(Validity{status:RequestStatus::Open,created:Instant::now(),epoch:self.epoch.load(Ordering::SeqCst)}))});Ok(handle)
    }
    pub async fn claim(&self,handle:&str,owner:u64)->Result<ClaimedRequest,SafeError>{
        let mut sessions=self.sessions.lock().await;let session=sessions.get_mut(handle).ok_or_else(boundary)?;
        let validity=session.validity.lock().await;
        if session.owner!=owner||session.claimed||validity.status!=RequestStatus::Open||validity.created.elapsed()>=Duration::from_secs(300){return Err(boundary());}
        session.claimed=true;Ok(ClaimedRequest{handle:handle.into(),name:session.request.name.clone(),fields:session.fields.clone()})
    }
    pub async fn cancel(&self,handle:&str,owner:u64)->Result<(),SafeError>{
        let mut sessions=self.sessions.lock().await;let session=sessions.get(handle).ok_or_else(boundary)?;
        if session.owner!=owner{return Err(boundary());}
        let mut validity=session.validity.lock().await;
        if matches!(validity.status,RequestStatus::Committing|RequestStatus::Finished){return Err(SafeError::new("OUTCOME_UNKNOWN"));}
        validity.status=RequestStatus::Cancelled;drop(validity);sessions.remove(handle);Ok(())
    }
    pub async fn invalidate_all(&self){
        let _exclusive=self.commit_gate.write().await;
        self.epoch.fetch_add(1,Ordering::SeqCst);
        self.sessions.lock().await.clear();
    }
    pub async fn submit(&self,input:PrivateInput,owner:u64)->Result<ConfigView,SafeError>{
        let owned=self.clone();
        tokio::spawn(async move{owned.submit_owned(input,owner).await}).await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?
    }
    async fn submit_owned(&self,input:PrivateInput,owner:u64)->Result<ConfigView,SafeError>{
        let (request,fields,validity)={
            let sessions=self.sessions.lock().await;let session=sessions.get(&input.handle).ok_or_else(boundary)?;
            let mut validity=session.validity.lock().await;
            if session.owner!=owner||!session.claimed||validity.status!=RequestStatus::Open||validity.created.elapsed()>=Duration::from_secs(300){return Err(boundary());}
            validity.status=RequestStatus::Preparing;
            (session.request.clone(),session.fields.clone(),session.validity.clone())
        };
        let result=self.prepare_and_save(request,fields,validity.clone(),&input.values).await;
        validity.lock().await.status=RequestStatus::Finished;
        self.sessions.lock().await.remove(&input.handle);result
    }
    async fn prepare_and_save(&self,request:SaveRequest,fields:Vec<String>,validity:Arc<Mutex<Validity>>,values:&[String])->Result<ConfigView,SafeError>{
        if values.len()!=fields.len()||values.iter().any(|v|v.is_empty()||v.len()>65536){return Err(SafeError::new("SECRET_INPUT"));}
        // Charge retained input, prepared ciphertext/tag and bounded metadata together.
        let bytes=values.iter().map(String::len).sum::<usize>()*2+fields.iter().map(String::len).sum::<usize>()*2+fields.len()*256+request.body.len();
        let _budget=self.budget.clone().try_acquire_many_owned(bytes as u32).map_err(|_|SafeError::new("DB_BUSY"))?;
        self.core.claim_secret_operation(&request).await?;
        let root=self.root.load(self.core.repository.has_keysets().await?).await?;
        crate::sqlite::fault_point("after_root").await?;
        for _ in 0..3 {
            {let guard=validity.lock().await;if guard.status!=RequestStatus::Preparing||guard.created.elapsed()>=Duration::from_secs(300)||guard.epoch!=self.epoch.load(Ordering::SeqCst){return Err(SafeError::new("SECRET_STALE"));}}
            self.core.repository.check_declarations(&request,&fields).await?;
            let existing=self.core.repository.read_keyset(&request.workspace_id).await?;
            let keyset=existing.as_ref().map(|v|v.id.clone()).map(Ok).unwrap_or_else(new_id)?;
            let context=AadContext{dataset:self.core.dataset_id(),workspace:&request.workspace_id,config:None,path:None,keyset:&keyset,generation:None};
            let aad=encode_aad(WRAP,&context)?;
            let (dek,wrap)=if let Some(existing)=existing {
                (SecretKey::from_authenticated(authenticate(root.bytes(),&existing.nonce,&existing.wrapped,&aad)?)?,None)
            }else{
                let dek=SecretKey::generate()?;
                let reservation=self.core.reserve_nonce(NonceDomain{key:format!("{}:root:1",self.core.dataset_id()),purpose:WRAP.into()}).await?;
                let wrap=encrypt(root.bytes(),reservation,&aad,dek.bytes())?;(dek,Some(wrap))
            };
            let mut prepared=Vec::new();let mut tree:Value=serde_json::from_str(&request.body).map_err(|_|boundary())?;
            for (path,value) in fields.iter().zip(values) {
                let reference=SecretRef{version:1,id:new_id()?,config_id:request.config_id.clone(),field_path:path.clone(),keyset_id:keyset.clone(),generation:1};
                let context=AadContext{dataset:self.core.dataset_id(),workspace:&request.workspace_id,config:Some(&request.config_id),path:Some(path),keyset:&keyset,generation:Some(1)};
                let reservation=self.core.reserve_nonce(NonceDomain{key:keyset.clone(),purpose:FIELD.into()}).await?;
                let envelope=encrypt(dek.bytes(),reservation,&encode_aad(FIELD,&context)?,value.as_bytes())?;
                insert_reference(&mut tree,path,serde_json::json!({"$configcenter.secretRef":reference}))?;
                prepared.push(PreparedField{reference,envelope});
            }
            let mut final_request=request.clone();final_request.body=serde_json::to_string(&tree).map_err(|_|boundary())?;
            validate_reference_json(&final_request.body)?;
            // Once this permit is acquired, invalidation takes the exclusive side and cannot
            // report the request stale until the final validity check and SQLite commit complete.
            let _commit_permit=self.commit_gate.clone().read_owned().await;
            {let guard=validity.lock().await;if guard.status!=RequestStatus::Preparing||guard.created.elapsed()>=Duration::from_secs(300)||guard.epoch!=self.epoch.load(Ordering::SeqCst){return Err(SafeError::new("SECRET_STALE"));}}
            let prepared=PreparedSecrets{keyset,wrap,fields:prepared,validity:validity.clone(),epoch:self.epoch.clone(),_commit_permit};
            #[cfg(test)]
            if let Some(barrier)=&self.before_enqueue{barrier.ready.notify_one();barrier.release.notified().await;}
            match self.core.save_secrets(final_request,prepared).await {
                Err(error) if error.code=="KEYSET_RACE"=>continue,
                other=>return other,
            }
        }Err(SafeError::new("DB_BUSY"))
    }
}
