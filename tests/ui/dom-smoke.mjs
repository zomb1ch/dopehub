// DOM-level smoke test of the compiled single-file UI.
// jsdom has no layout engine, so this verifies runtime rendering, navigation
// and React state flows rather than pixels.
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { JSDOM, VirtualConsole } from "jsdom";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const outputDir = path.join(root, ".cache", "ui-snapshots");
fs.mkdirSync(outputDir, { recursive: true });
const html = fs.readFileSync(path.join(root, "hub", "resources", "index.html"), "utf8");
const scriptStart = html.indexOf("<script type=\"module\"");
const scriptOpenEnd = html.indexOf(">", scriptStart) + 1;
const scriptEnd = html.indexOf("</script>", scriptOpenEnd);
const appScript = html.slice(scriptOpenEnd, scriptEnd);

const readManifest = (name) => JSON.parse(fs.readFileSync(path.join(root, "modules", name, "module.json"), "utf8"));
const notesManifest = readManifest("notes");
const pulseManifest = readManifest("pulse");

const virtualConsole = new VirtualConsole();
const jsErrors = [];
virtualConsole.on("jsdomError", (error) => jsErrors.push(`jsdom: ${error.message}`));
virtualConsole.on("error", (...args) => jsErrors.push(`console.error: ${args.map(String).join(" ")}`));

const dom = new JSDOM("<!doctype html><html><body><div id=\"root\"></div></body></html>", {
  url: "http://localhost/",
  runScripts: "outside-only",
  pretendToBeVisual: true,
  virtualConsole,
});
const w = dom.window;
w.HTMLElement.prototype.scrollTo = () => {};
w.HTMLElement.prototype.scrollIntoView = () => {};
w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
w.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const clone = (value) => JSON.parse(JSON.stringify(value));
const defaultsFor = (manifest) => Object.fromEntries((manifest.settings || []).map((field) => [field.key, field.default]));

function makeModule(manifest, overrides = {}) {
  const installed = overrides.installed ?? true;
  return {
    id: manifest.id,
    name: manifest.name,
    installedVersion: installed ? manifest.version : null,
    latestVersion: manifest.version,
    summary: manifest.summary,
    description: manifest.description,
    author: manifest.author,
    category: manifest.category,
    icon: manifest.icon,
    accent: manifest.accent,
    repo: "",
    homepage: manifest.homepage,
    installed,
    bundledAvailable: true,
    enabled: installed,
    compatible: true,
    updateAvailable: false,
    status: installed ? "idle" : "notInstalled",
    runtime: { process: "stopped", pid: null, startedAt: null, lastError: null },
    settingsSchema: manifest.settings || [],
    actions: manifest.actions || [],
    settings: defaultsFor(manifest),
    permissions: manifest.permissions || [],
    timeoutMs: manifest.timeoutMs,
    installedAt: installed ? new Date().toISOString() : null,
    source: "bundled",
    ...overrides,
  };
}

const state = {
  app: { name: "DopeHub", version: "0.1.0", dataDir: "C:\\Users\\demo\\AppData\\Local\\DopeHub", logsDir: "C:\\Users\\demo\\AppData\\Local\\DopeHub\\logs", startupMs: 46, platform: "windows x86_64" },
  config: {
    hubRepo: "",
    catalogRepo: "",
    catalogBranch: "main",
    autoCheckUpdates: true,
    checkIntervalHours: 6,
    autoUpdateHub: false,
    autoUpdateModules: true,
    runtimeIdleMinutes: 10,
    githubToken: "",
    seededDemos: true,
    enabled: { "com.dopehub.notes": true, "com.dopehub.pulse": true },
    moduleSettings: {},
    repoOverrides: {},
    lastUpdateCheck: null,
  },
  githubTokenSet: false,
  modules: [makeModule(notesManifest), makeModule(pulseManifest)],
  hubUpdate: {
    configured: false,
    currentVersion: "0.1.0",
    latestVersion: null,
    available: false,
    notes: null,
    publishedAt: null,
    assetName: null,
    size: null,
    state: "disabled",
    error: null,
    checkedAt: null,
  },
  catalog: { source: "builtin", fetchedAt: null, error: null, remoteCount: 0 },
  updateChecking: false,
  lastUpdateCheck: null,
};
const noteItems = [];

function emit(event) {
  w.__hubEvent?.(event);
}

function refresh() {
  setTimeout(() => emit({ type: "refresh" }), 8);
}

function panelForNotes() {
  const mod = state.modules.find((m) => m.id === "com.dopehub.notes");
  const settings = mod.settings;
  const pinned = noteItems.filter((note) => note.pinned).length;
  const items = noteItems.slice(0, settings.max_preview).map((note) => ({
    title: note.text,
    subtitle: "28 дек. 2026 г., 14:00",
    badge: note.pinned ? "Закреплено" : undefined,
  }));
  return {
    blocks: [
      {
        type: "stats",
        items: [
          { label: "Всего заметок", value: String(noteItems.length) },
          { label: "Закреплено", value: String(pinned) },
          { label: "Порядок", value: settings.sort_order === "oldest" ? "Старые" : "Новые" },
        ],
      },
      ...(settings.show_preview === false
        ? [{ type: "callout", tone: "info", title: "Предпросмотр скрыт", text: "Список заметок отключён в настройках." }]
        : [{ type: "list", title: "Последние заметки", empty: "Пока нет ни одной заметки. Нажмите «Добавить заметку», чтобы создать первую.", items }]),
    ],
  };
}

function panelForPulse() {
  return {
    blocks: [
      {
        type: "stats",
        items: [
          { label: "Загрузка CPU", value: "17%", hint: "16 логических ядер" },
          { label: "Занято памяти", value: "58%", hint: "18,6 ГБ из 32,0 ГБ" },
          { label: "Аптайм", value: "1 д 4 ч", hint: "с момента загрузки системы" },
        ],
      },
      {
        type: "callout",
        tone: "info",
        title: "Краткий режим",
        text: "Список ядер и сведения о платформе скрыты.",
      },
    ],
  };
}

async function handleCommand(request) {
  const { cmd, args = {} } = request;
  const ok = (data) => ({ ok: true, data, error: null });
  const fail = (error) => ({ ok: false, data: null, error });
  const moduleById = (id) => state.modules.find((m) => m.id === id);
  switch (cmd) {
    case "bootstrap":
      return ok(clone(state));
    case "window":
      return ok(null);
    case "setModuleEnabled": {
      const mod = moduleById(args.id);
      mod.enabled = args.enabled;
      mod.status = args.enabled ? "idle" : "disabled";
      state.config.enabled[args.id] = args.enabled;
      refresh();
      return ok(`Модуль «${mod.name}» ${args.enabled ? "включён" : "отключён"}`);
    }
    case "modulePanel": {
      const mod = moduleById(args.id);
      if (!mod || !mod.installed) return fail("Модуль не установлен");
      if (!mod.enabled) return fail("Модуль отключён. Включите его, чтобы загрузить панель.");
      if (mod.status !== "running") {
        mod.status = "running";
        mod.runtime = { process: "running", pid: 4242, startedAt: new Date().toISOString(), lastError: null };
        refresh();
      }
      return ok(args.id === "com.dopehub.notes" ? panelForNotes() : panelForPulse());
    }
    case "runModuleAction": {
      const mod = moduleById(args.id);
      if (args.actionId === "add_note") {
        const text = String(args.inputs?.text ?? "").trim();
        if (!text) return fail("Текст заметки не может быть пустым.");
        noteItems.unshift({ text, pinned: Boolean(mod.settings.default_pinned) });
        refresh();
        return ok({ message: "Заметка добавлена", panel: panelForNotes(), panelError: null });
      }
      if (args.actionId === "clear_notes") {
        const count = noteItems.length;
        noteItems.length = 0;
        refresh();
        return ok({ message: `Удалено заметок: ${count}`, panel: panelForNotes(), panelError: null });
      }
      if (args.actionId === "refresh") {
        refresh();
        return ok({ message: "Показатели обновлены", panel: panelForPulse(), panelError: null });
      }
      return fail("Неизвестное действие");
    }
    case "saveModuleSetting": {
      const mod = moduleById(args.id);
      mod.settings[args.key] = args.value;
      refresh();
      return ok("Сохранено");
    }
    case "resetModuleSettings": {
      const mod = moduleById(args.id);
      mod.settings = defaultsFor(mod.id === "com.dopehub.notes" ? notesManifest : pulseManifest);
      refresh();
      return ok("Настройки сброшены");
    }
    case "stopModule": {
      const mod = moduleById(args.id);
      mod.status = "idle";
      mod.runtime = { process: "stopped", pid: null, startedAt: null, lastError: null };
      refresh();
      return ok("Модуль остановлен");
    }
    case "startModule": {
      const mod = moduleById(args.id);
      mod.status = "running";
      mod.runtime = { process: "running", pid: 4243, startedAt: new Date().toISOString(), lastError: null };
      refresh();
      return ok("Модуль запущен");
    }
    case "saveConfig": {
      Object.assign(state.config, args.patch || {});
      refresh();
      return ok("Настройки сохранены");
    }
    case "refreshCatalog":
      return ok("Репозиторий каталога не указан — используется встроенный каталог.");
    case "checkUpdates":
      refresh();
      return ok("GitHub-репозитории не настроены — проверять нечего.");
    case "openGuide":
      return ok("guide");
    case "installModule":
      return fail("В демо-режиме установка отключена");
    default:
      return ok(null);
  }
}

w.ipc = {
  postMessage(raw) {
    let request;
    try {
      request = JSON.parse(raw);
    } catch {
      return;
    }
    Promise.resolve(handleCommand(request))
      .then((result) => {
        emit({ type: "response", id: request.id, payload: result });
      })
      .catch((error) => emit({ type: "response", id: request.id, payload: { ok: false, data: null, error: String(error) } }));
  },
};

async function waitFor(fn, label, timeout = 6000) {
  const end = Date.now() + timeout;
  let lastError;
  while (Date.now() < end) {
    try {
      const value = fn();
      if (value) return value;
    } catch (error) {
      lastError = error;
    }
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  throw new Error(`Timeout waiting for ${label}${lastError ? `: ${lastError.message}` : ""}`);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const bodyText = () => w.document.body.textContent.replace(/\s+/g, " ").trim();
const buttonByText = (text, scope = w.document) =>
  [...scope.querySelectorAll("button")].find((button) => (button.textContent || "").replace(/\s+/g, " ").trim() === text) ||
  [...scope.querySelectorAll("button")].find((button) => (button.textContent || "").replace(/\s+/g, " ").trim().includes(text));
function click(button, label) {
  if (!button) throw new Error(`Button not found: ${label}`);
  button.click();
}
function setValue(element, value) {
  const proto = element.tagName === "TEXTAREA" ? w.HTMLTextAreaElement.prototype : w.HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value").set.call(element, value);
  element.dispatchEvent(new w.Event("input", { bubbles: true }));
}
function sectionSnapshot(name) {
  const text = w.document.querySelector("main")?.textContent.replace(/\s+/g, " ").trim() || "";
  fs.writeFileSync(path.join(outputDir, `${name}.txt`), text, "utf8");
  return text;
}
const results = [];
const check = (label, condition) => {
  results.push({ label, ok: Boolean(condition) });
  if (!condition) console.error(`FAIL: ${label}`);
};

(async () => {
  w.eval(appScript);
  await waitFor(() => w.document.querySelector(".sidebar"), "app render");
  await sleep(150);
  let text = bodyText();
  check("overview shows greeting and hero", /Один хаб/.test(text) && /Все ваши проекты/.test(text));
  check("overview lists both demo modules", /Быстрые заметки/.test(text) && /Пульс системы/.test(text));
  check("overview flags unconfigured GitHub", /Подключите GitHub/.test(text));
  check("overview metrics rendered", /Установлено модулей/.test(text) && /Автообновления/.test(text));
  sectionSnapshot("01-overview");

  click([...w.document.querySelectorAll(".nav-item")].find((b) => b.textContent.includes("Модули")), "nav modules");
  await waitFor(() => w.document.querySelector(".modules-page"), "modules page");
  text = bodyText();
  check("modules page shows cards", w.document.querySelectorAll(".module-card").length === 2);
  check("catalog bar present", /Встроенный каталог/.test(text));
  sectionSnapshot("02-modules");

  const search = w.document.querySelector(".search-field input");
  setValue(search, "пульс");
  await sleep(120);
  check("search filters module cards", w.document.querySelectorAll(".module-card").length === 1 && /Пульс системы/.test(w.document.querySelector(".module-card").textContent));
  setValue(search, "");
  await sleep(100);

  click(buttonByText("Установить из GitHub"), "open install dialog");
  await waitFor(() => w.document.querySelector(".modal"), "install modal");
  check("install dialog explains trust model", /правами вашего пользователя/.test(w.document.querySelector(".modal").textContent));
  click(w.document.querySelector(".modal-close"), "close modal");
  await sleep(80);

  click([...w.document.querySelectorAll(".sidebar-module")].find((b) => b.textContent.includes("Быстрые заметки")), "open notes");
  await waitFor(() => w.document.querySelector(".module-detail-page"), "module detail");
  await waitFor(() => w.document.querySelector(".panel-blocks"), "notes panel loaded");
  await waitFor(() => /Процесс запущен/.test(w.document.querySelector(".runtime-strip")?.textContent || ""), "runtime status refresh");
  text = w.document.querySelector(".module-detail-page").textContent.replace(/\s+/g, " ").trim();
  check("module detail shows hero and stats", /Быстрые заметки/.test(text) && /Всего заметок/.test(text) && /Процесс запущен/.test(text));
  check("module detail shows quick actions", Boolean(buttonByText("Добавить заметку")) && Boolean(buttonByText("Очистить всё")));
  sectionSnapshot("03-module-notes");

  click(buttonByText("Добавить заметку"), "add note action");
  await waitFor(() => w.document.querySelector(".modal"), "action modal");
  check("action form modal opened with fields", /Текст заметки/.test(w.document.querySelector(".modal").textContent));
  const textarea = w.document.querySelector(".modal textarea");
  setValue(textarea, "Проверить обновление модулей");
  await sleep(50);
  click(w.document.querySelector(".modal-footer .btn-primary"), "submit action");
  await waitFor(() => !w.document.querySelector(".modal"), "action modal closes");
  await waitFor(() => /Проверить обновление модулей/.test(w.document.querySelector(".panel-blocks")?.textContent || ""), "new note in panel");
  check("new note appears in panel", /Всего заметок\s*1/.test(w.document.querySelector(".panel-blocks").textContent.replace(/\s+/g, " ")));

  click(buttonByText("Очистить всё"), "clear notes action");
  await waitFor(() => w.document.querySelector(".modal"), "confirm modal");
  check("danger action asks for confirmation", /Удалить все заметки/.test(w.document.querySelector(".modal").textContent));
  click(w.document.querySelector(".modal-footer .btn-danger"), "confirm clear");
  await waitFor(() => !w.document.querySelector(".modal"), "confirm modal closes");
  await waitFor(() => /Пока нет ни одной заметки/.test(w.document.querySelector(".panel-blocks")?.textContent || ""), "empty notes state");
  check("cleared panel shows empty state", /Пока нет ни одной заметки/.test(w.document.querySelector(".panel-blocks").textContent));

  click([...w.document.querySelectorAll(".tab-button")].find((b) => b.textContent.includes("Настройки")), "settings tab");
  await waitFor(() => w.document.querySelector(".settings-fields"), "settings form");
  check("settings tab renders all five fields", w.document.querySelectorAll(".settings-fields .field-row").length === 5);
  const range = w.document.querySelector(".settings-fields input[type=range]");
  check("range field rendered with value", Boolean(range) && range.value === "4");
  sectionSnapshot("04-module-settings");
  // Toggle "Закреплённые сверху" (second field row).
  const toggleRows = w.document.querySelectorAll(".settings-fields .field-row");
  click(toggleRows[1].querySelector(".switch"), "toggle pinned_first");
  await waitFor(() => w.document.querySelector(".save-indicator")?.textContent.includes("Сохранено"), "saved indicator");
  check("toggle setting saved", state.modules[0].settings.pinned_first === false);
  // Change the select setting.
  const sortSelect = w.document.querySelector(".settings-fields select");
  sortSelect.value = "oldest";
  sortSelect.dispatchEvent(new w.Event("change", { bubbles: true }));
  await waitFor(() => state.modules[0].settings.sort_order === "oldest", "select setting saved");
  check("select setting saved", state.modules[0].settings.sort_order === "oldest");
  // Change the range setting.
  const rangeInput = w.document.querySelector(".settings-fields input[type=range]");
  setValue(rangeInput, "6");
  await waitFor(() => state.modules[0].settings.max_preview === 6, "range setting saved");
  check("range setting saved", state.modules[0].settings.max_preview === 6);

  click([...w.document.querySelectorAll(".tab-button")].find((b) => b.textContent.includes("Панель")), "panel tab");
  await waitFor(() => w.document.querySelector(".panel-blocks"), "panel tab restored");
  check("panel still rendered after settings changes", /Всего заметок/.test(w.document.querySelector(".panel-blocks").textContent));

  click([...w.document.querySelectorAll(".nav-item")].find((b) => b.textContent.includes("Обновления")), "nav updates");
  await waitFor(() => w.document.querySelector(".updates-page"), "updates page");
  text = bodyText();
  check("updates page shows hub and modules sections", /DopeHub/.test(text) && /Обновления модулей/.test(text));
  check("updates page shows GitHub setup hint", /Репозиторий хаба не подключён/.test(text));
  sectionSnapshot("05-updates");

  click([...w.document.querySelectorAll(".nav-item")].find((b) => b.textContent.includes("Настройки")), "nav settings");
  await waitFor(() => w.document.querySelector(".settings-page"), "settings page");
  text = bodyText();
  check("settings page has GitHub fields", Boolean(w.document.querySelector("input[placeholder*='your-name/dopehub']")) && /Репозиторий каталога/.test(text));
  check("settings page explains token storage", /в открытом виде/.test(text));
  const hubInput = w.document.querySelector("input[placeholder*='your-name/dopehub']");
  const catalogInput = w.document.querySelector("input[placeholder*='dopehub-catalog']");
  setValue(hubInput, "demo/dopehub");
  setValue(catalogInput, "demo/dopehub-catalog");
  await sleep(80);
  check("unsaved changes indicator appears", /Есть несохранённые изменения/.test(w.document.querySelector(".settings-page").textContent));
  click(buttonByText("Сохранить", w.document.querySelector(".settings-section-foot")), "save settings");
  await waitFor(() => state.config.hubRepo === "demo/dopehub", "config saved");
  await sleep(150);
  check("saved config clears dirty indicator", !/Есть несохранённые изменения/.test(w.document.querySelector(".settings-page").textContent));
  sectionSnapshot("06-settings");

  // Back to module: disable and verify locked panel.
  click([...w.document.querySelectorAll(".sidebar-module")].find((b) => b.textContent.includes("Пульс системы")), "open pulse");
  await waitFor(() => w.document.querySelector(".module-detail-page"), "pulse detail");
  await waitFor(() => w.document.querySelector(".panel-blocks"), "pulse panel");
  check("pulse panel shows CPU/RAM/uptime", /Загрузка CPU/.test(w.document.querySelector(".panel-blocks").textContent) && /17%/.test(w.document.querySelector(".panel-blocks").textContent));
  const heroSwitch = w.document.querySelector(".hero-switch-box .switch");
  click(heroSwitch, "disable pulse");
  await waitFor(() => /Модуль отключён/.test(w.document.querySelector(".disabled-module-card")?.textContent || ""), "pulse disabled panel");
  check("disabled module shows locked panel", Boolean(w.document.querySelector(".disabled-module-card")) && Boolean(buttonByText("Включить модуль")));
  click(buttonByText("Включить модуль"), "enable pulse again");
  await waitFor(() => w.document.querySelector(".runtime-strip"), "pulse re-enabled");
  await waitFor(() => w.document.querySelector(".panel-blocks"), "pulse panel reloaded");
  check("enabled module reloads panel", /Загрузка CPU/.test(w.document.querySelector(".panel-blocks").textContent));

  await sleep(150);
  const failed = results.filter((result) => !result.ok);
  const report = { checks: results.length, failed: failed.map((item) => item.label), jsErrors };
  fs.writeFileSync(path.join(outputDir, "report.json"), JSON.stringify(report, null, 2), "utf8");
  console.log(JSON.stringify(report, null, 2));
  const code = failed.length > 0 || jsErrors.length > 0 ? 1 : 0;
  w.close();
  process.exit(code);
})().catch((error) => {
  const report = { crashed: String(error?.stack || error), jsErrors, section: w.document?.querySelector("main")?.textContent?.replace(/\s+/g, " ").slice(0, 600) };
  fs.writeFileSync(path.join(outputDir, "report.json"), JSON.stringify(report, null, 2), "utf8");
  console.error("DOM smoke test crashed:", error);
  console.error("jsErrors:", jsErrors);
  process.exit(1);
});

setTimeout(() => {
  const report = { timeout: true, jsErrors, body: w.document?.body?.textContent?.replace(/\s+/g, " ").slice(0, 800) };
  fs.writeFileSync(path.join(outputDir, "report.json"), JSON.stringify(report, null, 2), "utf8");
  console.error("DOM smoke test watchdog timeout");
  process.exit(2);
}, 25000);
