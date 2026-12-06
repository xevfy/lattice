//! Тонкая обвязка Tauri: команды, которые вызывают крейты Berth.
//!
//! Здесь намеренно нет бизнес-логики. Всё, что можно вынести в `berth-*`, вынесено туда.

use std::collections::BTreeMap;
use std::sync::Mutex;

use berth_core::RegistryIndex;
use berth_store::{InstalledApp, MemoryStore, Paths, StateStore};
use serde::Serialize;

/// Демо-индекс, пока клиент реестра не подключён к сети (этап M1).
/// Полноценная загрузка появится в `berth-registry` вместе с `reqwest`-транспортом.
const DEMO_INDEX: &str = include_str!("../fixtures/index.json");

#[derive(Debug)]
struct AppState {
    paths: Result<Paths, String>,
    store: Mutex<MemoryStore>,
}

impl AppState {
    fn new() -> Self {
        Self {
            paths: Paths::current().map_err(|err| err.to_string()),
            store: Mutex::new(MemoryStore::new()),
        }
    }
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

/// Запись об установке в форме, которую ждёт UI.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstalledInfo {
    version: String,
    installed_at: i64,
    update_available: bool,
}

impl From<InstalledApp> for InstalledInfo {
    fn from(app: InstalledApp) -> Self {
        Self {
            version: app.version.to_string(),
            installed_at: app.installed_at_ms,
            update_available: false,
        }
    }
}

#[tauri::command]
fn app_info(state: tauri::State<'_, AppState>) -> AppInfo {
    AppInfo {
        name: "Berth",
        platform: berth_core::Target::current().to_string(),
        apps_dir: state
            .paths
            .as_ref()
            .ok()
            .map(|paths| paths.apps.display().to_string()),
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// Каталог проектов. Пока читается из демо-фикстуры, подпись появится на этапе M1.
#[tauri::command]
fn registry_index() -> Result<RegistryIndex, String> {
    RegistryIndex::from_json(DEMO_INDEX).map_err(|err| err.to_string())
}

/// Установленные проекты: `id -> версия`.
#[tauri::command]
fn installed_projects(state: tauri::State<'_, AppState>) -> Result<BTreeMap<String, InstalledInfo>, String> {
    let store = state.store.lock().map_err(|_| "state lock is poisoned")?;
    Ok(store
        .list()
        .into_iter()
        .map(|app| (app.id.to_string(), InstalledInfo::from(app)))
        .collect())
}

/// Установка проекта.
///
/// Осознанно не реализована: скачивание, проверка sha256 и стратегии установки — этап M2,
/// и заглушка с «успехом» здесь была бы ложью для пользователя.
#[tauri::command]
fn install_project(id: String) -> Result<(), String> {
    Err(format!(
        "установка «{id}» ещё не подключена: скачивание и распаковка появятся на этапе M2"
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            app_info,
            registry_index,
            installed_projects,
            install_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Berth");
}
