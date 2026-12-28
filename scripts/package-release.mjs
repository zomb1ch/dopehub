#!/usr/bin/env node
// Assembles release artifacts from dist/DopeHub.exe.
// Run scripts/build.ps1 (or the GitHub Actions release workflow) first.
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { zipSync } from "fflate";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dist = path.join(root, "dist");
const cargoToml = fs.readFileSync(path.join(root, "hub", "Cargo.toml"), "utf8");
const versionMatch = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);
if (!versionMatch) {
  console.error("Не удалось определить версию из hub/Cargo.toml");
  process.exit(1);
}
const version = versionMatch[1];
const exePath = path.join(dist, "DopeHub.exe");
if (!fs.existsSync(exePath)) {
  console.error("dist/DopeHub.exe не найден. Сначала соберите приложение (scripts/build.ps1).");
  process.exit(1);
}

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const read = (...parts) => fs.readFileSync(path.join(root, ...parts));
const text = (data) => new TextEncoder().encode(data);
const utf8Bom = (data) => Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from(data, "utf8")]);

const quickReadme = `DopeHub ${version} — модульный хаб для Windows
================================================

КАК ЗАПУСТИТЬ
  Портативный режим: запустите DopeHub.exe. Данные будут храниться в папке data рядом с программой
  (в этом архиве уже есть файл portable.flag).

  Установка для пользователя (без прав администратора):
  запустите Install.cmd. Приложение будет установлено в %LOCALAPPDATA%\\Programs\\DopeHub,
  появятся ярлыки на рабочем столе и в меню «Пуск», а также пункт удаления в параметрах Windows.
  Ярлыки создаются стандартными средствами Windows и могут выглядеть как обычный значок приложения.

ПЕРВЫЙ ЗАПУСК
  1. Встроенные демо-модули уже установлены:
       - «Часы и аптайм» — отдельная программа со своим окном (кнопка «Запустить»);
       - «Расширения файлов» — обратимый твик Проводника (кнопка «Применить твик»).
     Оба работают на встроенном Windows PowerShell; Node.js не требуется.
  2. GitHub уже настроен: хаб — zomb1ch/dopehub, каталог — zomb1ch/dopehub-catalog.
     В «Настройках → GitHub» можно указать свои репозитории и нажать «Сохранить и обновить каталог».
  3. Свои модули устанавливаются без каталога: «Модули → Установить из GitHub → owner/repo».
     Модуль — это внешняя программа, драйвер или твик Windows, а не панель внутри хаба.

ЧТО НУЖНО ДЛЯ ОБНОВЛЕНИЙ
  Хаб обновляет модули из последнего GitHub Release репозитория модуля. В релизе должны быть:
    - файл .dhmod, упакованный из папки модуля (module.json в корне архива);
    - SHA256SUMS.txt с контрольной суммой этого файла.
  Тег релиза vX.Y.Z должен совпадать с version в module.json.
  Для самообновления хаба в релизе нужны DopeHub.exe и SHA256SUMS.txt.

ИНСТРУКЦИИ
  docs/MODULE_GUIDE.md — руководство разработчика: program / tweak / driver, манифест, UAC, релизы.
  docs/ARCHITECTURE.md — архитектура, хранение данных, безопасность обновлений.
  docs/SECURITY.md      — модель доверия и ограничения.
  docs/RELEASE.md       — как собрать и опубликовать релиз хаба.

ДАННЫЕ
  %LOCALAPPDATA%\\DopeHub                — обычный режим;
  папка data рядом с DopeHub.exe         — портативный режим (файл portable.flag).
  Переменная DOPE_HUB_DATA_DIR позволяет задать собственный каталог данных.

УДАЛЕНИЕ
  Запустите Uninstall.cmd в папке установки или удалите DopeHub через параметры Windows.
  Пользовательские данные при удалении программы сохраняются.
`;

const commonFiles = {
  "Install.cmd": read("scripts", "installer", "Install.cmd"),
  "install.ps1": read("scripts", "installer", "install.ps1"),
  "Uninstall.cmd": read("scripts", "installer", "Uninstall.cmd"),
  "uninstall.ps1": read("scripts", "installer", "uninstall.ps1"),
  "version.txt": text(version + "\n"),
  "README.txt": utf8Bom(quickReadme),
  "docs/MODULE_GUIDE.md": read("docs", "MODULE_GUIDE.md"),
  "docs/ARCHITECTURE.md": read("docs", "ARCHITECTURE.md"),
  "docs/SECURITY.md": read("docs", "SECURITY.md"),
  "docs/RELEASE.md": read("docs", "RELEASE.md"),
};

function makeZip(files, outPath) {
  const entries = {};
  for (const [name, data] of Object.entries(files)) {
    entries[name] = new Uint8Array(data);
  }
  const archive = Buffer.from(zipSync(entries, { level: 9 }));
  fs.writeFileSync(outPath, archive);
  return archive;
}

const exe = fs.readFileSync(exePath);
const loaderPath = path.join(dist, "WebView2Loader.dll");
const loaderFiles = fs.existsSync(loaderPath) ? { "WebView2Loader.dll": fs.readFileSync(loaderPath) } : {};
const portableName = `DopeHub-${version}-portable.zip`;
const setupName = `DopeHub-${version}-setup.zip`;

const portable = makeZip(
  { "DopeHub.exe": exe, ...loaderFiles, "portable.flag": new Uint8Array(0), ...commonFiles },
  path.join(dist, portableName),
);
const setup = makeZip({ "DopeHub.exe": exe, ...loaderFiles, ...commonFiles }, path.join(dist, setupName));

// Keep a copy of the developer docs and README next to release artifacts.
for (const file of ["README.md", "docs/MODULE_GUIDE.md", "docs/ARCHITECTURE.md", "docs/SECURITY.md", "docs/RELEASE.md"]) {
  const source = path.join(root, ...file.split("/"));
  if (fs.existsSync(source)) {
    const target = path.join(dist, file);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.copyFileSync(source, target);
  }
}

const checksumEntries = [
  { fileName: "DopeHub.exe", sha256: sha256(exe) },
  { fileName: portableName, sha256: sha256(portable) },
  { fileName: setupName, sha256: sha256(setup) },
];
const checksums = checksumEntries.map(({ fileName, sha256: hash }) => `${hash} *${fileName}`).join("\n") + "\n";
fs.writeFileSync(path.join(dist, "SHA256SUMS.txt"), checksums, "utf8");

console.log(`[release] DopeHub ${version}`);
for (const entry of checksumEntries) {
  console.log(`  ${entry.fileName.padEnd(38)} ${String(fs.statSync(path.join(dist, entry.fileName)).size).padStart(9)} B  ${entry.sha256.slice(0, 12)}…`);
}
console.log(`  SHA256SUMS.txt`);
