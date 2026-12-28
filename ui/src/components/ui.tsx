import { type ButtonHTMLAttributes, type CSSProperties, type ReactNode, useEffect, useRef, useState } from "react";
import type { FieldDef, JsonValue, ToastItem } from "../types";
import {
  Check,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  Eye,
  EyeOff,
  Icon,
  Info,
  LoaderCircle,
  Plus,
  TriangleAlert,
  X,
} from "../icons";
import { accentStyle, fieldDefault, hexToRgba } from "../utils";

export function Spinner({ size = 16 }: { size?: number }) {
  return <LoaderCircle size={size} className="spin" aria-hidden="true" />;
}

export function Switch({
  checked,
  onChange,
  disabled,
  busy,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  busy?: boolean;
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      className={`switch ${checked ? "is-on" : ""}`}
      disabled={disabled || busy}
      onClick={(event) => {
        event.stopPropagation();
        onChange(!checked);
      }}
    >
      <span className="switch-knob">{busy ? <Spinner size={11} /> : null}</span>
    </button>
  );
}

export function Modal({
  title,
  subtitle,
  icon,
  children,
  footer,
  onClose,
  busy,
  width = "md",
}: {
  title: string;
  subtitle?: string;
  icon?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  onClose: () => void;
  busy?: boolean;
  width?: "sm" | "md" | "lg";
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const busyRef = useRef(busy);
  busyRef.current = busy;

  useEffect(() => {
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    dialogRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busyRef.current) onCloseRef.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.body.style.overflow = previous;
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <div ref={dialogRef} className={`modal modal-${width}`} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1}>
        <div className="modal-head">
          {icon ? <div className="modal-head-icon">{icon}</div> : null}
          <div className="modal-head-text">
            <h2>{title}</h2>
            {subtitle ? <p>{subtitle}</p> : null}
          </div>
          <button type="button" className="icon-button modal-close" aria-label="Закрыть" onClick={onClose} disabled={busy}>
            <X size={18} />
          </button>
        </div>
        <div className="modal-body">{children}</div>
        {footer ? <div className="modal-footer">{footer}</div> : null}
      </div>
    </div>
  );
}

export function ConfirmModal({
  title,
  message,
  confirmLabel = "Подтвердить",
  cancelLabel = "Отмена",
  danger,
  icon = "help",
  busy,
  onCancel,
  onConfirm,
  children,
}: {
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  icon?: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
  children?: ReactNode;
}) {
  return (
    <Modal
      title={title}
      onClose={onCancel}
      busy={busy}
      width="sm"
      icon={
        <div className={`confirm-icon ${danger ? "is-danger" : ""}`}>
          <Icon name={icon} size={22} />
        </div>
      }
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onCancel} disabled={busy}>
            {cancelLabel}
          </button>
          <button
            type="button"
            className={`btn ${danger ? "btn-danger" : "btn-primary"}`}
            onClick={onConfirm}
            disabled={busy}
          >
            {busy ? <Spinner size={15} /> : null}
            {confirmLabel}
          </button>
        </>
      }
    >
      <p className="confirm-text">{message}</p>
      {children}
    </Modal>
  );
}

const TOAST_ICONS: Record<string, string> = {
  info: "info",
  success: "check-circle",
  warning: "triangle-alert",
  error: "triangle-alert",
};

export function ToastHost({ toasts, onDismiss }: { toasts: ToastItem[]; onDismiss: (id: number) => void }) {
  return (
    <div className="toast-host" aria-live="polite">
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast toast-${toast.level}`}>
          <div className="toast-icon">
            <Icon name={TOAST_ICONS[toast.level] ?? "info"} size={18} />
          </div>
          <div className="toast-content">
            <strong>{toast.title}</strong>
            {toast.body ? <p>{toast.body}</p> : null}
          </div>
          <button type="button" className="toast-close" aria-label="Скрыть уведомление" onClick={() => onDismiss(toast.id)}>
            <X size={15} />
          </button>
        </div>
      ))}
    </div>
  );
}

export function EmptyState({
  icon = "package",
  title,
  text,
  action,
  compact,
}: {
  icon?: string;
  title: string;
  text?: string;
  action?: ReactNode;
  compact?: boolean;
}) {
  return (
    <div className={`empty-state ${compact ? "is-compact" : ""}`}>
      <div className="empty-icon">
        <Icon name={icon} size={compact ? 22 : 28} />
      </div>
      <h3>{title}</h3>
      {text ? <p>{text}</p> : null}
      {action ? <div className="empty-action">{action}</div> : null}
    </div>
  );
}

export function IconTile({
  icon,
  accent,
  size = "md",
  muted,
}: {
  icon?: string | null;
  accent?: string | null;
  size?: "sm" | "md" | "lg" | "xl";
  muted?: boolean;
}) {
  const style = accentStyle(accent) as CSSProperties;
  return (
    <div className={`icon-tile icon-tile-${size} ${muted ? "is-muted" : ""}`} style={style}>
      <Icon name={icon} size={size === "xl" ? 34 : size === "lg" ? 26 : size === "sm" ? 16 : 21} />
    </div>
  );
}

export function SettingControl({
  field,
  value,
  onChange,
  onCommit,
  disabled,
}: {
  field: FieldDef;
  value: JsonValue | undefined;
  onChange: (value: JsonValue) => void;
  onCommit?: (value: JsonValue) => void;
  disabled?: boolean;
}) {
  const effective = value === undefined ? fieldDefault(field) : value;
  const [draft, setDraft] = useState<string>(() => (typeof effective === "string" || typeof effective === "number" ? String(effective) : ""));
  const [focused, setFocused] = useState(false);
  const [revealed, setRevealed] = useState(false);

  useEffect(() => {
    if (!focused && (field.type === "text" || field.type === "textarea" || field.type === "password" || field.type === "number")) {
      setDraft(typeof effective === "string" || typeof effective === "number" ? String(effective) : "");
    }
  }, [effective, field.type, focused]);

  if (field.type === "toggle") {
    return (
      <Switch
        checked={Boolean(effective)}
        disabled={disabled}
        label={field.label}
        onChange={(next) => {
          onChange(next);
          onCommit?.(next);
        }}
      />
    );
  }

  if (field.type === "select") {
    const current = typeof effective === "string" ? effective : "";
    return (
      <div className="select-wrap">
        <select
          value={current}
          disabled={disabled}
          aria-label={field.label}
          onChange={(event) => {
            onChange(event.target.value);
            onCommit?.(event.target.value);
          }}
        >
          {(field.options ?? []).map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <Icon name="chevron-down" size={15} />
      </div>
    );
  }

  if (field.type === "range") {
    const current = typeof effective === "number" ? effective : Number(field.min ?? 0);
    return (
      <div className="range-control">
        <input
          type="range"
          aria-label={field.label}
          min={field.min ?? 0}
          max={field.max ?? 100}
          step={field.step ?? 1}
          value={current}
          disabled={disabled}
          onChange={(event) => {
            const next = Number(event.target.value);
            onChange(next);
            onCommit?.(next);
          }}
          style={{
            ["--range-progress" as string]: `${(((current - (field.min ?? 0)) / ((field.max ?? 100) - (field.min ?? 0))) * 100).toFixed(1)}%`,
          }}
        />
        <span className="range-value">
          {current}
          {field.unit ? ` ${field.unit}` : ""}
        </span>
      </div>
    );
  }

  if (field.type === "color") {
    const current = typeof effective === "string" && /^#[0-9a-fA-F]{6}$/.test(effective) ? effective : "#C8F560";
    return (
      <div className="color-control">
        <input
          type="color"
          aria-label={field.label}
          value={current}
          disabled={disabled}
          onChange={(event) => {
            onChange(event.target.value);
            onCommit?.(event.target.value);
          }}
        />
        <code>{current.toUpperCase()}</code>
      </div>
    );
  }

  const commitDraft = () => {
    setFocused(false);
    if (field.type === "number") {
      const parsed = draft.trim() === "" ? null : Number(draft);
      onCommit?.(parsed !== null && Number.isFinite(parsed) ? parsed : null);
    } else {
      onCommit?.(draft);
    }
  };

  const handleDraft = (raw: string) => {
    setDraft(raw);
    if (field.type === "number") {
      if (raw.trim() === "") {
        onChange(null);
      } else {
        const parsed = Number(raw);
        onChange(Number.isFinite(parsed) ? parsed : null);
      }
    } else {
      onChange(raw);
    }
  };

  if (field.type === "textarea") {
    return (
      <textarea
        className="input textarea"
        aria-label={field.label}
        placeholder={field.placeholder ?? undefined}
        rows={field.rows ?? 4}
        maxLength={field.maxLength ?? undefined}
        value={draft}
        disabled={disabled}
        onFocus={() => setFocused(true)}
        onBlur={commitDraft}
        onChange={(event) => handleDraft(event.target.value)}
        onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
            event.currentTarget.blur();
          }
        }}
      />
    );
  }

  const inputType = field.type === "password" ? (revealed ? "text" : "password") : field.type === "number" ? "number" : "text";
  const input = (
    <input
      className="input"
      type={inputType}
      aria-label={field.label}
      placeholder={field.placeholder ?? undefined}
      maxLength={field.type === "password" ? field.maxLength ?? 1024 : field.maxLength ?? undefined}
      min={field.min ?? undefined}
      max={field.max ?? undefined}
      step={field.step ?? (field.type === "number" ? "any" : undefined)}
      value={draft}
      disabled={disabled}
      autoComplete="off"
      spellCheck={field.type !== "password"}
      onFocus={() => setFocused(true)}
      onBlur={commitDraft}
      onChange={(event) => handleDraft(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          event.currentTarget.blur();
        }
      }}
    />
  );
  if (field.type === "password") {
    return (
      <div className="input-affix-wrap">
        {input}
        <button
          type="button"
          className="input-affix-button"
          aria-label={revealed ? "Скрыть значение" : "Показать значение"}
          onClick={() => setRevealed((value) => !value)}
          tabIndex={-1}
        >
          {revealed ? <EyeOff size={16} /> : <Eye size={16} />}
        </button>
      </div>
    );
  }
  if (field.unit) {
    return (
      <div className="input-affix-wrap">
        {input}
        <span className="input-unit">{field.unit}</span>
      </div>
    );
  }
  return input;
}

export function FieldRow({
  field,
  children,
  stacked,
}: {
  field: FieldDef;
  children: ReactNode;
  stacked?: boolean;
}) {
  return (
    <div className={`field-row ${stacked || field.type === "textarea" ? "is-stacked" : ""} ${field.type === "toggle" ? "is-toggle" : ""}`}>
      <div className="field-copy">
        <label>
          {field.label}
          {field.required ? <span className="required-mark"> *</span> : null}
        </label>
        {field.description ? <p>{field.description}</p> : null}
      </div>
      <div className="field-control">{children}</div>
    </div>
  );
}

export function Notice({
  tone = "info",
  title,
  children,
  action,
}: {
  tone?: "info" | "success" | "warning" | "danger" | "neutral";
  title?: string;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className={`notice notice-${tone}`}>
      <div className="notice-icon">
        <Icon name={tone === "success" ? "check-circle" : tone === "warning" || tone === "danger" ? "triangle-alert" : "info"} size={18} />
      </div>
      <div className="notice-copy">
        {title ? <strong>{title}</strong> : null}
        {children ? <div className="notice-text">{children}</div> : null}
      </div>
      {action ? <div className="notice-action">{action}</div> : null}
    </div>
  );
}

export function SectionHeading({
  title,
  subtitle,
  action,
}: {
  title: string;
  subtitle?: string;
  action?: ReactNode;
}) {
  return (
    <div className="section-heading">
      <div>
        <h2>{title}</h2>
        {subtitle ? <p>{subtitle}</p> : null}
      </div>
      {action ? <div className="section-heading-action">{action}</div> : null}
    </div>
  );
}

export function StatusPill({ module }: { module: { status: string; updateAvailable?: boolean; latestVersion?: string | null } }) {
  if (module.updateAvailable) {
    return (
      <span className="status-pill status-pill-update">
        <span className="status-dot status-update" />
        Есть обновление{module.latestVersion ? ` · ${module.latestVersion}` : ""}
      </span>
    );
  }
  const labels: Record<string, string> = {
    notInstalled: "Не установлен",
    disabled: "Отключён",
    idle: "Готов к запуску",
    running: "Работает",
    error: "Ошибка запуска",
    incompatible: "Нужно обновить хаб",
  };
  return (
    <span className={`status-pill status-pill-${module.status}`}>
      <span className={`status-dot status-${module.status}`} />
      {labels[module.status] ?? module.status}
    </span>
  );
}

export function ExpandableText({ text, lines = 3 }: { text: string; lines?: number }) {
  const [expanded, setExpanded] = useState(false);
  if (!text) return null;
  const style = expanded ? undefined : ({ WebkitLineClamp: lines } as CSSProperties);
  return (
    <div className="expandable-text">
      <p className="clamped-text" style={style}>
        {text}
      </p>
      <button type="button" className="link-button" onClick={() => setExpanded((value) => !value)}>
        {expanded ? "Свернуть" : "Читать далее"}
      </button>
    </div>
  );
}

export function DangerButton(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button {...props} className={`btn btn-danger ${props.className ?? ""}`} />;
}

export function PrimaryButton(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button {...props} className={`btn btn-primary ${props.className ?? ""}`} />;
}

export function SecondaryButton(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button {...props} className={`btn btn-secondary ${props.className ?? ""}`} />;
}

export function GhostButton(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button {...props} className={`btn btn-ghost ${props.className ?? ""}`} />;
}

export { CircleAlert, CircleCheck, Plus, ChevronRight, hexToRgba };
