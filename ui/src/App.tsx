import { useCallback, useEffect, useRef, useState } from "react";
import type { BootstrapState, ConfigPatch, ModuleView, Page, ToastItem, ToastLevel } from "./types";
import { errorMessage, invoke, normalizeError, onHubEvent } from "./api";
import { BrandMark, TriangleAlert } from "./icons";
import { ConfirmModal, Spinner, ToastHost } from "./components/ui";
import { TitleBar } from "./components/TitleBar";
import { Sidebar } from "./components/Sidebar";
import { OverviewPage } from "./pages/OverviewPage";
import { ModulesPage } from "./pages/ModulesPage";
import { ModuleDetailPage } from "./pages/ModuleDetailPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import { SettingsPage } from "./pages/SettingsPage";

const PAGE_TITLES: Record<Page["name"], string> = {
  overview: "Обзор",
  modules: "Модули",
  updates: "Обновления",
  settings: "Настройки",
  module: "Модуль",
};

interface ConfirmState {
  type: "uninstall" | "install";
  module: ModuleView;
}

function uninstallMessage(module: ModuleView): string {
  const tail = `${module.elevated ? " Windows может запросить права администратора (UAC)." : ""} Это действие нельзя отменить.`;
  if (module.kind === "program") {
    return `Программа «${module.name}» будет остановлена, если запущена. Файлы модуля, журнал и папка данных будут удалены.${tail}`;
  }
  if (module.kind === "tweak") {
    return `Твик «${module.name}» будет отменён, если применён, затем файлы модуля, журнал и папка данных будут удалены.${tail}`;
  }
  return `Драйвер «${module.name}» будет удалён из системы, если установлен, затем файлы модуля, журнал и папка данных будут удалены.${tail}`;
}

export default function App() {
  const [state, setState] = useState<BootstrapState | null>(null);
  const [loading, setLoading] = useState(true);
  const [bootError, setBootError] = useState<string | null>(null);
  const [page, setPage] = useState<Page>({ name: "overview" });
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [busyModuleId, setBusyModuleId] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [confirmBusy, setConfirmBusy] = useState(false);
  const [checkingLocal, setCheckingLocal] = useState(false);
  const [catalogBusy, setCatalogBusy] = useState(false);
  const [restarting, setRestarting] = useState(false);

  const toastSeq = useRef(0);
  const refreshTimer = useRef<number | null>(null);
  const restartingRef = useRef(false);
  const stateRef = useRef<BootstrapState | null>(null);
  const pageRef = useRef<Page>(page);
  const mainRef = useRef<HTMLElement>(null);

  useEffect(() => {
    stateRef.current = state;
  }, [state]);
  useEffect(() => {
    pageRef.current = page;
  }, [page]);

  const pushToast = useCallback((level: ToastLevel, title: string, body = "") => {
    const id = ++toastSeq.current;
    setToasts((current) => [...current.slice(-3), { id, level, title, body }]);
    window.setTimeout(
      () => {
        setToasts((current) => current.filter((toast) => toast.id !== id));
      },
      level === "error" ? 7500 : 5000,
    );
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const refreshState = useCallback(async () => {
    if (restartingRef.current) return;
    try {
      const next = await invoke<BootstrapState>("bootstrap");
      if (!restartingRef.current) {
        setState(next);
        setBootError(null);
      }
    } catch (error) {
      const message = normalizeError(errorMessage(error));
      if (!stateRef.current) {
        setBootError(message);
      } else {
        pushToast("error", "Связь с ядром потеряна", message);
      }
    }
  }, [pushToast]);

  const scheduleRefresh = useCallback(() => {
    if (refreshTimer.current || restartingRef.current) return;
    refreshTimer.current = window.setTimeout(() => {
      refreshTimer.current = null;
      void refreshState();
    }, 65);
  }, [refreshState]);

  const loadInitial = useCallback(async () => {
    setLoading(true);
    setBootError(null);
    await refreshState();
    setLoading(false);
  }, [refreshState]);

  useEffect(() => {
    let disposed = false;
    const off = onHubEvent((event) => {
      if (disposed) return;
      switch (event.type) {
        case "refresh":
          scheduleRefresh();
          break;
        case "toast":
          pushToast(event.level, event.title, event.body);
          break;
        default:
          break;
      }
    });
    void loadInitial();
    return () => {
      disposed = true;
      off();
      if (refreshTimer.current) {
        window.clearTimeout(refreshTimer.current);
        refreshTimer.current = null;
      }
    };
  }, [loadInitial, pushToast, scheduleRefresh]);

  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0, behavior: "auto" });
  }, [page]);

  useEffect(() => {
    if (state && page.name === "module" && !state.modules.some((module) => module.id === page.id)) {
      setPage({ name: "modules" });
    }
  }, [state, page]);

  const navigate = useCallback((next: Page) => setPage(next), []);
  const openModule = useCallback((module: ModuleView) => setPage({ name: "module", id: module.id }), []);

  const toggleModule = useCallback(
    async (module: ModuleView, enabled: boolean) => {
      if (busyModuleId) return;
      setBusyModuleId(module.id);
      try {
        const message = await invoke<string>("setModuleEnabled", { id: module.id, enabled });
        pushToast("success", "Готово", message);
      } catch (error) {
        pushToast("error", "Не удалось выполнить действие", normalizeError(errorMessage(error)));
      } finally {
        setBusyModuleId(null);
      }
    },
    [busyModuleId, pushToast],
  );

  const performInstall = useCallback(
    async (module: ModuleView): Promise<boolean> => {
      setBusyModuleId(module.id);
      try {
        const message = await invoke<string>("installModule", { id: module.id });
        pushToast("success", "Модуль установлен", message);
        return true;
      } catch (error) {
        pushToast("error", "Не удалось установить модуль", normalizeError(errorMessage(error)));
        return false;
      } finally {
        setBusyModuleId(null);
      }
    },
    [pushToast],
  );

  const requestInstall = useCallback(
    (module: ModuleView) => {
      if (busyModuleId) return;
      if (module.source === "github" && module.repo) {
        setConfirm({ type: "install", module });
      } else {
        void performInstall(module);
      }
    },
    [busyModuleId, performInstall],
  );

  const installFromRepo = useCallback(
    async (repo: string): Promise<boolean> => {
      try {
        const message = await invoke<string>("installFromRepo", { repo });
        pushToast("success", "Модуль установлен из GitHub", message);
        return true;
      } catch (error) {
        pushToast("error", "Не удалось установить модуль", normalizeError(errorMessage(error)));
        return false;
      }
    },
    [pushToast],
  );

  const updateModule = useCallback(
    async (module: ModuleView): Promise<boolean> => {
      if (busyModuleId) return false;
      setBusyModuleId(module.id);
      try {
        const message = await invoke<string>("updateModule", { id: module.id });
        pushToast("success", "Модуль обновлён", message);
        return true;
      } catch (error) {
        pushToast("error", "Не удалось обновить модуль", normalizeError(errorMessage(error)));
        return false;
      } finally {
        setBusyModuleId(null);
      }
    },
    [busyModuleId, pushToast],
  );

  const updateAllModules = useCallback(async (): Promise<boolean> => {
    try {
      const message = await invoke<string>("updateAllModules");
      pushToast("success", "Обновление модулей", message);
      return true;
    } catch (error) {
      pushToast("error", "Не удалось обновить модули", normalizeError(errorMessage(error)));
      return false;
    }
  }, [pushToast]);

  const checkUpdates = useCallback(async () => {
    if (checkingLocal || stateRef.current?.updateChecking) return;
    setCheckingLocal(true);
    try {
      const message = await invoke<string>("checkUpdates");
      pushToast("info", "Проверка обновлений", message);
    } catch (error) {
      pushToast("error", "Не удалось проверить обновления", normalizeError(errorMessage(error)));
    } finally {
      setCheckingLocal(false);
    }
  }, [checkingLocal, pushToast]);

  const saveConfig = useCallback(
    async (patch: ConfigPatch, silent = false): Promise<boolean> => {
      try {
        const message = await invoke<string>("saveConfig", { patch });
        if (!silent) pushToast("success", "Настройки сохранены", message);
        return true;
      } catch (error) {
        pushToast("error", "Не удалось сохранить настройки", normalizeError(errorMessage(error)));
        return false;
      }
    },
    [pushToast],
  );

  const refreshCatalog = useCallback(async (): Promise<boolean> => {
    if (catalogBusy) return false;
    setCatalogBusy(true);
    try {
      const message = await invoke<string>("refreshCatalog");
      pushToast("success", "Каталог обновлён", message);
      return true;
    } catch (error) {
      pushToast("error", "Не удалось обновить каталог", normalizeError(errorMessage(error)));
      return false;
    } finally {
      setCatalogBusy(false);
    }
  }, [catalogBusy, pushToast]);

  const openExternal = useCallback(
    async (url: string) => {
      try {
        await invoke("openExternal", { url });
      } catch (error) {
        pushToast("error", "Не удалось открыть ссылку", normalizeError(errorMessage(error)));
      }
    },
    [pushToast],
  );

  const openGuide = useCallback(async () => {
    try {
      await invoke("openGuide");
    } catch (error) {
      pushToast("error", "Не удалось открыть руководство", normalizeError(errorMessage(error)));
    }
  }, [pushToast]);

  const installHubUpdate = useCallback(async (): Promise<boolean> => {
    try {
      const message = await invoke<string>("installHubUpdate");
      pushToast("success", "Обновление скачано", message);
      return true;
    } catch (error) {
      pushToast("error", "Не удалось скачать обновление", normalizeError(errorMessage(error)));
      return false;
    }
  }, [pushToast]);

  const applyHubUpdate = useCallback(async (): Promise<boolean> => {
    try {
      await invoke<string>("applyHubUpdate");
      restartingRef.current = true;
      setRestarting(true);
      return true;
    } catch (error) {
      pushToast("error", "Не удалось запустить обновление", normalizeError(errorMessage(error)));
      return false;
    }
  }, [pushToast]);

  const updateHubFlow = useCallback(async () => {
    const installed = await installHubUpdate();
    if (installed) await applyHubUpdate();
  }, [applyHubUpdate, installHubUpdate]);

  const runConfirm = async () => {
    if (!confirm || confirmBusy) return;
    const { type, module } = confirm;
    setConfirmBusy(true);
    if (type === "uninstall") {
      try {
        const message = await invoke<string>("uninstallModule", { id: module.id });
        pushToast("success", "Модуль удалён", message);
        setConfirm(null);
        if (pageRef.current.name === "module" && pageRef.current.id === module.id) {
          setPage({ name: "modules" });
        }
      } catch (error) {
        pushToast("error", "Не удалось удалить модуль", normalizeError(errorMessage(error)));
      } finally {
        setConfirmBusy(false);
      }
    } else {
      setBusyModuleId(module.id);
      try {
        const message = await invoke<string>("installModule", { id: module.id });
        pushToast("success", "Модуль установлен", message);
        setConfirm(null);
      } catch (error) {
        pushToast("error", "Не удалось установить модуль", normalizeError(errorMessage(error)));
      } finally {
        setBusyModuleId(null);
        setConfirmBusy(false);
      }
    }
  };

  if (loading && !state) {
    return (
      <div className="boot-screen">
        <div className="boot-glow" aria-hidden="true" />
        <div className="boot-mark">
          <BrandMark size={58} />
        </div>
        <h1>DopeHub</h1>
        <p>
          <Spinner size={15} />
          Запуск ядра…
        </p>
      </div>
    );
  }

  if (bootError && !state) {
    return (
      <div className="boot-screen">
        <div className="boot-error-card">
          <div className="boot-error-icon">
            <TriangleAlert size={28} />
          </div>
          <h1>Не удалось запустить DopeHub</h1>
          <p>{bootError}</p>
          <button type="button" className="btn btn-primary" onClick={() => void loadInitial()}>
            Повторить
          </button>
        </div>
      </div>
    );
  }

  if (!state) return null;

  const selectedModule = page.name === "module" ? state.modules.find((module) => module.id === page.id) ?? null : null;
  const checking = checkingLocal || state.updateChecking;
  const hubUpdatePending =
    state.hubUpdate.state === "available" || state.hubUpdate.state === "downloading" || state.hubUpdate.state === "ready";
  const updateCount = state.modules.filter((module) => module.updateAvailable).length + (hubUpdatePending ? 1 : 0);
  const sectionTitle =
    page.name === "module" ? (selectedModule ? `Модуль · ${selectedModule.name}` : "Модуль") : PAGE_TITLES[page.name];

  return (
    <div className="app-root">
      <TitleBar section={sectionTitle} />
      <div className="app-body">
        <Sidebar state={state} page={page} updateCount={updateCount} onNavigate={navigate} />
        <main className="main-scroll" ref={mainRef}>
          <div className="page-wrap" key={page.name === "module" ? `module-${page.id}` : page.name}>
            {page.name === "overview" ? (
              <OverviewPage
                state={state}
                checking={checking}
                busyModuleId={busyModuleId}
                onNavigate={navigate}
                onOpenModule={openModule}
                onInstall={requestInstall}
                onToggle={(module, enabled) => void toggleModule(module, enabled)}
                onCheckUpdates={() => void checkUpdates()}
                onOpenGuide={() => void openGuide()}
              />
            ) : null}
            {page.name === "modules" ? (
              <ModulesPage
                state={state}
                busyModuleId={busyModuleId}
                catalogBusy={catalogBusy}
                onNavigate={navigate}
                onOpenModule={openModule}
                onInstall={requestInstall}
                onToggle={(module, enabled) => void toggleModule(module, enabled)}
                onRefreshCatalog={refreshCatalog}
                onInstallFromRepo={installFromRepo}
              />
            ) : null}
            {page.name === "module" && selectedModule ? (
              <ModuleDetailPage
                module={selectedModule}
                state={state}
                busy={busyModuleId === selectedModule.id}
                onBack={() => navigate({ name: "modules" })}
                onToggle={(module, enabled) => void toggleModule(module, enabled)}
                onUpdate={(module) => void updateModule(module)}
                onUninstall={(module) => setConfirm({ type: "uninstall", module })}
                onInstall={requestInstall}
                pushToast={pushToast}
              />
            ) : null}
            {page.name === "updates" ? (
              <UpdatesPage
                state={state}
                checking={checking}
                busyModuleId={busyModuleId}
                onNavigate={navigate}
                onCheckUpdates={() => void checkUpdates()}
                onSaveConfig={saveConfig}
                onInstallHub={installHubUpdate}
                onApplyHub={applyHubUpdate}
                onUpdateHubFlow={updateHubFlow}
                onUpdateModule={updateModule}
                onUpdateAll={updateAllModules}
              />
            ) : null}
            {page.name === "settings" ? (
              <SettingsPage
                state={state}
                catalogBusy={catalogBusy}
                onSaveConfig={saveConfig}
                onRefreshCatalog={refreshCatalog}
                onOpenExternal={(url) => void openExternal(url)}
                pushToast={pushToast}
              />
            ) : null}
          </div>
        </main>
      </div>

      <ToastHost toasts={toasts} onDismiss={dismissToast} />

      {confirm ? (
        <ConfirmModal
          title={confirm.type === "uninstall" ? "Удалить модуль?" : `Установить «${confirm.module.name}»?`}
          message={
            confirm.type === "uninstall"
              ? uninstallMessage(confirm.module)
              : `Хаб скачает последний релиз из GitHub-репозитория ${confirm.module.repo || "модуля"} и проверит контрольную сумму SHA-256. Модули — это отдельные программы, драйверы и твики Windows: они работают на вашем компьютере, а драйверы и некоторые действия могут запросить права администратора (UAC). Устанавливайте только проекты, которым доверяете.`
          }
          confirmLabel={
            confirmBusy
              ? confirm.type === "uninstall"
                ? "Удаляем…"
                : "Устанавливаем…"
              : confirm.type === "uninstall"
                ? "Удалить модуль"
                : "Установить"
          }
          danger={confirm.type === "uninstall"}
          icon={confirm.type === "uninstall" ? "trash-2" : "download"}
          busy={confirmBusy}
          onCancel={() => {
            if (!confirmBusy) setConfirm(null);
          }}
          onConfirm={() => void runConfirm()}
        />
      ) : null}

      {restarting ? (
        <div className="restart-overlay" role="alert" aria-live="assertive">
          <div className="restart-card">
            <BrandMark size={52} />
            <Spinner size={22} />
            <h2>Перезапуск DopeHub</h2>
            <p>Устанавливаем обновление и запускаем новую версию. Это займёт пару секунд…</p>
          </div>
        </div>
      ) : null}
    </div>
  );
}
