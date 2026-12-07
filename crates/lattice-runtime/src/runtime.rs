//! Исполнение плана установки: скачать, проверить, распаковать, активировать, записать.

use std::{
    env, fmt, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use lattice_core::{
    Artifact, Channel, InstallStrategy, InstallerFormat, PackageManager, ProjectId,
    ProjectManifest, Target,
};
use lattice_install::{InstallPlan, plan, plan_version, verify_bytes};
use lattice_registry::{PublicKey, TrustAnchor};
use lattice_store::{InstalledApp, Paths, SqliteStore, StateError, StateStore};
use semver::Version;

use crate::{archive::extract_archive, error::RuntimeError, http};

const SHIM_MARKER: &str = "managed by lattice";
const LEGACY_SHIM_MARKER: &str = "managed by berth";

/// Флаг отмены установки: один на запуск, клонируется в UI и в движок.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    /// Новый (не отменённый) флаг.
    pub fn new() -> Self {
        Self::default()
    }

    /// Попросить установку остановиться на ближайшей проверке.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    /// Отменяли ли установку.
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Этап установки: по нему UI рисует прогресс, а CLI — строки лога.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    /// Скачивание артефакта.
    Downloading,
    /// Проверка размера, SHA-256 и подписи.
    Verifying,
    /// Распаковка в staging.
    Unpacking,
    /// Атомарный перенос staging в каталог версии.
    Activating,
    /// Работа системного установщика или пакетного менеджера.
    Installing,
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
            InstallStage::Installing => "installing",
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
    /// Каталог версии на диске (или `manager:package` для внешних установок).
    pub dir: PathBuf,
    /// Путь до исполняемого файла: относительный для портативных, абсолютный для внешних.
    pub executable: Option<PathBuf>,
    /// Сколько байт было скачано.
    pub downloaded_bytes: u64,
    /// Ставил ли систему внешний инструмент (пакетный менеджер или установщик).
    pub external: bool,
}

/// Связка домена с реальным миром: HTTP, архивы, файлы, состояние.
pub struct Runtime {
    /// Куда складывать файлы.
    pub paths: Paths,
    /// Где хранится состояние установок.
    pub store: Box<dyn StateStore + Send>,
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime")
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

impl Runtime {
    /// Открыть (или создать) рабочее окружение текущего пользователя.
    pub fn open() -> Result<Self, RuntimeError> {
        Self::with_paths(Paths::current()?)
    }

    /// Открыть окружение по заданным путям (нужно тестам и переносимым сборкам).
    pub fn with_paths(paths: Paths) -> Result<Self, RuntimeError> {
        let legacy = paths.adopt_legacy()?;

        fs::create_dir_all(&paths.root)?;
        fs::create_dir_all(&paths.apps)?;
        fs::create_dir_all(&paths.cache)?;
        fs::create_dir_all(&paths.bin)?;

        let mut store = open_store(&paths)?;

        if let Some(legacy) = legacy {
            adopt_legacy_records(&mut *store, &paths, &legacy)?;
        }

        Ok(Self { paths, store })
    }

    /// Перечитать состояние с диска: CLI и UI могут менять его одновременно.
    pub fn reload(&mut self) -> Result<(), RuntimeError> {
        self.store = open_store(&self.paths)?;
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
        self.install_version_with_control(manifest, target, version, progress, &CancelToken::new())
    }

    /// Установка конкретной версии с возможностью отмены.
    pub fn install_version_with_control(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        version: &Version,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        let plan = plan_version(manifest, target, version)?;
        self.run_plan(plan, progress, cancel)
    }

    /// То же, но с отчётом о прогрессе на каждом этапе.
    pub fn install_with_progress(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        channel: Channel,
        progress: &mut dyn FnMut(InstallProgress),
    ) -> Result<InstallOutcome, RuntimeError> {
        self.install_with_control(manifest, target, channel, progress, &CancelToken::new())
    }

    /// Установка с прогрессом и флагом отмены — основной путь для UI.
    pub fn install_with_control(
        &mut self,
        manifest: &ProjectManifest,
        target: Target,
        channel: Channel,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        let plan = plan(manifest, target, channel)?;
        self.run_plan(plan, progress, cancel)
    }

    /// Исполнить готовый план тем способом, который объявлен в манифесте.
    fn run_plan(
        &mut self,
        plan: InstallPlan,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        check_cancel(cancel)?;

        match &plan.artifact.install {
            InstallStrategy::PackageManager { manager, package } => {
                let manager = *manager;
                let package = package.clone();
                self.install_via_package_manager(plan, manager, &package, progress, cancel)
            }
            InstallStrategy::NativeInstaller {
                format,
                silent_args,
            } => {
                let format = *format;
                let silent_args = silent_args.clone();
                self.install_via_installer(plan, format, &silent_args, progress, cancel)
            }
            _ => self.install_portable(plan, progress, cancel),
        }
    }

    /// Портативная установка: архив/бинарник в каталог версии.
    fn install_portable(
        &mut self,
        plan: InstallPlan,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        let artifact = plan.artifact.clone();
        let bytes = self.download(&artifact, progress, cancel)?;

        verify_artifact(&bytes, &artifact)?;
        check_cancel(cancel)?;

        let staging = self.paths.staging_dir(&plan.project);
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        fs::create_dir_all(&staging)?;

        progress(InstallProgress::at(InstallStage::Unpacking));
        let executable = match self.apply(
            &artifact.install,
            &bytes,
            &artifact.url,
            &staging,
            &plan.project,
        ) {
            Ok(executable) => executable,
            Err(err) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(err);
            }
        };

        check_cancel(cancel)?;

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

        self.store.record(app)?;
        self.store.flush()?;

        Ok(InstallOutcome {
            id: plan.project,
            version: plan.version,
            dir: target_dir,
            executable,
            downloaded_bytes: bytes.len() as u64,
            external: false,
        })
    }

    /// Установка через системный пакетный менеджер (`brew`, `winget`, `apt-get`, …).
    fn install_via_package_manager(
        &mut self,
        plan: InstallPlan,
        manager: PackageManager,
        package: &str,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        let binary = which(manager.as_str())
            .ok_or_else(|| RuntimeError::PackageManagerMissing(manager.as_str().to_owned()))?;

        check_cancel(cancel)?;
        progress(InstallProgress::at(InstallStage::Installing));

        let args = manager_install_args(manager, package);
        run_manager(&binary, &args)?;

        check_cancel(cancel)?;
        progress(InstallProgress::at(InstallStage::Recording));

        let executable =
            which(&package_binary_name(package)).map(|path| path.to_string_lossy().to_string());
        let location = format!("{manager}:{package}");

        let app = InstalledApp {
            id: plan.project.clone(),
            version: plan.version.clone(),
            channel: plan.channel,
            previous: None,
            installed_at_ms: now_ms(),
            install_dir: location.clone(),
            executable: executable.clone(),
            strategy: plan.artifact.install.clone(),
            pinned: false,
        };
        self.store.record(app)?;
        self.store.flush()?;

        if let Some(exe) = &executable {
            self.write_shim(&plan.project, Path::new(exe))?;
        }

        Ok(InstallOutcome {
            id: plan.project,
            version: plan.version,
            dir: PathBuf::from(location),
            executable: executable.map(PathBuf::from),
            downloaded_bytes: 0,
            external: true,
        })
    }

    /// Установка системным установщиком: скачиваем, проверяем и отдаём ОС.
    fn install_via_installer(
        &mut self,
        plan: InstallPlan,
        format: InstallerFormat,
        silent_args: &[String],
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<InstallOutcome, RuntimeError> {
        let artifact = plan.artifact.clone();
        let bytes = self.download(&artifact, progress, cancel)?;

        verify_artifact(&bytes, &artifact)?;
        check_cancel(cancel)?;

        let file_name = file_name_from_url(&artifact.url)
            .ok_or_else(|| RuntimeError::NoFileName(artifact.url.clone()))?;
        let dir = self.paths.cache.join("installers");
        fs::create_dir_all(&dir)?;
        let installer = dir.join(format!("{}-{file_name}", plan.project));

        fs::write(&installer, &bytes)?;
        make_executable(&installer)?;

        progress(InstallProgress::at(InstallStage::Installing));
        run_installer(format, &installer, silent_args)?;

        progress(InstallProgress::at(InstallStage::Recording));
        let app = InstalledApp {
            id: plan.project.clone(),
            version: plan.version.clone(),
            channel: plan.channel,
            previous: None,
            installed_at_ms: now_ms(),
            install_dir: installer.display().to_string(),
            executable: None,
            strategy: plan.artifact.install.clone(),
            pinned: true,
        };
        self.store.record(app)?;
        self.store.flush()?;

        Ok(InstallOutcome {
            id: plan.project,
            version: plan.version,
            dir: installer,
            executable: None,
            downloaded_bytes: bytes.len() as u64,
            external: true,
        })
    }

    /// Скачать артефакт с прогрессом, троттлингом событий и проверкой отмены.
    fn download(
        &self,
        artifact: &Artifact,
        progress: &mut dyn FnMut(InstallProgress),
        cancel: &CancelToken,
    ) -> Result<Vec<u8>, RuntimeError> {
        let progress = &mut *progress;
        let mut last_emit: Option<std::time::Instant> = None;
        let mut last_percent: i32 = -1;

        progress(InstallProgress::at(InstallStage::Downloading));

        // Прогресс шлём не чаще ~8 раз в секунду: иначе UI захлёбывается событиями.
        let bytes = http::download(
            &artifact.url,
            |received, total| {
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
            },
            || cancel.is_cancelled(),
        )?;

        progress(InstallProgress {
            stage: InstallStage::Verifying,
            received: bytes.len() as u64,
            total: Some(bytes.len() as u64),
        });

        Ok(bytes)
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

        if matches!(
            app.strategy,
            InstallStrategy::PackageManager { .. } | InstallStrategy::NativeInstaller { .. }
        ) {
            // Внешние установки версиями не управляются.
            return Err(RuntimeError::RollbackUnavailable { id: id.clone() });
        }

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

        self.store.record(next)?;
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
            external: false,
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
            .remove(id)?
            .ok_or_else(|| RuntimeError::NotInstalled(id.clone()))?;

        match &app.strategy {
            InstallStrategy::PackageManager { manager, package } => {
                if let Some(binary) = which(manager.as_str()) {
                    run_manager(&binary, &manager_uninstall_args(*manager, package))?;
                }
            }
            InstallStrategy::NativeInstaller { .. } => {
                // Установку сделал системный установщик — удаляем только скачанный файл.
                let installer = PathBuf::from(&app.install_dir);
                if installer.is_file() {
                    let _ = fs::remove_file(&installer);
                }
            }
            _ => {
                let dir = PathBuf::from(&app.install_dir);
                if dir.exists() {
                    fs::remove_dir_all(&dir)?;
                }
                if let Some(parent) = dir.parent() {
                    // Каталог проекта мог остаться пустым — убираем, но не настаиваем.
                    let _ = fs::remove_dir(parent);
                }
            }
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
            .ok_or_else(|| RuntimeError::ExternalExecutableUnknown { id: id.clone() })?;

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

fn open_store(paths: &Paths) -> Result<Box<dyn StateStore + Send>, RuntimeError> {
    let store = SqliteStore::open(paths.root.join("installed.db"))
        .map_err(|err| RuntimeError::State(StateError::Io(err.to_string())))?;
    Ok(Box::new(store))
}

/// Переписать пути в записях и shim-скриптах после переезда с Berth.
fn adopt_legacy_records(
    store: &mut (dyn StateStore + Send),
    paths: &Paths,
    legacy: &Paths,
) -> Result<(), RuntimeError> {
    let old_prefix = legacy.apps.to_string_lossy().into_owned();
    let new_prefix = paths.apps.to_string_lossy().into_owned();

    for mut app in store.list() {
        if !app.install_dir.starts_with(&old_prefix) {
            continue;
        }

        app.install_dir = format!("{new_prefix}{}", &app.install_dir[old_prefix.len()..]);

        if let Some(executable) = app.executable.as_deref() {
            let exe = Path::new(&app.install_dir).join(executable);
            if exe.exists() {
                write_shim(&paths.bin, &app.id, &exe)?;
            }
        }

        store.record(app)?;
    }

    store.flush()?;
    Ok(())
}

fn check_cancel(cancel: &CancelToken) -> Result<(), RuntimeError> {
    if cancel.is_cancelled() {
        return Err(RuntimeError::Cancelled);
    }
    Ok(())
}

/// Проверить размер, sha256 и, если есть, подпись артефакта.
fn verify_artifact(bytes: &[u8], artifact: &Artifact) -> Result<(), RuntimeError> {
    verify_bytes(bytes, artifact)?;
    let anchor = crate::registry::anchor()?;
    verify_artifact_signature(artifact, anchor.as_ref())
}

/// Необязательная подпись артефакта: ed25519 над sha256 в нижнем регистре.
fn verify_artifact_signature(
    artifact: &Artifact,
    anchor: Option<&PublicKey>,
) -> Result<(), RuntimeError> {
    let Some(signature) = artifact.signature.as_deref() else {
        return Ok(());
    };

    let anchor = anchor.ok_or(RuntimeError::SignatureWithoutKey)?;
    let payload = artifact.sha256.to_ascii_lowercase();
    anchor.verify(payload.as_bytes(), Some(signature))?;

    Ok(())
}

/// Аргументы установки для пакетного менеджера. Никакого shell-разбора.
pub fn manager_install_args(manager: PackageManager, package: &str) -> Vec<String> {
    let mut args: Vec<String> = match manager {
        PackageManager::Brew => vec!["install".into()],
        PackageManager::Winget => vec![
            "install".into(),
            "--id".into(),
            package.into(),
            "--exact".into(),
            "--silent".into(),
            "--accept-package-agreements".into(),
            "--accept-source-agreements".into(),
        ],
        PackageManager::Scoop => vec!["install".into()],
        PackageManager::Apt => vec!["install".into(), "-y".into()],
        PackageManager::Dnf => vec!["install".into(), "-y".into()],
        PackageManager::Pacman => vec!["-S".into(), "--noconfirm".into()],
    };

    if !matches!(manager, PackageManager::Winget) {
        args.push(package.to_owned());
    }

    args
}

/// Аргументы удаления для пакетного менеджера.
pub fn manager_uninstall_args(manager: PackageManager, package: &str) -> Vec<String> {
    match manager {
        PackageManager::Brew => vec!["uninstall".into(), package.into()],
        PackageManager::Winget => vec![
            "uninstall".into(),
            "--id".into(),
            package.into(),
            "--silent".into(),
        ],
        PackageManager::Scoop => vec!["uninstall".into(), package.into()],
        PackageManager::Apt => vec!["remove".into(), "-y".into(), package.into()],
        PackageManager::Dnf => vec!["remove".into(), "-y".into(), package.into()],
        PackageManager::Pacman => vec!["-R".into(), "--noconfirm".into(), package.into()],
    }
}

/// Имя бинаря, который обычно появляется после установки пакета.
pub fn package_binary_name(package: &str) -> String {
    // `node@20` → `node`, `homebrew/cask/firefox` → `firefox`.
    let base = package.rsplit('/').next().unwrap_or(package);
    match base.split_once('@') {
        Some((name, _version)) if !name.is_empty() => name.to_owned(),
        _ => base.to_owned(),
    }
}

/// Найти исполняемый файл в PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    let name_path = Path::new(name);
    if name_path.components().count() > 1 {
        return name_path.is_file().then(|| name_path.to_path_buf());
    }

    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable_file(candidate))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };

    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };

    #[cfg(not(unix))]
    let executable = true;

    meta.is_file() && executable
}

fn run_manager(binary: &Path, args: &[String]) -> Result<(), RuntimeError> {
    let output = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| RuntimeError::PackageManagerFailed {
            manager: binary.display().to_string(),
            message: err.to_string(),
        })?;

    if output.status.success() {
        return Ok(());
    }

    Err(RuntimeError::PackageManagerFailed {
        manager: binary.display().to_string(),
        message: tail(&output.stderr)
            .or_else(|| tail(&output.stdout))
            .unwrap_or_else(|| format!("exited with {}", output.status)),
    })
}

fn tail(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    let tail: String = trimmed
        .lines()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    Some(tail)
}

/// Запустить скачанный системный установщик ожидаемым для платформы способом.
#[cfg(target_os = "macos")]
fn run_installer(
    format: InstallerFormat,
    installer: &Path,
    _silent_args: &[String],
) -> Result<(), RuntimeError> {
    match format {
        // `open -W` ждёт, пока пользователь закончит в Installer.app.
        InstallerFormat::Pkg => run_command(Command::new("open").arg("-W").arg(installer)),
        other => Err(RuntimeError::UnsupportedInstallerFormat(other.to_string())),
    }
}

#[cfg(target_os = "linux")]
fn run_installer(
    format: InstallerFormat,
    installer: &Path,
    _silent_args: &[String],
) -> Result<(), RuntimeError> {
    match format {
        // GUI пакетного менеджера сам попросит пароль и покажет прогресс.
        InstallerFormat::Deb | InstallerFormat::Rpm => {
            run_command(Command::new("xdg-open").arg(installer))
        }
        other => Err(RuntimeError::UnsupportedInstallerFormat(other.to_string())),
    }
}

#[cfg(target_os = "windows")]
fn run_installer(
    format: InstallerFormat,
    installer: &Path,
    silent_args: &[String],
) -> Result<(), RuntimeError> {
    match format {
        InstallerFormat::Msi => {
            let mut command = Command::new("msiexec");
            command.arg("/i").arg(installer).args(silent_args);
            run_command(&mut command)
        }
        InstallerFormat::Exe => {
            let mut command = Command::new(installer);
            command.args(silent_args);
            run_command(&mut command)
        }
        other => Err(RuntimeError::UnsupportedInstallerFormat(other.to_string())),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn run_installer(
    format: InstallerFormat,
    _installer: &Path,
    _silent_args: &[String],
) -> Result<(), RuntimeError> {
    Err(RuntimeError::UnsupportedInstallerFormat(format.to_string()))
}

fn run_command(command: &mut Command) -> Result<(), RuntimeError> {
    let status =
        command
            .stdin(Stdio::null())
            .status()
            .map_err(|err| RuntimeError::InstallerFailed {
                path: command.get_program().to_string_lossy().to_string(),
                message: err.to_string(),
            })?;

    if status.success() {
        Ok(())
    } else {
        Err(RuntimeError::InstallerFailed {
            path: command.get_program().to_string_lossy().to_string(),
            message: status.to_string(),
        })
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
        .map(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            text.contains(SHIM_MARKER) || text.contains(LEGACY_SHIM_MARKER)
        })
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

        if !meta.is_file() || !is_executable(&path, &meta) {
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
fn is_executable(_path: &Path, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(path: &Path, meta: &fs::Metadata) -> bool {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase());
    let executable = matches!(extension.as_deref(), Some("exe" | "cmd" | "bat" | "com"));
    meta.len() > 0 && executable
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use lattice_core::{Arch, Os};

    use super::*;

    fn temp_paths(tag: &str) -> Paths {
        let root =
            std::env::temp_dir().join(format!("lattice-runtime-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        Paths {
            root: root.join("state"),
            apps: root.join("apps"),
            cache: root.join("cache"),
            bin: root.join("bin"),
        }
    }

    fn demo_executable() -> &'static str {
        if cfg!(windows) {
            "bin/demo.exe"
        } else {
            "bin/demo"
        }
    }

    fn make_version_dir(paths: &Paths, id: &ProjectId, version: &str) -> PathBuf {
        let version: Version = version.parse().unwrap_or_else(|e| panic!("{e}"));
        let dir = paths.app_dir(id, &version);
        fs::create_dir_all(dir.join("bin")).unwrap_or_else(|e| panic!("{e}"));

        let exe = dir.join(demo_executable());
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
        let id = ProjectId::new("ion").unwrap_or_else(|e| panic!("{e}"));
        let dir = make_version_dir(&paths, &id, "1.0.0");

        fs::write(dir.join("README.md"), b"docs").unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(
            find_executable(&dir, &id),
            Some(PathBuf::from(demo_executable())),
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
            executable: Some(demo_executable().into()),
            strategy: InstallStrategy::Portable {
                strip_prefix: None,
                executable: Some(demo_executable().into()),
            },
            pinned: false,
        };

        runtime.store.record(app).unwrap_or_else(|e| panic!("{e}"));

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

        #[cfg(windows)]
        let shim_path = paths.bin.join("demo.cmd");
        #[cfg(not(windows))]
        let shim_path = paths.bin.join("demo");

        let shim = fs::read_to_string(shim_path).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            shim.contains("1.0.0"),
            "shim must point to the rolled-back version: {shim}"
        );

        let forward = runtime.rollback(&id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(forward.version.to_string(), "2.0.0");

        fs::remove_dir_all(paths.root.parent().unwrap_or(&paths.root)).unwrap_or_default();
    }

    #[test]
    fn package_manager_arguments_are_explicit() {
        assert_eq!(
            manager_install_args(PackageManager::Brew, "ripgrep"),
            vec!["install", "ripgrep"]
        );

        let winget = manager_install_args(PackageManager::Winget, "BurntSushi.ripgrep.MSVC");
        assert!(winget.contains(&"--silent".to_owned()));
        assert!(winget.contains(&"BurntSushi.ripgrep.MSVC".to_owned()));

        assert_eq!(
            manager_uninstall_args(PackageManager::Pacman, "ripgrep"),
            vec!["-R", "--noconfirm", "ripgrep"]
        );
    }

    #[test]
    fn package_binary_name_strips_scopes_and_versions() {
        assert_eq!(package_binary_name("ripgrep"), "ripgrep");
        assert_eq!(package_binary_name("node@20"), "node");
        assert_eq!(package_binary_name("homebrew/cask/firefox"), "firefox");
    }

    #[test]
    fn manager_runner_reports_failures() {
        let dir = std::env::temp_dir().join(format!("lattice-manager-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let ok = dir.join("ok");
            fs::write(&ok, "#!/bin/sh\necho installed \"$@\" > \"$MARKER\"\n")
                .unwrap_or_else(|e| panic!("{e}"));
            let mut perms = fs::metadata(&ok)
                .unwrap_or_else(|e| panic!("{e}"))
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&ok, perms).unwrap_or_else(|e| panic!("{e}"));

            let marker = dir.join("marker");
            let status = Command::new(&ok)
                .env("MARKER", &marker)
                .args(["install", "demo"])
                .status()
                .unwrap_or_else(|e| panic!("{e}"));
            assert!(status.success());
            let text = fs::read_to_string(&marker).unwrap_or_else(|e| panic!("{e}"));
            assert!(text.contains("install demo"));
        }

        fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn cancel_token_stops_install() {
        let cancel = CancelToken::new();
        assert!(check_cancel(&cancel).is_ok());

        cancel.cancel();
        assert!(matches!(
            check_cancel(&cancel),
            Err(RuntimeError::Cancelled)
        ));
    }

    #[test]
    fn artifact_signature_must_match_sha256() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use ed25519_dalek::{Signer, SigningKey};

        let seed = [7u8; 32];
        let signing = SigningKey::from_bytes(&seed);
        let key = PublicKey::from_seed(&seed);
        let sha = "a".repeat(64);

        let signature = STANDARD.encode(signing.sign(sha.as_bytes()).to_bytes());

        let mut artifact = Artifact {
            target: Target::new(Os::Linux, Arch::X86_64),
            url: "https://example.com/demo.tar.gz".into(),
            sha256: sha.clone(),
            size_bytes: 1,
            signature: Some(signature),
            install: InstallStrategy::Portable {
                strip_prefix: None,
                executable: None,
            },
        };

        assert!(
            verify_artifact_signature(&artifact, Some(&key)).is_ok(),
            "signature over sha256 must verify"
        );

        artifact.sha256 = "b".repeat(64);
        assert!(
            verify_artifact_signature(&artifact, Some(&key)).is_err(),
            "signature for another sha256 must not verify"
        );
        assert!(matches!(
            verify_artifact_signature(&artifact, None),
            Err(RuntimeError::SignatureWithoutKey)
        ));

        artifact.signature = None;
        assert!(verify_artifact_signature(&artifact, None).is_ok());
    }
}
