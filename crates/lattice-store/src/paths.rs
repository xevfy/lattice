use std::{env, fs, path::PathBuf};

use lattice_core::Os;

/// Ошибка определения каталогов.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathsError {
    #[error("cannot determine home directory: {0} is not set")]
    NoHome(&'static str),

    #[error("cannot migrate state: {0}")]
    Migrate(String),
}

/// Куда Lattice пишет файлы на текущей машине.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Корень состояния (`~/Library/Application Support/lattice` и аналоги).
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
        Self::with_brand(home, os, "lattice")
    }

    fn with_brand(home: &std::path::Path, os: Os, id: &str) -> Self {
        match os {
            Os::Macos => {
                let root = home.join("Library/Application Support").join(id);
                let apps = if id == "berth" { "Berth" } else { "Lattice" };
                Self {
                    apps: home.join("Applications").join(apps),
                    cache: root.join("cache"),
                    bin: home.join(".local/bin"),
                    root,
                }
            }
            Os::Linux => {
                let root = home.join(".local/share").join(id);
                Self {
                    apps: root.join("apps"),
                    cache: root.join("cache"),
                    bin: home.join(".local/bin"),
                    root,
                }
            }
            Os::Windows => {
                let base = home.join("AppData/Local/Lattice");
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
            let base = home.join("Lattice");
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

    /// Прежние каталоги Berth на этой машине.
    fn legacy() -> Result<Self, PathsError> {
        #[cfg(target_os = "windows")]
        let home = env::var_os("LOCALAPPDATA").ok_or(PathsError::NoHome("LOCALAPPDATA"))?;
        #[cfg(not(target_os = "windows"))]
        let home = env::var_os("HOME").ok_or(PathsError::NoHome("HOME"))?;

        let home = PathBuf::from(home);

        #[cfg(target_os = "windows")]
        {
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
            Ok(Self::with_brand(
                &home,
                if cfg!(target_os = "macos") {
                    Os::Macos
                } else {
                    Os::Linux
                },
                "berth",
            ))
        }
    }

    /// Перенести каталоги Berth при первом запуске Lattice.
    ///
    /// Возвращает прежние пути, если что-то действительно перенесли: по ним
    /// вызывающий код правит абсолютные пути в записях об установках.
    pub fn adopt_legacy(&self) -> Result<Option<Paths>, PathsError> {
        let old = Self::legacy()?;
        let mut moved = false;

        for (from, to) in [(&old.root, &self.root), (&old.apps, &self.apps)] {
            if !from.exists() || from == to {
                continue;
            }

            // Пустой каталог, созданный предыдущим запуском, можно заменить.
            if to.exists() {
                let empty = fs::read_dir(to)
                    .map_err(|err| PathsError::Migrate(err.to_string()))?
                    .next()
                    .is_none();
                if !empty {
                    continue;
                }
                fs::remove_dir(to).map_err(|err| PathsError::Migrate(err.to_string()))?;
            }

            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|err| PathsError::Migrate(err.to_string()))?;
            }
            fs::rename(from, to).map_err(|err| PathsError::Migrate(err.to_string()))?;
            moved = true;
        }

        Ok(moved.then_some(old))
    }

    /// Каталог конкретной версии проекта.
    pub fn app_dir(&self, id: &lattice_core::ProjectId, version: &semver::Version) -> PathBuf {
        self.apps.join(id.as_str()).join(version.to_string())
    }

    /// Каталог для временных файлов установки конкретного проекта.
    pub fn staging_dir(&self, id: &lattice_core::ProjectId) -> PathBuf {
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
            Path::new("/Users/dev/Library/Application Support/lattice")
        );
        assert_eq!(paths.apps, Path::new("/Users/dev/Applications/Lattice"));
        assert_eq!(paths.bin, Path::new("/Users/dev/.local/bin"));
    }

    #[test]
    fn linux_paths() {
        let paths = Paths::for_home(Path::new("/home/dev"), Os::Linux);
        assert_eq!(paths.apps, Path::new("/home/dev/.local/share/lattice/apps"));
        assert_eq!(
            paths.cache,
            Path::new("/home/dev/.local/share/lattice/cache")
        );
    }

    #[test]
    fn windows_paths() {
        let paths = Paths::for_home(Path::new("C:\\Users\\dev"), Os::Windows);
        assert_eq!(
            paths.root,
            PathBuf::from("C:\\Users\\dev").join("AppData/Local/Lattice")
        );
        assert_eq!(
            paths.bin,
            PathBuf::from("C:\\Users\\dev").join("AppData/Local/Lattice/bin")
        );
    }

    #[test]
    fn app_dir_is_versioned() {
        let paths = Paths::for_home(Path::new("/home/dev"), Os::Linux);
        let id = lattice_core::ProjectId::new("demo").unwrap_or_else(|e| panic!("{e}"));
        let dir = paths.app_dir(&id, &semver::Version::new(1, 4, 0));
        assert_eq!(
            dir,
            Path::new("/home/dev/.local/share/lattice/apps/demo/1.4.0")
        );
    }
}
