//! Исполнение плана установки: скачать, проверить, распаковать, активировать, записать.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use berth_core::{Channel, InstallStrategy, ProjectId, ProjectManifest, Target};
use berth_install::{plan, verify_bytes};
use berth_store::{InstalledApp, JsonStore, Paths, StateStore};
use semver::Version;

use crate::{archive::extract_archive, error::RuntimeError, http};

const SHIM_MARKER: &str = "managed by berth";

/// Что получилось в результате установки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    /// Проект.
    pub id: ProjectId,
    /// Установленная версия.
    pub version: Version,
    /// Каталог версии на диске.
    pub dir: PathBuf,
    /// Относительный путь до исполняемого файла, если удалось его найти.
    pub executable: Option<PathBuf>,
    /// Сколько байт было скачано.
    pub downloaded_bytes: u64,
}

/// Связка домена с реальным миром: HTTP, архивы, файлы, состояние.
#[derive(Debug)]
pub struct Runtime {
    /// Куда складывать файлы.
    pub paths: Paths,
    /// Где хранится состояние установок.
    pub store: JsonStore,
}

impl Runtime {
    /// Открыть (или создать) рабочее окружение текущего пользователя.
    pub fn open() -> Result<Self, RuntimeError> {
        let paths = Paths::current()?;
        fs::create_dir_all(&paths.root)?;
        fs::create_dir_all(&paths.apps)?;
        fs::create_dir_all(&paths.cache)?;
        fs::create_dir_all(&paths.bin)?;

        let store = JsonStore::load(paths.root.join("installed.json"))?;

        Ok(Self { paths, store })
    }

    /// Установить последнюю подходящую версию проекта.
    pub fn install(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        channel: Channel,
    ) -> Result<InstallOutcome, RuntimeError> {
        let plan = plan(manifest, target, channel)?;
        let artifact = plan.artifact.clone();

        let bytes = http::get(&artifact.url)?;
        verify_bytes(&bytes, &artifact)?;
        let downloaded_bytes = bytes.len() as u64;

        let staging = self.paths.staging_dir(&plan.project);
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir_all(&staging)?;

        let executable = self.apply(
            &artifact.install,
            &bytes,
            &artifact.url,
            &staging,
            &plan.project,
        )?;

        let target_dir = self.paths.app_dir(&plan.project, &plan.version);
        if let Some(parent) = target_dir.parent() {
            fs::create_dir_all(parent)?;
        }
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir)?;
        }
        fs::rename(&staging, &target_dir)?;

        if let Some(exe) = &executable {
            self.write_shim(&plan.project, &target_dir.join(exe))?;
        }

        let app = InstalledApp {
            id: plan.project.clone(),
            version: plan.version.clone(),
            channel: plan.channel,
            previous: None,
            installed_at_ms: now_ms(),
            install_dir: target_dir.display().to_string(),
            executable: executable
                .as_ref()
                .map(|path| path.to_string_lossy().to_string()),
            strategy: artifact.install.clone(),
            pinned: false,
        };

        self.store.record(app);
        self.store.flush()?;

        Ok(InstallOutcome {
            id: plan.project,
            version: plan.version,
            dir: target_dir,
            executable,
            downloaded_bytes,
        })
    }

    /// Разложить скачанные байты в staging и вернуть путь до исполняемого файла.
    fn apply(
        &self,
        strategy: &InstallStrategy,
        bytes: &[u8],
        url: &str,
        staging: &Path,
        id: &ProjectId,
    ) -> Result<Option<PathBuf>, RuntimeError> {
        match strategy {
            InstallStrategy::Portable {
                strip_prefix,
                executable,
            } => {
                extract_archive(bytes, staging, strip_prefix.as_deref())?;

                match executable {
                    Some(declared) => {
                        let path = PathBuf::from(declared);
                        if !staging.join(&path).exists() {
                            return Err(RuntimeError::Archive(format!(
                                "declared executable `{declared}` is missing after extraction"
                            )));
                        }
                        Ok(Some(path))
                    }
                    None => Ok(find_executable(staging, id)),
                }
            }

            InstallStrategy::Raw { executable } => {
                let name = match executable {
                    Some(name) => name.clone(),
                    None => file_name_from_url(url)
                        .ok_or_else(|| RuntimeError::NoFileName(url.to_owned()))?,
                };

                let path = PathBuf::from(&name);
                if path.components().count() != 1 {
                    return Err(RuntimeError::Archive(format!(
                        "raw executable must be a plain file name, got `{name}`"
                    )));
                }

                let dest = staging.join(&path);
                fs::write(&dest, bytes)?;
                make_executable(&dest)?;

                Ok(Some(path))
            }

            other => Err(RuntimeError::UnsupportedStrategy(other.kind().to_owned())),
        }
    }

    /// Убрать установленный проект и его shim.
    pub fn uninstall(&mut self, id: &ProjectId) -> Result<(), RuntimeError> {
        let app = self
            .store
            .remove(id)
            .ok_or_else(|| RuntimeError::NotInstalled(id.clone()))?;

        let dir = PathBuf::from(&app.install_dir);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        if let Some(parent) = dir.parent() {
            // Каталог проекта мог остаться пустым — убираем, но не настаиваем.
            let _ = fs::remove_dir(parent);
        }

        remove_shim(&self.paths.bin, id)?;
        self.store.flush()?;

        Ok(())
    }

    /// Абсолютный путь до исполняемого файла установленного проекта.
    pub fn executable_path(&self, id: &ProjectId) -> Result<PathBuf, RuntimeError> {
        let app = self
            .store
            .get(id)
            .ok_or_else(|| RuntimeError::NotInstalled(id.clone()))?;

        let executable = app
            .executable
            .ok_or_else(|| RuntimeError::NoExecutable { id: id.clone() })?;

        Ok(PathBuf::from(app.install_dir).join(executable))
    }

    /// Готовая команда запуска установленного проекта.
    pub fn command(&self, id: &ProjectId) -> Result<Command, RuntimeError> {
        Ok(Command::new(self.executable_path(id)?))
    }

    /// Положить в `bin` скрипт-обёртку, чтобы программу было видно в терминале.
    fn write_shim(&self, id: &ProjectId, exe: &Path) -> Result<(), RuntimeError> {
        write_shim(&self.paths.bin, id, exe)
    }
}

#[cfg(unix)]
fn write_shim(bin: &Path, id: &ProjectId, exe: &Path) -> Result<(), RuntimeError> {
    let path = bin.join(id.as_str());
    let body = format!(
        "#!/bin/sh\n# {SHIM_MARKER}\nexec \"{}\" \"$@\"\n",
        exe.display()
    );

    if path.exists() && !is_our_shim(&path) {
        // Чужой файл не трогаем.
        return Ok(());
    }

    fs::write(&path, body)?;
    make_executable(&path)?;
    Ok(())
}

#[cfg(windows)]
fn write_shim(bin: &Path, id: &ProjectId, exe: &Path) -> Result<(), RuntimeError> {
    let path = bin.join(format!("{}.cmd", id.as_str()));
    let body = format!(
        "@echo off\nrem {SHIM_MARKER}\r\n\"{}\" %*\r\n",
        exe.display()
    );

    if path.exists() && !is_our_shim(&path) {
        return Ok(());
    }

    fs::write(&path, body)?;
    Ok(())
}

fn is_our_shim(path: &Path) -> bool {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).contains(SHIM_MARKER))
        .unwrap_or(false)
}

#[cfg(unix)]
fn remove_shim(bin: &Path, id: &ProjectId) -> Result<(), RuntimeError> {
    remove_our_shim(&bin.join(id.as_str()))
}

#[cfg(windows)]
fn remove_shim(bin: &Path, id: &ProjectId) -> Result<(), RuntimeError> {
    remove_our_shim(&bin.join(format!("{}.cmd", id.as_str())))
}

fn remove_our_shim(path: &Path) -> Result<(), RuntimeError> {
    if path.exists() && is_our_shim(path) {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), RuntimeError> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(permissions.mode() | 0o755);
    fs::set_permissions(path, permissions)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), RuntimeError> {
    Ok(())
}

fn file_name_from_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

/// Найти правдоподобный бинарник в распакованном дереве.
///
/// Манифесты, собранные автоматически из GitHub Releases, не всегда знают точное имя файла,
/// поэтому ищем исполняемые файлы и предпочитаем совпадающие с идентификатором проекта.
pub fn find_executable(root: &Path, id: &ProjectId) -> Option<PathBuf> {
    let mut found: Vec<(u8, usize, PathBuf)> = Vec::new();
    collect_executables(root, root, id, 0, &mut found);

    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    found.into_iter().next().map(|(_, _, path)| path)
}

fn collect_executables(
    root: &Path,
    dir: &Path,
    id: &ProjectId,
    depth: u8,
    out: &mut Vec<(u8, usize, PathBuf)>,
) {
    if depth > 6 || out.len() > 256 {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };

        if meta.is_dir() {
            collect_executables(root, &path, id, depth + 1, out);
            continue;
        }

        if !meta.is_file() || !is_executable(&meta) {
            continue;
        }

        let name = entry.file_name().to_string_lossy().to_lowercase();
        let stem = Path::new(&name)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        let rank = if stem == id.as_str() {
            0
        } else if stem.contains(id.as_str()) {
            1
        } else {
            2
        };

        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };

        out.push((
            depth * 10 + rank,
            relative.components().count(),
            relative.to_path_buf(),
        ));
    }
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(meta: &fs::Metadata) -> bool {
    meta.is_file() && meta.len() > 0
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_file_name_ignores_query() {
        assert_eq!(
            file_name_from_url("https://example.com/a/rg.tar.gz?download=1"),
            Some("rg.tar.gz".to_owned())
        );
        assert_eq!(file_name_from_url("https://example.com/"), None);
    }

    #[test]
    fn finds_executable_named_like_project() {
        let dir = std::env::temp_dir().join(format!("berth-find-exe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("inner")).unwrap_or_else(|e| panic!("{e}"));

        fs::write(dir.join("inner/README.md"), b"docs").unwrap_or_else(|e| panic!("{e}"));
        fs::write(dir.join("inner/lyrix"), b"#!/bin/sh\n").unwrap_or_else(|e| panic!("{e}"));
        make_executable(&dir.join("inner/lyrix")).unwrap_or_else(|e| panic!("{e}"));

        let id = ProjectId::new("lyrix").unwrap_or_else(|e| panic!("{e}"));
        let found = find_executable(&dir, &id);

        assert_eq!(found, Some(PathBuf::from("inner/lyrix")));
        fs::remove_dir_all(&dir).unwrap_or_default();
    }
}
