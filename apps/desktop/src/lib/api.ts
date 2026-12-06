import type { IndexProject, InstalledInfo, RegistryIndex } from "../types";

/** Демо-каталог: показывается, когда приложение запущено в браузере без Tauri. */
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
      id: "junkscan",
      name: "JunkScan",
      summary: "Поиск дубликатов и мусора на диске с безопасным предпросмотром удаления.",
      latest: "0.9.2",
      manifestPath: "projects/junkscan.project.json",
      tags: ["utility", "storage"],
      targets: [
        { os: "macos", arch: "aarch64" },
        { os: "linux", arch: "x86_64" },
        { os: "windows", arch: "x86_64" },
      ],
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
      id: "onyx",
      name: "Onyx",
      summary: "Тёмная тема и типографика для markdown-заметок. Один бинарь, без зависимостей.",
      latest: "1.0.3",
      manifestPath: "projects/onyx.project.json",
      tags: ["notes", "markdown"],
      targets: [{ os: "linux", arch: "x86_64" }],
    },
    {
      id: "resonance",
      name: "Resonance",
      summary: "Анализатор аудио: спектр, громкость по LUFS и экспорт отчёта.",
      latest: "3.2.1",
      manifestPath: "projects/resonance.project.json",
      tags: ["audio", "tools"],
      targets: [
        { os: "macos", arch: "aarch64" },
        { os: "macos", arch: "x86_64" },
        { os: "linux", arch: "x86_64" },
      ],
    },
    {
      id: "min",
      name: "Min",
      summary: "Менеджер коротких ссылок и сниппетов с локальным шифрованием.",
      latest: "0.4.0",
      manifestPath: "projects/min.project.json",
      tags: ["privacy", "utility"],
      targets: [{ os: "macos", arch: "aarch64" }],
    },
  ],
};

const demoInstalled: Record<string, InstalledInfo> = {
  lyrix: { version: "1.3.9", installedAt: Date.UTC(2025, 10, 12), updateAvailable: true },
  gitty: { version: "2.1.0", installedAt: Date.UTC(2025, 11, 20), updateAvailable: false },
};

export interface LoadResult {
  projects: IndexProject[];
  installed: Record<string, InstalledInfo>;
  source: "registry" | "demo";
  generatedAtMs: number;
}

export interface InstallResult {
  projectId: string;
  version: string;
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
    };
  }

  const { invoke } = await import("@tauri-apps/api/core");
  const index = await invoke<RegistryIndex>("registry_index");
  const installed = await invoke<Record<string, InstalledInfo>>("installed_projects");

  return {
    projects: index.projects,
    installed,
    source: "registry",
    generatedAtMs: index.generatedAtMs,
  };
}

/**
 * Поставить проект.
 *
 * Боевой путь: `install_project` строит план в `berth-install`, качает и проверяет sha256,
 * затем присылает прогресс событиями `install://progress`. Здесь — заглушка для демо.
 */
export async function installProject(project: IndexProject): Promise<InstallResult> {
  if (!inTauri()) {
    await sleep(1100);
    return { projectId: project.id, version: project.latest };
  }

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("install_project", { id: project.id });
  return { projectId: project.id, version: project.latest };
}
