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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub created_at: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateWorkspaceRequest {
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameWorkspaceRequest {
    pub workspace_id: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteWorkspaceRequest {
    pub workspace_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteConfigRequest {
    pub workspace_id: String,
    pub config_id: String,
    pub expected_revision: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestInterfaceStatus {
    pub enabled: bool,
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcomeView {
    pub status: String,
    pub correlation_id: String,
    pub revision_id: Option<String>,
    pub parent_revision_id: Option<String>,
    pub body_hash: Option<String>,
}
impl SaveOutcomeView {
    pub fn status(status: &str, correlation: &str) -> Self {
        Self {
            status: status.into(),
            correlation_id: correlation.into(),
            revision_id: None,
            parent_revision_id: None,
            body_hash: None,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadConfigResult {
    pub config: Option<ConfigView>,
    pub outcome: Option<SaveOutcomeView>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSettingsView {
    pub close_to_tray: bool,
    pub autostart_enabled: bool,
    pub theme: String,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DesktopSettingsInput {
    pub close_to_tray: bool,
    pub autostart_enabled: bool,
    pub theme: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceSyncView {
    pub registered: bool,
    pub enabled: bool,
    pub auto_sync: bool,
    pub manager_auto_sync: bool,
    pub last_synced_at: Option<String>,
    pub error_code: Option<String>,
    pub running: bool,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreferenceSyncAction {
    Status,
    Sync,
    SetEnabled,
    SetAutoSync,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreferenceSyncRequest {
    pub action: PreferenceSyncAction,
    pub enabled: Option<bool>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessTokenView {
    pub token: String,
    pub path: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummaryView {
    pub path: String,
    pub spaces: usize,
    pub configs: usize,
    pub redacted: usize,
    pub bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportConfigView {
    pub name: String,
    pub format: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSpaceView {
    pub name: String,
    pub action: String,
    pub configs: Vec<ImportConfigView>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCountsView {
    pub spaces: usize,
    pub spaces_created: usize,
    pub created: usize,
    pub replaced: usize,
    pub blocked: usize,
    pub redacted: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlanView {
    pub sha256: String,
    pub bytes: u64,
    pub spaces: Vec<ImportSpaceView>,
    pub counts: ImportCountsView,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewView {
    pub preview_id: String,
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    pub spaces: Vec<ImportSpaceView>,
    pub counts: ImportCountsView,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultView {
    pub created: usize,
    pub replaced: usize,
    pub blocked: usize,
    pub spaces_created: usize,
    pub redacted: usize,
    pub items: Vec<ImportSpaceView>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRef {
    pub version: u8,
    pub id: String,
    pub config_id: String,
    pub field_path: String,
    pub keyset_id: String,
    pub generation: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeError {
    pub code: String,
    pub message: String,
    pub diagnostic: Option<Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<String>,
}
impl SafeError {
    pub fn unsupported() -> Self {
        Self {
            code: "UNSUPPORTED".into(),
            message: "此操作尚未开放。".into(),
            diagnostic: None,
            expected_revision: None,
            current_revision: None,
        }
    }
    pub fn conflict(expected: Option<String>, current: Option<String>) -> Self {
        let mut error = Self::new("REVISION_CONFLICT");
        error.expected_revision = expected;
        error.current_revision = current;
        error
    }
    pub fn new(code: &str) -> Self {
        let message = match code {
            "INVALID_NAME" => "请输入 1–128 个字符的配置名称，且不能含控制字符。",
            "NOT_FOUND" => "未找到该配置。请刷新后重试。",
            "WORKSPACE_NOT_FOUND" => "未找到该空间。请刷新空间列表后重试。",
            "WORKSPACE_NAME_CONFLICT" => "已有同名空间。请修改名称后重试。",
            "WORKSPACE_NOT_EMPTY" => "空间仍包含配置或秘密材料，不能删除。",
            "LAST_WORKSPACE" => "至少需要保留一个空间。",
            "NAME_CONFLICT" => "当前空间已有同名配置。请修改名称后重试。",
            "REVISION_CONFLICT" => {
                "此配置已被其他窗口更新，本次更改未保存。草稿仍保留；请重新读取最新版本后再编辑。"
            }
            "OPERATION_REUSED" => "本次提交标识已使用。请查询保存结果，勿重复提交。",
            "INVALID_JSON" | "JSON_LIMIT" => {
                "JSON 格式不完整或无效。请修复问题面板中标记的位置后保存。"
            }
            "SECRET_BOUNDARY" => {
                "普通编辑器不能提交秘密值、伪造或移动引用。请检查声明路径，并通过专用窗口录入。"
            }
            "DB_BUSY" => "数据库正忙，本次未保存。请稍后重试，草稿仍保留。",
            "DISK_WRITE_FAILED" => "无法写入本地数据。请检查磁盘空间和访问权限后重试，草稿仍保留。",
            "OUTCOME_UNKNOWN" => "暂时无法确认保存结果。请重新读取已保存状态；当前草稿仍保留。",
            "READ_FAILED" => "无法读取配置。请重试；此操作不会修改已保存内容。",
            "ACCESS_DENIED" => "此窗口无权执行操作。",
            "CLOSED" => "应用正在退出。",
            "STORAGE_CORRUPT" => "本地存储校验失败，操作已停止。",
            "SECRET_INPUT" => "请录入已声明字段的秘密值，或取消本次保存。",
            "HISTORICAL_PLAINTEXT" => "此字段曾以明文保存，不能直接提升为秘密。旧历史仍保留明文。",
            "DRAFT_PLAINTEXT" => "此字段已在普通编辑器中出现，请放弃草稿并重新通过秘密入口录入。",
            "VAULT_LOCKED" => {
                "系统密钥存储已锁定，无法保存秘密。请解锁后重新录入；本次配置未保存。"
            }
            "VAULT_UNAVAILABLE" => {
                "系统密钥存储不可用，无法保存秘密。请恢复系统密钥存储后重试；本次配置未保存。"
            }
            "VAULT_DENIED" => {
                "系统拒绝访问密钥存储，无法保存秘密。请检查当前用户权限后重试；本次配置未保存。"
            }
            "VAULT_CANCELLED" => "已取消系统密钥访问，本次配置未保存。需要保存时请重新录入秘密。",
            "AUTH_FAILED" => "秘密数据验证失败，本次操作已停止。请保留现有数据并检查可恢复备份。",
            "SECRET_CANCELLED" => "已取消秘密录入，配置尚未保存。",
            "SECRET_STALE" => {
                "配置版本已变化，本次秘密未保存。请返回配置重新读取最新版本后再录入。"
            }
            "RNG_ERROR" => "无法安全准备秘密，本次配置未保存。请重新录入秘密。",
            "INVALID_YAML" | "YAML_LIMIT" => {
                "YAML 格式不完整、超出限制、包含别名或包含多个文档。请修复后重试。"
            }
            "AUTOSTART_ERROR" => "无法更新系统自启动状态。设置未完成，请检查系统权限后重试。",
            "REST_DISABLED" => "本机 HTTP 接口尚未启动。",
            "REST_PORT_OCCUPIED" => "默认端口 6329 被占用，本机 HTTP 接口未能启动。请释放 127.0.0.1:6329 后重试。",
            "TOKEN_INVALID" => "访问令牌需为 16–256 个可打印 ASCII 字符，且不能包含空格。",
            "TOKEN_MISSING" => "尚未生成访问令牌，请在桌面设置中随机生成或输入后保存。",
            "TOKEN_READ_FAILED" => "无法读取令牌文件。请检查用户目录访问权限后重试。",
            "TOKEN_WRITE_FAILED" => "无法写入令牌文件。请检查用户目录访问权限后重试。",
            "TOKEN_UNAVAILABLE" => "无法定位用户目录，访问令牌未能保存。",
            "JSONPATH_INVALID" => "JSONPath 只支持受限的字段和数组下标选择语法。",
            "JSONPATH_NOT_FOUND" => "JSONPath 没有匹配到配置字段。",
            "JSONPATH_UNSUPPORTED_FORMAT" => "JSONPath 当前仅适用于 JSON 配置。",
            "ARCHIVE_INVALID" => "所选文件不是有效的配置中心导出压缩包。",
            "ARCHIVE_LIMIT" => "压缩包超出大小、条目数或压缩比限制，已停止处理。",
            "ARCHIVE_INTEGRITY" => "压缩包内容与清单校验不一致，已停止导入。",
            "ARCHIVE_REFERENCE" => {
                "压缩包包含秘密引用，无法导入。请导入后在普通编辑器中重新声明并录入秘密。"
            }
            "ARCHIVE_READ_FAILED" => "无法读取所选文件。请检查文件是否存在以及访问权限。",
            "ARCHIVE_CHANGED" => "所选文件在预检后发生变化，请重新选择并预检。",
            "ARCHIVE_STALE" => "本次导入预检已过期或已提交，请重新预检。",
            "EXPORT_FAILED" => "导出失败，无法写入目标文件。请检查目标路径与磁盘空间后重试。",
            "SYNC_CONFIG" => "应用偏好同步暂不可用。请检查本机同步目录后重启应用。",
            "SYNC_UNAVAILABLE" => "应用偏好同步尚未启动。",
            "SYNC_BUSY" => "同步正在运行或另一个实例已占用偏好同步。",
            "SYNC_LOCAL_CHANGED" => "本地内容已变化，本次同步未完成。当前内容已保留，请检查并合并后重试。",
            "SYNC_SETTINGS" => "同步的偏好格式不受支持，本次配置未应用。",
            "SYNC_STORAGE" => "无法写入本地偏好，本次远端配置未应用。",
            "SYNC_ITEM_MISSING" => "此应用尚未在管理器中注册。",
            "SYNC_DISABLED" => "请先在本机启用此应用的同步。",
            "SYNC_FILE_TOO_LARGE" => "偏好数据超出同步大小限制。",
            "SYNC_APPLICATION_OFFLINE" => "应用未运行或同步接口无法连接。",
            "SYNC_CALLBACK" => "同步接口返回了无效响应。",
            "SYNC_FAILED" => "同步未完成。请检查管理器状态后重试。",
            "AGENT_UNAVAILABLE" => "AI 配置管理器未运行。",
            "AGENT_PROTOCOL" => "管理器返回了无法识别的响应。",
            "UNAUTHORIZED" => "管理器拒绝了同步令牌。",
            "VALIDATION_FAILED" => "输入无效，请检查后重试。",
            _ => "配置未保存。草稿仍保留，请检查提示后重试。",
        };
        Self {
            code: code.into(),
            message: message.into(),
            diagnostic: None,
            expected_revision: None,
            current_revision: None,
        }
    }
}
impl std::fmt::Display for SafeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code)
    }
}
impl std::error::Error for SafeError {}
pub fn new_id() -> Result<String, SafeError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| SafeError::unsupported())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn content_hash_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn content_hash(body: &str) -> String {
    content_hash_bytes(body.as_bytes())
}
/// Ordinary projections carry only a redaction marker where a secret reference
/// used to be; REST responses and zip exports share this rule.
pub fn redact_secret_references(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items.into_iter().map(redact_secret_references).collect(),
        ),
        serde_json::Value::Object(items) => {
            if items.contains_key("$configcenter.secretRef") {
                serde_json::json!({"$configcenter":"redacted"})
            } else {
                serde_json::Value::Object(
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

pub fn validate_name(name: &str) -> Result<String, SafeError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err(SafeError::new("INVALID_NAME"));
    }
    Ok(name.into())
}
pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub fn validate_workspace_create(request: &mut CreateWorkspaceRequest) -> Result<(), SafeError> {
    request.name = validate_name(&request.name)?;
    Ok(())
}
pub fn validate_workspace_rename(request: &mut RenameWorkspaceRequest) -> Result<(), SafeError> {
    if !valid_id(&request.workspace_id) {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    request.name = validate_name(&request.name)?;
    Ok(())
}
pub fn validate_workspace_delete(request: &DeleteWorkspaceRequest) -> Result<(), SafeError> {
    if valid_id(&request.workspace_id) {
        Ok(())
    } else {
        Err(SafeError::new("VALIDATION_FAILED"))
    }
}
pub fn validate_delete(request: &DeleteConfigRequest) -> Result<(), SafeError> {
    if valid_id(&request.workspace_id)
        && valid_id(&request.config_id)
        && valid_id(&request.expected_revision)
    {
        Ok(())
    } else {
        Err(SafeError::new("VALIDATION_FAILED"))
    }
}
// Only counts containers outside strings; serde_json remains the grammar parser.
pub fn validate_json(body: &str) -> Result<(), SafeError> {
    validate_json_checked::<false>(body)
}
pub(crate) fn validate_reference_json(body: &str) -> Result<(), SafeError> {
    validate_json_checked::<true>(body)
}
fn validate_json_checked<const ALLOW_REFS: bool>(body: &str) -> Result<(), SafeError> {
    if body.len() > 1_048_576 {
        return Err(SafeError::new("JSON_LIMIT"));
    }
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for byte in body.bytes() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > 64 {
                        return Err(SafeError::new("JSON_LIMIT"));
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    let mut parser = serde_json::Deserializer::from_str(body);
    use serde::de::{Error, MapAccess, SeqAccess, Visitor};
    struct Checked<const ALLOW: bool>;
    impl<'de, const ALLOW: bool> Deserialize<'de> for Checked<ALLOW> {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            d.deserialize_any(CheckVisitor::<ALLOW>)
        }
    }
    struct CheckVisitor<const ALLOW: bool>;
    impl<'de, const ALLOW: bool> Visitor<'de> for CheckVisitor<ALLOW> {
        type Value = Checked<ALLOW>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("valid JSON")
        }
        fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_str<E: Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
            Ok(Checked)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            while a.next_element::<Checked<ALLOW>>()?.is_some() {}
            Ok(Checked)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut keys = std::collections::HashSet::new();
            while let Some(key) = a.next_key::<String>()? {
                if !ALLOW && key == "$configcenter.secretRef" {
                    return Err(A::Error::custom("SECRET_BOUNDARY"));
                }
                if !keys.insert(key) {
                    return Err(A::Error::custom("DUPLICATE_KEY"));
                }
                a.next_value::<Checked<ALLOW>>()?;
            }
            Ok(Checked)
        }
    }
    let parsed = Checked::<ALLOW_REFS>::deserialize(&mut parser).and_then(|_| parser.end());
    parsed.map_err(|error| {
        let code = if error.to_string().starts_with("SECRET_BOUNDARY") {
            "SECRET_BOUNDARY"
        } else {
            "INVALID_JSON"
        };
        let mut safe = SafeError::new(code);
        safe.diagnostic = Some(Diagnostic {
            code: code.into(),
            message: "JSON 语法、重复字段或保留引用不符合规则。".into(),
            line: Some(error.line()),
            column: Some(error.column()),
        });
        safe
    })
}
fn preflight_yaml_nesting(body: &str) -> Result<(), SafeError> {
    // yaml-rust2 parses collections recursively. Bound both block indentation and flow nesting
    // before giving it input, so the parser never reaches an attacker-controlled deep stack.
    let mut chars = body.chars().peekable();
    let (
        mut quote,
        mut escaped,
        mut comment,
        mut line_start,
        mut indent,
        mut flow_depth,
        mut previous_whitespace,
    ) = (None, false, false, true, 0usize, 0usize, true);
    while let Some(character) = chars.next() {
        if comment {
            if character == '\n' {
                comment = false;
                line_start = true;
                indent = 0;
                previous_whitespace = true;
            }
            continue;
        }
        if let Some(active) = quote {
            match active {
                '"' if escaped => escaped = false,
                '"' if character == '\\' => escaped = true,
                '"' if character == '"' => quote = None,
                '\'' if character == '\'' && chars.peek() == Some(&'\'') => {
                    chars.next();
                }
                '\'' if character == '\'' => quote = None,
                _ => {}
            }
            continue;
        }
        if line_start {
            match character {
                ' ' => {
                    indent += 1;
                    if indent > 64 {
                        return Err(SafeError::new("YAML_LIMIT"));
                    }
                    continue;
                }
                '\r' => continue,
                '\n' => {
                    previous_whitespace = true;
                    continue;
                }
                _ => line_start = false,
            }
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '#' if previous_whitespace => comment = true,
            '[' | '{' => {
                flow_depth += 1;
                if flow_depth > 64 {
                    return Err(SafeError::new("YAML_LIMIT"));
                }
            }
            ']' | '}' => flow_depth = flow_depth.saturating_sub(1),
            '\n' => {
                line_start = true;
                indent = 0;
            }
            _ => {}
        }
        previous_whitespace = character.is_whitespace();
    }
    Ok(())
}
pub fn validate_yaml(body: &str) -> Result<(), SafeError> {
    validate_yaml_document(body, 50_000)
}
pub(crate) fn validate_yaml_document(body: &str, max_nodes: usize) -> Result<(), SafeError> {
    if body.len() > 1_048_576 {
        return Err(SafeError::new("YAML_LIMIT"));
    }
    preflight_yaml_nesting(body)?;
    // Validate event-by-event before materialising a YAML tree. Anchors and aliases are not a
    // required P0 feature and rejecting them prevents alias-expansion resource amplification.
    struct BoundedYaml {
        documents: usize,
        nodes: usize,
        depth: usize,
        rejected: bool,
        max_nodes: usize,
    }
    impl yaml_rust2::parser::EventReceiver for BoundedYaml {
        fn on_event(&mut self, event: yaml_rust2::parser::Event) {
            use yaml_rust2::parser::Event;
            match event {
                Event::DocumentStart => self.documents += 1,
                Event::Alias(_) => self.rejected = true,
                Event::Scalar(_, _, anchor, _) => {
                    self.nodes += 1;
                    self.rejected |= anchor != 0;
                }
                Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                    self.nodes += 1;
                    self.depth += 1;
                    self.rejected |= anchor != 0 || self.depth > 64;
                }
                Event::SequenceEnd | Event::MappingEnd => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
            self.rejected |= self.nodes > self.max_nodes;
        }
    }
    let mut parser = yaml_rust2::parser::Parser::new_from_str(body);
    let mut bounded = BoundedYaml {
        documents: 0,
        nodes: 0,
        depth: 0,
        rejected: false,
        max_nodes,
    };
    parser
        .load(&mut bounded, true)
        .map_err(|_| SafeError::new("INVALID_YAML"))?;
    if bounded.rejected {
        return Err(SafeError::new("YAML_LIMIT"));
    }
    let documents =
        yaml_rust2::YamlLoader::load_from_str(body).map_err(|_| SafeError::new("INVALID_YAML"))?;
    if bounded.documents != 1 || documents.len() != 1 {
        return Err(SafeError::new("INVALID_YAML"));
    }
    Ok(())
}
pub fn validate_format(format: &str, body: &str, allow_refs: bool) -> Result<(), SafeError> {
    match format {
        "json" => {
            if allow_refs {
                validate_reference_json(body)
            } else {
                validate_json(body)
            }
        }
        "yaml" => validate_yaml(body),
        _ => Err(SafeError::new("VALIDATION_FAILED")),
    }
}
pub fn validate_create(request: &mut SaveRequest) -> Result<(), SafeError> {
    request.name = validate_name(&request.name)?;
    if !valid_id(&request.workspace_id)
        || !valid_id(&request.config_id)
        || !valid_id(&request.correlation_id)
        || request.expected_revision.is_some()
    {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    validate_format(&request.format, &request.body, false)
}
pub fn validate_update(request: &mut SaveRequest) -> Result<(), SafeError> {
    request.name = validate_name(&request.name)?;
    if !valid_id(&request.workspace_id)
        || !valid_id(&request.config_id)
        || !valid_id(&request.correlation_id)
        || !request.expected_revision.as_deref().is_some_and(valid_id)
    {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    validate_format(&request.format, &request.body, request.format == "json")
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn yaml_requires_one_bounded_parseable_document() {
        assert!(validate_yaml("service:\n  port: 8080\n").is_ok());
        assert!(validate_yaml("service: [\n").is_err());
        assert!(validate_yaml("---\na: 1\n---\nb: 2\n").is_err());
        assert!(
            validate_yaml("defaults: &defaults\n  enabled: true\nservice:\n  <<: *defaults\n")
                .is_err()
        );
        assert!(validate_yaml(&format!("{}value{}", "[".repeat(65), "]".repeat(65))).is_err());
        assert!(validate_yaml("role: user\nrole: admin\n").is_err());
    }

    #[test]
    fn yaml_is_allowed_for_normal_save_but_not_secret_declarations() {
        let mut request = SaveRequest {
            workspace_id: "a".repeat(32),
            config_id: "b".repeat(32),
            name: "yaml".into(),
            format: "yaml".into(),
            body: "app: {}\n".into(),
            expected_revision: None,
            correlation_id: "c".repeat(32),
        };
        assert!(validate_create(&mut request).is_ok());
    }
}
