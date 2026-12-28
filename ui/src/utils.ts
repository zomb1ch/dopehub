import type { CSSProperties } from "react";
import type { ModuleKind, ModuleStatus, ModuleView } from "./types";

export function hexToRgba(hex: string | null | undefined, alpha: number): string {
  const value = /^#[0-9a-fA-F]{6}$/.test(hex ?? "") ? (hex as string) : "#C8F560";
  const r = parseInt(value.slice(1, 3), 16);
  const g = parseInt(value.slice(3, 5), 16);
  const b = parseInt(value.slice(5, 7), 16);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function safeAccent(hex: string | null | undefined): string {
  return /^#[0-9a-fA-F]{6}$/.test(hex ?? "") ? (hex as string) : "#C8F560";
}

export function relativeTime(iso: string | null | undefined): string {
  if (!iso) return "ещё не выполнялась";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "неизвестно";
  const diffSeconds = Math.round((Date.now() - date.getTime()) / 1000);
  if (diffSeconds < 45) return "только что";
  if (diffSeconds < 3600) return `${Math.max(1, Math.round(diffSeconds / 60))} мин назад`;
  if (diffSeconds < 86400) return `${Math.round(diffSeconds / 3600)} ч назад`;
  if (diffSeconds < 7 * 86400) return `${Math.round(diffSeconds / 86400)} дн назад`;
  return formatDate(iso);
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "long", year: "numeric" }).format(date);
}

export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(date);
}

export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1).replace(".", ",")} МБ`;
  return `${Math.ceil(bytes / 1024)} КБ`;
}

export const KIND_LABEL: Record<ModuleKind, string> = {
  program: "Программа",
  tweak: "Твик Windows",
  driver: "Драйвер",
};

export const KIND_ICON: Record<ModuleKind, string> = {
  program: "app-window",
  tweak: "sliders",
  driver: "cpu",
};

export const KIND_DESCRIPTION: Record<ModuleKind, string> = {
  program: "Отдельная программа со своим окном и настройками",
  tweak: "Кастомизация Windows с возможностью отмены",
  driver: "Драйвер устройства или компонента Windows",
};

export const STATUS_LABEL: Record<ModuleStatus, Record<ModuleKind, string>> = {
  notInstalled: { program: "Не установлена", tweak: "Не установлен", driver: "Не установлен" },
  disabled: { program: "Отключена", tweak: "Отключён", driver: "Отключён" },
  installed: { program: "Готова к запуску", tweak: "Не применён", driver: "Драйвер не установлен" },
  running: { program: "Запущена", tweak: "Применён", driver: "Драйвер установлен" },
  applied: { program: "Готова к запуску", tweak: "Применён", driver: "Драйвер установлен" },
  error: { program: "Ошибка выполнения", tweak: "Ошибка выполнения", driver: "Ошибка выполнения" },
};

export function statusLabel(module: Pick<ModuleView, "kind" | "status">): string {
  return STATUS_LABEL[module.status]?.[module.kind] ?? module.status;
}

export function isRunning(module: ModuleView): boolean {
  return module.kind === "program" && module.status === "running";
}

export function sortModules(modules: ModuleView[]): ModuleView[] {
  const weight = (module: ModuleView) => (module.installed ? 0 : 2) + (module.updateAvailable ? -1 : 0);
  return [...modules].sort((a, b) => {
    const diff = weight(a) - weight(b);
    if (diff !== 0) return diff;
    return a.name.localeCompare(b.name, "ru");
  });
}

export function accentStyle(accent: string | null | undefined): CSSProperties {
  const safe = safeAccent(accent);
  return {
    ["--accent" as string]: safe,
    ["--accent-soft" as string]: hexToRgba(safe, 0.14),
    ["--accent-border" as string]: hexToRgba(safe, 0.28),
  };
}
