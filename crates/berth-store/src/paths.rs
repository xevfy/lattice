use std::{env, path::PathBuf};

use berth_core::Os;

/// Ошибка определения каталогов.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathsError {
    #[error("cannot determine home directory: {0} is not set")]
    NoHome(&'static str),
}

/// Куда Berth пишет файлы на текущей машине.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Корень состояния (`~/Library/Application Support/berth` и аналоги).
    pub root: PathBuf,
    /// Каталог установленных программ: `<apps>/<id>/<version>`.
    pub apps: PathBuf,
    /// Скачанные артефакты и staging-каталоги.
    pub cache: PathBuf,
    /// Куда кладутся shim-скрипты и `.desktop`-файлы.
    pub bin: PathBuf,
}

impl Paths {
    /// Каталоги для домашней директории и конкретной ОС.
    pub fn for_home(home: &std::path::Path, os: Os) -> Self {
        match os {
            Os::Macos => Self {
                root: home.join("Library/Application Support/berth"),
                apps: home.join("Applications/Berth"),
                cache: home.join("Library/Application Support/berth/cache"),
                bin: home.join(".local/bin"),
            },
            Os::Linux => Self {
                root: home.join(".local/share/berth"),
                apps: home.join(".local/share/berth/apps"),
                cache: home.join(".local/share/berth/cache"),
                bin: home.join(".local/bin"),
            },
            Os::Windows => {
                let base = home.join("AppData/Local/Berth");
                Self {
                    apps: base.join("apps"),
                    cache: base.join("cache"),
                    bin: base.join("bin"),
                    root: base,
                }
            }
        }
    }

    /// Каталоги для текущей машины.
    pub fn current() -> Result<Self, PathsError> {
        #[cfg(target_os = "windows")]
        let home = env::var_os("LOCALAPPDATA").ok_or(PathsError::NoHome("LOCALAPPDATA"))?;
        #[cfg(not(target_os = "windows"))]
        let home = env::var_os("HOME").ok_or(PathsError::NoHome("HOME"))?;

        let home = PathBuf::from(home);

        #[cfg(target_os = "windows")]
        {
            // На Windows LOCALAPPDATA уже указывает на профиль приложений, строим от него.
            let base = home.join("Berth");
            Ok(Self {
                apps: base.join("apps"),
                cache: base.join("cache"),
                bin: base.join("bin"),
                root: base,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Self::for_home(
                &home,
                if cfg!(target_os = "macos") {
                    Os::Macos
                } else {
                    Os::Linux
                },
            ))
        }
    }

    /// Каталог конкретной версии проекта.
    pub fn app_dir(&self, id: &berth_core::ProjectId, version: &semver::Version) -> PathBuf {
        self.apps.join(id.as_str()).join(version.to_string())
    }

    /// Каталог для временных файлов установки конкретного проекта.
    pub fn staging_dir(&self, id: &berth_core::ProjectId) -> PathBuf {
        self.cache.join("staging").join(id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn macos_paths() {
        let paths = Paths::for_home(Path::new("/Users/dev"), Os::Macos);
        assert_eq!(
            paths.root,
            Path::new("/Users/dev/Library/Application Support/berth")
        );
        assert_eq!(paths.apps, Path::new("/Users/dev/Applications/Berth"));
        assert_eq!(paths.bin, Path::new("/Users/dev/.local/bin"));
    }

    #[test]
    fn linux_paths() {
        let paths = Paths::for_home(Path::new("/home/dev"), Os::Linux);
        assert_eq!(paths.apps, Path::new("/home/dev/.local/share/berth/apps"));
        assert_eq!(paths.cache, Path::new("/home/dev/.local/share/berth/cache"));
    }

    #[test]
    fn windows_paths() {
        let paths = Paths::for_home(Path::new("C:\\Users\\dev"), Os::Windows);
        assert_eq!(
            paths.root,
            PathBuf::from("C:\\Users\\dev").join("AppData/Local/Berth")
        );
        assert_eq!(
            paths.bin,
            PathBuf::from("C:\\Users\\dev").join("AppData/Local/Berth/bin")
        );
    }

    #[test]
    fn app_dir_is_versioned() {
        let paths = Paths::for_home(Path::new("/home/dev"), Os::Linux);
        let id = berth_core::ProjectId::new("lyrix").unwrap();
        let dir = paths.app_dir(&id, &semver::Version::new(1, 4, 0));
        assert_eq!(
            dir,
            Path::new("/home/dev/.local/share/berth/apps/lyrix/1.4.0")
        );
    }
}
