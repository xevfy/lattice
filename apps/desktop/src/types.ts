export type Os = "macos" | "linux" | "windows";
export type Arch = "x86_64" | "aarch64";

export interface Target {
  os: Os;
  arch: Arch;
}

/** Запись каталога — то, что приходит из index.json (см. lattice-registry). */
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

/** Локальное состояние установки — приходит из lattice-store (SQLite). */
export interface InstalledInfo {
  version: string;
  installedAt: number;
  updateAvailable: boolean;
  /** Предыдущая версия, если доступен откат. */
  previous?: string;
  /** Ставил ли систему пакетный менеджер или системный установщик. */
  external?: boolean;
}

/** Канал релизов: с него берётся последняя версия. */
export type ChannelName = "stable" | "beta" | "nightly";

/** Сведения о сборке и путях — для диалога настроек. */
export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  appsDir: string | null;
  stateDir: string | null;
  pubkey: boolean;
}

export type Filter = "all" | "installed" | "updates";

/** Этап установки, который приходит из Rust событиями `install://progress`. */
export type InstallStage =
  | "downloading"
  | "verifying"
  | "unpacking"
  | "activating"
  | "installing"
  | "recording";

export interface InstallProgress {
  projectId: string;
  stage: InstallStage;
  received: number;
  total: number | null;
}

export type Toast = { message: string; severity: "success" | "error" | "info" };
