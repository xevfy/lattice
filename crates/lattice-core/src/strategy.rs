use std::fmt;

use serde::{Deserialize, Serialize};

/// Системный установщик, который Lattice запускает как внешний процесс.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallerFormat {
    Msi,
    Exe,
    Pkg,
    Dmg,
    Deb,
    Rpm,
    AppImage,
}

impl InstallerFormat {
    /// Строковое представление, совпадающее с сериализацией.
    pub const fn as_str(self) -> &'static str {
        match self {
            InstallerFormat::Msi => "msi",
            InstallerFormat::Exe => "exe",
            InstallerFormat::Pkg => "pkg",
            InstallerFormat::Dmg => "dmg",
            InstallerFormat::Deb => "deb",
            InstallerFormat::Rpm => "rpm",
            InstallerFormat::AppImage => "appimage",
        }
    }
}

impl fmt::Display for InstallerFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Пакетный менеджер, которому можно делегировать установку.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManager {
    Brew,
    Winget,
    Scoop,
    Apt,
    Dnf,
    Pacman,
}

impl PackageManager {
    /// Строковое представление, совпадающее с названием бинаря в PATH.
    pub const fn as_str(self) -> &'static str {
        match self {
            PackageManager::Brew => "brew",
            PackageManager::Winget => "winget",
            PackageManager::Scoop => "scoop",
            PackageManager::Apt => "apt-get",
            PackageManager::Dnf => "dnf",
            PackageManager::Pacman => "pacman",
        }
    }
}

impl fmt::Display for PackageManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Как именно артефакт превращается в установленную программу.
///
/// Вариант объявляется в манифесте явно: Lattice не угадывает по расширению файла.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum InstallStrategy {
    /// Распаковать архив в каталог версии.
    Portable {
        /// Корневая папка внутри архива, которую нужно срезать (например `app-1.2.3/`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        strip_prefix: Option<String>,
        /// Относительный путь до исполняемого файла после распаковки.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        executable: Option<String>,
    },

    /// Запустить системный установщик с фиксированным набором аргументов.
    NativeInstaller {
        /// Формат установщика.
        format: InstallerFormat,
        /// Аргументы тихого режима. Передаются массивом, без shell-разбора.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        silent_args: Vec<String>,
    },

    /// Отдать установку пакетному менеджеру.
    PackageManager {
        /// Менеджер.
        manager: PackageManager,
        /// Идентификатор пакета в этом менеджере.
        package: String,
    },

    /// Одиночный бинарник без упаковки.
    Raw {
        /// Имя исполняемого файла внутри скачанного файла.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        executable: Option<String>,
    },
}

impl InstallStrategy {
    /// Короткое имя варианта для UI и логов.
    pub const fn kind(&self) -> &'static str {
        match self {
            InstallStrategy::Portable { .. } => "portable",
            InstallStrategy::NativeInstaller { .. } => "native-installer",
            InstallStrategy::PackageManager { .. } => "package-manager",
            InstallStrategy::Raw { .. } => "raw",
        }
    }
}

impl fmt::Display for InstallStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_roundtrip() {
        let json = r#"{"type":"portable","stripPrefix":"app-1.2.3/","executable":"bin/app"}"#;
        let strategy: InstallStrategy =
            serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            strategy,
            InstallStrategy::Portable {
                strip_prefix: Some("app-1.2.3/".into()),
                executable: Some("bin/app".into())
            }
        );
        assert_eq!(serde_json::to_string(&strategy).unwrap_or_default(), json);
    }

    #[test]
    fn package_manager_is_kebab_cased() {
        let json = r#"{"type":"package-manager","manager":"brew","package":"xevfy/tap/foo"}"#;
        let strategy: InstallStrategy =
            serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(strategy, InstallStrategy::PackageManager { .. }));
        assert_eq!(strategy.kind(), "package-manager");
    }

    #[test]
    fn unknown_type_is_rejected() {
        let json = r#"{"type":"teleport"}"#;
        assert!(serde_json::from_str::<InstallStrategy>(json).is_err());
    }
}
