use crate::{
    application::ConfigService,
    domain::{ConfigView, RestInterfaceStatus, SafeError},
};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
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
    /// 经回环发起一次真实 HTTP 请求并回显状态码与正文，供桌面 UI 的测试按钮使用。
    /// 浏览器 fetch 受 CSP/CORS 限制无法直连本机接口，因此测试必须走 IPC 由 Rust 侧执行。
    pub async fn test_request(
        &self,
        path: Option<&str>,
        token: Option<&str>,
    ) -> Result<LocalHttpTestResult, SafeError> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let address = match self.running.lock().await.as_ref() {
            Some(running) => running.address,
            None => return Err(SafeError::new("REST_DISABLED")),
        };
        let path = path.unwrap_or_default();
        let token = token.unwrap_or_default();
        // 强校验杜绝 CRLF/请求走私：只允许 /api/v1/ 下的可打印 ASCII 目标。
        if !path.starts_with("/api/v1/")
            || path.len() > 2048
            || !path.bytes().all(|byte| (0x21..=0x7E).contains(&byte))
            || token.is_empty()
            || token.len() > 256
            || !token.bytes().all(|byte| (0x21..=0x7E).contains(&byte))
        {
            return Err(SafeError::new("INVALID_REQUEST"));
        }
        let host = format!("127.0.0.1:{}", address.port());
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        );
        let outcome = tokio::time::timeout(Duration::from_secs(10), async {
            let mut stream = tokio::net::TcpStream::connect(address)
                .await
                .map_err(|_| SafeError::new("REST_DISABLED"))?;
            stream
                .write_all(request.as_bytes())
                .await
                .map_err(|_| SafeError::new("REST_DISABLED"))?;
            let mut raw = Vec::new();
            stream
                .read_to_end(&mut raw)
                .await
                .map_err(|_| SafeError::new("REST_DISABLED"))?;
            let text = String::from_utf8_lossy(&raw);
            let mut parts = text.splitn(2, "\r\n\r\n");
            let head = parts.next().unwrap_or("");
            let body = parts.next().unwrap_or("");
            let status: u16 = head
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .parse()
                .map_err(|_| SafeError::new("REST_DISABLED"))?;
            Ok::<_, SafeError>(LocalHttpTestResult {
                status,
                body: body.chars().take(2000).collect(),
            })
        })
        .await
        .map_err(|_| SafeError::new("REST_DISABLED"))??;
        Ok(outcome)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalHttpTestResult {
    pub status: u16,
    pub body: String,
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
        .route("/api/v1/configs", get(read_config))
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
    space: String,
    name: String,
    json_path: Option<String>,
}
async fn read_config(
    State(state): State<RestState>,
    Query(query): Query<ConfigQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = guard_read(&state, &headers).await {
        return response;
    }
    if query.space.trim().is_empty()
        || query.name.trim().is_empty()
        || query.space.len() > 512
        || query.name.len() > 512
    {
        return problem(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "请求参数无效。",
            "/api/v1/configs",
        );
    }
    let view = match state
        .service
        .read_config_by_space_and_name(&query.space, &query.name)
        .await
    {
        Ok(Some(view)) => view,
        Ok(None) => {
            return problem(
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                "未找到配置。",
                "/api/v1/configs",
            );
        }
        Err(error)
            if matches!(
                error.code.as_str(),
                "VALIDATION_FAILED" | "INVALID_NAME"
            ) =>
        {
            return problem(
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "请求参数无效。",
                "/api/v1/configs",
            );
        }
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    let etag = format!("\"{}\"", view.body_hash);
    let output=match query.json_path.as_deref(){Some(path)=>match json_path_result(&view,path){Ok(value)=>Json(value).into_response(),Err(error)=>return problem_for(error,"/api/v1/configs")},None=>match projected_config(&view){Ok(content)=>Json(content).into_response(),Err(error)=>return problem_for(error,"/api/v1/configs")}};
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
    } else if view.format == "yaml" {
        let documents = yaml_rust2::YamlLoader::load_from_str(&view.body)
            .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
        if documents.len() != 1 {
            return Err(SafeError::new("STORAGE_CORRUPT"));
        }
        Ok(redact_secret_references(yaml_to_json(&documents[0])?))
    } else {
        Err(SafeError::new("STORAGE_CORRUPT"))
    }
}
fn yaml_to_json(node: &yaml_rust2::Yaml) -> Result<Value, SafeError> {
    use yaml_rust2::Yaml::*;
    match node {
        Null | BadValue => Ok(Value::Null),
        Boolean(flag) => Ok(Value::Bool(*flag)),
        Integer(number) => Ok(Value::Number((*number).into())),
        Real(text) => text
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| SafeError::new("STORAGE_CORRUPT")),
        String(text) => Ok(Value::String(text.clone())),
        Array(items) => items.iter().map(yaml_to_json).collect(),
        Hash(entries) => {
            let mut object = serde_json::Map::with_capacity(entries.len());
            for (key, value) in entries {
                let name = match key {
                    String(text) => text.clone(),
                    Boolean(flag) => flag.to_string(),
                    Integer(number) => number.to_string(),
                    Real(text) => text.clone(),
                    _ => return Err(SafeError::new("STORAGE_CORRUPT")),
                };
                object.insert(name, yaml_to_json(value)?);
            }
            Ok(Value::Object(object))
        }
        Alias(_) => Err(SafeError::new("STORAGE_CORRUPT")),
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
    select_json_path(&projected_config(view)?, path)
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
/// 冒号分隔的字段路径，如 `app:database:host`；纯数字段为数组下标，如 `app:hosts:0`。
/// 点号属于键名的一部分（如 `app:db.name`）。`:` 在 URL 查询串中可明文出现，无需百分号编码。
fn parse_json_path(path: &str) -> Result<Vec<Segment>, SafeError> {
    if path.is_empty() || path.len() > 512 {
        return Err(SafeError::new("JSONPATH_INVALID"));
    }
    let mut segments = Vec::new();
    for part in path.split(':') {
        if segments.len() >= 32 || part.is_empty() || part.len() > 128 {
            return Err(SafeError::new("JSONPATH_INVALID"));
        }
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            let value: usize = part
                .parse()
                .map_err(|_| SafeError::new("JSONPATH_INVALID"))?;
            segments.push(Segment::Index(value));
        } else {
            segments.push(Segment::Key(part.into()));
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
    fn yaml_view(body: &str) -> ConfigView {
        ConfigView { format: "yaml".into(), ..view(body) }
    }
    #[test]
    fn yaml_body_converts_to_json_and_supports_field_paths() {
        let output = projected_config(&yaml_view("app:\n  database:\n    host: 127.0.0.1\n    port: 5432\n")).unwrap();
        assert_eq!(output["app"]["database"]["host"], json!("127.0.0.1"));
        assert_eq!(output["app"]["database"]["port"], json!(5432));
        assert_eq!(json_path_result(&yaml_view("app:\n  hosts:\n    - 127.0.0.1\n"), "app:hosts:0").unwrap(), json!("127.0.0.1"));
        assert_eq!(yaml_to_json(&yaml_rust2::YamlLoader::load_from_str("a: 1\n").unwrap().remove(0)).unwrap(), json!({"a":1}));
        assert!(yaml_to_json(&yaml_rust2::YamlLoader::load_from_str("a: .inf\n").unwrap().remove(0)).is_err());
        assert!(projected_config(&yaml_view("just a scalar\n")).unwrap() == json!("just a scalar"));
    }
    #[test]
    fn colon_separated_field_path_selects_fields_and_arrays() {
        let value: Value =
            serde_json::from_str(r#"{"app":{"hosts":["127.0.0.1"],"db.name":"local"}}"#).unwrap();
        assert_eq!(
            select_json_path(&value, "app:hosts:0").unwrap(),
            json!("127.0.0.1")
        );
        assert_eq!(
            select_json_path(&value, "app:db.name").unwrap(),
            json!("local")
        );
        assert_eq!(
            select_json_path(&value, "app:missing").unwrap_err().code,
            "JSONPATH_NOT_FOUND"
        );
        for path in [
            "",
            "app::hosts",
            ":app",
            "app:",
            &format!("app:{}", "a".repeat(513)),
            &["a"; 33].join(":"),
        ] {
            assert_eq!(parse_json_path(path).unwrap_err().code, "JSONPATH_INVALID");
        }
    }
    #[test]
    fn projections_redact_secret_reference_metadata_before_selection() {
        let output=projected_config(&view(r#"{"safe":1,"secret":{"$configcenter.secretRef":{"id":"must-not-leak","keysetId":"must-not-leak"}}}"#)).unwrap();
        assert_eq!(output["secret"], json!({"$configcenter":"redacted"}));
        assert_eq!(
            select_json_path(&output, "secret:id").unwrap_err().code,
            "JSONPATH_NOT_FOUND"
        );
        assert!(!output.to_string().contains("must-not-leak"));
    }
    #[tokio::test]
    async fn loopback_http_reader_requires_the_ephemeral_token_and_projects_a_field() {
        let directory=std::env::temp_dir().join(format!("configcenter-rest-{}",crate::domain::new_id().unwrap()));let path=directory.join("store.sqlite");let service=ConfigService::open(&path).await.unwrap();let workspace=service.list_workspaces().await.unwrap().remove(0);
        let saved=service.create_config(crate::domain::SaveRequest{workspace_id:workspace.id.clone(),config_id:crate::domain::new_id().unwrap(),name:"api".into(),format:"json".into(),body:r#"{"app":{"database":{"host":"127.0.0.1"}}}"#.into(),expected_revision:None,correlation_id:crate::domain::new_id().unwrap()}).await.unwrap();
        assert_eq!(service.read_config_by_space_and_name(&workspace.id,"api").await.unwrap().unwrap().config_id,saved.config_id);
        assert_eq!(service.read_config_by_space_and_name(&workspace.name,"api").await.unwrap().unwrap().config_id,saved.config_id);
        assert!(service.read_config_by_space_and_name(&workspace.id,"missing").await.unwrap().is_none());
        assert!(service.read_config_by_space_and_name(&workspace.id,"").await.is_err());
        let interface=RestInterface::new();let status=interface.start(service.clone()).await.unwrap();let token=status.access_token.unwrap();let base=status.base_url.unwrap();let host=base.strip_prefix("http://").unwrap().strip_suffix(API_PREFIX).unwrap();
        let mut denied=TcpStream::connect(host).await.unwrap();denied.write_all(format!("GET {API_PREFIX}/configs?space={}&name=api HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n",workspace.id).as_bytes()).await.unwrap();let mut denied_body=Vec::new();denied.read_to_end(&mut denied_body).await.unwrap();assert!(String::from_utf8_lossy(&denied_body).starts_with("HTTP/1.1 401"));
        let mut stream=TcpStream::connect(host).await.unwrap();stream.write_all(format!("GET {API_PREFIX}/configs?space={}&name=api&jsonPath=app:database:host HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n",workspace.id).as_bytes()).await.unwrap();let mut body=Vec::new();stream.read_to_end(&mut body).await.unwrap();let body=String::from_utf8(body).unwrap();assert!(body.starts_with("HTTP/1.1 200"));assert!(body.contains("cache-control: no-store"));assert!(body.contains("etag: \""));assert!(body.ends_with("\r\n\r\n\"127.0.0.1\""));assert!(!body.contains("configId"));
        let mut full=TcpStream::connect(host).await.unwrap();full.write_all(format!("GET {API_PREFIX}/configs?space={}&name=api HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n",workspace.id).as_bytes()).await.unwrap();let mut full_body=Vec::new();full.read_to_end(&mut full_body).await.unwrap();let full_body=String::from_utf8(full_body).unwrap();assert!(full_body.starts_with("HTTP/1.1 200"));assert!(full_body.contains(r#""host":"127.0.0.1""#));assert!(!full_body.contains("configId"));assert!(!full_body.contains("workspaceId"));
        service.create_config(crate::domain::SaveRequest{workspace_id:workspace.id.clone(),config_id:crate::domain::new_id().unwrap(),name:"api-yaml".into(),format:"yaml".into(),body:"app:\n  database:\n    host: 127.0.0.1\n".into(),expected_revision:None,correlation_id:crate::domain::new_id().unwrap()}).await.unwrap();
        let mut yaml=TcpStream::connect(host).await.unwrap();yaml.write_all(format!("GET {API_PREFIX}/configs?space={}&name=api-yaml&jsonPath=app:database:host HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n",workspace.id).as_bytes()).await.unwrap();let mut yaml_body=Vec::new();yaml.read_to_end(&mut yaml_body).await.unwrap();let yaml_body=String::from_utf8(yaml_body).unwrap();assert!(yaml_body.starts_with("HTTP/1.1 200"));assert!(yaml_body.ends_with("\r\n\r\n\"127.0.0.1\""));
        let mut missing=TcpStream::connect(host).await.unwrap();missing.write_all(format!("GET {API_PREFIX}/configs?space={}&name=missing HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n",workspace.id).as_bytes()).await.unwrap();let mut missing_body=Vec::new();missing.read_to_end(&mut missing_body).await.unwrap();assert!(String::from_utf8_lossy(&missing_body).starts_with("HTTP/1.1 404"));
        let probe_path=format!("/api/v1/configs?space={}&name=api&jsonPath=app:database:host",workspace.id);let probed=interface.test_request(Some(probe_path.as_str()),Some(token.as_str())).await.unwrap();assert_eq!(probed.status,200);assert!(probed.body.contains("127.0.0.1"));
        let unauthorized_path=format!("/api/v1/configs?space={}&name=api",workspace.id);let unauthorized=interface.test_request(Some(unauthorized_path.as_str()),Some("bad-token")).await.unwrap();assert_eq!(unauthorized.status,401);
        assert!(interface.test_request(Some("/etc/passwd"),Some(token.as_str())).await.is_err());
        assert!(interface.test_request(Some("/api/v1/configs?space=x HTTP/1.1\r\nEvil: 1"),Some(token.as_str())).await.is_err());
        assert!(interface.test_request(None,Some(token.as_str())).await.is_err());
        interface.stop().await;service.close().await;std::fs::remove_dir_all(directory).unwrap();
    }
}
