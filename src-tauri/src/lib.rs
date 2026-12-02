#[cfg(all(feature = "native-test", not(debug_assertions)))]
compile_error!("native-test controls must never be compiled into release artifacts");
pub mod application;
pub mod archive;
pub mod crypto;
pub mod domain;
#[cfg(feature = "native-test")]
mod evidence;
pub mod rest;
pub mod secrets;
pub mod sqlite;
pub mod vault;
pub mod local_api;
mod preference_sync;
mod config_sync;
mod window_state;
use application::ConfigService;
use domain::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::menu::ContextMenu;
use tauri::{Emitter, Manager, State, Webview, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroize;

struct DesktopContextMenu(tauri::menu::Menu<tauri::Wry>);
#[allow(dead_code)] // The managed value owns the native icon for the process lifetime.
struct DesktopTray(tauri::tray::TrayIcon<tauri::Wry>);

fn disable_browser_menu(window: &WebviewWindow) {
    #[cfg(windows)]
    let _ = window.with_webview(|webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            if let Ok(settings) = core.Settings() { let _ = settings.SetAreDefaultContextMenusEnabled(false); }
        }
    });
    #[cfg(not(windows))]
    let _ = window;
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
fn settings_view(
    stored: &crate::sqlite::StoredDesktopSettings,
    autostart_enabled: bool,
) -> DesktopSettingsView {
    DesktopSettingsView {
        close_to_tray: stored.close_to_tray,
        autostart_enabled,
        theme: stored.theme.clone(),
    }
}
#[cfg(not(feature = "native-test"))]
#[derive(Debug, PartialEq, Eq)]
enum AutostartSyncAction {
    None,
    Enable,
    Disable,
}
// The autostart plugin's `is_enabled` only reports whether a registry value exists:
// it cannot see that the stored command still points at a previous install path, so
// an upgraded or moved executable would never be launched. Compare the stored command
// against the running executable instead of trusting `is_enabled` alone.
#[cfg(all(windows, not(feature = "native-test")))]
fn autostart_sync_action(
    enabled: bool,
    registered: Option<&str>,
    os_enabled: bool,
    expected: Option<&str>,
) -> AutostartSyncAction {
    if !enabled {
        return if registered.is_some() {
            AutostartSyncAction::Disable
        } else {
            AutostartSyncAction::None
        };
    }
    match (registered, expected) {
        // First run (or re-registration after an OS cleanup): honour the stored preference.
        (None, Some(_)) => AutostartSyncAction::Enable,
        // The entry exists but launches another executable: migrate it, unless the user
        // disabled autostart in the OS startup settings, which must never be overridden.
        (Some(current), Some(expected)) if current != expected => {
            if os_enabled {
                AutostartSyncAction::Enable
            } else {
                AutostartSyncAction::None
            }
        }
        _ => AutostartSyncAction::None,
    }
}
#[cfg(windows)]
fn current_autostart_command() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|path| format!("\"{}\" --silent", path.display()))
}
fn enable_autostart(app: &tauri::AppHandle) -> Result<(), SafeError> {
    app.autolaunch().enable().map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    #[cfg(windows)] {
        // auto-launch writes the executable without quotes. Program Files paths
        // need an explicit quoted command for reliable Windows startup.
        use windows::{core::PCWSTR, Win32::{Foundation::ERROR_SUCCESS, System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW}}};
        let command = current_autostart_command().ok_or_else(|| SafeError::new("AUTOSTART_ERROR"))?;
        let command: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0".encode_utf16().collect();
        let name: Vec<u16> = "配置中心\0".encode_utf16().collect();
        if unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), PCWSTR(name.as_ptr()),
            REG_SZ.0, Some(command.as_ptr().cast()), (command.len() * 2) as u32) } != ERROR_SUCCESS {
            return Err(SafeError::new("AUTOSTART_ERROR"));
        }
    }
    Ok(())
}
#[cfg(windows)]
fn registered_autostart_command(name: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let mut buffer = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}
#[cfg(not(windows))]
fn registered_autostart_command(_name: &str) -> Option<String> {
    None
}
#[cfg(not(feature = "native-test"))]
fn sync_autostart_registration(app: &tauri::AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let os_enabled = manager.is_enabled().unwrap_or(false);
    #[cfg(windows)]
    let action = autostart_sync_action(
        enabled,
        registered_autostart_command("配置中心").as_deref(),
        os_enabled,
        current_autostart_command().as_deref(),
    );
    #[cfg(not(windows))]
    let action = match (enabled, os_enabled) {
        (true, false) => AutostartSyncAction::Enable,
        (false, true) => AutostartSyncAction::Disable,
        _ => AutostartSyncAction::None,
    };
    match action {
        AutostartSyncAction::Enable => {
            let _ = enable_autostart(app);
        }
        AutostartSyncAction::Disable => {
            let _ = manager.disable();
        }
        AutostartSyncAction::None => {}
    }
}
async fn desktop_settings_view(app: &tauri::AppHandle) -> Result<DesktopSettingsView, SafeError> {
    let state = app.state::<CoreState>();
    let stored = state.service.desktop_settings().await?;
    let autostart_enabled = app
        .autolaunch()
        .is_enabled()
        .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    Ok(settings_view(&stored, autostart_enabled))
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
    if !matches!(input.theme.as_str(), "system" | "light" | "dark") {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    let manager = app.autolaunch();
    let was_enabled = manager
        .is_enabled()
        .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    if input.autostart_enabled {
        // Rewrite on every explicit enable so the entry tracks the executable that is
        // running now, and so this user action clears any OS-level disable.
        enable_autostart(&app)?;
    } else if was_enabled || registered_autostart_command("配置中心").is_some() {
        manager
            .disable()
            .map_err(|_| SafeError::new("AUTOSTART_ERROR"))?;
    }
    if let Err(error) = state
        .service
        .update_desktop_settings(input.close_to_tray, input.autostart_enabled, &input.theme)
        .await
    {
        let _ = if was_enabled {
            enable_autostart(&app)
        } else {
            manager.disable().map_err(|_| SafeError::new("AUTOSTART_ERROR"))
        };
        return Err(error);
    }
    // The adapter's read/write helpers synchronously join the async runtime, so
    // notify from a blocking task rather than a Tokio worker thread.
    if let Ok(handle) = state.preference_sync.handle() {
        tauri::async_runtime::spawn_blocking(move || {
            let _ = handle.local_changed();
        });
    }
    let updated = crate::sqlite::StoredDesktopSettings {
        close_to_tray: input.close_to_tray,
        autostart_enabled: input.autostart_enabled,
        theme: input.theme,
    };
    Ok(settings_view(&updated, input.autostart_enabled))
}
fn preference_sync_view(value: &serde_json::Value) -> PreferenceSyncView {
    PreferenceSyncView {
        registered: value["registered"].as_bool().unwrap_or(false),
        enabled: value["enabled"].as_bool().unwrap_or(false),
        auto_sync: value["auto_sync"].as_bool().unwrap_or(false),
        manager_auto_sync: value["manager_auto_sync"].as_bool().unwrap_or(false),
        last_synced_at: value["last_synced_at"].as_str().map(str::to_owned),
        error_code: value["error_code"].as_str().map(str::to_owned),
        running: value["running"].as_bool().unwrap_or(false),
    }
}
#[tauri::command]
async fn sync_preferences(
    webview: Webview,
    state: State<'_, CoreState>,
    request: PreferenceSyncRequest,
) -> Result<PreferenceSyncView, SafeError> {
    authorize(&webview, &state)?;
    let handles = state.preference_sync.handles()?;
    if matches!(
        request.action,
        PreferenceSyncAction::SetEnabled | PreferenceSyncAction::SetAutoSync
    ) && request.enabled.is_none()
    {
        return Err(SafeError::new("VALIDATION_FAILED"));
    }
    let enabled = request.enabled.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let primary = &handles[0];
        match request.action {
            PreferenceSyncAction::Status => {},
            PreferenceSyncAction::Sync => { primary.sync_now().map_err(|code| SafeError::new(&code))?; },
            PreferenceSyncAction::SetEnabled => {
                for handle in &handles { handle.set_enabled(enabled).map_err(|code| SafeError::new(&code))?; }
            },
            PreferenceSyncAction::SetAutoSync => { primary.set_auto_sync(enabled).map_err(|code| SafeError::new(&code))?; },
        }
        let mut views = handles.iter().map(|handle| handle.status().map(|value| preference_sync_view(&value))
            .map_err(|code| SafeError::new(&code)));
        let mut combined = views.next().unwrap()?;
        for view in views {
            let view = view?;
            combined.registered &= view.registered;
            combined.enabled &= view.enabled;
            combined.auto_sync &= view.auto_sync;
            combined.running |= view.running;
            if combined.error_code.is_none() { combined.error_code = view.error_code; }
        }
        Ok(combined)
    })
    .await
    .map_err(|_| SafeError::new("CLOSED"))?
}

pub struct CoreState {
    pub service: ConfigService,
    local_api: Mutex<Option<local_api::Runtime>>,
    preference_sync: preference_sync::Runtime,
    owned: Mutex<Option<WebviewWindow>>,
    exiting: AtomicBool,
    secrets: Arc<secrets::SecretRequestService>,
    trusted: Mutex<Option<TrustedWindow>>,
    secret_open: AtomicBool,
    exit_pending: AtomicBool,
    startup_error: Mutex<Option<SafeError>>,
    rest: rest::RestInterface,
    import_preview: Mutex<Option<PendingImport>>,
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
#[cfg(target_os = "windows")]
fn window_handle(window: &tauri::Window) -> Result<u64, SafeError> {
    window
        .hwnd()
        .map(|handle| handle.0 as usize as u64)
        .map_err(|_| SafeError::new("ACCESS_DENIED"))
}
#[cfg(target_os = "linux")]
fn window_handle(window: &tauri::Window) -> Result<u64, SafeError> {
    use gtk::glib::object::ObjectType;
    window
        .gtk_window()
        .map(|window| window.as_ptr() as usize as u64)
        .map_err(|_| SafeError::new("ACCESS_DENIED"))
}
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn window_handle(_window: &tauri::Window) -> Result<u64, SafeError> {
    Err(SafeError::new("ACCESS_DENIED"))
}
#[cfg(target_os = "windows")]
fn webview_window_handle(window: &WebviewWindow) -> Result<u64, SafeError> {
    window
        .hwnd()
        .map(|handle| handle.0 as usize as u64)
        .map_err(|_| SafeError::new("ACCESS_DENIED"))
}
#[cfg(target_os = "linux")]
fn webview_window_handle(window: &WebviewWindow) -> Result<u64, SafeError> {
    use gtk::glib::object::ObjectType;
    window
        .gtk_window()
        .map(|window| window.as_ptr() as usize as u64)
        .map_err(|_| SafeError::new("ACCESS_DENIED"))
}
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn webview_window_handle(_window: &WebviewWindow) -> Result<u64, SafeError> {
    Err(SafeError::new("ACCESS_DENIED"))
}
fn trusted_caller(webview: &Webview, state: &CoreState) -> Result<(String, u64), SafeError> {
    let guard = state
        .trusted
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?;
    let trusted = guard
        .as_ref()
        .ok_or_else(|| SafeError::new("ACCESS_DENIED"))?;
    let caller = window_handle(&webview.window())?;
    let owned = webview_window_handle(&trusted.window)?;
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
    disable_browser_menu(&window);
    let owner = match webview_window_handle(&window) {
        Ok(owner) => owner,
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
        ((url.scheme() == "http" && url.host_str() == Some("tauri.localhost"))
            || (cfg!(not(windows)) && url.scheme() == "tauri" && url.host_str() == Some("localhost")))
            && url.port().is_none();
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
    let caller_handle = window_handle(&webview.window())?;
    let owned_handle = webview_window_handle(owned)?;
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
            && webview_window_handle(peer).is_ok_and(|handle| handle == caller_handle)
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
        #[cfg(not(feature = "native-test"))]
        if let Ok(mut runtime) = state.local_api.lock() {
            if runtime.is_none() { *runtime = local_api::Runtime::start(state.service.clone()).ok(); }
        }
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
async fn get_access_token(
    webview: Webview,
    state: State<'_, CoreState>,
) -> Result<AccessTokenView, SafeError> {
    authorize(&webview, &state)?;
    let token = state.rest.current_token().await?;
    Ok(AccessTokenView {
        token: token.to_string(),
        path: state.rest.token_file_path()?,
    })
}
#[tauri::command]
async fn update_access_token(
    webview: Webview,
    state: State<'_, CoreState>,
    mut token: Option<String>,
) -> Result<AccessTokenView, SafeError> {
    let result = async {
        authorize(&webview, &state)?;
        state.rest.set_token(token.as_deref()).await
    }
    .await;
    // 界面令牌仅用于本次设置，用后即清零。
    if let Some(secret) = token.as_mut() {
        secret.zeroize();
    }
    let issued = result?;
    Ok(AccessTokenView {
        token: issued.to_string(),
        path: state.rest.token_file_path()?,
    })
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
async fn delete_config(
    webview: Webview,
    state: State<'_, CoreState>,
    request: serde_json::Value,
) -> Result<(), SafeError> {
    authorize(&webview, &state)?;
    let request = serde_json::from_value(request).map_err(|_| SafeError::new("SECRET_BOUNDARY"))?;
    state.service.delete_config(request).await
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
    let runtime = state.local_api.lock().ok().and_then(|mut runtime| runtime.take());
    drop(runtime);
    state.service.close().await;
    if let Some(window_state) = app.try_state::<window_state::WindowState>() { window_state.flush(); }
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

const IMPORT_PREVIEW_TTL: std::time::Duration = std::time::Duration::from_secs(300);
struct PendingImport {
    id: String,
    path: std::path::PathBuf,
    sha256: String,
    created: std::time::Instant,
}
fn archive_file_name(stamp: &str) -> String {
    let digits: String = stamp.chars().filter(char::is_ascii_digit).take(14).collect();
    if digits.len() == 14 {
        format!("configcenter-export-{}-{}.zip", &digits[..8], &digits[8..])
    } else {
        "configcenter-export.zip".into()
    }
}
fn read_archive_file(path: &std::path::Path) -> Result<Vec<u8>, SafeError> {
    let metadata = std::fs::metadata(path).map_err(|_| SafeError::new("ARCHIVE_READ_FAILED"))?;
    if !metadata.is_file() || metadata.len() > archive::MAX_ARCHIVE_BYTES as u64 {
        return Err(SafeError::new("ARCHIVE_LIMIT"));
    }
    std::fs::read(path).map_err(|_| SafeError::new("ARCHIVE_READ_FAILED"))
}
// Native dialogs are dispatched to the main thread by the plugin; the bounded
// wait keeps a dismissed/broken dialog from hanging the command forever.
async fn chosen_zip_path(receiver: tokio::sync::oneshot::Receiver<Option<tauri_plugin_dialog::FilePath>>) -> Option<std::path::PathBuf> {
    let selected = tokio::time::timeout(std::time::Duration::from_secs(600), receiver)
        .await
        .ok()?
        .ok()?;
    selected.and_then(|file| file.into_path().ok())
}
async fn choose_export_path(
    app: &tauri::AppHandle,
    file_name: String,
) -> Option<std::path::PathBuf> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("导出配置")
        .set_file_name(&file_name)
        .add_filter("ConfigCenter 压缩包", &["zip"])
        .save_file(move |path| {
            let _ = sender.send(path);
        });
    chosen_zip_path(receiver).await
}
async fn choose_import_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("导入配置")
        .add_filter("ConfigCenter 压缩包", &["zip"])
        .pick_file(move |path| {
            let _ = sender.send(path);
        });
    chosen_zip_path(receiver).await
}

#[tauri::command]
async fn export_configs(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<Option<ExportSummaryView>, SafeError> {
    authorize(&webview, &state)?;
    let stamp = state.service.export_timestamp().await?;
    let Some(path) = choose_export_path(&app, archive_file_name(&stamp)).await else {
        return Ok(None);
    };
    let archive = state.service.export_archive().await?;
    std::fs::write(&path, &archive.bytes).map_err(|_| SafeError::new("EXPORT_FAILED"))?;
    Ok(Some(ExportSummaryView {
        path: path.display().to_string(),
        spaces: archive.spaces,
        configs: archive.configs,
        redacted: archive.redacted,
        bytes: archive.bytes.len() as u64,
    }))
}
#[tauri::command]
async fn preview_import(
    webview: Webview,
    state: State<'_, CoreState>,
    app: tauri::AppHandle,
) -> Result<Option<ImportPreviewView>, SafeError> {
    authorize(&webview, &state)?;
    let Some(path) = choose_import_path(&app).await else {
        return Ok(None);
    };
    let bytes = read_archive_file(&path)?;
    let plan = state.service.preview_import(&bytes).await?;
    let preview_id = new_id()?;
    *state
        .import_preview
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))? = Some(PendingImport {
        id: preview_id.clone(),
        path: path.clone(),
        sha256: plan.sha256.clone(),
        created: std::time::Instant::now(),
    });
    Ok(Some(ImportPreviewView {
        preview_id,
        path: path.display().to_string(),
        sha256: plan.sha256,
        bytes: plan.bytes,
        spaces: plan.spaces,
        counts: plan.counts,
    }))
}
#[tauri::command]
async fn commit_import(
    webview: Webview,
    state: State<'_, CoreState>,
    preview_id: String,
) -> Result<ImportResultView, SafeError> {
    authorize(&webview, &state)?;
    let pending = state
        .import_preview
        .lock()
        .map_err(|_| SafeError::new("ACCESS_DENIED"))?
        .take();
    let Some(pending) = pending.filter(|pending| pending.id == preview_id) else {
        return Err(SafeError::new("ARCHIVE_STALE"));
    };
    if pending.created.elapsed() >= IMPORT_PREVIEW_TTL {
        return Err(SafeError::new("ARCHIVE_STALE"));
    }
    let bytes = read_archive_file(&pending.path)?;
    if content_hash_bytes(&bytes) != pending.sha256 {
        return Err(SafeError::new("ARCHIVE_CHANGED"));
    }
    state.service.commit_import(&bytes).await
}

#[cfg(feature = "native-test")]
#[tauri::command]
async fn native_desktop_probe(
    webview: Webview, state: State<'_, CoreState>, app: tauri::AppHandle, action: String,
) -> Result<serde_json::Value, SafeError> {
    authorize(&webview, &state)?;
    let window = app.get_webview_window("main").ok_or_else(|| SafeError::new("CLOSED"))?;
    match action.as_str() {
        "arrange" => {
            window.unmaximize().map_err(|_| SafeError::unsupported())?;
            window.set_size(tauri::PhysicalSize::new(1120, 780)).map_err(|_| SafeError::unsupported())?;
            window.set_position(tauri::PhysicalPosition::new(80, 90)).map_err(|_| SafeError::unsupported())?;
        },
        "restore" => { show_main(&app); let _ = window.unmaximize(); },
        "duplicate" => {
            return tauri::async_runtime::spawn_blocking(|| {
                let mut child = std::process::Command::new(std::env::current_exe().map_err(|_| SafeError::unsupported())?)
                    .arg("--silent").spawn().map_err(|_| SafeError::unsupported())?;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    if let Some(status) = child.try_wait().map_err(|_| SafeError::unsupported())? {
                        return Ok(serde_json::json!({"secondExited":status.success(),"primaryPid":std::process::id(),"secondPid":child.id()}));
                    }
                    if std::time::Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return Err(SafeError::unsupported()); }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }).await.map_err(|_| SafeError::unsupported())?;
        },
        "state" => {},
        _ => return Err(SafeError::unsupported()),
    }
    let size = window.inner_size().map_err(|_| SafeError::unsupported())?;
    let position = window.outer_position().map_err(|_| SafeError::unsupported())?;
    Ok(serde_json::json!({"width":size.width,"height":size.height,"x":position.x,"y":position.y,
        "maximized":window.is_maximized().unwrap_or(false),"minimized":window.is_minimized().unwrap_or(false),
        "visible":window.is_visible().unwrap_or(false),"decorated":window.is_decorated().unwrap_or(true)}))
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
    #[cfg(target_os = "windows")]
    let webview_version = {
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
        version_receive.await.ok().flatten()
    };
    #[cfg(not(target_os = "windows"))]
    let webview_version: Option<String> = None;
    let webview_version = webview_version.ok_or_else(|| SafeError::new("VALIDATION_FAILED"))?;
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
                view.body.trim() == "{}"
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
    #[cfg(target_os = "windows")]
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
    let runtime = state.local_api.lock().ok().and_then(|mut runtime| runtime.take());
    drop(runtime);
    state.service.close().await;
    state.exiting.store(true, Ordering::SeqCst);
    if let Some(window_state) = app.try_state::<window_state::WindowState>() { window_state.flush(); }
    app.exit(if output["passed"] == true { 0 } else { 1 });
    Ok(())
}

#[cfg(feature = "native-test")]
const ALL_COMMANDS: [&str; 28] = [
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
    "test_local_http_request",
    "get_access_token",
    "update_access_token",
    "export_configs",
    "preview_import",
    "commit_import",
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
            || webview_window_handle(peer)? != window_handle(&webview.window())?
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
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == "--silent") {
                show_main(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("配置中心")
                .args(["--silent"])
                .build(),
        )
        .plugin(tauri_plugin_dialog::init());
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
        delete_config,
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
        sync_preferences,
        native_desktop_probe,
        native_test_report,
        native_isolation_report,
        native_isolation_status,
        get_access_token,
        update_access_token,
        export_configs,
        preview_import,
        commit_import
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
        delete_config,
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
        sync_preferences,
        get_access_token,
        update_access_token,
        export_configs,
        preview_import,
        commit_import
    ]);
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(feature = "native-test")]
    {
        // Native fixtures must not activate or share the installed application's
        // single-instance mutex, WebView profile, settings or token files.
        let dataset = std::env::var("CONFIGCENTER_NATIVE_DATASET").expect("native-test requires an isolated dataset");
        context.config_mut().identifier = format!("xyz.131494.configcenter.native-{}", &content_hash(&dataset)[..16]);
    }
    let app=builder.setup(move |app|{
        // The first registered plugin has already acquired process ownership.
        let path=app.path().app_local_data_dir()?.join("development-v1").join("store.sqlite");
        #[cfg(feature="native-test")]
        let path=std::env::var("CONFIGCENTER_NATIVE_DATASET").map(std::path::PathBuf::from).unwrap_or(path);
        let service=tauri::async_runtime::block_on(ConfigService::open(&path))?;
        // Persisted preference wins at startup: both desktop defaults are enabled
        // unless the user explicitly turned them off in the app.
        #[cfg(not(feature="native-test"))]
        let desktop_settings=tauri::async_runtime::block_on(service.desktop_settings())?;
        #[cfg(not(feature="native-test"))]
        sync_autostart_registration(app.handle(), desktop_settings.autostart_enabled);
        #[cfg(feature="native-test")]
        let isolation_baseline=tauri::async_runtime::block_on(async{let space=service.list_workspaces().await?.remove(0);serde_json::to_string(&service.list_configs(&space.id).await?).map_err(|_|SafeError::new("VALIDATION_FAILED"))})?;
        let vault:Arc<dyn vault::VaultPort>=Arc::new(vault::PlatformVault);
        #[cfg(all(feature="native-test", target_os = "windows"))]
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
        #[cfg(not(feature="native-test"))]
        let preference_sync=if startup_error.is_none() { preference_sync::Runtime::start(app.handle(),&service) } else { preference_sync::Runtime::disabled() };
        #[cfg(feature="native-test")]
        let preference_sync=preference_sync::Runtime::disabled();
        #[cfg(not(feature="native-test"))]
        let local_api = if startup_error.is_none() { local_api::Runtime::start(service.clone()).ok() } else { None };
        #[cfg(feature="native-test")]
        let local_api = None;
        #[cfg(feature="native-test")]
        let test_window_state_path = path.with_extension("window.json");
        #[cfg(feature="native-test")]
        let rest = rest::RestInterface::with_token_file(path.with_extension("token.yml"));
        #[cfg(not(feature="native-test"))]
        let rest = rest::RestInterface::new();
        app.manage(CoreState{service,local_api:Mutex::new(local_api),preference_sync,owned:Mutex::new(None),exiting:AtomicBool::new(false),
            secrets,trusted:Mutex::new(None),secret_open:AtomicBool::new(false),exit_pending:AtomicBool::new(false),startup_error:Mutex::new(startup_error),rest,import_preview:Mutex::new(None),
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
            if state.startup_error.lock().is_ok_and(|error| error.is_none()) {
                let _ = tauri::async_runtime::block_on(state.rest.start(state.service.clone()));
            }
        }
        #[cfg(feature="native-test")]
        if std::env::var_os("CONFIGCENTER_NATIVE_SCENARIO").is_some(){app.add_capability(r#"{"identifier":"native-test-only","windows":["main"],"permissions":["allow-native-test-report"]}"#)?;}
        #[cfg(feature="native-test")]
        if std::env::var("CONFIGCENTER_NATIVE_SCENARIO").is_ok_and(|scenario| scenario.starts_with("desktop")) {
            app.add_capability(r#"{"identifier":"native-desktop-only","windows":["main"],"permissions":["allow-native-desktop-probe"]}"#)?;
        }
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
        let tray_exit=MenuItem::with_id(app,"tray-exit","退出应用",true,None::<&str>)?;
        let tray_menu=Menu::with_items(app,&[&tray_open,&PredefinedMenuItem::separator(app)?,&tray_exit])?;
        let mut tray_builder=TrayIconBuilder::with_id("configcenter-tray").tooltip("配置中心").menu(&tray_menu).show_menu_on_left_click(false)
            .on_menu_event(|app,event|match event.id.as_ref(){"tray-open"=>show_main(app),"tray-exit"=>request_exit_confirmation(app),_=>{}})
            .on_tray_icon_event(|tray,event|{if matches!(event,TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}){show_main(tray.app_handle());}});
        if let Some(icon)=app.default_window_icon(){tray_builder=tray_builder.icon(icon.clone());}
        let tray_available = match tray_builder.build(app) {
            Ok(tray) => { app.manage(DesktopTray(tray)); true },
            Err(_) => false,
        };
        let window=WebviewWindowBuilder::new(app,"main",WebviewUrl::App("index.html".into())).devtools(true).decorations(false).resizable(true).visible(false).title("配置中心").inner_size(1366.,900.).min_inner_size(320.,480.).on_navigation(local_origin).on_new_window(|_,_|tauri::webview::NewWindowResponse::Deny)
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
        disable_browser_menu(&window);
        #[cfg(not(feature="native-test"))]
        app.manage(window_state::WindowState::attach(&window, app.path().app_config_dir()?.join("window-state.json")));
        #[cfg(feature="native-test")]
        app.manage(window_state::WindowState::attach(&window, test_window_state_path));
        if !silent || !tray_available { let _ = window.show(); }
        window.on_menu_event(|window,event|{
            if event.id().as_ref()=="open-devtools"&&window.label()=="main"{
                if let Some(main)=window.get_webview_window("main"){main.open_devtools();}
            }
        });
        *app.state::<CoreState>().owned.lock().unwrap()=Some(window);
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
    }).build(context).expect("config-center startup failed");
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
                        Ok(settings) if settings.close_to_tray && handle.try_state::<DesktopTray>().is_some()
                            && !state.secret_open.load(Ordering::SeqCst) => {
                            if let Some(window) = handle.get_webview_window("main") {
                                if let Some(window_state) = handle.try_state::<window_state::WindowState>() {
                                    window_state.capture(&window);
                                    window_state.flush();
                                }
                                let _ = window.hide();
                            }
                        }
                        _ => request_exit_confirmation(&handle),
                    }
                });
            }
        }
        tauri::RunEvent::WindowEvent { label, event, .. } if label == "main" && matches!(event,
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(true)) => {
            if let (Some(window), Some(state)) = (app.get_webview_window("main"), app.try_state::<window_state::WindowState>()) {
                state.capture(&window);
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
#[cfg(all(windows, test, not(feature = "native-test")))]
mod autostart_tests {
    use super::{AutostartSyncAction, autostart_sync_action};
    const CURRENT: &str = r"C:\Program Files\ConfigCenter\configcenter.exe --silent";
    const STALE: &str = r"D:\build\src-tauri\target\debug\configcenter.exe --silent";
    #[test]
    fn stale_registration_is_migrated_and_first_run_is_registered() {
        assert_eq!(AutostartSyncAction::Enable, autostart_sync_action(true, Some(STALE), true, Some(CURRENT)));
        assert_eq!(AutostartSyncAction::Enable, autostart_sync_action(true, None, false, Some(CURRENT)));
    }
    #[test]
    fn current_registration_and_user_disabled_entries_are_left_alone() {
        assert_eq!(AutostartSyncAction::None, autostart_sync_action(true, Some(CURRENT), true, Some(CURRENT)));
        assert_eq!(AutostartSyncAction::None, autostart_sync_action(true, Some(STALE), false, Some(CURRENT)));
        assert_eq!(AutostartSyncAction::None, autostart_sync_action(true, None, false, None));
    }
    #[test]
    fn disabling_removes_any_stored_registration() {
        assert_eq!(AutostartSyncAction::Disable, autostart_sync_action(false, Some(STALE), false, Some(CURRENT)));
        assert_eq!(AutostartSyncAction::Disable, autostart_sync_action(false, Some(CURRENT), true, Some(CURRENT)));
        assert_eq!(AutostartSyncAction::None, autostart_sync_action(false, None, false, Some(CURRENT)));
    }
    #[test]
    fn registry_reader_exposes_the_stored_command_when_present() {
        if let Some(command) = super::registered_autostart_command("配置中心") {
            assert!(command.contains("configcenter.exe") || command.contains("config-center.exe"), "unexpected registration: {command}");
        }
    }
}
