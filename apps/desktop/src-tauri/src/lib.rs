//! Тонкая обвязка Tauri: команды, которые вызывают крейты Lattice.
//!
//! Здесь намеренно нет бизнес-логики. Всё, что можно вынести в `lattice-*`, вынесено туда.

use std::collections::BTreeMap;
use std::sync::Mutex;

use lattice_core::{Channel, ProjectId, RegistryIndex, Target};
use lattice_runtime::{CancelToken, Registry, Runtime};
use lattice_store::{InstalledApp, Settings};
use serde::Serialize;
use tauri::{Emitter as _, Manager as _};

#[derive(Debug)]
struct AppState {
    runtime: Result<Mutex<Runtime>, String>,
    /// Каталог состояния: рядом с базой лежит `settings.json`.
    root: Option<std::path::PathBuf>,
    settings: Mutex<Settings>,
    /// Идущие установки: по идентификатору проекта, чтобы UI мог отменить загрузку.
    cancellations: Mutex<BTreeMap<String, CancelToken>>,
}

impl AppState {
    fn new() -> Self {
        let (runtime, root) = match Runtime::open() {
            Ok(runtime) => {
                let root = runtime.paths.root.clone();
                (Ok(Mutex::new(runtime)), Some(root))
            }
            Err(err) => (Err(err.to_string()), None),
        };

        let settings = root.as_deref().map(Settings::load).unwrap_or_default();

        Self {
            runtime,
            root,
            settings: Mutex::new(settings),
            cancellations: Mutex::new(BTreeMap::new()),
        }
    }

    /// Откуда читать реестр: настройки → `LATTICE_REGISTRY` → рабочая копия рядом с домом.
    fn registry_spec(&self) -> Option<String> {
        if let Ok(settings) = self.settings.lock() {
            if let Some(spec) = settings.registry() {
                return Some(spec.to_owned());
            }
        }

        registry_from_env()
    }
}

/// `LATTICE_REGISTRY` — путь к папке реестра или HTTPS-базовый URL.
///
/// Если переменная не задана, ищем рабочую копию реестра рядом с домашним каталогом —
/// удобно для локальной разработки.
fn registry_from_env() -> Option<String> {
    if let Ok(value) = std::env::var("LATTICE_REGISTRY") {
        let value = value.trim().to_owned();
        if !value.is_empty() {
            return Some(value);
        }
    }

    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let home = std::path::PathBuf::from(home);

    ["Projects/lattice-registry", "lattice-registry"]
        .iter()
        .map(|candidate| home.join(candidate))
        .find(|path| path.join("index.json").is_file())
        .map(|path| path.display().to_string())
}

/// Информация о сборке приложения для экрана «О программе».
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    platform: String,
    apps_dir: Option<String>,
    state_dir: Option<String>,
    /// Настроен ли публичный ключ: если нет, подписи не проверяются.
    pubkey: bool,
}

/// Событие прогресса установки для UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallProgressEvent {
    project_id: String,
    stage: &'static str,
    received: u64,
    total: Option<u64>,
}

/// Запись об установке в форме, которую ждёт UI.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstalledInfo {
    version: String,
    installed_at: i64,
    update_available: bool,
    previous: Option<String>,
    /// Ставил ли проект внешний менеджер: тогда Lattice не управляет файлами и откатом.
    external: bool,
}

impl From<InstalledApp> for InstalledInfo {
    fn from(app: InstalledApp) -> Self {
        let external = matches!(
            app.strategy,
            lattice_core::InstallStrategy::PackageManager { .. }
                | lattice_core::InstallStrategy::NativeInstaller { .. }
        );

        Self {
            version: app.version.to_string(),
            installed_at: app.installed_at_ms,
            update_available: false,
            previous: app.previous.map(|version| version.to_string()),
            external,
        }
    }
}

/// Каталог и сведения о том, откуда он взят.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    index: RegistryIndex,
    source: &'static str,
    location: String,
    verified: bool,
    warning: Option<String>,
}

fn empty_catalog(source: &'static str, location: String, warning: Option<String>) -> Catalog {
    Catalog {
        index: RegistryIndex {
            schema_version: 1,
            generated_at_ms: 0,
            projects: Vec::new(),
        },
        source,
        location,
        verified: false,
        warning,
    }
}

/// Источник не задан: UI предложит открыть настройки и указать реестр.
fn unconfigured_catalog(warning: Option<String>) -> Catalog {
    empty_catalog("unconfigured", "реестр не настроен".to_owned(), warning)
}

/// Источник задан, но не загрузился: это ошибка реестра, а не отсутствие настройки.
fn configured_catalog(spec: &str, error: String) -> Catalog {
    empty_catalog("registry", spec.to_owned(), Some(error))
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> AppInfo {
    let (apps_dir, state_dir) = match state
        .runtime
        .as_ref()
        .ok()
        .and_then(|runtime| runtime.lock().ok())
    {
        Some(runtime) => (
            Some(runtime.paths.apps.display().to_string()),
            Some(runtime.paths.root.display().to_string()),
        ),
        None => (None, None),
    };

    AppInfo {
        name: "Lattice",
        platform: Target::current().to_string(),
        apps_dir,
        state_dir,
        pubkey: std::env::var("LATTICE_PUBKEY")
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
            || option_env!("LATTICE_PUBKEY").is_some_and(|value| !value.trim().is_empty()),
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// Каталог: локальная папка реестра, HTTPS или пустое состояние.
#[tauri::command]
fn catalog(state: tauri::State<'_, AppState>) -> Catalog {
    load_catalog(&state)
}

/// Прочитать каталог по текущему источнику: ошибки не роняют приложение, а попадают в warning.
fn load_catalog(state: &AppState) -> Catalog {
    let Some(spec) = state.registry_spec() else {
        return unconfigured_catalog(Some(
            "Источник не задан: укажите папку реестра или HTTPS URL в настройках".to_owned(),
        ));
    };

    let mut registry = match Registry::open(&spec) {
        Ok(registry) => registry,
        Err(err) => return configured_catalog(&spec, err.to_string()),
    };

    let index = match registry.index() {
        Ok(index) => index,
        Err(err) => return configured_catalog(&spec, err.to_string()),
    };

    let warning = if registry.requires_signature() {
        None
    } else {
        Some("LATTICE_PUBKEY не задан: подпись реестра не проверяется".to_owned())
    };

    Catalog {
        index: index.sorted(),
        source: "registry",
        location: registry.describe(),
        verified: registry.is_verified(),
        warning,
    }
}

/// Сменить источник реестра и сразу вернуть новый каталог.
///
/// Пустая строка или `null` сбрасывают настройку: источник снова берётся из окружения.
/// Нерабочий источник не сохраняется — иначе UI остался бы без каталога после перезапуска.
#[tauri::command]
fn save_registry(
    state: tauri::State<'_, AppState>,
    spec: Option<String>,
) -> Result<Catalog, String> {
    let spec = spec
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());

    if let Some(spec) = &spec {
        let mut registry = Registry::open(spec).map_err(|err| err.to_string())?;
        registry.index().map_err(|err| err.to_string())?;
    }

    let root = state
        .root
        .clone()
        .ok_or_else(|| "каталог состояния недоступен".to_owned())?;

    {
        let mut settings = state
            .settings
            .lock()
            .map_err(|_| "state lock is poisoned")?;
        settings.registry = spec;
        settings.save(&root).map_err(|err| err.to_string())?;
    }

    Ok(load_catalog(&state))
}

/// Установленные проекты: `id -> версия`.
#[tauri::command]
fn installed_projects(
    state: tauri::State<'_, AppState>,
) -> Result<BTreeMap<String, InstalledInfo>, String> {
    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    Ok(runtime
        .store
        .list()
        .into_iter()
        .map(|app| (app.id.to_string(), InstalledInfo::from(app)))
        .collect())
}

/// Скачать, проверить sha256, распаковать и записать установку.
#[tauri::command]
async fn install_project(
    app: tauri::AppHandle,
    id: String,
    channel: Option<String>,
) -> Result<String, String> {
    let spec = app.state::<AppState>().registry_spec().ok_or_else(|| {
        "Реестр не настроен: задайте LATTICE_REGISTRY — путь к папке реестра или HTTPS URL"
            .to_owned()
    })?;

    let channel = match channel.as_deref().unwrap_or("stable") {
        "stable" => Channel::Stable,
        "beta" => Channel::Beta,
        "nightly" => Channel::Nightly,
        other => return Err(format!("Неизвестный канал: {other}")),
    };

    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let mut registry = Registry::open(&spec).map_err(|err| err.to_string())?;
        let index = registry.index().map_err(|err| err.to_string())?;
        let project = index
            .find(&id)
            .ok_or_else(|| format!("Проект {id} не найден в реестре"))?
            .clone();

        let manifest = registry
            .manifest(&project.manifest_path)
            .map_err(|err| err.to_string())?;

        let cancel = CancelToken::new();
        {
            let mut running = state
                .cancellations
                .lock()
                .map_err(|_| "state lock is poisoned")?;
            if running.contains_key(&id) {
                return Err(format!("Проект {id} уже устанавливается"));
            }
            running.insert(id.clone(), cancel.clone());
        }

        let result = (|| -> Result<String, String> {
            let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
            let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
            runtime.reload().map_err(|err| err.to_string())?;

            let emitter = app.clone();
            let project_id = id.clone();

            let outcome = runtime
                .install_with_control(
                    &manifest,
                    Target::current(),
                    channel,
                    &mut |progress| {
                        if let Err(err) = emitter.emit(
                            "install://progress",
                            InstallProgressEvent {
                                project_id: project_id.clone(),
                                stage: progress.stage.as_str(),
                                received: progress.received,
                                total: progress.total,
                            },
                        ) {
                            eprintln!("lattice: failed to emit install progress: {err}");
                        }
                    },
                    &cancel,
                )
                .map_err(|err| err.to_string())?;

            Ok(outcome.version.to_string())
        })();

        if let Ok(mut running) = state.cancellations.lock() {
            running.remove(&id);
        }

        result
    })
    .await
    .map_err(|err| err.to_string())?
}

/// Попросить идущую установку остановиться.
#[tauri::command]
fn cancel_install(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    let running = state
        .cancellations
        .lock()
        .map_err(|_| "state lock is poisoned")?;

    match running.get(&id) {
        Some(token) => {
            token.cancel();
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Показать каталог приложений в системном файловом менеджере.
#[tauri::command]
fn reveal_apps_dir(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    let dir = runtime.paths.apps.clone();

    let command = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };

    std::process::Command::new(command)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// Открыть установленный проект: `.app` — как приложение, консольный бинарник — в терминале.
#[tauri::command]
fn launch_project(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let id: ProjectId = id
        .parse()
        .map_err(|err: lattice_core::Error| err.to_string())?;

    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    runtime.launch(&id).map_err(|err| err.to_string())
}

/// Вернуть проект на предыдущую версию.
#[tauri::command]
fn rollback_project(state: tauri::State<'_, AppState>, id: String) -> Result<String, String> {
    let id: ProjectId = id
        .parse()
        .map_err(|err: lattice_core::Error| err.to_string())?;

    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    let outcome = runtime.rollback(&id).map_err(|err| err.to_string())?;
    Ok(outcome.version.to_string())
}

/// Убрать установленный проект с диска и из состояния.
#[tauri::command]
fn uninstall_project(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let id: ProjectId = id
        .parse()
        .map_err(|err: lattice_core::Error| err.to_string())?;

    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    runtime.uninstall(&id).map_err(|err| err.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            app_info,
            catalog,
            save_registry,
            installed_projects,
            install_project,
            cancel_install,
            reveal_apps_dir,
            launch_project,
            rollback_project,
            uninstall_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Lattice");
}
