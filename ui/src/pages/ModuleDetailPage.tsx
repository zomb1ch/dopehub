import { useCallback, useEffect, useRef, useState } from "react";
import type { ActionDef, ActionResponse, BootstrapState, FieldDef, JsonValue, ModuleView, PanelData } from "../types";
import { errorMessage, invoke, normalizeError } from "../api";
import {
  ArrowLeft,
  Check,
  Download,
  ExternalLink,
  FolderOpen,
  Icon,
  Play,
  Plus,
  RotateCcw,
  Sparkles,
  Square,
  Trash2,
  TriangleAlert,
} from "../icons";
import {
  ConfirmModal,
  EmptyState,
  ExpandableText,
  FieldRow,
  IconTile,
  Modal,
  Notice,
  SettingControl,
  Spinner,
  StatusPill,
  Switch,
} from "../components/ui";
import { PanelBlocks } from "../components/PanelBlocks";
import { fieldDefault, relativeTime, validateFieldValue, valuesForFields } from "../utils";

type ToastFn = (level: "info" | "success" | "warning" | "error", title: string, body?: string) => void;

export function ModuleDetailPage({
  module,
  state,
  busy,
  panelNonce,
  onBack,
  onToggle,
  onUpdate,
  onUninstall,
  onInstall,
  pushToast,
}: {
  module: ModuleView;
  state: BootstrapState;
  busy: boolean;
  panelNonce: number;
  onBack: () => void;
  onToggle: (module: ModuleView, enabled: boolean) => void;
  onUpdate: (module: ModuleView) => void;
  onUninstall: (module: ModuleView) => void;
  onInstall: (module: ModuleView) => void;
  pushToast: ToastFn;
}) {
  const [tab, setTab] = useState<"panel" | "settings">("panel");
  const [panel, setPanel] = useState<PanelData | null>(null);
  const [panelError, setPanelError] = useState<string | null>(null);
  const [panelLoading, setPanelLoading] = useState(false);
  const [panelReload, setPanelReload] = useState(0);
  const [runtimeBusy, setRuntimeBusy] = useState(false);
  const [actionModal, setActionModal] = useState<ActionDef | null>(null);
  const [pendingConfirm, setPendingConfirm] = useState<ActionDef | null>(null);
  const [runningActionId, setRunningActionId] = useState<string | null>(null);
  const panelSeq = useRef(0);

  useEffect(() => {
    setTab("panel");
    setPanel(null);
    setPanelError(null);
    setActionModal(null);
    setPendingConfirm(null);
    setRunningActionId(null);
  }, [module.id]);

  const loadPanel = useCallback(async () => {
    const seq = ++panelSeq.current;
    if (!module.installed || !module.enabled || !module.compatible) {
      setPanel(null);
      setPanelError(null);
      setPanelLoading(false);
      return;
    }
    setPanelLoading(true);
    try {
      const data = await invoke<PanelData>("modulePanel", { id: module.id });
      if (seq === panelSeq.current) {
        setPanel(data);
        setPanelError(null);
      }
    } catch (error) {
      if (seq === panelSeq.current) {
        setPanelError(normalizeError(errorMessage(error)));
      }
    } finally {
      if (seq === panelSeq.current) setPanelLoading(false);
    }
  }, [module.id, module.installed, module.enabled, module.compatible]);

  useEffect(() => {
    void loadPanel();
  }, [loadPanel, module.installedVersion, panelNonce, panelReload]);

  // When the runtime crashes the backend pushes a refresh. Reload the panel so
  // the user does not keep looking at stale data.
  useEffect(() => {
    if (module.status === "error" && module.installed && module.enabled) {
      setPanelError((current) => current ?? module.runtime.lastError ?? "Процесс модуля завершился неожиданно.");
    }
  }, [module.status, module.runtime.lastError, module.installed, module.enabled]);

  const refreshPanel = () => {
    setPanelReload((value) => value + 1);
  };

  const runtimeCommand = async (operation: "start" | "stop") => {
    if (runtimeBusy) return;
    setRuntimeBusy(true);
    try {
      const message = await invoke<string>(operation === "start" ? "startModule" : "stopModule", { id: module.id });
      pushToast("success", operation === "start" ? "Модуль запущен" : "Модуль остановлен", message);
      if (operation === "stop") {
        setPanel(null);
        setPanelError(null);
      } else {
        setPanelError(null);
        refreshPanel();
      }
    } catch (error) {
      pushToast("error", "Не удалось изменить состояние модуля", normalizeError(errorMessage(error)));
    } finally {
      setRuntimeBusy(false);
    }
  };

  const openModuleLog = async () => {
    try {
      await invoke("openModuleLog", { id: module.id });
    } catch (error) {
      pushToast("error", "Не удалось открыть журнал", normalizeError(errorMessage(error)));
    }
  };

  const runAction = async (action: ActionDef, inputs: Record<string, JsonValue>) => {
    if (runningActionId) return;
    setRunningActionId(action.id);
    try {
      const response = await invoke<ActionResponse>("runModuleAction", {
        id: module.id,
        actionId: action.id,
        inputs,
      });
      if (response.panel) {
        setPanel(response.panel);
        setPanelError(null);
      }
      if (response.panelError) {
        setPanelError(response.panelError);
      }
      pushToast("success", action.label, response.message ?? "Готово");
      setActionModal(null);
      setPendingConfirm(null);
    } catch (error) {
      pushToast("error", "Действие не выполнено", normalizeError(errorMessage(error)));
    } finally {
      setRunningActionId(null);
    }
  };

  const handleAction = (action: ActionDef) => {
    if (runningActionId) return;
    if (action.inputs && action.inputs.length > 0) {
      setActionModal(action);
    } else if (action.confirm) {
      setPendingConfirm(action);
    } else {
      void runAction(action, {});
    }
  };

  const settingsCount = module.settingsSchema.length;
  const canLoadPanel = module.installed && module.enabled && module.compatible;
  const enabledLabel = module.enabled ? "Модуль включён" : "Модуль отключён";

  return (
    <div className="page module-detail-page">
      <button type="button" className="back-link" onClick={onBack}>
        <ArrowLeft size={16} />
        Все модули
      </button>

      <section className="module-hero card">
        <div className="module-hero-glow" aria-hidden="true" />
        <div className="module-hero-main">
          <IconTile icon={module.icon} accent={module.accent} size="xl" />
          <div className="module-hero-copy">
            <div className="module-hero-meta">
              <span className="category-chip">{module.category || "Модуль"}</span>
              <StatusPill module={module} />
              {module.installed && module.repo ? <span className="badge-soft badge-github">GitHub</span> : null}
              {module.installed && !module.repo ? <span className="badge-soft">встроенный</span> : null}
            </div>
            <h1>{module.name}</h1>
            <p className="module-hero-summary">{module.summary || "Описание модуля пока не заполнено."}</p>
            <div className="module-meta-line">
              {module.author ? <span>Автор: {module.author}</span> : null}
              {module.installedVersion ? <span>Установлена версия {module.installedVersion}</span> : null}
              {module.installedAt ? <span>Добавлен {relativeTime(module.installedAt)}</span> : null}
              {module.repo ? (
                <button
                  type="button"
                  className="meta-link"
                  onClick={() => void invoke("openExternal", { url: `https://github.com/${module.repo}` }).catch(() => undefined)}
                  title="Открыть репозиторий в браузере"
                >
                  {module.repo}
                  <ExternalLink size={13} />
                </button>
              ) : null}
            </div>
            {module.description ? (
              <div className="module-about">
                <ExpandableText text={module.description} lines={3} />
              </div>
            ) : null}
            {module.permissions.length > 0 ? (
              <div className="permissions-line">
                <span>Заявляет доступ:</span>
                {module.permissions.map((permission) => (
                  <code key={permission}>{permission}</code>
                ))}
                <span className="permissions-note" title="Модули DopeHub не изолированы в песочнице и выполняются с правами пользователя. Список permissions носит информационный характер.">
                  <Icon name="info" size={13} />
                </span>
              </div>
            ) : null}
          </div>
        </div>
        <div className="module-hero-side">
          {module.installed ? (
            <>
              <div className="hero-switch-box">
                <div>
                  <span className="hero-switch-label">{enabledLabel}</span>
                  <span className="hero-switch-hint">{module.enabled ? "Доступен для запуска" : "Не запускается и не обновляется автоматически"}</span>
                </div>
                <Switch
                  checked={module.enabled}
                  busy={busy}
                  disabled={!module.compatible}
                  label={module.enabled ? "Отключить модуль" : "Включить модуль"}
                  onChange={(next) => onToggle(module, next)}
                />
              </div>
              <div className="hero-side-actions">
                <button type="button" className="btn btn-ghost-danger btn-small" onClick={() => onUninstall(module)} disabled={busy}>
                  <Trash2 size={15} />
                  Удалить
                </button>
              </div>
            </>
          ) : (
            <div className="hero-install-box">
              <span className="hero-switch-label">Модуль не установлен</span>
              <span className="hero-switch-hint">
                {module.source === "bundled"
                  ? "Встроенный демо-пакет — установится мгновенно"
                  : module.repo
                    ? `Будет скачан из GitHub: ${module.repo}`
                    : "Установите модуль из GitHub по ссылке owner/repo"}
              </span>
              <button type="button" className="btn btn-primary" onClick={() => onInstall(module)} disabled={busy}>
                {busy ? <Spinner size={15} /> : <Download size={16} />}
                Установить модуль
              </button>
            </div>
          )}
        </div>
      </section>

      {!module.compatible && module.installed ? (
        <Notice tone="danger" title="Модуль требует более новую версию DopeHub">
          Обновите хаб до совместимой версии. Текущая версия — {state.app.version}.
        </Notice>
      ) : null}

      {module.updateAvailable && module.installed ? (
        <div className="update-callout">
          <div className="update-callout-icon">
            <Sparkles size={18} />
          </div>
          <div className="update-callout-copy">
            <strong>Доступна новая версия {module.latestVersion}</strong>
            <span>
              Установлена {module.installedVersion}. Настройки и данные модуля сохранятся при обновлении.
            </span>
          </div>
          <button type="button" className="btn btn-primary btn-small" onClick={() => onUpdate(module)} disabled={busy}>
            {busy ? <Spinner size={14} /> : <Download size={15} />}
            Обновить
          </button>
        </div>
      ) : null}

      {module.installed ? (
        <div className="tabs-row" role="tablist" aria-label="Разделы модуля">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "panel"}
            className={`tab-button ${tab === "panel" ? "is-active" : ""}`}
            onClick={() => setTab("panel")}
          >
            <Icon name="blocks" size={16} />
            Панель
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "settings"}
            className={`tab-button ${tab === "settings" ? "is-active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <Icon name="sliders" size={16} />
            Настройки
            {settingsCount > 0 ? <span className="tab-count">{settingsCount}</span> : null}
          </button>
        </div>
      ) : null}

      {!module.installed ? (
        <EmptyState
          icon="download"
          title="Модуль ещё не установлен"
          text="После установки здесь появятся его панель, быстрые действия и настройки. Код модуля попадёт в отдельную папку и не затронет остальные проекты."
          action={
            <button type="button" className="btn btn-primary" onClick={() => onInstall(module)} disabled={busy}>
              {busy ? <Spinner size={15} /> : <Download size={16} />}
              Установить модуль
            </button>
          }
        />
      ) : tab === "panel" ? (
        <div className="module-tab-content">
          {!module.compatible ? (
            <EmptyState icon="triangle-alert" title="Модуль несовместим с этой версией хаба" text="Обновите DopeHub, чтобы включить модуль." />
          ) : !module.enabled ? (
            <div className="card disabled-module-card">
              <div className="disabled-module-icon">
                <Icon name="power" size={26} />
              </div>
              <h3>Модуль отключён</h3>
              <p>
                Его процесс не запускается, панель и действия недоступны. Настройки и данные сохранены — включите модуль,
                чтобы вернуться к работе.
              </p>
              <button type="button" className="btn btn-primary" onClick={() => onToggle(module, true)} disabled={busy}>
                {busy ? <Spinner size={15} /> : <Play size={15} />}
                Включить модуль
              </button>
            </div>
          ) : (
            <>
              <RuntimeStrip
                module={module}
                busy={runtimeBusy}
                onStart={() => void runtimeCommand("start")}
                onStop={() => void runtimeCommand("stop")}
                onRefresh={refreshPanel}
                onOpenLog={() => void openModuleLog()}
              />

              {module.actions.length > 0 ? (
                <div className="module-actions-row">
                  {module.actions.map((action) => {
                    const style = action.style ?? "secondary";
                    const active = runningActionId === action.id;
                    return (
                      <button
                        key={action.id}
                        type="button"
                        className={`btn btn-action btn-${style === "primary" ? "primary" : style === "danger" ? "danger-soft" : "secondary"}`}
                        onClick={() => handleAction(action)}
                        disabled={runningActionId !== null}
                        title={action.description ?? action.label}
                      >
                        {active ? <Spinner size={15} /> : <Icon name={action.icon || (style === "primary" ? "plus" : "play")} size={16} />}
                        {action.label}
                      </button>
                    );
                  })}
                </div>
              ) : null}

              {panelError ? (
                <Notice
                  tone="danger"
                  title="Не удалось загрузить панель модуля"
                  action={
                    <div className="notice-actions">
                      <button type="button" className="btn btn-small btn-secondary" onClick={refreshPanel}>
                        <RotateCcw size={14} />
                        Повторить
                      </button>
                      <button type="button" className="btn btn-small btn-ghost" onClick={() => void openModuleLog()}>
                        Журнал
                      </button>
                    </div>
                  }
                >
                  {panelError}
                </Notice>
              ) : null}

              {panelLoading && !panel ? (
                <div className="panel-skeleton" aria-label="Загрузка панели модуля">
                  <div className="skeleton-stats">
                    <span />
                    <span />
                    <span />
                  </div>
                  <div className="skeleton-block" />
                </div>
              ) : panel && panel.blocks.length > 0 ? (
                <PanelBlocks blocks={panel.blocks} />
              ) : !panelError && !panelLoading ? (
                <div className="card panel-empty-card">
                  <Icon name="blocks" size={22} />
                  <p>Модуль пока не добавил виджеты на панель. Доступные действия — выше.</p>
                </div>
              ) : null}
            </>
          )}
        </div>
      ) : (
        <SettingsTab module={module} pushToast={pushToast} />
      )}

      {actionModal ? (
        <ActionFormModal
          action={actionModal}
          busy={runningActionId === actionModal.id}
          onClose={() => {
            if (!runningActionId) setActionModal(null);
          }}
          onSubmit={(values) => void runAction(actionModal, values)}
        />
      ) : null}

      {pendingConfirm ? (
        <ConfirmModal
          title={pendingConfirm.label}
          message={pendingConfirm.confirm || "Выполнить действие?"}
          confirmLabel={runningActionId ? "Выполняется…" : pendingConfirm.label}
          danger={pendingConfirm.style === "danger"}
          icon={pendingConfirm.icon || "help"}
          busy={runningActionId === pendingConfirm.id}
          onCancel={() => {
            if (!runningActionId) setPendingConfirm(null);
          }}
          onConfirm={() => void runAction(pendingConfirm, {})}
        />
      ) : null}
    </div>
  );
}

function RuntimeStrip({
  module,
  busy,
  onStart,
  onStop,
  onRefresh,
  onOpenLog,
}: {
  module: ModuleView;
  busy: boolean;
  onStart: () => void;
  onStop: () => void;
  onRefresh: () => void;
  onOpenLog: () => void;
}) {
  const status = module.status;
  const label =
    status === "running"
      ? "Процесс запущен"
      : status === "error"
        ? "Процесс завершился с ошибкой"
        : "Ожидает запуска";
  const hint =
    status === "running"
      ? `PID ${module.runtime.pid ?? "—"}${module.runtime.startedAt ? ` · запущен ${relativeTime(module.runtime.startedAt)}` : ""}`
      : status === "error"
        ? module.runtime.lastError ?? "Модуль не смог запуститься"
        : "Запустится при первом обращении к панели или действию";
  return (
    <div className={`runtime-strip runtime-${status}`}>
      <div className="runtime-main">
        <span className={`runtime-pulse runtime-pulse-${status}`} />
        <div className="runtime-copy">
          <strong>{label}</strong>
          <span title={hint}>{hint}</span>
        </div>
      </div>
      <div className="runtime-actions">
        <button type="button" className="btn btn-small btn-ghost" onClick={onOpenLog}>
          <Icon name="file-text" size={14} />
          Журнал
        </button>
        {status === "running" ? (
          <button type="button" className="btn btn-small btn-secondary" onClick={onStop} disabled={busy}>
            {busy ? <Spinner size={14} /> : <Square size={13} />}
            Остановить
          </button>
        ) : (
          <>
            {status === "error" ? (
              <button type="button" className="btn btn-small btn-ghost" onClick={onRefresh}>
                <RotateCcw size={14} />
                Обновить
              </button>
            ) : null}
            <button type="button" className="btn btn-small btn-secondary" onClick={onStart} disabled={busy}>
              {busy ? <Spinner size={14} /> : <Play size={14} />}
              {status === "error" ? "Запустить снова" : "Запустить"}
            </button>
          </>
        )}
      </div>
    </div>
  );
}

function ActionFormModal({
  action,
  busy,
  onClose,
  onSubmit,
}: {
  action: ActionDef;
  busy: boolean;
  onClose: () => void;
  onSubmit: (values: Record<string, JsonValue>) => void;
}) {
  const fields = action.inputs ?? [];
  const [values, setValues] = useState<Record<string, JsonValue>>(() => valuesForFields(fields));
  const [errors, setErrors] = useState<Record<string, string>>({});

  const submit = () => {
    const nextErrors: Record<string, string> = {};
    for (const field of fields) {
      const error = validateFieldValue(field, values[field.key]);
      if (error) nextErrors[field.key] = error;
    }
    setErrors(nextErrors);
    if (Object.keys(nextErrors).length > 0) return;
    onSubmit(values);
  };

  return (
    <Modal
      title={action.label}
      subtitle={action.description ?? undefined}
      icon={<div className="modal-head-brand"><Icon name={action.icon || "zap"} size={21} /></div>}
      onClose={onClose}
      busy={busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>
            Отмена
          </button>
          <button type="button" className={`btn ${action.style === "danger" ? "btn-danger" : "btn-primary"}`} onClick={submit} disabled={busy}>
            {busy ? <Spinner size={15} /> : <Icon name={action.icon || "check"} size={16} />}
            {busy ? "Выполняется…" : action.label}
          </button>
        </>
      }
    >
      {action.confirm ? <Notice tone="warning">{action.confirm}</Notice> : null}
      <div className="modal-form">
        {fields.map((field) => (
          <FieldRow key={field.key} field={field}>
            <SettingControl
              field={field}
              value={values[field.key]}
              disabled={busy}
              onChange={(value) => {
                setValues((current) => ({ ...current, [field.key]: value }));
                setErrors((current) => {
                  if (!current[field.key]) return current;
                  const next = { ...current };
                  delete next[field.key];
                  return next;
                });
              }}
            />
            {errors[field.key] ? <span className="field-error">{errors[field.key]}</span> : null}
          </FieldRow>
        ))}
      </div>
    </Modal>
  );
}

function SettingsTab({ module, pushToast }: { module: ModuleView; pushToast: ToastFn }) {
  const schema = module.settingsSchema;
  const [values, setValues] = useState<Record<string, JsonValue>>(() => valuesForFields(schema, module.settings));
  const [status, setStatus] = useState<"idle" | "saving" | "saved">("idle");
  const [resetOpen, setResetOpen] = useState(false);
  const [resetBusy, setResetBusy] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    setValues(valuesForFields(schema, module.settings));
    // Re-initialise only when the installed version changes; regular keystrokes
    // must not be overwritten by incoming state refreshes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [module.id, module.installedVersion]);

  useEffect(
    () => () => {
      if (timerRef.current) window.clearTimeout(timerRef.current);
    },
    [],
  );

  const markSaved = () => {
    setStatus("saved");
    if (timerRef.current) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setStatus("idle"), 2400);
  };

  const saveField = async (field: FieldDef, value: JsonValue) => {
    const saved = module.settings[field.key];
    if (JSON.stringify(saved ?? fieldDefault(field)) === JSON.stringify(value)) return;
    setValues((current) => ({ ...current, [field.key]: value }));
    setStatus("saving");
    try {
      await invoke<string>("saveModuleSetting", { id: module.id, key: field.key, value });
      markSaved();
    } catch (error) {
      pushToast("error", "Не удалось сохранить настройку", normalizeError(errorMessage(error)));
      setValues((current) => ({ ...current, [field.key]: saved ?? fieldDefault(field) }));
      setStatus("idle");
    }
  };

  const openLog = async () => {
    try {
      await invoke("openModuleLog", { id: module.id });
    } catch (error) {
      pushToast("error", "Не удалось открыть журнал", normalizeError(errorMessage(error)));
    }
  };
  const openData = async () => {
    try {
      await invoke("openModuleData", { id: module.id });
    } catch (error) {
      pushToast("error", "Не удалось открыть папку данных", normalizeError(errorMessage(error)));
    }
  };

  const confirmReset = async () => {
    setResetBusy(true);
    try {
      const message = await invoke<string>("resetModuleSettings", { id: module.id });
      setValues(valuesForFields(schema));
      setResetOpen(false);
      pushToast("success", "Настройки сброшены", message);
    } catch (error) {
      pushToast("error", "Не удалось сбросить настройки", normalizeError(errorMessage(error)));
    } finally {
      setResetBusy(false);
    }
  };

  return (
    <div className="module-tab-content">
      <section className="card settings-card">
        <div className="settings-card-head">
          <div>
            <h3>Настройки модуля</h3>
            <p>Изменения сохраняются автоматически и сразу передаются работающему модулю.</p>
          </div>
          <div className={`save-indicator save-${status}`} aria-live="polite">
            {status === "saving" ? (
              <>
                <Spinner size={14} />
                Сохранение…
              </>
            ) : status === "saved" ? (
              <>
                <Check size={14} />
                Сохранено
              </>
            ) : null}
          </div>
        </div>
        {schema.length === 0 ? (
          <EmptyState
            compact
            icon="sliders"
            title="Настроек пока нет"
            text="Разработчик модуля не добавил пользовательские параметры. Действия модуля доступны на вкладке «Панель»."
          />
        ) : (
          <div className="settings-fields">
            {schema.map((field) => (
              <FieldRow key={field.key} field={field}>
                <SettingControl
                  field={field}
                  value={values[field.key]}
                  onChange={(value) => setValues((current) => ({ ...current, [field.key]: value }))}
                  onCommit={(value) => void saveField(field, value)}
                />
              </FieldRow>
            ))}
          </div>
        )}
        <div className="settings-card-foot">
          <div className="settings-utility-buttons">
            <button type="button" className="btn btn-small btn-ghost" onClick={() => void openLog()}>
              <Icon name="file-text" size={15} />
              Журнал модуля
            </button>
            <button type="button" className="btn btn-small btn-ghost" onClick={() => void openData()}>
              <FolderOpen size={15} />
              Папка данных
            </button>
          </div>
          <button
            type="button"
            className="btn btn-small btn-ghost-danger"
            onClick={() => setResetOpen(true)}
            disabled={schema.length === 0}
          >
            <RotateCcw size={14} />
            Сбросить настройки
          </button>
        </div>
      </section>

      {resetOpen ? (
        <ConfirmModal
          title="Сбросить настройки модуля?"
          message={`Все параметры модуля «${module.name}» вернутся к значениям по умолчанию. Заметки и другие данные модуля останутся на месте.`}
          confirmLabel={resetBusy ? "Сбрасываем…" : "Сбросить"}
          icon="rotate-ccw"
          busy={resetBusy}
          onCancel={() => {
            if (!resetBusy) setResetOpen(false);
          }}
          onConfirm={() => void confirmReset()}
        />
      ) : null}
    </div>
  );
}
