#!/usr/bin/env node
// DopeHub module template. Zero runtime dependencies.
// Protocol: JSON-RPC 2.0, one message per line over stdin/stdout.
// Diagnostics go to stderr (DopeHub stores them in the module log).
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { randomUUID } from "node:crypto";

const DEFAULTS = {
  title: "Мой проект",
  show_counter: true,
  items_limit: 5,
  mood: "calm",
};

let settings = { ...DEFAULTS };
let dataDir = "";
let dataFile = "";
let items = [];

function send(message) {
  process.stdout.write(JSON.stringify(message) + "\n");
}

function rpcError(code, message) {
  const error = new Error(message);
  error.code = code;
  return error;
}

function applySettings(next) {
  settings = { ...DEFAULTS, ...(next || {}) };
  const limit = Number(settings.items_limit);
  settings.items_limit = Number.isFinite(limit) ? Math.min(10, Math.max(2, Math.round(limit))) : DEFAULTS.items_limit;
  settings.show_counter = Boolean(settings.show_counter);
}

function loadItems() {
  try {
    const parsed = JSON.parse(fs.readFileSync(dataFile, "utf8"));
    return Array.isArray(parsed) ? parsed.filter((item) => item && typeof item.text === "string") : [];
  } catch {
    return [];
  }
}

function saveItems() {
  fs.mkdirSync(dataDir, { recursive: true });
  const temp = dataFile + ".tmp";
  fs.writeFileSync(temp, JSON.stringify(items, null, 2), "utf8");
  fs.renameSync(temp, dataFile);
}

function buildPanel() {
  const blocks = [];
  const moodHints = {
    calm: "Спокойный режим: меньше лишних движений.",
    focus: "Режим фокуса: сейчас хорошее время для одной важной задачи.",
    creative: "Творческий режим: записывайте идеи, пока они свежи.",
  };
  blocks.push({
    type: "stats",
    items: [
      ...(settings.show_counter ? [{ label: "Всего записей", value: String(items.length) }] : []),
      { label: "На панели", value: `до ${settings.items_limit}` },
    ],
  });
  blocks.push({
    type: "callout",
    tone: "info",
    title: String(settings.title || DEFAULTS.title),
    text: moodHints[settings.mood] || moodHints.calm,
  });
  blocks.push({
    type: "list",
    title: "Последние записи",
    empty: "Записей пока нет. Нажмите «Добавить запись» — это пример действия с формой.",
    items: items.slice(0, settings.items_limit).map((item) => ({
      title: item.text,
      subtitle: new Date(item.createdAt).toLocaleString("ru-RU"),
    })),
  });
  return { blocks };
}

function runAction(action, inputs) {
  if (action === "add_item") {
    const text = String(inputs?.text ?? "").trim();
    if (!text) throw rpcError(-32602, "Текст записи не может быть пустым.");
    if (text.length > 500) throw rpcError(-32602, "Запись длиннее 500 символов.");
    items.unshift({ id: randomUUID(), text, createdAt: Date.now() });
    saveItems();
    return { message: "Запись добавлена" };
  }
  if (action === "clear_items") {
    const count = items.length;
    items = [];
    saveItems();
    return { message: count > 0 ? `Удалено записей: ${count}` : "Записей и так не было" };
  }
  throw rpcError(-32601, `Неизвестное действие: ${action}`);
}

function handleRequest(request) {
  const { method, params = {} } = request;
  switch (method) {
    case "initialize": {
      dataDir = String(params?.module?.dataDir ?? "");
      if (!dataDir) throw rpcError(-32602, "Хаб не передал каталог данных модуля.");
      fs.mkdirSync(dataDir, { recursive: true });
      dataFile = path.join(dataDir, "items.json");
      applySettings(params.settings);
      items = loadItems();
      console.error(`[template] initialized, items=${items.length}`); // stderr only!
      return { ready: true };
    }
    case "ping":
      return { pong: true };
    case "call": {
      const operation = params.method;
      const operationParams = params.params || {};
      if (operation === "getPanel") return buildPanel();
      if (operation === "runAction") {
        return runAction(String(operationParams.action || ""), operationParams.inputs || {});
      }
      throw rpcError(-32601, `Неизвестный метод: ${operation}`);
    }
    case "shutdown":
      setTimeout(() => process.exit(0), 10);
      return { ok: true };
    default:
      throw rpcError(-32601, `Неизвестный метод: ${method}`);
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
process.stdin.on("end", () => process.exit(0));

rl.on("line", (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let message;
  try {
    message = JSON.parse(trimmed);
  } catch {
    console.error("[template] ignored malformed JSON");
    return;
  }
  if (message.id === undefined || message.id === null) {
    if (message.method === "settingsChanged") applySettings(message.params?.settings);
    return;
  }
  try {
    const result = handleRequest(message);
    send({ jsonrpc: "2.0", id: message.id, result });
  } catch (error) {
    send({
      jsonrpc: "2.0",
      id: message.id,
      error: {
        code: Number.isInteger(error.code) ? error.code : -32603,
        message: error.message || "Внутренняя ошибка модуля",
      },
    });
  }
});

process.on("uncaughtException", (error) => {
  console.error("[template] uncaught exception", error);
});
