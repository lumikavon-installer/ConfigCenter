use configcenter::{application::ConfigService,domain::{SaveRequest,new_id}};

#[tokio::main]
async fn main(){
    let args:Vec<String>=std::env::args().collect();assert_eq!(args.len(),4);
    let service=ConfigService::open(std::path::Path::new(&args[1])).await.unwrap();
    let space=service.list_workspaces().await.unwrap().remove(0).id;
    let existing=service.read_config(&space,&args[3]).await.unwrap();
    let request=SaveRequest{workspace_id:space,config_id:args[3].clone(),name:if args[2]=="create"{"created fixture"}else{"updated fixture"}.into(),format:"json".into(),body:"[9]".into(),expected_revision:existing.map(|view|view.revision_id),correlation_id:new_id().unwrap()};
    if std::env::var("CONFIGCENTER_FAULT_MODE").as_deref()==Ok("cancel") {
        service.close().await;
        let repository=std::sync::Arc::new(configcenter::sqlite::SqliteRepository::open_checked(std::path::Path::new(&args[1])).await.unwrap());
        let writer=repository.clone();let first=request.clone();
        let task=tokio::spawn(async move{writer.save_checked(first,true).await});
        let barrier=std::path::PathBuf::from(std::env::var("CONFIGCENTER_FAULT_BARRIER").unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(2),async{while !barrier.exists(){tokio::time::sleep(std::time::Duration::from_millis(5)).await;}}).await.unwrap();
        task.abort();assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(repository.read(&request.workspace_id,&request.config_id).await.unwrap().unwrap().body,"{}");
        let mut retry=request;retry.correlation_id=new_id().unwrap();
        let saved=repository.save_checked(retry,true).await.unwrap();assert_eq!(saved.body,"[9]");
        repository.close().await;return;
    }
    let result=if args[2]=="create"{service.create_config(request).await}else{service.update_config(request).await};
    let expected=if matches!(std::env::var("CONFIGCENTER_FAULT_POINT").as_deref(),Ok("after_commit"|"after_claim")){"OUTCOME_UNKNOWN"}else{"DISK_WRITE_FAILED"};
    assert_eq!(result.unwrap_err().code,expected);
    service.close().await;
}
