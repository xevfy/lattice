//! Состояние установок в SQLite: одно место записи, атомарность и миграция с JSON.

use std::{
    fmt,
    path::{Path, PathBuf},
};

use lattice_core::ProjectId;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    json::JsonStore,
    state::{InstalledApp, StateError, StateStore},
};

/// Ошибки SQLite-хранилища.
#[derive(Debug, thiserror::Error)]
pub enum SqliteError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("legacy state: {0}")]
    Legacy(#[from] crate::JsonStoreError),
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS apps (
    id TEXT PRIMARY KEY,
    payload TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Состояние установок в файле `installed.db`.
///
/// Записи пишутся сразу, поэтому `flush` — no-op: приложение не теряет данные при падении.
pub struct SqliteStore {
    conn: Connection,
    path: PathBuf,
}

impl fmt::Debug for SqliteStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SqliteStore")
            .field("path", &self.path)
            .finish()
    }
}

impl SqliteStore {
    /// Открыть (или создать) базу и, если рядом лежит старый `installed.json`, перенести его.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, SqliteError> {
        let path = path.into();

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(&path)?;
        conn.execute_batch(SCHEMA)?;

        let mut store = Self { conn, path };
        store.migrate()?;

        Ok(store)
    }

    /// Путь к файлу базы.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn migrate(&mut self) -> Result<(), SqliteError> {
        if meta(&self.conn, "migrated")?.is_some() {
            return Ok(());
        }

        let legacy = self.path.with_file_name("installed.json");
        if legacy.exists() {
            let json = JsonStore::load(&legacy)?;
            for app in json.list() {
                insert_row(&self.conn, &app)?;
            }
        }

        set_meta(&self.conn, "migrated", "1")?;
        Ok(())
    }
}

fn insert_row(conn: &Connection, app: &InstalledApp) -> Result<(), SqliteError> {
    let payload = serde_json::to_string(app)?;
    conn.execute(
        "INSERT INTO apps (id, payload) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
        params![app.id.as_str(), payload],
    )?;
    Ok(())
}

fn meta(conn: &Connection, key: &str) -> Result<Option<String>, SqliteError> {
    let value = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value)
}

fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), SqliteError> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

impl StateStore for SqliteStore {
    fn get(&self, id: &ProjectId) -> Option<InstalledApp> {
        let payload: Option<String> = self
            .conn
            .query_row(
                "SELECT payload FROM apps WHERE id = ?1",
                params![id.as_str()],
                |row| row.get(0),
            )
            .optional()
            .ok()?;

        payload.and_then(|raw| serde_json::from_str(&raw).ok())
    }

    fn list(&self) -> Vec<InstalledApp> {
        let Ok(mut statement) = self.conn.prepare("SELECT payload FROM apps ORDER BY id") else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };

        rows.filter_map(Result::ok)
            .filter_map(|raw| serde_json::from_str(&raw).ok())
            .collect()
    }

    fn record(&mut self, mut app: InstalledApp) -> Result<(), StateError> {
        if let Some(existing) = self.get(&app.id) {
            app.previous = if existing.version != app.version {
                Some(existing.version.clone())
            } else {
                existing.previous.clone()
            };
        }

        insert_row(&self.conn, &app).map_err(|err| StateError::Io(err.to_string()))
    }

    fn remove(&mut self, id: &ProjectId) -> Result<Option<InstalledApp>, StateError> {
        let existing = self.get(id);

        if existing.is_some() {
            self.conn
                .execute("DELETE FROM apps WHERE id = ?1", params![id.as_str()])
                .map_err(|err| StateError::Io(err.to_string()))?;
        }

        Ok(existing)
    }
}

#[cfg(test)]
mod tests {
    use lattice_core::{Channel, InstallStrategy};
    use semver::Version;

    use super::*;
    use crate::state::tests_support::sample_app;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lattice-sqlite-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn persists_and_keeps_rollback_target() {
        let dir = temp_dir("persist");
        let path = dir.join("installed.db");

        let mut store = SqliteStore::open(&path).unwrap_or_else(|err| panic!("{err}"));
        store
            .record(sample_app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        store
            .record(sample_app("1.5.0"))
            .unwrap_or_else(|err| panic!("{err}"));

        let reopened = SqliteStore::open(&path).unwrap_or_else(|err| panic!("{err}"));
        let id = ProjectId::new("ion").unwrap_or_else(|err| panic!("{err}"));
        let app = reopened
            .get(&id)
            .unwrap_or_else(|| panic!("app must persist"));

        assert_eq!(app.version.to_string(), "1.5.0");
        assert_eq!(
            app.previous.map(|version| version.to_string()).as_deref(),
            Some("1.4.0")
        );

        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn removes_records() {
        let dir = temp_dir("remove");
        let mut store =
            SqliteStore::open(dir.join("installed.db")).unwrap_or_else(|err| panic!("{err}"));
        store
            .record(sample_app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));

        let id = ProjectId::new("ion").unwrap_or_else(|err| panic!("{err}"));
        assert!(
            store
                .remove(&id)
                .unwrap_or_else(|err| panic!("{err}"))
                .is_some()
        );
        assert!(store.get(&id).is_none());

        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn migrates_legacy_json_once() {
        let dir = temp_dir("migrate");
        std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("{err}"));

        let legacy_path = dir.join("installed.json");
        let mut legacy = JsonStore::load(&legacy_path).unwrap_or_else(|err| panic!("{err}"));
        legacy
            .record(sample_app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        legacy.flush().unwrap_or_else(|err| panic!("{err}"));

        let path = dir.join("installed.db");
        let id = ProjectId::new("ion").unwrap_or_else(|err| panic!("{err}"));

        let mut store = SqliteStore::open(&path).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(
            store.get(&id).map(|app| app.version.to_string()),
            Some("1.4.0".to_owned())
        );

        // Пустая база не должна заново подтягивать старый JSON.
        store.remove(&id).unwrap_or_else(|err| panic!("{err}"));
        drop(store);

        let reopened = SqliteStore::open(&path).unwrap_or_else(|err| panic!("{err}"));
        assert!(reopened.get(&id).is_none());

        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn stores_external_strategies() {
        let dir = temp_dir("external");
        let mut store =
            SqliteStore::open(dir.join("installed.db")).unwrap_or_else(|err| panic!("{err}"));

        let mut app = sample_app("1.0.0");
        app.channel = Channel::Stable;
        app.version = Version::new(1, 0, 0);
        app.install_dir = String::new();
        app.executable = Some("/opt/homebrew/bin/rg".into());
        app.strategy = InstallStrategy::PackageManager {
            manager: lattice_core::PackageManager::Brew,
            package: "ripgrep".into(),
        };

        store
            .record(app.clone())
            .unwrap_or_else(|err| panic!("{err}"));

        let id = ProjectId::new("ion").unwrap_or_else(|err| panic!("{err}"));
        let stored = store.get(&id).unwrap_or_else(|| panic!("must exist"));
        assert_eq!(stored.install_dir, "");
        assert_eq!(stored.executable.as_deref(), Some("/opt/homebrew/bin/rg"));
        assert!(matches!(
            stored.strategy,
            InstallStrategy::PackageManager { .. }
        ));

        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }
}
