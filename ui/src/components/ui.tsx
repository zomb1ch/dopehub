import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from "react";
import type { ModuleKind, ModuleStatus, ToastItem } from "../types";
import { Icon, LoaderCircle, X } from "../icons";
import { accentStyle, statusLabel } from "../utils";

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
          <button type="button" className={`btn ${danger ? "btn-danger" : "btn-primary"}`} onClick={onConfirm} disabled={busy}>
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

export function SectionHeading({ title, subtitle, action }: { title: string; subtitle?: string; action?: ReactNode }) {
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

export function StatusPill({ module }: { module: { status: ModuleStatus; kind: ModuleKind; updateAvailable?: boolean; latestVersion?: string | null } }) {
  if (module.updateAvailable) {
    return (
      <span className="status-pill status-pill-update">
        <span className="status-dot status-update" />
        Есть обновление{module.latestVersion ? ` · ${module.latestVersion}` : ""}
      </span>
    );
  }
  return (
    <span className={`status-pill status-pill-${module.status}`}>
      <span className={`status-dot status-${module.status}`} />
      {statusLabel(module)}
    </span>
  );
}

export function KindChip({ kind }: { kind: ModuleKind }) {
  const labels: Record<ModuleKind, string> = { program: "Программа", tweak: "Твик Windows", driver: "Драйвер" };
  const icons: Record<ModuleKind, string> = { program: "app-window", tweak: "sliders", driver: "cpu" };
  return (
    <span className={`kind-chip kind-chip-${kind}`}>
      <Icon name={icons[kind]} size={12} />
      {labels[kind]}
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
