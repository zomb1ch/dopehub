#!/usr/bin/env node
// Protocol smoke tests for the example modules and the template backend.
//
// The tests pre-write a deterministic JSON-RPC dialogue, run the backend with
// file-backed stdio (no named pipes, so they also work in restricted sandboxes)
// and validate the protocol responses. Interactive lifecycle tests live in the
// Rust test-suite (hub/src/runtime.rs).
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "dopehub-smoke-"));

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function runDialogue(name, script, steps, dataDir, validate) {
  let nextId = 1;
  const requests = [];
  const lines = [];
  for (const step of steps) {
    if (step.notification) {
      requests.push({ notification: step });
      lines.push(JSON.stringify({ jsonrpc: "2.0", method: step.method, params: step.params }));
    } else {
      const id = nextId++;
      const request = { id, ...step };
      requests.push(request);
      lines.push(JSON.stringify({ jsonrpc: "2.0", id, method: step.method, params: step.params }));
    }
  }
  const ioDir = path.join(tmpRoot, name + "-io");
  fs.mkdirSync(ioDir, { recursive: true });
  const inFile = path.join(ioDir, "stdin.jsonl");
  const outFile = path.join(ioDir, "stdout.log");
  const errFile = path.join(ioDir, "stderr.log");
  fs.writeFileSync(inFile, lines.join("\n") + "\n");
  fs.writeFileSync(outFile, "");
  fs.writeFileSync(errFile, "");
  const inFd = fs.openSync(inFile, "r");
  const outFd = fs.openSync(outFile, "w");
  const errFd = fs.openSync(errFile, "w");
  let result;
  try {
    result = spawnSync(process.execPath, [script], {
      stdio: [inFd, outFd, errFd],
      timeout: 10000,
      windowsHide: true,
    });
  } finally {
    for (const fd of [inFd, outFd, errFd]) {
      try {
        fs.closeSync(fd);
      } catch {
        // ignore
      }
    }
  }
  const stdout = fs.readFileSync(outFile, "utf8");
  const stderr = fs.readFileSync(errFile, "utf8");
  if (result.error) throw new Error(`spawn failed: ${result.error.message}`);
  if (result.status !== 0) {
    throw new Error(`backend exited with code ${result.status}. stderr:\n${stderr.split("\n").slice(-8).join("\n")}`);
  }
  const responses = new Map();
  const stdoutErrors = [];
  for (const raw of stdout.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      stdoutErrors.push(line);
      continue;
    }
    if (message.id !== undefined) responses.set(message.id, message);
    else stdoutErrors.push(line);
  }
  if (stdoutErrors.length > 0) {
    throw new Error(`non-protocol stdout detected: ${stdoutErrors.join(" | ")}`);
  }
  const context = {
    responses: requests.filter((request) => request.id !== undefined).map((request) => responses.get(request.id)),
    byId: (id) => responses.get(id),
    dataDir,
    stderr,
  };
  validate(context);
}

const baseInit = (id, version, dataDir, settings) => ({
  method: "initialize",
  params: { settings, module: { id, version, dataDir }, hubVersion: "0.1.0" },
});
const shutdown = { method: "shutdown", params: {} };

const cases = [
  {
    name: "notes",
    script: path.join(root, "modules", "notes", "backend", "index.mjs"),
    steps: (dataDir) => [
      baseInit("com.dopehub.notes", "1.0.0", dataDir, {
        sort_order: "newest",
        pinned_first: true,
        default_pinned: false,
        show_preview: true,
        max_preview: 4,
      }),
      { method: "ping", params: {} },
      { method: "call", params: { method: "getPanel", params: {} } },
      { method: "call", params: { method: "runAction", params: { action: "add_note", inputs: { text: "Первая заметка" } } } },
      { method: "call", params: { method: "getPanel", params: {} } },
      {
        notification: true,
        method: "settingsChanged",
        params: { settings: { max_preview: 3, default_pinned: true, pinned_first: true, show_preview: true } },
      },
      { method: "call", params: { method: "runAction", params: { action: "add_note", inputs: { text: "Закреплённая" } } } },
      { method: "call", params: { method: "runAction", params: { action: "add_note", inputs: { text: "   " } } } },
      { method: "call", params: { method: "getPanel", params: {} } },
      { method: "call", params: { method: "runAction", params: { action: "clear_notes", inputs: {} } } },
      { method: "call", params: { method: "getPanel", params: {} } },
      shutdown,
    ],
    validate({ responses, dataDir }) {
      const [init, ping, panel0, added0, panel1, addedPinned, addedEmpty, panel2, cleared, panel3, shutdownResponse] = responses;
      assert(init.result?.ready === true, "notes: initialize did not return ready=true");
      assert(ping.result?.pong === true, "notes: ping failed");
      assert(panel0.result?.blocks?.[0]?.type === "stats", "notes: expected stats block");
      assert(typeof added0.result?.message === "string", "notes: add_note did not return a message");
      const list1 = panel1.result.blocks.find((block) => block.type === "list");
      assert(list1.items.length === 1 && list1.items[0].title === "Первая заметка", "notes: new note missing from panel");
      assert(typeof addedPinned.result?.message === "string", "notes: second add failed after settingsChanged");
      assert(addedEmpty.error && /пуст/i.test(addedEmpty.error.message), "notes: empty note should be rejected");
      const list2 = panel2.result.blocks.find((block) => block.type === "list");
      assert(list2.items.length === 2, "notes: expected two notes after settingsChanged");
      assert(list2.items.some((item) => item.title === "Закреплённая" && /Закреплено/i.test(item.badge || "")), "notes: default_pinned setting was not applied");
      assert(typeof cleared.result?.message === "string", "notes: clear_notes failed");
      const list3 = panel3.result.blocks.find((block) => block.type === "list");
      assert(list3.items.length === 0, "notes: notes remained after clear");
      assert(shutdownResponse.result?.ok === true, "notes: shutdown failed");
      const persisted = JSON.parse(fs.readFileSync(path.join(dataDir, "notes.json"), "utf8"));
      assert(Array.isArray(persisted) && persisted.length === 0, "notes: expected empty persisted list after clear");
    },
  },
  {
    name: "pulse",
    script: path.join(root, "modules", "pulse", "backend", "index.mjs"),
    steps: (dataDir) => [
      baseInit("com.dopehub.pulse", "1.0.0", dataDir, { show_cpu: true, show_memory: true, load_threshold: 85, detail_level: "full" }),
      { method: "call", params: { method: "getPanel", params: {} } },
      {
        notification: true,
        method: "settingsChanged",
        params: { settings: { show_cpu: false, show_memory: false, load_threshold: 50, detail_level: "compact" } },
      },
      { method: "call", params: { method: "getPanel", params: {} } },
      { method: "call", params: { method: "runAction", params: { action: "refresh", inputs: {} } } },
      shutdown,
    ],
    validate({ responses }) {
      const [init, fullPanel, compactPanel, refresh, shutdownResponse] = responses;
      assert(init.result?.ready === true, "pulse: initialize failed");
      assert(fullPanel.result.blocks[0].type === "stats" && fullPanel.result.blocks[0].items.length >= 3, "pulse: expected CPU, memory and uptime stats");
      assert(compactPanel.result.blocks[0].items.length === 1, "pulse: hidden CPU/memory still present");
      assert(compactPanel.result.blocks.some((block) => block.type === "callout" && /Краткий режим/.test(block.title || "")), "pulse: compact mode not applied");
      assert(typeof refresh.result?.message === "string", "pulse: refresh action failed");
      assert(shutdownResponse.result?.ok === true, "pulse: shutdown failed");
    },
  },
  {
    name: "template",
    script: path.join(root, "templates", "module-template", "backend", "index.mjs"),
    steps: (dataDir) => [
      baseInit("com.example.myproject", "1.0.0", dataDir, { title: "Тест", show_counter: true, items_limit: 3, mood: "focus" }),
      { method: "call", params: { method: "runAction", params: { action: "add_item", inputs: { text: "Запись шаблона" } } } },
      { method: "call", params: { method: "getPanel", params: {} } },
      { method: "call", params: { method: "runAction", params: { action: "clear_items", inputs: {} } } },
      shutdown,
    ],
    validate({ responses }) {
      const [init, added, panel, cleared, shutdownResponse] = responses;
      assert(init.result?.ready === true, "template: initialize failed");
      assert(typeof added.result?.message === "string", "template: add_item failed");
      assert(JSON.stringify(panel.result).includes("Запись шаблона"), "template: item missing from panel");
      assert(typeof cleared.result?.message === "string", "template: clear_items failed");
      assert(shutdownResponse.result?.ok === true, "template: shutdown failed");
    },
  },
];

for (const testCase of cases) {
  const dataDir = path.join(tmpRoot, testCase.name);
  try {
    runDialogue(testCase.name, testCase.script, testCase.steps(dataDir), dataDir, testCase.validate);
    console.log(`[smoke] ${testCase.name}: OK`);
  } catch (error) {
    console.error(`[smoke] ${testCase.name}: FAILED — ${error.message}`);
    process.exitCode = 1;
  }
}

try {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
} catch {
  // best effort cleanup
}
