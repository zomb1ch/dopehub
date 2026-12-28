#!/usr/bin/env node
import path from "node:path";
import process from "node:process";
import { packModule } from "./lib/pack.mjs";

function usage() {
  console.error("Использование: node scripts/package-module.mjs <папка-модуля> [--out <папка>]");
}

const args = process.argv.slice(2);
if (args.length === 0 || args.includes("--help") || args.includes("-h")) {
  usage();
  process.exit(args.length === 0 ? 1 : 0);
}
const moduleDir = args[0];
let outDir = "dist/modules";
const outIndex = args.indexOf("--out");
if (outIndex >= 0) {
  if (!args[outIndex + 1]) {
    usage();
    process.exit(1);
  }
  outDir = args[outIndex + 1];
}
try {
  const result = packModule(moduleDir, { outDir });
  console.log(`Готово: ${path.relative(process.cwd(), result.outPath)}`);
  console.log(`  id: ${result.id}`);
  console.log(`  версия: ${result.version}`);
  console.log(`  файлов: ${result.files}`);
  console.log(`  размер: ${(result.bytes / 1024).toFixed(1)} КБ`);
  console.log(`  sha256: ${result.sha256}`);
} catch (error) {
  console.error(`Ошибка упаковки: ${error.message}`);
  process.exit(1);
}
