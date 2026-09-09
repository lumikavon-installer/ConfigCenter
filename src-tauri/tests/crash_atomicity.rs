#![cfg(feature="native-test")]
use configcenter::{application::ConfigService,domain::{SaveRequest,new_id,content_hash}};
use std::{path::{Path,PathBuf},process::{Command,Stdio},time::{Duration,Instant}};
use sqlx::SqlitePool;
struct OwnedChild(std::process::Child);
impl Drop for OwnedChild {fn drop(&mut self){if self.0.try_wait().ok().flatten().is_none(){let _=self.0.kill();let _=self.0.wait();}}}

fn request(space:&str,id:&str,body:&str)->SaveRequest {SaveRequest{workspace_id:space.into(),config_id:id.into(),name:"original".into(),format:"json".into(),body:body.into(),expected_revision:None,correlation_id:new_id().unwrap()}}
async fn pool(path:&Path)->SqlitePool{sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(path)).await.unwrap()}
#[derive(Debug,PartialEq)]
struct Snapshot {configs:Vec<(String,String,String)>,revisions:Vec<(String,String,Option<String>,String,String)>,receipts:Vec<(String,String,Option<String>,String)>}
async fn snapshot(path:&Path)->Snapshot {
    let pool=pool(path).await;
    let integrity:String=sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&pool).await.unwrap();assert_eq!(integrity,"ok");
    let foreign:i64=sqlx::query_scalar("SELECT count(*) FROM pragma_foreign_key_check").fetch_one(&pool).await.unwrap();assert_eq!(foreign,0);
    let mismatches:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events a JOIN config_revisions r ON r.id=a.revision_id WHERE a.config_id!=r.config_id OR a.body_hash!=r.body_hash OR a.parent_revision_id IS NOT r.parent_revision_id").fetch_one(&pool).await.unwrap();assert_eq!(mismatches,0);
    let result=Snapshot {
        configs:sqlx::query_as("SELECT id,name,current_revision_id FROM configs ORDER BY id").fetch_all(&pool).await.unwrap(),
        revisions:sqlx::query_as("SELECT id,config_id,parent_revision_id,body,body_hash FROM config_revisions ORDER BY id").fetch_all(&pool).await.unwrap(),
        receipts:sqlx::query_as("SELECT config_id,revision_id,parent_revision_id,body_hash FROM audit_events ORDER BY revision_id").fetch_all(&pool).await.unwrap(),
    };
    pool.close().await;result
}
async fn fixture()->(PathBuf,String,String){
    let path=std::env::temp_dir().join(format!("configcenter-crash-{}",new_id().unwrap())).join("store.sqlite");
    let service=ConfigService::open(&path).await.unwrap();let space=service.list_workspaces().await.unwrap().remove(0).id;let id=new_id().unwrap();
    service.create_config(request(&space,&id,"{}")).await.unwrap();service.close().await;(path,space,id)
}
fn run_child(path:&Path,action:&str,id:&str,point:&str,mode:&str){
    let barrier=path.with_file_name("barrier.json");
    let mut command=Command::new(env!("CARGO_BIN_EXE_crash_fixture"));
    command.args([path.to_str().unwrap(),action,id]).env("CONFIGCENTER_FAULT_POINT",point).env("CONFIGCENTER_FAULT_MODE",mode).env("CONFIGCENTER_FAULT_BARRIER",&barrier).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
    let mut child=OwnedChild(command.spawn().unwrap());
    let deadline=Instant::now()+Duration::from_secs(10);
    loop {
        if barrier.exists(){
            let evidence=std::fs::read_to_string(&barrier).unwrap();assert_eq!(evidence,point);
            if mode=="hold"{child.0.kill().unwrap();let _=child.0.wait().unwrap();return;}
        }
        if let Some(status)=child.0.try_wait().unwrap(){assert!(status.success(),"fixture failed: {point}/{mode}");assert!(barrier.exists(),"missing executed fault boundary: {point}/{mode}");return;}
        if Instant::now()>deadline{panic!("owned child timed out: {point}/{mode}");}
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[tokio::test]
async fn each_write_boundary_rolls_back_or_survives_owned_process_kill(){
    let batch=Instant::now();let mut cases=0;
    for action in ["create","update"] {for mode in ["error","hold"] {for point in ["after_claim","before_write","after_config","after_revision","after_audit","before_commit","after_commit"] {
        let (path,space,id)=fixture().await;let old=snapshot(&path).await;
        let target=if action=="create"{new_id().unwrap()}else{id.clone()};
        run_child(&path,action,&target,point,mode);
        let new=snapshot(&path).await;
        if point!="after_commit"{assert_eq!(new,old,"mixed tuple at {action}/{point}/{mode}");}
        else {
            assert_eq!(new.revisions.len(),old.revisions.len()+1);assert_eq!(new.receipts.len(),old.receipts.len()+1);
            assert!(new.revisions.contains(&old.revisions[0]));
            assert_eq!(new.configs.len(),old.configs.len()+usize::from(action=="create"));
            let service=ConfigService::open(&path).await.unwrap();let view=service.read_config(&space,&target).await.unwrap().unwrap();
            assert_eq!(view.body,"[9]");assert_eq!(view.body_hash,content_hash("[9]"));
            assert_eq!(view.parent_revision_id,if action=="update"{Some(old.configs[0].2.clone())}else{None});service.close().await;
        }
        cases+=1;
    }}}
    assert_eq!(cases,28);assert!(batch.elapsed()<Duration::from_secs(60),"crash batch exceeded 60 seconds");
    println!("CRASH_EVIDENCE:{}",serde_json::json!({"kind":"boundaries","cases":cases,"elapsedMs":batch.elapsed().as_millis(),"processKills":14,"injectedFailures":14}));
}

#[tokio::test]
async fn cancelled_transaction_rolls_back_before_writer_connection_reuse(){
    for point in ["after_config","after_revision","after_audit","before_commit"] {
        let (path,_,id)=fixture().await;let old=snapshot(&path).await;
        run_child(&path,"update",&id,point,"cancel");
        let new=snapshot(&path).await;
        assert_eq!(new.configs.len(),1);assert_eq!(new.revisions.len(),2);assert_eq!(new.receipts.len(),2);
        assert!(new.revisions.contains(&old.revisions[0]));
    }
    println!("CRASH_EVIDENCE:{}",serde_json::json!({"kind":"cancellation","cases":4}));
}

#[tokio::test]
async fn real_busy_lock_rejects_then_recovers_without_a_partial_revision(){
    let (path,space,id)=fixture().await;let service=ConfigService::open(&path).await.unwrap();
    let original=service.read_config(&space,&id).await.unwrap().unwrap();
    let mut req=request(&space,&id,"[9]");req.expected_revision=Some(original.revision_id.clone());
    let pool=pool(&path).await;let hold=pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let error=tokio::time::timeout(Duration::from_secs(8),service.update_config(req.clone())).await.unwrap().unwrap_err();
    assert_eq!(error.code,"DB_BUSY");
    assert_eq!(service.read_with_outcome(&space,&id,Some(&req.correlation_id)).await.unwrap().outcome.unwrap().status,"rejected");
    hold.rollback().await.unwrap();pool.close().await;
    assert_eq!(service.read_config(&space,&id).await.unwrap().unwrap(),original);
    req.correlation_id=new_id().unwrap();assert_eq!(service.update_config(req).await.unwrap().body,"[9]");
    service.close().await;let result=snapshot(&path).await;assert_eq!(result.revisions.len(),2);assert_eq!(result.receipts.len(),2);
    println!("CRASH_EVIDENCE:{}",serde_json::json!({"kind":"busy","cases":1,"provenance":"actual SQLite BEGIN IMMEDIATE competing lock"}));
}
