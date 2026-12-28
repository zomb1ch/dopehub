import { useMemo, useState } from "react";
import type { BootstrapState, ModuleView, Page } from "../types";
import { Icon, GithubMark, RefreshCw, Search, ChevronRight, Info } from "../icons";
import { Modal, Spinner, EmptyState, Notice } from "../components/ui";
import { ModuleCard } from "../components/ModuleCard";
import { relativeTime, sortModules } from "../utils";

type FilterKey = "all" | "installed" | "active" | "available";

export function ModulesPage({
  state,
  busyModuleId,
  catalogBusy,
  onNavigate,
  onOpenModule,
  onInstall,
  onToggle,
  onRefreshCatalog,
  onInstallFromRepo,
}: {
  state: BootstrapState;
  busyModuleId: string | null;
  catalogBusy: boolean;
  onNavigate: (page: Page) => void;
  onOpenModule: (module: ModuleView) => void;
  onInstall: (module: ModuleView) => void;
  onToggle: (module: ModuleView, enabled: boolean) => void;
  onRefreshCatalog: () => Promise<boolean>;
  onInstallFromRepo: (repo: string) => Promise<boolean>;
}) {
  const [filter, setFilter] = useState<FilterKey>("all");
  const [query, setQuery] = useState("");
  const [repoOpen, setRepoOpen] = useState(false);
  const [repoInput, setRepoInput] = useState("");
  const [repoBusy, setRepoBusy] = useState(false);
  const [repoError, setRepoError] = useState<string | null>(null);

  const modules = state.modules;
  const counts = useMemo(
    () => ({
      all: modules.length,
      installed: modules.filter((module) => module.installed).length,
      active: modules.filter((module) => module.installed && module.enabled).length,
      available: modules.filter((module) => !module.installed).length,
    }),
    [modules],
  );
  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return sortModules(modules).filter((module) => {
      const matchesFilter =
        filter === "all" ||
        (filter === "installed" && module.installed) ||
        (filter === "active" && module.installed && module.enabled) ||
        (filter === "available" && !module.installed);
      if (!matchesFilter) return false;
      if (!needle) return true;
      return [module.name, module.summary, module.description, module.author, module.category, module.id]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    });
  }, [modules, filter, query]);

  const filters: Array<{ key: FilterKey; label: string; count: number }> = [
    { key: "all", label: "Все", count: counts.all },
    { key: "installed", label: "Установленные", count: counts.installed },
    { key: "active", label: "Активные", count: counts.active },
    { key: "available", label: "Доступные", count: counts.available },
  ];

  const submitRepo = async () => {
    const repo = repoInput.trim();
    if (!repo) {
      setRepoError("Укажите репозиторий в формате owner/repo или вставьте ссылку на GitHub.");
      return;
    }
    setRepoBusy(true);
    setRepoError(null);
    const ok = await onInstallFromRepo(repo);
    setRepoBusy(false);
    if (ok) {
      setRepoOpen(false);
      setRepoInput("");
    } else {
      setRepoError("Установить модуль не удалось. Проверьте репозиторий, релиз и контрольные суммы.");
    }
  };

  const catalogDescription =
    state.catalog.source === "github"
      ? `Каталог GitHub · ${state.config.catalogRepo} · обновлён ${relativeTime(state.catalog.fetchedAt)}`
      : state.catalog.source === "cache"
        ? `Сохранённый каталог · ${state.config.catalogRepo} · обновлён ${relativeTime(state.catalog.fetchedAt)}`
        : state.config.catalogRepo
          ? `Встроенный каталог демо-модулей. Удалённый каталог ${state.config.catalogRepo} ещё не загружен.`
          : "Встроенный каталог демо-модулей. Подключите GitHub-каталог в настройках, чтобы видеть свои проекты.";

  return (
    <div className="page modules-page">
      <div className="page-head">
        <div>
          <span className="eyebrow">Каталог</span>
          <h1>Модули</h1>
          <p className="page-subtitle">Отдельные программы, драйверы устройств и твики Windows. Устанавливайте и обновляйте их из GitHub Releases.</p>
        </div>
        <div className="page-head-actions">
          <button type="button" className="btn btn-secondary" onClick={() => void onRefreshCatalog()} disabled={catalogBusy}>
            {catalogBusy ? <Spinner size={15} /> : <RefreshCw size={15} />}
            Обновить каталог
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => {
              setRepoError(null);
              setRepoOpen(true);
            }}
          >
            <GithubMark size={16} />
            Установить из GitHub
          </button>
        </div>
      </div>

      {state.catalog.error ? (
        <Notice
          tone="warning"
          title="Не удалось обновить удалённый каталог"
          action={
            <button type="button" className="btn btn-small btn-secondary" onClick={() => void onRefreshCatalog()} disabled={catalogBusy}>
              Повторить
            </button>
          }
        >
          {state.catalog.error} Показаны встроенные и сохранённые ранее модули.
        </Notice>
      ) : null}

      <div className="catalog-bar card">
        <div className="catalog-bar-info">
          <div className="catalog-source-icon">
            {state.catalog.source === "builtin" ? <Icon name="layers" size={18} /> : <GithubMark size={18} />}
          </div>
          <div>
            <strong>
              {state.catalog.source === "github" ? "Каталог синхронизирован" : state.catalog.source === "cache" ? "Каталог из кэша" : "Встроенный каталог"}
            </strong>
            <span>{catalogDescription}</span>
          </div>
        </div>
        <div className="catalog-bar-actions">
          <button
            type="button"
            className="text-link"
            onClick={() => onNavigate({ name: "settings" })}
          >
            Настроить источник
            <ChevronRight size={15} />
          </button>
        </div>
      </div>

      <div className="modules-toolbar">
        <div className="search-field">
          <Search size={17} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Поиск по названию, описанию или автору…"
            aria-label="Поиск модулей"
          />
          {query ? (
            <button type="button" className="search-clear" onClick={() => setQuery("")} aria-label="Очистить поиск">
              ×
            </button>
          ) : null}
        </div>
        <div className="filter-chips" role="tablist" aria-label="Фильтр модулей">
          {filters.map((item) => (
            <button
              key={item.key}
              type="button"
              role="tab"
              aria-selected={filter === item.key}
              className={`filter-chip ${filter === item.key ? "is-active" : ""}`}
              onClick={() => setFilter(item.key)}
            >
              {item.label}
              <span>{item.count}</span>
            </button>
          ))}
        </div>
      </div>

      {filtered.length === 0 ? (
        <EmptyState
          icon={query ? "search" : "blocks"}
          title={query ? "Ничего не найдено" : "В этой подборке пока пусто"}
          text={
            query
              ? "Попробуйте изменить запрос или сбросить фильтр."
              : filter === "available"
                ? "Все доступные модули уже установлены. Новые появятся после обновления каталога."
                : "Измените фильтр или установите модуль из GitHub по ссылке owner/repo."
          }
          action={
            query || filter !== "all" ? (
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => {
                  setQuery("");
                  setFilter("all");
                }}
              >
                Сбросить фильтры
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  setRepoError(null);
                  setRepoOpen(true);
                }}
              >
                <GithubMark size={16} />
                Установить из GitHub
              </button>
            )
          }
        />
      ) : (
        <>
          <div className="modules-result-line">
            <span>
              Показано {filtered.length} {pluralModules(filtered.length)}
            </span>
            <span className="modules-result-hint">
              <Info size={14} />
              Модули — самостоятельные программы, драйверы и скрипты кастомизации Windows
            </span>
          </div>
          <div className="module-grid">
            {filtered.map((module) => (
              <ModuleCard
                key={module.id}
                module={module}
                busy={busyModuleId === module.id}
                onOpen={onOpenModule}
                onInstall={onInstall}
                onToggle={onToggle}
              />
            ))}
          </div>
        </>
      )}

      {repoOpen ? (
        <Modal
          title="Установить модуль из GitHub"
          subtitle="Хаб найдёт последний релиз репозитория, скачает .dhmod и проверит SHA-256."
          icon={<div className="modal-head-brand"><GithubMark size={21} /></div>}
          onClose={() => {
            if (!repoBusy) setRepoOpen(false);
          }}
          busy={repoBusy}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={() => setRepoOpen(false)} disabled={repoBusy}>
                Отмена
              </button>
              <button type="button" className="btn btn-primary" onClick={() => void submitRepo()} disabled={repoBusy}>
                {repoBusy ? <Spinner size={15} /> : <Icon name="download" size={16} />}
                {repoBusy ? "Устанавливаем…" : "Установить"}
              </button>
            </>
          }
        >
          <label className="form-label" htmlFor="repo-input">
            Репозиторий модуля
          </label>
          <div className="input-with-icon">
            <GithubMark size={16} />
            <input
              id="repo-input"
              className="input"
              autoFocus
              value={repoInput}
              onChange={(event) => {
                setRepoInput(event.target.value);
                setRepoError(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !repoBusy) void submitRepo();
              }}
              placeholder="owner/repo или https://github.com/owner/repo"
              spellCheck={false}
              disabled={repoBusy}
            />
          </div>
          {repoError ? (
            <p className="form-error" role="alert">
              {repoError}
            </p>
          ) : null}
          <Notice tone="warning" title="Модули — это внешние программы, драйверы и твики Windows">
            Устанавливайте только проекты, которым доверяете. После установки модуль запускается, применяет изменения или
            устанавливает драйвер отдельно — драйверы и некоторые действия запросят права администратора (UAC). В релизе
            должны быть пакет <code>.dhmod</code> и файл <code>SHA256SUMS.txt</code>.
          </Notice>
        </Modal>
      ) : null}
    </div>
  );
}

function pluralModules(count: number): string {
  const mod10 = count % 10;
  const mod100 = count % 100;
  if (mod10 === 1 && mod100 !== 11) return "модуль";
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return "модуля";
  return "модулей";
}
