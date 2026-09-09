use crate::domain::*;
use sqlx::{Row, SqlitePool, sqlite::{SqliteConnectOptions,SqlitePoolOptions,SqliteJournalMode,SqliteSynchronous,SqliteRow}, ConnectOptions};
use std::{path::Path,time::Duration};
use serde::Serialize;
pub const SQLITE_SOURCE:&str="2026-03-13 10:38:09 737ae4a34738ffa0c3ff7f9bb18df914dd1cad163f28fd6b6e114a344fe6d618";
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct ConnectionEvidence {
    pub journal_mode:String,pub synchronous:i64,pub foreign_keys:i64,pub busy_timeout:i64,
    pub sqlite_version:String,pub sqlite_source_id:String,pub compile_options:Vec<String>,
}
async fn inspect(connection:&mut sqlx::SqliteConnection)->Result<ConnectionEvidence,sqlx::Error>{
    let journal_mode=sqlx::query_scalar("PRAGMA journal_mode").fetch_one(&mut *connection).await?;
    let synchronous=sqlx::query_scalar("PRAGMA synchronous").fetch_one(&mut *connection).await?;
    let foreign_keys=sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&mut *connection).await?;
    let busy_timeout=sqlx::query_scalar("PRAGMA busy_timeout").fetch_one(&mut *connection).await?;
    let sqlite_version=sqlx::query_scalar("SELECT sqlite_version()").fetch_one(&mut *connection).await?;
    let sqlite_source_id=sqlx::query_scalar("SELECT sqlite_source_id()").fetch_one(&mut *connection).await?;
    let compile_options=sqlx::query_scalar("PRAGMA compile_options").fetch_all(&mut *connection).await?;
    let evidence=ConnectionEvidence{journal_mode,synchronous,foreign_keys,busy_timeout,sqlite_version,sqlite_source_id,compile_options};
    if evidence.journal_mode!="wal"||evidence.synchronous!=2||evidence.foreign_keys!=1||evidence.busy_timeout!=5000||evidence.sqlite_version!="3.51.3"||evidence.sqlite_source_id!=SQLITE_SOURCE {return Err(sqlx::Error::Protocol("storage settings mismatch".into()));}
    Ok(evidence)
}
fn db_error(error:sqlx::Error)->SafeError {
    if let Some(db)=error.as_database_error(){
        if db.is_unique_violation(){return SafeError::new("NAME_CONFLICT");}
        if matches!(db.code().as_deref(),Some("5"|"6"|"261"|"517")){return SafeError::new("DB_BUSY");}
    }
    SafeError::new("DISK_WRITE_FAILED")
}
pub struct SqliteRepository { pool:SqlitePool, pub dataset_id:String }
// Environment-controlled fault seams exist only in explicitly built test binaries.
// Production saves never consult test environment variables.
async fn fault_point(_point:&str)->Result<(),SafeError>{
    #[cfg(feature="native-test")]
    if std::env::var("CONFIGCENTER_FAULT_POINT").as_deref()==Ok(_point){
        static FIRED:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
        if FIRED.swap(true,std::sync::atomic::Ordering::SeqCst){return Ok(());}
        let path=std::path::PathBuf::from(std::env::var("CONFIGCENTER_FAULT_BARRIER").map_err(|_|SafeError::new("ACCESS_DENIED"))?);
        let temporary=path.with_extension("ready");
        std::fs::write(&temporary,_point).map_err(|_|SafeError::new("DISK_WRITE_FAILED"))?;
        std::fs::rename(temporary,path).map_err(|_|SafeError::new("DISK_WRITE_FAILED"))?;
        if matches!(std::env::var("CONFIGCENTER_FAULT_MODE").as_deref(),Ok("hold"|"cancel")) {loop{tokio::time::sleep(Duration::from_millis(50)).await;}}
        return Err(SafeError::new("DISK_WRITE_FAILED"));
    }
    Ok(())
}
impl SqliteRepository {
    pub async fn open_checked(path:&Path)->Result<Self,SafeError>{
        if !path.is_absolute()||path.to_string_lossy().starts_with("\\\\"){return Err(SafeError::new("ACCESS_DENIED"));}
        std::fs::create_dir_all(path.parent().ok_or_else(||SafeError::new("ACCESS_DENIED"))?).map_err(|_|SafeError::new("DISK_WRITE_FAILED"))?;
        let options=SqliteConnectOptions::new().filename(path).create_if_missing(true).journal_mode(SqliteJournalMode::Wal).synchronous(SqliteSynchronous::Full).foreign_keys(true).busy_timeout(Duration::from_millis(5000)).disable_statement_logging();
        let pool=SqlitePoolOptions::new().max_connections(4).after_connect(|connection,_|Box::pin(async move{inspect(connection).await?;Ok(())})).connect_with(options).await.map_err(db_error)?;
        sqlx::migrate!("./migrations").run(&pool).await.map_err(|_|SafeError::new("STORAGE_CORRUPT"))?;
        let mut tx=pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_error)?;
        sqlx::query("INSERT OR IGNORE INTO dataset_identity(singleton,id,schema_version) VALUES(1,?,1)").bind(new_id()?).execute(&mut *tx).await.map_err(db_error)?;
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM workspaces").fetch_one(&mut *tx).await.map_err(db_error)?;
        if count==0{sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,'本地空间')").bind(new_id()?).execute(&mut *tx).await.map_err(db_error)?;}
        let dataset_id=sqlx::query_scalar("SELECT id FROM dataset_identity WHERE singleton=1 AND schema_version=1").fetch_one(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;Ok(Self{pool,dataset_id})
    }
    pub async fn list_workspaces(&self)->Result<Vec<Workspace>,SafeError>{
        sqlx::query("SELECT id,name FROM workspaces ORDER BY name COLLATE BINARY").fetch_all(&self.pool).await.map_err(db_error)?.into_iter().map(|r|Ok(Workspace{id:r.try_get("id").map_err(db_error)?,name:r.try_get("name").map_err(db_error)?})).collect()
    }
    pub async fn list_configs(&self,space:&str)->Result<Vec<ConfigView>,SafeError>{
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.workspace_id=? ORDER BY c.name COLLATE BINARY").bind(space).fetch_all(&self.pool).await.map_err(db_error)?.iter().map(view).collect()
    }
    pub async fn read(&self,space:&str,id:&str)->Result<Option<ConfigView>,SafeError>{
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.workspace_id=? AND c.id=?").bind(space).bind(id).fetch_optional(&self.pool).await.map_err(db_error)?.as_ref().map(view).transpose()
    }
    pub async fn create(&self,request:SaveRequest)->Result<ConfigView,SafeError>{
        self.save_checked(request,false).await
    }
    pub async fn claim_operation(&self,space:&str,id:&str,correlation:&str)->Result<(),SafeError>{
        sqlx::query("INSERT INTO operation_claims(dataset_id,workspace_id,config_id,correlation_id) VALUES(?,?,?,?)").bind(&self.dataset_id).bind(space).bind(id).bind(correlation).execute(&self.pool).await.map_err(|error|{
            if error.as_database_error().is_some_and(|db|db.is_unique_violation()){SafeError::new("OPERATION_REUSED")}
            else {let error=db_error(error);if error.code=="DB_BUSY"{error}else{SafeError::new("OUTCOME_UNKNOWN")}}
        })?;
        fault_point("after_claim").await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?;
        Ok(())
    }
    pub async fn save_checked(&self,request:SaveRequest,update:bool)->Result<ConfigView,SafeError>{
        let revision=new_id()?;let hash=content_hash(&request.body);
        let mut tx=self.pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_error)?;
        let result=async {
        fault_point("before_write").await?;
        let reused:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE dataset_id=? AND config_id=? AND correlation_id=?").bind(&self.dataset_id).bind(&request.config_id).bind(&request.correlation_id).fetch_one(&mut *tx).await.map_err(db_error)?;
        if reused!=0{return Err(SafeError::new("OPERATION_REUSED"));}
        let parent=if update {
            let current:Option<String>=sqlx::query_scalar("SELECT current_revision_id FROM configs WHERE id=? AND workspace_id=? AND dataset_id=?").bind(&request.config_id).bind(&request.workspace_id).bind(&self.dataset_id).fetch_optional(&mut *tx).await.map_err(db_error)?;
            if current.is_none()||current!=request.expected_revision{return Err(SafeError::conflict(request.expected_revision.clone(),current));}
            let changed=sqlx::query("UPDATE configs SET name=?,current_revision_id=? WHERE id=? AND workspace_id=? AND current_revision_id=?").bind(&request.name).bind(&revision).bind(&request.config_id).bind(&request.workspace_id).bind(&current).execute(&mut *tx).await.map_err(db_error)?;
            if changed.rows_affected()!=1{return Err(SafeError::new("REVISION_CONFLICT"));}current
        }else{
            sqlx::query("INSERT INTO configs(id,dataset_id,workspace_id,name,format,current_revision_id) VALUES(?,?,?,?,'json',?)").bind(&request.config_id).bind(&self.dataset_id).bind(&request.workspace_id).bind(&request.name).bind(&revision).execute(&mut *tx).await.map_err(db_error)?;None
        };
        fault_point("after_config").await?;
        sqlx::query("INSERT INTO config_revisions(id,config_id,parent_revision_id,body,body_hash) VALUES(?,?,?,?,?)").bind(&revision).bind(&request.config_id).bind(&parent).bind(&request.body).bind(&hash).execute(&mut *tx).await.map_err(db_error)?;
        fault_point("after_revision").await?;
        sqlx::query("INSERT INTO audit_events(id,dataset_id,config_id,correlation_id,revision_id,parent_revision_id,body_hash,actor,action,result,source) VALUES(?,?,?,?,?,?,?,'desktop',?,'committed','application')").bind(new_id()?).bind(&self.dataset_id).bind(&request.config_id).bind(&request.correlation_id).bind(&revision).bind(&parent).bind(&hash).bind(if update{"update"}else{"create"}).execute(&mut *tx).await.map_err(db_error)?;
        fault_point("after_audit").await?;
        let created_at=sqlx::query_scalar("SELECT created_at FROM configs WHERE id=?").bind(&request.config_id).fetch_one(&mut *tx).await.map_err(db_error)?;
        // Construct response before commit; no fallible read after a known committed write.
        fault_point("before_commit").await?;
        Ok(ConfigView{dataset_id:self.dataset_id.clone(),workspace_id:request.workspace_id,config_id:request.config_id,name:request.name,format:request.format,body:request.body,revision_id:revision,parent_revision_id:parent,body_hash:hash,created_at:Some(created_at)})
        }.await;
        match result {
            Ok(view)=>{tx.commit().await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?;fault_point("after_commit").await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?;Ok(view)},
            Err(error)=>{tx.rollback().await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?;Err(error)}
        }
    }
    pub async fn find_save_receipt(&self,space:&str,id:&str,correlation:&str)->Result<Option<SaveOutcomeView>,SafeError>{
        let row=sqlx::query("SELECT a.revision_id,a.parent_revision_id,a.body_hash FROM audit_events a JOIN configs c ON c.id=a.config_id AND c.dataset_id=a.dataset_id WHERE a.dataset_id=? AND c.workspace_id=? AND a.config_id=? AND a.correlation_id=? AND a.result='committed'").bind(&self.dataset_id).bind(space).bind(id).bind(correlation).fetch_optional(&self.pool).await.map_err(db_error)?;
        row.map(|row|Ok(SaveOutcomeView{status:"committed".into(),correlation_id:correlation.into(),revision_id:Some(row.try_get("revision_id").map_err(db_error)?),parent_revision_id:row.try_get("parent_revision_id").map_err(db_error)?,body_hash:Some(row.try_get("body_hash").map_err(db_error)?)})).transpose()
    }
    pub async fn verify_initial_receipt(&self,value:&ConfigView,correlation:&str)->Result<(),SafeError>{
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE dataset_id=? AND config_id=? AND correlation_id=? AND revision_id=? AND parent_revision_id IS NULL AND body_hash=? AND result='committed'").bind(&value.dataset_id).bind(&value.config_id).bind(correlation).bind(&value.revision_id).bind(&value.body_hash).fetch_one(&self.pool).await.map_err(db_error)?;
        if count!=1{return Err(SafeError::new("STORAGE_CORRUPT"));}Ok(())
    }
    pub async fn connection_evidence(&self)->Result<ConnectionEvidence,SafeError>{let mut connection=self.pool.acquire().await.map_err(db_error)?;inspect(&mut connection).await.map_err(db_error)}
    pub async fn close(&self){self.pool.close().await;}
}
fn view(row:&SqliteRow)->Result<ConfigView,SafeError>{
    Ok(ConfigView{dataset_id:row.try_get("dataset_id").map_err(db_error)?,workspace_id:row.try_get("workspace_id").map_err(db_error)?,config_id:row.try_get("config_id").map_err(db_error)?,name:row.try_get("name").map_err(db_error)?,format:row.try_get("format").map_err(db_error)?,body:row.try_get("body").map_err(db_error)?,revision_id:row.try_get("revision_id").map_err(db_error)?,parent_revision_id:row.try_get("parent_revision_id").map_err(db_error)?,body_hash:row.try_get("body_hash").map_err(db_error)?,created_at:row.try_get("created_at").map_err(db_error)?})
}
