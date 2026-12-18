use crate::format::AssetFormat;
use crate::{AssetError, AssetId, AssetKind, AssetMetadata, AssetSidecar};
use std::collections::BTreeMap;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetRecord {
    pub id: AssetId,
    pub relative_path: String,
    pub kind: AssetKind,
    pub metadata: AssetMetadata,
}

#[derive(Debug, Default)]
pub struct AssetRegistry {
    by_id: BTreeMap<AssetId, AssetRecord>,
}

impl AssetRegistry {
    pub fn load_imported_dir(assets_root: impl AsRef<Path>) -> Result<Self, AssetError> {
        Self::index_dir(assets_root.as_ref(), false)
    }

    pub fn import_dir(assets_root: impl AsRef<Path>) -> Result<Self, AssetError> {
        Self::index_dir(assets_root.as_ref(), true)
    }

    fn index_dir(root: &Path, import: bool) -> Result<Self, AssetError> {
        let mut paths = Vec::new();
        collect_assets(root, Path::new(""), import, &mut paths)?;
        paths.sort_unstable();

        let mut registry = Self::default();
        for relative in paths {
            let Some(asset) = PendingAsset::read(root, &relative, import)? else {
                continue;
            };
            registry.check_id(&asset.record)?;
            let record = if import {
                asset.persist()?
            } else {
                asset.record
            };
            registry.by_id.insert(record.id.clone(), record);
        }
        Ok(registry)
    }

    pub fn import_file(
        assets_root: impl AsRef<Path>,
        relative_path: &str,
    ) -> Result<AssetRecord, AssetError> {
        PendingAsset::for_import(assets_root.as_ref(), relative_path)?.persist()
    }

    pub fn move_asset(
        &mut self,
        assets_root: impl AsRef<Path>,
        from_rel: &str,
        to_rel: &str,
    ) -> Result<AssetId, AssetError> {
        let root = assets_root.as_ref();
        let from = asset_path(root, from_rel)?;
        let to = asset_path(root, to_rel)?;
        if asset_format(from_rel)? != asset_format(to_rel)? {
            return Err(AssetError::UnsupportedFormat(to_rel.into()));
        }

        let to_sidecar = sidecar_path(&to);
        if self.id_for_path(to_rel).is_some() || existing_metadata(&to)?.is_some() {
            return Err(AssetError::DestinationExists(to));
        }
        if existing_metadata(&to_sidecar)?.is_some() {
            return Err(AssetError::DestinationExists(to_sidecar));
        }

        let asset = PendingAsset::for_import(root, from_rel)?;
        self.check_id(&asset.record)?;
        let from_sidecar = asset.sidecar_path.clone();
        let mut record = asset.persist()?;

        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|error| AssetError::io(parent, error))?;
        }
        fs::rename(&from, &to).map_err(|error| AssetError::io(&from, error))?;
        if let Err(error) = fs::rename(&from_sidecar, &to_sidecar) {
            let sidecar = AssetError::io(&from_sidecar, error);
            return match fs::rename(&to, &from) {
                Ok(()) => Err(sidecar),
                Err(error) => Err(AssetError::MoveRollback {
                    sidecar: Box::new(sidecar),
                    rollback: Box::new(AssetError::io(&to, error)),
                }),
            };
        }

        if let Some(previous_id) = self.id_for_path(from_rel).cloned() {
            self.by_id.remove(&previous_id);
        }
        record.relative_path = to_rel.into();
        let id = record.id.clone();
        self.by_id.insert(id.clone(), record);
        Ok(id)
    }

    pub fn get(&self, id: &AssetId) -> Option<&AssetRecord> {
        self.by_id.get(id)
    }

    pub fn path_of(&self, id: &AssetId) -> Option<&str> {
        self.get(id).map(|record| record.relative_path.as_str())
    }

    pub fn id_for_path(&self, relative_path: &str) -> Option<&AssetId> {
        self.records()
            .find(|record| record.relative_path == relative_path)
            .map(|record| &record.id)
    }

    pub fn records(&self) -> impl Iterator<Item = &AssetRecord> {
        self.by_id.values()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    fn check_id(&self, record: &AssetRecord) -> Result<(), AssetError> {
        if let Some(existing) = self.get(&record.id) {
            if existing.relative_path != record.relative_path {
                return Err(AssetError::DuplicateId {
                    id: record.id.clone(),
                    first: existing.relative_path.clone(),
                    second: record.relative_path.clone(),
                });
            }
        }
        Ok(())
    }
}

struct PendingAsset {
    record: AssetRecord,
    sidecar_path: PathBuf,
    write_sidecar: bool,
}

impl PendingAsset {
    fn for_import(root: &Path, relative: &str) -> Result<Self, AssetError> {
        Ok(Self::read(root, relative, true)?.expect("import includes files without sidecars"))
    }

    fn read(root: &Path, relative: &str, import: bool) -> Result<Option<Self>, AssetError> {
        let path = asset_path(root, relative)?;
        let format = asset_format(relative)?;
        require_file(&path)?;
        let sidecar_path = sidecar_path(&path);
        let existing = match existing_metadata(&sidecar_path)? {
            Some(info) if info.is_file() => {
                let source = fs::read_to_string(&sidecar_path)
                    .map_err(|error| AssetError::io(&sidecar_path, error))?;
                Some(AssetSidecar::from_ron(&source)?)
            }
            Some(_) => return Err(AssetError::InvalidPath(sidecar_path)),
            None => None,
        };
        if existing.is_none() && !import {
            return Ok(None);
        }
        let metadata = format.read_metadata(&path)?;
        let kind = metadata.kind();
        let write_sidecar = existing
            .as_ref()
            .is_none_or(|sidecar| sidecar.kind != kind || sidecar.metadata != metadata);
        let id = existing.map_or_else(AssetId::generate, |sidecar| sidecar.id);
        Ok(Some(Self {
            record: AssetRecord {
                id,
                relative_path: relative.into(),
                kind,
                metadata,
            },
            sidecar_path,
            write_sidecar,
        }))
    }

    fn persist(self) -> Result<AssetRecord, AssetError> {
        if self.write_sidecar {
            let source = AssetSidecar {
                schema_version: AssetSidecar::SCHEMA_VERSION,
                id: self.record.id.clone(),
                kind: self.record.kind,
                metadata: self.record.metadata.clone(),
            }
            .to_ron()?;
            write_sidecar_atomic(&self.sidecar_path, source.as_bytes())?;
        }
        Ok(self.record)
    }
}

fn write_sidecar_atomic(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| AssetError::InvalidPath(path.to_path_buf()))?;
    let (temp_path, mut file) = loop {
        let counter = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".nova-asset.{}.{counter}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => break (temp_path, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(AssetError::io(&temp_path, error)),
        }
    };

    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written
        .map_err(|error| AssetError::io(&temp_path, error))
        .and_then(|()| fs::rename(&temp_path, path).map_err(|error| AssetError::io(path, error)));
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

fn collect_assets(
    root: &Path,
    prefix: &Path,
    import: bool,
    paths: &mut Vec<String>,
) -> Result<(), AssetError> {
    for entry in fs::read_dir(root).map_err(|error| AssetError::io(root, error))? {
        let entry = entry.map_err(|error| AssetError::io(root, error))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| AssetError::io(&path, error))?;
        if kind.is_dir() {
            collect_assets(&path, &prefix.join(entry.file_name()), import, paths)?;
        } else if kind.is_file()
            && AssetFormat::for_path(&path).is_some()
            && (import || existing_metadata(&sidecar_path(&path))?.is_some())
        {
            let relative = prefix.join(entry.file_name());
            let components = relative
                .iter()
                .map(|component| component.to_str())
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| AssetError::InvalidPath(path.clone()))?;
            paths.push(components.join("/"));
        }
    }
    Ok(())
}

fn asset_path(root: &Path, relative: &str) -> Result<PathBuf, AssetError> {
    if relative.contains(['\\', ':', '\0'])
        || relative
            .split('/')
            .any(|component| matches!(component, "" | "." | ".."))
    {
        return Err(AssetError::InvalidPath(relative.into()));
    }

    join_without_links(root, Path::new(relative))
}

/// Checks a scene-relative texture reference without accessing the filesystem.
pub fn is_legacy_texture_path(relative: &str) -> bool {
    !relative.contains('\0')
        && (!cfg!(windows) || !relative.contains(':'))
        && !matches!(
            relative.rsplit(std::path::is_separator).next(),
            Some("" | ".")
        )
        && Path::new(relative)
            .components()
            .all(|part| matches!(part, Component::CurDir | Component::Normal(_)))
}

/// Rejects links and non-file targets beneath the selected scene directory.
pub fn resolve_legacy_texture_path(root: &Path, relative: &str) -> Result<PathBuf, AssetError> {
    if !is_legacy_texture_path(relative) {
        return Err(AssetError::InvalidPath(relative.into()));
    }
    let path = join_without_links(root, Path::new(relative))?;
    if existing_metadata(&path)?.is_some_and(|info| !info.is_file()) {
        return Err(AssetError::InvalidPath(path));
    }
    Ok(path)
}

fn join_without_links(root: &Path, relative: &Path) -> Result<PathBuf, AssetError> {
    let mut path = root.to_path_buf();
    for component in relative {
        path.push(component);
        if existing_metadata(&path)?.is_some_and(|info| info.is_symlink()) {
            return Err(AssetError::InvalidPath(path));
        }
    }
    Ok(path)
}

fn asset_format(relative: &str) -> Result<AssetFormat, AssetError> {
    AssetFormat::for_path(Path::new(relative))
        .ok_or_else(|| AssetError::UnsupportedFormat(relative.into()))
}

fn sidecar_path(path: &Path) -> PathBuf {
    let mut sidecar = path.as_os_str().to_os_string();
    sidecar.push(".meta.ron");
    sidecar.into()
}

fn existing_metadata(path: &Path) -> Result<Option<Metadata>, AssetError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(AssetError::io(path, error)),
    }
}

fn require_file(path: &Path) -> Result<(), AssetError> {
    let info = fs::symlink_metadata(path).map_err(|error| AssetError::io(path, error))?;
    if info.is_file() {
        Ok(())
    } else {
        Err(AssetError::InvalidPath(path.to_path_buf()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_rename_failure_cleans_up_the_temporary_file() {
        let root = std::env::temp_dir().join(AssetId::generate().as_str());
        fs::create_dir(&root).unwrap();
        let sidecar = root.join("sprite.png.meta.ron");
        fs::create_dir(&sidecar).unwrap();
        let result = write_sidecar_atomic(&sidecar, b"new-sidecar");
        let entries = fs::read_dir(&root).unwrap().collect::<Vec<_>>();
        let destination_intact = sidecar.is_dir();
        fs::remove_dir_all(&root).unwrap();
        assert!(matches!(result, Err(AssetError::Io { path, .. }) if path == sidecar));
        assert!(destination_intact);
        assert_eq!(entries.len(), 1);
    }
}
