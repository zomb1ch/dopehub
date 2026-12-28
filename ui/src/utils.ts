import type { FieldDef, JsonValue, ModuleStatus, ModuleView, ToastLevel } from "./types";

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

export const STATUS_LABEL: Record<ModuleStatus, string> = {
  notInstalled: "Не установлен",
  disabled: "Отключён",
  idle: "Готов к запуску",
  running: "Работает",
  error: "Ошибка запуска",
  incompatible: "Нужно обновить хаб",
};

export function isRunning(module: ModuleView): boolean {
  return module.status === "running";
}

export function sortModules(modules: ModuleView[]): ModuleView[] {
  const weight = (module: ModuleView) => (module.installed ? 0 : 2) + (module.updateAvailable ? -1 : 0);
  return [...modules].sort((a, b) => {
    const diff = weight(a) - weight(b);
    if (diff !== 0) return diff;
    return a.name.localeCompare(b.name, "ru");
  });
}

export function fieldDefault(field: FieldDef): JsonValue {
  if (field.default !== undefined && field.default !== null) return field.default;
  switch (field.type) {
    case "toggle":
      return false;
    case "number":
    case "range":
      return field.min ?? 0;
    case "select":
      return field.options?.[0]?.value ?? "";
    case "color":
      return "#C8F560";
    default:
      return "";
  }
}

export function valuesForFields(fields: FieldDef[] | undefined, current?: Record<string, JsonValue>): Record<string, JsonValue> {
  const values: Record<string, JsonValue> = {};
  for (const field of fields ?? []) {
    values[field.key] = current && current[field.key] !== undefined ? current[field.key] : fieldDefault(field);
  }
  return values;
}

export function validateFieldValue(field: FieldDef, value: JsonValue | undefined): string | null {
  const label = field.label || field.key;
  if (field.type === "toggle") {
    return typeof value === "boolean" ? null : `Поле «${label}» должно быть переключателем`;
  }
  if (field.type === "text" || field.type === "textarea" || field.type === "password") {
    if (typeof value !== "string") return `Заполните поле «${label}»`;
    if (field.required && value.trim() === "") return `Заполните поле «${label}»`;
    if (field.maxLength && value.length > field.maxLength) return `Поле «${label}» длиннее ${field.maxLength} символов`;
    return null;
  }
  if (field.type === "number" || field.type === "range") {
    if (typeof value !== "number" || !Number.isFinite(value)) return `Поле «${label}» должно быть числом`;
    if (field.min !== null && field.min !== undefined && value < field.min) return `Минимум для «${label}» — ${field.min}`;
    if (field.max !== null && field.max !== undefined && value > field.max) return `Максимум для «${label}» — ${field.max}`;
    if (field.step && field.step > 0) {
      const steps = (value - (field.min ?? 0)) / field.step;
      if (Math.abs(steps - Math.round(steps)) > 1e-6) return `Значение «${label}» должно быть кратно шагу ${field.step}`;
    }
    return null;
  }
  if (field.type === "select") {
    if (typeof value !== "string" || !(field.options ?? []).some((option) => option.value === value)) return `Выберите значение для «${label}»`;
    return null;
  }
  if (field.type === "color") {
    return typeof value === "string" && /^#[0-9a-fA-F]{6}$/.test(value) ? null : `Укажите цвет «${label}» в формате #RRGGBB`;
  }
  return null;
}

export function accentStyle(accent: string | null | undefined): React.CSSProperties {
  const safe = safeAccent(accent);
  return {
    ["--accent" as string]: safe,
    ["--accent-soft" as string]: hexToRgba(safe, 0.14),
    ["--accent-border" as string]: hexToRgba(safe, 0.28),
  };
}

export function toastIconLevel(level: ToastLevel): ToastLevel {
  return level;
}
