export type Os = "macos" | "linux" | "windows";
export type Arch = "x86_64" | "aarch64";

export interface Target {
  os: Os;
  arch: Arch;
}

/** Запись каталога — то, что приходит из index.json (см. berth-registry). */
export interface IndexProject {
  id: string;
  name: string;
  summary?: string;
  latest: string;
  manifestPath: string;
  tags?: string[];
  targets?: Target[];
}

export interface RegistryIndex {
  schemaVersion: number;
  generatedAtMs: number;
  projects: IndexProject[];
}

/** Локальное состояние установки — позже придёт из berth-store. */
export interface InstalledInfo {
  version: string;
  installedAt: number;
  updateAvailable: boolean;
  /** Предыдущая версия, если доступен откат. */
  previous?: string;
}

export type Filter = "all" | "installed" | "updates";

/** Этап установки, который приходит из Rust событиями `install://progress`. */
export type InstallStage =
  | "downloading"
  | "verifying"
  | "unpacking"
  | "activating"
  | "recording";

export interface InstallProgress {
  projectId: string;
  stage: InstallStage;
  received: number;
  total: number | null;
}

export type Toast = { message: string; severity: "success" | "error" | "info" };
