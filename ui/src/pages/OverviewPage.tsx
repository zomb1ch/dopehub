import type { BootstrapState, ModuleView, Page } from "../types";
import { EmptyState, IconTile, SectionHeading, Spinner } from "../components/ui";
import { BrandMark, Check, ChevronRight, Download, GithubMark, Icon, RefreshCw, Sparkles } from "../icons";
import { ModuleCard } from "../components/ModuleCard";
import { relativeTime, sortModules } from "../utils";

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Доброй ночи";
  if (hour < 12) return "Доброе утро";
  if (hour < 18) return "Добрый день";
  return "Добрый вечер";
}

export function OverviewPage({
  state,
  checking,
  busyModuleId,
  onNavigate,
  onOpenModule,
  onInstall,
  onToggle,
  onCheckUpdates,
  onOpenGuide,
}: {
  state: BootstrapState;
  checking: boolean;
  busyModuleId: string | null;
  onNavigate: (page: Page) => void;
  onOpenModule: (module: ModuleView) => void;
  onInstall: (module: ModuleView) => void;
  onToggle: (module: ModuleView, enabled: boolean) => void;
  onCheckUpdates: () => void;
  onOpenGuide: () => void;
}) {
  const modules = state.modules;
  const installed = modules.filter((module) => module.installed);
  const enabled = installed.filter((module) => module.enabled);
  const running = installed.filter((module) => module.status === "running");
  const moduleUpdates = modules.filter((module) => module.updateAvailable);
  const hubUpdatePending =
    state.hubUpdate.state === "available" || state.hubUpdate.state === "downloading" || state.hubUpdate.state === "ready";
  const updateCount = moduleUpdates.length + (hubUpdatePending ? 1 : 0);
  const githubConfigured = Boolean(state.config.hubRepo || state.config.catalogRepo);
  const featured = sortModules(modules).slice(0, 4);
  const heroTiles = (installed.length > 0 ? installed : modules).slice(0, 3);
  const lastCheck = state.lastUpdateCheck ?? state.hubUpdate.checkedAt;

  return (
    <div className="page overview-page">
      <div className="page-head">
        <div>
          <span className="eyebrow">Центр управления</span>
          <h1>{greeting()}</h1>
          <p className="page-subtitle">Отдельные программы, драйверы и твики Windows — в одном каталоге с автообновлением из GitHub.</p>
        </div>
        <div className="page-head-actions">
          <button type="button" className="btn btn-secondary" onClick={onCheckUpdates} disabled={checking}>
            {checking ? <Spinner size={15} /> : <RefreshCw size={15} />}
            Проверить обновления
          </button>
          <button type="button" className="btn btn-primary" onClick={() => onNavigate({ name: "modules" })}>
            <Icon name="plus" size={16} />
            Каталог модулей
          </button>
        </div>
      </div>

      {!githubConfigured ? (
        <div className="setup-banner">
          <div className="setup-banner-icon">
            <GithubMark size={20} />
          </div>
          <div className="setup-banner-copy">
            <strong>Подключите GitHub, чтобы модули обновлялись автоматически</strong>
            <span>Укажите репозиторий хаба и репозиторий каталога. Встроенные демо-модули уже работают локально.</span>
          </div>
          <button type="button" className="btn btn-secondary btn-small" onClick={() => onNavigate({ name: "settings" })}>
            Настроить
            <ChevronRight size={15} />
          </button>
        </div>
      ) : null}

      <section className="hero-card">
        <div className="hero-grid-bg" aria-hidden="true" />
        <div className="hero-copy">
          <span className="hero-kicker">
            <Sparkles size={13} />
            Единый каталог внешних модулей
          </span>
          <h2>
            Один хаб.
            <br />
            <span>Все ваши инструменты.</span>
          </h2>
          <p>
            Программы, драйверы устройств и твики Windows устанавливаются из GitHub Releases. Хаб запускает программы,
            применяет и отменяет изменения, следит за обновлениями — а модули остаются самостоятельными.
          </p>
          <div className="hero-actions">
            <button type="button" className="btn btn-primary btn-hero" onClick={() => onNavigate({ name: "modules" })}>
              Открыть каталог
              <ChevronRight size={16} />
            </button>
            <button type="button" className="btn btn-hero-ghost" onClick={onOpenGuide}>
              <Icon name="book-open" size={16} />
              Руководство разработчика
            </button>
          </div>
          <div className="hero-facts">
            <div>
              <strong>{installed.length}</strong>
              <span>установлено</span>
            </div>
            <div>
              <strong>{enabled.length}</strong>
              <span>активно</span>
            </div>
            <div>
              <strong>{state.app.startupMs} мс</strong>
              <span>старт ядра</span>
            </div>
          </div>
        </div>
        <div className="hero-visual" aria-hidden="true">
          <div className="hero-ring ring-one" />
          <div className="hero-ring ring-two" />
          <div className="hero-core">
            <BrandMark size={64} />
          </div>
          {heroTiles.map((module, index) => (
            <div key={module.id} className={`hero-float hero-float-${index}`}>
              <IconTile icon={module.icon} accent={module.accent} size="md" />
              <div>
                <strong>{module.name}</strong>
                <span>{module.installed ? (module.enabled ? "включён" : "отключён") : "в каталоге"}</span>
              </div>
            </div>
          ))}
          <span className="hero-spark spark-a" />
          <span className="hero-spark spark-b" />
          <span className="hero-spark spark-c" />
        </div>
      </section>

      <div className="metrics-row">
        <div className="metric-card">
          <div className="metric-icon tone-lime">
            <Icon name="blocks" size={19} />
          </div>
          <div className="metric-copy">
            <span>Установлено модулей</span>
            <strong>
              {installed.length}
              <small> из {modules.length}</small>
            </strong>
          </div>
        </div>
        <div className="metric-card">
          <div className="metric-icon tone-cyan">
            <Icon name="zap" size={19} />
          </div>
          <div className="metric-copy">
            <span>Активно сейчас</span>
            <strong>
              {enabled.length}
              <small> · {running.length} запущено</small>
            </strong>
          </div>
        </div>
        <button type="button" className="metric-card is-clickable" onClick={() => onNavigate({ name: "updates" })}>
          <div className={`metric-icon ${updateCount > 0 ? "tone-amber" : "tone-muted"}`}>
            <Icon name="download" size={19} />
          </div>
          <div className="metric-copy">
            <span>Доступно обновлений</span>
            <strong>
              {updateCount}
              <small>{updateCount > 0 ? " · готовы к установке" : " · всё актуально"}</small>
            </strong>
          </div>
          <ChevronRight size={17} className="metric-arrow" />
        </button>
        <button type="button" className="metric-card is-clickable" onClick={() => onNavigate({ name: "settings" })}>
          <div className="metric-icon tone-violet">
            <Icon name="refresh" size={19} />
          </div>
          <div className="metric-copy">
            <span>Автообновления</span>
            <strong>
              {state.config.autoCheckUpdates ? (state.config.autoUpdateModules ? "Включены" : "Проверка вкл.") : "Выключены"}
            </strong>
          </div>
          <ChevronRight size={17} className="metric-arrow" />
        </button>
      </div>

      <SectionHeading
        title="Ваши модули"
        subtitle="Установленные программы, твики и драйверы, а также то, что можно добавить из каталога."
        action={
          <button type="button" className="text-link" onClick={() => onNavigate({ name: "modules" })}>
            Все модули
            <ChevronRight size={15} />
          </button>
        }
      />

      {featured.length === 0 ? (
        <EmptyState
          icon="blocks"
          title="Каталог пока пуст"
          text="Подключите GitHub-каталог или установите первый модуль по ссылке owner/repo."
          action={
            <button type="button" className="btn btn-primary" onClick={() => onNavigate({ name: "modules" })}>
              Перейти в каталог
            </button>
          }
        />
      ) : (
        <div className="module-grid">
          {featured.map((module) => (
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
      )}

      <div className="overview-bottom">
        <section className="card overview-updates-card">
          <div className="card-head-row">
            <div className="card-title-with-icon">
              <div className={`round-icon ${updateCount > 0 ? "tone-amber" : "tone-green"}`}>
                {updateCount > 0 ? <Download size={18} /> : <Check size={18} />}
              </div>
              <div>
                <h3>{updateCount > 0 ? "Есть что обновить" : "Всё актуально"}</h3>
                <p>Последняя проверка: {relativeTime(lastCheck)}</p>
              </div>
            </div>
            {updateCount > 0 ? (
              <button type="button" className="btn btn-secondary btn-small" onClick={() => onNavigate({ name: "updates" })}>
                К обновлениям
                <ChevronRight size={15} />
              </button>
            ) : (
              <button type="button" className="icon-button" aria-label="Проверить обновления" onClick={onCheckUpdates} disabled={checking}>
                {checking ? <Spinner size={16} /> : <RefreshCw size={16} />}
              </button>
            )}
          </div>
          {hubUpdatePending ? (
            <div className="mini-update-row">
              <div className="mini-update-icon">
                <Icon name="download" size={16} />
              </div>
              <div>
                <strong>DopeHub {state.hubUpdate.latestVersion}</strong>
                <span>
                  {state.hubUpdate.state === "ready"
                    ? "Загружено и проверено — перезапустите приложение"
                    : state.hubUpdate.state === "downloading"
                      ? "Загружается обновление хаба…"
                      : "Доступно обновление приложения"}
                </span>
              </div>
              <span className="badge-soft badge-amber">хаб</span>
            </div>
          ) : null}
          {moduleUpdates.slice(0, 3).map((module) => (
            <div key={module.id} className="mini-update-row">
              <IconTile icon={module.icon} accent={module.accent} size="sm" />
              <div>
                <strong>{module.name}</strong>
                <span>
                  v{module.installedVersion} → v{module.latestVersion}
                </span>
              </div>
              <span className="badge-soft">модуль</span>
            </div>
          ))}
          {moduleUpdates.length > 3 ? <p className="mini-more">И ещё {moduleUpdates.length - 3} обновлений модулей</p> : null}
          {!hubUpdatePending && moduleUpdates.length === 0 ? (
            <p className="card-muted-text">
              {state.hubUpdate.state === "error"
                ? `Не удалось проверить обновления хаба: ${state.hubUpdate.error ?? "неизвестная ошибка"}`
                : state.hubUpdate.state === "disabled"
                  ? "Хаб обновляется через GitHub, когда указан его репозиторий в настройках."
                  : "Установлены последние доступные версии. Автопроверка работает в фоне и не мешает запуску."}
            </p>
          ) : null}
        </section>

        <section className="card overview-dev-card">
          <div className="dev-card-glow" aria-hidden="true" />
          <div className="round-icon tone-lime">
            <Icon name="code" size={19} />
          </div>
          <h3>Ваш проект — новый модуль</h3>
          <p>
            Опишите тип модуля и команды запуска, применения или установки в <code>module.json</code>, упакуйте{" "}
            <code>.dhmod</code> и опубликуйте GitHub Release. Хаб возьмёт на себя доставку, проверку SHA-256 и обновления.
          </p>
          <div className="dev-steps">
            <span>module.json</span>
            <ChevronRight size={13} />
            <span>.dhmod</span>
            <ChevronRight size={13} />
            <span>GitHub Release</span>
          </div>
          <button type="button" className="btn btn-secondary btn-small" onClick={onOpenGuide}>
            <Icon name="book-open" size={15} />
            Открыть руководство
          </button>
        </section>
      </div>

      <div className="overview-footnote">
        <BrandMark size={15} />
        <span>
          DopeHub {state.app.version} · {state.app.platform} · единый каталог, автообновления и проверка SHA-256
        </span>
      </div>
    </div>
  );
}
