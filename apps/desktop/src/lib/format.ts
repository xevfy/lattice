import type { InstallProgress, InstallStage, Os } from "../types";

/** Человекочитаемое имя платформы. */
export function osLabel(os: Os): string {
  switch (os) {
    case "macos":
      return "macOS";
    case "linux":
      return "Linux";
    case "windows":
      return "Windows";
  }
}

/** Сравнение версий без зависимостей: достаточно для бейджа «есть обновление». */
export function compareVersions(a: string, b: string): number {
  const parse = (value: string) => {
    const [core = ""] = value.split("-");
    return core.split(".").map((part) => {
      const num = Number.parseInt(part, 10);
      return Number.isNaN(num) ? 0 : num;
    });
  };

  const left = parse(a);
  const right = parse(b);
  const length = Math.max(left.length, right.length);

  for (let i = 0; i < length; i += 1) {
    const diff = (left[i] ?? 0) - (right[i] ?? 0);
    if (diff !== 0) return diff;
  }

  // Пререлиз считается старше релиза с тем же номером.
  const aPre = a.includes("-");
  const bPre = b.includes("-");
  if (aPre === bPre) return 0;
  return aPre ? -1 : 1;
}

/** Дата в коротком локальном формате. */
export function formatDate(ms: number): string {
  return new Date(ms).toLocaleDateString(undefined, {
    day: "2-digit",
    month: "short",
    year: "numeric",
  });
}

/** Инициалы для аватара проекта. */export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "?";
  if (parts.length === 1) return (parts[0] ?? "?").slice(0, 2).toUpperCase();
  return `${(parts[0] ?? "").charAt(0)}${(parts[1] ?? "").charAt(0)}`.toUpperCase();
}

/** Подпись этапа установки для человека. */
export function stageLabel(stage: InstallStage): string {
  switch (stage) {
    case "downloading":
      return "Скачивание…";
    case "verifying":
      return "Проверка sha256…";
    case "unpacking":
      return "Распаковка…";
    case "activating":
      return "Активация версии…";
    case "installing":
      return "Системный установщик…";
    case "recording":
      return "Запись состояния…";
  }
}

/** Процент скачивания, если сервер сообщил размер. */
export function stagePercent(progress: InstallProgress): number | null {
  if (progress.stage !== "downloading" || !progress.total) return null;
  return Math.min(100, Math.round((progress.received / progress.total) * 100));
}
