import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { zipSync } from "fflate";

const EXCLUDED_DIRS = new Set([".git", ".github", "node_modules", "dist", ".cache", "__pycache__", ".idea", ".vscode"]);
const EXCLUDED_FILES = new Set([".DS_Store", "Thumbs.db", "desktop.ini"]);
const EXCLUDED_EXTENSIONS = new Set([".log", ".dhmod", ".zip"]);

function collectFiles(root, relative = "", files = []) {
  const dir = path.join(root, relative);
  const entries = fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
  for (const entry of entries) {
    const rel = path.posix.join(relative.split(path.sep).join("/"), entry.name);
    if (entry.isSymbolicLink()) continue;
    if (entry.isDirectory()) {
      if (EXCLUDED_DIRS.has(entry.name)) continue;
      collectFiles(root, rel, files);
    } else if (entry.isFile()) {
      if (EXCLUDED_FILES.has(entry.name)) continue;
      if (EXCLUDED_EXTENSIONS.has(path.extname(entry.name).toLowerCase())) continue;
      files.push(rel);
    }
  }
  return files;
}

export function sha256Hex(buffer) {
  return createHash("sha256").update(buffer).digest("hex");
}

/**
 * Packs a module folder into a `.dhmod` archive.
 * Returns `{ id, version, fileName, bytes, sha256, manifest }`.
 */
export function packModule(moduleDir, options = {}) {
  const root = path.resolve(moduleDir);
  const manifestPath = path.join(root, "module.json");
  if (!fs.existsSync(manifestPath)) {
    throw new Error(`В ${root} нет module.json`);
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  for (const field of ["id", "name", "version"]) {
    if (!manifest[field] || typeof manifest[field] !== "string") {
      throw new Error(`module.json: не заполнено поле ${field}`);
    }
  }
  if (!/^[a-z0-9][a-z0-9._-]{2,79}$/.test(manifest.id) || !manifest.id.includes(".")) {
    throw new Error(`module.json: id «${manifest.id}» должен быть в формате reverse-DNS (например, com.example.notes)`);
  }
  if (!/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(manifest.version)) {
    throw new Error(`module.json: version «${manifest.version}» должна быть в формате SemVer, например 1.0.0`);
  }
  const files = collectFiles(root);
  if (!files.includes("module.json")) throw new Error("module.json отсутствует в корне пакета");
  const entries = {};
  for (const rel of files) {
    entries[rel] = new Uint8Array(fs.readFileSync(path.join(root, ...rel.split("/"))));
  }
  const zipped = Buffer.from(zipSync(entries, { level: 9 }));
  const fileName = options.fileName || `${manifest.id}-${manifest.version}.dhmod`;
  const outDir = path.resolve(options.outDir || "dist/modules");
  fs.mkdirSync(outDir, { recursive: true });
  const outPath = path.join(outDir, fileName);
  fs.writeFileSync(outPath, zipped);
  return {
    id: manifest.id,
    name: manifest.name,
    version: manifest.version,
    fileName,
    outPath,
    bytes: zipped.length,
    files: files.length,
    sha256: sha256Hex(zipped),
    manifest,
  };
}

export function writeChecksumFile(dir, entries) {
  fs.mkdirSync(dir, { recursive: true });
  const lines = entries.map(({ fileName, sha256 }) => `${sha256} *${fileName}`);
  const file = path.join(dir, "SHA256SUMS.txt");
  fs.writeFileSync(file, lines.join("\n") + "\n", "utf8");
  return file;
}
