//! Пользовательские настройки хаба: откуда брать реестр.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

/// Имя файла настроек в каталоге состояния.
const FILE_NAME: &str = "settings.json";

/// Версия схемы файла: более новые версии не читаем, чтобы не потерять поля.
const SCHEMA_VERSION: u32 = 1;

/// Настройки, которые пользователь меняет в интерфейсе.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Версия схемы файла.
    pub schema_version: u32,
    /// Путь к папке реестра или HTTPS-базовый URL; `None` — взять из окружения.
    pub registry: Option<String>,
}

impl Settings {
    /// Прочитать настройки: отсутствующий или испорченный файл — значения по умолчанию.
    pub fn load(root: &Path) -> Self {
        let Ok(text) = fs::read_to_string(root.join(FILE_NAME)) else {
            return Self::default();
        };

        match serde_json::from_str::<Self>(&text) {
            Ok(settings) if settings.schema_version <= SCHEMA_VERSION => settings,
            _ => Self::default(),
        }
    }

    /// Записать настройки атомарно: временный файл, затем переименование.
    pub fn save(&self, root: &Path) -> Result<(), SettingsError> {
        fs::create_dir_all(root)?;

        let mut next = self.clone();
        next.schema_version = SCHEMA_VERSION;

        let path = root.join(FILE_NAME);
        let tmp = root.join(format!("{FILE_NAME}.tmp"));
        fs::write(&tmp, serde_json::to_vec_pretty(&next)?)?;
        fs::rename(&tmp, &path)?;

        Ok(())
    }

    /// Источник реестра, если пользователь его задал.
    pub fn registry(&self) -> Option<&str> {
        self.registry
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
}

/// Ошибка записи настроек.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot write settings: {0}")]
    Io(#[from] std::io::Error),

    #[error("cannot serialize settings: {0}")]
    Json(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lattice-settings-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_means_defaults() {
        let root = temp_root("missing");
        assert_eq!(Settings::load(&root), Settings::default());
    }

    #[test]
    fn roundtrip_keeps_registry() {
        let root = temp_root("roundtrip");
        let settings = Settings {
            schema_version: 0,
            registry: Some("https://example.invalid/lattice-registry".to_owned()),
        };

        settings.save(&root).unwrap_or_else(|err| panic!("{err}"));
        let loaded = Settings::load(&root);

        assert_eq!(
            loaded.registry(),
            Some("https://example.invalid/lattice-registry")
        );
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn blank_registry_is_unset() {
        let settings = Settings {
            schema_version: 1,
            registry: Some("   ".to_owned()),
        };

        assert_eq!(settings.registry(), None);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let root = temp_root("corrupt");
        fs::create_dir_all(&root).unwrap_or_else(|err| panic!("{err}"));
        fs::write(root.join(FILE_NAME), b"{not json").unwrap_or_else(|err| panic!("{err}"));

        assert_eq!(Settings::load(&root), Settings::default());
    }
}
