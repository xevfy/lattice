//! Тонкая обвязка Tauri: команды, которые вызывают крейты Berth.
//!
//! Здесь намеренно нет бизнес-логики. Всё, что можно вынести в `berth-*`, вынесено туда.

use std::collections::BTreeMap;
use std::sync::Mutex;

use berth_core::{Channel, ProjectId, RegistryIndex, Target};
use berth_runtime::{Registry, Runtime};
use berth_store::{InstalledApp, StateStore};
use serde::Serialize;
use tauri::{Emitter as _, Manager as _};

/// Демо-каталог: показывается, когда `BERTH_REGISTRY` не задан.
const DEMO_INDEX: &str = include_str!("../fixtures/index.json");

#[derive(Debug)]
struct AppState {
    runtime: Result<Mutex<Runtime>, String>,
    registry: Option<String>,
}

impl AppState {
    fn new() -> Self {
        Self {
            runtime: Runtime::open()
                .map(Mutex::new)
                .map_err(|err| err.to_string()),
            registry: registry_spec(),
        }
    }
}

/// `BERTH_REGISTRY` — путь к папке реестра или HTTPS-базовый URL.
///
/// Если переменная не задана, ищем рабочую копию реестра рядом с домашним каталогом —
/// удобно для локальной разработки. Иначе UI показывает демо-каталог.
fn registry_spec() -> Option<String> {
    if let Ok(value) = std::env::var("BERTH_REGISTRY") {
        let value = value.trim().to_owned();
        if !value.is_empty() {
            return Some(value);
        }
    }

    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let home = std::path::PathBuf::from(home);

    ["Projects/berth-registry", "berth-registry"]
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
}

impl From<InstalledApp> for InstalledInfo {
    fn from(app: InstalledApp) -> Self {
        Self {
            version: app.version.to_string(),
            installed_at: app.installed_at_ms,
            update_available: false,
            previous: app.previous.map(|version| version.to_string()),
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

fn demo_catalog(warning: Option<String>) -> Catalog {
    let index = RegistryIndex::from_json(DEMO_INDEX).unwrap_or_else(|_| RegistryIndex {
        schema_version: 1,
        generated_at_ms: 0,
        projects: Vec::new(),
    });

    Catalog {
        index,
        source: "demo",
        location: "встроенная фикстура".to_owned(),
        verified: false,
        warning,
    }
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> AppInfo {
    AppInfo {
        name: "Berth",
        platform: Target::current().to_string(),
        apps_dir: state
            .runtime
            .as_ref()
            .ok()
            .and_then(|runtime| runtime.lock().ok())
            .map(|runtime| runtime.paths.apps.display().to_string()),
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// Каталог: локальная папка реестра, HTTPS или демо-фикстура.
#[tauri::command]
fn catalog(state: tauri::State<'_, AppState>) -> Catalog {
    let Some(spec) = &state.registry else {
        return demo_catalog(Some(
            "BERTH_REGISTRY не задан — показан демо-каталог".to_owned(),
        ));
    };

    let mut registry = match Registry::open(spec) {
        Ok(registry) => registry,
        Err(err) => return demo_catalog(Some(err.to_string())),
    };

    let index = match registry.index() {
        Ok(index) => index,
        Err(err) => return demo_catalog(Some(err.to_string())),
    };

    let warning = if registry.requires_signature() {
        None
    } else {
        Some("BERTH_PUBKEY не задан: подпись реестра не проверяется".to_owned())
    };

    Catalog {
        index: index.sorted(),
        source: "registry",
        location: registry.describe(),
        verified: registry.is_verified(),
        warning,
    }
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
async fn install_project(app: tauri::AppHandle, id: String) -> Result<String, String> {
    let spec = app
        .state::<AppState>()
        .registry
        .clone()
        .ok_or_else(|| {
            "Реестр не настроен: задайте BERTH_REGISTRY — путь к папке реестра или HTTPS URL"
                .to_owned()
        })?;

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

        let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
        let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
        runtime.reload().map_err(|err| err.to_string())?;

        let emitter = app.clone();
        let project_id = id.clone();

        let outcome = runtime
            .install_with_progress(
                &manifest,
                Target::current(),
                Channel::Stable,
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
                        eprintln!("berth: failed to emit install progress: {err}");
                    }
                },
            )
            .map_err(|err| err.to_string())?;

        Ok(outcome.version.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

/// Открыть установленный проект: `.app` — как приложение, консольный бинарник — в терминале.
#[tauri::command]
fn launch_project(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let id: ProjectId = id.parse().map_err(|err: berth_core::Error| err.to_string())?;

    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    runtime.launch(&id).map_err(|err| err.to_string())
}

/// Вернуть проект на предыдущую версию.
#[tauri::command]
fn rollback_project(state: tauri::State<'_, AppState>, id: String) -> Result<String, String> {
    let id: ProjectId = id.parse().map_err(|err: berth_core::Error| err.to_string())?;

    let runtime = state.runtime.as_ref().map_err(|err| err.clone())?;
    let mut runtime = runtime.lock().map_err(|_| "state lock is poisoned")?;
    runtime.reload().map_err(|err| err.to_string())?;

    let outcome = runtime.rollback(&id).map_err(|err| err.to_string())?;
    Ok(outcome.version.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            app_info,
            catalog,
            installed_projects,
            install_project,
            launch_project,
            rollback_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Berth");
}
