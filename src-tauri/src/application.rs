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
    DesktopSettings(bool, u32, Instant, oneshot::Sender<Result<(), SafeError>>),
    PasswordVerifier(String, Instant, oneshot::Sender<Result<(), SafeError>>),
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
                    WriteCommand::DesktopSettings(close_to_tray, timeout, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.update_desktop_settings(close_to_tray, timeout).await
                        };
                        let _ = response.send(result);
                    }
                    WriteCommand::PasswordVerifier(verifier, deadline, response) => {
                        let result = if Instant::now() > deadline {
                            Err(SafeError::new("DB_BUSY"))
                        } else {
                            writer.update_password_verifier(verifier).await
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
    pub async fn update_desktop_settings(
        &self,
        close_to_tray: bool,
        timeout: u32,
    ) -> Result<(), SafeError> {
        if !(60..=86_400).contains(&timeout) {
            return Err(SafeError::new("VALIDATION_FAILED"));
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard = self.sender.lock().await;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::DesktopSettings(
                close_to_tray,
                timeout,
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
    pub async fn update_password_verifier(&self, verifier: String) -> Result<(), SafeError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (response, result) = oneshot::channel();
        let guard = self.sender.lock().await;
        let sender = guard.as_ref().ok_or_else(|| SafeError::new("CLOSED"))?;
        tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            sender.send(WriteCommand::PasswordVerifier(verifier, deadline, response)),
        )
        .await
        .map_err(|_| SafeError::new("DB_BUSY"))?
        .map_err(|_| SafeError::new("CLOSED"))?;
        drop(guard);
        result
            .await
            .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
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
