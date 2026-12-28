import { useState } from "react";
import type { BootstrapState, ModuleView } from "../types";
import { errorMessage, invoke, normalizeError } from "../api";
import { ArrowLeft, Download, ExternalLink, FolderOpen, Icon, Play, Square, Trash2 } from "../icons";
import { EmptyState, ExpandableText, IconTile, KindChip, Notice, Spinner, StatusPill, Switch } from "../components/ui";
import { KIND_DESCRIPTION, KIND_LABEL, relativeTime, statusLabel } from "../utils";

type ToastFn = (level: "info" | "success" | "warning" | "error", title: string, body?: string) => void;

export function ModuleDetailPage({
  module,
  state,
  busy,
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
  onBack: () => void;
  onToggle: (module: ModuleView, enabled: boolean) => void;
  onUpdate: (module: ModuleView) => void;
  onUninstall: (module: ModuleView) => void;
  onInstall: (module: ModuleView) => void;
  pushToast: ToastFn;
}) {
  const [runtimeBusy, setRuntimeBusy] = useState(false);
  const installed = module.installed;
  const running = module.kind === "program" && module.status === "running";

  const launch = async () => {
    if (runtimeBusy) return;
    setRuntimeBusy(true);
    try {
      const message = await invoke<string>("startModule", { id: module.id });
      pushToast("success", "Программа запущена", message);
    } catch (error) {
      pushToast("error", "Не удалось запустить программу", normalizeError(errorMessage(error)));
    } finally {
      setRuntimeBusy(false);
    }
  };

  const stop = async () => {
    if (runtimeBusy) return;
    setRuntimeBusy(true);
    try {
      const message = await invoke<string>("stopModule", { id: module.id });
      pushToast("success", "Программа остановлена", message);
    } catch (error) {
      pushToast("error", "Не удалось остановить программу", normalizeError(errorMessage(error)));
    } finally {
      setRuntimeBusy(false);
    }
  };

  const openTool = async (cmd: string) => {
    try {
      await invoke(cmd, { id: module.id });
    } catch (error) {
      pushToast("error", "Не удалось открыть", normalizeError(errorMessage(error)));
    }
  };

  const openRepo = async () => {
    const url = module.homepage || (module.repo ? `https://github.com/${module.repo}` : "");
    if (!url) return;
    try {
      await invoke("openExternal", { url });
    } catch (error) {
      pushToast("error", "Не удалось открыть ссылку", normalizeError(errorMessage(error)));
    }
  };

  const primaryToggleLabel =
    module.kind === "tweak"
      ? module.enabled
        ? "Отменить изменения"
        : "Применить твик"
      : module.enabled
        ? "Удалить драйвер"
        : "Установить драйвер";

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
              <KindChip kind={module.kind} />
              <StatusPill module={module} />
              {module.elevated ? <span className="badge-soft badge-amber">требует UAC</span> : null}
              {module.category ? <span className="category-chip">{module.category}</span> : null}
            </div>
            <h1>{module.name}</h1>
            <p className="module-hero-summary">{module.summary || "Описание модуля пока не заполнено."}</p>
            <div className="module-meta-line">
              {module.author ? <span>Автор: {module.author}</span> : null}
              {module.installedVersion ? <span>Версия {module.installedVersion}</span> : null}
              {module.installedAt ? <span>Установлен {relativeTime(module.installedAt)}</span> : null}
              {module.repo ? (
                <button type="button" className="meta-link" onClick={() => void openRepo()} title="Открыть репозиторий в браузере">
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
                <span>Метки возможностей:</span>
                {module.permissions.map((permission) => (
                  <code key={permission}>{permission}</code>
                ))}
                <span className="permissions-note" title="Это информационные метки из манифеста. Модуль — внешняя программа, поэтому реальные ограничения задаёт только сама программа и права Windows.">
                  <Icon name="info" size={13} />
                </span>
              </div>
            ) : null}
          </div>
        </div>
        <div className="module-hero-side">
          {installed ? (
            <>
              {module.kind === "program" ? (
                <div className="hero-switch-box">
                  <div>
                    <span className="hero-switch-label">{module.enabled ? "Программа включена" : "Программа отключена"}</span>
                    <span className="hero-switch-hint">{module.enabled ? "Можно запускать из хаба" : "Запуск заблокирован до включения"}</span>
                  </div>
                  <Switch
                    checked={module.enabled}
                    busy={busy}
                    disabled={!module.compatible}
                    label={module.enabled ? "Отключить программу" : "Включить программу"}
                    onChange={(next) => onToggle(module, next)}
                  />
                </div>
              ) : (
                <div className="hero-switch-box hero-action-box">
                  <div>
                    <span className="hero-switch-label">
                      {module.kind === "tweak" ? (module.enabled ? "Твик применён" : "Твик не применён") : module.enabled ? "Драйвер установлен" : "Драйвер не установлен"}
                    </span>
                    <span className="hero-switch-hint">
                      {module.kind === "tweak"
                        ? module.enabled
                          ? "Windows изменена; изменение можно отменить"
                          : "Изменения Windows не затронуты"
                        : module.enabled
                          ? "Драйвер зарегистрирован в системе"
                          : "Файлы модуля готовы, драйвер ещё не установлен"}
                    </span>
                  </div>
                  {module.elevated ? (
                    <span className="uac-chip" title="Windows запросит подтверждение администратора (UAC)">
                      <Icon name="shield" size={13} />
                      UAC
                    </span>
                  ) : null}
                </div>
              )}
              <div className="hero-side-actions">
                {module.kind !== "program" ? (
                  <button
                    type="button"
                    className={`btn btn-small ${module.enabled ? "btn-secondary" : "btn-primary"}`}
                    onClick={() => onToggle(module, !module.enabled)}
                    disabled={busy || !module.compatible}
                  >
                    {busy ? <Spinner size={14} /> : <Icon name={module.kind === "tweak" ? (module.enabled ? "rotate-ccw" : "sparkles") : module.enabled ? "trash-2" : "download"} size={15} />}
                    {busy ? (module.kind === "driver" ? "Выполняется…" : "Выполняется…") : primaryToggleLabel}
                  </button>
                ) : null}
                <button type="button" className="btn btn-ghost-danger btn-small" onClick={() => onUninstall(module)} disabled={busy || runtimeBusy}>
                  <Trash2 size={15} />
                  Удалить модуль
                </button>
              </div>
            </>
          ) : (
            <div className="hero-install-box">
              <span className="hero-switch-label">Модуль не установлен</span>
              <span className="hero-switch-hint">
                {module.source === "bundled" ? "Встроенный демо-пакет — установится сразу" : module.repo ? `Будет скачан из GitHub: ${module.repo}` : "Установите модуль из GitHub по ссылке owner/repo"}
              </span>
              <button type="button" className="btn btn-primary" onClick={() => onInstall(module)} disabled={busy}>
                {busy ? <Spinner size={15} /> : <Download size={16} />}
                Установить модуль
              </button>
            </div>
          )}
        </div>
      </section>

      {!module.compatible && installed ? (
        <Notice tone="danger" title="Модуль требует более новую версию DopeHub">
          Обновите хаб до совместимой версии. Текущая версия — {state.app.version}.
        </Notice>
      ) : null}

      {module.updateAvailable && installed ? (
        <div className="update-callout">
          <div className="update-callout-icon">
            <Icon name="sparkles" size={18} />
          </div>
          <div className="update-callout-copy">
            <strong>Доступна новая версия {module.latestVersion}</strong>
            <span>
              Установлена {module.installedVersion}.{" "}
              {module.kind === "program"
                ? "Если программа запущена, она будет остановлена перед заменой файлов."
                : module.enabled
                  ? "Перед обновлением хаб отменит текущую версию, после чего её нужно будет применить заново."
                  : "Файлы будут заменены; состояние «не применён» сохранится."}
            </span>
          </div>
          <button type="button" className="btn btn-primary btn-small" onClick={() => onUpdate(module)} disabled={busy || runtimeBusy}>
            {busy ? <Spinner size={14} /> : <Download size={15} />}
            Обновить
          </button>
        </div>
      ) : null}

      {!installed ? (
        <EmptyState
          icon={module.icon || "package"}
          title="Модуль ещё не установлен"
          text={`${KIND_DESCRIPTION[module.kind]}. После установки файлы модуля появятся в отдельной папке. ${
            module.kind === "program"
              ? "Запуск выполняется кнопкой и открывает собственное окно программы."
              : module.kind === "tweak"
                ? "Изменения Windows произойдут только после нажатия «Применить твик»."
                : "Драйвер будет зарегистрирован в Windows только после нажатия «Установить драйвер»."
          }`}
          action={
            <button type="button" className="btn btn-primary" onClick={() => onInstall(module)} disabled={busy}>
              {busy ? <Spinner size={15} /> : <Download size={16} />}
              Установить модуль
            </button>
          }
        />
      ) : !module.compatible ? null : (
        <>
          {module.lastError ? (
            <Notice
              tone="danger"
              title="Последняя операция завершилась с ошибкой"
              action={
                <button type="button" className="btn btn-small btn-secondary" onClick={() => void openTool("openModuleLog")}>
                  Журнал
                </button>
              }
            >
              {module.lastError}
            </Notice>
          ) : null}

          {module.kind === "program" ? (
            <div className={`runtime-strip runtime-${running ? "running" : module.enabled ? "idle" : "disabled"}`}>
              <div className="runtime-main">
                <span className={`runtime-pulse runtime-pulse-${running ? "running" : module.enabled ? "idle" : "disabled"}`} />
                <div className="runtime-copy">
                  <strong>
                    {running
                      ? "Программа запущена"
                      : !module.enabled
                        ? "Программа отключена"
                        : module.status === "error"
                          ? "Программа не запущена"
                          : "Программа готова к запуску"}
                  </strong>
                  <span>
                    {running
                      ? `PID ${module.runtime.pid ?? "—"}${module.runtime.startedAt ? ` · запущена ${relativeTime(module.runtime.startedAt)}` : ""}`
                      : module.enabled
                        ? "Откроется в собственном окне и продолжит работать независимо от хаба"
                        : "Включите программу переключателем выше, чтобы разрешить запуск"}
                  </span>
                </div>
              </div>
              <div className="runtime-actions">
                <button type="button" className="btn btn-small btn-ghost" onClick={() => void openTool("openModuleLog")}>
                  <Icon name="file-text" size={14} />
                  Журнал
                </button>
                {running ? (
                  <button type="button" className="btn btn-small btn-secondary" onClick={() => void stop()} disabled={runtimeBusy}>
                    {runtimeBusy ? <Spinner size={14} /> : <Square size={13} />}
                    Остановить
                  </button>
                ) : (
                  <button type="button" className="btn btn-small btn-primary" onClick={() => void launch()} disabled={runtimeBusy || !module.enabled || !module.compatible}>
                    {runtimeBusy ? <Spinner size={14} /> : <Play size={14} />}
                    {module.status === "error" ? "Запустить снова" : "Запустить"}
                  </button>
                )}
              </div>
            </div>
          ) : (
            <div className="runtime-strip">
              <div className="runtime-main">
                <span className={`runtime-pulse ${module.enabled ? "runtime-pulse-running" : "runtime-pulse-idle"}`} />
                <div className="runtime-copy">
                  <strong>{statusLabel(module)}</strong>
                  <span>
                    {module.kind === "tweak"
                      ? "Изменения Windows применяются и отменяются командами модуля. Настройки скриптов находятся в самом модуле."
                      : "Установка и удаление драйвера выполняются командами модуля от имени администратора. Windows может показать UAC."}
                  </span>
                </div>
              </div>
              <div className="runtime-actions">
                <button type="button" className="btn btn-small btn-ghost" onClick={() => void openTool("openModuleLog")}>
                  <Icon name="file-text" size={14} />
                  Журнал
                </button>
              </div>
            </div>
          )}

          <div className="detail-grid">
            <section className="card detail-card">
              <h3>
                <Icon name="info" size={17} />
                Как работает модуль
              </h3>
              <ul className="detail-list">
                {module.kind === "program" ? (
                  <>
                    <li>Это отдельная программа: у неё собственное окно и собственные настройки, хаб не рисует их за неё.</li>
                    <li>DopeHub устанавливает и обновляет файлы, запускает процесс и может остановить его.</li>
                    <li>Закрытие окна сворачивает хаб в трей; даже полный выход не закрывает уже запущенные программы.</li>
                    <li>Права: {module.elevated ? "запуск с правами администратора (Windows покажет UAC)." : "обычные права пользователя."}</li>
                  </>
                ) : module.kind === "tweak" ? (
                  <>
                    <li>Твик — это скрипты кастомизации Windows. Команда <code>apply</code> применяет изменение, <code>revert</code> отменяет его.</li>
                    <li>Хаб не меняет Windows при установке: изменения происходят только по кнопке «Применить твик».</li>
                    <li>При удалении применённого твика хаб сначала запускает <code>revert</code> и только потом удаляет файлы.</li>
                    <li>Права: {module.elevated ? "команды выполняются с правами администратора (UAC)." : "обычные права пользователя, если скрипт не запрашивает больше."}</li>
                  </>
                ) : (
                  <>
                    <li>Драйвер устанавливается и удаляется командами модуля (<code>install</code> и <code>uninstall</code>).</li>
                    <li>При установке модуля драйвер ещё не регистрируется в системе — нажмите «Установить драйвер».</li>
                    <li>Перед обновлением установленный драйвер удаляется, после обновления его нужно установить заново.</li>
                    <li>Права: {module.elevated ? "команды выполняются с правами администратора (UAC)." : "команды модуля не требуют повышения прав."}</li>
                  </>
                )}
              </ul>
            </section>

            <section className="card detail-card">
              <h3>
                <Icon name="layers" size={17} />
                Сведения и файлы
              </h3>
              <dl className="info-list">
                <div>
                  <dt>Тип</dt>
                  <dd>{KIND_LABEL[module.kind]}</dd>
                </div>
                <div>
                  <dt>Версия</dt>
                  <dd>{module.installedVersion ?? "—"}</dd>
                </div>
                <div>
                  <dt>Повышение прав</dt>
                  <dd>{module.elevated ? "Требуется UAC" : "Не требуется"}</dd>
                </div>
                <div>
                  <dt>Источник</dt>
                  <dd>{module.repo || (module.source === "bundled" ? "встроенный пакет" : "локальный")}</dd>
                </div>
              </dl>
              <div className="detail-actions">
                <button type="button" className="btn btn-small btn-secondary" onClick={() => void openTool("openModuleLog")}>
                  <Icon name="file-text" size={14} />
                  Журнал
                </button>
                <button type="button" className="btn btn-small btn-secondary" onClick={() => void openTool("openModuleFolder")}>
                  <FolderOpen size={14} />
                  Папка модуля
                </button>
                <button type="button" className="btn btn-small btn-secondary" onClick={() => void openTool("openModuleData")}>
                  <FolderOpen size={14} />
                  Данные модуля
                </button>
                {module.repo ? (
                  <button type="button" className="btn btn-small btn-secondary" onClick={() => void openRepo()}>
                    <ExternalLink size={14} />
                    Репозиторий
                  </button>
                ) : null}
              </div>
            </section>
          </div>
        </>
      )}
    </div>
  );
}
