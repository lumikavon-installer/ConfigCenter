use crate::domain::*;
use std::path::Path;

// RED-phase interface: executable rejection until persistence is implemented.
pub struct ConfigService;
pub struct ConnectionEvidence {
    pub journal_mode:String, pub synchronous:i64, pub foreign_keys:i64,
    pub busy_timeout:i64, pub sqlite_version:String,
}
impl ConfigService {
    pub async fn open(_path:&Path)->Result<Self,SafeError>{Err(SafeError::unsupported())}
    pub async fn list_workspaces(&self)->Result<Vec<Workspace>,SafeError>{Err(SafeError::unsupported())}
    pub async fn list_configs(&self,_space:&str)->Result<Vec<ConfigView>,SafeError>{Err(SafeError::unsupported())}
    pub async fn create_config(&self,_request:SaveRequest)->Result<ConfigView,SafeError>{Err(SafeError::unsupported())}
    pub async fn read_config(&self,_space:&str,_id:&str)->Result<Option<ConfigView>,SafeError>{Err(SafeError::unsupported())}
    pub async fn verify_initial_receipt(&self,_view:&ConfigView,_correlation:&str)->Result<(),SafeError>{Err(SafeError::unsupported())}
    pub async fn connection_evidence(&self)->Result<ConnectionEvidence,SafeError>{Err(SafeError::unsupported())}
    pub async fn close(&self){}
}
