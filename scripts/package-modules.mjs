#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { packModule, writeChecksumFile } from "./lib/pack.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const modulesDir = path.join(root, "modules");
const args = process.argv.slice(2);
const bundled = args.includes("--bundled");

const dirs = fs
  .readdirSync(modulesDir, { withFileTypes: true })
  .filter((entry) => entry.isDirectory() && fs.existsSync(path.join(modulesDir, entry.name, "module.json")))
  .map((entry) => entry.name)
  .sort();

if (bundled) {
  // The Rust binary embeds these two demo packages by their short names.
  const bundledOut = path.join(root, "hub", "bundled");
  fs.mkdirSync(bundledOut, { recursive: true });
  for (const name of dirs) {
    const result = packModule(path.join(modulesDir, name), { outDir: bundledOut, fileName: `${name}.dhmod` });
    console.log(`[bundled] ${name}.dhmod  ${(result.bytes / 1024).toFixed(1)} КБ  ${result.sha256.slice(0, 12)}…`);
  }
} else {
  const distModules = path.join(root, "dist", "modules");
  fs.mkdirSync(distModules, { recursive: true });
  for (const name of dirs) {
    const releaseDir = path.join(distModules, name);
    const result = packModule(path.join(modulesDir, name), { outDir: releaseDir });
    writeChecksumFile(releaseDir, [{ fileName: result.fileName, sha256: result.sha256 }]);
    console.log(`[release] ${name}: ${result.fileName}  ${(result.bytes / 1024).toFixed(1)} КБ  ${result.sha256.slice(0, 12)}…`);
  }
}
