import type {
  AppInfo,
  ChannelName,
  IndexProject,
  InstallProgress,
  InstalledInfo,
  RegistryIndex,
} from "../types";

export interface LoadResult {
  projects: IndexProject[];
  installed: Record<string, InstalledInfo>;
  source: "registry" | "unconfigured";
  generatedAtMs: number;
  /** Где лежит каталог: путь к папке или URL. */
  location: string;
  /** Проверена ли подпись индекса. */
  verified: boolean;
  /** Почему каталог пуст или почему подпись не проверялась. */
  warning: string | null;
}

export interface InstallResult {
  projectId: string;
  version: string;
}

/** Ответ команды `catalog` в Tauri. */
interface CatalogReply {
  index: RegistryIndex;
  source: "registry" | "unconfigured";
  location: string;
  verified: boolean;
  warning?: string | null;
}

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Загрузить каталог: из Tauri-команды; вне приложения данных нет. */
export async function loadCatalog(): Promise<LoadResult> {
  if (!inTauri()) {
    return {
      projects: [],
      installed: {},
      source: "unconfigured",
      generatedAtMs: 0,
      location: "браузер без Tauri",
      verified: false,
      warning: "UI открыт без Tauri: каталог недоступен",
    };
  }

  const { invoke } = await import("@tauri-apps/api/core");
  const [catalog, installed] = await Promise.all([
    invoke<CatalogReply>("catalog"),
    invoke<Record<string, InstalledInfo>>("installed_projects"),
  ]);

  return {
    projects: catalog.index.projects,
    installed,
    source: catalog.source,
    generatedAtMs: catalog.index.generatedAtMs,
    location: catalog.location,
    verified: catalog.verified,
    warning: catalog.warning ?? null,
  };
}

/** Поставить проект: скачивание, sha256, распаковка и запись состояния — на стороне Rust. */
export async function installProject(
  project: IndexProject,
  channel: ChannelName = "stable",
): Promise<InstallResult> {
  if (!inTauri()) {
    throw new Error("Установка доступна только в приложении Lattice");
  }

  const { invoke } = await import("@tauri-apps/api/core");
  const version = await invoke<string>("install_project", { id: project.id, channel });
  return { projectId: project.id, version };
}

/** Попросить идущую установку остановиться; `false` — она уже закончилась. */
export async function cancelInstall(id: string): Promise<boolean> {
  if (!inTauri()) return false;

  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("cancel_install", { id });
}

/**
 * Сменить источник реестра.
 *
 * `null` сбрасывает настройку и возвращает источник из `LATTICE_REGISTRY`.
 * Нерабочий источник отклоняется на стороне Rust: каталог не должен остаться пустым
 * после перезапуска из-за опечатки в адресе.
 */
export async function saveRegistry(spec: string | null): Promise<void> {
  if (!inTauri()) {
    throw new Error("Источник реестра задаётся только в приложении Lattice");
  }

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("save_registry", { spec: spec && spec.trim() ? spec.trim() : null });
}

/** Удалить установленный проект: файлы, запись в состоянии и shim. */
export async function uninstallProject(id: string): Promise<void> {
  if (!inTauri()) return;

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("uninstall_project", { id });
}

/** Открыть каталог приложений в системном файловом менеджере. */
export async function revealAppsDir(): Promise<void> {
  if (!inTauri()) return;

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("reveal_apps_dir");
}

/** Сведения о сборке, путях и ключе — для диалога настроек. */
export async function loadAppInfo(): Promise<AppInfo | null> {
  if (!inTauri()) return null;

  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<AppInfo>("app_info");
}

/** Запустить установленный проект. */
export async function launchProject(id: string): Promise<void> {
  if (!inTauri()) return;

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("launch_project", { id });
}

/** Подписаться на прогресс установки; возвращает функцию отписки. */
export async function onInstallProgress(
  handler: (progress: InstallProgress) => void,
): Promise<() => void> {
  if (!inTauri()) return () => {};

  const { listen } = await import("@tauri-apps/api/event");
  return listen<InstallProgress>("install://progress", (event) => handler(event.payload));
}

/** Вернуть установленный проект на предыдущую версию; возвращает новую версию. */
export async function rollbackProject(id: string): Promise<string> {
  if (!inTauri()) return "";

  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string>("rollback_project", { id });
}
