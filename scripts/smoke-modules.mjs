#!/usr/bin/env node
// Static validation of the example external modules: manifest schema v2,
// kind-specific lifecycle hooks and referenced local scripts. It never runs
// programs, drivers or Windows tweaks, so it is safe for CI and local checks.
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const modulesDir = path.join(root, "modules");
const kinds = {
  program: ["run"],
  tweak: ["apply", "revert"],
  driver: ["install", "uninstall"],
};

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function hookFileExists(moduleDir, hook) {
  const candidates = [];
  if (hook.command && /[\\/]/.test(hook.command)) candidates.push(hook.command);
  for (const arg of hook.args || []) {
    if (/\.(ps1|cmd|bat|exe|mjs|cjs|js|py)$/i.test(arg)) candidates.push(arg);
  }
  for (const candidate of candidates) {
    if (path.isAbsolute(candidate)) continue;
    const resolved = path.resolve(moduleDir, candidate);
    assert(resolved.startsWith(moduleDir + path.sep), `${hook.command}: путь выходит за пределы модуля: ${candidate}`);
    assert(fs.existsSync(resolved), `не найден файл команды: ${candidate}`);
  }
}

const dirs = fs
  .readdirSync(modulesDir, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name)
  .sort();

assert(dirs.length > 0, "в modules/ нет ни одного модуля");
let failed = 0;
for (const name of dirs) {
  const moduleDir = path.join(modulesDir, name);
  const manifestPath = path.join(moduleDir, "module.json");
  try {
    assert(fs.existsSync(manifestPath), "нет module.json");
    const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    assert(manifest.schemaVersion === 2, "schemaVersion должен быть 2");
    assert(/^[a-z0-9][a-z0-9._-]{2,79}$/.test(manifest.id) && manifest.id.includes("."), "некорректный reverse-DNS id");
    assert(/^\d+\.\d+\.\d+/.test(manifest.version), "version должна быть SemVer");
    const required = kinds[manifest.kind];
    assert(required, `неизвестный kind: ${manifest.kind}`);
    for (const hookName of required) {
      const hook = manifest[hookName];
      assert(hook && typeof hook.command === "string" && hook.command.trim(), `нет обязательной команды ${hookName}`);
      assert(!hook.elevation || ["none", "admin"].includes(hook.elevation), `${hookName}.elevation: none или admin`);
      hookFileExists(moduleDir, hook);
    }
    const otherHooks = ["run", "apply", "revert", "install", "uninstall"].filter((hook) => !required.includes(hook));
    for (const hook of otherHooks) assert(!(hook in manifest), `для kind=${manifest.kind} поле ${hook} запрещено`);
    assert(Boolean(manifest.name && manifest.summary), "не заполнены name/summary");
    console.log(`[smoke] ${name} (${manifest.id} ${manifest.version}, ${manifest.kind}): OK`);
  } catch (error) {
    failed += 1;
    console.error(`[smoke] ${name}: FAILED — ${error.message}`);
  }
}
process.exit(failed > 0 ? 1 : 0);
