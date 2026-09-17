//! Zip archive codec for ordinary configuration export/import.
//!
//! This module is a pure codec: it never touches the database or the OS vault.
//! Secret plaintext, ciphertext and keyset material are outside its input type,
//! and secret references are rejected on import so no archive can smuggle one
//! into the ordinary configuration store.
use crate::domain::{SafeError, content_hash_bytes, validate_format, validate_name};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Cursor, Read, Write},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const FORMAT_VERSION: u32 = 1;
/// Compressed archive cap: the largest file the desktop dialog or REST body accepts.
pub const MAX_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 1_048_576;
/// One config body; identical to the ordinary save limit.
const MAX_ENTRY_BYTES: usize = 1_048_576;
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SPACES: usize = 256;
const MAX_CONFIGS: usize = 4096;
const MAX_ENTRIES: usize = MAX_CONFIGS + 16;
const MAX_COMPRESSION_RATIO: u64 = 200;
const MAX_ENTRY_NAME_BYTES: usize = 512;
const MAX_PATH_CHARS: usize = 64;

#[derive(Clone, Debug)]
pub struct ExportConfig {
    pub name: String,
    pub format: String,
    pub body: String,
    pub redacted: bool,
}
#[derive(Clone, Debug)]
pub struct ExportSpace {
    pub name: String,
    pub configs: Vec<ExportConfig>,
}
#[derive(Clone, Debug)]
pub struct Export {
    pub exported_at: String,
    pub spaces: Vec<ExportSpace>,
}
impl Export {
    pub fn redacted(&self) -> usize {
        self.spaces
            .iter()
            .flat_map(|space| &space.configs)
            .filter(|config| config.redacted)
            .count()
    }
    pub fn configs(&self) -> usize {
        self.spaces
            .iter()
            .map(|space| space.configs.len())
            .sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveConfig {
    pub name: String,
    pub format: String,
    pub body: String,
    pub redacted: bool,
}
#[derive(Clone, Debug)]
pub struct ArchiveSpace {
    pub name: String,
    pub configs: Vec<ArchiveConfig>,
}
#[derive(Clone, Debug)]
pub struct ArchiveDocument {
    pub spaces: Vec<ArchiveSpace>,
    pub redacted: usize,
}
impl ArchiveDocument {
    pub fn configs(&self) -> usize {
        self.spaces
            .iter()
            .map(|space| space.configs.len())
            .sum()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    application: String,
    format_version: u32,
    exported_at: String,
    spaces: Vec<ManifestSpace>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ManifestSpace {
    name: String,
    configs: Vec<ManifestConfig>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ManifestConfig {
    name: String,
    format: String,
    file: String,
    body_hash: String,
    #[serde(default)]
    redacted: bool,
}

fn invalid() -> SafeError {
    SafeError::new("ARCHIVE_INVALID")
}
fn limit() -> SafeError {
    SafeError::new("ARCHIVE_LIMIT")
}

/// Entry names are never written to the filesystem, but rejecting absolute,
/// traversal, control-character and Windows-special names keeps archives
/// portable and blocks any future extraction path from becoming an escape.
fn valid_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_ENTRY_NAME_BYTES
        && !name.contains('\\')
        && !name.contains(':')
        && !name.chars().any(char::is_control)
        && !name.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with('.')
                || part.ends_with(' ')
        })
}

fn sanitized_path(base: &str, fallback: &str, used: &mut HashSet<String>) -> String {
    let mut name: String = base
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            character if character.is_control() => '_',
            character => character,
        })
        .collect();
    name = name.trim().trim_matches('.').trim().to_owned();
    if name.is_empty() {
        name = fallback.into();
    }
    if name.chars().count() > MAX_PATH_CHARS {
        name = name.chars().take(MAX_PATH_CHARS).collect();
    }
    let mut candidate = name.clone();
    let mut suffix = 1_u32;
    while !used.insert(candidate.to_ascii_lowercase()) {
        suffix += 1;
        candidate = format!("{name}~{suffix}");
    }
    candidate
}

pub fn encode(export: &Export) -> Result<Vec<u8>, SafeError> {
    if export.spaces.len() > MAX_SPACES || export.configs() > MAX_CONFIGS {
        return Err(limit());
    }
    let mut used_spaces = HashSet::new();
    let mut manifest_spaces = Vec::with_capacity(export.spaces.len());
    let mut entries = Vec::with_capacity(export.configs());
    for space in &export.spaces {
        let trimmed = space.name.trim();
        let directory = sanitized_path(trimmed, "space", &mut used_spaces);
        let mut used_configs = HashSet::new();
        let mut configs = Vec::with_capacity(space.configs.len());
        for config in &space.configs {
            if config.body.len() > MAX_ENTRY_BYTES {
                return Err(limit());
            }
            let stem = sanitized_path(config.name.trim(), "config", &mut used_configs);
            let extension = if config.format == "yaml" { "yaml" } else { "json" };
            let file = format!("configs/{directory}/{stem}.{extension}");
            configs.push(ManifestConfig {
                name: config.name.clone(),
                format: config.format.clone(),
                file: file.clone(),
                body_hash: content_hash_bytes(config.body.as_bytes()),
                redacted: config.redacted,
            });
            entries.push((file, config.body.clone()));
        }
        manifest_spaces.push(ManifestSpace {
            name: space.name.clone(),
            configs,
        });
    }
    let manifest = Manifest {
        application: "configcenter".into(),
        format_version: FORMAT_VERSION,
        exported_at: export.exported_at.clone(),
        spaces: manifest_spaces,
    };
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(MANIFEST_ENTRY, options)
        .map_err(|_| limit())?;
    writer
        .write_all(
            &serde_json::to_vec(&manifest).map_err(|_| SafeError::new("STORAGE_CORRUPT"))?,
        )
        .map_err(|_| limit())?;
    for (file, body) in entries {
        writer.start_file(file, options).map_err(|_| limit())?;
        writer.write_all(body.as_bytes()).map_err(|_| limit())?;
    }
    let cursor = writer.finish().map_err(|_| limit())?;
    let bytes = cursor.into_inner();
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(limit());
    }
    Ok(bytes)
}

fn read_entry(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str, cap: usize) -> Result<Vec<u8>, SafeError> {
    let entry = archive.by_name(name).map_err(|_| invalid())?;
    if !entry.is_file() {
        return Err(invalid());
    }
    let declared = entry.size();
    let compressed = entry.compressed_size();
    if declared > cap as u64
        || declared
            > compressed
                .saturating_mul(MAX_COMPRESSION_RATIO)
                .saturating_add(4096)
    {
        return Err(limit());
    }
    let mut output = Vec::with_capacity(declared.min(cap as u64) as usize);
    entry
        .take(cap as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|_| invalid())?;
    if output.len() > cap {
        return Err(limit());
    }
    Ok(output)
}

pub fn parse(bytes: &[u8]) -> Result<ArchiveDocument, SafeError> {
    if bytes.is_empty() || bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(limit());
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid())?;
    if archive.len() > MAX_ENTRIES {
        return Err(limit());
    }
    let mut index = BTreeMap::new();
    for position in 0..archive.len() {
        let entry = archive.by_index(position).map_err(|_| invalid())?;
        let name = entry.name().to_owned();
        drop(entry);
        if !valid_entry_name(&name) {
            return Err(invalid());
        }
        if index.insert(name, position).is_some() {
            return Err(invalid());
        }
    }
    let manifest_bytes = read_entry(&mut archive, MANIFEST_ENTRY, MAX_MANIFEST_BYTES)?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|_| invalid())?;
    if manifest.application != "configcenter" || manifest.format_version != FORMAT_VERSION {
        return Err(invalid());
    }
    if manifest.spaces.len() > MAX_SPACES {
        return Err(limit());
    }
    let mut files = HashSet::new();
    let mut space_names = HashSet::new();
    let mut total = 0_u64;
    let mut configs = 0_usize;
    let mut redacted = 0_usize;
    let mut spaces = Vec::with_capacity(manifest.spaces.len());
    for space in manifest.spaces {
        let name = validate_name(&space.name).map_err(|_| invalid())?;
        if !space_names.insert(name.clone()) {
            return Err(invalid());
        }
        let mut config_names = HashSet::new();
        let mut archived = Vec::with_capacity(space.configs.len());
        for config in space.configs {
            configs += 1;
            if configs > MAX_CONFIGS {
                return Err(limit());
            }
            let config_name = validate_name(&config.name).map_err(|_| invalid())?;
            if !config_names.insert(config_name.clone()) {
                return Err(invalid());
            }
            if !matches!(config.format.as_str(), "json" | "yaml")
                || !valid_entry_name(&config.file)
                || config.file == MANIFEST_ENTRY
                || !index.contains_key(&config.file)
                || !files.insert(config.file.clone())
            {
                return Err(invalid());
            }
            let body = read_entry(&mut archive, &config.file, MAX_ENTRY_BYTES)?;
            total += body.len() as u64;
            if total > MAX_TOTAL_BYTES {
                return Err(limit());
            }
            let body = String::from_utf8(body).map_err(|_| invalid())?;
            if content_hash_bytes(body.as_bytes()) != config.body_hash.to_ascii_lowercase() {
                return Err(SafeError::new("ARCHIVE_INTEGRITY"));
            }
            validate_format(&config.format, &body, false).map_err(|error| {
                if error.code == "SECRET_BOUNDARY" {
                    SafeError::new("ARCHIVE_REFERENCE")
                } else {
                    invalid()
                }
            })?;
            if config.redacted {
                redacted += 1;
            }
            archived.push(ArchiveConfig {
                name: config_name,
                format: config.format,
                body,
                redacted: config.redacted,
            });
        }
        spaces.push(ArchiveSpace {
            name,
            configs: archived,
        });
    }
    Ok(ArchiveDocument { spaces, redacted })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Export {
        Export {
            exported_at: "2026-09-15T00:00:00.000Z".into(),
            spaces: vec![
                ExportSpace {
                    name: "本地空间".into(),
                    configs: vec![
                        ExportConfig {
                            name: "app".into(),
                            format: "yaml".into(),
                            body: "app:\n  port: 8080\n".into(),
                            redacted: false,
                        },
                        ExportConfig {
                            name: "secrets".into(),
                            format: "json".into(),
                            body: r#"{"token":{"$configcenter":"redacted"}}"#.into(),
                            redacted: true,
                        },
                    ],
                },
                ExportSpace {
                    name: "ops/team".into(),
                    configs: vec![],
                },
            ],
        }
    }

    #[test]
    fn archive_round_trips_names_formats_and_bodies() {
        let bytes = encode(&sample()).unwrap();
        let parsed = parse(&bytes).unwrap();
        assert_eq!(parsed.spaces.len(), 2);
        assert_eq!(parsed.redacted, 1);
        assert_eq!(parsed.configs(), 2);
        assert_eq!(parsed.spaces[0].name, "本地空间");
        assert_eq!(parsed.spaces[0].configs[0].body, "app:\n  port: 8080\n");
        assert_eq!(parsed.spaces[0].configs[1].name, "secrets");
        assert!(parsed.spaces[0].configs[1].redacted);
        assert_eq!(parsed.spaces[1].name, "ops/team");
        assert_eq!(parsed.spaces[1].configs.len(), 0);
        let again = parse(&encode(&sample()).unwrap()).unwrap();
        assert_eq!(again.spaces.len(), 2);
    }

    fn manual_archive(manifest: &str, entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        writer.start_file(MANIFEST_ENTRY, options).unwrap();
        writer.write_all(manifest.as_bytes()).unwrap();
        for (name, body) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn archive_rejects_secret_references_and_integrity_mismatch() {
        let mut export = sample();
        export.spaces[0].configs[0].format = "json".into();
        export.spaces[0].configs[0].body =
            r#"{"credential":{"$configcenter.secretRef":{"id":"leak"}}}"#.into();
        let bytes = encode(&export).unwrap();
        assert_eq!(parse(&bytes).unwrap_err().code, "ARCHIVE_REFERENCE");
        let manifest = r#"{"application":"configcenter","formatVersion":1,"exportedAt":"x","spaces":[{"name":"s","configs":[{"name":"c","format":"json","file":"configs/s/c.json","bodyHash":"0000000000000000000000000000000000000000000000000000000000000000"}]}]}"#;
        let bytes = manual_archive(manifest, &[("configs/s/c.json", b"{}")]);
        assert_eq!(parse(&bytes).unwrap_err().code, "ARCHIVE_INTEGRITY");
        assert_eq!(parse(b"not a zip").unwrap_err().code, "ARCHIVE_INVALID");
        assert_eq!(parse(&[]).unwrap_err().code, "ARCHIVE_LIMIT");
    }

    #[test]
    fn archive_rejects_traversal_duplicates_and_bad_manifests() {
        for file in ["../evil.json", "/abs.json", "a\\b.json", "C:evil.json", "a//b.json"] {
            let manifest = format!(
                r#"{{"application":"configcenter","formatVersion":1,"exportedAt":"x","spaces":[{{"name":"s","configs":[{{"name":"c","format":"json","file":"{file}","bodyHash":"x"}}]}}]}}"#
            );
            let bytes = manual_archive(&manifest, &[(file, b"{}")]);
            assert_eq!(parse(&bytes).unwrap_err().code, "ARCHIVE_INVALID");
        }
        let bytes = manual_archive(
            r#"{"application":"configcenter","formatVersion":2,"exportedAt":"x","spaces":[]}"#,
            &[],
        );
        assert_eq!(parse(&bytes).unwrap_err().code, "ARCHIVE_INVALID");
        let mut export = sample();
        export.spaces[1].configs.push(ExportConfig {
            name: "app".into(),
            format: "json".into(),
            body: "{}".into(),
            redacted: false,
        });
        assert_eq!(
            parse(&encode(&export).unwrap()).unwrap().spaces[1]
                .configs
                .len(),
            1
        );
    }
}
