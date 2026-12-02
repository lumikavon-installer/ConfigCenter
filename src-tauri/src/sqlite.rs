use crate::domain::*;
use serde::Serialize;
use sqlx::{
    ConnectOptions, Row, SqlitePool,
    sqlite::{
        SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow, SqliteSynchronous,
    },
};
use std::{path::Path, time::Duration};
pub const SQLITE_SOURCE: &str =
    "2026-03-13 10:38:09 737ae4a34738ffa0c3ff7f9bb18df914dd1cad163f28fd6b6e114a344fe6d618";
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionEvidence {
    pub journal_mode: String,
    pub synchronous: i64,
    pub foreign_keys: i64,
    pub busy_timeout: i64,
    pub sqlite_version: String,
    pub sqlite_source_id: String,
    pub compile_options: Vec<String>,
}
async fn inspect(
    connection: &mut sqlx::SqliteConnection,
) -> Result<ConnectionEvidence, sqlx::Error> {
    let journal_mode = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut *connection)
        .await?;
    let synchronous = sqlx::query_scalar("PRAGMA synchronous")
        .fetch_one(&mut *connection)
        .await?;
    let foreign_keys = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&mut *connection)
        .await?;
    let busy_timeout = sqlx::query_scalar("PRAGMA busy_timeout")
        .fetch_one(&mut *connection)
        .await?;
    let sqlite_version = sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(&mut *connection)
        .await?;
    let sqlite_source_id = sqlx::query_scalar("SELECT sqlite_source_id()")
        .fetch_one(&mut *connection)
        .await?;
    let compile_options = sqlx::query_scalar("PRAGMA compile_options")
        .fetch_all(&mut *connection)
        .await?;
    let evidence = ConnectionEvidence {
        journal_mode,
        synchronous,
        foreign_keys,
        busy_timeout,
        sqlite_version,
        sqlite_source_id,
        compile_options,
    };
    if evidence.journal_mode != "wal"
        || evidence.synchronous != 2
        || evidence.foreign_keys != 1
        || evidence.busy_timeout != 5000
        || evidence.sqlite_version != "3.51.3"
        || evidence.sqlite_source_id != SQLITE_SOURCE
    {
        return Err(sqlx::Error::Protocol("storage settings mismatch".into()));
    }
    Ok(evidence)
}
fn db_error(error: sqlx::Error) -> SafeError {
    if let Some(db) = error.as_database_error() {
        if db.is_unique_violation() {
            return SafeError::new("NAME_CONFLICT");
        }
        if matches!(db.code().as_deref(), Some("5" | "6" | "261" | "517")) {
            return SafeError::new("DB_BUSY");
        }
    }
    SafeError::new("DISK_WRITE_FAILED")
}
fn workspace_db_error(error: sqlx::Error) -> SafeError {
    if error
        .as_database_error()
        .is_some_and(|db| db.is_unique_violation())
    {
        return SafeError::new("WORKSPACE_NAME_CONFLICT");
    }
    db_error(error)
}
pub struct SqliteRepository {
    pool: SqlitePool,
    pub dataset_id: String,
    nonce_source: std::sync::Arc<dyn crate::crypto::NonceSource>,
}
#[derive(Clone)]
pub(crate) struct StoredDesktopSettings {
    pub close_to_tray: bool,
    pub autostart_enabled: bool,
    pub theme: String,
}
fn desktop_theme(value: String) -> Result<String, SafeError> {
    matches!(value.as_str(), "system" | "light" | "dark")
        .then_some(value)
        .ok_or_else(|| SafeError::new("STORAGE_CORRUPT"))
}
fn portable_preferences(value: &serde_json::Value) -> Result<(String, bool), SafeError> {
    let theme = value
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .filter(|theme| matches!(*theme, "system" | "light" | "dark"))
        .ok_or_else(|| SafeError::new("SYNC_SETTINGS"))?;
    let close_to_tray = value
        .get("close_to_tray")
        .and_then(serde_json::Value::as_bool)
        .ok_or_else(|| SafeError::new("SYNC_SETTINGS"))?;
    Ok((theme.into(), close_to_tray))
}
pub(crate) struct StoredKeyset {
    pub id: String,
    pub nonce: [u8; 12],
    pub wrapped: Vec<u8>,
}
pub(crate) struct StoredField {
    pub workspace: String,
    pub config: String,
    pub path: String,
    pub keyset: String,
    pub generation: u64,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}
// Environment-controlled fault seams exist only in explicitly built test binaries.
// Production saves never consult test environment variables.
pub(crate) async fn fault_point(_point: &str) -> Result<(), SafeError> {
    #[cfg(feature = "native-test")]
    if std::env::var("CONFIGCENTER_FAULT_POINT").as_deref() == Ok(_point) {
        static FIRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if FIRED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Ok(());
        }
        let path = std::path::PathBuf::from(
            std::env::var("CONFIGCENTER_FAULT_BARRIER")
                .map_err(|_| SafeError::new("ACCESS_DENIED"))?,
        );
        let temporary = path.with_extension("ready");
        std::fs::write(&temporary, _point).map_err(|_| SafeError::new("DISK_WRITE_FAILED"))?;
        std::fs::rename(temporary, path).map_err(|_| SafeError::new("DISK_WRITE_FAILED"))?;
        if matches!(
            std::env::var("CONFIGCENTER_FAULT_MODE").as_deref(),
            Ok("hold" | "cancel")
        ) {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        return Err(SafeError::new("DISK_WRITE_FAILED"));
    }
    Ok(())
}
impl SqliteRepository {
    pub(crate) async fn encrypted_fields(&self) -> Result<Vec<StoredField>, SafeError> {
        sqlx::query("SELECT workspace_id,config_id,field_path,keyset_id,generation,nonce,ciphertext FROM secret_ciphertexts WHERE dataset_id=?").bind(&self.dataset_id).fetch_all(&self.pool).await.map_err(db_error)?.into_iter().map(|row|{
            let nonce:Vec<u8>=row.try_get("nonce").map_err(db_error)?;let generation:i64=row.try_get("generation").map_err(db_error)?;
            Ok(StoredField{workspace:row.try_get("workspace_id").map_err(db_error)?,config:row.try_get("config_id").map_err(db_error)?,path:row.try_get("field_path").map_err(db_error)?,keyset:row.try_get("keyset_id").map_err(db_error)?,generation:generation.try_into().map_err(|_|SafeError::new("AUTH_FAILED"))?,nonce:nonce.try_into().map_err(|_|SafeError::new("AUTH_FAILED"))?,ciphertext:row.try_get("ciphertext").map_err(db_error)?})
        }).collect()
    }
    pub(crate) async fn has_keysets(&self) -> Result<bool, SafeError> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM keysets")
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?
            > 0)
    }
    pub(crate) async fn read_keyset(
        &self,
        workspace: &str,
    ) -> Result<Option<StoredKeyset>, SafeError> {
        sqlx::query(
            "SELECT id,nonce,wrapped_dek FROM keysets WHERE dataset_id=? AND workspace_id=?",
        )
        .bind(&self.dataset_id)
        .bind(workspace)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .map(|row| {
            let nonce: Vec<u8> = row.try_get("nonce").map_err(db_error)?;
            Ok(StoredKeyset {
                id: row.try_get("id").map_err(db_error)?,
                nonce: nonce
                    .try_into()
                    .map_err(|_| SafeError::new("AUTH_FAILED"))?,
                wrapped: row.try_get("wrapped_dek").map_err(db_error)?,
            })
        })
        .transpose()
    }
    pub(crate) async fn check_declarations(
        &self,
        request: &SaveRequest,
        fields: &[String],
    ) -> Result<(), SafeError> {
        if request.format != "json" {
            return Err(SafeError::new("SECRET_BOUNDARY"));
        }
        let current = self.read(&request.workspace_id, &request.config_id).await?;
        if current.as_ref().map(|v| &v.revision_id) != request.expected_revision.as_ref() {
            return Err(SafeError::conflict(
                request.expected_revision.clone(),
                current.map(|v| v.revision_id),
            ));
        }
        let refs = crate::secrets::references(&request.body)?;
        let previous = current
            .as_ref()
            .map(|v| crate::secrets::references(&v.body))
            .transpose()?
            .unwrap_or_default();
        if refs != previous {
            return Err(SafeError::new("SECRET_BOUNDARY"));
        }
        if fields.iter().any(|field| {
            previous.keys().any(|old| {
                field == old
                    || field.starts_with(&(old.clone() + "/"))
                    || old.starts_with(&(field.clone() + "/"))
            })
        }) {
            return Err(SafeError::new("SECRET_BOUNDARY"));
        }
        let history:Vec<String>=sqlx::query_scalar("SELECT r.body FROM config_revisions r JOIN configs c ON c.id=r.config_id WHERE c.dataset_id=? AND c.workspace_id=? AND c.id=?").bind(&self.dataset_id).bind(&request.workspace_id).bind(&request.config_id).fetch_all(&self.pool).await.map_err(db_error)?;
        for body in history {
            let tree: serde_json::Value =
                serde_json::from_str(&body).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
            for field in fields {
                if tree.pointer(field).is_some() {
                    return Err(SafeError::new("HISTORICAL_PLAINTEXT"));
                }
                // A historical scalar at an ancestor cannot be relabelled as a secret subtree.
                let mut prefix = String::new();
                for part in field.split('/').skip(1) {
                    prefix.push('/');
                    prefix.push_str(part);
                    if tree
                        .pointer(&prefix)
                        .is_some_and(|node| !node.is_object() && !node.is_array())
                    {
                        return Err(SafeError::new("HISTORICAL_PLAINTEXT"));
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) async fn reserve_nonce(
        &self,
        domain: crate::crypto::NonceDomain,
    ) -> Result<crate::crypto::ReservedNonce, SafeError> {
        if !matches!(
            domain.purpose.as_str(),
            crate::crypto::WRAP | crate::crypto::FIELD
        ) || domain.key.len() > 128
        {
            return Err(SafeError::new("VALIDATION_FAILED"));
        }
        for _ in 0..3 {
            let mut bytes = [0u8; 12];
            self.nonce_source.fill(&mut bytes)?;
            let id = new_id()?;
            match sqlx::query("INSERT INTO crypto_nonce_reservations(id,key_domain,purpose,nonce) VALUES(?,?,?,?)").bind(&id).bind(&domain.key).bind(&domain.purpose).bind(bytes.as_slice()).execute(&self.pool).await {
                Ok(_)=>{fault_point("after_nonce_reservation").await?;return Ok(crate::crypto::ReservedNonce{id,domain,bytes});},
                Err(error) if error.as_database_error().is_some_and(|e|e.is_unique_violation())=>continue,
                Err(error)=>return Err(db_error(error)),
            }
        }
        Err(SafeError::new("RNG_ERROR"))
    }
    pub async fn open_checked(path: &Path) -> Result<Self, SafeError> {
        Self::open_with_nonce_source(path, std::sync::Arc::new(crate::crypto::SystemNonceSource))
            .await
    }
    pub(crate) async fn open_with_nonce_source(
        path: &Path,
        nonce_source: std::sync::Arc<dyn crate::crypto::NonceSource>,
    ) -> Result<Self, SafeError> {
        if !path.is_absolute() || path.to_string_lossy().starts_with("\\\\") {
            return Err(SafeError::new("ACCESS_DENIED"));
        }
        std::fs::create_dir_all(
            path.parent()
                .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?,
        )
        .map_err(|_| SafeError::new("DISK_WRITE_FAILED"))?;
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .foreign_keys(true)
            .busy_timeout(Duration::from_millis(5000))
            .disable_statement_logging();
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .after_connect(|connection, _| {
                Box::pin(async move {
                    inspect(connection).await?;
                    Ok(())
                })
            })
            .connect_with(options)
            .await
            .map_err(db_error)?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
        let foreign: i64 = sqlx::query_scalar("SELECT count(*) FROM pragma_foreign_key_check")
            .fetch_one(&pool)
            .await
            .map_err(db_error)?;
        let integrity: String = sqlx::query_scalar("PRAGMA quick_check")
            .fetch_one(&pool)
            .await
            .map_err(db_error)?;
        if foreign != 0 || integrity != "ok" {
            pool.close().await;
            return Err(SafeError::new("STORAGE_CORRUPT"));
        }
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_error)?;
        sqlx::query(
            "INSERT OR IGNORE INTO dataset_identity(singleton,id,schema_version) VALUES(1,?,1)",
        )
        .bind(new_id()?)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM workspaces")
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
        if count == 0 {
            sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,'本地空间')")
                .bind(new_id()?)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
        let dataset_id = sqlx::query_scalar(
            "SELECT id FROM dataset_identity WHERE singleton=1 AND schema_version=1",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(Self {
            pool,
            dataset_id,
            nonce_source,
        })
    }
    pub async fn list_workspaces(&self) -> Result<Vec<Workspace>, SafeError> {
        sqlx::query("SELECT id,name,created_at FROM workspaces ORDER BY name COLLATE BINARY")
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?
            .iter()
            .map(workspace_view)
            .collect()
    }
    pub async fn get_workspace(&self, id: &str) -> Result<Option<Workspace>, SafeError> {
        sqlx::query("SELECT id,name,created_at FROM workspaces WHERE id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .as_ref()
            .map(workspace_view)
            .transpose()
    }
    pub async fn get_workspace_by_name(&self, name: &str) -> Result<Option<Workspace>, SafeError> {
        sqlx::query("SELECT id,name,created_at FROM workspaces WHERE name=?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .as_ref()
            .map(workspace_view)
            .transpose()
    }
    pub async fn create_workspace(&self, id: &str, name: &str) -> Result<Workspace, SafeError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let result = async {
            sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,?)")
                .bind(id)
                .bind(name)
                .execute(&mut *tx)
                .await
                .map_err(workspace_db_error)?;
            sqlx::query("SELECT id,name,created_at FROM workspaces WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(workspace_db_error)
                .and_then(|row| workspace_view(&row))
        }
        .await;
        match result {
            Ok(workspace) => {
                tx.commit().await.map_err(db_error)?;
                Ok(workspace)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
    pub async fn rename_workspace(&self, id: &str, name: &str) -> Result<Workspace, SafeError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let result = async {
            let exists: i64 = sqlx::query_scalar("SELECT count(*) FROM workspaces WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
            if exists == 0 {
                return Err(SafeError::new("WORKSPACE_NOT_FOUND"));
            }
            sqlx::query("UPDATE workspaces SET name=? WHERE id=?")
                .bind(name)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(workspace_db_error)?;
            sqlx::query("SELECT id,name,created_at FROM workspaces WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)
                .and_then(|row| workspace_view(&row))
        }
        .await;
        match result {
            Ok(workspace) => {
                tx.commit().await.map_err(db_error)?;
                Ok(workspace)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
    pub async fn delete_workspace(&self, id: &str) -> Result<(), SafeError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let result = async {
            let exists: i64 = sqlx::query_scalar("SELECT count(*) FROM workspaces WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
            if exists == 0 {
                return Err(SafeError::new("WORKSPACE_NOT_FOUND"));
            }
            let total: i64 = sqlx::query_scalar("SELECT count(*) FROM workspaces")
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
            if total <= 1 {
                return Err(SafeError::new("LAST_WORKSPACE"));
            }
            let configs: i64 =
                sqlx::query_scalar("SELECT count(*) FROM configs WHERE workspace_id=?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db_error)?;
            let keysets: i64 =
                sqlx::query_scalar("SELECT count(*) FROM keysets WHERE workspace_id=?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db_error)?;
            if configs != 0 || keysets != 0 {
                return Err(SafeError::new("WORKSPACE_NOT_EMPTY"));
            }
            let deleted = sqlx::query("DELETE FROM workspaces WHERE id=?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            if deleted.rows_affected() != 1 {
                return Err(SafeError::new("WORKSPACE_NOT_FOUND"));
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => {
                tx.commit().await.map_err(db_error)?;
                Ok(())
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
    pub async fn delete_config(&self, request: &DeleteConfigRequest) -> Result<(), SafeError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let result = async {
            let current: Option<String> = sqlx::query_scalar(
                "SELECT current_revision_id FROM configs WHERE id=? AND workspace_id=? AND dataset_id=? AND deleted_at IS NULL",
            )
            .bind(&request.config_id)
            .bind(&request.workspace_id)
            .bind(&self.dataset_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?;
            let Some(current) = current else {
                return Err(SafeError::new("NOT_FOUND"));
            };
            if current != request.expected_revision {
                return Err(SafeError::conflict(
                    Some(request.expected_revision.clone()),
                    Some(current),
                ));
            }
            let deleted = sqlx::query(
                "UPDATE configs SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_name=name,name=char(31)||id WHERE id=? AND workspace_id=? AND current_revision_id=? AND deleted_at IS NULL",
            )
            .bind(&request.config_id)
            .bind(&request.workspace_id)
            .bind(&current)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            if deleted.rows_affected() != 1 {
                return Err(SafeError::new("REVISION_CONFLICT"));
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => {
                tx.commit().await.map_err(db_error)?;
                Ok(())
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
    pub async fn list_configs(&self, space: &str) -> Result<Vec<ConfigView>, SafeError> {
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.content_format AS format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.workspace_id=? AND c.deleted_at IS NULL ORDER BY c.name COLLATE BINARY").bind(space).fetch_all(&self.pool).await.map_err(db_error)?.iter().map(view).collect()
    }
    pub async fn read(&self, space: &str, id: &str) -> Result<Option<ConfigView>, SafeError> {
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.content_format AS format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.workspace_id=? AND c.id=? AND c.deleted_at IS NULL").bind(space).bind(id).fetch_optional(&self.pool).await.map_err(db_error)?.as_ref().map(view).transpose()
    }
    pub async fn read_by_id(&self, id: &str) -> Result<Option<ConfigView>, SafeError> {
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.content_format AS format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.id=? AND c.deleted_at IS NULL").bind(id).fetch_optional(&self.pool).await.map_err(db_error)?.as_ref().map(view).transpose()
    }
    pub async fn read_by_space_and_name(&self, space: &str, name: &str) -> Result<Option<ConfigView>, SafeError> {
        sqlx::query("SELECT c.dataset_id,c.workspace_id,c.id AS config_id,c.name,c.content_format AS format,r.body,r.id AS revision_id,r.parent_revision_id,r.body_hash,c.created_at FROM configs c JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.workspace_id=? AND c.name=? AND c.deleted_at IS NULL").bind(space).bind(name).fetch_optional(&self.pool).await.map_err(db_error)?.as_ref().map(view).transpose()
    }
    pub async fn create(&self, request: SaveRequest) -> Result<ConfigView, SafeError> {
        self.save_checked(request, false).await
    }
    pub async fn claim_operation(
        &self,
        space: &str,
        id: &str,
        correlation: &str,
    ) -> Result<(), SafeError> {
        sqlx::query("INSERT INTO operation_claims(dataset_id,workspace_id,config_id,correlation_id) VALUES(?,?,?,?)").bind(&self.dataset_id).bind(space).bind(id).bind(correlation).execute(&self.pool).await.map_err(|error|{
            if error.as_database_error().is_some_and(|db|db.is_unique_violation()){SafeError::new("OPERATION_REUSED")}
            else {let error=db_error(error);if error.code=="DB_BUSY"{error}else{SafeError::new("OUTCOME_UNKNOWN")}}
        })?;
        fault_point("after_claim")
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?;
        Ok(())
    }
    pub async fn save_checked(
        &self,
        request: SaveRequest,
        update: bool,
    ) -> Result<ConfigView, SafeError> {
        self.save_transaction(request, update, None).await
    }
    pub(crate) async fn save_with_secrets(
        &self,
        request: SaveRequest,
        prepared: crate::secrets::PreparedSecrets,
    ) -> Result<ConfigView, SafeError> {
        let update = request.expected_revision.is_some();
        self.save_transaction(request, update, Some(prepared)).await
    }
    async fn save_transaction(
        &self,
        request: SaveRequest,
        update: bool,
        prepared: Option<crate::secrets::PreparedSecrets>,
    ) -> Result<ConfigView, SafeError> {
        let revision = new_id()?;
        let hash = content_hash(&request.body);
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let mut validity = if let Some(prepared) = &prepared {
            Some(prepared.validity.lock().await)
        } else {
            None
        };
        let result=async {
        if prepared.is_none(){
            let proposed=if request.format=="json"{crate::secrets::references(&request.body)?}else{std::collections::HashMap::new()};
            let old=sqlx::query("SELECT c.content_format,r.body FROM config_revisions r JOIN configs c ON c.current_revision_id=r.id WHERE c.id=? AND c.workspace_id=? AND c.dataset_id=? AND c.deleted_at IS NULL").bind(&request.config_id).bind(&request.workspace_id).bind(&self.dataset_id).fetch_optional(&mut *tx).await.map_err(db_error)?;
            let previous=match old {Some(row) if row.try_get::<String,_>("content_format").map_err(db_error)?=="json"=>crate::secrets::references(&row.try_get::<String,_>("body").map_err(db_error)?)?,_=>std::collections::HashMap::new()};
            if proposed!=previous{return Err(SafeError::new("SECRET_BOUNDARY"));}
        }
        if let (Some(prepared),Some(validity))=(&prepared,&mut validity){
            if validity.status!=crate::secrets::RequestStatus::Preparing||validity.created.elapsed()>=Duration::from_secs(300)||validity.epoch!=prepared.epoch.load(std::sync::atomic::Ordering::SeqCst){return Err(SafeError::new("SECRET_STALE"));}
            let winner:Option<String>=sqlx::query_scalar("SELECT id FROM keysets WHERE workspace_id=?").bind(&request.workspace_id).fetch_optional(&mut *tx).await.map_err(db_error)?;
            if winner.as_ref().is_some_and(|id|id!=&prepared.keyset){return Err(SafeError::new("KEYSET_RACE"));}
            if validity.created.elapsed()>=Duration::from_secs(300)||validity.epoch!=prepared.epoch.load(std::sync::atomic::Ordering::SeqCst){return Err(SafeError::new("SECRET_STALE"));}
            validity.status=crate::secrets::RequestStatus::Committing;
            if let Some(wrap)=&prepared.wrap {
                if winner.is_some(){return Err(SafeError::new("KEYSET_RACE"));}
                sqlx::query("INSERT INTO keysets(id,dataset_id,workspace_id,root_version,wrap_domain,reservation_id,nonce,wrapped_dek) VALUES(?,?,?,1,?,?,?,?)").bind(&prepared.keyset).bind(&self.dataset_id).bind(&request.workspace_id).bind(&wrap.domain.key).bind(&wrap.reservation_id).bind(wrap.nonce.as_slice()).bind(&wrap.ciphertext).execute(&mut *tx).await.map_err(db_error)?;
                fault_point("after_keyset").await?;
            }else if winner.is_none(){return Err(SafeError::new("AUTH_FAILED"));}
        }
        fault_point("before_write").await?;
        let reused:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE dataset_id=? AND config_id=? AND correlation_id=?").bind(&self.dataset_id).bind(&request.config_id).bind(&request.correlation_id).fetch_one(&mut *tx).await.map_err(db_error)?;
        if reused!=0{return Err(SafeError::new("OPERATION_REUSED"));}
        let parent=if update {
            let current:Option<String>=sqlx::query_scalar("SELECT current_revision_id FROM configs WHERE id=? AND workspace_id=? AND dataset_id=? AND deleted_at IS NULL").bind(&request.config_id).bind(&request.workspace_id).bind(&self.dataset_id).fetch_optional(&mut *tx).await.map_err(db_error)?;
            if current.is_none()||current!=request.expected_revision{return Err(SafeError::conflict(request.expected_revision.clone(),current));}
            let changed=sqlx::query("UPDATE configs SET name=?,content_format=?,current_revision_id=? WHERE id=? AND workspace_id=? AND current_revision_id=?").bind(&request.name).bind(&request.format).bind(&revision).bind(&request.config_id).bind(&request.workspace_id).bind(&current).execute(&mut *tx).await.map_err(db_error)?;
            if changed.rows_affected()!=1{return Err(SafeError::new("REVISION_CONFLICT"));}current
        }else{
            sqlx::query("INSERT INTO configs(id,dataset_id,workspace_id,name,format,content_format,current_revision_id) VALUES(?,?,?,?,'json',?,?)").bind(&request.config_id).bind(&self.dataset_id).bind(&request.workspace_id).bind(&request.name).bind(&request.format).bind(&revision).execute(&mut *tx).await.map_err(db_error)?;None
        };
        fault_point("after_config").await?;
        if let Some(prepared)=&prepared {
            for field in &prepared.fields {
                let reference=&field.reference;let envelope=&field.envelope;
                if reference.config_id!=request.config_id||reference.keyset_id!=prepared.keyset||envelope.domain.purpose!=crate::crypto::FIELD{return Err(SafeError::new("AUTH_FAILED"));}
                sqlx::query("INSERT INTO secret_ciphertexts(id,dataset_id,workspace_id,config_id,field_path,keyset_id,generation,field_domain,reservation_id,nonce,ciphertext) VALUES(?,?,?,?,?,?,1,?,?,?,?)").bind(&reference.id).bind(&self.dataset_id).bind(&request.workspace_id).bind(&request.config_id).bind(&reference.field_path).bind(&prepared.keyset).bind(&envelope.domain.key).bind(&envelope.reservation_id).bind(envelope.nonce.as_slice()).bind(&envelope.ciphertext).execute(&mut *tx).await.map_err(db_error)?;
                fault_point("after_ciphertext").await?;
                sqlx::query("INSERT INTO secret_bindings(config_id,field_path,secret_id,keyset_id,generation) VALUES(?,?,?,?,1)").bind(&request.config_id).bind(&reference.field_path).bind(&reference.id).bind(&prepared.keyset).execute(&mut *tx).await.map_err(db_error)?;
                fault_point("after_binding").await?;
            }
        }
        sqlx::query("INSERT INTO config_revisions(id,config_id,parent_revision_id,body,body_hash) VALUES(?,?,?,?,?)").bind(&revision).bind(&request.config_id).bind(&parent).bind(&request.body).bind(&hash).execute(&mut *tx).await.map_err(db_error)?;
        fault_point("after_revision").await?;
        sqlx::query("INSERT INTO audit_events(id,dataset_id,config_id,correlation_id,revision_id,parent_revision_id,body_hash,actor,action,result,source) VALUES(?,?,?,?,?,?,?,'desktop',?,'committed','application')").bind(new_id()?).bind(&self.dataset_id).bind(&request.config_id).bind(&request.correlation_id).bind(&revision).bind(&parent).bind(&hash).bind(if update{"update"}else{"create"}).execute(&mut *tx).await.map_err(db_error)?;
        fault_point("after_audit").await?;
        let created_at=sqlx::query_scalar("SELECT created_at FROM configs WHERE id=?").bind(&request.config_id).fetch_one(&mut *tx).await.map_err(db_error)?;
        // Construct response before commit; no fallible read after a known committed write.
        fault_point("before_commit").await?;
        if let (Some(prepared),Some(validity))=(&prepared,&validity){
            if validity.status!=crate::secrets::RequestStatus::Committing||validity.created.elapsed()>=Duration::from_secs(300)||validity.epoch!=prepared.epoch.load(std::sync::atomic::Ordering::SeqCst){return Err(SafeError::new("SECRET_STALE"));}
        }
        Ok(ConfigView{dataset_id:self.dataset_id.clone(),workspace_id:request.workspace_id,config_id:request.config_id,name:request.name,format:request.format,body:request.body,revision_id:revision,parent_revision_id:parent,body_hash:hash,created_at:Some(created_at)})
        }.await;
        match result {
            Ok(view) => {
                tx.commit()
                    .await
                    .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?;
                fault_point("after_commit")
                    .await
                    .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?;
                Ok(view)
            }
            Err(error) => {
                tx.rollback()
                    .await
                    .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?;
                Err(error)
            }
        }
    }
    /// One transaction for a whole archive: newly named spaces are created and every
    /// item is committed as an ordinary immutable revision. Any failure rolls back
    /// the entire batch, so an interrupted import is never partially visible.
    pub(crate) async fn import_batch(
        &self,
        workspaces: Vec<(String, String)>,
        items: Vec<(SaveRequest, bool)>,
    ) -> Result<(), SafeError> {
        self.import_batch_checked(workspaces, items, None).await
    }
    pub(crate) async fn import_batch_checked(
        &self,
        workspaces: Vec<(String, String)>,
        items: Vec<(SaveRequest, bool)>,
        snapshot_guard: Option<(String, String, Vec<DeleteConfigRequest>)>,
    ) -> Result<(), SafeError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(db_error)?;
        let result = async {
            if let Some((expected, _, deletions)) = &snapshot_guard {
                let current = config_snapshot_on(&mut tx).await?;
                if ai_config_sync::digest(&current).map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))? != *expected {
                    return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
                }
                for request in deletions {
                    let deleted = sqlx::query("UPDATE configs SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),deleted_name=name,name=char(31)||id WHERE id=? AND workspace_id=? AND current_revision_id=? AND deleted_at IS NULL")
                        .bind(&request.config_id).bind(&request.workspace_id).bind(&request.expected_revision)
                        .execute(&mut *tx).await.map_err(db_error)?;
                    if deleted.rows_affected() != 1 { return Err(SafeError::new("SYNC_LOCAL_CHANGED")); }
                }
            }
            for (id, name) in &workspaces {
                sqlx::query("INSERT INTO workspaces(id,name) VALUES(?,?)")
                    .bind(id)
                    .bind(name)
                    .execute(&mut *tx)
                    .await
                    .map_err(workspace_db_error)?;
            }
            for (request, update) in &items {
                if !valid_id(&request.workspace_id)
                    || !valid_id(&request.config_id)
                    || !valid_id(&request.correlation_id)
                {
                    return Err(SafeError::new("VALIDATION_FAILED"));
                }
                sqlx::query("INSERT INTO operation_claims(dataset_id,workspace_id,config_id,correlation_id) VALUES(?,?,?,?)")
                    .bind(&self.dataset_id)
                    .bind(&request.workspace_id)
                    .bind(&request.config_id)
                    .bind(&request.correlation_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| {
                        if error
                            .as_database_error()
                            .is_some_and(|db| db.is_unique_violation())
                        {
                            SafeError::new("OPERATION_REUSED")
                        } else {
                            db_error(error)
                        }
                    })?;
                if *update {
                    let current = sqlx::query("SELECT c.content_format,c.current_revision_id,r.body FROM config_revisions r JOIN configs c ON c.current_revision_id=r.id WHERE c.id=? AND c.workspace_id=? AND c.dataset_id=? AND c.deleted_at IS NULL")
                        .bind(&request.config_id)
                        .bind(&request.workspace_id)
                        .bind(&self.dataset_id)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(db_error)?;
                    let Some(row) = current else {
                        return Err(SafeError::conflict(request.expected_revision.clone(), None));
                    };
                    let revision: String = row.try_get("current_revision_id").map_err(db_error)?;
                    if request.expected_revision.as_deref() != Some(revision.as_str()) {
                        return Err(SafeError::conflict(
                            request.expected_revision.clone(),
                            Some(revision),
                        ));
                    }
                    let format: String = row.try_get("content_format").map_err(db_error)?;
                    let body: String = row.try_get("body").map_err(db_error)?;
                    if format == "json" && !crate::secrets::references(&body)?.is_empty() {
                        return Err(SafeError::new("SECRET_BOUNDARY"));
                    }
                } else {
                    let existing: i64 = sqlx::query_scalar("SELECT count(*) FROM workspaces WHERE id=?")
                        .bind(&request.workspace_id)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db_error)?;
                    if existing != 1 {
                        return Err(SafeError::new("WORKSPACE_NOT_FOUND"));
                    }
                }
                let revision = new_id()?;
                let hash = content_hash(&request.body);
                let parent = if *update {
                    let changed = sqlx::query("UPDATE configs SET name=?,content_format=?,current_revision_id=? WHERE id=? AND workspace_id=? AND current_revision_id=?")
                        .bind(&request.name)
                        .bind(&request.format)
                        .bind(&revision)
                        .bind(&request.config_id)
                        .bind(&request.workspace_id)
                        .bind(request.expected_revision.as_deref())
                        .execute(&mut *tx)
                        .await
                        .map_err(db_error)?;
                    if changed.rows_affected() != 1 {
                        return Err(SafeError::new("REVISION_CONFLICT"));
                    }
                    request.expected_revision.clone()
                } else {
                    sqlx::query("INSERT INTO configs(id,dataset_id,workspace_id,name,format,content_format,current_revision_id) VALUES(?,?,?,?,'json',?,?)")
                        .bind(&request.config_id)
                        .bind(&self.dataset_id)
                        .bind(&request.workspace_id)
                        .bind(&request.name)
                        .bind(&request.format)
                        .bind(&revision)
                        .execute(&mut *tx)
                        .await
                        .map_err(db_error)?;
                    None
                };
                sqlx::query("INSERT INTO config_revisions(id,config_id,parent_revision_id,body,body_hash) VALUES(?,?,?,?,?)")
                    .bind(&revision)
                    .bind(&request.config_id)
                    .bind(&parent)
                    .bind(&request.body)
                    .bind(&hash)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_error)?;
                sqlx::query("INSERT INTO audit_events(id,dataset_id,config_id,correlation_id,revision_id,parent_revision_id,body_hash,actor,action,result,source) VALUES(?,?,?,?,?,?,?,'desktop',?,'committed','application')")
                    .bind(new_id()?)
                    .bind(&self.dataset_id)
                    .bind(&request.config_id)
                    .bind(&request.correlation_id)
                    .bind(&revision)
                    .bind(&parent)
                    .bind(&hash)
                    .bind(if *update { "update" } else { "create" })
                    .execute(&mut *tx)
                    .await
                    .map_err(db_error)?;
            }
            if let Some((_, desired, _)) = &snapshot_guard {
                let applied = config_snapshot_on(&mut tx).await?;
                if ai_config_sync::digest(&applied).map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))? != *desired {
                    return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
                }
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => {
                tx.commit().await.map_err(db_error)?;
                Ok(())
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
    pub async fn utc_timestamp(&self) -> Result<String, SafeError> {
        sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')")
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)
    }
    pub(crate) async fn config_snapshot(&self) -> Result<serde_json::Value, SafeError> {
        let mut connection = self.pool.acquire().await.map_err(db_error)?;
        config_snapshot_on(&mut connection).await
    }
    pub async fn find_save_receipt(
        &self,
        space: &str,
        id: &str,
        correlation: &str,
    ) -> Result<Option<SaveOutcomeView>, SafeError> {
        let row=sqlx::query("SELECT a.revision_id,a.parent_revision_id,a.body_hash FROM audit_events a JOIN configs c ON c.id=a.config_id AND c.dataset_id=a.dataset_id WHERE a.dataset_id=? AND c.workspace_id=? AND a.config_id=? AND a.correlation_id=? AND a.result='committed'").bind(&self.dataset_id).bind(space).bind(id).bind(correlation).fetch_optional(&self.pool).await.map_err(db_error)?;
        row.map(|row| {
            Ok(SaveOutcomeView {
                status: "committed".into(),
                correlation_id: correlation.into(),
                revision_id: Some(row.try_get("revision_id").map_err(db_error)?),
                parent_revision_id: row.try_get("parent_revision_id").map_err(db_error)?,
                body_hash: Some(row.try_get("body_hash").map_err(db_error)?),
            })
        })
        .transpose()
    }
    pub async fn verify_initial_receipt(
        &self,
        value: &ConfigView,
        correlation: &str,
    ) -> Result<(), SafeError> {
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE dataset_id=? AND config_id=? AND correlation_id=? AND revision_id=? AND parent_revision_id IS NULL AND body_hash=? AND result='committed'").bind(&value.dataset_id).bind(&value.config_id).bind(correlation).bind(&value.revision_id).bind(&value.body_hash).fetch_one(&self.pool).await.map_err(db_error)?;
        if count != 1 {
            return Err(SafeError::new("STORAGE_CORRUPT"));
        }
        Ok(())
    }
    pub async fn connection_evidence(&self) -> Result<ConnectionEvidence, SafeError> {
        let mut connection = self.pool.acquire().await.map_err(db_error)?;
        inspect(&mut connection).await.map_err(db_error)
    }
    pub(crate) async fn desktop_settings(&self) -> Result<StoredDesktopSettings, SafeError> {
        let row=sqlx::query("SELECT close_to_tray,autostart_enabled,theme FROM desktop_settings WHERE singleton=1").fetch_one(&self.pool).await.map_err(db_error)?;
        Ok(StoredDesktopSettings {
            close_to_tray: row.try_get::<i64, _>("close_to_tray").map_err(db_error)? != 0,
            autostart_enabled: row
                .try_get::<i64, _>("autostart_enabled")
                .map_err(db_error)?
                != 0,
            theme: desktop_theme(row.try_get("theme").map_err(db_error)?)?,
        })
    }
    pub(crate) async fn preference_export(&self) -> Result<serde_json::Value, SafeError> {
        let stored = self.desktop_settings().await?;
        Ok(serde_json::json!({
            "theme": stored.theme,
            "close_to_tray": stored.close_to_tray,
        }))
    }
    pub(crate) async fn apply_preference_export(
        &self,
        value: &serde_json::Value,
        expected_sha256: &str,
    ) -> Result<(), SafeError> {
        let (theme, close_to_tray) = portable_preferences(value)?;
        let mut transaction = self.pool.begin().await.map_err(db_error)?;
        // Compare and commit in the same write transaction as ordinary saves, so a
        // concurrent settings change can never be silently overwritten.
        let row = sqlx::query("SELECT close_to_tray,theme FROM desktop_settings WHERE singleton=1")
            .fetch_one(&mut *transaction)
            .await
            .map_err(db_error)?;
        let current = serde_json::json!({
            "theme": desktop_theme(row.try_get("theme").map_err(db_error)?)?,
            "close_to_tray": row.try_get::<i64, _>("close_to_tray").map_err(db_error)? != 0,
        });
        if ai_config_sync::digest(&current).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?
            != expected_sha256
        {
            return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
        }
        sqlx::query("UPDATE desktop_settings SET theme=?,close_to_tray=?,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE singleton=1")
            .bind(theme).bind(close_to_tray as i64)
            .execute(&mut *transaction).await.map_err(db_error)?;
        transaction.commit().await.map_err(db_error)?;
        Ok(())
    }
    pub async fn update_desktop_settings(
        &self,
        close_to_tray: bool,
        autostart_enabled: bool,
        theme: &str,
    ) -> Result<(), SafeError> {
        sqlx::query("UPDATE desktop_settings SET close_to_tray=?,autostart_enabled=?,theme=?,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE singleton=1").bind(close_to_tray as i64).bind(autostart_enabled as i64).bind(theme).execute(&self.pool).await.map_err(db_error)?;
        Ok(())
    }
    pub async fn close(&self) {
        self.pool.close().await;
    }
}
async fn config_snapshot_on(connection: &mut sqlx::SqliteConnection) -> Result<serde_json::Value, SafeError> {
    let rows = sqlx::query("SELECT w.name AS space,c.name,c.content_format AS format,r.body FROM configs c JOIN workspaces w ON w.id=c.workspace_id JOIN config_revisions r ON r.id=c.current_revision_id WHERE c.deleted_at IS NULL ORDER BY w.name COLLATE BINARY,c.name COLLATE BINARY")
        .fetch_all(connection).await.map_err(db_error)?;
    let mut configs = Vec::with_capacity(rows.len());
    for row in rows {
        let format: String = row.try_get("format").map_err(db_error)?;
        let body: String = row.try_get("body").map_err(db_error)?;
        // Secret-bearing configurations have no portable identity or ciphertext in this snapshot.
        if format == "json" && !crate::secrets::references(&body)?.is_empty() { continue; }
        configs.push(crate::config_sync::SyncConfig {
            space: row.try_get("space").map_err(db_error)?, name: row.try_get("name").map_err(db_error)?, format, body,
        });
    }
    crate::config_sync::Snapshot { version: 1, configs }.value()
}
fn view(row: &SqliteRow) -> Result<ConfigView, SafeError> {
    Ok(ConfigView {
        dataset_id: row.try_get("dataset_id").map_err(db_error)?,
        workspace_id: row.try_get("workspace_id").map_err(db_error)?,
        config_id: row.try_get("config_id").map_err(db_error)?,
        name: row.try_get("name").map_err(db_error)?,
        format: row.try_get("format").map_err(db_error)?,
        body: row.try_get("body").map_err(db_error)?,
        revision_id: row.try_get("revision_id").map_err(db_error)?,
        parent_revision_id: row.try_get("parent_revision_id").map_err(db_error)?,
        body_hash: row.try_get("body_hash").map_err(db_error)?,
        created_at: row.try_get("created_at").map_err(db_error)?,
    })
}
fn workspace_view(row: &SqliteRow) -> Result<Workspace, SafeError> {
    Ok(Workspace {
        id: row.try_get("id").map_err(db_error)?,
        name: row.try_get("name").map_err(db_error)?,
        created_at: row.try_get("created_at").map_err(db_error)?,
    })
}

#[cfg(test)]
mod format_tests {
    use super::*;
    use crate::application::ConfigService;

    #[tokio::test]
    async fn yaml_format_is_persisted_through_the_additive_schema() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-yaml-{}", new_id().unwrap()));
        let path = directory.join("store.sqlite");
        let service = ConfigService::open(&path).await.unwrap();
        let workspace = service.list_workspaces().await.unwrap().remove(0);
        let request = SaveRequest {
            workspace_id: workspace.id.clone(),
            config_id: new_id().unwrap(),
            name: "yaml".into(),
            format: "yaml".into(),
            body: "service:\n  port: 8080\n".into(),
            expected_revision: None,
            correlation_id: new_id().unwrap(),
        };
        let saved = service.create_config(request).await.unwrap();
        assert_eq!(saved.format, "yaml");
        let reopened = service
            .read_config(&workspace.id, &saved.config_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reopened.format, "yaml");
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::application::ConfigService;

    #[tokio::test]
    async fn sync_rolls_back_when_an_empty_workspace_was_renamed_after_planning() {
        let directory = std::env::temp_dir().join(format!("config-center-sync-space-{}", new_id().unwrap()));
        let service = ConfigService::open(&directory.join("store.sqlite")).await.unwrap();
        let space = service.create_workspace(CreateWorkspaceRequest { name: "s".into() }).await.unwrap();
        let expected = ai_config_sync::digest(&service.config_snapshot().await.unwrap()).unwrap();
        let desired = serde_json::json!({"version":1,"configs":[{"space":"s","name":"a","format":"json","body":"{}"}]});
        let request = SaveRequest { workspace_id: space.id.clone(), config_id: new_id().unwrap(), name: "a".into(),
            format: "json".into(), body: "{}".into(), expected_revision: None, correlation_id: new_id().unwrap() };
        service.rename_workspace(RenameWorkspaceRequest { workspace_id: space.id.clone(), name: "t".into() }).await.unwrap();
        let error = service.repository.import_batch_checked(Vec::new(), vec![(request, false)],
            Some((expected, ai_config_sync::digest(&desired).unwrap(), Vec::new()))).await.unwrap_err();
        assert_eq!(error.code, "SYNC_LOCAL_CHANGED");
        assert!(service.list_configs(&space.id).await.unwrap().is_empty());
        assert_eq!(service.get_workspace(&space.id).await.unwrap().unwrap().name, "t");
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    fn request(space: &str, name: &str, revision: Option<&str>) -> SaveRequest {
        SaveRequest {
            workspace_id: space.into(),
            config_id: new_id().unwrap(),
            name: name.into(),
            format: "json".into(),
            body: "{\"app\":{}}".into(),
            expected_revision: revision.map(str::to_owned),
            correlation_id: new_id().unwrap(),
        }
    }

    #[tokio::test]
    async fn import_batch_rolls_back_every_item_on_any_failure() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-import-{}", new_id().unwrap()));
        let service = ConfigService::open(&directory.join("store.sqlite"))
            .await
            .unwrap();
        let space = service.list_workspaces().await.unwrap().remove(0);
        service
            .create_config(request(&space.id, "taken", None))
            .await
            .unwrap();
        let error = service
            .repository
            .import_batch(
                Vec::new(),
                vec![
                    (request(&space.id, "fresh", None), false),
                    (request(&space.id, "taken", None), false),
                ],
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "NAME_CONFLICT");
        assert!(
            service
                .read_config_by_space_and_name(&space.id, "fresh")
                .await
                .unwrap()
                .is_none()
        );
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn import_batch_rejects_stale_revisions_and_keeps_the_newer_body() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-import-stale-{}", new_id().unwrap()));
        let service = ConfigService::open(&directory.join("store.sqlite"))
            .await
            .unwrap();
        let space = service.list_workspaces().await.unwrap().remove(0);
        let created = service
            .create_config(request(&space.id, "live", None))
            .await
            .unwrap();
        let stale = created.revision_id.clone();
        let current = service
            .update_config(SaveRequest {
                config_id: created.config_id.clone(),
                expected_revision: Some(stale.clone()),
                body: "{\"app\":{\"newer\":true}}".into(),
                ..request(&space.id, "live", Some(&stale))
            })
            .await
            .unwrap();
        let error = service
            .repository
            .import_batch(
                Vec::new(),
                vec![(request(&space.id, "live", Some(&stale)), true)],
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, "REVISION_CONFLICT");
        let stored = service
            .read_config_by_space_and_name(&space.id, "live")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.body, "{\"app\":{\"newer\":true}}");
        assert_eq!(stored.revision_id, current.revision_id);
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn import_blocks_replacing_a_config_with_secret_references() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-import-secret-{}", new_id().unwrap()));
        let service = ConfigService::open(&directory.join("store.sqlite"))
            .await
            .unwrap();
        let space = service.list_workspaces().await.unwrap().remove(0);
        let created = service
            .create_config(request(&space.id, "locked", None))
            .await
            .unwrap();
        // Revisions are immutable; simulate the stored shape of a secret-bound config
        // by appending a new revision row exactly like the secret pipeline does.
        let body = format!(
            "{{\"credential\":{{\"$configcenter.secretRef\":{{\"version\":1,\"id\":\"{}\",\"configId\":\"{}\",\"fieldPath\":\"/credential\",\"keysetId\":\"{}\",\"generation\":1}}}}}}",
            new_id().unwrap(),
            created.config_id,
            new_id().unwrap()
        );
        let revision = new_id().unwrap();
        sqlx::query("INSERT INTO config_revisions(id,config_id,parent_revision_id,body,body_hash) VALUES(?,?,?,?,?)")
            .bind(&revision)
            .bind(&created.config_id)
            .bind(&created.revision_id)
            .bind(&body)
            .bind(content_hash(&body))
            .execute(&service.repository.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE configs SET current_revision_id=? WHERE id=?")
            .bind(&revision)
            .bind(&created.config_id)
            .execute(&service.repository.pool)
            .await
            .unwrap();
        let exported = service.export_archive().await.unwrap();
        assert_eq!(exported.redacted, 1);
        let text = String::from_utf8_lossy(&exported.bytes);
        assert!(!text.contains("secretRef") && !text.contains(&revision));
        let document = crate::archive::parse(&exported.bytes).unwrap();
        assert!(document.spaces[0].configs[0].body.contains("redacted"));

        let preview = service.preview_import(&exported.bytes).await.unwrap();
        assert_eq!(preview.counts.blocked, 1);
        assert_eq!(preview.counts.replaced, 0);
        assert_eq!(
            preview.spaces[0].configs[0].reason.as_deref(),
            Some("现有配置包含秘密引用，导入不会覆盖；请先移除引用后重试。")
        );
        let result = service.commit_import(&exported.bytes).await.unwrap();
        assert_eq!(result.blocked, 1);
        assert_eq!(result.replaced, 0);
        let stored = service
            .read_config_by_space_and_name(&space.id, "locked")
            .await
            .unwrap()
            .unwrap();
        assert!(stored.body.contains("secretRef"));
        let snapshot = service.config_snapshot().await.unwrap();
        assert_eq!(snapshot["configs"].as_array().unwrap().len(), 0);
        service.apply_config_snapshot(snapshot.clone(), &ai_config_sync::digest(&snapshot).unwrap()).await.unwrap();
        assert!(service.read_config_by_space_and_name(&space.id, "locked").await.unwrap().unwrap().body.contains("secretRef"));
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod desktop_tests {
    use super::*;
    use crate::application::ConfigService;

    #[tokio::test]
    async fn desktop_defaults_are_enabled_and_preferences_persist() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-desktop-{}", new_id().unwrap()));
        let path = directory.join("store.sqlite");
        let service = ConfigService::open(&path).await.unwrap();
        let defaults = service.desktop_settings().await.unwrap();
        assert!(defaults.close_to_tray);
        assert!(defaults.autostart_enabled);
        service.update_desktop_settings(false, false, "dark").await.unwrap();
        let stored = service.desktop_settings().await.unwrap();
        assert!(!stored.close_to_tray);
        assert!(!stored.autostart_enabled);
        assert_eq!(stored.theme, "dark");
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn portable_preferences_reject_stale_digests_and_preserve_local_settings() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-preferences-{}", new_id().unwrap()));
        let path = directory.join("store.sqlite");
        let service = ConfigService::open(&path).await.unwrap();
        let export = service.preference_export().await.unwrap();
        let digest = ai_config_sync::digest(&export).unwrap();
        let apply = |theme: &str, close_to_tray: bool| {
            serde_json::json!({"theme": theme, "close_to_tray": close_to_tray})
        };
        assert_eq!(
            service
                .apply_preferences(apply("dark", false), &"0".repeat(64))
                .await
                .unwrap_err()
                .code,
            "SYNC_LOCAL_CHANGED"
        );
        assert_eq!(service.desktop_settings().await.unwrap().theme, "system");
        service
            .apply_preferences(apply("dark", false), &digest)
            .await
            .unwrap();
        let stored = service.desktop_settings().await.unwrap();
        assert!(!stored.close_to_tray);
        assert!(stored.autostart_enabled);
        assert_eq!(stored.theme, "dark");
        assert_eq!(
            service
                .apply_preferences(apply("blue", true), &ai_config_sync::digest(&service.preference_export().await.unwrap()).unwrap())
                .await
                .unwrap_err()
                .code,
            "SYNC_SETTINGS"
        );
        assert_eq!(service.desktop_settings().await.unwrap().theme, "dark");
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}
