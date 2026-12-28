import type { KeyboardEvent, MouseEvent } from "react";
import type { ModuleView } from "../types";
import { Check, ChevronRight, Download, Play } from "../icons";
import { Spinner, IconTile, StatusPill, Switch } from "./ui";
import { accentStyle } from "../utils";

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
  return (
    <article
      className={`module-card ${module.installed ? "is-installed" : "is-available"} ${module.installed && !module.enabled ? "is-off" : ""}`}
      style={style}
      tabIndex={0}
      role="button"
      aria-label={`Открыть модуль ${module.name}`}
      onClick={() => onOpen(module)}
      onKeyDown={openOnKey}
    >
      <div className="module-card-glow" aria-hidden="true" />
      <div className="module-card-top">
        <IconTile icon={module.icon} accent={module.accent} size="md" muted={module.installed && !module.enabled} />
        <div className="module-card-title">
          <div className="module-card-name-row">
            <h3>{module.name}</h3>
          </div>
          <div className="module-card-meta">
            <span className="version-chip">
              {module.installed
                ? `v${module.installedVersion ?? "?"}`
                : module.latestVersion
                  ? `v${module.latestVersion}`
                  : "модуль"}
            </span>
            {module.category ? <span className="meta-sep">·</span> : null}
            {module.category ? <span>{module.category}</span> : null}
          </div>
        </div>
        <StatusPill module={module} />
      </div>
      <p className="module-card-summary">{module.summary || "Описание модуля пока не заполнено."}</p>
      <div className="module-card-footer">
        {module.installed ? (
          <div className="module-card-toggle" onClick={stop}>
            <Switch
              checked={module.enabled}
              onChange={(next) => onToggle(module, next)}
              disabled={busy || !module.compatible}
              busy={busy}
              label={module.enabled ? "Отключить модуль" : "Включить модуль"}
            />
            <span className="toggle-caption">
              {module.enabled ? <Check size={13} /> : null}
              {module.enabled ? "Включён" : "Отключён"}
            </span>
          </div>
        ) : (
          <span className="module-source-caption">
            {module.source === "bundled" ? "Встроенный демо-модуль" : module.source === "github" ? "GitHub Releases" : "Локальный каталог"}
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
    </article>
  );
}
