use crate::{domain::*,sqlite::SqliteRepository};
pub use crate::sqlite::ConnectionEvidence;
use std::{path::Path,sync::Arc,time::Duration};
use tokio::sync::{mpsc,oneshot,Mutex};
enum WriteCommand { Create(SaveRequest,oneshot::Sender<Result<ConfigView,SafeError>>), Shutdown(oneshot::Sender<()>) }
#[derive(Clone)]
pub struct ConfigService { repository:Arc<SqliteRepository>, sender:Arc<Mutex<Option<mpsc::Sender<WriteCommand>>>> }
impl ConfigService {
    pub async fn open(path:&Path)->Result<Self,SafeError>{
        let repository=Arc::new(SqliteRepository::open_checked(path).await?);
        let (sender,mut receiver)=mpsc::channel(64);let writer=repository.clone();
        tokio::spawn(async move {while let Some(command)=receiver.recv().await {match command {
            WriteCommand::Create(request,response)=>{let _=response.send(writer.create(request).await);},
            WriteCommand::Shutdown(response)=>{writer.close().await;let _=response.send(());return;}
        }} writer.close().await;});
        Ok(Self{repository,sender:Arc::new(Mutex::new(Some(sender)))})
    }
    pub async fn create_config(&self,mut request:SaveRequest)->Result<ConfigView,SafeError>{
        validate_create(&mut request)?;let (response,result)=oneshot::channel();
        {
            let admission=self.sender.lock().await;
            let sender=admission.as_ref().ok_or_else(||SafeError::new("CLOSED"))?;
            tokio::time::timeout(Duration::from_secs(10),sender.send(WriteCommand::Create(request,response))).await.map_err(|_|SafeError::new("DB_BUSY"))?.map_err(|_|SafeError::new("CLOSED"))?;
        }
        result.await.map_err(|_|SafeError::new("OUTCOME_UNKNOWN"))?
    }
    pub async fn update_config(&self,_request:SaveRequest)->Result<ConfigView,SafeError>{Err(SafeError::unsupported())}
    pub async fn list_workspaces(&self)->Result<Vec<Workspace>,SafeError>{self.repository.list_workspaces().await}
    pub async fn list_configs(&self,space:&str)->Result<Vec<ConfigView>,SafeError>{self.repository.list_configs(space).await}
    pub async fn read_config(&self,space:&str,id:&str)->Result<Option<ConfigView>,SafeError>{self.repository.read(space,id).await}
    pub async fn verify_initial_receipt(&self,view:&ConfigView,correlation:&str)->Result<(),SafeError>{self.repository.verify_initial_receipt(view,correlation).await}
    pub async fn connection_evidence(&self)->Result<ConnectionEvidence,SafeError>{self.repository.connection_evidence().await}
    pub async fn close(&self){
        let sender=self.sender.lock().await.take();
        if let Some(sender)=sender{let (done,result)=oneshot::channel();let _=sender.send(WriteCommand::Shutdown(done)).await;let _=result.await;}
    }
}
