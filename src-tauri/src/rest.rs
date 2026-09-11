use crate::{
    application::ConfigService,
    domain::{ConfigView, RestInterfaceStatus, SafeError, valid_id},
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{Mutex, oneshot},
};
use zeroize::Zeroizing;

const API_PREFIX: &str = "/api/v1";
pub const DEFAULT_REST_PORT: u16 = 6329;
pub const DEFAULT_REST_HOST: &str = "127.0.0.1";
const READ_SCOPE: &str = "configs:read";
const REQUEST_LIMIT: usize = 120;
const REQUEST_WINDOW: Duration = Duration::from_secs(60);

struct RunningInterface {
    address: SocketAddr,
    shutdown: oneshot::Sender<()>,
    access_token: Zeroizing<String>,
}
pub struct RestInterface {
    running: Mutex<Option<RunningInterface>>,
}
impl RestInterface {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(None),
        }
    }
    pub async fn status(&self) -> RestInterfaceStatus {
        match self.running.lock().await.as_ref() {
            Some(running) => RestInterfaceStatus {
                enabled: true,
                base_url: Some(base_url(running.address)),
                access_token: Some(running.access_token.to_string()),
            },
            None => RestInterfaceStatus {
                enabled: false,
                base_url: None,
                access_token: None,
            },
        }
    }
    pub async fn start(&self, service: ConfigService) -> Result<RestInterfaceStatus, SafeError> {
        let mut running = self.running.lock().await;
        if let Some(existing) = running.as_ref() {
            return Ok(RestInterfaceStatus {
                enabled: true,
                base_url: Some(base_url(existing.address)),
                access_token: Some(existing.access_token.to_string()),
            });
        }
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_REST_PORT));
        let listener = TcpListener::bind(address).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::AddrInUse {
                SafeError::new("REST_PORT_OCCUPIED")
            } else {
                SafeError::new("REST_DISABLED")
            }
        })?;
        let address = listener
            .local_addr()
            .map_err(|_| SafeError::new("REST_DISABLED"))?;
        if !address.ip().is_loopback() {
            return Err(SafeError::new("ACCESS_DENIED"));
        }
        let token = issue_token()?;
        let state = RestState::new(service, address, &token);
        let issued = token.to_string();
        let app = router(state);
        let (shutdown, receiver) = oneshot::channel();
        tauri::async_runtime::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = receiver.await;
                })
                .await;
        });
        *running = Some(RunningInterface {
            address,
            shutdown,
            access_token: Zeroizing::new(issued.clone()),
        });
        Ok(RestInterfaceStatus {
            enabled: true,
            base_url: Some(base_url(address)),
            access_token: Some(issued),
        })
    }
    pub async fn stop(&self) {
        if let Some(running) = self.running.lock().await.take() {
            let _ = running.shutdown.send(());
        }
    }
}

fn issue_token() -> Result<Zeroizing<String>, SafeError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| SafeError::new("RNG_ERROR"))?;
    Ok(Zeroizing::new(format!(
        "ccr_{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )))
}
fn base_url(address: SocketAddr) -> String {
    format!("http://127.0.0.1:{}{API_PREFIX}", address.port())
}

#[derive(Clone)]
struct RestState {
    service: ConfigService,
    host: HeaderValue,
    origin: HeaderValue,
    token_hash: Arc<[u8; 32]>,
    scopes: Arc<[&'static str]>,
    requests: Arc<Mutex<Vec<Instant>>>,
}
impl RestState {
    fn new(service: ConfigService, address: SocketAddr, token: &str) -> Self {
        let host = HeaderValue::from_str(&format!("127.0.0.1:{}", address.port()))
            .expect("loopback host is valid");
        let origin = HeaderValue::from_str(&format!("http://127.0.0.1:{}", address.port()))
            .expect("loopback origin is valid");
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        Self {
            service,
            host,
            origin,
            token_hash: Arc::new(digest),
            scopes: Arc::new([READ_SCOPE]),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
fn router(state: RestState) -> Router {
    Router::new()
        .route("/api/v1/health/live", get(health_live))
        .route("/api/v1/configs/{config_id}", get(read_config))
        .with_state(state)
}

async fn health_live(State(state): State<RestState>, headers: HeaderMap) -> Response {
    match guard_listener(&state, &headers).await {
        Ok(()) => no_store(
            StatusCode::OK,
            Json(json!({"status":"live","apiVersion":"v1"})).into_response(),
        ),
        Err(response) => response,
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfigQuery {
    json_path: Option<String>,
}
async fn read_config(
    State(state): State<RestState>,
    Path(config_id): Path<String>,
    Query(query): Query<ConfigQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = guard_read(&state, &headers).await {
        return response;
    }
    if !valid_id(&config_id) {
        return problem(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "请求参数无效。",
            "/api/v1/configs",
        );
    }
    let view = match state.service.read_config_by_id(&config_id).await {
        Ok(Some(view)) => view,
        Ok(None) => {
            return problem(
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                "未找到配置。",
                "/api/v1/configs",
            );
        }
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    let etag = format!("\"{}\"", view.body_hash);
    let output=match query.json_path.as_deref(){Some(path)=>match json_path_result(&view,path){Ok(value)=>Json(json!({"configId":view.config_id,"workspaceId":view.workspace_id,"revisionId":view.revision_id,"jsonPath":path,"value":value})).into_response(),Err(error)=>return problem_for(error,"/api/v1/configs")},None=>match projected_config(&view){Ok(content)=>Json(json!({"configId":view.config_id,"workspaceId":view.workspace_id,"name":view.name,"format":view.format,"revisionId":view.revision_id,"content":content})).into_response(),Err(error)=>return problem_for(error,"/api/v1/configs")}};
    let mut response = no_store(StatusCode::OK, output);
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("etag"), value);
    }
    response
}

async fn guard_listener(state: &RestState, headers: &HeaderMap) -> Result<(), Response> {
    let hosts: Vec<_> = headers.get_all("host").iter().collect();
    if hosts.len() != 1 || hosts[0] != &state.host {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "HOST_DENIED",
            "Host 未获允许。",
            "/api/v1",
        ));
    }
    let origins: Vec<_> = headers.get_all("origin").iter().collect();
    if origins.len() > 1
        || origins
            .first()
            .is_some_and(|origin| *origin != &state.origin)
    {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "ORIGIN_DENIED",
            "Origin 未获允许。",
            "/api/v1",
        ));
    }
    Ok(())
}
async fn guard_read(state: &RestState, headers: &HeaderMap) -> Result<(), Response> {
    guard_listener(state, headers).await?;
    let values: Vec<_> = headers.get_all("authorization").iter().collect();
    let token = match values.as_slice() {
        [value] => value
            .to_str()
            .ok()
            .and_then(|value| value.strip_prefix("Bearer "))
            .filter(|value| !value.is_empty() && value.len() <= 256),
        _ => None,
    };
    let Some(token) = token else {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "AUTH_REQUIRED",
            "需要有效的本机访问令牌。",
            "/api/v1",
        ));
    };
    let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
    if !bool::from(digest.ct_eq(state.token_hash.as_ref())) {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "AUTH_REQUIRED",
            "需要有效的本机访问令牌。",
            "/api/v1",
        ));
    }
    if !state.scopes.contains(&READ_SCOPE) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "SCOPE_DENIED",
            "令牌没有配置读取权限。",
            "/api/v1",
        ));
    }
    let mut requests = state.requests.lock().await;
    let now = Instant::now();
    requests.retain(|time| now.duration_since(*time) < REQUEST_WINDOW);
    if requests.len() >= REQUEST_LIMIT {
        return Err(problem(
            StatusCode::TOO_MANY_REQUESTS,
            "RATE_LIMITED",
            "请求过于频繁，请稍后重试。",
            "/api/v1",
        ));
    }
    requests.push(now);
    Ok(())
}

fn no_store(status: StatusCode, mut response: Response) -> Response {
    *response.status_mut() = status;
    response.headers_mut().insert(
        HeaderName::from_static("cache-control"),
        HeaderValue::from_static("no-store"),
    );
    response
}
fn problem(status: StatusCode, code: &str, title: &str, instance: &str) -> Response {
    no_store(status,Json(json!({"type":format!("https://131494.xyz/problems/{}",code.to_ascii_lowercase()),"title":title,"status":status.as_u16(),"code":code,"instance":instance})).into_response())
}
fn problem_for(error: SafeError, instance: &str) -> Response {
    let status = match error.code.as_str() {
        "JSONPATH_NOT_FOUND" => StatusCode::NOT_FOUND,
        "JSONPATH_INVALID" | "JSONPATH_UNSUPPORTED_FORMAT" | "VALIDATION_FAILED" => {
            StatusCode::BAD_REQUEST
        }
        "DB_BUSY" | "VAULT_LOCKED" | "VAULT_UNAVAILABLE" | "AUTH_FAILED" => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    problem(status, &error.code, &error.message, instance)
}

fn projected_config(view: &ConfigView) -> Result<Value, SafeError> {
    if view.format == "json" {
        let value: Value =
            serde_json::from_str(&view.body).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
        Ok(redact_secret_references(value))
    } else {
        Ok(Value::String(view.body.clone()))
    }
}
fn redact_secret_references(value: Value) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.into_iter().map(redact_secret_references).collect())
        }
        Value::Object(items) => {
            if items.contains_key("$configcenter.secretRef") {
                json!({"$configcenter":"redacted"})
            } else {
                Value::Object(
                    items
                        .into_iter()
                        .map(|(key, value)| (key, redact_secret_references(value)))
                        .collect(),
                )
            }
        }
        other => other,
    }
}
fn json_path_result(view: &ConfigView, path: &str) -> Result<Value, SafeError> {
    if view.format != "json" {
        return Err(SafeError::new("JSONPATH_UNSUPPORTED_FORMAT"));
    }
    let value = projected_config(view)?;
    select_json_path(&value, path)
}
#[derive(Debug, PartialEq, Eq)]
enum Segment {
    Key(String),
    Index(usize),
}
fn select_json_path(value: &Value, path: &str) -> Result<Value, SafeError> {
    let segments = parse_json_path(path)?;
    let mut current = value;
    for segment in segments {
        current = match segment {
            Segment::Key(key) => current.get(&key),
            Segment::Index(index) => current.get(index),
        }
        .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND"))?;
    }
    Ok(current.clone())
}
fn parse_json_path(path: &str) -> Result<Vec<Segment>, SafeError> {
    if path.len() > 512 || !path.starts_with('$') {
        return Err(SafeError::new("JSONPATH_INVALID"));
    }
    let chars: Vec<char> = path.chars().collect();
    let mut index = 1;
    let mut segments = Vec::new();
    while index < chars.len() {
        if segments.len() >= 32 {
            return Err(SafeError::new("JSONPATH_INVALID"));
        }
        match chars[index] {
            '.' => {
                index += 1;
                let start = index;
                while index < chars.len()
                    && (chars[index].is_alphanumeric() || matches!(chars[index], '_' | '-'))
                {
                    index += 1;
                }
                if start == index {
                    return Err(SafeError::new("JSONPATH_INVALID"));
                }
                segments.push(Segment::Key(chars[start..index].iter().collect()));
            }
            '[' => {
                index += 1;
                if index >= chars.len() {
                    return Err(SafeError::new("JSONPATH_INVALID"));
                }
                if matches!(chars[index], '\'' | '\"') {
                    let quote = chars[index];
                    index += 1;
                    let mut key = String::new();
                    while index < chars.len() && chars[index] != quote {
                        if chars[index] == '\\' {
                            index += 1;
                            if index >= chars.len() {
                                return Err(SafeError::new("JSONPATH_INVALID"));
                            }
                        }
                        key.push(chars[index]);
                        index += 1;
                    }
                    if index >= chars.len() || chars[index] != quote {
                        return Err(SafeError::new("JSONPATH_INVALID"));
                    }
                    index += 1;
                    if index >= chars.len() || chars[index] != ']' || key.is_empty() {
                        return Err(SafeError::new("JSONPATH_INVALID"));
                    }
                    index += 1;
                    segments.push(Segment::Key(key));
                } else {
                    let start = index;
                    while index < chars.len() && chars[index].is_ascii_digit() {
                        index += 1;
                    }
                    if start == index || index >= chars.len() || chars[index] != ']' {
                        return Err(SafeError::new("JSONPATH_INVALID"));
                    }
                    let value: usize = chars[start..index]
                        .iter()
                        .collect::<String>()
                        .parse()
                        .map_err(|_| SafeError::new("JSONPATH_INVALID"))?;
                    index += 1;
                    segments.push(Segment::Index(value));
                }
            }
            _ => return Err(SafeError::new("JSONPATH_INVALID")),
        }
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    fn view(body: &str) -> ConfigView {
        ConfigView {
            dataset_id: "d".into(),
            workspace_id: "w".into(),
            config_id: "c".into(),
            name: "n".into(),
            format: "json".into(),
            body: body.into(),
            revision_id: "r".into(),
            parent_revision_id: None,
            body_hash: "h".into(),
            created_at: None,
        }
    }
    #[test]
    fn bounded_json_path_selects_fields_and_arrays() {
        let value: Value =
            serde_json::from_str(r#"{"app":{"hosts":["127.0.0.1"],"db.name":"local"}}"#).unwrap();
        assert_eq!(
            select_json_path(&value, "$.app.hosts[0]").unwrap(),
            json!("127.0.0.1")
        );
        assert_eq!(
            select_json_path(&value, "$['app']['db.name']").unwrap(),
            json!("local")
        );
        assert_eq!(
            select_json_path(&value, "$.missing").unwrap_err().code,
            "JSONPATH_NOT_FOUND"
        );
        for path in [
            "app.name",
            "$..name",
            "$[*]",
            &format!("$.{}", "a".repeat(513)),
        ] {
            assert_eq!(parse_json_path(path).unwrap_err().code, "JSONPATH_INVALID");
        }
    }
    #[test]
    fn projections_redact_secret_reference_metadata_before_selection() {
        let output=projected_config(&view(r#"{"safe":1,"secret":{"$configcenter.secretRef":{"id":"must-not-leak","keysetId":"must-not-leak"}}}"#)).unwrap();
        assert_eq!(output["secret"], json!({"$configcenter":"redacted"}));
        assert_eq!(
            select_json_path(&output, "$.secret.id").unwrap_err().code,
            "JSONPATH_NOT_FOUND"
        );
        assert!(!output.to_string().contains("must-not-leak"));
    }
    #[tokio::test]
    async fn loopback_http_reader_requires_the_ephemeral_token_and_projects_a_field() {
        let directory=std::env::temp_dir().join(format!("configcenter-rest-{}",crate::domain::new_id().unwrap()));let path=directory.join("store.sqlite");let service=ConfigService::open(&path).await.unwrap();let workspace=service.list_workspaces().await.unwrap().remove(0);
        let saved=service.create_config(crate::domain::SaveRequest{workspace_id:workspace.id,config_id:crate::domain::new_id().unwrap(),name:"api".into(),format:"json".into(),body:r#"{"app":{"database":{"host":"127.0.0.1"}}}"#.into(),expected_revision:None,correlation_id:crate::domain::new_id().unwrap()}).await.unwrap();
        let interface=RestInterface::new();let status=interface.start(service.clone()).await.unwrap();let token=status.access_token.unwrap();let base=status.base_url.unwrap();let host=base.strip_prefix("http://").unwrap().strip_suffix(API_PREFIX).unwrap();
        let mut denied=TcpStream::connect(host).await.unwrap();denied.write_all(format!("GET {API_PREFIX}/configs/{} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n",saved.config_id).as_bytes()).await.unwrap();let mut denied_body=Vec::new();denied.read_to_end(&mut denied_body).await.unwrap();assert!(String::from_utf8_lossy(&denied_body).starts_with("HTTP/1.1 401"));
        let mut stream=TcpStream::connect(host).await.unwrap();stream.write_all(format!("GET {API_PREFIX}/configs/{}?jsonPath=%24.app.database.host HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n",saved.config_id).as_bytes()).await.unwrap();let mut body=Vec::new();stream.read_to_end(&mut body).await.unwrap();let body=String::from_utf8(body).unwrap();assert!(body.starts_with("HTTP/1.1 200"));assert!(body.contains("cache-control: no-store"));assert!(body.contains("etag: \""));assert!(body.contains("\"value\":\"127.0.0.1\""));
        interface.stop().await;service.close().await;std::fs::remove_dir_all(directory).unwrap();
    }
}
