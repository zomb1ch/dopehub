import type { KeyboardEvent, MouseEvent } from "react";
import type { ModuleView } from "../types";
import { Check, ChevronRight, Download } from "../icons";
import { KindChip, Spinner, IconTile, StatusPill, Switch } from "./ui";
import { KIND_LABEL, accentStyle, statusLabel } from "../utils";

export function ModuleCard({
  module,
  onOpen,
  onInstall,
  onToggle,
  busy,
}: {
  module: ModuleView;
  onOpen: (module: ModuleView) => void;
  onInstall: (module: ModuleView) => void;
  onToggle: (module: ModuleView, enabled: boolean) => void;
  busy?: boolean;
}) {
  const stop = (event: MouseEvent) => event.stopPropagation();
  const openOnKey = (event: KeyboardEvent<HTMLElement>) => {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onOpen(module);
    }
  };
  const style = accentStyle(module.accent);
  const programSwitch = module.kind === "program";
  return (
    <article
      className={`module-card module-kind-${module.kind} ${module.installed ? "is-installed" : "is-available"} ${module.installed && !module.enabled && programSwitch ? "is-off" : ""}`}
      style={style}
      tabIndex={0}
      role="button"
      aria-label={`Открыть модуль ${module.name}`}
      onClick={() => onOpen(module)}
      onKeyDown={openOnKey}
    >
      <div className="module-card-glow" aria-hidden="true" />
      <div className="module-card-top">
        <IconTile icon={module.icon} accent={module.accent} size="md" muted={module.installed && !module.enabled && programSwitch} />
        <div className="module-card-title">
          <div className="module-card-name-row">
            <h3>{module.name}</h3>
          </div>
          <div className="module-card-meta">
            <span className="version-chip">{module.installed ? `v${module.installedVersion ?? "?"}` : module.latestVersion ? `v${module.latestVersion}` : "модуль"}</span>
            <KindChip kind={module.kind} />
          </div>
        </div>
        <StatusPill module={module} />
      </div>
      <p className="module-card-summary">{module.summary || "Описание модуля пока не заполнено."}</p>
      <div className="module-card-footer">
        {module.installed ? (
          programSwitch ? (
            <div className="module-card-toggle" onClick={stop}>
              <Switch
                checked={module.enabled}
                onChange={(next) => onToggle(module, next)}
                disabled={busy || !module.compatible}
                busy={busy}
                label={module.enabled ? "Отключить программу" : "Включить программу"}
              />
              <span className="toggle-caption">
                {module.enabled ? <Check size={13} /> : null}
                {module.enabled ? "Включена" : "Отключена"}
              </span>
            </div>
          ) : (
            <span className="module-state-caption">
              {module.kind === "tweak" ? "Твик Windows" : "Драйвер"} · {statusLabel(module)}
              {module.elevated ? " · UAC" : ""}
            </span>
          )
        ) : (
          <span className="module-source-caption">
            {module.source === "bundled" ? "Встроенный демо-модуль" : module.source === "github" ? "GitHub Releases" : "Локальный каталог"}
            {module.elevated ? " · требует администратора" : ""}
          </span>
        )}
        {module.installed ? (
          <button
            type="button"
            className="btn btn-small btn-secondary module-open"
            onClick={(event) => {
              stop(event);
              onOpen(module);
            }}
          >
            Открыть
            <ChevronRight size={15} />
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-small btn-primary module-install"
            disabled={busy}
            onClick={(event) => {
              stop(event);
              onInstall(module);
            }}
          >
            {busy ? <Spinner size={14} /> : <Download size={15} />}
            Установить
          </button>
        )}
      </div>
      <span className="sr-only">{KIND_LABEL[module.kind]}</span>
    </article>
  );
}
