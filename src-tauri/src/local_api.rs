//! Authenticated, bounded local transport. Only the desktop owns a ConfigService.
use crate::{application::ConfigService, domain::*};
use fs2::FileExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::Shutdown,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(unix)]
type Listener = std::os::unix::net::UnixListener;
#[cfg(windows)]
type Stream = uds_windows::UnixStream;
#[cfg(windows)]
type Listener = uds_windows::UnixListener;

pub const MAX_BODY: usize = 1_048_576;
// JSON escaping can expand a 1 MiB body sixfold.
pub const MAX_FRAME: usize = 8 * 1_048_576;
const MAX_CLIENTS: usize = 8;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const OP_TIMEOUT: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(10);
const MAGIC: &[u8; 4] = b"CCL1";

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Operation {
    Health,
    WorkspacesList,
    WorkspacesCreate {
        name: String,
    },
    WorkspacesRename {
        workspace_id: String,
        name: String,
    },
    WorkspacesDelete {
        workspace_id: String,
    },
    ConfigsList {
        workspace_id: String,
    },
    ConfigsGet {
        workspace_id: String,
        config_id: String,
    },
    ConfigsCreate(SaveRequest),
    ConfigsUpdate(SaveRequest),
    ConfigsDelete(DeleteConfigRequest),
    ConfigsOutcome {
        workspace_id: String,
        config_id: String,
        correlation_id: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum Response {
    Ok { result: Value },
    Error { error: SafeError },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Discovery {
    protocol: u8,
    socket: String,
    token: String,
}

fn error(code: &str, message: &str) -> SafeError {
    let mut error = SafeError::new(code);
    error.message = message.into();
    error
}
fn unavailable() -> SafeError {
    error(
        "LOCAL_API_OFFLINE",
        "Desktop local API unavailable; start config-center and unlock its storage.",
    )
}
fn permission() -> SafeError {
    error(
        "LOCAL_API_PERMISSIONS",
        "Local API paths must be private, owned by the current user, and free of links.",
    )
}
fn protocol() -> SafeError {
    error(
        "LOCAL_API_PROTOCOL",
        "Invalid, oversized, or incomplete local API frame.",
    )
}
fn default_directory() -> Result<PathBuf, SafeError> {
    let home = dirs::home_dir().ok_or_else(unavailable)?;
    let preferred = home.join(".configcenter").join("cli");
    if preferred
        .join("s-0000000000000000")
        .as_os_str()
        .as_encoded_bytes()
        .len()
        <= 100
    {
        return Ok(preferred);
    }
    let digest = content_hash_bytes(home.as_os_str().as_encoded_bytes());
    Ok(std::env::temp_dir()
        .join(format!("cc-cli-{}", &digest[..16]))
        .join("cli"))
}

#[derive(Default)]
struct Control {
    stopped: AtomicBool,
    wake: Condvar,
    clients: Mutex<BTreeMap<usize, Stream>>,
}
impl Control {
    fn wait(&self) {
        if let Ok(clients) = self.clients.lock() {
            let _ = self
                .wake
                .wait_timeout_while(clients, TICK, |_| !self.stopped.load(Ordering::Acquire));
        }
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Ok(clients) = self.clients.lock() {
            for stream in clients.values() {
                let _ = stream.shutdown(Shutdown::Both);
            }
            self.wake.notify_all();
        }
    }
}

/// Keep this in CoreState; dropping it stops admission, closes clients, and joins workers.
/// Start only after the desktop's storage/vault startup authentication has succeeded.
pub struct Runtime {
    control: Arc<Control>,
    worker: Option<JoinHandle<()>>,
}
impl Runtime {
    pub fn start(service: ConfigService) -> Result<Self, SafeError> {
        Self::start_in(service, &default_directory()?)
    }

    // Also makes tests independent of the real home, credentials, and desktop dataset.
    fn start_in(service: ConfigService, directory: &Path) -> Result<Self, SafeError> {
        private_directory(directory.parent().ok_or_else(permission)?)?;
        private_directory(directory)?;
        let lock = open_private(&directory.join("runtime.lock"), false)?;
        lock.try_lock_exclusive()
            .map_err(|_| error("LOCAL_API_BUSY", "Another desktop owns the local API."))?;
        let mut owned = OwnedFiles {
            files: Vec::new(),
            _lock: lock,
        };
        let nonce = &new_id()?[..16];
        let discovery = Discovery {
            protocol: 1,
            socket: format!("s-{nonce}"),
            token: format!("t-{nonce}"),
        };
        let socket = directory.join(&discovery.socket);
        // AF_UNIX has a small, platform-dependent pathname budget. Never truncate paths.
        if socket.as_os_str().as_encoded_bytes().len() > 100 {
            return Err(error(
                "LOCAL_API_PATH",
                "Home path is too long for an AF_UNIX socket (maximum 100 bytes).",
            ));
        }
        let listener = Listener::bind(&socket).map_err(|_| unavailable())?;
        owned.track(&socket)?;
        #[cfg(windows)]
        win::secure_new_socket(&socket)?;
        #[cfg(unix)]
        restrict(&socket, false)?;
        listener.set_nonblocking(true).map_err(|_| unavailable())?;

        let mut token = Zeroizing::new([0u8; 32]);
        getrandom::fill(token.as_mut()).map_err(|_| SafeError::new("RNG_ERROR"))?;
        let encoded = Zeroizing::new(
            token
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
        );
        let token_path = directory.join(&discovery.token);
        write_new(&token_path, encoded.as_bytes())?;
        owned.track(&token_path)?;

        // Publish last. A random staging name plus the exclusive lock makes crash leftovers harmless.
        let stage = directory.join(format!("e-{nonce}"));
        write_new(
            &stage,
            &serde_json::to_vec(&discovery).map_err(|_| protocol())?,
        )?;
        owned.track(&stage)?;
        let endpoint = directory.join("endpoint.json");
        safe_file(&endpoint)?;
        replace(&stage, &endpoint)?;
        owned.track(&endpoint)?;

        let control = Arc::new(Control::default());
        let server_control = control.clone();
        let worker = thread::Builder::new()
            .name("configcenter-local-api".into())
            .spawn(move || {
                let mut workers: Vec<JoinHandle<()>> = Vec::new();
                let mut next = 0usize;
                while !server_control.stopped.load(Ordering::Acquire) {
                    let mut index = 0;
                    while index < workers.len() {
                        if workers[index].is_finished() {
                            let _ = workers.swap_remove(index).join();
                        } else {
                            index += 1;
                        }
                    }
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if workers.len() == MAX_CLIENTS || stream.set_nonblocking(true).is_err()
                            {
                                continue;
                            }
                            let Ok(clone) = stream.try_clone() else {
                                continue;
                            };
                            let id = next;
                            next = next.wrapping_add(1);
                            {
                                let Ok(mut clients) = server_control.clients.lock() else {
                                    break;
                                };
                                if server_control.stopped.load(Ordering::Acquire) {
                                    break;
                                }
                                clients.insert(id, clone);
                            }
                            let control = server_control.clone();
                            let service = service.clone();
                            let token = token.clone();
                            let task = thread::Builder::new()
                                .name("configcenter-cli-client".into())
                                .spawn(move || {
                                    let _ = serve(stream, &token, &service, &control);
                                    if let Ok(mut clients) = control.clients.lock() {
                                        clients.remove(&id);
                                    }
                                });
                            match task {
                                Ok(task) => workers.push(task),
                                Err(_) => {
                                    if let Ok(mut clients) = server_control.clients.lock() {
                                        clients.remove(&id);
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => server_control.wait(),
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                server_control.stop();
                drop(listener);
                for worker in workers {
                    let _ = worker.join();
                }
                drop(owned);
            })
            .map_err(|_| unavailable())?;
        Ok(Self {
            control,
            worker: Some(worker),
        })
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.control.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(
    mut stream: Stream,
    token: &[u8; 32],
    service: &ConfigService,
    control: &Control,
) -> Result<(), SafeError> {
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut hello = Zeroizing::new([0u8; 36]);
    read_exact(&mut stream, hello.as_mut(), deadline, control)?;
    if &hello[..4] != MAGIC || !bool::from(hello[4..].ct_eq(token)) {
        let _ = write_all(&mut stream, &[0], deadline, control);
        return Ok(());
    }
    write_all(&mut stream, &[1], deadline, control)?;
    let operation: Operation = match read_frame(&mut stream, Instant::now() + IO_TIMEOUT, control) {
        Ok(operation) => operation,
        Err(error) => {
            return write_frame(
                &mut stream,
                &Response::Error { error },
                Instant::now() + IO_TIMEOUT,
                control,
            );
        }
    };
    let result = tauri::async_runtime::block_on(async {
        tokio::time::timeout(OP_TIMEOUT, dispatch(service, operation))
            .await
            .unwrap_or_else(|_| Err(SafeError::new("OUTCOME_UNKNOWN")))
    });
    let response = match result {
        Ok(result) => Response::Ok { result },
        Err(error) => Response::Error { error },
    };
    match write_frame(&mut stream, &response, Instant::now() + IO_TIMEOUT, control) {
        Err(e) if e.code == "LOCAL_API_LIMIT" => write_frame(
            &mut stream,
            &Response::Error { error: e },
            Instant::now() + IO_TIMEOUT,
            control,
        ),
        result => result,
    }
}

async fn dispatch(service: &ConfigService, operation: Operation) -> Result<Value, SafeError> {
    match operation {
        Operation::Health => Ok(
            json!({"protocol":1,"datasetId":service.dataset_id(),"workspaces":service.list_workspaces().await?.len()}),
        ),
        Operation::WorkspacesList => to_value(service.list_workspaces().await?),
        Operation::WorkspacesCreate { name } => to_value(
            service
                .create_workspace(CreateWorkspaceRequest { name })
                .await?,
        ),
        Operation::WorkspacesRename { workspace_id, name } => to_value(
            service
                .rename_workspace(RenameWorkspaceRequest { workspace_id, name })
                .await?,
        ),
        Operation::WorkspacesDelete { workspace_id } => {
            service
                .delete_workspace(DeleteWorkspaceRequest { workspace_id })
                .await?;
            Ok(json!({"deleted":true}))
        }
        Operation::ConfigsList { workspace_id } => {
            check_workspace(service, &workspace_id).await?;
            Ok(Value::Array(
                service
                    .list_configs(&workspace_id)
                    .await?
                    .iter()
                    .map(summary)
                    .collect(),
            ))
        }
        Operation::ConfigsGet {
            workspace_id,
            config_id,
        } => {
            check_ids(&workspace_id, &config_id)?;
            to_value(
                service
                    .read_config(&workspace_id, &config_id)
                    .await?
                    .ok_or_else(|| SafeError::new("NOT_FOUND"))?,
            )
        }
        Operation::ConfigsCreate(request) => {
            let correlation_id = request.correlation_id.clone();
            let view = service.create_config(request).await?;
            let mut result = summary(&view);
            result["correlationId"] = correlation_id.into();
            Ok(result)
        }
        Operation::ConfigsUpdate(request) => {
            let correlation_id = request.correlation_id.clone();
            let view = service.update_config(request).await?;
            let mut result = summary(&view);
            result["correlationId"] = correlation_id.into();
            Ok(result)
        }
        Operation::ConfigsDelete(request) => {
            service.delete_config(request).await?;
            Ok(json!({"deleted":true}))
        }
        Operation::ConfigsOutcome {
            workspace_id,
            config_id,
            correlation_id,
        } => {
            // Only a receipt is exposed; this operation does not project config bodies.
            let read = service
                .read_with_outcome(&workspace_id, &config_id, Some(&correlation_id))
                .await?;
            to_value(read.outcome)
        }
    }
}
fn to_value(value: impl Serialize) -> Result<Value, SafeError> {
    serde_json::to_value(value).map_err(|_| SafeError::new("READ_FAILED"))
}
fn summary(view: &ConfigView) -> Value {
    json!({"datasetId":view.dataset_id,"workspaceId":view.workspace_id,"configId":view.config_id,
        "name":view.name,"format":view.format,"revisionId":view.revision_id,
        "parentRevisionId":view.parent_revision_id,"bodyHash":view.body_hash,"createdAt":view.created_at})
}
fn check_ids(workspace: &str, config: &str) -> Result<(), SafeError> {
    if valid_id(workspace) && valid_id(config) {
        Ok(())
    } else {
        Err(SafeError::new("VALIDATION_FAILED"))
    }
}
async fn check_workspace(service: &ConfigService, id: &str) -> Result<(), SafeError> {
    service
        .get_workspace(id)
        .await?
        .ok_or_else(|| SafeError::new("WORKSPACE_NOT_FOUND"))?;
    Ok(())
}

/// A client never opens the database or starts the desktop/runtime.
pub struct Client {
    directory: PathBuf,
}
impl Client {
    pub fn discover() -> Result<Self, SafeError> {
        Ok(Self {
            directory: default_directory()?,
        })
    }
    pub fn request(&self, operation: &Operation) -> Result<Value, SafeError> {
        verify_directory(self.directory.parent().ok_or_else(permission)?)?;
        verify_directory(&self.directory)?;
        let discovery: Discovery =
            serde_json::from_slice(&read_private(&self.directory.join("endpoint.json"), 512)?)
                .map_err(|_| protocol())?;
        if discovery.protocol != 1
            || !valid_leaf(&discovery.socket, "s-")
            || !valid_leaf(&discovery.token, "t-")
        {
            return Err(protocol());
        }
        let encoded = read_private(&self.directory.join(discovery.token), 64)?;
        if encoded.len() != 64 {
            return Err(protocol());
        }
        let mut hello = Zeroizing::new([0u8; 36]);
        hello[..4].copy_from_slice(MAGIC);
        for (index, pair) in encoded.chunks_exact(2).enumerate() {
            let byte = std::str::from_utf8(pair)
                .ok()
                .and_then(|s| u8::from_str_radix(s, 16).ok())
                .ok_or_else(protocol)?;
            hello[4 + index] = byte;
        }
        let socket = self.directory.join(discovery.socket);
        verify_socket(&socket)?;
        let mut stream = connect(&socket).map_err(|_| unavailable())?;
        stream.set_nonblocking(true).map_err(|_| unavailable())?;
        let control = Control::default();
        let deadline = Instant::now() + IO_TIMEOUT;
        write_all(&mut stream, hello.as_ref(), deadline, &control)?;
        let mut ack = [0u8; 1];
        read_exact(&mut stream, &mut ack, deadline, &control)?;
        if ack != [1] {
            return Err(error(
                "LOCAL_API_AUTH",
                "Local API authentication failed; rediscover the running desktop.",
            ));
        }
        write_frame(
            &mut stream,
            operation,
            Instant::now() + IO_TIMEOUT,
            &control,
        )?;
        match read_frame(
            &mut stream,
            Instant::now() + OP_TIMEOUT + IO_TIMEOUT,
            &control,
        )? {
            Response::Ok { result } => Ok(result),
            Response::Error { error } => Err(error),
        }
    }
}
fn valid_leaf(name: &str, prefix: &str) -> bool {
    name.len() == 18
        && name.starts_with(prefix)
        && name[2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn connect(path: &Path) -> io::Result<Stream> {
    use socket2::{Domain, SockAddr, Socket, Type};
    let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.connect_timeout(&SockAddr::unix(path)?, Duration::from_secs(1))?;
    #[cfg(unix)]
    {
        use std::os::fd::{FromRawFd, IntoRawFd};
        Ok(unsafe { Stream::from_raw_fd(socket.into_raw_fd()) })
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::{FromRawSocket, IntoRawSocket};
        Ok(unsafe { Stream::from_raw_socket(socket.into_raw_socket()) })
    }
}
fn read_exact(
    stream: &mut Stream,
    mut bytes: &mut [u8],
    deadline: Instant,
    control: &Control,
) -> Result<(), SafeError> {
    while !bytes.is_empty() {
        if control.stopped.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(unavailable());
        }
        match stream.read(bytes) {
            Ok(0) => return Err(protocol()),
            Ok(count) => {
                bytes = &mut bytes[count..];
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => control.wait(),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(unavailable()),
        }
    }
    Ok(())
}
fn write_all(
    stream: &mut Stream,
    mut bytes: &[u8],
    deadline: Instant,
    control: &Control,
) -> Result<(), SafeError> {
    while !bytes.is_empty() {
        if control.stopped.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(unavailable());
        }
        match stream.write(bytes) {
            Ok(0) => return Err(unavailable()),
            Ok(count) => {
                bytes = &bytes[count..];
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => control.wait(),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(unavailable()),
        }
    }
    Ok(())
}
fn read_frame<T: DeserializeOwned>(
    stream: &mut Stream,
    deadline: Instant,
    control: &Control,
) -> Result<T, SafeError> {
    let mut header = [0u8; 4];
    read_exact(stream, &mut header, deadline, control)?;
    let length = u32::from_be_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(protocol());
    }
    let mut bytes = Zeroizing::new(vec![0u8; length]);
    read_exact(stream, &mut bytes, deadline, control)?;
    serde_json::from_slice(&bytes).map_err(|_| protocol())
}
struct Bounded(Vec<u8>);
impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_FRAME - self.0.len() {
            return Err(io::Error::other("frame limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn write_frame(
    stream: &mut Stream,
    value: &impl Serialize,
    deadline: Instant,
    control: &Control,
) -> Result<(), SafeError> {
    let mut buffer = Bounded(Vec::new());
    serde_json::to_writer(&mut buffer, value).map_err(|_| {
        error(
            "LOCAL_API_LIMIT",
            "Response or request exceeds the 8 MiB frame limit.",
        )
    })?;
    let bytes = Zeroizing::new(buffer.0);
    write_all(
        stream,
        &(bytes.len() as u32).to_be_bytes(),
        deadline,
        control,
    )?;
    write_all(stream, &bytes, deadline, control)
}

type Identity = (u64, u64);
struct OwnedFiles {
    files: Vec<(PathBuf, Identity)>,
    _lock: File,
}
impl OwnedFiles {
    fn track(&mut self, path: &Path) -> Result<(), SafeError> {
        self.files.push((path.to_owned(), identity(path)?));
        Ok(())
    }
}
impl Drop for OwnedFiles {
    fn drop(&mut self) {
        for (path, expected) in self.files.iter().rev() {
            if identity(path).ok() == Some(*expected) {
                let _ = fs::remove_file(path);
            }
        }
    }
}
fn safe_path(path: &Path) -> Result<(), SafeError> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if metadata.file_attributes() & 0x400 != 0 {
                        return Err(permission());
                    }
                }
                if metadata.file_type().is_symlink() || (ancestor != path && !metadata.is_dir()) {
                    return Err(permission());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(permission()),
        }
    }
    Ok(())
}
fn safe_file(path: &Path) -> Result<(), SafeError> {
    safe_path(path)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(permission());
            }
            #[cfg(windows)]
            win::regular_file(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if metadata.nlink() != 1 || metadata.uid() != unsafe { libc::geteuid() } {
                    return Err(permission());
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(permission()),
    }
}
fn private_directory(path: &Path) -> Result<(), SafeError> {
    safe_path(path)?;
    // The home already exists. Create/restrict .configcenter before its cli child.
    if !path.parent().ok_or_else(permission)?.exists() {
        private_directory(path.parent().ok_or_else(permission)?)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        match fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(permission()),
        }
    }
    #[cfg(windows)]
    win::create_private_directory(path)?;
    safe_path(path)?;
    if !path.is_dir() {
        return Err(permission());
    }
    restrict(path, true)
}
fn verify_directory(path: &Path) -> Result<(), SafeError> {
    safe_path(path)?;
    if !path.is_dir() {
        return Err(unavailable());
    }
    verify_private(path, true)
}
fn read_private(path: &Path, limit: usize) -> Result<Zeroizing<Vec<u8>>, SafeError> {
    safe_file(path)?;
    verify_private(path, false)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
    }
    let file = options.open(path).map_err(|_| unavailable())?;
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if bytes.len() > limit {
        return Err(protocol());
    }
    Ok(bytes)
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), SafeError> {
    let mut file = open_private(path, true)?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| permission())
}

#[cfg(unix)]
fn identity(path: &Path) -> Result<Identity, SafeError> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path).map_err(|_| permission())?;
    Ok((metadata.dev(), metadata.ino()))
}
#[cfg(unix)]
fn restrict(path: &Path, directory: bool) -> Result<(), SafeError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let metadata = fs::symlink_metadata(path).map_err(|_| permission())?;
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(permission());
    }
    fs::set_permissions(
        path,
        fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
    )
    .map_err(|_| permission())
}
#[cfg(unix)]
fn verify_private(path: &Path, directory: bool) -> Result<(), SafeError> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path).map_err(|_| unavailable())?;
    if metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != if directory { 0o700 } else { 0o600 }
    {
        return Err(permission());
    }
    Ok(())
}
#[cfg(unix)]
fn verify_socket(path: &Path) -> Result<(), SafeError> {
    use std::os::unix::fs::FileTypeExt;
    safe_path(path)?;
    if !fs::symlink_metadata(path)
        .map_err(|_| unavailable())?
        .file_type()
        .is_socket()
    {
        return Err(permission());
    }
    verify_private(path, false)
}
#[cfg(unix)]
fn open_private(path: &Path, create_new: bool) -> Result<File, SafeError> {
    use std::os::unix::fs::OpenOptionsExt;
    safe_file(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(!create_new)
        .create_new(create_new)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|_| permission())?;
    restrict(path, false)?;
    Ok(file)
}
#[cfg(unix)]
fn replace(from: &Path, to: &Path) -> Result<(), SafeError> {
    fs::rename(from, to).map_err(|_| permission())?;
    File::open(to.parent().ok_or_else(permission)?)
        .and_then(|file| file.sync_all())
        .map_err(|_| permission())
}

#[cfg(windows)]
use win::{identity, open_private, replace, restrict, verify_private, verify_socket};

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        os::windows::{ffi::OsStrExt, io::FromRawHandle},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::Threading::*,
    };

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }
    struct Descriptor(PSECURITY_DESCRIPTOR);
    impl Drop for Descriptor {
        fn drop(&mut self) {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
    fn current_user() -> Result<Vec<usize>, SafeError> {
        unsafe {
            let mut token = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(permission());
            }
            let mut needed = 0;
            GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
            let mut buffer = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
            let ok = GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                needed,
                &mut needed,
            );
            CloseHandle(token);
            if ok == 0 {
                return Err(permission());
            }
            Ok(buffer)
        }
    }
    fn descriptor() -> Result<Descriptor, SafeError> {
        let user = current_user()?;
        unsafe {
            let mut sid = ptr::null_mut();
            if ConvertSidToStringSidW((*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid, &mut sid)
                == 0
            {
                return Err(permission());
            }
            let mut length = 0;
            while *sid.add(length) != 0 {
                length += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(sid, length));
            LocalFree(sid.cast());
            let sddl: Vec<u16> = format!("O:{text}D:P(A;OICI;FA;;;{text})")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let mut descriptor = ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            ) == 0
            {
                return Err(permission());
            }
            Ok(Descriptor(descriptor))
        }
    }
    pub(super) fn create_private_directory(path: &Path) -> Result<(), SafeError> {
        let descriptor = descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        unsafe {
            if CreateDirectoryW(wide(path).as_ptr(), &attributes) == 0
                && GetLastError() != ERROR_ALREADY_EXISTS
            {
                return Err(permission());
            }
        }
        Ok(())
    }
    pub(super) fn restrict(path: &Path, _: bool) -> Result<(), SafeError> {
        verify_owner(path)?;
        let descriptor = descriptor()?;
        unsafe {
            if SetFileSecurityW(
                wide(path).as_ptr(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                descriptor.0,
            ) == 0
            {
                return Err(permission());
            }
        }
        verify_private(path, false)
    }
    // AF_UNIX bind cannot accept SECURITY_ATTRIBUTES. This is called only for
    // the newly bound random name inside the already verified private directory.
    pub(super) fn secure_new_socket(path: &Path) -> Result<(), SafeError> {
        let descriptor = descriptor()?;
        unsafe {
            if SetFileSecurityW(
                wide(path).as_ptr(),
                OWNER_SECURITY_INFORMATION
                    | DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                descriptor.0,
            ) == 0
            {
                return Err(permission());
            }
        }
        verify_private(path, false)
    }
    fn verify_owner(path: &Path) -> Result<(), SafeError> {
        let user = current_user()?;
        unsafe {
            let mut owner = ptr::null_mut();
            let mut descriptor = ptr::null_mut();
            if GetNamedSecurityInfoW(
                wide(path).as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            ) != ERROR_SUCCESS
            {
                return Err(permission());
            }
            let _descriptor = Descriptor(descriptor);
            if owner.is_null()
                || EqualSid(owner, (*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid) == 0
            {
                return Err(permission());
            }
        }
        Ok(())
    }
    pub(super) fn verify_private(path: &Path, _: bool) -> Result<(), SafeError> {
        let user = current_user()?;
        unsafe {
            let mut owner = ptr::null_mut();
            let mut acl = ptr::null_mut();
            let mut descriptor = ptr::null_mut();
            if GetNamedSecurityInfoW(
                wide(path).as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                &mut acl,
                ptr::null_mut(),
                &mut descriptor,
            ) != ERROR_SUCCESS
            {
                return Err(permission());
            }
            let _descriptor = Descriptor(descriptor);
            let sid = (*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid;
            if owner.is_null() || EqualSid(owner, sid) == 0 || acl.is_null() || (*acl).AceCount != 1
            {
                return Err(permission());
            }
            let mut control = 0;
            let mut revision = 0;
            if GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) == 0
                || control & SE_DACL_PROTECTED == 0
            {
                return Err(permission());
            }
            let mut ace = ptr::null_mut();
            if GetAce(acl, 0, &mut ace) == 0 {
                return Err(permission());
            }
            let ace = &*(ace.cast::<ACCESS_ALLOWED_ACE>());
            // ACCESS_ALLOWED_ACE_TYPE is zero; every other ACE type is rejected.
            if ace.Header.AceType != 0
                || ace.Mask != FILE_ALL_ACCESS
                || EqualSid(ptr::addr_of!(ace.SidStart).cast_mut().cast(), sid) == 0
            {
                return Err(permission());
            }
        }
        Ok(())
    }
    pub(super) fn verify_socket(path: &Path) -> Result<(), SafeError> {
        // Windows AF_UNIX endpoints are reparse points; validate their private parent
        // and current-user DACL instead of applying the regular-file link check.
        safe_path(path.parent().ok_or_else(permission)?)?;
        verify_private(path, false)
    }
    pub(super) fn open_private(path: &Path, create_new: bool) -> Result<File, SafeError> {
        safe_file(path)?;
        let descriptor = descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        unsafe {
            let handle = CreateFileW(
                wide(path).as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                &attributes,
                if create_new { CREATE_NEW } else { OPEN_ALWAYS },
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(permission());
            }
            let file = File::from_raw_handle(handle);
            restrict(path, false)?;
            Ok(file)
        }
    }
    pub(super) fn identity(path: &Path) -> Result<Identity, SafeError> {
        unsafe {
            let handle = CreateFileW(
                wide(path).as_ptr(),
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(permission());
            }
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            let ok = GetFileInformationByHandle(handle, &mut info);
            CloseHandle(handle);
            if ok == 0 {
                return Err(permission());
            }
            Ok((
                info.dwVolumeSerialNumber.into(),
                (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            ))
        }
    }
    pub(super) fn regular_file(path: &Path) -> Result<(), SafeError> {
        unsafe {
            let handle = CreateFileW(
                wide(path).as_ptr(),
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(permission());
            }
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            let ok = GetFileInformationByHandle(handle, &mut info);
            CloseHandle(handle);
            if ok == 0
                || info.nNumberOfLinks != 1
                || info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)
                    != 0
            {
                return Err(permission());
            }
        }
        verify_owner(path)
    }
    pub(super) fn replace(from: &Path, to: &Path) -> Result<(), SafeError> {
        unsafe {
            if MoveFileExW(
                wide(from).as_ptr(),
                wide(to).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            ) == 0
            {
                return Err(permission());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        service: ConfigService,
        runtime: Option<Runtime>,
        root: PathBuf,
        directory: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            // SQLite deliberately rejects UNC/extended device paths; keep the
            // ordinary absolute DOS path rather than canonicalize's \\?\ prefix.
            let temp = std::env::temp_dir();
            let root = temp
                .join("opencode")
                .join(format!("ccl-{}", &new_id().unwrap()[..8]));
            private_directory(&root).unwrap();
            let directory = root.join("cli");
            let service =
                tauri::async_runtime::block_on(ConfigService::open(&root.join("store.sqlite")))
                    .unwrap();
            let runtime = Runtime::start_in(service.clone(), &directory).unwrap();
            Self {
                service,
                runtime: Some(runtime),
                root,
                directory,
            }
        }
        fn request(&self, op: Operation) -> Result<Value, SafeError> {
            Client {
                directory: self.directory.clone(),
            }
            .request(&op)
        }
        fn discovery(&self) -> Discovery {
            serde_json::from_slice(
                &read_private(&self.directory.join("endpoint.json"), 512).unwrap(),
            )
            .unwrap()
        }
        fn stream(&self, authenticate: bool) -> Stream {
            let discovery = self.discovery();
            let mut stream = connect(&self.directory.join(discovery.socket)).unwrap();
            stream.set_nonblocking(true).unwrap();
            if authenticate {
                let token = read_private(&self.directory.join(discovery.token), 64).unwrap();
                let mut hello = [0u8; 36];
                hello[..4].copy_from_slice(MAGIC);
                for (index, pair) in token.chunks_exact(2).enumerate() {
                    hello[index + 4] =
                        u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
                }
                let control = Control::default();
                let deadline = Instant::now() + IO_TIMEOUT;
                write_all(&mut stream, &hello, deadline, &control).unwrap();
                let mut ack = [0];
                read_exact(&mut stream, &mut ack, deadline, &control).unwrap();
                assert_eq!(ack, [1]);
            }
            stream
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            drop(self.runtime.take());
            tauri::async_runtime::block_on(self.service.close());
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    fn save(
        workspace: &str,
        config: &str,
        body: &str,
        format: &str,
        expected: Option<&str>,
    ) -> SaveRequest {
        SaveRequest {
            workspace_id: workspace.into(),
            config_id: config.into(),
            name: "settings".into(),
            format: format.into(),
            body: body.into(),
            expected_revision: expected.map(str::to_owned),
            correlation_id: new_id().unwrap(),
        }
    }

    #[test]
    fn socket_crud_preserves_cas_and_secret_boundary() {
        let fixture = Fixture::new();
        assert_eq!(fixture.request(Operation::Health).unwrap()["protocol"], 1);
        let workspace = fixture
            .request(Operation::WorkspacesCreate {
                name: "cli-tests".into(),
            })
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            fixture
                .request(Operation::WorkspacesRename {
                    workspace_id: workspace.clone(),
                    name: "renamed".into()
                })
                .unwrap()["name"],
            "renamed"
        );
        let workspaces = fixture.request(Operation::WorkspacesList).unwrap();
        assert!(
            workspaces
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["id"] == workspace)
        );

        for (format, first, second) in [
            ("json", "{\"enabled\":false}", "{\"enabled\":true}"),
            ("yaml", "enabled: false\n", "enabled: true\n"),
        ] {
            let config = new_id().unwrap();
            let create = save(&workspace, &config, first, format, None);
            let correlation = create.correlation_id.clone();
            let saved = fixture.request(Operation::ConfigsCreate(create)).unwrap();
            let revision = saved["revisionId"].as_str().unwrap();
            assert!(saved.get("body").is_none());
            assert_eq!(
                fixture
                    .request(Operation::ConfigsOutcome {
                        workspace_id: workspace.clone(),
                        config_id: config.clone(),
                        correlation_id: correlation
                    })
                    .unwrap()["status"],
                "committed"
            );
            assert_eq!(
                fixture
                    .request(Operation::WorkspacesDelete {
                        workspace_id: workspace.clone()
                    })
                    .unwrap_err()
                    .code,
                "WORKSPACE_NOT_EMPTY"
            );
            let list = fixture
                .request(Operation::ConfigsList {
                    workspace_id: workspace.clone(),
                })
                .unwrap();
            assert_eq!(list.as_array().unwrap().len(), 1);
            assert!(list[0].get("body").is_none());
            assert_eq!(
                fixture
                    .request(Operation::ConfigsGet {
                        workspace_id: workspace.clone(),
                        config_id: config.clone()
                    })
                    .unwrap()["body"],
                first
            );

            let updated = fixture
                .request(Operation::ConfigsUpdate(save(
                    &workspace,
                    &config,
                    second,
                    format,
                    Some(revision),
                )))
                .unwrap();
            let conflict = fixture
                .request(Operation::ConfigsUpdate(save(
                    &workspace,
                    &config,
                    first,
                    format,
                    Some(revision),
                )))
                .unwrap_err();
            assert_eq!(conflict.code, "REVISION_CONFLICT");
            assert_eq!(
                conflict.current_revision.as_deref(),
                updated["revisionId"].as_str()
            );
            assert_eq!(
                fixture
                    .request(Operation::ConfigsDelete(DeleteConfigRequest {
                        workspace_id: workspace.clone(),
                        config_id: config.clone(),
                        expected_revision: revision.into()
                    }))
                    .unwrap_err()
                    .code,
                "REVISION_CONFLICT"
            );
            fixture
                .request(Operation::ConfigsDelete(DeleteConfigRequest {
                    workspace_id: workspace.clone(),
                    config_id: config.clone(),
                    expected_revision: updated["revisionId"].as_str().unwrap().into(),
                }))
                .unwrap();
            assert_eq!(
                fixture
                    .request(Operation::ConfigsGet {
                        workspace_id: workspace.clone(),
                        config_id: config
                    })
                    .unwrap_err()
                    .code,
                "NOT_FOUND"
            );
        }
        let forged = save(
            &workspace,
            &new_id().unwrap(),
            "{\"secret\":{\"$configcenter.secretRef\":{}}}",
            "json",
            None,
        );
        assert_eq!(
            fixture
                .request(Operation::ConfigsCreate(forged))
                .unwrap_err()
                .code,
            "SECRET_BOUNDARY"
        );
        assert_eq!(
            fixture
                .request(Operation::WorkspacesDelete {
                    workspace_id: workspace,
                })
                .unwrap_err()
                .code,
            "WORKSPACE_NOT_EMPTY"
        );
        let empty = fixture
            .request(Operation::WorkspacesCreate {
                name: "empty".into(),
            })
            .unwrap();
        fixture
            .request(Operation::WorkspacesDelete {
                workspace_id: empty["id"].as_str().unwrap().into(),
            })
            .unwrap();
    }

    #[test]
    fn socket_rejects_bad_auth_oversized_malformed_and_truncated_frames() {
        let fixture = Fixture::new();
        let control = Control::default();
        let mut stream = fixture.stream(false);
        let mut hello = [0u8; 36];
        hello[..4].copy_from_slice(MAGIC);
        write_all(&mut stream, &hello, Instant::now() + IO_TIMEOUT, &control).unwrap();
        let mut ack = [1];
        read_exact(&mut stream, &mut ack, Instant::now() + IO_TIMEOUT, &control).unwrap();
        assert_eq!(ack, [0]);

        for (length, body) in [
            ((MAX_FRAME + 1) as u32, b"".as_slice()),
            (1, b"{".as_slice()),
            (10, b"{".as_slice()),
            (0, b"".as_slice()),
        ] {
            let mut stream = fixture.stream(true);
            let deadline = Instant::now() + IO_TIMEOUT;
            write_all(&mut stream, &length.to_be_bytes(), deadline, &control).unwrap();
            write_all(&mut stream, body, deadline, &control).unwrap();
            stream.shutdown(Shutdown::Write).unwrap();
            match read_frame::<Response>(&mut stream, deadline, &control).unwrap() {
                Response::Error { error } => assert_eq!(error.code, "LOCAL_API_PROTOCOL"),
                _ => panic!("invalid frame accepted"),
            }
        }
        assert!(fixture.request(Operation::Health).is_ok());
    }

    #[test]
    fn runtime_lock_keeps_live_socket_and_shutdown_removes_only_owned_files() {
        let mut fixture = Fixture::new();
        let discovery = fixture.discovery();
        assert!(Runtime::start_in(fixture.service.clone(), &fixture.directory).is_err());
        assert!(fixture.request(Operation::Health).is_ok());
        let unrelated = fixture.directory.join("s-0000000000000000");
        fs::write(&unrelated, b"unrelated").unwrap();
        drop(fixture.runtime.take());
        assert!(!fixture.directory.join(discovery.socket).exists());
        assert!(!fixture.directory.join(discovery.token).exists());
        assert!(!fixture.directory.join("endpoint.json").exists());
        assert!(unrelated.exists());
    }

    #[cfg(unix)]
    #[test]
    fn client_rejects_public_permissions_and_linked_credentials() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let fixture = Fixture::new();
        let token = fixture.directory.join(fixture.discovery().token);
        fs::set_permissions(&token, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            fixture.request(Operation::Health).unwrap_err().code,
            "LOCAL_API_PERMISSIONS"
        );
        fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
        let moved = fixture.directory.join("moved-token");
        fs::rename(&token, &moved).unwrap();
        symlink(&moved, &token).unwrap();
        assert_eq!(
            fixture.request(Operation::Health).unwrap_err().code,
            "LOCAL_API_PERMISSIONS"
        );
    }
}
