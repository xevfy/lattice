import type {
  AppInfo,
  ChannelName,
  IndexProject,
  InstallProgress,
  InstalledInfo,
  RegistryIndex,
} from "../types";

/** Демо-каталог: показывается, только когда UI открыт в браузере без Tauri. */
const demoIndex: RegistryIndex = {
  schemaVersion: 1,
  generatedAtMs: Date.UTC(2026, 0, 1),
  projects: [
    {
      id: "lyrix",
      name: "Lyrix",
      summary: "Текст песен в строке меню macOS. Минималистично, без лишних окон.",
      latest: "1.4.0",
      manifestPath: "projects/lyrix.project.json",
      tags: ["macos", "music", "menubar"],
      targets: [{ os: "macos", arch: "aarch64" }],
    },
    {
      id: "gitty",
      name: "Gitty",
      summary: "Лёгкий клиент для git: статус, коммиты и ветки в одной панели.",
      latest: "2.1.0",
      manifestPath: "projects/gitty.project.json",
      tags: ["dev", "git"],
      targets: [
        { os: "macos", arch: "aarch64" },
        { os: "windows", arch: "x86_64" },
      ],
    },
    {
      id: "ripgrep",
      name: "ripgrep",
      summary: "Поиск по каталогам с учётом .gitignore — быстрее и удобнее grep.",
      latest: "16.0.0",
      manifestPath: "projects/ripgrep.project.json",
      tags: ["cli", "search"],
      targets: [
        { os: "macos", arch: "aarch64" },
        { os: "linux", arch: "x86_64" },
        { os: "windows", arch: "x86_64" },
      ],
    },
  ],
};

const demoInstalled: Record<string, InstalledInfo> = {
  lyrix: { version: "1.3.9", installedAt: Date.UTC(2025, 10, 12), updateAvailable: true },
};

export interface LoadResult {
  projects: IndexProject[];
  installed: Record<string, InstalledInfo>;
  source: "registry" | "demo";
  generatedAtMs: number;
  /** Где лежит каталог: путь к папке, URL или фикстура. */
  location: string;
  /** Проверена ли подпись индекса. */
  verified: boolean;
  /** Почему показан демо-каталог или почему подпись не проверялась. */
  warning: string | null;
}

export interface InstallResult {
  projectId: string;
  version: string;
}

/** Ответ команды `catalog` в Tauri. */
interface CatalogReply {
  index: RegistryIndex;
  source: "registry" | "demo";
  location: string;
  verified: boolean;
  warning?: string | null;
}

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Загрузить каталог: из Tauri-команды, а вне приложения — демо-данные. */
export async function loadCatalog(): Promise<LoadResult> {
  if (!inTauri()) {
    await sleep(320);
    return {
      projects: demoIndex.projects,
      installed: demoInstalled,
      source: "demo",
      generatedAtMs: demoIndex.generatedAtMs,
      location: "браузерное демо",
      verified: false,
      warning: "UI открыт без Tauri: показан демо-каталог",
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
    await sleep(900);
    return { projectId: project.id, version: project.latest };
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
