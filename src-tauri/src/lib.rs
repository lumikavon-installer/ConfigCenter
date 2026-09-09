#[cfg(all(feature="native-test",not(debug_assertions)))]
compile_error!("native-test controls must never be compiled into release artifacts");
pub mod domain;
pub mod application;
pub mod sqlite;
use application::ConfigService;
use domain::*;
use std::sync::{Mutex,atomic::{AtomicBool,Ordering}};
use tauri::{Emitter,Manager,Webview,WebviewWindow,WebviewWindowBuilder,WebviewUrl,State};

pub struct CoreState { pub service:ConfigService, owned:Mutex<Option<WebviewWindow>>, exiting:AtomicBool,
    #[cfg(feature="native-test")]
    peer:Mutex<Option<WebviewWindow>>,
    #[cfg(feature="native-test")]
    test_writers:Mutex<std::collections::HashSet<String>>,
}
fn local_origin(url:&tauri::Url)->bool {
    let bundled=url.scheme()=="http"&&url.host_str()==Some("tauri.localhost")&&url.port().is_none();
    #[cfg(debug_assertions)]
    let dev=url.scheme()=="http"&&url.host_str()==Some("127.0.0.1")&&url.port()==Some(1420);
    #[cfg(not(debug_assertions))]
    let dev=false;
    (bundled||dev) && matches!(url.path(),"/"|"/index.html") && url.query().is_none() && url.fragment().is_none()
}
fn authorize(webview:&Webview,state:&CoreState)->Result<(),SafeError>{
    let owned=state.owned.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?;
    let owned=owned.as_ref().ok_or_else(||SafeError::new("ACCESS_DENIED"))?;
    let caller_handle=webview.window().hwnd().map_err(|_|SafeError::new("ACCESS_DENIED"))?;
    let owned_handle=owned.hwnd().map_err(|_|SafeError::new("ACCESS_DENIED"))?;
    if !webview.url().is_ok_and(|url|local_origin(&url)){return Err(SafeError::new("ACCESS_DENIED"));}
    if webview.label()=="main"&&webview.window().label()=="main"&&caller_handle==owned_handle{return Ok(());}
    #[cfg(feature="native-test")]
    if let Some(peer)=state.peer.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?.as_ref(){
        if webview.label()=="conflict-peer"&&webview.window().label()=="conflict-peer"&&peer.hwnd().is_ok_and(|h|h==caller_handle){return Ok(());}
    }
    Err(SafeError::new("ACCESS_DENIED"))
}
#[tauri::command]
async fn list_workspaces(webview:Webview,state:State<'_,CoreState>)->Result<Vec<Workspace>,SafeError>{authorize(&webview,&state)?;state.service.list_workspaces().await}
#[tauri::command]
async fn list_configs(webview:Webview,state:State<'_,CoreState>,workspace_id:String)->Result<Vec<ConfigView>,SafeError>{authorize(&webview,&state)?;state.service.list_configs(&workspace_id).await}
#[tauri::command]
async fn read_config(webview:Webview,state:State<'_,CoreState>,workspace_id:String,config_id:String,outcome_correlation_id:Option<String>)->Result<ReadConfigResult,SafeError>{
    authorize(&webview,&state)?;
    #[cfg(feature="native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("editor") {
        // Explicit adapter-fault injection, not evidence of a real disk failure.
        static FIRST_READ:AtomicBool=AtomicBool::new(true);
        if FIRST_READ.swap(false,Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            return Err(SafeError::new("READ_FAILED"));
        }
    }
    state.service.read_with_outcome(&workspace_id,&config_id,outcome_correlation_id.as_deref()).await
}
#[tauri::command]
async fn create_config(webview:Webview,state:State<'_,CoreState>,request:serde_json::Value)->Result<ConfigView,SafeError>{authorize(&webview,&state)?;let request=serde_json::from_value(request).map_err(|_|SafeError::new("SECRET_BOUNDARY"))?;state.service.create_config(request).await}
#[tauri::command]
async fn update_config(webview:Webview,state:State<'_,CoreState>,request:serde_json::Value)->Result<ConfigView,SafeError>{
    authorize(&webview,&state)?;
    #[cfg(feature="native-test")]
    state.test_writers.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?.insert(webview.label().into());
    let request=serde_json::from_value(request).map_err(|_|SafeError::new("SECRET_BOUNDARY"))?;
    #[cfg(feature="native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("outcomes-before") {return Err(SafeError::new("OUTCOME_UNKNOWN"));}
    let committed=state.service.update_config(request).await?;
    #[cfg(feature="native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("outcomes-after") {return Err(SafeError::new("OUTCOME_UNKNOWN"));}
    Ok(committed)
}
#[tauri::command]
async fn exit_app(webview:Webview,state:State<'_,CoreState>,app:tauri::AppHandle)->Result<(),SafeError>{authorize(&webview,&state)?;state.service.close().await;state.exiting.store(true,Ordering::SeqCst);app.exit(0);Ok(())}

#[cfg(feature="native-test")]
#[tauri::command]
async fn native_test_report(webview:Webview,state:State<'_,CoreState>,app:tauri::AppHandle,report:serde_json::Value)->Result<(),SafeError>{
    authorize(&webview,&state)?;
    let scenario=std::env::var("CONFIGCENTER_NATIVE_SCENARIO").map_err(|_|SafeError::new("ACCESS_DENIED"))?;
    let mut output=serde_json::json!({"pid":std::process::id(),"scenario":scenario,"passed":false,"uiSaveActions":report["uiSaveActions"],"error":report["error"]});
    if report["passed"]==true {
        let workspace=state.service.list_workspaces().await?.remove(0);
        let id=report["configId"].as_str().ok_or_else(||SafeError::new("VALIDATION_FAILED"))?;
        let view=state.service.read_config(&workspace.id,id).await?.ok_or_else(||SafeError::new("READ_FAILED"))?;
        let evidence=state.service.connection_evidence().await?;
        let passed=view.revision_id==report["revisionId"].as_str().unwrap_or("")&&view.body_hash==report["bodyText"].as_str().unwrap_or("")&&view.body=="{}";
        output=serde_json::json!({"pid":std::process::id(),"scenario":scenario,"passed":passed,"uiSaveActions":report["uiSaveActions"],"configId":view.config_id,"revisionId":view.revision_id,"bodyHash":view.body_hash,"datasetId":view.dataset_id,"connection":evidence,"uiAssertions":report["assertions"]});
        output["nativeWriteCallers"]=serde_json::json!(state.test_writers.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?.len());
    }
    let path=std::env::var("CONFIGCENTER_NATIVE_REPORT").map_err(|_|SafeError::new("ACCESS_DENIED"))?;
    std::fs::write(path,serde_json::to_vec_pretty(&output).map_err(|_|SafeError::new("VALIDATION_FAILED"))?).map_err(|_|SafeError::new("DISK_WRITE_FAILED"))?;
    state.service.close().await;state.exiting.store(true,Ordering::SeqCst);app.exit(if output["passed"]==true{0}else{1});Ok(())
}

pub fn run() {
    let builder=tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app,_,_|{if let Some(window)=app.get_webview_window("main"){let _=window.set_focus();}}));
    #[cfg(feature="native-test")]
    let builder=builder.invoke_handler(tauri::generate_handler![list_workspaces,list_configs,read_config,create_config,update_config,exit_app,native_test_report]);
    #[cfg(not(feature="native-test"))]
    let builder=builder.invoke_handler(tauri::generate_handler![list_workspaces,list_configs,read_config,create_config,update_config,exit_app]);
    let app=builder.setup(|app|{
        // The first registered plugin has already acquired process ownership.
        let path=app.path().app_local_data_dir()?.join("development-v1").join("store.sqlite");
        #[cfg(feature="native-test")]
        let path=std::env::var("CONFIGCENTER_NATIVE_DATASET").map(std::path::PathBuf::from).unwrap_or(path);
        let service=tauri::async_runtime::block_on(ConfigService::open(&path))?;
        app.manage(CoreState{service,owned:Mutex::new(None),exiting:AtomicBool::new(false),
            #[cfg(feature="native-test")]
            peer:Mutex::new(None),
            #[cfg(feature="native-test")]
            test_writers:Mutex::new(std::collections::HashSet::new()),
        });
        #[cfg(feature="native-test")]
        if std::env::var_os("CONFIGCENTER_NATIVE_SCENARIO").is_some(){app.add_capability(r#"{"identifier":"native-test-only","windows":["main"],"permissions":["allow-native-test-report"]}"#)?;}
        let window=WebviewWindowBuilder::new(app,"main",WebviewUrl::App("index.html".into())).title("ConfigCenter").inner_size(1366.,900.).min_inner_size(320.,480.).on_navigation(local_origin).on_new_window(|_,_|tauri::webview::NewWindowResponse::Deny)
        .on_page_load(|window,payload|{
            #[cfg(feature="native-test")]
            if payload.event()==tauri::webview::PageLoadEvent::Finished {
                if let Ok(scenario)=std::env::var("CONFIGCENTER_NATIVE_SCENARIO") {
                    let encoded=serde_json::to_string(&scenario).unwrap();
                    let script=include_str!("../../scripts/native-tracer.js").replace("__SCENARIO__",&encoded);
                    let _=window.eval(script);
                }
            }
            #[cfg(not(feature="native-test"))]
            let _=(window,payload);
        }).build()?;
        *app.state::<CoreState>().owned.lock().unwrap()=Some(window);
        #[cfg(feature="native-test")]
        if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("conflict") {
            app.add_capability(r#"{"identifier":"native-conflict-peer","windows":["conflict-peer"],"webviews":["conflict-peer"],"permissions":["allow-list-workspaces","allow-list-configs","allow-read-config","allow-create-config","allow-update-config","allow-native-test-report","core:event:allow-listen","core:event:allow-unlisten"]}"#)?;
            let peer=WebviewWindowBuilder::new(app,"conflict-peer",WebviewUrl::App("index.html".into())).title("ConfigCenter native conflict fixture").inner_size(1366.,900.).on_navigation(local_origin).on_new_window(|_,_|tauri::webview::NewWindowResponse::Deny).on_page_load(|window,payload|{
                if payload.event()==tauri::webview::PageLoadEvent::Finished {let _=window.eval(include_str!("../../scripts/native-tracer.js").replace("__SCENARIO__","\"conflict-peer\""));}
            }).build()?;
            *app.state::<CoreState>().peer.lock().unwrap()=Some(peer);
        }
        Ok(())
    }).build(tauri::generate_context!()).expect("ConfigCenter startup failed");
    app.run(|app,event|{match event {
        tauri::RunEvent::WindowEvent{event:tauri::WindowEvent::CloseRequested{api,..},..}=>{
            api.prevent_close();if let Some(window)=app.get_webview_window("main"){let _=window.emit("configcenter:close-requested",());}
        },
        tauri::RunEvent::ExitRequested{api,..}=>{if !app.state::<CoreState>().exiting.load(Ordering::SeqCst){api.prevent_exit();}},
        _=>{}
    }});
}
