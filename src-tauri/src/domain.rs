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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="camelCase")]
pub struct SaveOutcomeView {
    pub status:String, pub correlation_id:String,
    pub revision_id:Option<String>, pub parent_revision_id:Option<String>, pub body_hash:Option<String>,
}
impl SaveOutcomeView {
    pub fn status(status:&str,correlation:&str)->Self {Self{status:status.into(),correlation_id:correlation.into(),revision_id:None,parent_revision_id:None,body_hash:None}}
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct ReadConfigResult {pub config:Option<ConfigView>,pub outcome:Option<SaveOutcomeView>}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRef {
    pub version: u8, pub id: String, pub config_id: String, pub field_path: String,
    pub keyset_id: String, pub generation: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnostic { pub code: String, pub message: String, pub line: Option<usize>, pub column: Option<usize> }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct SafeError { pub code: String, pub message: String, pub diagnostic: Option<Diagnostic>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub expected_revision:Option<String>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub current_revision:Option<String>,
}
impl SafeError {
    pub fn unsupported() -> Self { Self { code: "UNSUPPORTED".into(), message: "此操作尚未开放。".into(), diagnostic: None,expected_revision:None,current_revision:None } }
    pub fn conflict(expected:Option<String>,current:Option<String>)->Self {let mut error=Self::new("REVISION_CONFLICT");error.expected_revision=expected;error.current_revision=current;error}
    pub fn new(code: &str) -> Self {
        let message = match code {
            "INVALID_NAME" => "请输入 1–128 个字符的配置名称，且不能含控制字符。",
            "NAME_CONFLICT" => "当前空间已有同名配置。请修改名称后重试。",
            "REVISION_CONFLICT" => "此配置已被其他窗口更新，本次更改未保存。草稿仍保留；请重新读取最新版本后再编辑。",
            "OPERATION_REUSED" => "本次提交标识已使用。请查询保存结果，勿重复提交。",
            "INVALID_JSON" | "JSON_LIMIT" => "JSON 格式不完整或无效。请修复问题面板中标记的位置后保存。",
            "SECRET_BOUNDARY" => "普通编辑器不能提交秘密值或伪造引用。请等待可信秘密录入功能。",
            "DB_BUSY" => "数据库正忙，本次未保存。请稍后重试，草稿仍保留。",
            "DISK_WRITE_FAILED" => "无法写入本地数据。请检查磁盘空间和访问权限后重试，草稿仍保留。",
            "OUTCOME_UNKNOWN" => "暂时无法确认保存结果。请重新读取已保存状态；当前草稿仍保留。",
            "READ_FAILED" => "无法读取配置。请重试；此操作不会修改已保存内容。",
            "ACCESS_DENIED" => "此窗口无权执行操作。",
            "CLOSED" => "应用正在退出。",
            "STORAGE_CORRUPT" => "本地存储校验失败，操作已停止。",
            _ => "配置未保存。草稿仍保留，请检查提示后重试。",
        };
        Self { code: code.into(), message: message.into(), diagnostic: None,expected_revision:None,current_revision:None }
    }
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

pub fn validate_name(name: &str) -> Result<String, SafeError> {
    let name=name.trim();
    if name.is_empty() || name.chars().count()>128 || name.chars().any(char::is_control) {return Err(SafeError::new("INVALID_NAME"));}
    Ok(name.into())
}
pub fn valid_id(id:&str)->bool { id.len()==32 && id.bytes().all(|b|b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) }
// Only counts containers outside strings; serde_json remains the grammar parser.
pub fn validate_json(body:&str) -> Result<(),SafeError> {
    if body.len()>1_048_576 { return Err(SafeError::new("JSON_LIMIT")); }
    let mut depth=0usize; let mut quoted=false; let mut escaped=false;
    for byte in body.bytes() {
        if quoted { if escaped {escaped=false;}else if byte==b'\\' {escaped=true;}else if byte==b'"' {quoted=false;} }
        else { match byte { b'"'=>quoted=true, b'{'|b'['=>{depth+=1;if depth>64{return Err(SafeError::new("JSON_LIMIT"));}},b'}'|b']'=>depth=depth.saturating_sub(1), _=>{} } }
    }
    let mut parser=serde_json::Deserializer::from_str(body);
    use serde::de::{Visitor, MapAccess, SeqAccess, Error};
    struct Checked;
    impl<'de> Deserialize<'de> for Checked {
        fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{d.deserialize_any(CheckVisitor)}
    }
    struct CheckVisitor;
    impl<'de> Visitor<'de> for CheckVisitor {
        type Value=Checked;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("valid JSON")}
        fn visit_bool<E:Error>(self,_:bool)->Result<Checked,E>{Ok(Checked)}
        fn visit_i64<E:Error>(self,_:i64)->Result<Checked,E>{Ok(Checked)}
        fn visit_u64<E:Error>(self,_:u64)->Result<Checked,E>{Ok(Checked)}
        fn visit_f64<E:Error>(self,_:f64)->Result<Checked,E>{Ok(Checked)}
        fn visit_str<E:Error>(self,_:&str)->Result<Checked,E>{Ok(Checked)}
        fn visit_unit<E:Error>(self)->Result<Checked,E>{Ok(Checked)}
        fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->Result<Checked,A::Error>{while a.next_element::<Checked>()?.is_some(){} Ok(Checked)}
        fn visit_map<A:MapAccess<'de>>(self,mut a:A)->Result<Checked,A::Error>{
            let mut keys=std::collections::HashSet::new();
            while let Some(key)=a.next_key::<String>()? {
                if key=="$configcenter.secretRef" {return Err(A::Error::custom("SECRET_BOUNDARY"));}
                if !keys.insert(key) {return Err(A::Error::custom("DUPLICATE_KEY"));}
                a.next_value::<Checked>()?;
            } Ok(Checked)
        }
    }
    let parsed=Checked::deserialize(&mut parser).and_then(|_|parser.end());
    parsed.map_err(|error| {
        let code=if error.to_string().starts_with("SECRET_BOUNDARY") {"SECRET_BOUNDARY"}else{"INVALID_JSON"};
        let mut safe=SafeError::new(code);
        safe.diagnostic=Some(Diagnostic {code:code.into(),message:"JSON 语法、重复字段或保留引用不符合规则。".into(),line:Some(error.line()),column:Some(error.column())});safe
    })
}
pub fn validate_create(request:&mut SaveRequest)->Result<(),SafeError>{
    request.name=validate_name(&request.name)?;
    if !valid_id(&request.workspace_id)||!valid_id(&request.config_id)||!valid_id(&request.correlation_id)||request.format!="json"||request.expected_revision.is_some(){return Err(SafeError::new("VALIDATION_FAILED"));}
    validate_json(&request.body)
}
pub fn validate_update(request:&mut SaveRequest)->Result<(),SafeError>{
    request.name=validate_name(&request.name)?;
    if !valid_id(&request.workspace_id)||!valid_id(&request.config_id)||!valid_id(&request.correlation_id)||request.format!="json"||!request.expected_revision.as_deref().is_some_and(valid_id){return Err(SafeError::new("VALIDATION_FAILED"));}
    validate_json(&request.body)
}
