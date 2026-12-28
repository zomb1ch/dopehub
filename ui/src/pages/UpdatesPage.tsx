import { useState } from "react";
import type { BootstrapState, ConfigPatch, ModuleView, Page } from "../types";
import {
  BrandMark,
  ChevronRight,
  CircleCheck,
  Download,
  GithubMark,
  Icon,
  RefreshCw,
  Sparkles,
  TriangleAlert,
} from "../icons";
import { EmptyState, IconTile, Notice, SectionHeading, Spinner, Switch } from "../components/ui";
import { formatBytes, formatDate, relativeTime } from "../utils";

const HUB_STATE_LABEL: Record<string, string> = {
  disabled: "Не подключён",
  idle: "Не проверялось",
  up_to_date: "Актуально",
  available: "Доступно обновление",
  downloading: "Загрузка…",
  ready: "Готово к установке",
  error: "Ошибка",
};

export function UpdatesPage({
  state,
  checking,
  busyModuleId,
  onNavigate,
  onCheckUpdates,
  onSaveConfig,
  onInstallHub,
  onApplyHub,
  onUpdateHubFlow,
  onUpdateModule,
  onUpdateAll,
}: {
  state: BootstrapState;
  checking: boolean;
  busyModuleId: string | null;
  onNavigate: (page: Page) => void;
  onCheckUpdates: () => void;
  onSaveConfig: (patch: ConfigPatch, silent?: boolean) => Promise<boolean>;
  onInstallHub: () => Promise<boolean>;
  onApplyHub: () => Promise<boolean>;
  onUpdateHubFlow: () => Promise<void>;
  onUpdateModule: (module: ModuleView) => Promise<boolean>;
  onUpdateAll: () => Promise<boolean>;
}) {
  const [hubActionBusy, setHubActionBusy] = useState(false);
  const [updatingId, setUpdatingId] = useState<string | null>(null);
  const [updatingAll, setUpdatingAll] = useState(false);
  const hub = state.hubUpdate;
  const moduleUpdates = state.modules.filter((module) => module.installed && module.updateAvailable);
  const githubConfigured = Boolean(state.config.hubRepo || state.config.catalogRepo);
  const canInstall = hub.latestVersion !== null && (hub.state === "available" || (hub.state === "error" && hub.available));

  const runHubAction = async (action: () => Promise<unknown>) => {
    if (hubActionBusy) return;
    setHubActionBusy(true);
    try {
      await action();
    } finally {
      setHubActionBusy(false);
    }
  };

  const runUpdate = async (module: ModuleView) => {
    if (updatingId) return;
    setUpdatingId(module.id);
    try {
      await onUpdateModule(module);
    } finally {
      setUpdatingId(null);
    }
  };

  const runUpdateAll = async () => {
    if (updatingAll) return;
    setUpdatingAll(true);
    try {
      await onUpdateAll();
    } finally {
      setUpdatingAll(false);
    }
  };

  return (
    <div className="page updates-page">
      <div className="page-head">
        <div>
          <span className="eyebrow">Центр обновлений</span>
          <h1>Обновления</h1>
          <p className="page-subtitle">Хаб и внешние модули обновляются из GitHub Releases. Перед установкой проверяется SHA-256.</p>
        </div>
        <div className="page-head-actions">
          <button type="button" className="btn btn-secondary" onClick={onCheckUpdates} disabled={checking}>
            {checking ? <Spinner size={15} /> : <RefreshCw size={15} />}
            {checking ? "Проверяем…" : "Проверить обновления"}
          </button>
        </div>
      </div>

      <section className="card hub-update-card">
        <div className="hub-card-glow" aria-hidden="true" />
        <div className="hub-card-head">
          <div className="hub-card-title">
            <div className="hub-logo">
              <BrandMark size={36} />
            </div>
            <div>
              <h2>
                DopeHub <span>ядро</span>
              </h2>
              <p>
                Текущая версия {state.app.version}
                {hub.configured && state.config.hubRepo ? (
                  <>
                    {" "}
                    · <span className="mono">{state.config.hubRepo}</span>
                  </>
                ) : null}
              </p>
            </div>
          </div>
          <span className={`hub-state-badge hub-state-${hub.state}`}>
            <span className="status-dot" />
            {checking && hub.state !== "downloading" ? "Проверяем…" : HUB_STATE_LABEL[hub.state] ?? hub.state}
          </span>
        </div>

        <div className="hub-card-body">
          {hub.state === "disabled" || !hub.configured ? (
            <Notice
              tone="info"
              title="Репозиторий хаба не подключён"
              action={
                <button type="button" className="btn btn-small btn-secondary" onClick={() => onNavigate({ name: "settings" })}>
                  Настроить
                  <ChevronRight size={15} />
                </button>
              }
            >
              Укажите публичный GitHub-репозиторий с релизами <code>DopeHub.exe</code> и <code>SHA256SUMS.txt</code> — хаб сможет
              проверять и устанавливать собственные обновления.
            </Notice>
          ) : null}

          {hub.state === "idle" ? (
            <div className="hub-idle-box">
              <div className="hub-idle-icon">
                <Icon name="refresh" size={22} />
              </div>
              <div>
                <strong>Обновления ещё не проверялись</strong>
                <p>
                  Нажмите «Проверить обновления» — хаб запросит последний релиз из <span className="mono">{state.config.hubRepo}</span>.
                </p>
              </div>
            </div>
          ) : null}

          {hub.state === "up_to_date" ? (
            <div className="hub-actual-box">
              <div className="hub-actual-icon">
                <CircleCheck size={24} />
              </div>
              <div>
                <strong>Установлена последняя версия</strong>
                <p>
                  DopeHub {hub.latestVersion ?? state.app.version} — актуальная версия. Проверено {relativeTime(hub.checkedAt ?? state.lastUpdateCheck)}.
                </p>
              </div>
            </div>
          ) : null}

          {hub.state === "error" ? (
            <Notice
              tone="danger"
              title={hub.available && hub.latestVersion ? `Не удалось загрузить обновление ${hub.latestVersion}` : "Не удалось проверить обновления хаба"}
              action={
                <button type="button" className="btn btn-small btn-secondary" onClick={onCheckUpdates} disabled={checking}>
                  <RefreshCw size={14} />
                  Проверить снова
                </button>
              }
            >
              {hub.error ?? "Неизвестная ошибка сети или GitHub."}
            </Notice>
          ) : null}

          {hub.state === "available" || (hub.state === "error" && canInstall) ? (
            <>
              <div className="hub-release-head">
                <div>
                  <span className="hub-version-old">v{state.app.version}</span>
                  <ChevronRight size={16} />
                  <span className="hub-version-new">v{hub.latestVersion}</span>
                  <span className="badge-soft badge-lime">новый релиз</span>
                </div>
                <span className="hub-release-meta">
                  {formatDate(hub.publishedAt)}
                  {hub.size ? ` · ${formatBytes(hub.size)}` : ""}
                  {hub.assetName ? ` · ${hub.assetName}` : ""}
                </span>
              </div>
              <div className="release-notes">
                <h4>Что нового</h4>
                {hub.notes ? <p>{hub.notes}</p> : <p className="release-notes-empty">Автор релиза не добавил описание изменений.</p>}
              </div>
              <div className="hub-update-actions">
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void runHubAction(onUpdateHubFlow)}
                  disabled={hubActionBusy || checking}
                >
                  {hubActionBusy ? <Spinner size={15} /> : <Download size={16} />}
                  {hubActionBusy ? "Загружаем и проверяем…" : "Обновить и перезапустить"}
                </button>
                <span className="hub-update-hint">
                  <Icon name="shield-check" size={14} />
                  Файл будет скачан с GitHub, сверен с SHA-256 и установлен с перезапуском.
                </span>
              </div>
            </>
          ) : null}

          {hub.state === "downloading" ? (
            <div className="hub-downloading-box">
              <div className="hub-downloading-head">
                <Spinner size={17} />
                <div>
                  <strong>Загружаем DopeHub {hub.latestVersion}</strong>
                  <span>Проверяем контрольную сумму и готовим замену исполняемого файла…</span>
                </div>
              </div>
              <div className="indeterminate-bar">
                <span />
              </div>
            </div>
          ) : null}

          {hub.state === "ready" ? (
            <>
              <div className="hub-release-head">
                <div>
                  <span className="hub-version-old">v{state.app.version}</span>
                  <ChevronRight size={16} />
                  <span className="hub-version-new">v{hub.latestVersion}</span>
                  <span className="badge-soft badge-green">скачано и проверено</span>
                </div>
                <span className="hub-release-meta">{hub.assetName}</span>
              </div>
              <div className="hub-ready-box">
                <div className="hub-ready-icon">
                  <Sparkles size={20} />
                </div>
                <div>
                  <strong>Обновление готово к установке</strong>
                  <p>
                    DopeHub закроется на пару секунд, заменит исполняемый файл и запустится заново. Настройки и модули останутся
                    на месте.
                  </p>
                </div>
              </div>
              <div className="hub-update-actions">
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void runHubAction(onApplyHub)}
                  disabled={hubActionBusy}
                >
                  {hubActionBusy ? <Spinner size={15} /> : <Sparkles size={16} />}
                  Перезапустить и обновить
                </button>
                <span className="hub-update-hint">
                  <Icon name="shield-check" size={14} />
                  Контрольная сумма подтверждена.
                </span>
              </div>
            </>
          ) : null}

          {hub.checkedAt && hub.configured ? (
            <div className="hub-checked-line">Последняя проверка: {relativeTime(hub.checkedAt)}</div>
          ) : null}
        </div>

        <div className="hub-auto-settings">
          <div className="inline-setting">
            <div>
              <strong>Автоматически обновлять хаб</strong>
              <span>Скачивать и применять обновления ядра в фоне с перезапуском приложения</span>
            </div>
            <Switch
              checked={state.config.autoUpdateHub}
              label="Автоматически обновлять хаб"
              onChange={(next) => void onSaveConfig({ autoUpdateHub: next }, true)}
              disabled={checking}
            />
          </div>
          <div className="inline-setting">
            <div>
              <strong>Автоматически обновлять модули</strong>
              <span>Программы и неактивные твики/драйверы обновляются автоматически. Активные твики и драйверы — только вручную, чтобы не менять систему без вашего участия.</span>
            </div>
            <Switch
              checked={state.config.autoUpdateModules}
              label="Автоматически обновлять модули"
              onChange={(next) => void onSaveConfig({ autoUpdateModules: next }, true)}
            />
          </div>
        </div>
      </section>

      <SectionHeading
        title="Обновления модулей"
        subtitle={
          moduleUpdates.length > 0
            ? `Доступно ${moduleUpdates.length} ${pluralUpdates(moduleUpdates.length)}. Применённые твики и драйверы после обновления нужно применить заново.`
            : "Здесь появятся новые версии установленных модулей."
        }
        action={
          moduleUpdates.length > 0 ? (
            <button type="button" className="btn btn-secondary btn-small" onClick={() => void runUpdateAll()} disabled={updatingAll || updatingId !== null}>
              {updatingAll ? <Spinner size={14} /> : <Download size={15} />}
              {updatingAll ? "Обновляем…" : "Обновить все"}
            </button>
          ) : undefined
        }
      />

      {moduleUpdates.length === 0 ? (
        <div className="card module-updates-empty">
          <EmptyState
            compact
            icon={githubConfigured ? "check-circle" : "github"}
            title={githubConfigured ? "Все модули актуальны" : "GitHub ещё не подключён"}
            text={
              githubConfigured
                ? `Новых версий установленных модулей нет. Последняя проверка: ${relativeTime(state.lastUpdateCheck)}.`
                : "Укажите репозиторий каталога и репозитории модулей, чтобы хаб мог проверять их релизы. Встроенные демо-модули не требуют обновлений."
            }
            action={
              !githubConfigured ? (
                <button type="button" className="btn btn-secondary btn-small" onClick={() => onNavigate({ name: "settings" })}>
                  Настроить GitHub
                </button>
              ) : !state.config.autoCheckUpdates ? (
                <button type="button" className="btn btn-secondary btn-small" onClick={onCheckUpdates} disabled={checking}>
                  <RefreshCw size={14} />
                  Проверить сейчас
                </button>
              ) : undefined
            }
          />
        </div>
      ) : (
        <div className="module-updates-list">
          {moduleUpdates.map((module) => (
            <div key={module.id} className="card update-row">
              <IconTile icon={module.icon} accent={module.accent} size="md" />
              <div className="update-row-copy">
                <strong>{module.name}</strong>
                <span>
                  Установлена v{module.installedVersion} · доступна v{module.latestVersion}
                </span>
              </div>
              <span className="badge-soft badge-lime">v{module.latestVersion}</span>
              <button
                type="button"
                className="btn btn-primary btn-small"
                onClick={() => void runUpdate(module)}
                disabled={updatingId !== null || updatingAll || busyModuleId === module.id}
              >
                {updatingId === module.id || busyModuleId === module.id ? <Spinner size={14} /> : <Download size={15} />}
                {updatingId === module.id ? "Обновляем…" : "Обновить"}
              </button>
            </div>
          ))}
        </div>
      )}

      {hub.state === "available" && !githubConfigured ? (
        <p className="updates-footnote">
          <TriangleAlert size={14} /> Проверьте настройки GitHub — без репозитория каталога модули не смогут узнавать о новых версиях.
        </p>
      ) : null}
    </div>
  );
}

function pluralUpdates(count: number): string {
  const mod10 = count % 10;
  const mod100 = count % 100;
  if (mod10 === 1 && mod100 !== 11) return "обновление";
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return "обновления";
  return "обновлений";
}
