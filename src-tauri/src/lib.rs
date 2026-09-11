#[cfg(all(feature = "native-test", not(debug_assertions)))]
compile_error!("native-test controls must never be compiled into release artifacts");
pub mod application;
pub mod crypto;
pub mod domain;
#[cfg(feature = "native-test")]
mod evidence;
pub mod rest;
pub mod secrets;
pub mod sqlite;
pub mod vault;
use application::ConfigService;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use domain::*;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::menu::ContextMenu;
use tauri::{Emitter, Manager, State, Webview, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;
use zeroize::Zeroize;

struct DesktopContextMenu(tauri::menu::Menu<tauri::Wry>);
#[allow(dead_code)] // The managed value owns the native icon for the process lifetime.
struct DesktopTray(tauri::tray::TrayIcon<tauri::Wry>);

struct LockStatus {
    password_configured: bool,
    locked: bool,
    idle_timeout: Duration,
    last_activity: Instant,
    failures: u8,
    retry_after: Instant,
}
struct AppLock(Mutex<LockStatus>);
impl AppLock {
    fn new(settings: &crate::sqlite::StoredDesktopSettings) -> Self {
        Self(Mutex::new(LockStatus {
            password_configured: settings.password_verifier.is_some(),
            locked: settings.password_verifier.is_some(),
            idle_timeout: Duration::from_secs(settings.idle_timeout_seconds.into()),
            last_activity: Instant::now(),
            failures: 0,
            retry_after: Instant::now(),
        }))
    }
    fn update_settings(&self, settings: &crate::sqlite::StoredDesktopSettings) -> bool {
        self.0.lock().is_ok_and(|mut lock| {
            let was_locked = lock.locked;
            lock.idle_timeout = Duration::from_secs(settings.idle_timeout_seconds.into());
            lock.password_configured = settings.password_verifier.is_some();
            if !lock.password_configured {
                lock.locked = false;
            }
            if lock.password_configured && lock.last_activity.elapsed() >= lock.idle_timeout {
                lock.locked = true;
            }
            !was_locked && lock.locked
        })
    }
    fn record_activity(&self) {
        if let Ok(mut lock) = self.0.lock() {
            if !lock.locked {
                lock.last_activity = Instant::now();
            }
        }
    }
    fn lock_now(&self) -> bool {
        self.0.lock().is_ok_and(|mut lock| {
            if !lock.password_configured || lock.locked {
                return false;
            }
            lock.locked = true;
            true
        })
    }
    fn lock_if_idle(&self) -> bool {
        self.0.lock().is_ok_and(|mut lock| {
            if lock.password_configured
                && !lock.locked
                && lock.last_activity.elapsed() >= lock.idle_timeout
            {
                lock.locked = true;
                true
            } else {
                false
            }
        })
    }
    fn is_locked(&self) -> bool {
        self.0
            .lock()
            .map(|lock| lock.password_configured && lock.locked)
            .unwrap_or(true)
    }
    fn verify_locked(
        lock: &mut LockStatus,
        verifier: &str,
        password: &str,
        unlock: bool,
    ) -> Result<(), SafeError> {
        if !lock.password_configured {
            return Ok(());
        }
        if Instant::now() < lock.retry_after {
            return Err(SafeError::new("PASSWORD_INVALID"));
        }
        let parsed = PasswordHash::new(verifier).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?;
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
        {
            if unlock {
                lock.locked = false;
                lock.last_activity = Instant::now();
            }
            lock.failures = 0;
            lock.retry_after = Instant::now();
            Ok(())
        } else {
            lock.failures = lock.failures.saturating_add(1).min(6);
            lock.retry_after = Instant::now() + Duration::from_secs(1_u64 << lock.failures);
            Err(SafeError::new("PASSWORD_INVALID"))
        }
    }
    fn verify(&self, verifier: &str, password: &str) -> Result<(), SafeError> {
        let mut lock = self.0.lock().map_err(|_| SafeError::new("ACCESS_DENIED"))?;
        Self::verify_locked(&mut lock, verifier, password, false)
    }
    fn verify_and_unlock(&self, verifier: &str, password: &str) -> Result<(), SafeError> {
        let mut lock = self.0.lock().map_err(|_| SafeError::new("ACCESS_DENIED"))?;
        Self::verify_locked(&mut lock, verifier, password, true)
    }
    fn password_set(&self) {
        if let Ok(mut lock) = self.0.lock() {
            lock.password_configured = true;
            lock.locked = false;
            lock.last_activity = Instant::now();
            lock.failures = 0;
        }
    }
}

#[tauri::command]
async fn open_devtools(webview: Webview, state: State<'_, CoreState>) -> Result<(), SafeError> {
    authorize_identity(&webview, &state)?;
    if webview.label() != "main" {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    webview.open_devtools();
    Ok(())
}

#[tauri::command]
async fn show_context_menu(
    webview: Webview,
    state: State<'_, CoreState>,
    menu: State<'_, DesktopContextMenu>,
) -> Result<(), SafeError> {
    authorize_identity(&webview, &state)?;
    if webview.label() != "main" {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    menu.0
        .popup(webview.window().clone())
        .map_err(|_| SafeError::new("UNSUPPORTED"))
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
fn request_exit_confirmation(app: &tauri::AppHandle) {
    let state = app.state::<CoreState>();
    state.exit_pending.store(true, Ordering::SeqCst);
    show_main(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("configcenter:close-requested", ());
    }
}
async fn clear_locked_state(app: &tauri::AppHandle) {
    let state = app.state::<CoreState>();
    state.secrets.invalidate_all().await;
    let trusted = state.trusted.lock().ok().and_then(|guard| {
        guard
            .as_ref()
            .map(|entry| (entry.handle.clone(), entry.owner))
    });
    if let Some((handle, owner)) = trusted {
        let _ = state.secrets.cancel(&handle, owner).await;
        finish_secret(&state, &handle, Err(SafeError::new("APP_LOCKED")));
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.emit("configcenter:locked", ());
    }
}
async fn ensure_unlocked(app: &tauri::AppHandle) -> Result<(), SafeError> {
    let state = app.state::<CoreState>();
    if state.lock.lock_if_idle() {
        clear_locked_state(app).await;
    }
    if state.lock.is_locked() {
        return Err(SafeError::new("APP_LOCKED"));
    }
    Ok(())
}
fn settings_view(
    stored: &crate::sqlite::StoredDesktopSettings,
    autostart_enabled: bool,
    lock: &AppLock,
) -> DesktopSettingsView {
    DesktopSettingsView {
        close_to_tray: stored.close_to_tray,
        autostart_enabled,
        idle_timeout_seconds: stored.idle_timeout_seconds,
        password_configured: stored.password_verifier.is_some(),
        locked: lock.is_locked(),
    }
}
async fn desktop_settings_view(app: &tauri::AppHandle) -> Result<DesktopSettingsView, SafeError> {
    let state = app.state::<CoreState>();
    let stored = state.service.desktop_settings().await?;
    let transitioned = state.lock.update_settings(&stored);
    if transitioned || state.lock.lock_if_idle() {
        clear_locked_state(app).await;
    }
    let autostart_enabled = app
        .autolaunch()
        .is_enabled()
        .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    Ok(settings_view(&stored, autostart_enabled, &state.lock))
}

#[tauri::command]
async fn get_desktop_settings(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<DesktopSettingsView, SafeError> {
    authorize(&webview, &state)?;
    desktop_settings_view(&app).await
}
#[tauri::command]
async fn update_desktop_settings(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    input: DesktopSettingsInput,
) -> Result<DesktopSettingsView, SafeError> {
    authorize(&webview, &state)?;
    ensure_unlocked(&app).await?;
    if !(60..=86_400).contains(&input.idle_timeout_seconds) {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    let stored = state.service.desktop_settings().await?;
    let manager = app.autolaunch();
    let was_enabled = manager
        .is_enabled()
        .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    if input.autostart_enabled != was_enabled {
        let result = if input.autostart_enabled {
            manager.enable()
        } else {
            manager.disable()
        };
        result.map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    }
    if let Err(error) = state
        .service
        .update_desktop_settings(input.close_to_tray, input.idle_timeout_seconds)
        .await
    {
        if input.autostart_enabled != was_enabled {
            let _ = if was_enabled {
                manager.enable()
            } else {
                manager.disable()
            };
        }
        return Err(error);
    }
    let updated = crate::sqlite::StoredDesktopSettings {
        close_to_tray: input.close_to_tray,
        idle_timeout_seconds: input.idle_timeout_seconds,
        password_verifier: stored.password_verifier,
    };
    if state.lock.update_settings(&updated) {
        clear_locked_state(&app).await;
    }
    Ok(settings_view(
        &updated,
        input.autostart_enabled,
        &state.lock,
    ))
}
#[tauri::command]
async fn set_lock_password(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    input: PasswordChangeInput,
) -> Result<DesktopSettingsView, SafeError> {
    authorize(&webview, &state)?;
    let stored = state.service.desktop_settings().await?;
    let autostart_enabled = app
        .autolaunch()
        .is_enabled()
        .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    if input.new_password.chars().count() < 12 || input.new_password.len() > 4096 {
        return Err(SafeError::new("PASSWORD_REQUIRED"));
    }
    if let Some(verifier) = stored.password_verifier.as_deref() {
        let current = input
            .current_password
            .as_deref()
            .ok_or_else(|| SafeError::new("PASSWORD_INVALID"))?;
        state.lock.verify(verifier, current)?;
    }
    let verifier = Argon2::default()
        .hash_password(input.new_password.as_bytes())
        .map_err(|_| SafeError::new("RNG_ERROR"))?
        .to_string();
    state.service.update_password_verifier(verifier).await?;
    state.lock.password_set();
    let updated = crate::sqlite::StoredDesktopSettings {
        close_to_tray: stored.close_to_tray,
        idle_timeout_seconds: stored.idle_timeout_seconds,
        password_verifier: Some(String::new()),
    };
    Ok(settings_view(&updated, autostart_enabled, &state.lock))
}
#[tauri::command]
async fn unlock_app(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    mut password: String,
) -> Result<DesktopSettingsView, SafeError> {
    let result = async {
        authorize(&webview, &state)?;
        let stored = state.service.desktop_settings().await?;
        let autostart_enabled = app
            .autolaunch()
            .is_enabled()
            .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
        let verifier = stored
            .password_verifier
            .as_deref()
            .ok_or_else(|| SafeError::new("VALIDATION_FAILED"))?;
        state.lock.verify_and_unlock(verifier, &password)?;
        Ok(settings_view(&stored, autostart_enabled, &state.lock))
    }
    .await;
    password.zeroize();
    result
}
#[tauri::command]
async fn lock_app(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<(), SafeError> {
    authorize(&webview, &state)?;
    if state.lock.lock_now() {
        clear_locked_state(&app).await;
    }
    Ok(())
}
#[tauri::command]
async fn record_activity(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<(), SafeError> {
    authorize_identity(&webview, &state)?;
    if state.lock.lock_if_idle() {
        clear_locked_state(&app).await;
    } else {
        state.lock.record_activity();
    }
    Ok(())
}

pub struct CoreState {
    pub service: ConfigService,
    owned: Mutex<Option<WebviewWindow>>,
    exiting: AtomicBool,
    secrets: Arc<secrets::SecretRequestService>,
    trusted: Mutex<Option<TrustedWindow>>,
    secret_open: AtomicBool,
    exit_pending: AtomicBool,
    startup_error: Mutex<Option<SafeError>>,
    lock: AppLock,
    rest: rest::RestInterface,
    #[cfg(feature = "native-test")]
    peer: Mutex<Option<WebviewWindow>>,
    #[cfg(feature = "native-test")]
    test_writers: Mutex<std::collections::HashSet<String>>,
    #[cfg(feature = "native-test")]
    test_canaries: Mutex<Vec<zeroize::Zeroizing<String>>>,
    #[cfg(feature = "native-test")]
    test_secret_windows: std::sync::atomic::AtomicUsize,
    #[cfg(feature = "native-test")]
    isolation: Mutex<Vec<serde_json::Value>>,
    #[cfg(feature = "native-test")]
    isolation_baseline: String,
}
struct TrustedWindow {
    window: WebviewWindow,
    handle: String,
    owner: u64,
    result: Option<tokio::sync::oneshot::Sender<Result<ConfigView, SafeError>>>,
}
fn secret_origin(url: &tauri::Url) -> bool {
    let mut main = url.clone();
    if main.path() != "/secret-entry.html" {
        return false;
    }
    main.set_path("/index.html");
    local_origin(&main)
}
fn trusted_caller(webview: &Webview, state: &CoreState) -> Result<(String, u64), SafeError> {
    let guard = state
        .trusted
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let trusted = guard
        .as_ref()
        .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?;
    let caller = webview
        .window()
        .hwnd()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let owned = trusted
        .window
        .hwnd()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    if webview.label() != "secret-entry"
        || webview.window().label() != "secret-entry"
        || !webview.url().is_ok_and(|url| secret_origin(&url))
        || caller != owned
    {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    Ok((trusted.handle.clone(), trusted.owner))
}
fn finish_secret(state: &CoreState, handle: &str, result: Result<ConfigView, SafeError>) {
    if let Ok(mut guard) = state.trusted.lock() {
        if !guard
            .as_ref()
            .is_some_and(|trusted| trusted.handle == handle)
        {
            return;
        }
        if let Some(mut trusted) = guard.take() {
            if let Some(response) = trusted.result.take() {
                let _ = response.send(result);
            }
            let _ = trusted.window.destroy();
        }
    }
    state.secret_open.store(false, Ordering::SeqCst);
    if let Ok(owned) = state.owned.lock() {
        if let Some(main) = owned.as_ref() {
            let _ = main.set_focus();
        }
    }
}
#[tauri::command]
async fn begin_secret_save(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    declaration: secrets::Declaration,
) -> Result<ConfigView, SafeError> {
    authorize(&webview, &state)?;
    ensure_unlocked(&app).await?;
    if state.secret_open.swap(true, Ordering::SeqCst) {
        return Err(SafeError::new("DB_BUSY"));
    }
    let built = WebviewWindowBuilder::new(
        &app,
        "secret-entry",
        WebviewUrl::App("secret-entry.html".into()),
    )
    .devtools(false)
    .title("录入秘密 · 配置中心")
    .inner_size(560., 640.)
    .min_inner_size(320., 400.)
    .visible(false)
    .on_navigation(secret_origin)
    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
    .on_page_load(|window, payload| {
        #[cfg(feature = "native-test")]
        if payload.event() == tauri::webview::PageLoadEvent::Finished {
            if let Ok(scenario) = std::env::var("CONFIGCENTER_NATIVE_SCENARIO") {
                if matches!(scenario.as_str(), "secrets" | "secret-states" | "isolation")
                    || scenario.starts_with("secret-failure-")
                {
                    let count = window
                        .state::<CoreState>()
                        .test_secret_windows
                        .fetch_add(1, Ordering::SeqCst);
                    let mode = if scenario == "secret-states" {
                        if count == 0 { "cancel" } else { "states" }
                    } else if scenario == "isolation" {
                        "isolation"
                    } else {
                        "save"
                    };
                    let _ = window.eval(
                        include_str!("../../scripts/native-secret-entry.js")
                            .replace("__MODE__", &serde_json::to_string(mode).unwrap()),
                    );
                }
            }
        }
        #[cfg(not(feature = "native-test"))]
        let _ = (window, payload);
    })
    .build();
    let window = match built {
        Ok(window) => window,
        Err(_) => {
            state.secret_open.store(false, Ordering::SeqCst);
            return Err(SafeError::new("ACCESS_DENIED"));
        }
    };
    let owner = match window.hwnd() {
        Ok(hwnd) => hwnd.0 as usize as u64,
        Err(_) => {
            let _ = window.destroy();
            state.secret_open.store(false, Ordering::SeqCst);
            return Err(SafeError::new("ACCESS_DENIED"));
        }
    };
    let handle = match state.secrets.begin(declaration, owner).await {
        Ok(handle) => handle,
        Err(error) => {
            let _ = window.destroy();
            state.secret_open.store(false, Ordering::SeqCst);
            return Err(error);
        }
    };
    let (response, result) = tokio::sync::oneshot::channel();
    *state
        .trusted
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))? = Some(TrustedWindow {
        window: window.clone(),
        handle: handle.clone(),
        owner,
        result: Some(response),
    });
    let expiry_app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        let state = expiry_app.state::<CoreState>();
        let cancelled = state.secrets.cancel(&handle, owner).await;
        if cancelled.is_ok() || cancelled.is_err_and(|error| error.code == "SECRET_BOUNDARY") {
            finish_secret(&state, &handle, Err(SafeError::new("SECRET_STALE")));
        }
    });
    let _ = window.show();
    let _ = window.set_focus();
    result
        .await
        .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
}
#[tauri::command]
async fn claim_secret_request(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<secrets::ClaimedRequest, SafeError> {
    let (handle, owner) = trusted_caller(&webview, &state)?;
    state.secrets.claim(&handle, owner).await
}
#[tauri::command]
async fn submit_secret_save(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    input: secrets::PrivateInput,
) -> Result<(), SafeError> {
    ensure_unlocked(&app).await?;
    let (handle, owner) = trusted_caller(&webview, &state)?;
    if input.handle != handle {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    #[cfg(feature = "native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").is_ok_and(|scenario| {
        matches!(scenario.as_str(), "secrets" | "secret-states" | "isolation")
            || scenario.starts_with("secret-failure-")
    }) {
        state
            .test_canaries
            .lock()
            .map_err(|_| SafeError::new("ACCESS_DENIED"))?
            .extend(input.values.iter().cloned().map(zeroize::Zeroizing::new));
    }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<CoreState>();
        let result = state.secrets.submit(input, owner).await;
        let safe = result.as_ref().map(|_| ()).map_err(Clone::clone);
        finish_secret(&state, &handle, result);
        safe
    })
    .await
    .map_err(|_| SafeError::new("OUTCOME_UNKNOWN"))?
}
#[tauri::command]
async fn cancel_secret_save(
    webview: Webview,
    state: State<'_, CoreState>,
    handle: Option<String>,
) -> Result<(), SafeError> {
    let (owned, owner) = trusted_caller(&webview, &state)?;
    if handle.as_ref().is_some_and(|handle| handle != &owned) {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    state.secrets.cancel(&owned, owner).await?;
    finish_secret(&state, &owned, Err(SafeError::new("SECRET_CANCELLED")));
    Ok(())
}
fn local_origin(url: &tauri::Url) -> bool {
    let bundled =
        url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none();
    #[cfg(debug_assertions)]
    let dev =
        url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port() == Some(1420);
    #[cfg(not(debug_assertions))]
    let dev = false;
    (bundled || dev)
        && matches!(url.path(), "/" | "/index.html")
        && url.query().is_none()
        && url.fragment().is_none()
}
fn authorize(webview: &Webview, state: &CoreState) -> Result<(), SafeError> {
    authorize_identity(webview, state)?;
    if let Some(error) = state
        .startup_error
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .as_ref()
    {
        return Err(error.clone());
    }
    Ok(())
}
fn authorize_identity(webview: &Webview, state: &CoreState) -> Result<(), SafeError> {
    let owned = state
        .owned
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let owned = owned
        .as_ref()
        .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?;
    let caller_handle = webview
        .window()
        .hwnd()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let owned_handle = owned.hwnd().map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    if !webview.url().is_ok_and(|url| local_origin(&url)) {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    if webview.label() == "main"
        && webview.window().label() == "main"
        && caller_handle == owned_handle
    {
        return Ok(());
    }
    #[cfg(feature = "native-test")]
    if let Some(peer) = state
        .peer
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .as_ref()
    {
        if webview.label() == "conflict-peer"
            && webview.window().label() == "conflict-peer"
            && peer.hwnd().is_ok_and(|h| h == caller_handle)
        {
            return Ok(());
        }
    }
    Err(SafeError::new("ACCESS_DENIED"))
}
#[tauri::command]
async fn list_workspaces(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<Vec<Workspace>, SafeError> {
    authorize_identity(&webview, &state)?;
    let needs_retry = state
        .startup_error
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .is_some();
    if needs_retry {
        state.secrets.authenticate_stored().await?;
        state
            .startup_error
            .lock()
            .map_err(|_| SafeError::new("ACCESS_DENIED"))?
            .take();
    }
    authorize(&webview, &state)?;
    state.service.list_workspaces().await
}
#[tauri::command]
async fn get_workspace(
    webview: Webview,
    state: State<'_, CoreState>,
    workspace_id: String,
) -> Result<Option<Workspace>, SafeError> {
    authorize(&webview, &state)?;
    state.service.get_workspace(&workspace_id).await
}
#[tauri::command]
async fn create_workspace(
    webview: Webview,
    state: State<'_, CoreState>,
    request: CreateWorkspaceRequest,
) -> Result<Workspace, SafeError> {
    authorize(&webview, &state)?;
    state.service.create_workspace(request).await
}
#[tauri::command]
async fn rename_workspace(
    webview: Webview,
    state: State<'_, CoreState>,
    request: RenameWorkspaceRequest,
) -> Result<Workspace, SafeError> {
    authorize(&webview, &state)?;
    state.service.rename_workspace(request).await
}
#[tauri::command]
async fn delete_workspace(
    webview: Webview,
    state: State<'_, CoreState>,
    request: DeleteWorkspaceRequest,
) -> Result<(), SafeError> {
    authorize(&webview, &state)?;
    state.service.delete_workspace(request).await
}
#[tauri::command]
async fn get_local_http_status(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<RestInterfaceStatus, SafeError> {
    authorize(&webview, &state)?;
    Ok(state.rest.status().await)
}
#[tauri::command]
async fn start_local_http_interface(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<RestInterfaceStatus, SafeError> {
    authorize(&webview, &state)?;
    if let Some(error) = state
        .startup_error
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .as_ref()
    {
        return Err(error.clone());
    }
    state.rest.start(state.service.clone()).await
}
#[tauri::command]
async fn stop_local_http_interface(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<RestInterfaceStatus, SafeError> {
    authorize(&webview, &state)?;
    state.rest.stop().await;
    Ok(state.rest.status().await)
}
#[tauri::command]
async fn test_local_http_request(
    webview: Webview,
    state: State<'_, CoreState>,
    path: Option<String>,
    mut token: Option<String>,
) -> Result<rest::LocalHttpTestResult, SafeError> {
    let result = async {
        authorize(&webview, &state)?;
        state
            .rest
            .test_request(path.as_deref(), token.as_deref())
            .await
    }
    .await;
    // 界面令牌仅用于本次测试，用后即清零。
    if let Some(secret) = token.as_mut() {
        secret.zeroize();
    }
    result
}
#[tauri::command]
async fn list_configs(
    webview: Webview,
    state: State<'_, CoreState>,
    workspace_id: String,
) -> Result<Vec<ConfigView>, SafeError> {
    authorize(&webview, &state)?;
    state.service.list_configs(&workspace_id).await
}
#[tauri::command]
async fn read_config(
    webview: Webview,
    state: State<'_, CoreState>,
    workspace_id: String,
    config_id: String,
    outcome_correlation_id: Option<String>,
) -> Result<ReadConfigResult, SafeError> {
    authorize(&webview, &state)?;
    #[cfg(feature = "native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref() == Ok("editor") {
        // Explicit adapter-fault injection, not evidence of a real disk failure.
        static FIRST_READ: AtomicBool = AtomicBool::new(true);
        if FIRST_READ.swap(false, Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            return Err(SafeError::new("READ_FAILED"));
        }
    }
    state
        .service
        .read_with_outcome(&workspace_id, &config_id, outcome_correlation_id.as_deref())
        .await
}
#[tauri::command]
async fn create_config(
    webview: Webview,
    state: State<'_, CoreState>,
    request: serde_json::Value,
) -> Result<ConfigView, SafeError> {
    authorize(&webview, &state)?;
    let request = serde_json::from_value(request).map_err(|_| SafeError::new("SECRET_BOUNDARY"))?;
    state.service.create_config(request).await
}
#[tauri::command]
async fn update_config(
    webview: Webview,
    state: State<'_, CoreState>,
    request: serde_json::Value,
) -> Result<ConfigView, SafeError> {
    authorize(&webview, &state)?;
    #[cfg(feature = "native-test")]
    state
        .test_writers
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .insert(webview.label().into());
    let request = serde_json::from_value(request).map_err(|_| SafeError::new("SECRET_BOUNDARY"))?;
    #[cfg(feature = "native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref() == Ok("outcomes-before") {
        return Err(SafeError::new("OUTCOME_UNKNOWN"));
    }
    let committed = state.service.update_config(request).await?;
    #[cfg(feature = "native-test")]
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref() == Ok("outcomes-after") {
        return Err(SafeError::new("OUTCOME_UNKNOWN"));
    }
    Ok(committed)
}
#[tauri::command]
async fn confirm_exit(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<(), SafeError> {
    authorize_identity(&webview, &state)?;
    if !state.exit_pending.swap(false, Ordering::SeqCst) {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    state.rest.stop().await;
    state.service.close().await;
    state.exiting.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}
#[tauri::command]
async fn cancel_exit_confirmation(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<(), SafeError> {
    authorize_identity(&webview, &state)?;
    state.exit_pending.store(false, Ordering::SeqCst);
    Ok(())
}

#[cfg(feature = "native-test")]
#[tauri::command]
async fn native_test_report(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    report: serde_json::Value,
) -> Result<(), SafeError> {
    authorize(&webview, &state)?;
    let scenario = std::env::var("CONFIGCENTER_NATIVE_SCENARIO")
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let (version_send, version_receive) = tokio::sync::oneshot::channel();
    webview
        .with_webview(move |native| {
            // Infer the PWSTR ABI type from WebView2's own windows-core version.
            let mut pointer = Default::default();
            let version = unsafe {
                let result = native.environment().BrowserVersionString(&mut pointer);
                let value = if result.is_ok() && !pointer.is_null() {
                    pointer.to_string().ok()
                } else {
                    None
                };
                windows::Win32::System::Com::CoTaskMemFree(Some(pointer.0.cast()));
                value
            };
            let _ = version_send.send(version);
        })
        .map_err(|_| SafeError::new("VALIDATION_FAILED"))?;
    let webview_version = version_receive
        .await
        .ok()
        .flatten()
        .ok_or_else(|| SafeError::new("VALIDATION_FAILED"))?;
    let mut output = serde_json::json!({"pid":std::process::id(),"scenario":scenario,"passed":false,"uiSaveActions":report["uiSaveActions"],"error":report["error"]});
    if report["passed"] == true {
        let workspace = state.service.list_workspaces().await?.remove(0);
        let id = report["configId"]
            .as_str()
            .ok_or_else(|| SafeError::new("VALIDATION_FAILED"))?;
        let view = state
            .service
            .read_config(&workspace.id, id)
            .await?
            .ok_or_else(|| SafeError::new("READ_FAILED"))?;
        let evidence = state.service.connection_evidence().await?;
        let secret_failure = scenario.starts_with("secret-failure-");
        let secret_scenario = scenario.starts_with("secrets")
            || scenario.starts_with("isolation")
            || matches!(scenario.as_str(), "secret-states" | "startup-recovery")
            || secret_failure;
        if secret_scenario {
            state.secrets.authenticate_stored().await?;
        }
        let passed = view.revision_id == report["revisionId"].as_str().unwrap_or("")
            && view.body_hash == report["bodyText"].as_str().unwrap_or("")
            && if secret_scenario && !secret_failure {
                view.body.contains("$configcenter.secretRef")
            } else {
                view.body == "{}"
            };
        output = serde_json::json!({"pid":std::process::id(),"scenario":scenario,"passed":passed,"uiSaveActions":report["uiSaveActions"],"configId":view.config_id,"revisionId":view.revision_id,"bodyHash":view.body_hash,"datasetId":view.dataset_id,"connection":evidence,"uiAssertions":report["assertions"]});
        output["nativeWriteCallers"] = serde_json::json!(
            state
                .test_writers
                .lock()
                .map_err(|_| SafeError::new("ACCESS_DENIED"))?
                .len()
        );
        if scenario == "isolation" {
            output["isolation"] = serde_json::json!(
                *state
                    .isolation
                    .lock()
                    .map_err(|_| SafeError::new("ACCESS_DENIED"))?
            );
        }
        if secret_scenario {
            output["vaultProvenance"] =
                serde_json::json!(if secret_failure || scenario == "startup-recovery" {
                    "port-injection"
                } else {
                    "native"
                });
            if scenario == "startup-recovery" {
                output["startupAuthRecovered"] = serde_json::json!(
                    state
                        .startup_error
                        .lock()
                        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
                        .is_none()
                );
            }
            let canaries = state
                .test_canaries
                .lock()
                .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
            let safe_bytes =
                serde_json::to_vec(&view).map_err(|_| SafeError::new("VALIDATION_FAILED"))?;
            let dataset = std::path::PathBuf::from(
                std::env::var("CONFIGCENTER_NATIVE_DATASET")
                    .map_err(|_| SafeError::new("ACCESS_DENIED"))?,
            );
            let mut surfaces = vec![
                safe_bytes,
                serde_json::to_vec(&report).map_err(|_| SafeError::new("VALIDATION_FAILED"))?,
                serde_json::to_vec(&output).map_err(|_| SafeError::new("VALIDATION_FAILED"))?,
                std::env::args().collect::<Vec<_>>().join(" ").into_bytes(),
                webview
                    .url()
                    .map_err(|_| SafeError::new("ACCESS_DENIED"))?
                    .as_str()
                    .as_bytes()
                    .to_vec(),
            ];
            for suffix in ["", "-wal", "-shm"] {
                let file = std::path::PathBuf::from(format!("{}{suffix}", dataset.display()));
                if let Ok(bytes) = std::fs::read(file) {
                    surfaces.push(bytes);
                }
            }
            let scan = surfaces.iter().all(|bytes| {
                !evidence::contains_private(bytes, "CC_NATIVE_CANARY_")
                    && canaries
                        .iter()
                        .all(|canary| !evidence::contains_private(bytes, canary))
            });
            output["scannedSurfaces"] = serde_json::json!([
                "ordinary-dto",
                "renderer-report",
                "native-report",
                "argv",
                "url",
                "db",
                "wal-if-present",
                "shm-if-present"
            ]);
            output["canaryScan"] = serde_json::json!(scan);
            output["trustedSubmit"] = serde_json::json!(!canaries.is_empty());
            output["authenticated"] = serde_json::json!(true);
            if !scan {
                output["passed"] = serde_json::json!(false);
            }
        }
    }
    if scenario == "secrets-reopen" && output["passed"] == true {
        vault::WindowsTestVault::new(state.service.dataset_id())?.cleanup()?;
    }
    output["webview2Version"] = serde_json::json!(webview_version);
    let path =
        std::env::var("CONFIGCENTER_NATIVE_REPORT").map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    std::fs::write(
        path,
        serde_json::to_vec_pretty(&output).map_err(|_| SafeError::new("VALIDATION_FAILED"))?,
    )
    .map_err(|_| SafeError::new("DISK_WRITE_FAILED"))?;
    if scenario == "isolation-exit" && output["passed"] == true {
        return Ok(());
    }
    state.service.close().await;
    state.exiting.store(true, Ordering::SeqCst);
    app.exit(if output["passed"] == true { 0 } else { 1 });
    Ok(())
}

#[cfg(feature = "native-test")]
const ALL_COMMANDS: [&str; 27] = [
    "list_workspaces",
    "get_workspace",
    "create_workspace",
    "rename_workspace",
    "delete_workspace",
    "list_configs",
    "read_config",
    "create_config",
    "update_config",
    "get_local_http_status",
    "start_local_http_interface",
    "stop_local_http_interface",
    "confirm_exit",
    "cancel_exit_confirmation",
    "begin_secret_save",
    "open_devtools",
    "show_context_menu",
    "claim_secret_request",
    "submit_secret_save",
    "cancel_secret_save",
    "get_desktop_settings",
    "update_desktop_settings",
    "set_lock_password",
    "unlock_app",
    "lock_app",
        "record_activity",
    "test_local_http_request",
];
#[cfg(feature = "native-test")]
struct StartupFaultVault {
    inner: Arc<dyn vault::VaultPort>,
    fail: AtomicBool,
}
#[cfg(feature = "native-test")]
impl vault::VaultPort for StartupFaultVault {
    fn read(&self, target: &str) -> Result<zeroize::Zeroizing<Vec<u8>>, vault::VaultError> {
        if self.fail.swap(false, Ordering::SeqCst) {
            Err(vault::VaultError::Unavailable)
        } else {
            self.inner.read(target)
        }
    }
    fn write(&self, target: &str, value: &[u8]) -> Result<(), vault::VaultError> {
        self.inner.write(target, value)
    }
}
#[cfg(feature = "native-test")]
fn isolation_probe(app: &tauri::AppHandle, label: &str) -> tauri::Result<()> {
    let commands = if label == "isolation-probe" {
        ALL_COMMANDS.as_slice()
    } else {
        &ALL_COMMANDS[10..]
    };
    let script = include_str!("../../scripts/native-isolation.js")
        .replace("__COMMANDS__", &serde_json::to_string(commands).unwrap());
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("ConfigCenter authority test")
        .visible(false)
        .on_navigation(local_origin)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_page_load(move |window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = window.eval(&script);
            }
        })
        .build()?;
    *app.state::<CoreState>().peer.lock().unwrap() = Some(window);
    Ok(())
}
#[cfg(feature = "native-test")]
#[tauri::command]
async fn native_isolation_status(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<usize, SafeError> {
    authorize(&webview, &state)?;
    Ok(state
        .isolation
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .len())
}
#[cfg(feature = "native-test")]
#[tauri::command]
async fn native_isolation_report(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
    cases: Vec<serde_json::Value>,
    navigation_stayed: bool,
) -> Result<(), SafeError> {
    if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref() != Ok("isolation") {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    let label = webview.label().to_owned();
    if trusted_caller(&webview, &state).is_ok() {
        let expected = [
            "list_workspaces",
            "list_configs",
            "read_config",
            "create_config",
            "update_config",
            "confirm_exit",
            "cancel_exit_confirmation",
            "begin_secret_save",
            "open_devtools",
            "show_context_menu",
            "cross-submit",
            "cross-cancel",
            "repeat-claim",
        ];
        if cases.len() != expected.len()
            || cases
                .iter()
                .zip(expected)
                .any(|(case, name)| case["command"] != name || case["denied"] != true)
        {
            return Err(SafeError::new("ACCESS_DENIED"));
        }
        state.isolation.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?.push(serde_json::json!({"caller":"owned-secret-entry","cases":cases,"noBusinessMutation":true}));
        return Ok(());
    }
    {
        let peer = state
            .peer
            .lock()
            .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
        let peer = peer
            .as_ref()
            .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?;
        if peer.label() != label
            || peer.hwnd().map_err(|_| SafeError::new("ACCESS_DENIED"))?
                != webview
                    .window()
                    .hwnd()
                    .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        {
            return Err(SafeError::new("ACCESS_DENIED"));
        }
    }
    let expected = if label == "isolation-probe" {
        ALL_COMMANDS.as_slice()
    } else if label == "secret-entry" {
        &ALL_COMMANDS[10..]
    } else {
        return Err(SafeError::new("ACCESS_DENIED"));
    };
    if cases.len() != expected.len()
        || cases
            .iter()
            .zip(expected)
            .any(|(case, name)| case["command"] != *name || case["denied"] != true)
        || !navigation_stayed
        || !webview.url().is_ok_and(|url| local_origin(&url))
        || app.webview_windows().len() != 2
    {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    let space = state.service.list_workspaces().await?.remove(0);
    let rows = state.service.list_configs(&space.id).await?;
    if rows.len() != 1
        || serde_json::to_string(&rows).map_err(|_| SafeError::new("VALIDATION_FAILED"))?
            != state.isolation_baseline
        || state.service.repository.has_keysets().await?
    {
        return Err(SafeError::new("ACCESS_DENIED"));
    }
    let window = state
        .peer
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .take()
        .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?;
    window
        .destroy()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    if label == "isolation-probe" {
        isolation_probe(&app, "secret-entry").map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    }
    state.isolation.lock().map_err(|_|SafeError::new("ACCESS_DENIED"))?.push(serde_json::json!({"caller":label,"cases":cases,"noBusinessMutation":true,"remoteNavigationDenied":true,"newWindowDenied":true}));
    Ok(())
}

pub fn run() {
    let silent = std::env::args().skip(1).any(|arg| arg == "--silent");
    let builder = tauri::Builder::default()
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--silent"])
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == "--silent") {
                show_main(app);
            }
        }));
    #[cfg(feature = "native-test")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        list_workspaces,
        get_workspace,
        create_workspace,
        rename_workspace,
        delete_workspace,
        list_configs,
        read_config,
        create_config,
        update_config,
        get_local_http_status,
        start_local_http_interface,
        stop_local_http_interface,
        test_local_http_request,
        confirm_exit,
        cancel_exit_confirmation,
        begin_secret_save,
        open_devtools,
        show_context_menu,
        claim_secret_request,
        submit_secret_save,
        cancel_secret_save,
        get_desktop_settings,
        update_desktop_settings,
        set_lock_password,
        unlock_app,
        lock_app,
        record_activity,
        native_test_report,
        native_isolation_report,
        native_isolation_status
    ]);
    #[cfg(not(feature = "native-test"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        list_workspaces,
        get_workspace,
        create_workspace,
        rename_workspace,
        delete_workspace,
        list_configs,
        read_config,
        create_config,
        update_config,
        get_local_http_status,
        start_local_http_interface,
        stop_local_http_interface,
        test_local_http_request,
        confirm_exit,
        cancel_exit_confirmation,
        begin_secret_save,
        open_devtools,
        show_context_menu,
        claim_secret_request,
        submit_secret_save,
        cancel_secret_save,
        get_desktop_settings,
        update_desktop_settings,
        set_lock_password,
        unlock_app,
        lock_app,
        record_activity
    ]);
    let app=builder.setup(move |app|{
        // The first registered plugin has already acquired process ownership.
        let path=app.path().app_local_data_dir()?.join("development-v1").join("store.sqlite");
        #[cfg(feature="native-test")]
        let path=std::env::var("CONFIGCENTER_NATIVE_DATASET").map(std::path::PathBuf::from).unwrap_or(path);
        let service=tauri::async_runtime::block_on(ConfigService::open(&path))?;
        let desktop_settings=tauri::async_runtime::block_on(service.desktop_settings())?;
        #[cfg(feature="native-test")]
        let isolation_baseline=tauri::async_runtime::block_on(async{let space=service.list_workspaces().await?.remove(0);serde_json::to_string(&service.list_configs(&space.id).await?).map_err(|_|SafeError::new("VALIDATION_FAILED"))})?;
        let vault:Arc<dyn vault::VaultPort>=Arc::new(vault::WindowsCredentialVault);
        #[cfg(feature="native-test")]
        let vault:Arc<dyn vault::VaultPort>=if std::env::var_os("CONFIGCENTER_NATIVE_DATASET").is_some(){Arc::new(vault::WindowsTestVault::new(service.dataset_id())?)}else{vault};
        #[cfg(feature="native-test")]
        let vault:Arc<dyn vault::VaultPort>=match std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref(){
            Ok("secret-failure-locked")=>Arc::new(vault::FaultVault(vault::VaultError::Locked)),
            Ok("secret-failure-denied")=>Arc::new(vault::FaultVault(vault::VaultError::Denied)),
            Ok("secret-failure-unavailable")=>Arc::new(vault::FaultVault(vault::VaultError::Unavailable)),
            Ok("secret-failure-cancelled")=>Arc::new(vault::FaultVault(vault::VaultError::Cancelled)),_=>vault,
        };
        #[cfg(feature="native-test")]
        let vault:Arc<dyn vault::VaultPort>=if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("startup-recovery"){Arc::new(StartupFaultVault{inner:vault,fail:AtomicBool::new(true)})}else{vault};
        let secrets=Arc::new(secrets::SecretRequestService::new(service.clone(),vault));
        let startup_error=tauri::async_runtime::block_on(secrets.authenticate_stored()).err();
        app.manage(CoreState{service,owned:Mutex::new(None),exiting:AtomicBool::new(false),
            secrets,trusted:Mutex::new(None),secret_open:AtomicBool::new(false),exit_pending:AtomicBool::new(false),startup_error:Mutex::new(startup_error),lock:AppLock::new(&desktop_settings),rest:rest::RestInterface::new(),
            #[cfg(feature="native-test")]
            peer:Mutex::new(None),
            #[cfg(feature="native-test")]
            test_writers:Mutex::new(std::collections::HashSet::new()),
            #[cfg(feature="native-test")]
            test_canaries:Mutex::new(Vec::new()),
            #[cfg(feature="native-test")]
            test_secret_windows:std::sync::atomic::AtomicUsize::new(0),
            #[cfg(feature="native-test")]
            isolation:Mutex::new(Vec::new()),
            #[cfg(feature="native-test")]
            isolation_baseline,
        });
        // 查询 API 开关默认开启：仅绑定 127.0.0.1:6329，占用时保持关闭并由 UI 显示手动启动入口。
        {
            let state = app.state::<CoreState>();
            let _ = tauri::async_runtime::block_on(state.rest.start(state.service.clone()));
        }
        #[cfg(feature="native-test")]
        if std::env::var_os("CONFIGCENTER_NATIVE_SCENARIO").is_some(){app.add_capability(r#"{"identifier":"native-test-only","windows":["main"],"permissions":["allow-native-test-report"]}"#)?;}
        #[cfg(feature="native-test")]
        if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("isolation"){
            app.add_capability(r#"{"identifier":"native-isolation-collector","windows":["isolation-probe","secret-entry"],"permissions":["allow-native-isolation-report"]}"#)?;
            app.add_capability(r#"{"identifier":"native-isolation-status","windows":["main"],"permissions":["allow-native-isolation-status"]}"#)?;
        }
        let devtools=MenuItem::with_id(app,"open-devtools","Open DevTool",true,None::<&str>)?;
        app.manage(DesktopContextMenu(Menu::with_items(app,&[
            &PredefinedMenuItem::cut(app,None)?,
            &PredefinedMenuItem::copy(app,None)?,
            &PredefinedMenuItem::paste(app,None)?,
            &PredefinedMenuItem::select_all(app,None)?,
            &PredefinedMenuItem::separator(app)?,
            &devtools,
        ])?));
        let tray_open=MenuItem::with_id(app,"tray-open","打开配置中心",true,None::<&str>)?;
        let tray_lock=MenuItem::with_id(app,"tray-lock","锁定秘密",true,None::<&str>)?;
        let tray_exit=MenuItem::with_id(app,"tray-exit","退出应用",true,None::<&str>)?;
        let tray_menu=Menu::with_items(app,&[&tray_open,&tray_lock,&PredefinedMenuItem::separator(app)?,&tray_exit])?;
        let mut tray_builder=TrayIconBuilder::with_id("configcenter-tray").tooltip("配置中心").menu(&tray_menu).show_menu_on_left_click(false)
            .on_menu_event(|app,event|match event.id.as_ref(){"tray-open"=>show_main(app),"tray-lock"=>{let handle=app.clone();tauri::async_runtime::spawn(async move{let state=handle.state::<CoreState>();if state.lock.lock_now(){clear_locked_state(&handle).await;}});},"tray-exit"=>request_exit_confirmation(app),_=>{}})
            .on_tray_icon_event(|tray,event|{if matches!(event,TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}){show_main(tray.app_handle());}});
        if let Some(icon)=app.default_window_icon(){tray_builder=tray_builder.icon(icon.clone());}
        app.manage(DesktopTray(tray_builder.build(app)?));
        let window=WebviewWindowBuilder::new(app,"main",WebviewUrl::App("index.html".into())).devtools(true).visible(!silent).title("配置中心").inner_size(1366.,900.).min_inner_size(320.,480.).on_navigation(local_origin).on_new_window(|_,_|tauri::webview::NewWindowResponse::Deny)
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
        window.on_menu_event(|window,event|{
            if event.id().as_ref()=="open-devtools"&&window.label()=="main"{
                if let Some(main)=window.get_webview_window("main"){main.open_devtools();}
            }
        });
        *app.state::<CoreState>().owned.lock().unwrap()=Some(window);
        let idle_app=app.handle().clone();tauri::async_runtime::spawn(async move{loop{tokio::time::sleep(Duration::from_secs(15)).await;let state=idle_app.state::<CoreState>();if state.lock.lock_if_idle(){clear_locked_state(&idle_app).await;}}});
        #[cfg(feature="native-test")]
        if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").as_deref()==Ok("isolation"){isolation_probe(app.handle(),"isolation-probe")?;}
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
    app.run(|app, event| match event {
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            api.prevent_close();
            if label == "secret-entry" {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<CoreState>();
                    let identity = state
                        .trusted
                        .lock()
                        .ok()
                        .and_then(|guard| guard.as_ref().map(|t| (t.handle.clone(), t.owner)));
                    if let Some((handle, owner)) = identity {
                        if state.secrets.cancel(&handle, owner).await.is_ok() {
                            finish_secret(&state, &handle, Err(SafeError::new("SECRET_CANCELLED")));
                        }
                    }
                });
            } else if label == "main" {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<CoreState>();
                    match state.service.desktop_settings().await {
                        Ok(settings) if settings.close_to_tray => {
                            if let Some(window) = handle.get_webview_window("main") {
                                let _ = window.hide();
                            }
                        }
                        _ => request_exit_confirmation(&handle),
                    }
                });
            }
        }
        tauri::RunEvent::ExitRequested { api, .. } => {
            if !app.state::<CoreState>().exiting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        _ => {}
    });
}
