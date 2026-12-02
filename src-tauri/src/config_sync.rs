//! Portable ordinary configurations. SQLite is the writer; config.yaml is a CAS-guarded mirror.
use crate::{application::ConfigService, domain::*};
use ai_config_sync::{ConfigAdapter, SyncHandle, SyncOptions};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::Emitter;
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader};

const MAX_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SyncConfig {
    pub space: String,
    pub name: String,
    pub format: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    pub version: u8,
    pub configs: Vec<SyncConfig>,
}

impl Snapshot {
    pub fn parse(value: Value) -> Result<Self, SafeError> {
        let snapshot: Self =
            serde_json::from_value(value).map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        if snapshot.version != 1 {
            return Err(SafeError::new("SYNC_SETTINGS"));
        }
        let mut names = HashSet::new();
        let mut previous = None;
        for config in &snapshot.configs {
            let key = (&config.space, &config.name);
            if validate_name(&config.space)? != config.space
                || validate_name(&config.name)? != config.name
                || !names.insert(key)
                || previous.is_some_and(|old| old > key)
            {
                return Err(SafeError::new("SYNC_SETTINGS"));
            }
            validate_format(&config.format, &config.body, false)?;
            previous = Some(key);
        }
        let value = snapshot.value()?;
        // The shared digest enforces the same decoded size bound as its callback.
        ai_config_sync::digest(&value).map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))?;
        Ok(snapshot)
    }

    pub fn value(&self) -> Result<Value, SafeError> {
        serde_json::to_value(self).map_err(|_| SafeError::new("SYNC_SETTINGS"))
    }
}

struct ConfigAdapterImpl {
    service: ConfigService,
    app: tauri::AppHandle,
    yaml: Mutex<YamlMirror>,
}

impl ConfigAdapter for ConfigAdapterImpl {
    fn read(&self) -> ai_config_sync::Result<Value> {
        let mut mirror = self.yaml.lock().map_err(|_| "SYNC_CONFIG".to_string())?;
        let mut value =
            tauri::async_runtime::block_on(self.service.config_snapshot()).map_err(code)?;
        if let Some((edited, expected)) = mirror.edited(&value).map_err(code)? {
            tauri::async_runtime::block_on(self.service.apply_config_snapshot(edited, &expected))
                .map_err(code)?;
            value = tauri::async_runtime::block_on(self.service.config_snapshot()).map_err(code)?;
            let _ = self.app.emit("configcenter:configs-changed", ());
        }
        mirror.write(&value).map_err(code)?;
        Ok(value)
    }

    fn apply(&self, value: Value, expected_sha256: &str) -> ai_config_sync::Result<()> {
        let mut mirror = self.yaml.lock().map_err(|_| "SYNC_CONFIG".to_string())?;
        // An external YAML edit after GET must also prevent a remote overwrite.
        let current =
            tauri::async_runtime::block_on(self.service.config_snapshot()).map_err(code)?;
        if mirror.edited(&current).map_err(code)?.is_some() {
            return Err("SYNC_LOCAL_CHANGED".into());
        }
        tauri::async_runtime::block_on(self.service.apply_config_snapshot(value, expected_sha256))
            .map_err(code)?;
        // Once committed, report success to the bridge even if a mirror write fails.
        // Its observer will repair the mirror; the incoming timestamp must be retained.
        if let Ok(value) = tauri::async_runtime::block_on(self.service.config_snapshot()) {
            let _ = mirror.write(&value);
        }
        let _ = self.app.emit("configcenter:configs-changed", ());
        Ok(())
    }
}

fn code(error: SafeError) -> String {
    match error.code.as_str() {
        "SYNC_LOCAL_CHANGED" | "SYNC_FILE_TOO_LARGE" | "SYNC_SETTINGS" => error.code,
        _ => "SYNC_STORAGE".into(),
    }
}

pub fn start(
    app: &tauri::AppHandle,
    service: &ConfigService,
    state_dir: PathBuf,
) -> ai_config_sync::Result<SyncHandle> {
    let directory = dirs::home_dir()
        .ok_or_else(|| "SYNC_CONFIG".to_string())?
        .join(".configcenter");
    let adapter = ConfigAdapterImpl {
        service: service.clone(),
        app: app.clone(),
        yaml: Mutex::new(YamlMirror {
            path: directory.join("config.yaml"),
            observed: None,
        }),
    };
    ai_config_sync::start(
        SyncOptions {
            // Keep the stable registration identity across the executable rename.
            app_id: "configcenter".into(),
            app_name: "配置中心 (config-center)".into(),
            config_id: "config-yaml".into(),
            label: "Configurations · config.yaml".into(),
            state_dir,
        },
        Arc::new(adapter),
    )
}

struct YamlMirror {
    path: PathBuf,
    observed: Option<String>,
}

impl YamlMirror {
    fn edited(&mut self, current: &Value) -> Result<Option<(Value, String)>, SafeError> {
        self.check_conflicts()?;
        let file = match std::fs::File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.observed = None;
                return Ok(None);
            }
            Err(_) => return Err(SafeError::new("SYNC_STORAGE")),
        };
        use std::io::Read;
        let mut bytes = String::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut bytes)
            .map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        self.observed = Some(content_hash(&bytes));
        crate::domain::validate_yaml_document(&bytes, 200_000)
            .map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        let document =
            YamlLoader::load_from_str(&bytes).map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        let mut value = from_yaml(&document[0])?;
        let expected = value
            .as_object_mut()
            .and_then(|value| value.remove("_base_sha256"))
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or_else(|| SafeError::new("SYNC_SETTINGS"))?;
        let snapshot = Snapshot::parse(value)?.value()?;
        let edited =
            ai_config_sync::digest(&snapshot).map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        let current =
            ai_config_sync::digest(current).map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        if edited == expected || edited == current {
            return Ok(None);
        }
        if current != expected {
            return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
        }
        Ok(Some((snapshot, expected)))
    }

    fn write(&mut self, value: &Value) -> Result<(), SafeError> {
        self.check_conflicts()?;
        let mut document = value.clone();
        document["_base_sha256"] = ai_config_sync::digest(value)
            .map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))?
            .into();
        let mut text = String::new();
        YamlEmitter::new(&mut text)
            .dump(&to_yaml(&document))
            .map_err(|_| SafeError::new("SYNC_SETTINGS"))?;
        text.push('\n');
        if text.len() > MAX_BYTES {
            return Err(SafeError::new("SYNC_FILE_TOO_LARGE"));
        }
        crate::domain::validate_yaml_document(&text, 200_000)
            .map_err(|_| SafeError::new("SYNC_FILE_TOO_LARGE"))?;
        let before = mirror_bytes(&self.path).ok();
        let generation = before.as_ref().map(|bytes| content_hash_bytes(bytes));
        if before.as_deref() == Some(text.as_bytes()) {
            self.observed = generation;
            return Ok(());
        }
        if generation != self.observed {
            return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| SafeError::new("SYNC_STORAGE"))?;
        std::fs::create_dir_all(parent).map_err(|_| SafeError::new("SYNC_STORAGE"))?;
        let id = new_id()?;
        let temporary = parent.join(format!(".config-stage-{id}.yaml"));
        if let Err(error) = write_private(&temporary, text.as_bytes()) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
        let result = self.publish(&temporary, generation.as_deref(), &id);
        let _ = std::fs::remove_file(&temporary);
        result?;
        self.observed = Some(content_hash(&text));
        Ok(())
    }

    fn backups(&self) -> PathBuf {
        self.path.with_file_name("config-backups")
    }

    fn check_conflicts(&self) -> Result<(), SafeError> {
        let entries = match std::fs::read_dir(self.backups()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(SafeError::new("SYNC_STORAGE")),
        };
        {
            for entry in entries {
                let entry = entry.map_err(|_| SafeError::new("SYNC_STORAGE"))?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("conflict-") || name.starts_with("pending-") {
                    return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
                }
            }
        }
        Ok(())
    }

    fn publish(&self, temporary: &Path, expected: Option<&str>, id: &str) -> Result<(), SafeError> {
        if let Some(expected) = expected {
            let backups = self.backups();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                match std::fs::DirBuilder::new().mode(0o700).create(&backups) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(_) => return Err(SafeError::new("SYNC_STORAGE")),
                }
            }
            #[cfg(not(unix))]
            {
                std::fs::create_dir_all(&backups).map_err(|_| SafeError::new("SYNC_STORAGE"))?;
            }
            let pending = backups.join(format!("pending-{id}.yaml"));
            // Move the actual displaced file into recovery storage. Publication
            // below never replaces a file created by an editor during this gap.
            std::fs::rename(&self.path, &pending)
                .map_err(|_| SafeError::new("SYNC_LOCAL_CHANGED"))?;
            let displaced = mirror_bytes(&pending).map_err(|_| SafeError::new("SYNC_STORAGE"))?;
            let changed = content_hash_bytes(&displaced) != expected;
            let backup = backups.join(format!(
                "{}-{id}.yaml",
                if changed { "conflict" } else { "backup" }
            ));
            std::fs::rename(&pending, &backup).map_err(|_| SafeError::new("SYNC_STORAGE"))?;
            if changed {
                // An in-place writer may still own the displaced inode/handle;
                // retain it even when restoring a link to the original pathname.
                let _ = std::fs::hard_link(&backup, &self.path);
                return Err(SafeError::new("SYNC_LOCAL_CHANGED"));
            }
        }
        publish_new(temporary, &self.path)?;
        if let Ok(entries) = std::fs::read_dir(self.backups()) {
            let mut backups: Vec<_> = entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("backup-"))
                .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
                .collect();
            backups.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
            for (_, path) in backups.into_iter().skip(10) {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(())
    }
}

fn mirror_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn publish_new(from: &Path, to: &Path) -> Result<(), SafeError> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Foundation::GetLastError,
            Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW},
        };
        let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
        // No MOVEFILE_REPLACE_EXISTING: a concurrent editor's new file wins.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(SafeError::new(
                if matches!(unsafe { GetLastError() }, 80 | 183) {
                    "SYNC_LOCAL_CHANGED"
                } else {
                    "SYNC_STORAGE"
                },
            ));
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::hard_link(from, to).map_err(|error| {
            SafeError::new(if error.kind() == std::io::ErrorKind::AlreadyExists {
                "SYNC_LOCAL_CHANGED"
            } else {
                "SYNC_STORAGE"
            })
        })?;
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), SafeError> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|_| SafeError::new("SYNC_STORAGE"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| SafeError::new("SYNC_STORAGE"))
}

fn to_yaml(value: &Value) -> Yaml {
    match value {
        Value::Object(values) => Yaml::Hash(
            values
                .iter()
                .map(|(key, value)| (Yaml::String(key.clone()), to_yaml(value)))
                .collect(),
        ),
        Value::Array(values) => Yaml::Array(values.iter().map(to_yaml).collect()),
        Value::String(value) => Yaml::String(value.clone()),
        Value::Number(value) => Yaml::Integer(value.as_i64().unwrap_or(1)),
        Value::Bool(value) => Yaml::Boolean(*value),
        Value::Null => Yaml::Null,
    }
}

fn from_yaml(value: &Yaml) -> Result<Value, SafeError> {
    match value {
        Yaml::Hash(values) => values
            .iter()
            .map(|(key, value)| {
                Ok((
                    key.as_str()
                        .ok_or_else(|| SafeError::new("SYNC_SETTINGS"))?
                        .to_owned(),
                    from_yaml(value)?,
                ))
            })
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(Value::Object),
        Yaml::Array(values) => values
            .iter()
            .map(from_yaml)
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Yaml::String(value) => Ok(Value::String(value.clone())),
        Yaml::Integer(value) => Ok((*value).into()),
        Yaml::Boolean(value) => Ok((*value).into()),
        Yaml::Null => Ok(Value::Null),
        _ => Err(SafeError::new("SYNC_SETTINGS")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn create(service: &ConfigService, name: &str, format: &str, body: &str) -> ConfigView {
        service
            .create_config(SaveRequest {
                workspace_id: service.list_workspaces().await.unwrap()[0].id.clone(),
                config_id: new_id().unwrap(),
                name: name.into(),
                format: format.into(),
                body: body.into(),
                expected_revision: None,
                correlation_id: new_id().unwrap(),
            })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn remote_snapshot_adds_updates_deletes_and_rejects_stale_local_state() {
        let directory =
            std::env::temp_dir().join(format!("config-center-sync-{}", new_id().unwrap()));
        let source = ConfigService::open(&directory.join("source.sqlite"))
            .await
            .unwrap();
        let target = ConfigService::open(&directory.join("target.sqlite"))
            .await
            .unwrap();
        create(&source, "config.yaml", "yaml", "app:\n  port: 8080\n").await;
        let first = create(&source, "one", "json", "{\"value\":1}").await;
        let local = create(&target, "local-only", "json", "{}").await;
        let incoming = source.config_snapshot().await.unwrap();
        let before = ai_config_sync::digest(&target.config_snapshot().await.unwrap()).unwrap();
        target
            .apply_config_snapshot(incoming.clone(), &before)
            .await
            .unwrap();
        assert_eq!(target.config_snapshot().await.unwrap(), incoming);
        assert!(
            target
                .read_config(&local.workspace_id, &local.config_id)
                .await
                .unwrap()
                .is_none()
        );
        let yaml = target
            .read_config_by_space_and_name("本地空间", "config.yaml")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(yaml.format, "yaml");
        assert_eq!(yaml.body, "app:\n  port: 8080\n");
        let digest = ai_config_sync::digest(&incoming).unwrap();
        create(&target, "new-local", "json", "{}").await;
        assert_eq!(
            target
                .apply_config_snapshot(incoming, &digest)
                .await
                .unwrap_err()
                .code,
            "SYNC_LOCAL_CHANGED"
        );
        source
            .update_config(SaveRequest {
                workspace_id: first.workspace_id.clone(),
                config_id: first.config_id,
                name: "one".into(),
                format: "json".into(),
                body: "{\"value\":2}".into(),
                expected_revision: Some(first.revision_id),
                correlation_id: new_id().unwrap(),
            })
            .await
            .unwrap();
        let current = ai_config_sync::digest(&target.config_snapshot().await.unwrap()).unwrap();
        let next = source.config_snapshot().await.unwrap();
        target
            .apply_config_snapshot(next.clone(), &current)
            .await
            .unwrap();
        assert_eq!(target.config_snapshot().await.unwrap(), next);
        // Repeating an identical snapshot must not append a revision.
        let revision = target
            .read_config_by_space_and_name("本地空间", "one")
            .await
            .unwrap()
            .unwrap()
            .revision_id;
        target
            .apply_config_snapshot(next.clone(), &ai_config_sync::digest(&next).unwrap())
            .await
            .unwrap();
        assert_eq!(
            target
                .read_config_by_space_and_name("本地空间", "one")
                .await
                .unwrap()
                .unwrap()
                .revision_id,
            revision
        );
        source.close().await;
        target.close().await;
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn yaml_mirror_detects_edits_and_preserves_both_sides_on_conflict() {
        let directory =
            std::env::temp_dir().join(format!("config-center-yaml-{}", new_id().unwrap()));
        let mut mirror = YamlMirror {
            path: directory.join("config.yaml"),
            observed: None,
        };
        let current = json!({"version":1,"configs":[{"space":"s","name":"a","format":"yaml","body":"port: 8080\n"}]});
        mirror.write(&current).unwrap();
        assert!(mirror.edited(&current).unwrap().is_none());
        let text = std::fs::read_to_string(&mirror.path).unwrap();
        std::fs::write(&mirror.path, text.replace("8080", "9090")).unwrap();
        let (edited, expected) = mirror.edited(&current).unwrap().unwrap();
        assert_eq!(expected, ai_config_sync::digest(&current).unwrap());
        assert!(
            edited["configs"][0]["body"]
                .as_str()
                .unwrap()
                .contains("9090")
        );
        let changed = json!({"version":1,"configs":[]});
        assert_eq!(
            mirror.edited(&changed).unwrap_err().code,
            "SYNC_LOCAL_CHANGED"
        );
        assert!(
            std::fs::read_to_string(&mirror.path)
                .unwrap()
                .contains("9090")
        );
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn remote_snapshot_rejects_secret_references_and_duplicate_names() {
        let config = json!({"space":"s","name":"a","format":"json","body":"{}"});
        assert!(Snapshot::parse(json!({"version":1,"configs":[config.clone(),config]})).is_err());
        let config = json!({"space":"s","name":"a","format":"json","body":"{\"$configcenter.secretRef\":{}}"});
        assert_eq!(
            Snapshot::parse(json!({"version":1,"configs":[config]}))
                .unwrap_err()
                .code,
            "SECRET_BOUNDARY"
        );
    }

    #[test]
    fn mirror_publication_preserves_edits_after_inspection_and_displacement() {
        let directory =
            std::env::temp_dir().join(format!("config-center-mirror-race-{}", new_id().unwrap()));
        let mut mirror = YamlMirror {
            path: directory.join("config.yaml"),
            observed: None,
        };
        let initial = json!({"version":1,"configs":[]});
        mirror.write(&initial).unwrap();
        mirror.edited(&initial).unwrap();
        let inspected = mirror.observed.clone().unwrap();
        let external = std::fs::read_to_string(&mirror.path)
            .unwrap()
            .replace("version: 1", "version: 2");
        std::fs::write(&mirror.path, &external).unwrap();
        let next =
            json!({"version":1,"configs":[{"space":"s","name":"a","format":"json","body":"{}"}]});
        assert_eq!(mirror.write(&next).unwrap_err().code, "SYNC_LOCAL_CHANGED");
        assert_eq!(std::fs::read_to_string(&mirror.path).unwrap(), external);
        // Simulate the last filesystem race, after the comparison but before publication.
        let temporary = directory.join("staged.yaml");
        write_private(&temporary, b"new snapshot").unwrap();
        assert_eq!(
            mirror
                .publish(&temporary, Some(&inspected), "race")
                .unwrap_err()
                .code,
            "SYNC_LOCAL_CHANGED"
        );
        assert_eq!(
            std::fs::read_to_string(mirror.backups().join("conflict-race.yaml")).unwrap(),
            external
        );
        assert_eq!(
            mirror.edited(&initial).unwrap_err().code,
            "SYNC_LOCAL_CHANGED"
        );
        // A file created while the pathname is vacant must never be replaced.
        assert!(publish_new(&temporary, &mirror.path).is_err());
        assert_eq!(std::fs::read_to_string(&mirror.path).unwrap(), external);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn ten_thousand_small_configs_round_trip_through_the_mirror() {
        let directory =
            std::env::temp_dir().join(format!("config-center-large-mirror-{}", new_id().unwrap()));
        let mut mirror = YamlMirror {
            path: directory.join("config.yaml"),
            observed: None,
        };
        let value = json!({"version":1,"configs":(0..10_000).map(|index| json!({
            "space":"s","name":format!("{index:05}"),"format":"json","body":"{}"
        })).collect::<Vec<_>>()});
        Snapshot::parse(value.clone()).unwrap();
        mirror.write(&value).unwrap();
        assert!(mirror.edited(&value).unwrap().is_none());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
