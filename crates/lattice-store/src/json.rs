use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use lattice_core::ProjectId;
use serde::{Deserialize, Serialize};

use crate::{InstalledApp, StateError, StateStore};

/// Ошибки файлового хранилища состояния.
#[derive(Debug, thiserror::Error)]
pub enum JsonStoreError {
    #[error("io: {0}")]
    Io(#[from] io::Error),

    #[error("state json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Состояние установок в JSON-файле.
///
/// Формат сознательно простой: `{ "apps": [InstalledApp, ...] }`. SQLite появится, когда
/// понадобятся транзакции и история — интерфейс [`StateStore`] для этого уже готов.
#[derive(Debug)]
pub struct JsonStore {
    path: PathBuf,
    apps: BTreeMap<ProjectId, InstalledApp>,
    dirty: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    apps: Vec<InstalledApp>,
}

impl JsonStore {
    /// Открыть (или создать при сохранении) файл состояния.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, JsonStoreError> {
        let path = path.into();

        let state = match fs::read(&path) {
            Ok(bytes) if !bytes.is_empty() => serde_json::from_slice::<StateFile>(&bytes)?,
            _ => StateFile::default(),
        };

        let apps = state
            .apps
            .into_iter()
            .map(|app| (app.id.clone(), app))
            .collect();

        Ok(Self {
            path,
            apps,
            dirty: false,
        })
    }

    /// Путь к файлу состояния.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Есть ли несохранённые изменения.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Записать состояние на диск (атомарно: через временный файл + rename).
    pub fn flush(&mut self) -> Result<(), JsonStoreError> {
        if !self.dirty {
            return Ok(());
        }

        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let state = StateFile {
            apps: self.apps.values().cloned().collect(),
        };
        let body = serde_json::to_vec_pretty(&state)?;

        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, &body)?;
        fs::rename(&tmp, &self.path)?;

        self.dirty = false;
        Ok(())
    }
}

impl StateStore for JsonStore {
    fn get(&self, id: &ProjectId) -> Option<InstalledApp> {
        self.apps.get(id).cloned()
    }

    fn list(&self) -> Vec<InstalledApp> {
        self.apps.values().cloned().collect()
    }

    fn record(&mut self, mut app: InstalledApp) -> Result<(), StateError> {
        if let Some(existing) = self.apps.get(&app.id) {
            app.previous = if existing.version != app.version {
                Some(existing.version.clone())
            } else {
                existing.previous.clone()
            };
        }

        self.apps.insert(app.id.clone(), app);
        self.dirty = true;
        Ok(())
    }

    fn remove(&mut self, id: &ProjectId) -> Result<Option<InstalledApp>, StateError> {
        let removed = self.apps.remove(id);
        if removed.is_some() {
            self.dirty = true;
        }
        Ok(removed)
    }

    fn flush(&mut self) -> Result<(), StateError> {
        JsonStore::flush(self).map_err(|err| StateError::Io(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests_support::sample_app;

    #[test]
    fn persists_and_reloads() {
        let dir = std::env::temp_dir().join(format!("lattice-store-test-{}", std::process::id()));
        let path = dir.join("installed.json");
        let _ = fs::remove_dir_all(&dir);

        let mut store = JsonStore::load(&path).unwrap_or_else(|e| panic!("{e}"));
        assert!(store.list().is_empty());

        store
            .record(sample_app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(store.is_dirty());
        store.flush().unwrap_or_else(|e| panic!("{e}"));
        assert!(!store.is_dirty());

        let reopened = JsonStore::load(&path).unwrap_or_else(|e| panic!("{e}"));
        let id = ProjectId::new("ion").unwrap();
        assert_eq!(
            reopened.get(&id).map(|app| app.version.to_string()),
            Some("1.4.0".to_owned())
        );

        fs::remove_dir_all(&dir).unwrap_or_default();
    }
}
