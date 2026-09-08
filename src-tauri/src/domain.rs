use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveRequest {
    pub workspace_id: String,
    pub config_id: String,
    pub name: String,
    pub format: String,
    pub body: String,
    pub expected_revision: Option<String>,
    pub correlation_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    pub dataset_id: String,
    pub workspace_id: String,
    pub config_id: String,
    pub name: String,
    pub format: String,
    pub body: String,
    pub revision_id: String,
    pub parent_revision_id: Option<String>,
    pub body_hash: String,
    pub created_at: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace { pub id: String, pub name: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRef {
    pub version: u8, pub id: String, pub config_id: String, pub field_path: String,
    pub keyset_id: String, pub generation: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnostic { pub code: String, pub message: String, pub line: Option<usize>, pub column: Option<usize> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafeError { pub code: String, pub message: String, pub diagnostic: Option<Diagnostic> }
impl SafeError {
    pub fn unsupported() -> Self { Self { code: "UNSUPPORTED".into(), message: "此操作尚未开放。".into(), diagnostic: None } }
}
impl std::fmt::Display for SafeError {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result { write!(f,"{}",self.code) }
}
impl std::error::Error for SafeError {}
pub fn new_id() -> Result<String, SafeError> {
    let mut bytes=[0_u8;16]; getrandom::fill(&mut bytes).map_err(|_|SafeError::unsupported())?;
    Ok(bytes.iter().map(|b|format!("{b:02x}")).collect())
}
pub fn content_hash(body: &str) -> String { Sha256::digest(body.as_bytes()).iter().map(|b|format!("{b:02x}")).collect() }
