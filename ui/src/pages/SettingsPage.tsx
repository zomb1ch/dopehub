import { useEffect, useRef, useState } from "react";
import type { BootstrapState, ConfigPatch, ConfigView } from "../types";
import { errorMessage, invoke, normalizeError } from "../api";
import {
  BookOpen,
  BrandMark,
  Check,
  ChevronDown,
  ExternalLink,
  Eye,
  EyeOff,
  FolderOpen,
  GithubMark,
  Icon,
  RefreshCw,
  Save,
  TriangleAlert,
} from "../icons";
import { Notice, SectionHeading, Spinner, Switch } from "../components/ui";
import { formatDateTime, relativeTime } from "../utils";

type ToastFn = (level: "info" | "success" | "warning" | "error", title: string, body?: string) => void;
type AutoKey = "autoCheckUpdates" | "autoUpdateModules" | "autoUpdateHub" | "checkIntervalHours" | "runtimeIdleMinutes";

const INTERVAL_OPTIONS = [1, 3, 6, 12, 24, 48];
const IDLE_OPTIONS: Array<{ value: number; label: string }> = [
  { value: 1, label: "Через 1 минуту" },
  { value: 5, label: "Через 5 минут" },
  { value: 10, label: "Через 10 минут" },
  { value: 30, label: "Через 30 минут" },
  { value: 60, label: "Через 1 час" },
  { value: 0, label: "Не останавливать" },
];

export function SettingsPage({
  state,
  catalogBusy,
  onSaveConfig,
  onRefreshCatalog,
  onOpenExternal,
  pushToast,
}: {
  state: BootstrapState;
  catalogBusy: boolean;
  onSaveConfig: (patch: ConfigPatch, silent?: boolean) => Promise<boolean>;
  onRefreshCatalog: () => Promise<boolean>;
  onOpenExternal: (url: string) => void;
  pushToast: ToastFn;
}) {
  const config = state.config;
  const [hubRepo, setHubRepo] = useState(config.hubRepo);
  const [catalogRepo, setCatalogRepo] = useState(config.catalogRepo);
  const [catalogBranch, setCatalogBranch] = useState(config.catalogBranch || "main");
  const [token, setToken] = useState("");
  const [tokenVisible, setTokenVisible] = useState(false);
  const [dirty, setDirty] = useState(false);
  const dirtyRef = useRef(false);
  const [savingGithub, setSavingGithub] = useState(false);
  const [pending, setPending] = useState<Partial<Record<AutoKey, boolean | number>>>({});

  useEffect(() => {
    if (!dirtyRef.current) {
      setHubRepo(config.hubRepo);
      setCatalogRepo(config.catalogRepo);
      setCatalogBranch(config.catalogBranch || "main");
    }
  }, [config.hubRepo, config.catalogRepo, config.catalogBranch]);

  useEffect(() => {
    setPending({});
  }, [config.autoCheckUpdates, config.autoUpdateModules, config.autoUpdateHub, config.checkIntervalHours, config.runtimeIdleMinutes]);

  const markDirty = () => {
    dirtyRef.current = true;
    setDirty(true);
  };

  const saveGithub = async (thenRefreshCatalog: boolean) => {
    if (savingGithub) return;
    setSavingGithub(true);
    const patch: ConfigPatch = {
      hubRepo: hubRepo.trim(),
      catalogRepo: catalogRepo.trim(),
      catalogBranch: catalogBranch.trim() || "main",
    };
    if (token.trim()) patch.githubToken = token.trim();
    const ok = await onSaveConfig(patch);
    setSavingGithub(false);
    if (ok) {
      dirtyRef.current = false;
      setDirty(false);
      setToken("");
      if (thenRefreshCatalog && catalogRepo.trim()) {
        await onRefreshCatalog();
      }
    }
  };

  const clearSavedToken = async () => {
    if (token) {
      setToken("");
      return;
    }
    const ok = await onSaveConfig({ githubToken: "" });
    if (ok) setToken("");
  };

  const valueFor = <K extends AutoKey>(key: K): ConfigView[K] => {
    const current = pending[key];
    return (current !== undefined ? current : config[key]) as ConfigView[K];
  };

  const saveAuto = async (patch: ConfigPatch) => {
    const key = Object.keys(patch)[0] as AutoKey;
    const value = patch[key] as boolean | number;
    setPending((current) => ({ ...current, [key]: value }));
    const ok = await onSaveConfig(patch, true);
    if (!ok) {
      setPending((current) => {
        const next = { ...current };
        delete next[key];
        return next;
      });
    }
  };

  const openGuide = async () => {
    try {
      await invoke("openGuide");
    } catch (error) {
      pushToast("error", "Не удалось открыть руководство", normalizeError(errorMessage(error)));
    }
  };

  const openDataFolder = async () => {
    try {
      await invoke("openDataFolder");
    } catch (error) {
      pushToast("error", "Не удалось открыть папку данных", normalizeError(errorMessage(error)));
    }
  };

  const openLogsFolder = async () => {
    try {
      await invoke("openLogsFolder");
    } catch (error) {
      pushToast("error", "Не удалось открыть журналы", normalizeError(errorMessage(error)));
    }
  };

  const intervalOptions = INTERVAL_OPTIONS.includes(config.checkIntervalHours)
    ? INTERVAL_OPTIONS
    : [...INTERVAL_OPTIONS, config.checkIntervalHours].sort((a, b) => a - b);
  const idleOptions = IDLE_OPTIONS.some((option) => option.value === config.runtimeIdleMinutes)
    ? IDLE_OPTIONS
    : [...IDLE_OPTIONS, { value: config.runtimeIdleMinutes, label: `${config.runtimeIdleMinutes} мин` }];
  const githubConfigured = Boolean(config.hubRepo || config.catalogRepo);

  return (
    <div className="page settings-page">
      <div className="page-head">
        <div>
          <span className="eyebrow">Конфигурация</span>
          <h1>Настройки</h1>
          <p className="page-subtitle">GitHub, автообновления и поведение ядра. Всё хранится локально на этом компьютере.</p>
        </div>
      </div>

      <div className="settings-layout">
        <div className="settings-main">
          <section className="card settings-section">
            <div className="settings-section-head">
              <div className="settings-section-icon">
                <GithubMark size={20} />
              </div>
              <div>
                <h2>GitHub</h2>
                <p>Публичные репозитории, из релизов которых обновляются хаб, каталог и модули.</p>
              </div>
              {dirty ? <span className="unsaved-chip">Есть несохранённые изменения</span> : null}
            </div>

            <div className="form-stack">
              <label className="form-field">
                <span className="form-label">Репозиторий хаба</span>
                <input
                  className="input"
                  value={hubRepo}
                  onChange={(event) => {
                    setHubRepo(event.target.value);
                    markDirty();
                  }}
                  placeholder="например, your-name/dopehub"
                  spellCheck={false}
                  autoComplete="off"
                />
                <span className="form-hint">
                  Репозиторий с релизами самого DopeHub. В последнем релизе должны быть <code>DopeHub.exe</code> и{" "}
                  <code>SHA256SUMS.txt</code>.
                </span>
              </label>

              <div className="form-row-two">
                <label className="form-field">
                  <span className="form-label">Репозиторий каталога</span>
                  <input
                    className="input"
                    value={catalogRepo}
                    onChange={(event) => {
                      setCatalogRepo(event.target.value);
                      markDirty();
                    }}
                    placeholder="например, your-name/dopehub-catalog"
                    spellCheck={false}
                    autoComplete="off"
                  />
                  <span className="form-hint">
                    В корне ветки лежит <code>catalog.json</code> со списком ваших модулей.
                  </span>
                </label>
                <label className="form-field form-field-branch">
                  <span className="form-label">Ветка каталога</span>
                  <input
                    className="input"
                    value={catalogBranch}
                    onChange={(event) => {
                      setCatalogBranch(event.target.value);
                      markDirty();
                    }}
                    placeholder="main"
                    spellCheck={false}
                    autoComplete="off"
                  />
                  <span className="form-hint">Обычно <code>main</code>.</span>
                </label>
              </div>

              <label className="form-field">
                <span className="form-label">GitHub token <em>необязательно</em></span>
                <div className="input-affix-wrap">
                  <input
                    className="input"
                    type={tokenVisible ? "text" : "password"}
                    value={token}
                    onChange={(event) => setToken(event.target.value)}
                    placeholder={state.githubTokenSet ? "Токен сохранён — введите новый, чтобы заменить" : "Нужен только для приватных репозиториев и повышенного лимита запросов"}
                    spellCheck={false}
                    autoComplete="off"
                  />
                  <button
                    type="button"
                    className="input-affix-button"
                    aria-label={tokenVisible ? "Скрыть токен" : "Показать токен"}
                    onClick={() => setTokenVisible((value) => !value)}
                  >
                    {tokenVisible ? <EyeOff size={16} /> : <Eye size={16} />}
                  </button>
                </div>
                <span className="form-hint">
                  Токен хранится в <code>config.json</code> в папке данных в открытом виде и никогда не показывается в интерфейсе
                  после сохранения. Для публичных репозиториев можно оставить поле пустым.
                </span>
              </label>
              {state.githubTokenSet || token ? (
                <div className="token-actions">
                  {state.githubTokenSet ? <span className="token-saved"><Check size={13} /> Токен сохранён</span> : null}
                  <button type="button" className="text-link" onClick={() => void clearSavedToken()}>
                    {token ? "Очистить поле" : "Удалить сохранённый токен"}
                  </button>
                </div>
              ) : null}
            </div>

            <div className="settings-section-foot">
              <div className="settings-connection-state">
                <span className={`connection-dot ${githubConfigured ? "is-online" : "is-local"}`} />
                <span>
                  {state.catalog.source === "github"
                    ? `Каталог синхронизирован ${relativeTime(state.catalog.fetchedAt)}`
                    : state.catalog.source === "cache"
                      ? `Каталог из кэша · ${relativeTime(state.catalog.fetchedAt)}`
                      : githubConfigured
                        ? "Каталог ещё не загружен из GitHub"
                        : "GitHub не подключён — работают встроенные модули"}
                </span>
              </div>
              <div className="settings-section-actions">
                <button
                  type="button"
                  className="btn btn-secondary btn-small"
                  onClick={() => void saveGithub(true)}
                  disabled={savingGithub || catalogBusy}
                  title="Сохранить настройки и загрузить catalog.json из GitHub"
                >
                  {catalogBusy ? <Spinner size={14} /> : <RefreshCw size={14} />}
                  Сохранить и обновить каталог
                </button>
                <button
                  type="button"
                  className="btn btn-primary btn-small"
                  onClick={() => void saveGithub(false)}
                  disabled={savingGithub}
                >
                  {savingGithub ? <Spinner size={14} /> : <Save size={14} />}
                  Сохранить
                </button>
              </div>
            </div>
          </section>

          <section className="card settings-section">
            <div className="settings-section-head">
              <div className="settings-section-icon">
                <Icon name="refresh" size={20} />
              </div>
              <div>
                <h2>Обновления</h2>
                <p>Как часто проверять GitHub и что делать с найденными версиями. Изменения применяются сразу.</p>
              </div>
            </div>
            <div className="setting-rows">
              <div className="setting-row">
                <div className="setting-copy">
                  <strong>Проверять обновления автоматически</strong>
                  <span>Фоновая проверка запускается через несколько секунд после старта и не задерживает открытие окна.</span>
                </div>
                <Switch
                  checked={Boolean(valueFor("autoCheckUpdates"))}
                  label="Проверять обновления автоматически"
                  onChange={(next) => void saveAuto({ autoCheckUpdates: next })}
                />
              </div>
              <div className="setting-row">
                <div className="setting-copy">
                  <strong>Интервал фоновой проверки</strong>
                  <span>Как часто повторять проверку, пока приложение открыто.</span>
                </div>
                <div className="select-wrap compact-select">
                  <select
                    value={Number(valueFor("checkIntervalHours"))}
                    disabled={!Boolean(valueFor("autoCheckUpdates"))}
                    aria-label="Интервал проверки обновлений"
                    onChange={(event) => void saveAuto({ checkIntervalHours: Number(event.target.value) })}
                  >
                    {intervalOptions.map((hours) => (
                      <option key={hours} value={hours}>
                        {hours === 1 ? "Каждый час" : `Каждые ${hours} ${hours < 5 ? "часа" : "часов"}`}
                      </option>
                    ))}
                  </select>
                  <ChevronDown size={15} />
                </div>
              </div>
              <div className="setting-row">
                <div className="setting-copy">
                  <strong>Автоматически обновлять модули</strong>
                  <span>При проверке новые версии установленных модулей скачиваются и ставятся сразу, сохраняя настройки и данные.</span>
                </div>
                <Switch
                  checked={Boolean(valueFor("autoUpdateModules"))}
                  label="Автоматически обновлять модули"
                  onChange={(next) => void saveAuto({ autoUpdateModules: next })}
                />
              </div>
              <div className="setting-row">
                <div className="setting-copy">
                  <strong>Автоматически обновлять хаб</strong>
                  <span>Загружать и устанавливать новые версии DopeHub с перезапуском. Если выключено — хаб предложит обновление в центре обновлений.</span>
                </div>
                <Switch
                  checked={Boolean(valueFor("autoUpdateHub"))}
                  label="Автоматически обновлять хаб"
                  onChange={(next) => void saveAuto({ autoUpdateHub: next })}
                />
              </div>
            </div>
          </section>

          <section className="card settings-section">
            <div className="settings-section-head">
              <div className="settings-section-icon">
                <Icon name="zap" size={20} />
              </div>
              <div>
                <h2>Производительность</h2>
                <p>Модули запускаются лениво — при первом открытии панели или выполнении действия.</p>
              </div>
            </div>
            <div className="setting-rows">
              <div className="setting-row">
                <div className="setting-copy">
                  <strong>Останавливать модули после простоя</strong>
                  <span>Неактивные процессы закрываются и освобождают память. При следующем обращении модуль запустится снова.</span>
                </div>
                <div className="select-wrap compact-select">
                  <select
                    value={Number(valueFor("runtimeIdleMinutes"))}
                    aria-label="Тайм-аут простоя модулей"
                    onChange={(event) => void saveAuto({ runtimeIdleMinutes: Number(event.target.value) })}
                  >
                    {idleOptions.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                  <ChevronDown size={15} />
                </div>
              </div>
            </div>
            <div className="perf-facts">
              <div>
                <Spinner size={14} />
                <span>Ленивый запуск</span>
              </div>
              <div>
                <Check size={14} />
                <span>Интерфейс встроен в бинарник</span>
              </div>
              <div>
                <Check size={14} />
                <span>Без Electron и фоновых служб</span>
              </div>
            </div>
          </section>
        </div>

        <aside className="settings-side">
          <section className="card side-card">
            <h3><FolderOpen size={17} /> Данные и журналы</h3>
            <div className="path-block">
              <span>Папка данных</span>
              <code title={state.app.dataDir}>{state.app.dataDir}</code>
            </div>
            <div className="side-card-buttons">
              <button type="button" className="btn btn-small btn-secondary" onClick={() => void openDataFolder()}>
                <FolderOpen size={14} />
                Открыть данные
              </button>
              <button type="button" className="btn btn-small btn-secondary" onClick={() => void openLogsFolder()}>
                <Icon name="file-text" size={14} />
                Журналы
              </button>
            </div>
            <p className="side-note">
              Настройки модулей, их данные и журналы лежат отдельно от установленных пакетов, поэтому переживают обновления.
            </p>
          </section>

          <section className="card side-card dev-side-card">
            <h3><Icon name="code" size={17} /> Разработчикам</h3>
            <p>
              Подробное руководство: манифест, протокол JSON-RPC, настройки, панель, упаковка <code>.dhmod</code> и публикация
              релиза на GitHub.
            </p>
            <button type="button" className="btn btn-primary btn-small" onClick={() => void openGuide()}>
              <BookOpen size={15} />
              Открыть руководство
            </button>
            <button
              type="button"
              className="btn btn-secondary btn-small"
              onClick={() => onOpenExternal(`https://github.com/${config.hubRepo}/blob/main/templates/module-template/README.md`)}
              disabled={!config.hubRepo}
              title={!config.hubRepo ? "Сначала укажите репозиторий хаба" : "Открыть шаблон модуля на GitHub"}
            >
              <GithubMark size={15} />
              Шаблон модуля
              <ExternalLink size={13} />
            </button>
            {!config.hubRepo ? <p className="side-note">Шаблон откроется после указания репозитория хаба.</p> : null}
          </section>

          <section className="card side-card about-card">
            <div className="about-card-head">
              <BrandMark size={34} />
              <div>
                <h3>DopeHub <span>{state.app.version}</span></h3>
                <p>Лёгкий модульный хаб</p>
              </div>
            </div>
            <dl className="about-list">
              <div>
                <dt>Ядро</dt>
                <dd>Rust · WebView2</dd>
              </div>
              <div>
                <dt>Платформа</dt>
                <dd>{state.app.platform}</dd>
              </div>
              <div>
                <dt>Старт ядра</dt>
                <dd>{state.app.startupMs} мс</dd>
              </div>
              <div>
                <dt>Последняя проверка</dt>
                <dd>{formatDateTime(state.lastUpdateCheck)}</dd>
              </div>
              <div>
                <dt>Лицензия</dt>
                <dd>MIT</dd>
              </div>
            </dl>
          </section>
        </aside>
      </div>
    </div>
  );
}
