//! Исполнение плана установки: скачать, проверить, распаковать, активировать, записать.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use berth_core::{Channel, InstallStrategy, ProjectId, ProjectManifest, Target};
use berth_install::{InstallPlan, plan, plan_version, verify_bytes};
use berth_store::{InstalledApp, JsonStore, Paths, StateStore};
use semver::Version;

use crate::{archive::extract_archive, error::RuntimeError, http};

const SHIM_MARKER: &str = "managed by berth";

/// Этап установки: по нему UI рисует прогресс, а CLI — строки лога.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    /// Скачивание артефакта.
    Downloading,
    /// Проверка размера и SHA-256.
    Verifying,
    /// Распаковка в staging.
    Unpacking,
    /// Атомарный перенос staging в каталог версии.
    Activating,
    /// Запись установки в локальное состояние.
    Recording,
}

impl InstallStage {
    /// Стабильное имя для событий и логов.
    pub const fn as_str(self) -> &'static str {
        match self {
            InstallStage::Downloading => "downloading",
            InstallStage::Verifying => "verifying",
            InstallStage::Unpacking => "unpacking",
            InstallStage::Activating => "activating",
            InstallStage::Recording => "recording",
        }
    }
}

/// Снимок прогресса установки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallProgress {
    /// Что происходит.
    pub stage: InstallStage,
    /// Сколько байт уже получено.
    pub received: u64,
    /// Ожидаемый размер, если сервер его сообщил.
    pub total: Option<u64>,
}

impl InstallProgress {
    const fn at(stage: InstallStage) -> Self {
        Self {
            stage,
            received: 0,
            total: None,
        }
    }

    /// Процент скачивания (0–100), если размер известен.
    pub fn percent(self) -> Option<u8> {
        let total = self.total.filter(|total| *total > 0)?;
        let percent = self.received.saturating_mul(100) / total;
        Some(percent.min(100) as u8)
    }
}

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
        Self::with_paths(Paths::current()?)
    }

    /// Открыть окружение по заданным путям (нужно тестам и переносимым сборкам).
    pub fn with_paths(paths: Paths) -> Result<Self, RuntimeError> {
        fs::create_dir_all(&paths.root)?;
        fs::create_dir_all(&paths.apps)?;
        fs::create_dir_all(&paths.cache)?;
        fs::create_dir_all(&paths.bin)?;

        let store = JsonStore::load(paths.root.join("installed.json"))?;

        Ok(Self { paths, store })
    }

    /// Перечитать состояние с диска: CLI и UI могут менять его одновременно.
    pub fn reload(&mut self) -> Result<(), RuntimeError> {
        self.store = JsonStore::load(self.paths.root.join("installed.json"))?;
        Ok(())
    }

    /// Установить последнюю подходящую версию проекта.
    pub fn install(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        channel: Channel,
    ) -> Result<InstallOutcome, RuntimeError> {
        self.install_with_progress(manifest, target, channel, &mut |_| {})
    }

    /// Поставить конкретную версию проекта (нужно откатам и тестам совместимости).
    pub fn install_version(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        version: &Version,
    ) -> Result<InstallOutcome, RuntimeError> {
        self.install_version_with_progress(manifest, target, version, &mut |_| {})
    }

    /// То же, что `install_version`, но с отчётом о прогрессе.
    pub fn install_version_with_progress(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        version: &Version,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<InstallOutcome, RuntimeError> {
        let plan = plan_version(manifest, target, version)?;
        self.run_plan(plan, progress)
    }

    /// То же, но с отчётом о прогрессе на каждом этапе.
    pub fn install_with_progress(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        channel: Channel,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<InstallOutcome, RuntimeError> {
        let plan = plan(manifest, target, channel)?;
        self.run_plan(plan, progress)
    }

    /// Исполнить готовый план: скачать, проверить, распаковать, активировать, записать.
    fn run_plan(
        &mut self,
        plan: InstallPlan,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<InstallOutcome, RuntimeError> {
        let artifact = plan.artifact.clone();

        let progress = &mut *progress;
        let mut last_emit: Option<std::time::Instant> = None;
        let mut last_percent: i32 = -1;

        // Прогресс скачивания шлём не чаще ~8 раз в секунду: иначе UI захлёбывается
        // сотнями событий и отстаёт от реальности.
        let bytes = http::download(&artifact.url, |received, total| {
            let percent = total
                .filter(|total| *total > 0)
                .map(|total| (received.saturating_mul(100) / total) as i32)
                .unwrap_or(-1);
            let now = std::time::Instant::now();
            let due = last_emit
                .map(|last| now.duration_since(last).as_millis() >= 120)
                .unwrap_or(true);

            if percent == last_percent || !due {
                return;
            }

            last_percent = percent;
            last_emit = Some(now);

            progress(InstallProgress {
                stage: InstallStage::Downloading,
                received,
                total,
            });
        })?;
        let downloaded_bytes = bytes.len() as u64;

        progress(InstallProgress {
            stage: InstallStage::Verifying,
            received: downloaded_bytes,
            total: Some(downloaded_bytes),
        });
        verify_bytes(&bytes, &artifact)?;

        let staging = self.paths.staging_dir(&plan.project);
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir_all(&staging)?;

        progress(InstallProgress::at(InstallStage::Unpacking));
        let executable = self.apply(
            &artifact.install,
            &bytes,
            &artifact.url,
            &staging,
            &plan.project,
        )?;

        progress(InstallProgress::at(InstallStage::Activating));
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

        progress(InstallProgress::at(InstallStage::Recording));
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

    /// Обновить установленный проект, если в канале есть версия новее.
    ///
    /// `Ok(None)` — уже актуально.
    pub fn update(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
    ) -> Result<Option<InstallOutcome>, RuntimeError> {
        let installed = self.store.get(&manifest.id);
        let channel = installed
            .as_ref()
            .map(|app| app.channel)
            .unwrap_or_default();

        let latest = plan(manifest, target, channel)?.version;

        if !needs_update(installed.as_ref().map(|app| &app.version), &latest) {
            return Ok(None);
        }

        self.install(manifest, target, channel).map(Some)
    }

    /// Вернуться на предыдущую версию (и обратно — повторным вызовом).
    pub fn rollback(&mut self, id: &ProjectId) -> Result<InstallOutcome, RuntimeError> {
        let app = self
            .store
            .get(id)
            .ok_or_else(|| RuntimeError::NotInstalled(id.clone()))?;

        let previous = app
            .previous
            .clone()
            .ok_or_else(|| RuntimeError::RollbackUnavailable { id: id.clone() })?;

        let dir = self.paths.app_dir(id, &previous);
        if !dir.is_dir() {
            return Err(RuntimeError::RollbackUnavailable { id: id.clone() });
        }

        // Относительный путь до бинарника может отличаться между версиями (в имени архива есть
        // версия), поэтому сначала верим записанному пути, а потом ищем заново.
        let executable = match app.executable.as_deref() {
            Some(relative) if dir.join(relative).exists() => Some(PathBuf::from(relative)),
            _ => find_executable(&dir, id),
        };

        let mut next = app;
        next.version = previous.clone();
        next.installed_at_ms = now_ms();
        next.install_dir = dir.display().to_string();
        next.executable = executable
            .as_ref()
            .map(|path| path.to_string_lossy().to_string());

        // `record` сам переставит `previous`: текущая версия станет целью отката.
        self.store.record(next);
        self.store.flush()?;

        if let Some(exe) = &executable {
            self.write_shim(id, &dir.join(exe))?;
        }

        Ok(InstallOutcome {
            id: id.clone(),
            version: previous,
            dir,
            executable,
            downloaded_bytes: 0,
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

    /// Открыть проект так, как это ожидает пользователь.
    ///
    /// `.app`-бандл открывается как приложение, а консольный бинарник — в терминале,
    /// иначе запуск `rg` не показал бы вообще ничего.
    pub fn launch(&self, id: &ProjectId) -> Result<(), RuntimeError> {
        let executable = self.executable_path(id)?;
        open_for_user(&executable)
    }

    /// Положить в `bin` скрипт-обёртку, чтобы программу было видно в терминале.
    fn write_shim(&self, id: &ProjectId, exe: &Path) -> Result<(), RuntimeError> {
        write_shim(&self.paths.bin, id, exe)
    }
}

/// Есть ли смысл ставить `latest`, если стоит `current`.
pub fn needs_update(current: Option<&Version>, latest: &Version) -> bool {
    match current {
        Some(current) => latest > current,
        None => true,
    }
}

#[cfg(target_os = "macos")]
fn open_for_user(executable: &Path) -> Result<(), RuntimeError> {
    let bundle = app_bundle(executable);

    let status = match bundle {
        Some(bundle) => Command::new("open").arg(bundle).status(),
        None => Command::new("open")
            .args(["-a", "Terminal"])
            .arg(executable)
            .status(),
    }
    .map_err(|err| RuntimeError::LaunchFailed {
        path: executable.display().to_string(),
        message: err.to_string(),
    })?;

    if status.success() {
        Ok(())
    } else {
        Err(RuntimeError::LaunchFailed {
            path: executable.display().to_string(),
            message: status.to_string(),
        })
    }
}

#[cfg(target_os = "macos")]
fn app_bundle(path: &Path) -> Option<&Path> {
    path.ancestors()
        .find(|ancestor| ancestor.extension().is_some_and(|ext| ext == "app"))
}

#[cfg(target_os = "linux")]
fn open_for_user(executable: &Path) -> Result<(), RuntimeError> {
    const TERMINALS: [(&str, &[&str]); 5] = [
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("alacritty", &["-e"]),
        ("xterm", &["-e"]),
    ];

    for (terminal, args) in TERMINALS {
        if Command::new(terminal)
            .args(args)
            .arg(executable)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }

    Err(RuntimeError::LaunchFailed {
        path: executable.display().to_string(),
        message: "no terminal emulator found".to_owned(),
    })
}

#[cfg(target_os = "windows")]
fn open_for_user(executable: &Path) -> Result<(), RuntimeError> {
    Command::new("cmd")
        .args(["/c", "start", "", &executable.display().to_string()])
        .spawn()
        .map(|_| ())
        .map_err(|err| RuntimeError::LaunchFailed {
            path: executable.display().to_string(),
            message: err.to_string(),
        })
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

    fn temp_paths(tag: &str) -> Paths {
        let root = std::env::temp_dir().join(format!("berth-runtime-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        Paths {
            root: root.join("state"),
            apps: root.join("apps"),
            cache: root.join("cache"),
            bin: root.join("bin"),
        }
    }

    fn make_version_dir(paths: &Paths, id: &ProjectId, version: &str) -> PathBuf {
        let version: Version = version.parse().unwrap_or_else(|e| panic!("{e}"));
        let dir = paths.app_dir(id, &version);
        fs::create_dir_all(dir.join("bin")).unwrap_or_else(|e| panic!("{e}"));

        let exe = dir.join("bin/demo");
        fs::write(&exe, b"#!/bin/sh\necho demo\n").unwrap_or_else(|e| panic!("{e}"));
        make_executable(&exe).unwrap_or_else(|e| panic!("{e}"));

        dir
    }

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
        let paths = temp_paths("find-exe");
        let id = ProjectId::new("lyrix").unwrap_or_else(|e| panic!("{e}"));
        let dir = make_version_dir(&paths, &id, "1.0.0");

        // Внутри есть и «документация», и исполняемый файл.
        fs::write(dir.join("README.md"), b"docs").unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(
            find_executable(&dir, &id),
            Some(PathBuf::from("bin/demo")),
            "the only executable file must be picked"
        );

        fs::remove_dir_all(paths.root.parent().unwrap_or(&paths.root)).unwrap_or_default();
    }

    #[test]
    fn update_decision_compares_versions() {
        let latest: Version = "1.5.0".parse().unwrap_or_else(|e| panic!("{e}"));

        assert!(needs_update(None, &latest));
        assert!(needs_update(
            Some(&"1.4.0".parse().unwrap_or_else(|e| panic!("{e}"))),
            &latest
        ));
        assert!(!needs_update(
            Some(&"1.5.0".parse().unwrap_or_else(|e| panic!("{e}"))),
            &latest
        ));
        assert!(!needs_update(
            Some(&"1.6.0".parse().unwrap_or_else(|e| panic!("{e}"))),
            &latest
        ));
    }

    #[test]
    fn rollback_swaps_versions_and_rewires_shim() {
        let paths = temp_paths("rollback");
        let mut runtime = Runtime::with_paths(paths.clone()).unwrap_or_else(|e| panic!("{e}"));
        let id = ProjectId::new("demo").unwrap_or_else(|e| panic!("{e}"));

        let old_dir = make_version_dir(&paths, &id, "1.0.0");
        let new_dir = make_version_dir(&paths, &id, "2.0.0");

        let app = InstalledApp {
            id: id.clone(),
            version: "2.0.0".parse().unwrap_or_else(|e| panic!("{e}")),
            channel: Channel::Stable,
            previous: Some("1.0.0".parse().unwrap_or_else(|e| panic!("{e}"))),
            installed_at_ms: 1,
            install_dir: new_dir.display().to_string(),
            executable: Some("bin/demo".into()),
            strategy: InstallStrategy::Portable {
                strip_prefix: None,
                executable: Some("bin/demo".into()),
            },
            pinned: false,
        };

        runtime.store.record(app);
        runtime.store.flush().unwrap_or_else(|e| panic!("{e}"));

        let outcome = runtime.rollback(&id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(outcome.version.to_string(), "1.0.0");
        assert_eq!(outcome.dir, old_dir);

        let state = runtime
            .store
            .get(&id)
            .unwrap_or_else(|| panic!("record must survive rollback"));
        assert_eq!(
            state.previous.map(|version| version.to_string()).as_deref(),
            Some("2.0.0")
        );

        let shim = fs::read_to_string(paths.bin.join("demo")).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            shim.contains("1.0.0"),
            "shim must point to the rolled-back version: {shim}"
        );

        // Повторный rollback возвращает вперёд.
        let forward = runtime.rollback(&id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(forward.version.to_string(), "2.0.0");

        fs::remove_dir_all(paths.root.parent().unwrap_or(&paths.root)).unwrap_or_default();
    }
}
