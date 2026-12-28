import type { BootstrapState, Page } from "../types";
import { BrandMark, ChevronRight, GithubMark, Icon } from "../icons";
import { IconTile } from "./ui";

export function Sidebar({
  state,
  page,
  updateCount,
  onNavigate,
}: {
  state: BootstrapState;
  page: Page;
  updateCount: number;
  onNavigate: (page: Page) => void;
}) {
  const installed = state.modules.filter((module) => module.installed).sort((a, b) => a.name.localeCompare(b.name, "ru"));
  const githubConfigured = Boolean(state.config.hubRepo || state.config.catalogRepo);
  const githubLabel = state.config.hubRepo || state.config.catalogRepo || "не настроен";
  const navItems: Array<{ key: Page["name"]; label: string; icon: string; badge?: number }> = [
    { key: "overview", label: "Обзор", icon: "dashboard" },
    { key: "modules", label: "Модули", icon: "blocks" },
    { key: "updates", label: "Обновления", icon: "download", badge: updateCount },
    { key: "settings", label: "Настройки", icon: "settings" },
  ];

  return (
    <aside className="sidebar">
      <nav className="sidebar-nav" aria-label="Основная навигация">
        {navItems.map((item) => {
          const active = page.name === item.key;
          return (
            <button
              key={item.key}
              type="button"
              className={`nav-item ${active ? "is-active" : ""}`}
              onClick={() => onNavigate({ name: item.key } as Page)}
            >
              <span className="nav-icon">
                <Icon name={item.icon} size={18} />
              </span>
              <span className="nav-label">{item.label}</span>
              {item.badge ? <span className="nav-badge">{item.badge}</span> : null}
            </button>
          );
        })}
      </nav>

      <div className="sidebar-section">
        <div className="sidebar-section-title">
          <span>Установленные</span>
          <span className="sidebar-count">{installed.length}</span>
        </div>
        <div className="sidebar-modules">
          {installed.length === 0 ? (
            <p className="sidebar-empty">Пока ни одного модуля. Загляните в каталог.</p>
          ) : (
            installed.map((module) => {
              const active = page.name === "module" && page.id === module.id;
              return (
                <button
                  key={module.id}
                  type="button"
                  className={`sidebar-module ${active ? "is-active" : ""} ${!module.enabled ? "is-off" : ""}`}
                  onClick={() => onNavigate({ name: "module", id: module.id })}
                  title={module.name}
                >
                  <IconTile icon={module.icon} accent={module.accent} size="sm" muted={!module.enabled} />
                  <span className="sidebar-module-name">{module.name}</span>
                  <span className={`status-dot status-${module.status}`} aria-label={module.status} />
                </button>
              );
            })
          )}
        </div>
      </div>

      <div className="sidebar-spacer" />

      <button type="button" className="sidebar-status" onClick={() => onNavigate({ name: "settings" })}>
        <div className="sidebar-status-top">
          <span className={`connection-dot ${githubConfigured ? "is-online" : "is-local"}`} />
          <span>{githubConfigured ? "GitHub подключён" : "Локальный режим"}</span>
          <ChevronRight size={14} />
        </div>
        <div className="sidebar-status-repo">
          {githubConfigured ? <GithubMark size={13} /> : null}
          <span>{githubConfigured ? githubLabel : "Укажите репозитории в настройках"}</span>
        </div>
      </button>

      <div className="sidebar-footer">
        <BrandMark size={16} />
        <span>DopeHub {state.app.version}</span>
        <span className="sidebar-footer-sep">·</span>
        <span>ядро {state.app.startupMs} мс</span>
      </div>
    </aside>
  );
}
