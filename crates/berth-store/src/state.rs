use std::collections::BTreeMap;

use berth_core::{Channel, InstallStrategy, ProjectId};
use semver::Version;
use serde::{Deserialize, Serialize};

/// Запись об установленной программе.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    /// Проект.
    pub id: ProjectId,
    /// Установленная версия.
    pub version: Version,
    /// Канал, с которого ставили: важно для обновлений.
    pub channel: Channel,
    /// Предыдущая версия — цель для отката.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Version>,
    /// Когда установлено, миллисекунды Unix.
    pub installed_at_ms: i64,
    /// Каталог установки (UTF-8 путь для сериализации).
    pub install_dir: String,
    /// Относительный путь до исполняемого файла, если он известен.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    /// Как ставили.
    pub strategy: InstallStrategy,
    /// Менялся ли каталог вручную пользователем (защита от автоудаления).
    #[serde(default)]
    pub pinned: bool,
}

impl InstalledApp {
    /// Можно ли откатиться на прошлую версию.
    pub fn can_rollback(&self) -> bool {
        self.previous.is_some()
    }
}

/// Ошибки локального состояния.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StateError {
    #[error("project {0} is not installed")]
    NotInstalled(ProjectId),

    #[error("state io: {0}")]
    Io(String),
}

/// Хранилище состояния: JSON для совместимости, SQLite на постоянку.
pub trait StateStore {
    /// Получить запись.
    fn get(&self, id: &ProjectId) -> Option<InstalledApp>;

    /// Все установленные программы, отсортированные по id.
    fn list(&self) -> Vec<InstalledApp>;

    /// Записать установку; если версия отличается, прошлая сохраняется для отката.
    fn record(&mut self, app: InstalledApp) -> Result<(), StateError>;

    /// Удалить запись, вернув её.
    fn remove(&mut self, id: &ProjectId) -> Result<Option<InstalledApp>, StateError>;

    /// Сбросить изменения на диск. SQLite пишет сразу, JSON — по требованию.
    fn flush(&mut self) -> Result<(), StateError> {
        Ok(())
    }
}

/// Реализация в памяти — для тестов и первых прогонов UI.
#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    apps: BTreeMap<ProjectId, InstalledApp>,
}

impl MemoryStore {
    /// Пустое хранилище.
    pub fn new() -> Self {
        Self::default()
    }

    /// Сколько записей.
    pub fn len(&self) -> usize {
        self.apps.len()
    }

    /// Пусто ли хранилище.
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

impl StateStore for MemoryStore {
    fn get(&self, id: &ProjectId) -> Option<InstalledApp> {
        self.apps.get(id).cloned()
    }

    fn list(&self) -> Vec<InstalledApp> {
        self.apps.values().cloned().collect()
    }

    fn record(&mut self, mut app: InstalledApp) -> Result<(), StateError> {
        if let Some(existing) = self.apps.get(&app.id) {
            if existing.version != app.version {
                app.previous = Some(existing.version.clone());
            } else {
                app.previous = existing.previous.clone();
            }
        }
        self.apps.insert(app.id.clone(), app);
        Ok(())
    }

    fn remove(&mut self, id: &ProjectId) -> Result<Option<InstalledApp>, StateError> {
        Ok(self.apps.remove(id))
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use berth_core::{Channel, InstallStrategy, ProjectId};

    use crate::InstalledApp;

    pub fn sample_app(version: &str) -> InstalledApp {
        InstalledApp {
            id: ProjectId::new("lyrix").unwrap_or_else(|e| panic!("{e}")),
            version: version.parse().unwrap_or_else(|e| panic!("{e}")),
            channel: Channel::Stable,
            previous: None,
            installed_at_ms: 1_767_225_600_000,
            install_dir: "/tmp/berth/lyrix".into(),
            executable: Some("lyrix".into()),
            strategy: InstallStrategy::Raw {
                executable: Some("lyrix".into()),
            },
            pinned: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(version: &str) -> InstalledApp {
        tests_support::sample_app(version)
    }

    #[test]
    fn records_and_lists() {
        let mut store = MemoryStore::new();
        assert!(store.is_empty());
        store
            .record(app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));

        let id = ProjectId::new("lyrix").unwrap();
        assert_eq!(store.len(), 1);
        assert_eq!(
            store.get(&id).map(|a| a.version.to_string()),
            Some("1.4.0".to_owned())
        );
        assert!(!store.get(&id).is_some_and(|a| a.can_rollback()));
    }

    #[test]
    fn upgrade_keeps_previous_version() {
        let mut store = MemoryStore::new();
        store
            .record(app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        store
            .record(app("1.5.0"))
            .unwrap_or_else(|err| panic!("{err}"));

        let id = ProjectId::new("lyrix").unwrap();
        let current = store
            .get(&id)
            .unwrap_or_else(|| panic!("must be installed"));
        assert_eq!(current.version.to_string(), "1.5.0");
        assert_eq!(
            current.previous.map(|v| v.to_string()).as_deref(),
            Some("1.4.0")
        );
    }

    #[test]
    fn reinstall_same_version_keeps_rollback_target() {
        let mut store = MemoryStore::new();
        store
            .record(app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        store
            .record(app("1.5.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        store
            .record(app("1.5.0"))
            .unwrap_or_else(|err| panic!("{err}"));

        let id = ProjectId::new("lyrix").unwrap();
        let current = store
            .get(&id)
            .unwrap_or_else(|| panic!("must be installed"));
        assert_eq!(
            current.previous.map(|v| v.to_string()).as_deref(),
            Some("1.4.0")
        );
    }

    #[test]
    fn removes() {
        let mut store = MemoryStore::new();
        store
            .record(app("1.4.0"))
            .unwrap_or_else(|err| panic!("{err}"));
        let id = ProjectId::new("lyrix").unwrap();
        assert!(
            store
                .remove(&id)
                .unwrap_or_else(|err| panic!("{err}"))
                .is_some()
        );
        assert!(store.get(&id).is_none());
    }
}
