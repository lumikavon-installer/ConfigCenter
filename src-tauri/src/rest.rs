use crate::{
    application::ConfigService,
    archive,
    domain::{
        ConfigView, DeleteConfigRequest, RestInterfaceStatus, SafeError, SaveRequest,
        content_hash_bytes, new_id, redact_secret_references, valid_id, validate_name,
    },
};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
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
const WRITE_SCOPE: &str = "configs:write";
const DELETE_SCOPE: &str = "configs:delete";
const REQUEST_LIMIT: usize = 120;
const REQUEST_WINDOW: Duration = Duration::from_secs(60);
const BODY_LIMIT: usize = 1_048_576;
const TOKEN_DIRECTORY: &str = ".configcenter";
const TOKEN_FILE_NAME: &str = "token.yml";
const TOKEN_MIN_LENGTH: usize = 16;
const TOKEN_MAX_LENGTH: usize = 256;

struct RunningInterface {
    address: SocketAddr,
    shutdown: oneshot::Sender<()>,
    access_token: Zeroizing<String>,
    state: RestState,
}
pub struct RestInterface {
    running: Mutex<Option<RunningInterface>>,
    #[cfg(any(test, feature = "native-test"))]
    test_token_file: Option<PathBuf>,
}
impl RestInterface {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(None),
            #[cfg(any(test, feature = "native-test"))]
            test_token_file: None,
        }
    }
    #[cfg(any(test, feature = "native-test"))]
    pub(crate) fn with_token_file(path: PathBuf) -> Self {
        Self {
            running: Mutex::new(None),
            test_token_file: Some(path),
        }
    }
    fn token_file(&self) -> Result<PathBuf, SafeError> {
        #[cfg(any(test, feature = "native-test"))]
        if let Some(path) = self.test_token_file.as_ref() {
            return Ok(path.clone());
        }
        default_token_file()
    }
    pub fn token_file_path(&self) -> Result<String, SafeError> {
        Ok(self.token_file()?.display().to_string())
    }
    /// 返回当前生效的令牌：接口运行时以内存为准，否则读取令牌文件。
    pub async fn current_token(&self) -> Result<Zeroizing<String>, SafeError> {
        if let Some(running) = self.running.lock().await.as_ref() {
            return Ok(running.access_token.clone());
        }
        load_token_file(&self.token_file()?)?.ok_or_else(|| SafeError::new("TOKEN_MISSING"))
    }
    /// 手动（Some）或随机（None）更新令牌：先落盘，再让运行中的接口立即改用新哈希。
    pub async fn set_token(&self, token: Option<&str>) -> Result<Zeroizing<String>, SafeError> {
        let token = match token {
            Some(value) => {
                validate_token(value)?;
                Zeroizing::new(value.to_owned())
            }
            None => issue_token()?,
        };
        let token_file = self.token_file()?;
        save_token_file(&token_file, &token)?;
        let mut running = self.running.lock().await;
        if let Some(active) = running.as_mut() {
            {
                let Ok(mut hash) = active.state.token_hash.write() else {
                    return Err(SafeError::new("STORAGE_CORRUPT"));
                };
                *hash = Sha256::digest(token.as_bytes()).into();
            }
            active.access_token = token.clone();
        }
        Ok(token)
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
        let token_file = self.token_file()?;
        let token = match load_token_file(&token_file)? {
            Some(token) => token,
            None => {
                let token = issue_token()?;
                save_token_file(&token_file, &token)?;
                token
            }
        };
        #[cfg(any(test, feature = "native-test"))]
        let port = if self.test_token_file.is_some() { 0 } else { DEFAULT_REST_PORT };
        #[cfg(not(any(test, feature = "native-test")))]
        let port = DEFAULT_REST_PORT;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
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
        let state = RestState::new(service, address, &token);
        let issued = token.to_string();
        let app = router(state.clone());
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
            state,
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
fn default_token_file() -> Result<PathBuf, SafeError> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or_else(|| SafeError::new("TOKEN_UNAVAILABLE"))?;
    Ok(PathBuf::from(home).join(TOKEN_DIRECTORY).join(TOKEN_FILE_NAME))
}
fn validate_token(token: &str) -> Result<(), SafeError> {
    if !(TOKEN_MIN_LENGTH..=TOKEN_MAX_LENGTH).contains(&token.len())
        || !token.bytes().all(|byte| (0x21..=0x7E).contains(&byte))
    {
        return Err(SafeError::new("TOKEN_INVALID"));
    }
    Ok(())
}
fn load_token_file(path: &Path) -> Result<Option<Zeroizing<String>>, SafeError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SafeError::new("TOKEN_READ_FAILED")),
    };
    let documents = yaml_rust2::YamlLoader::load_from_str(&text)
        .map_err(|_| SafeError::new("TOKEN_INVALID"))?;
    let token = match documents.as_slice() {
        [yaml_rust2::Yaml::Hash(entries)] => entries.iter().find_map(|(key, value)| match (key, value) {
            (yaml_rust2::Yaml::String(key), yaml_rust2::Yaml::String(value))
                if key == "token" =>
            {
                Some(value.clone())
            }
            _ => None,
        }),
        _ => None,
    }
    .ok_or_else(|| SafeError::new("TOKEN_INVALID"))?;
    validate_token(&token)?;
    Ok(Some(Zeroizing::new(token)))
}
fn save_token_file(path: &Path, token: &str) -> Result<(), SafeError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| SafeError::new("TOKEN_WRITE_FAILED"))?;
    }
    let temporary = path.with_extension("yml.tmp");
    let body = format!("token: {token}\n");
    std::fs::write(&temporary, body).map_err(|_| SafeError::new("TOKEN_WRITE_FAILED"))?;
    std::fs::rename(&temporary, path).map_err(|_| SafeError::new("TOKEN_WRITE_FAILED"))?;
    Ok(())
}
fn base_url(address: SocketAddr) -> String {
    format!("http://127.0.0.1:{}{API_PREFIX}", address.port())
}

#[derive(Clone)]
struct RestState {
    service: ConfigService,
    host: HeaderValue,
    origin: HeaderValue,
    token_hash: Arc<RwLock<[u8; 32]>>,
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
            token_hash: Arc::new(RwLock::new(digest)),
            scopes: Arc::new([READ_SCOPE, WRITE_SCOPE, DELETE_SCOPE]),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
fn router(state: RestState) -> Router {
    // Import bodies are whole archives, so their routes carry their own limit.
    let imports = Router::new()
        .route("/api/v1/import/preview", post(import_preview))
        .route("/api/v1/import/commit", post(import_commit))
        .layer(DefaultBodyLimit::max(archive::MAX_ARCHIVE_BYTES));
    Router::new()
        .route("/api/v1/health/live", get(health_live))
        .route("/api/v1/export", get(export_configs))
        .route(
            "/api/v1/configs",
            get(read_config)
                .post(create_config)
                .patch(patch_config)
                .delete(delete_config),
        )
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .merge(imports)
        .with_state(state)
}

async fn export_configs(State(state): State<RestState>, headers: HeaderMap) -> Response {
    if let Err(response) = guard_read(&state, &headers).await {
        return response;
    }
    let stamp = match state.service.export_timestamp().await {
        Ok(stamp) => stamp,
        Err(error) => return problem_for(error, "/api/v1/export"),
    };
    match state.service.export_archive().await {
        Ok(exported) => {
            let mut response =
                no_store(StatusCode::OK, Body::from(exported.bytes).into_response());
            response.headers_mut().insert(
                HeaderName::from_static("content-type"),
                HeaderValue::from_static("application/zip"),
            );
            let file_name: String = stamp.chars().filter(char::is_ascii_digit).take(14).collect();
            if let Ok(value) = HeaderValue::from_str(&format!(
                "attachment; filename=\"configcenter-export-{file_name}.zip\""
            )) {
                response
                    .headers_mut()
                    .insert(HeaderName::from_static("content-disposition"), value);
            }
            response
        }
        Err(error) => problem_for(error, "/api/v1/export"),
    }
}

async fn import_preview(
    State(state): State<RestState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(response) =
        guard_scope(&state, &headers, WRITE_SCOPE, "令牌没有配置写入权限。").await
    {
        return response;
    }
    if body.len() > archive::MAX_ARCHIVE_BYTES {
        return archive_too_large("/api/v1/import/preview");
    }
    match state.service.preview_import(&body).await {
        Ok(plan) => no_store(
            StatusCode::OK,
            Json(json!({
                "status":"previewed",
                "sha256":plan.sha256,
                "bytes":plan.bytes,
                "spaces":plan.spaces,
                "counts":plan.counts
            }))
            .into_response(),
        ),
        Err(error) => problem_for(error, "/api/v1/import/preview"),
    }
}

async fn import_commit(
    State(state): State<RestState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(response) =
        guard_scope(&state, &headers, WRITE_SCOPE, "令牌没有配置写入权限。").await
    {
        return response;
    }
    let expected = match archive_if_match(&headers) {
        Ok(expected) => expected,
        Err(response) => return response,
    };
    if body.len() > archive::MAX_ARCHIVE_BYTES {
        return archive_too_large("/api/v1/import/commit");
    }
    if expected.is_some_and(|expected| expected != content_hash_bytes(&body)) {
        return problem(
            StatusCode::PRECONDITION_FAILED,
            "ARCHIVE_CHANGED",
            "所选文件与预检时的版本不一致，请重新预检。",
            "/api/v1/import/commit",
        );
    }
    match state.service.commit_import(&body).await {
        Ok(result) => no_store(
            StatusCode::OK,
            Json(json!({
                "status":"committed",
                "created":result.created,
                "replaced":result.replaced,
                "blocked":result.blocked,
                "spacesCreated":result.spaces_created,
                "redacted":result.redacted,
                "items":result.items
            }))
            .into_response(),
        ),
        Err(error) => problem_for(error, "/api/v1/import/commit"),
    }
}

fn archive_too_large(instance: &str) -> Response {
    problem(
        StatusCode::PAYLOAD_TOO_LARGE,
        "ARCHIVE_LIMIT",
        "压缩包超过 32 MiB 上限。",
        instance,
    )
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
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateQuery {
    space: String,
    name: String,
    format: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfigRefQuery {
    space: String,
    name: String,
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
    insert_revision_header(&mut response, &view);
    response
}

async fn create_config(
    State(state): State<RestState>,
    Query(query): Query<CreateQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(response) =
        guard_scope(&state, &headers, WRITE_SCOPE, "令牌没有配置写入权限。").await
    {
        return response;
    }
    if query.space.trim().is_empty()
        || query.name.trim().is_empty()
        || query.space.len() > 512
        || query.name.len() > 512
    {
        return invalid_params();
    }
    if body.len() > BODY_LIMIT {
        return problem(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE",
            "请求正文超过 1 MiB 上限。",
            "/api/v1/configs",
        );
    }
    let Ok(body) = String::from_utf8(body.to_vec()) else {
        return problem(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "请求正文必须是 UTF-8 文本。",
            "/api/v1/configs",
        );
    };
    let workspace_id = match resolve_workspace(&state, &query.space).await {
        Ok(Some(workspace_id)) => workspace_id,
        Ok(None) => return not_found(),
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    let (Ok(config_id), Ok(correlation_id)) = (new_id(), new_id()) else {
        return problem_for(SafeError::new("RNG_ERROR"), "/api/v1/configs");
    };
    let request = SaveRequest {
        workspace_id,
        config_id,
        name: query.name.clone(),
        format: query.format.clone(),
        body,
        expected_revision: None,
        correlation_id,
    };
    match state.service.create_config(request).await {
        Ok(view) => write_envelope(&view, StatusCode::CREATED),
        Err(error) => problem_for(error, "/api/v1/configs"),
    }
}

async fn patch_config(
    State(state): State<RestState>,
    Query(query): Query<ConfigQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(response) =
        guard_scope(&state, &headers, WRITE_SCOPE, "令牌没有配置写入权限。").await
    {
        return response;
    }
    if query.space.trim().is_empty()
        || query.name.trim().is_empty()
        || query.space.len() > 512
        || query.name.len() > 512
    {
        return invalid_params();
    }
    let expected = match if_match(&headers) {
        Ok(expected) => expected,
        Err(response) => return response,
    };
    let view = match state
        .service
        .read_config_by_space_and_name(&query.space, &query.name)
        .await
    {
        Ok(Some(view)) => view,
        Ok(None) => return not_found(),
        Err(error) if matches!(error.code.as_str(), "VALIDATION_FAILED" | "INVALID_NAME") => {
            return invalid_params();
        }
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    let body: Value = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(_) => return invalid_body(),
    };
    let patches = match parse_patches(&body) {
        Ok(patches) => patches,
        Err(_) => return invalid_body(),
    };
    let mut edited = match editable_config(&view) {
        Ok(value) => value,
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    for (path, op) in patches {
        if let Err(error) = apply_json_path(&mut edited, &path, op) {
            return problem_for(error, "/api/v1/configs");
        }
    }
    let body = match encode_config(&view.format, &edited) {
        Ok(body) => body,
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    let Ok(correlation_id) = new_id() else {
        return problem_for(SafeError::new("RNG_ERROR"), "/api/v1/configs");
    };
    let request = SaveRequest {
        workspace_id: view.workspace_id.clone(),
        config_id: view.config_id.clone(),
        name: view.name.clone(),
        format: view.format.clone(),
        body,
        expected_revision: Some(expected),
        correlation_id,
    };
    match state.service.update_config(request).await {
        Ok(view) => write_envelope(&view, StatusCode::OK),
        Err(error) => problem_for(error, "/api/v1/configs"),
    }
}

async fn delete_config(
    State(state): State<RestState>,
    Query(query): Query<ConfigRefQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) =
        guard_scope(&state, &headers, DELETE_SCOPE, "令牌没有配置删除权限。").await
    {
        return response;
    }
    if query.space.trim().is_empty()
        || query.name.trim().is_empty()
        || query.space.len() > 512
        || query.name.len() > 512
    {
        return invalid_params();
    }
    let expected = match if_match(&headers) {
        Ok(expected) => expected,
        Err(response) => return response,
    };
    let view = match state
        .service
        .read_config_by_space_and_name(&query.space, &query.name)
        .await
    {
        Ok(Some(view)) => view,
        Ok(None) => return not_found(),
        Err(error) if matches!(error.code.as_str(), "VALIDATION_FAILED" | "INVALID_NAME") => {
            return invalid_params();
        }
        Err(error) => return problem_for(error, "/api/v1/configs"),
    };
    match state
        .service
        .delete_config(DeleteConfigRequest {
            workspace_id: view.workspace_id.clone(),
            config_id: view.config_id.clone(),
            expected_revision: expected,
        })
        .await
    {
        Ok(()) => no_store(
            StatusCode::OK,
            Json(json!({"status":"deleted","name":view.name,"format":view.format})).into_response(),
        ),
        Err(error) => problem_for(error, "/api/v1/configs"),
    }
}

fn invalid_params() -> Response {
    problem(
        StatusCode::BAD_REQUEST,
        "INVALID_REQUEST",
        "请求参数无效。",
        "/api/v1/configs",
    )
}
fn invalid_body() -> Response {
    problem(
        StatusCode::BAD_REQUEST,
        "INVALID_REQUEST",
        "请求正文不是有效的修改指令。",
        "/api/v1/configs",
    )
}
fn not_found() -> Response {
    problem(
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
        "未找到目标资源。",
        "/api/v1/configs",
    )
}
fn if_match(headers: &HeaderMap) -> Result<String, Response> {
    let invalid = || {
        problem(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "缺少或无效的 If-Match 修订标识。",
            "/api/v1/configs",
        )
    };
    let values: Vec<_> = headers.get_all("if-match").iter().collect();
    let raw = match values.as_slice() {
        [value] => value.to_str().ok(),
        _ => None,
    };
    let Some(raw) = raw else {
        return Err(invalid());
    };
    if raw.starts_with("W/") {
        return Err(invalid());
    }
    let value = raw
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(raw);
    if !valid_id(value) {
        return Err(invalid());
    }
    Ok(value.to_owned())
}
fn archive_if_match(headers: &HeaderMap) -> Result<Option<String>, Response> {
    let values: Vec<_> = headers.get_all("if-match").iter().collect();
    if values.is_empty() {
        return Ok(None);
    }
    let invalid = || {
        problem(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "If-Match 必须是导出包的 sha256（64 位小写十六进制）。",
            "/api/v1/import/commit",
        )
    };
    let raw = match values.as_slice() {
        [value] => value.to_str().ok(),
        _ => None,
    };
    let Some(raw) = raw else {
        return Err(invalid());
    };
    if raw.starts_with("W/") {
        return Err(invalid());
    }
    let value = raw
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(raw);
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(invalid());
    }
    Ok(Some(value.to_owned()))
}
fn insert_revision_header(response: &mut Response, view: &ConfigView) {
    if let Ok(value) = HeaderValue::from_str(&view.revision_id) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("x-revision-id"), value);
    }
}
fn write_envelope(view: &ConfigView, status: StatusCode) -> Response {
    let etag = format!("\"{}\"", view.body_hash);
    let mut response = no_store(
        status,
        Json(json!({"status":"committed","name":view.name,"format":view.format,"revisionId":view.revision_id,"bodyHash":view.body_hash})).into_response(),
    );
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("etag"), value);
    }
    insert_revision_header(&mut response, view);
    response
}
async fn resolve_workspace(state: &RestState, space: &str) -> Result<Option<String>, SafeError> {
    let workspaces = state.service.list_workspaces().await?;
    if valid_id(space) {
        return Ok(workspaces
            .into_iter()
            .find(|workspace| workspace.id == space)
            .map(|workspace| workspace.id));
    }
    let name = validate_name(space)?;
    Ok(workspaces
        .into_iter()
        .find(|workspace| workspace.name == name)
        .map(|workspace| workspace.id))
}
fn editable_config(view: &ConfigView) -> Result<Value, SafeError> {
    if view.format == "json" {
        serde_json::from_str(&view.body).map_err(|_| SafeError::new("STORAGE_CORRUPT"))
    } else if view.format == "yaml" {
        let documents = yaml_rust2::YamlLoader::load_from_str(&view.body)
            .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
        if documents.len() != 1 {
            return Err(SafeError::new("STORAGE_CORRUPT"));
        }
        yaml_to_json(&documents[0])
    } else {
        Err(SafeError::new("STORAGE_CORRUPT"))
    }
}
fn encode_config(format: &str, value: &Value) -> Result<String, SafeError> {
    match format {
        "json" => serde_json::to_string_pretty(value).map_err(|_| SafeError::new("STORAGE_CORRUPT")),
        "yaml" => {
            let mut output = String::new();
            yaml_rust2::emitter::YamlEmitter::new(&mut output)
                .dump(&json_to_yaml(value))
                .map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
            Ok(output)
        }
        _ => Err(SafeError::new("JSONPATH_UNSUPPORTED_FORMAT")),
    }
}
fn json_to_yaml(value: &Value) -> yaml_rust2::Yaml {
    use yaml_rust2::Yaml as YamlValue;
    match value {
        Value::Null => YamlValue::Null,
        Value::Bool(flag) => YamlValue::Boolean(*flag),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                YamlValue::Integer(integer)
            } else if let Some(real) = number.as_f64() {
                YamlValue::Real(real.to_string())
            } else {
                YamlValue::String(number.to_string())
            }
        }
        Value::String(text) => YamlValue::String(text.clone()),
        Value::Array(items) => YamlValue::Array(items.iter().map(json_to_yaml).collect()),
        Value::Object(entries) => YamlValue::Hash(
            entries
                .iter()
                .map(|(key, value)| (YamlValue::String(key.clone()), json_to_yaml(value)))
                .collect(),
        ),
    }
}
#[derive(Debug)]
enum PatchOp {
    Set(Value),
    Remove,
}
fn parse_patches(body: &Value) -> Result<Vec<(String, PatchOp)>, SafeError> {
    let invalid = || SafeError::new("INVALID_REQUEST");
    let object = body.as_object().ok_or_else(invalid)?;
    if let Some(patches) = object.get("patches") {
        if object.len() != 1 {
            return Err(invalid());
        }
        let patches = patches
            .as_array()
            .filter(|patches| !patches.is_empty())
            .ok_or_else(invalid)?;
        return patches.iter().map(parse_patch_operation).collect();
    }
    Ok(vec![parse_patch_operation(body)?])
}
fn parse_patch_operation(value: &Value) -> Result<(String, PatchOp), SafeError> {
    let invalid = || SafeError::new("INVALID_REQUEST");
    let object = value.as_object().ok_or_else(invalid)?;
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "jsonPath" | "value" | "op"))
    {
        return Err(invalid());
    }
    let path = object
        .get("jsonPath")
        .and_then(Value::as_str)
        .ok_or_else(invalid)?
        .to_owned();
    let has_value = object.contains_key("value");
    match (object.get("op").and_then(Value::as_str), has_value) {
        (None, true) | (Some("set"), true) => Ok((
            path,
            PatchOp::Set(object.get("value").cloned().ok_or_else(invalid)?),
        )),
        (Some("remove"), false) => Ok((path, PatchOp::Remove)),
        _ => Err(invalid()),
    }
}
fn apply_json_path(root: &mut Value, path: &str, op: PatchOp) -> Result<(), SafeError> {
    let segments = parse_json_path(path)?;
    let Some((last, parents)) = segments.split_last() else {
        return Err(SafeError::new("JSONPATH_INVALID"));
    };
    let mut current = root;
    for segment in parents {
        current = match segment {
            Segment::Key(key) => current.as_object_mut().and_then(|object| object.get_mut(key)),
            Segment::Index(index) => current
                .as_array_mut()
                .and_then(|array| array.get_mut(*index)),
        }
        .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND"))?;
    }
    match (last, op) {
        (Segment::Key(key), PatchOp::Set(value)) => {
            let object = current
                .as_object_mut()
                .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND"))?;
            object.insert(key.clone(), value);
            Ok(())
        }
        (Segment::Key(key), PatchOp::Remove) => current
            .as_object_mut()
            .and_then(|object| object.remove(key))
            .map(|_| ())
            .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND")),
        (Segment::Index(index), PatchOp::Set(value)) => {
            let slot = current
                .as_array_mut()
                .and_then(|array| array.get_mut(*index))
                .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND"))?;
            *slot = value;
            Ok(())
        }
        (Segment::Index(index), PatchOp::Remove) => {
            let array = current
                .as_array_mut()
                .ok_or_else(|| SafeError::new("JSONPATH_NOT_FOUND"))?;
            if *index >= array.len() {
                return Err(SafeError::new("JSONPATH_NOT_FOUND"));
            }
            array.remove(*index);
            Ok(())
        }
    }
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
    guard_scope(state, headers, READ_SCOPE, "令牌没有配置读取权限。").await
}
async fn guard_scope(
    state: &RestState,
    headers: &HeaderMap,
    scope: &'static str,
    denied_title: &'static str,
) -> Result<(), Response> {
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
    let expected = state
        .token_hash
        .read()
        .map(|hash| *hash)
        .unwrap_or([0_u8; 32]);
    if !bool::from(digest.ct_eq(&expected)) {
        return Err(problem(
            StatusCode::UNAUTHORIZED,
            "AUTH_REQUIRED",
            "需要有效的本机访问令牌。",
            "/api/v1",
        ));
    }
    if !state.scopes.contains(&scope) {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "SCOPE_DENIED",
            denied_title,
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
        "NOT_FOUND" | "JSONPATH_NOT_FOUND" => StatusCode::NOT_FOUND,
        "NAME_CONFLICT" | "WORKSPACE_NAME_CONFLICT" | "WORKSPACE_NOT_EMPTY" | "SECRET_BOUNDARY"
        | "OPERATION_REUSED" => StatusCode::CONFLICT,
        "REVISION_CONFLICT" | "ARCHIVE_CHANGED" | "ARCHIVE_STALE" => {
            StatusCode::PRECONDITION_FAILED
        }
        "INVALID_NAME" | "VALIDATION_FAILED" | "INVALID_YAML" | "YAML_LIMIT" | "JSON_LIMIT"
        | "JSONPATH_INVALID" | "JSONPATH_UNSUPPORTED_FORMAT" | "UNSUPPORTED" | "ARCHIVE_INVALID"
        | "ARCHIVE_INTEGRITY" | "ARCHIVE_REFERENCE" | "ARCHIVE_READ_FAILED"
        | "WORKSPACE_NOT_FOUND" => StatusCode::BAD_REQUEST,
        "PAYLOAD_TOO_LARGE" | "ARCHIVE_LIMIT" => StatusCode::PAYLOAD_TOO_LARGE,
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
    // The interface binds a fixed loopback port; serialize live-interface tests in this binary.
    static INTERFACE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    async fn http_request(
        host: &str,
        token: &str,
        method: &str,
        target: &str,
        body: &str,
    ) -> (u16, String) {
        http_request_with(host, token, method, target, "", body).await
    }
    async fn http_request_with(
        host: &str,
        token: &str,
        method: &str,
        target: &str,
        extra: &str,
        body: &str,
    ) -> (u16, String) {
        let mut stream = TcpStream::connect(host).await.unwrap();
        let request = format!(
            "{method} {target} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8(raw).unwrap();
        let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, text)
    }
    fn response_body(text: &str) -> &str {
        text.splitn(2, "\r\n\r\n").nth(1).unwrap_or("")
    }
    fn response_revision(text: &str) -> String {
        serde_json::from_str::<Value>(response_body(text)).unwrap()["revisionId"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    // The previous test may not have dropped its listener yet; retry the fixed loopback port.
    async fn start_interface(
        service: ConfigService,
        token_file: std::path::PathBuf,
    ) -> (RestInterface, RestInterfaceStatus) {
        let interface = RestInterface::with_token_file(token_file);
        for _ in 0..40 {
            match interface.start(service.clone()).await {
                Ok(status) => return (interface, status),
                Err(error) if error.code == "REST_PORT_OCCUPIED" => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(error) => panic!("REST interface start failed: {}", error.code),
            }
        }
        panic!("REST interface port stayed occupied");
    }
    #[test]
    fn token_file_round_trips_and_rejects_invalid_values() {
        let directory = std::env::temp_dir().join(format!(
            "configcenter-token-{}",
            crate::domain::new_id().unwrap()
        ));
        let path = directory.join("token.yml");
        let token = "ccr_0123456789abcdef0123456789abcdef";
        save_token_file(&path, token).unwrap();
        assert_eq!(load_token_file(&path).unwrap().unwrap().as_str(), token);
        std::fs::write(&path, "token: short\n").unwrap();
        assert_eq!(load_token_file(&path).unwrap_err().code, "TOKEN_INVALID");
        std::fs::write(&path, "other: value\n").unwrap();
        assert_eq!(load_token_file(&path).unwrap_err().code, "TOKEN_INVALID");
        std::fs::write(&path, "token: [1, 2]\n").unwrap();
        assert_eq!(load_token_file(&path).unwrap_err().code, "TOKEN_INVALID");
        assert!(load_token_file(&directory.join("missing.yml")).unwrap().is_none());
        for invalid in ["", "short", "with space 0123456789", &"a".repeat(257)] {
            assert_eq!(validate_token(invalid).unwrap_err().code, "TOKEN_INVALID");
        }
        assert!(validate_token(token).is_ok());
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[tokio::test]
    async fn running_interface_reuses_and_rotates_the_persisted_token() {
        let _serial = INTERFACE_LOCK.lock().unwrap();
        let directory = std::env::temp_dir().join(format!(
            "configcenter-rest-token-{}",
            crate::domain::new_id().unwrap()
        ));
        let service = ConfigService::open(&directory.join("store.sqlite"))
            .await
            .unwrap();
        let workspace = service.list_workspaces().await.unwrap().remove(0);
        let token_file = directory.join("token.yml");
        let persisted = "manual-token-0123456789abcdef";
        save_token_file(&token_file, persisted).unwrap();
        let (interface, status) = start_interface(service.clone(), token_file.clone()).await;
        assert_eq!(status.access_token.as_deref(), Some(persisted));
        let base = status.base_url.unwrap();
        let host = base
            .strip_prefix("http://")
            .unwrap()
            .strip_suffix(API_PREFIX)
            .unwrap()
            .to_owned();
        let read_target = format!("{API_PREFIX}/configs?space={}&name=missing", workspace.id);
        let (code, _) = http_request(&host, persisted, "GET", &read_target, "").await;
        assert_eq!(code, 404);
        let rotated = "rotated-token-0123456789abcdef";
        let issued = interface.set_token(Some(rotated)).await.unwrap();
        assert_eq!(issued.as_str(), rotated);
        assert_eq!(&*load_token_file(&token_file).unwrap().unwrap(), rotated);
        let (code, _) = http_request(&host, persisted, "GET", &read_target, "").await;
        assert_eq!(code, 401);
        let (code, _) = http_request(&host, rotated, "GET", &read_target, "").await;
        assert_eq!(code, 404);
        let random = interface.set_token(None).await.unwrap();
        assert!(random.starts_with("ccr_"));
        assert_eq!(&*load_token_file(&token_file).unwrap().unwrap(), &*random);
        assert_eq!(interface.current_token().await.unwrap().as_str(), &*random);
        interface.stop().await;
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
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
        let _serial = INTERFACE_LOCK.lock().unwrap();
        let directory=std::env::temp_dir().join(format!("configcenter-rest-{}",crate::domain::new_id().unwrap()));let path=directory.join("store.sqlite");let service=ConfigService::open(&path).await.unwrap();let workspace=service.list_workspaces().await.unwrap().remove(0);
        let saved=service.create_config(crate::domain::SaveRequest{workspace_id:workspace.id.clone(),config_id:crate::domain::new_id().unwrap(),name:"api".into(),format:"json".into(),body:r#"{"app":{"database":{"host":"127.0.0.1"}}}"#.into(),expected_revision:None,correlation_id:crate::domain::new_id().unwrap()}).await.unwrap();
        assert_eq!(service.read_config_by_space_and_name(&workspace.id,"api").await.unwrap().unwrap().config_id,saved.config_id);
        assert_eq!(service.read_config_by_space_and_name(&workspace.name,"api").await.unwrap().unwrap().config_id,saved.config_id);
        assert!(service.read_config_by_space_and_name(&workspace.id,"missing").await.unwrap().is_none());
        assert!(service.read_config_by_space_and_name(&workspace.id,"").await.is_err());
        let (interface,status)=start_interface(service.clone(),directory.join("token.yml")).await;let token=status.access_token.unwrap();let base=status.base_url.unwrap();let host=base.strip_prefix("http://").unwrap().strip_suffix(API_PREFIX).unwrap();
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
    #[test]
    fn json_path_patch_updates_objects_and_arrays_in_memory() {
        let mut root: Value = serde_json::from_str(
            r#"{"app":{"database":{"host":"127.0.0.1"},"hosts":["a","b"]}}"#,
        )
        .unwrap();
        apply_json_path(
            &mut root,
            "app:database:host",
            PatchOp::Set(json!("10.0.0.1")),
        )
        .unwrap();
        assert_eq!(root["app"]["database"]["host"], json!("10.0.0.1"));
        apply_json_path(&mut root, "app:database:port", PatchOp::Set(json!(5432))).unwrap();
        assert_eq!(root["app"]["database"]["port"], json!(5432));
        apply_json_path(&mut root, "app:hosts:0", PatchOp::Set(json!("c"))).unwrap();
        assert_eq!(root["app"]["hosts"], json!(["c", "b"]));
        apply_json_path(&mut root, "app:database:host", PatchOp::Remove).unwrap();
        assert!(root["app"]["database"].get("host").is_none());
        apply_json_path(&mut root, "app:hosts:0", PatchOp::Remove).unwrap();
        assert_eq!(root["app"]["hosts"], json!(["b"]));
        for (path, op) in [
            ("app:missing:leaf", PatchOp::Set(json!(1))),
            ("app:database:host", PatchOp::Remove),
            ("app:database:host:leaf", PatchOp::Remove),
            ("app:hosts:9", PatchOp::Set(json!("x"))),
            ("app:hosts:9", PatchOp::Remove),
        ] {
            assert_eq!(
                apply_json_path(&mut root, path, op).unwrap_err().code,
                "JSONPATH_NOT_FOUND"
            );
        }
    }
    #[test]
    fn yaml_patch_round_trips_through_the_emitter() {
        let mut value =
            editable_config(&yaml_view("app:\n  database:\n    host: 127.0.0.1\n")).unwrap();
        apply_json_path(
            &mut value,
            "app:database:host",
            PatchOp::Set(json!("10.0.0.1")),
        )
        .unwrap();
        apply_json_path(&mut value, "app:database:port", PatchOp::Set(json!(5432))).unwrap();
        let body = encode_config("yaml", &value).unwrap();
        assert_eq!(
            yaml_rust2::YamlLoader::load_from_str(&body).unwrap().len(),
            1
        );
        let reparsed = editable_config(&yaml_view(&body)).unwrap();
        assert_eq!(reparsed["app"]["database"]["host"], json!("10.0.0.1"));
        assert_eq!(reparsed["app"]["database"]["port"], json!(5432));
    }
    #[test]
    fn patch_operation_shapes_reject_ambiguous_or_empty_instructions() {
        assert!(matches!(
            parse_patches(&json!({"jsonPath": "app:host", "value": 1})).unwrap().as_slice(),
            [(_path, PatchOp::Set(_))]
        ));
        assert!(matches!(
            parse_patches(&json!({"jsonPath": "app:host", "op": "remove"})).unwrap().as_slice(),
            [(_path, PatchOp::Remove)]
        ));
        assert_eq!(
            parse_patches(&json!({"patches": []})).unwrap_err().code,
            "INVALID_REQUEST"
        );
        for body in [
            json!({}),
            json!({"jsonPath": "app:host"}),
            json!({"jsonPath": "app:host", "value": 1, "op": "remove"}),
            json!({"jsonPath": "app:host", "op": "insert", "value": 1}),
            json!({"jsonPath": "app:host", "value": 1, "extra": true}),
            json!({"patches": [{"op": "remove"}]}),
        ] {
            assert_eq!(parse_patches(&body).unwrap_err().code, "INVALID_REQUEST");
        }
    }
    #[tokio::test]
    async fn loopback_http_writer_creates_patches_and_soft_deletes_configs() {
        let _serial = INTERFACE_LOCK.lock().unwrap();
        let directory = std::env::temp_dir().join(format!(
            "configcenter-rest-write-{}",
            crate::domain::new_id().unwrap()
        ));
        let path = directory.join("store.sqlite");
        let service = ConfigService::open(&path).await.unwrap();
        let workspace = service.list_workspaces().await.unwrap().remove(0);
        let (interface, status) = start_interface(service.clone(), directory.join("token.yml")).await;
        let token = status.access_token.unwrap();
        let base = status.base_url.unwrap();
        let host = base
            .strip_prefix("http://")
            .unwrap()
            .strip_suffix(API_PREFIX)
            .unwrap();
        let config_target = format!("{API_PREFIX}/configs?space={}&name=api", workspace.id);
        let create_target = format!(
            "{API_PREFIX}/configs?space={}&name=api&format=json",
            workspace.id
        );

        let (status, text) = http_request(
            host,
            &token,
            "POST",
            &create_target,
            r#"{"app":{"database":{"host":"127.0.0.1"}}}"#,
        )
        .await;
        assert_eq!(status, 201);
        let head = text.split("\r\n\r\n").next().unwrap();
        assert!(head.contains("x-revision-id: "));
        assert!(head.contains("etag: \""));
        assert!(head.contains("cache-control: no-store"));
        let stale = response_revision(&text);

        let (status, text) = http_request(host, &token, "GET", &config_target, "").await;
        assert_eq!(status, 200);
        assert!(text.split("\r\n\r\n").next().unwrap().contains("x-revision-id: "));

        let (status, text) = http_request_with(
            host,
            &token,
            "PATCH",
            &config_target,
            &format!("If-Match: \"{stale}\"\r\nContent-Type: application/json\r\n"),
            r#"{"jsonPath":"app:database:host","value":"10.0.0.1"}"#,
        )
        .await;
        assert_eq!(status, 200);
        assert!(text.split("\r\n\r\n").next().unwrap().contains("etag: \""));
        let revision = response_revision(&text);
        assert_ne!(revision, stale);

        let (status, text) = http_request(host, &token, "GET", &config_target, "").await;
        assert_eq!(status, 200);
        assert!(response_body(&text).contains(r#""host":"10.0.0.1""#));

        let (status, text) = http_request_with(
            host,
            &token,
            "PATCH",
            &config_target,
            &format!("If-Match: \"{revision}\"\r\n"),
            r#"{"jsonPath":"app:database:host","op":"remove"}"#,
        )
        .await;
        assert_eq!(status, 200);
        let revision = response_revision(&text);

        let (status, _) = http_request_with(
            host,
            &token,
            "PATCH",
            &config_target,
            &format!("If-Match: \"{stale}\"\r\n"),
            r#"{"jsonPath":"app:database:host","value":"x"}"#,
        )
        .await;
        assert_eq!(status, 412);

        let (status, _) = http_request(
            host,
            &token,
            "PATCH",
            &config_target,
            r#"{"jsonPath":"app:database:host","value":"x"}"#,
        )
        .await;
        assert_eq!(status, 400);

        let (status, _) = http_request_with(
            host,
            &token,
            "PATCH",
            &config_target,
            &format!("If-Match: \"{revision}\"\r\n"),
            r#"{"jsonPath":"app:missing:leaf","value":1}"#,
        )
        .await;
        assert_eq!(status, 404);

        let (status, _) = http_request(host, &token, "DELETE", &config_target, "").await;
        assert_eq!(status, 400);

        let (status, _) = http_request_with(
            host,
            &token,
            "DELETE",
            &config_target,
            &format!("If-Match: \"{stale}\"\r\n"),
            "",
        )
        .await;
        assert_eq!(status, 412);

        let (status, text) = http_request_with(
            host,
            &token,
            "DELETE",
            &config_target,
            &format!("If-Match: \"{revision}\"\r\n"),
            "",
        )
        .await;
        assert_eq!(status, 200);
        assert!(response_body(&text).contains(r#""status":"deleted""#));

        let (status, _) = http_request(host, &token, "GET", &config_target, "").await;
        assert_eq!(status, 404);

        let (status, text) = http_request(host, &token, "POST", &create_target, r#"{"app":{}}"#).await;
        assert_eq!(status, 201);
        let _recreated = response_revision(&text);

        let yaml_target = format!(
            "{API_PREFIX}/configs?space={}&name=api-yaml",
            workspace.id
        );
        let yaml_create = format!(
            "{API_PREFIX}/configs?space={}&name=api-yaml&format=yaml",
            workspace.id
        );
        let (status, text) = http_request(
            host,
            &token,
            "POST",
            &yaml_create,
            "app:\n  database:\n    host: 127.0.0.1\n",
        )
        .await;
        assert_eq!(status, 201);
        let yaml_revision = response_revision(&text);
        let (status, _) = http_request_with(
            host,
            &token,
            "PATCH",
            &yaml_target,
            &format!("If-Match: \"{yaml_revision}\"\r\n"),
            r#"{"jsonPath":"app:database:host","value":"10.0.0.2"}"#,
        )
        .await;
        assert_eq!(status, 200);
        let (status, text) = http_request(host, &token, "GET", &yaml_target, "").await;
        assert_eq!(status, 200);
        assert!(response_body(&text).contains(r#""host":"10.0.0.2""#));

        interface.stop().await;
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    async fn http_call_bytes(
        host: &str,
        token: &str,
        method: &str,
        target: &str,
        extra: &str,
        body: &[u8],
    ) -> (u16, String, Vec<u8>) {
        let mut stream = TcpStream::connect(host).await.unwrap();
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let mut raw = Vec::new();
        if body.is_empty() {
            stream.write_all(head.as_bytes()).await.unwrap();
        } else {
            let mut request = std::mem::take(&mut head).into_bytes();
            request.extend_from_slice(body);
            stream.write_all(&request).await.unwrap();
        }
        stream.read_to_end(&mut raw).await.unwrap();
        let split = raw
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap();
        let text = String::from_utf8_lossy(&raw[..split]).into_owned();
        let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, text, raw[split + 4..].to_vec())
    }

    #[tokio::test]
    async fn loopback_archive_endpoints_export_preview_and_commit_an_import() {
        let _serial = INTERFACE_LOCK.lock().unwrap();
        let directory = std::env::temp_dir().join(format!(
            "configcenter-rest-archive-{}",
            crate::domain::new_id().unwrap()
        ));
        let service = ConfigService::open(&directory.join("store.sqlite"))
            .await
            .unwrap();
        let workspace = service.list_workspaces().await.unwrap().remove(0);
        let (interface, status) =
            start_interface(service.clone(), directory.join("token.yml")).await;
        let token = status.access_token.unwrap();
        let host = status
            .base_url
            .unwrap()
            .strip_prefix("http://")
            .unwrap()
            .strip_suffix(API_PREFIX)
            .unwrap()
            .to_owned();
        let create = format!(
            "{API_PREFIX}/configs?space={}&name=api&format=json",
            workspace.id
        );
        let (status, _, _) = http_call_bytes(
            &host,
            &token,
            "POST",
            &create,
            "",
            br#"{"app":{"database":{"host":"127.0.0.1"}}}"#,
        )
        .await;
        assert_eq!(status, 201);

        let (status, head, archive) =
            http_call_bytes(&host, &token, "GET", &format!("{API_PREFIX}/export"), "", &[]).await;
        assert_eq!(status, 200);
        assert!(head.to_lowercase().contains("content-type: application/zip"));
        assert!(head.to_lowercase().contains("content-disposition: attachment"));
        assert!(head.to_lowercase().contains("cache-control: no-store"));
        assert_eq!(&archive[..2], b"PK");
        let sha256 = content_hash_bytes(&archive);

        let preview_target = format!("{API_PREFIX}/import/preview");
        let (status, _, body) = http_call_bytes(
            &host,
            &token,
            "POST",
            &preview_target,
            "Content-Type: application/zip\r\n",
            &archive,
        )
        .await;
        assert_eq!(status, 200);
        let preview: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(preview["status"], json!("previewed"));
        assert_eq!(preview["counts"]["replaced"], json!(1));
        assert_eq!(preview["sha256"], json!(sha256));

        let commit_target = format!("{API_PREFIX}/import/commit");
        let (status, _, body) = http_call_bytes(
            &host,
            &token,
            "POST",
            &commit_target,
            &format!("Content-Type: application/zip\r\nIf-Match: \"{sha256}\"\r\n"),
            &archive,
        )
        .await;
        assert_eq!(status, 200);
        let committed: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(committed["status"], json!("committed"));
        assert_eq!(committed["replaced"], json!(1));
        assert_eq!(committed["created"], json!(0));

        let (status, _, body) = http_call_bytes(
            &host,
            &token,
            "POST",
            &commit_target,
            "Content-Type: application/zip\r\nIf-Match: \"0000000000000000000000000000000000000000000000000000000000000000\"\r\n",
            &archive,
        )
        .await;
        assert_eq!(status, 412);
        assert!(
            String::from_utf8_lossy(&body).contains("ARCHIVE_CHANGED"),
            "stale hash must be rejected before writing"
        );

        // The import routes carry their own 32 MiB limit, above the 2 MiB default.
        let oversized = vec![0_u8; 3 * 1024 * 1024];
        let (status, _, body) = http_call_bytes(
            &host,
            &token,
            "POST",
            &preview_target,
            "Content-Type: application/zip\r\n",
            &oversized,
        )
        .await;
        assert_eq!(status, 400);
        assert!(String::from_utf8_lossy(&body).contains("ARCHIVE_INVALID"));

        let mut denied = TcpStream::connect(&host).await.unwrap();
        denied
            .write_all(
                format!(
                    "GET {API_PREFIX}/export HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut raw = Vec::new();
        denied.read_to_end(&mut raw).await.unwrap();
        assert!(String::from_utf8_lossy(&raw).starts_with("HTTP/1.1 401"));

        interface.stop().await;
        service.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}
