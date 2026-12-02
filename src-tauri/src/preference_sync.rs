//! Portable desktop preferences synchronized through the shared application bridge.
//! Autostart stays local: it describes an OS registration for this machine.
use crate::{application::ConfigService, domain::SafeError};
use ai_config_sync::{ConfigAdapter, SyncHandle, SyncOptions};
use serde_json::Value;
use std::sync::Arc;
use tauri::{Emitter, Manager};

const CHANGED_EVENT: &str = "configcenter:preferences-changed";

struct SettingsAdapter {
    service: ConfigService,
    app: tauri::AppHandle,
}

impl ConfigAdapter for SettingsAdapter {
    fn read(&self) -> ai_config_sync::Result<Value> {
        tauri::async_runtime::block_on(self.service.preference_export())
            .map_err(|_| "SYNC_STORAGE".into())
    }

    fn apply(&self, value: Value, expected_sha256: &str) -> ai_config_sync::Result<()> {
        tauri::async_runtime::block_on(self.service.apply_preferences(value, expected_sha256))
            .map_err(|error| match error.code.as_str() {
                "SYNC_LOCAL_CHANGED" | "SYNC_SETTINGS" => error.code,
                _ => "SYNC_STORAGE".into(),
            })?;
        // The main window refreshes its theme and tray preference from this event.
        let _ = self.app.emit(CHANGED_EVENT, ());
        Ok(())
    }
}

pub struct Runtime {
    handle: Option<SyncHandle>,
    configs: Option<SyncHandle>,
    error: Option<&'static str>,
}

impl Runtime {
    pub fn start(app: &tauri::AppHandle, service: &ConfigService) -> Self {
        let state_dir = match app.path().app_config_dir() {
            Ok(path) => path,
            Err(_) => {
                return Self {
                    handle: None,
                    configs: None,
                    error: Some("SYNC_CONFIG"),
                };
            }
        };
        let options = SyncOptions {
            app_id: "configcenter".into(),
            app_name: "配置中心 (config-center)".into(),
            config_id: "desktop-preferences".into(),
            label: "Portable desktop preferences".into(),
            state_dir: state_dir.clone(),
        };
        let adapter = Arc::new(SettingsAdapter {
            service: service.clone(),
            app: app.clone(),
        });
        match ai_config_sync::start(options, adapter) {
            Ok(handle) => match crate::config_sync::start(app, service, state_dir) {
                Ok(configs) => Self { handle: Some(handle), configs: Some(configs), error: None },
                Err(_) => Self { handle: Some(handle), configs: None, error: Some("SYNC_CONFIG") },
            },
            Err(code) => Self {
                handle: None,
                configs: None,
                error: Some(if code == "SYNC_BUSY" {
                    "SYNC_BUSY"
                } else {
                    "SYNC_CONFIG"
                }),
            },
        }
    }

    pub fn handle(&self) -> Result<SyncHandle, SafeError> {
        self.handle
            .clone()
            .ok_or_else(|| SafeError::new(self.error.unwrap_or("SYNC_CONFIG")))
    }

    pub fn handles(&self) -> Result<Vec<SyncHandle>, SafeError> {
        let handle = self.handle()?;
        let configs = self.configs.clone().ok_or_else(|| SafeError::new(self.error.unwrap_or("SYNC_CONFIG")))?;
        Ok(vec![handle, configs])
    }

    pub fn disabled() -> Self {
        Self {
            handle: None,
            configs: None,
            error: Some("SYNC_UNAVAILABLE"),
        }
    }
}
