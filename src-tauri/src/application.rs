pub use crate::sqlite::ConnectionEvidence;
use crate::{domain::*, sqlite::SqliteRepository};
use std::{
    collections::VecDeque,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, mpsc, oneshot};

type OperationKey = (String, String, String);
struct Operation {
    key: OperationKey,
    status: &'static str,
}
enum WriteCommand {
    Secret(
        SaveRequest,
        crate::secrets::PreparedSecrets,
        Instant,
        oneshot::Sender<Result<ConfigView, SafeError>>,
    ),
    Reserve(
        crate::crypto::NonceDomain,
        Instant,
        oneshot::Sender<Result<crate::crypto::ReservedNonce, SafeError>>,
    ),
    Claim(
        OperationKey,
        Instant,
        oneshot::Sender<Result<(), SafeError>>,
    ),
    Save(
        SaveRequest,
        bool,
        Instant,
        oneshot::Sender<Result<ConfigView, SafeError>>,
    ),
    CreateWorkspace(
        String,
        String,
        Instant,
        oneshot::Sender<Result<Workspace, SafeError>>,
    ),
    RenameWorkspace(
        String,
        String,
        Instant,
        oneshot::Sender<Result<Workspace, SafeError>>,
    ),
    DeleteWorkspace(String, Instant, oneshot::Sender<Result<(), SafeError>>),
    DeleteConfig(DeleteConfigRequest, Instant, oneshot::Sender<Result<(), SafeError>>),
    DesktopSettings(
        bool,
        bool,
        String,
        Instant,
        oneshot::Sender<Result<(), SafeError>>,
    ),
    Preferences(
        serde_json::Value,
        String,
        Instant,
        oneshot::Sender<Result<(), SafeError>>,
    ),
    Import(
        Vec<(String, String)>,
        Vec<(SaveRequest, bool)>,
        Instant,
        oneshot::Sender<Result<(), SafeError>>,
    ),
    SyncImport(
        Vec<(String, String)>,
        Vec<(SaveRequest, bool)>,
        String,
        String,
        Vec<DeleteConfigRequest>,
        Instant,
        oneshot::Sender<Result<(), SafeError>>,
    ),
    Shutdown(oneshot::Sender<()>),
}
#[derive(Clone)]
pub struct ConfigService {
    pub(crate) repository: Arc<SqliteRepository>,
    sender: Arc<Mutex<Option<mpsc::Sender<WriteCommand>>>>,
    operations: Arc<Mutex<VecDeque<Operation>>>,
}
impl ConfigService {
    pub async fn open(path: &Path) -> Result<Self, SafeError> {
        Self::open_with_nonce_source(path, Arc::new(crate::crypto::SystemNonceSource)).await
    }
    // Rust port injection for deterministic tests; no IPC/config/environment path selects it.
    pub async fn open_with_nonce_source(
        path: &Path,
        nonce_source: Arc<dyn crate::crypto::NonceSource>,
    ) -> Result<Self, SafeError> {
        let repository =
            Arc::new(SqliteRepository::open_with_nonce_source(path, nonce_source).await?);
        let (sender, mut receiver) = mpsc::channel(64);
        let writer = repository.clone();
        tokio::spawn(async move {
            while let Some(command) = receiver.recv().await {
                match command {
                    WriteCommand::Secret(request, prepared, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.save_with_secrets(request, prepared).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Reserve(domain, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.reserve_nonce(domain).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Claim(key, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.claim_operation(&key.0, &key.1, &key.2).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Save(request, update, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.save_checked(request, update).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::CreateWorkspace(id, name, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.create_workspace(&id, &name).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::RenameWorkspace(id, name, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.rename_workspace(&id, &name).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::DeleteWorkspace(id, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.delete_workspace(&id).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::DeleteConfig(request, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.delete_config(&request).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::DesktopSettings(
                        close_to_tray,
                        autostart_enabled,
                        theme,
                        deadline,
                        response,
                    ) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer
                                .update_desktop_settings(close_to_tray, autostart_enabled, &theme)
                                .await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Preferences(value, expected, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.apply_preference_export(&value, &expected).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Import(workspaces, items, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.import_batch(workspaces, items).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::SyncImport(workspaces, items, expected, desired, deletions, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.import_batch_checked(workspaces, items, Some((expected, desired, deletions))).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::Shutdown(response) => {
                        writer.close().await;
                        let _ = response.send(());
                        return;
                    }
                }
            }
            writer.close().await;
        });
        Ok(Self {
            repository,
            sender: Arc::new(Mutex::new(Some(sender))),
            operations: Arc::new(Mutex::new(VecDeque::new())),
        })
    }
    async fn submit(&self, request: SaveRequest, update: bool) -> Result<ConfigView, SafeError> {
        if !valid_id(&request.workspace_id)
            || !valid_id(&request.config_id)
            || !valid_id(&request.correlation_id)
        {
            return Err(SafeError::new("VALIDATION_FAILED"));
        }
        let key = (
            request.workspace_id.clone(),
            request.config_id.clone(),
            request.correlation_id.clone(),
        );
        {
            let mut registry = self.operations.lock().await;
            if registry.iter().any(|op| op.key == key) {
                return Err(SafeError::new("OPERATION_REUSED"));
            }
            if registry.len() == 256 {
                let terminal = registry
                    .iter()
                    .position(|op| op.status != "pending")
                    .ok_or_else(|| SafeError::new("DB_BUSY"))?;
                registry.remove(terminal);
            }
            registry.push_back(Operation {
                key: key.clone(),
                status: "pending",
            });
        }
        // Once registered, an owned task completes validation/admission/result tracking
        // even if the IPC caller drops its future. No detached transaction is retried.
        let service = self.clone();
        let (response, result) = oneshot::channel();
        tokio::spawn(async move {
            let result = service.run_submission(request, update).await;
            let status = match &result {
                Ok(_) => "committed",
                Err(e) if matches!(e.code.as_str(), "OUTCOME_UNKNOWN" | "OPERATION_REUSED") => {
                    "unknown"
                }
                Err(_) => "rejected",
            };
            if let Some(op) = service
                .operations
                .lock()
                .await
                .iter_mut()
                .find(|op| op.key == key)
            {
                op.status = status;
            }
            let _ = response.send(result);
        });
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    async fn run_submission(
        &self,
        mut request: SaveRequest,
        update: bool,
    ) -> Result<ConfigView, SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (claimed, claim_result) = oneshot::channel();
        {
            let admission = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.sender.lock(),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?;
            let sender = admission.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
            let key = (
                request.workspace_id.clone(),
                request.config_id.clone(),
                request.correlation_id.clone(),
            );
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                sender.send(WriteCommand::Claim(key, deadline, claimed)),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?
            .map_err(|_| SafeError::new("CLOSED"))?;
        }
        claim_result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))??;
        if update {
            validate_update(&mut request)?;
        } else {
            validate_create(&mut request)?;
        }
        let (response, result) = oneshot::channel();
        {
            let admission = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.sender.lock(),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?;
            let sender = admission.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                sender.send(WriteCommand::Save(request, update, deadline, response)),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?
            .map_err(|_| SafeError::new("CLOSED"))?;
        }
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn create_config(&self, request: SaveRequest) -> Result<ConfigView, SafeError> {
        self.submit(request, false).await
    }
    pub async fn create_workspace(
        &self,
        mut request: CreateWorkspaceRequest,
    ) -> Result<Workspace, SafeError> {
        validate_workspace_create(&mut request)?;
        let id = new_id()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), self.sender.lock())
                .await
                .map_err(|_| SafeError::new("DB_BUSY"))?;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::CreateWorkspace(
                id,
                request.name,
                deadline,
                response,
            )),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn rename_workspace(
        &self,
        mut request: RenameWorkspaceRequest,
    ) -> Result<Workspace, SafeError> {
        validate_workspace_rename(&mut request)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), self.sender.lock())
                .await
                .map_err(|_| SafeError::new("DB_BUSY"))?;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::RenameWorkspace(
                request.workspace_id,
                request.name,
                deadline,
                response,
            )),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn delete_workspace(&self, request: DeleteWorkspaceRequest) -> Result<(), SafeError> {
        validate_workspace_delete(&request)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), self.sender.lock())
                .await
                .map_err(|_| SafeError::new("DB_BUSY"))?;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::DeleteWorkspace(
                request.workspace_id,
                deadline,
                response,
            )),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn delete_config(&self, request: DeleteConfigRequest) -> Result<(), SafeError> {
        validate_delete(&request)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), self.sender.lock())
                .await
                .map_err(|_| SafeError::new("DB_BUSY"))?;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::DeleteConfig(request, deadline, response)),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn get_workspace(&self, id: &str) -> Result<Option<Workspace>, SafeError> {
        if !valid_id(id) {
            return Err(SafeError::new("VALIDATION_FAILED"));
        }
        self.repository.get_workspace(id).await
    }
    pub fn dataset_id(&self) -> &str {
        &self.repository.dataset_id
    }
    pub(crate) async fn claim_secret_operation(
        &self,
        request: &SaveRequest,
    ) -> Result<(), SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        {
            let guard = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.sender.lock(),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?;
            let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                sender.send(WriteCommand::Claim(
                    (
                        request.workspace_id.clone(),
                        request.config_id.clone(),
                        request.correlation_id.clone(),
                    ),
                    deadline,
                    response,
                )),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?
            .map_err(|_| SafeError::new("CLOSED"))?;
        }
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub(crate) async fn save_secrets(
        &self,
        request: SaveRequest,
        prepared: crate::secrets::PreparedSecrets,
    ) -> Result<ConfigView, SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        {
            let guard = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.sender.lock(),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?;
            let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                sender.send(WriteCommand::Secret(request, prepared, deadline, response)),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?
            .map_err(|_| SafeError::new("CLOSED"))?;
        }
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn reserve_nonce(
        &self,
        domain: crate::crypto::NonceDomain,
    ) -> Result<crate::crypto::ReservedNonce, SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        {
            let admission = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.sender.lock(),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?;
            let sender = admission.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                sender.send(WriteCommand::Reserve(domain, deadline, response)),
            )
            .await
            .map_err(|_| SafeError::new("DB_BUSY"))?
            .map_err(|_| SafeError::new("CLOSED"))?;
        }
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn update_config(&self, request: SaveRequest) -> Result<ConfigView, SafeError> {
        self.submit(request, true).await
    }
    pub async fn list_workspaces(&self) -> Result<Vec<Workspace>, SafeError> {
        self.repository.list_workspaces().await
    }
    pub async fn list_configs(&self, space: &str) -> Result<Vec<ConfigView>, SafeError> {
        self.repository.list_configs(space).await
    }
    pub async fn read_config(
        &self,
        space: &str,
        id: &str,
    ) -> Result<Option<ConfigView>, SafeError> {
        self.repository.read(space, id).await
    }
    pub async fn read_config_by_id(&self, id: &str) -> Result<Option<ConfigView>, SafeError> {
        if !valid_id(id) {
            return Err(SafeError::new("VALIDATION_FAILED"));
        }
        self.repository.read_by_id(id).await
    }
    pub async fn read_config_by_space_and_name(
        &self,
        space: &str,
        name: &str,
    ) -> Result<Option<ConfigView>, SafeError> {
        let workspace = if valid_id(space) {
            self.repository.get_workspace(space).await?
        } else {
            let space_name = validate_name(space)?;
            self.repository.get_workspace_by_name(&space_name).await?
        };
        let Some(workspace) = workspace else {
            return Ok(None);
        };
        let name = validate_name(name)?;
        self.repository
            .read_by_space_and_name(&workspace.id, &name)
            .await
    }
    pub async fn read_with_outcome(
        &self,
        space: &str,
        id: &str,
        correlation: Option<&str>,
    ) -> Result<ReadConfigResult, SafeError> {
        let outcome = if let Some(correlation) = correlation {
            if !valid_id(space) || !valid_id(id) || !valid_id(correlation) {
                return Err(SafeError::new("VALIDATION_FAILED"));
            }
            let receipt = self
                .repository
                .find_save_receipt(space, id, correlation)
                .await?;
            if receipt.is_some() {
                receipt
            } else {
                // Hold the status guard and requery after a terminal transition.
                // A previous absent receipt cannot establish that a save rolled back.
                let registry = self.operations.lock().await;
                let status = registry
                    .iter()
                    .find(|op| op.key.0 == space && op.key.1 == id && op.key.2 == correlation)
                    .map(|op| op.status)
                    .unwrap_or("unknown");
                if status == "pending" {
                    Some(SaveOutcomeView::status("pending", correlation))
                } else {
                    self.repository
                        .find_save_receipt(space, id, correlation)
                        .await?
                        .or_else(|| {
                            Some(SaveOutcomeView::status(
                                if status == "rejected" {
                                    "rejected"
                                } else {
                                    "unknown"
                                },
                                correlation,
                            ))
                        })
                }
            }
        } else {
            None
        };
        Ok(ReadConfigResult {
            config: self.repository.read(space, id).await?,
            outcome,
        })
    }
    pub async fn verify_initial_receipt(
        &self,
        view: &ConfigView,
        correlation: &str,
    ) -> Result<(), SafeError> {
        self.repository
            .verify_initial_receipt(view, correlation)
            .await
    }
    pub async fn connection_evidence(&self) -> Result<ConnectionEvidence, SafeError> {
        self.repository.connection_evidence().await
    }
    pub(crate) async fn desktop_settings(
        &self,
    ) -> Result<crate::sqlite::StoredDesktopSettings, SafeError> {
        self.repository.desktop_settings().await
    }
    pub(crate) async fn preference_export(&self) -> Result<serde_json::Value, SafeError> {
        self.repository.preference_export().await
    }
    pub async fn update_desktop_settings(
        &self,
        close_to_tray: bool,
        autostart_enabled: bool,
        theme: &str,
    ) -> Result<(), SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard = self.sender.lock().await;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::DesktopSettings(
                close_to_tray,
                autostart_enabled,
                theme.into(),
                deadline,
                response,
            )),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    /// Apply synchronized preferences through the same single-writer queue as
    /// ordinary desktop saves. The adapter callback runs while holding that slot,
    /// so a manager request never races a user save.
    pub async fn apply_preferences(
        &self,
        value: serde_json::Value,
        expected_sha256: &str,
    ) -> Result<(), SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard = self.sender.lock().await;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::Preferences(
                value,
                expected_sha256.into(),
                deadline,
                response,
            )),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn export_timestamp(&self) -> Result<String, SafeError> {
        self.repository.utc_timestamp().await
    }
    pub(crate) async fn config_snapshot(&self) -> Result<serde_json::Value, SafeError> {
        self.repository.config_snapshot().await
    }
    pub(crate) async fn apply_config_snapshot(&self, value: serde_json::Value, expected: &str) -> Result<(), SafeError> {
        use std::collections::{BTreeMap, BTreeSet};
        let incoming = crate::config_sync::Snapshot::parse(value)?;
        let desired = ai_config_sync::digest(&incoming.value()?).map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))?;
        let current_value = self.config_snapshot().await?;
        if ai_config_sync::digest(&current_value).map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))? != expected {
            return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
        }
        let current = crate::config_sync::Snapshot::parse(current_value)?;
        let current: BTreeMap<_, _> = current.configs.into_iter().map(|config| ((config.space.clone(), config.name.clone()), config)).collect();
        let mut workspaces: BTreeMap<_, _> = self.list_workspaces().await?.into_iter().map(|space| (space.name, space.id)).collect();
        let mut added_spaces = Vec::new();
        let mut items = Vec::new();
        let mut retained = BTreeSet::new();
        for config in incoming.configs {
            let key = (config.space.clone(), config.name.clone());
            retained.insert(key.clone());
            if current.get(&key) == Some(&config) { continue; }
            let workspace_id = match workspaces.get(&config.space) {
                Some(id) => id.clone(),
                None => {
                    let id = new_id()?;
                    added_spaces.push((id.clone(), config.space.clone()));
                    workspaces.insert(config.space.clone(), id.clone());
                    id
                }
            };
            let previous = self.repository.read_by_space_and_name(&workspace_id, &config.name).await?;
            if previous.as_ref().is_some_and(|view| view.format == "json" && crate::secrets::references(&view.body).map_or(true, |refs| !refs.is_empty())) {
                return Err(SafeError::new("SECRET_BOUNDARY"));
            }
            let update = previous.is_some();
            let mut request = SaveRequest {
                workspace_id, config_id: match &previous { Some(view) => view.config_id.clone(), None => new_id()? },
                name: config.name, format: config.format, body: config.body,
                expected_revision: previous.map(|view| view.revision_id), correlation_id: new_id()?,
            };
            if update { validate_update(&mut request)?; } else { validate_create(&mut request)?; }
            items.push((request, update));
        }
        let mut deletions = Vec::new();
        for (key, config) in current {
            if retained.contains(&key) { continue; }
            let workspace_id = workspaces.get(&config.space).ok_or_else(|| SafeError::new("SYNC_LOCAL_CHANGED"))?;
            let view = self.repository.read_by_space_and_name(workspace_id, &config.name).await?
                .ok_or_else(|| SafeError::new("SYNC_LOCAL_CHANGED"))?;
            deletions.push(DeleteConfigRequest { workspace_id: workspace_id.clone(), config_id: view.config_id, expected_revision: view.revision_id });
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard = self.sender.lock().await;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), sender.send(WriteCommand::SyncImport(
            added_spaces, items, expected.into(), desired, deletions, deadline, response,
        ))).await.map_err(|_| SafeError::new("DB_BUSY"))?.map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result.await.map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn export_archive(&self) -> Result<ExportedArchive, SafeError> {
        let exported_at = self.repository.utc_timestamp().await?;
        let workspaces = self.repository.list_workspaces().await?;
        let spaces_count = workspaces.len();
        let mut configs_count = 0_usize;
        let mut redacted_count = 0_usize;
        let mut spaces = Vec::with_capacity(spaces_count);
        for workspace in workspaces {
            let mut configs = Vec::new();
            for view in self.repository.list_configs(&workspace.id).await? {
                configs_count += 1;
                let (body, redacted) = export_body(&view)?;
                if redacted {
                    redacted_count += 1;
                }
                configs.push(crate::archive::ExportConfig {
                    name: view.name,
                    format: view.format,
                    body,
                    redacted,
                });
            }
            spaces.push(crate::archive::ExportSpace {
                name: workspace.name,
                configs,
            });
        }
        let bytes = crate::archive::encode(&crate::archive::Export { exported_at, spaces })?;
        Ok(ExportedArchive {
            bytes,
            spaces: spaces_count,
            configs: configs_count,
            redacted: redacted_count,
        })
    }
    /// Parses the archive and plans the import against current data. Planning is
    /// read-only: no database state changes before an explicit commit.
    pub async fn preview_import(&self, bytes: &[u8]) -> Result<ImportPlanView, SafeError> {
        let document = crate::archive::parse(bytes)?;
        Ok(self.plan_import(bytes, &document).await?.view)
    }
    /// Re-plans and writes the whole archive in one transaction. Blocked items
    /// (a local config that gained secret references) are reported, not written;
    /// any other failure rolls back every item.
    pub async fn commit_import(&self, bytes: &[u8]) -> Result<ImportResultView, SafeError> {
        let document = crate::archive::parse(bytes)?;
        let plan = self.plan_import(bytes, &document).await?;
        let mut new_workspaces = Vec::new();
        let mut items = Vec::new();
        for space in &plan.spaces {
            let workspace_id = match &space.workspace_id {
                Some(id) => id.clone(),
                None => {
                    new_workspaces.push((space.generated_id.clone(), space.name.clone()));
                    space.generated_id.clone()
                }
            };
            for item in &space.configs {
                if item.action == "blocked" {
                    continue;
                }
                let mut request = SaveRequest {
                    workspace_id: workspace_id.clone(),
                    config_id: item.config_id.clone(),
                    name: item.config.name.clone(),
                    format: item.config.format.clone(),
                    body: item.config.body.clone(),
                    expected_revision: item.expected_revision.clone(),
                    correlation_id: item.correlation_id.clone(),
                };
                if item.action == "replace" {
                    validate_update(&mut request)?;
                } else {
                    validate_create(&mut request)?;
                }
                items.push((request, item.action == "replace"));
            }
        }
        if !new_workspaces.is_empty() || !items.is_empty() {
            self.submit_import(new_workspaces, items).await?;
        }
        Ok(ImportResultView {
            created: plan.view.counts.created,
            replaced: plan.view.counts.replaced,
            blocked: plan.view.counts.blocked,
            spaces_created: plan.view.counts.spaces_created,
            redacted: plan.view.counts.redacted,
            items: plan.view.spaces,
        })
    }
    async fn submit_import(
        &self,
        workspaces: Vec<(String, String)>,
        items: Vec<(SaveRequest, bool)>,
    ) -> Result<(), SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard =
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), self.sender.lock())
                .await
                .map_err(|_| SafeError::new("DB_BUSY"))?;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::Import(workspaces, items, deadline, response)),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
    }
    async fn plan_import(
        &self,
        bytes: &[u8],
        document: &crate::archive::ArchiveDocument,
    ) -> Result<ImportPlan, SafeError> {
        let workspaces = self.repository.list_workspaces().await?;
        let mut counts = ImportCountsView {
            spaces: document.spaces.len(),
            spaces_created: 0,
            created: 0,
            replaced: 0,
            blocked: 0,
            redacted: document.redacted,
        };
        let mut planned_spaces = Vec::with_capacity(document.spaces.len());
        let mut space_views = Vec::with_capacity(document.spaces.len());
        for space in &document.spaces {
            let existing = workspaces
                .iter()
                .find(|workspace| workspace.name == space.name);
            if existing.is_none() {
                counts.spaces_created += 1;
            }
            let mut planned_configs = Vec::with_capacity(space.configs.len());
            let mut config_views = Vec::with_capacity(space.configs.len());
            for config in &space.configs {
                let (action, reason, expected_revision, config_id) = match existing {
                    None => ("create", None, None, new_id()?),
                    Some(workspace) => {
                        match self
                            .repository
                            .read_by_space_and_name(&workspace.id, &config.name)
                            .await?
                        {
                            None => ("create", None, None, new_id()?),
                            Some(view) => {
                                let blocked = view.format == "json"
                                    && !crate::secrets::references(&view.body)
                                        .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?
                                        .is_empty();
                                if blocked {
                                    (
                                        "blocked",
                                        Some(
                                            "现有配置包含秘密引用，导入不会覆盖；请先移除引用后重试。"
                                                .into(),
                                        ),
                                        None,
                                        view.config_id,
                                    )
                                } else {
                                    ("replace", None, Some(view.revision_id), view.config_id)
                                }
                            }
                        }
                    }
                };
                match action {
                    "create" => counts.created += 1,
                    "replace" => counts.replaced += 1,
                    _ => counts.blocked += 1,
                }
                let correlation_id = new_id()?;
                config_views.push(ImportConfigView {
                    name: config.name.clone(),
                    format: config.format.clone(),
                    action: action.into(),
                    reason: reason.clone(),
                });
                planned_configs.push(PlannedConfig {
                    config: config.clone(),
                    action,
                    expected_revision,
                    config_id,
                    correlation_id,
                });
            }
            space_views.push(ImportSpaceView {
                name: space.name.clone(),
                action: if existing.is_some() { "existing" } else { "create" }.into(),
                configs: config_views,
            });
            planned_spaces.push(PlannedSpace {
                name: space.name.clone(),
                workspace_id: existing.map(|workspace| workspace.id.clone()),
                generated_id: new_id()?,
                configs: planned_configs,
            });
        }
        Ok(ImportPlan {
            view: ImportPlanView {
                sha256: content_hash_bytes(bytes),
                bytes: bytes.len() as u64,
                spaces: space_views,
                counts,
            },
            spaces: planned_spaces,
        })
    }
    pub async fn close(&self) {
        let sender = self.sender.lock().await.take();
        if let Some(sender) = sender {
            let (done, result) = oneshot::channel();
            let _ = sender.send(WriteCommand::Shutdown(done)).await;
            let _ = result.await;
        }
    }
}

pub struct ExportedArchive {
    pub bytes: Vec<u8>,
    pub spaces: usize,
    pub configs: usize,
    pub redacted: usize,
}
struct PlannedConfig {
    config: crate::archive::ArchiveConfig,
    action: &'static str,
    expected_revision: Option<String>,
    config_id: String,
    correlation_id: String,
}
struct PlannedSpace {
    name: String,
    workspace_id: Option<String>,
    generated_id: String,
    configs: Vec<PlannedConfig>,
}
struct ImportPlan {
    view: ImportPlanView,
    spaces: Vec<PlannedSpace>,
}
fn export_body(view: &ConfigView) -> Result<(String, bool), SafeError> {
    if view.format != "json" {
        return Ok((view.body.clone(), false));
    }
    let references =
        crate::secrets::references(&view.body).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
    if references.is_empty() {
        return Ok((view.body.clone(), false));
    }
    let tree: serde_json::Value =
        serde_json::from_str(&view.body).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
    let redacted = serde_json::to_string_pretty(&redact_secret_references(tree))
        .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
    Ok((redacted, true))
}

#[cfg(test)]
mod workspace_tests {
    use super::*;
    #[tokio::test]
    async fn workspace_crud_serializes_writes_and_preserves_nonempty_boundaries() {
        let directory =
            std::env::temp_dir().join(format!("configcenter-workspace-{}", new_id().unwrap()));
        let path = directory.join("store.sqlite");
        let service = ConfigService::open(&path).await.unwrap();
        let initial = service.list_workspaces().await.unwrap().remove(0);
        assert!(!initial.created_at.is_empty());
        let created = service
            .create_workspace(CreateWorkspaceRequest {
                name: "  Operations  ".into(),
            })
            .await
            .unwrap();
        assert_eq!(created.name, "Operations");
        assert!(service.get_workspace(&created.id).await.unwrap().is_some());
        assert_eq!(
            service
                .create_workspace(CreateWorkspaceRequest {
                    name: "Operations".into()
                })
                .await
                .unwrap_err()
                .code,
            "WORKSPACE_NAME_CONFLICT"
        );
        let renamed = service
            .rename_workspace(RenameWorkspaceRequest {
                workspace_id: created.id.clone(),
                name: "Production".into(),
            })
            .await
            .unwrap();
        assert_eq!(renamed.name, "Production");
        service
            .delete_workspace(DeleteWorkspaceRequest {
                workspace_id: created.id.clone(),
            })
            .await
            .unwrap();
        assert!(service.get_workspace(&created.id).await.unwrap().is_none());
        assert_eq!(
            service
                .delete_workspace(DeleteWorkspaceRequest {
                    workspace_id: initial.id.clone()
                })
                .await
                .unwrap_err()
                .code,
            "LAST_WORKSPACE"
        );
        let occupied = service
            .create_workspace(CreateWorkspaceRequest {
                name: "Occupied".into(),
            })
            .await
            .unwrap();
        let request = SaveRequest {
            workspace_id: occupied.id.clone(),
            config_id: new_id().unwrap(),
            name: "config".into(),
            format: "json".into(),
            body: "{}".into(),
            expected_revision: None,
            correlation_id: new_id().unwrap(),
        };
        service.create_config(request).await.unwrap();
        assert_eq!(
            service
                .delete_workspace(DeleteWorkspaceRequest {
                    workspace_id: occupied.id
                })
                .await
                .unwrap_err()
                .code,
            "WORKSPACE_NOT_EMPTY"
        );
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}
