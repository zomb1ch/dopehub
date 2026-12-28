// DOM-level smoke test of the compiled single-file hub UI (jsdom, no pixel layout).
// It drives the real React bundle with an in-memory IPC mock for external modules.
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
const clockManifest = readManifest("clock");
const extensionsManifest = readManifest("extensions");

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

function makeModule(manifest) {
  return {
    id: manifest.id,
    name: manifest.name,
    kind: manifest.kind,
    installedVersion: manifest.version,
    latestVersion: manifest.version,
    summary: manifest.summary,
    description: manifest.description,
    author: manifest.author,
    category: manifest.category,
    icon: manifest.icon,
    accent: manifest.accent,
    repo: manifest.repo,
    homepage: manifest.homepage,
    installed: true,
    bundledAvailable: true,
    enabled: manifest.kind === "program",
    compatible: true,
    updateAvailable: false,
    elevated: manifest.kind === "driver",
    status: "installed",
    runtime: { process: "stopped", pid: null, startedAt: null },
    lastError: null,
    permissions: manifest.permissions || [],
    timeoutMs: manifest.timeoutMs,
    installedAt: new Date().toISOString(),
    source: "bundled",
  };
}

const state = {
  app: { name: "DopeHub", version: "0.2.0", dataDir: "C:\\Users\\demo\\AppData\\Local\\DopeHub", logsDir: "C:\\Users\\demo\\AppData\\Local\\DopeHub\\logs", startupMs: 42, platform: "windows x86_64" },
  config: {
    hubRepo: "zomb1ch/dopehub",
    catalogRepo: "zomb1ch/dopehub-catalog",
    catalogBranch: "main",
    autoCheckUpdates: true,
    checkIntervalHours: 6,
    autoUpdateHub: false,
    autoUpdateModules: true,
    githubToken: "",
    seededDemos: true,
    enabled: { "com.dopehub.clock": true, "com.dopehub.file-extensions": false },
    repoOverrides: {},
    lastUpdateCheck: null,
  },
  githubTokenSet: false,
  modules: [makeModule(clockManifest), makeModule(extensionsManifest)],
  hubUpdate: { configured: true, currentVersion: "0.2.0", latestVersion: null, available: false, notes: null, publishedAt: null, assetName: null, size: null, state: "idle", error: null, checkedAt: null },
  catalog: { source: "builtin", fetchedAt: null, error: null, remoteCount: 0 },
  updateChecking: false,
  lastUpdateCheck: null,
};
const moduleById = (id) => state.modules.find((module) => module.id === id);
const emit = (event) => w.__hubEvent?.(event);
const refresh = () => setTimeout(() => emit({ type: "refresh" }), 8);

async function handleCommand(request) {
  const { cmd, args = {} } = request;
  const ok = (data) => ({ ok: true, data, error: null });
  const fail = (error) => ({ ok: false, data: null, error });
  switch (cmd) {
    case "bootstrap":
      return ok(clone(state));
    case "window":
    case "openModuleLog":
    case "openModuleData":
    case "openModuleFolder":
    case "openLogsFolder":
    case "openDataFolder":
    case "openExternal":
    case "openGuide":
      return ok(null);
    case "startModule": {
      const module = moduleById(args.id);
      if (!module || module.kind !== "program") return fail("Запускать можно только программы");
      if (!module.enabled) return fail("Модуль отключён");
      module.status = "running";
      module.runtime = { process: "running", pid: 4242, startedAt: new Date().toISOString() };
      refresh();
      return ok("Программа запущена (PID 4242)");
    }
    case "stopModule": {
      const module = moduleById(args.id);
      if (!module) return fail("Модуль не установлен");
      module.status = module.kind === "program" ? "installed" : module.status;
      module.runtime = { process: "stopped", pid: null, startedAt: null };
      refresh();
      return ok("Модуль остановлен");
    }
    case "setModuleEnabled": {
      const module = moduleById(args.id);
      if (!module) return fail("Модуль не установлен");
      module.enabled = Boolean(args.enabled);
      if (module.kind === "program") {
        if (!module.enabled) module.runtime = { process: "stopped", pid: null, startedAt: null };
        module.status = module.enabled ? "installed" : "disabled";
        refresh();
        return ok(module.enabled ? "Модуль «Часы и аптайм» включён" : "Модуль «Часы и аптайм» отключён");
      }
      module.status = module.enabled ? "applied" : "installed";
      refresh();
      const message = module.kind === "tweak" ? (module.enabled ? "Твик применён: File name extensions are now shown in Explorer." : "Твик отменён: Explorer file extension setting restored.") : module.enabled ? "Драйвер установлен" : "Драйвер удалён";
      return ok(message);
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
      return ok("Проверка завершена. Доступно обновлений: 0.");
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
      .then((result) => emit({ type: "response", id: request.id, payload: result }))
      .catch((error) => emit({ type: "response", id: request.id, payload: { ok: false, data: null, error: String(error) } }));
  },
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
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
    await sleep(25);
  }
  throw new Error(`Timeout waiting for ${label}${lastError ? `: ${lastError.message}` : ""}`);
}
const bodyText = () => w.document.body.textContent.replace(/\s+/g, " ").trim();
const buttonByText = (text, scope = w.document) =>
  [...scope.querySelectorAll("button")].find((button) => (button.textContent || "").replace(/\s+/g, " ").trim() === text) ||
  [...scope.querySelectorAll("button")].find((button) => (button.textContent || "").replace(/\s+/g, " ").trim().includes(text));
function click(button, label) {
  if (!button) throw new Error(`Button not found: ${label}`);
  button.click();
}
function setValue(element, value) {
  Object.getOwnPropertyDescriptor(w.HTMLInputElement.prototype, "value").set.call(element, value);
  element.dispatchEvent(new w.Event("input", { bubbles: true }));
}
function sectionSnapshot(name) {
  const text = w.document.querySelector("main")?.textContent.replace(/\s+/g, " ").trim() || "";
  fs.writeFileSync(path.join(outputDir, `${name}.txt`), text, "utf8");
}
const results = [];
const check = (label, condition) => {
  results.push({ label, ok: Boolean(condition) });
  if (!condition) console.error(`FAIL: ${label}`);
};
const nav = (label) => click([...w.document.querySelectorAll(".nav-item")].find((button) => button.textContent.includes(label)), `nav ${label}`);
const sidebarModule = (name) => click([...w.document.querySelectorAll(".sidebar-module")].find((button) => button.textContent.includes(name)), `sidebar ${name}`);

(async () => {
  w.eval(appScript);
  await waitFor(() => w.document.querySelector(".sidebar"), "app render");
  await sleep(150);
  let text = bodyText();
  check("overview shows external-module hero", /Один хаб/.test(text) && /Все ваши инструменты/.test(text));
  check("overview lists both demo modules", /Часы и аптайм/.test(text) && /Расширения файлов/.test(text));
  check("overview shows kind chips", /Программа/.test(text) && /Твик Windows/.test(text));
  check("overview no longer prompts to configure GitHub", !/Подключите GitHub/.test(text));
  check("overview metrics rendered", /Установлено модулей/.test(text) && /Автообновления/.test(text));
  sectionSnapshot("01-overview");

  nav("Модули");
  await waitFor(() => w.document.querySelector(".modules-page"), "modules page");
  text = bodyText();
  check("modules page shows two cards", w.document.querySelectorAll(".module-card").length === 2);
  check("modules catalog uses external module wording", /программы, драйверы устройств и твики Windows/i.test(text));
  sectionSnapshot("02-modules");
  const search = w.document.querySelector(".search-field input");
  setValue(search, "часы");
  await sleep(120);
  check("search filters module cards", w.document.querySelectorAll(".module-card").length === 1 && /Часы и аптайм/.test(w.document.querySelector(".module-card").textContent));
  setValue(search, "");
  await sleep(100);
  click(buttonByText("Установить из GitHub"), "open install dialog");
  await waitFor(() => w.document.querySelector(".modal"), "install modal");
  check("install dialog explains external modules", /внешние программы, драйверы и твики Windows/.test(w.document.querySelector(".modal").textContent));
  click(w.document.querySelector(".modal-close"), "close modal");
  await sleep(80);

  sidebarModule("Часы и аптайм");
  await waitFor(() => w.document.querySelector(".module-detail-page"), "clock detail");
  text = w.document.querySelector(".module-detail-page").textContent.replace(/\s+/g, " ").trim();
  check("program detail shows separate-window facts", /Программа/.test(text) && /собственное окно/.test(text) && /Программа готова к запуску/.test(text));
  sectionSnapshot("03-module-clock");
  click(buttonByText("Запустить"), "launch clock");
  await waitFor(() => moduleById("com.dopehub.clock").status === "running" && /Программа запущена/.test(w.document.querySelector(".module-detail-page").textContent), "clock running state");
  check("launching program shows running state and PID", /PID 4242/.test(w.document.querySelector(".runtime-strip").textContent));
  click(buttonByText("Остановить"), "stop clock");
  await waitFor(() => /Программа готова к запуску/.test(w.document.querySelector(".module-detail-page").textContent), "clock stopped state");
  check("stopping program returns to ready state", moduleById("com.dopehub.clock").status === "installed");
  check("program enabled switch exists", Boolean(w.document.querySelector(".hero-switch-box .switch")));
  click(w.document.querySelector(".hero-switch-box .switch"), "disable clock");
  await waitFor(() => moduleById("com.dopehub.clock").enabled === false && /Программа отключена/.test(w.document.querySelector(".module-detail-page").textContent), "clock disabled state");
  check("disabled program blocks launch", buttonByText("Запустить")?.disabled === true);
  click(w.document.querySelector(".hero-switch-box .switch"), "enable clock");
  await waitFor(() => moduleById("com.dopehub.clock").enabled === true && /Программа включена/.test(w.document.querySelector(".module-detail-page").textContent), "clock enabled state");
  check("enabled program can launch again", buttonByText("Запустить")?.disabled === false);

  sidebarModule("Расширения файлов");
  await waitFor(() => /Твик не применён/.test(w.document.querySelector(".module-detail-page")?.textContent || ""), "tweak detail");
  text = w.document.querySelector(".module-detail-page").textContent.replace(/\s+/g, " ").trim();
  check("tweak detail explains apply/revert hooks", /Твик/.test(text) && /apply/.test(text) && /revert/.test(text) && Boolean(buttonByText("Применить твик")));
  sectionSnapshot("04-module-tweak");
  click(buttonByText("Применить твик"), "apply tweak");
  await waitFor(() => moduleById("com.dopehub.file-extensions").status === "applied" && /Твик применён/.test(w.document.querySelector(".module-detail-page").textContent), "tweak applied state");
  check("applying tweak updates state and shows revert button", Boolean(buttonByText("Отменить изменения")));
  click(buttonByText("Отменить изменения"), "revert tweak");
  await waitFor(() => moduleById("com.dopehub.file-extensions").status === "installed" && /Твик не применён/.test(w.document.querySelector(".module-detail-page").textContent), "tweak not applied state");
  check("reverting tweak restores not-applied state", Boolean(buttonByText("Применить твик")));

  nav("Обновления");
  await waitFor(() => w.document.querySelector(".updates-page"), "updates page");
  text = bodyText();
  check("updates page mentions external modules", /Хаб и внешние модули/.test(text) && /Обновления модулей/.test(text));
  check("updates page explains manual updates for active tweaks", /Активные твики и драйверы/.test(text));
  sectionSnapshot("05-updates");

  nav("Настройки");
  await waitFor(() => w.document.querySelector(".settings-page"), "settings page");
  text = bodyText();
  check("settings page prefilled with production repos", w.document.querySelector("input[value='zomb1ch/dopehub']") !== null && w.document.querySelector("input[value='zomb1ch/dopehub-catalog']") !== null);
  check("settings page describes external module model", /Как работают модули/.test(text) && !/Останавливать модули после простоя/.test(text));
  sectionSnapshot("06-settings");
  const hubInput = w.document.querySelector("input[value='zomb1ch/dopehub']");
  setValue(hubInput, "demo/dopehub");
  await sleep(80);
  check("unsaved changes indicator appears", /Есть несохранённые изменения/.test(w.document.querySelector(".settings-page").textContent));
  click(buttonByText("Сохранить", w.document.querySelector(".settings-section-foot")), "save settings");
  await waitFor(() => state.config.hubRepo === "demo/dopehub", "config saved");
  await sleep(150);
  check("saved config clears dirty indicator", !/Есть несозданные изменения/.test(w.document.querySelector(".settings-page").textContent) && !/Есть несохранённые изменения/.test(w.document.querySelector(".settings-page").textContent));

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
