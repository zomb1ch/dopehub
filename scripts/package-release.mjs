#!/usr/bin/env node
// Assembles release artifacts from dist/DopeHub.exe:
//   DopeHub-<version>-portable.zip  (portable mode, data next to the exe)
//   DopeHub-<version>-setup.exe     (Inno Setup installer, per-user)
//   SHA256SUMS.txt
// Run scripts/build.ps1 (or the GitHub Actions release workflow) first.
// Pass --require-installer (or DOPE_HUB_REQUIRE_INSTALLER=1) to fail when
// ISCC.exe is unavailable; otherwise the installer is skipped with a warning.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { zipSync } from "fflate";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dist = path.join(root, "dist");
const requireInstaller =
  process.argv.includes("--require-installer") || process.env.DOPE_HUB_REQUIRE_INSTALLER === "1";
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
  (в архиве уже есть файл portable.flag).

  Установщик: запустите DopeHub-${version}-setup.exe. Приложение установится для текущего
  пользователя в %LOCALAPPDATA%\\Programs\\DopeHub без прав администратора. Мастер создаст ярлыки
  в меню «Пуск» и (по желанию) на рабочем столе, а также штатное удаление в параметрах Windows.

ЗНАЧОК В ТРЕЕ
  Закрытие окна (крестиком или Alt+F4) не завершает DopeHub: он остаётся работать в системном трее.
  Щёлкните значок в трее, чтобы открыть окно. Меню значка: «Открыть DopeHub», «Проверить обновления»,
  «Выход». Повторный запуск DopeHub.exe тоже открывает скрытое окно. Запущенные программы модулей
  после выхода из хаба продолжают работать — остановить их можно кнопкой «Остановить».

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
  Для самообновления хаба в релизе нужны DopeHub.exe и SHA256SUMS.txt. Установщик .exe при
  автоматическом обновлении не используется — хаб заменяет только свой исполняемый файл.

ИНСТРУКЦИИ
  docs/MODULE_GUIDE.md — руководство разработчика: program / tweak / driver, манифест, UAC, релизы.
  docs/ARCHITECTURE.md — архитектура, хранение данных, трей, установщик.
  docs/SECURITY.md      — модель доверия и ограничения.
  docs/RELEASE.md       — как собрать и опубликовать релиз хаба.

ДАННЫЕ
  %LOCALAPPDATA%\\DopeHub                — обычный режим (установщик и ручной запуск exe);
  папка data рядом с DopeHub.exe         — портативный режим (файл portable.flag).
  Переменная DOPE_HUB_DATA_DIR позволяет задать собственный каталог данных.

УДАЛЕНИЕ
  «Параметры Windows → Приложения» → DopeHub → Удалить (или unins000.exe в папке установки).
  Пользовательские данные и установленные модули в %LOCALAPPDATA%\\DopeHub сохраняются;
  при необходимости удалите эту папку вручную. Портативную сборку достаточно удалить вместе
  с папкой данных.
`;

// Refresh the release staging files in dist. They feed both the portable zip and
// the installer (the .iss script copies dist\\README.txt, docs, LICENSE, version.txt).
const docs = ["MODULE_GUIDE.md", "ARCHITECTURE.md", "SECURITY.md", "RELEASE.md"];
fs.mkdirSync(path.join(dist, "docs"), { recursive: true });
for (const name of docs) {
  fs.copyFileSync(path.join(root, "docs", name), path.join(dist, "docs", name));
}
fs.copyFileSync(path.join(root, "README.md"), path.join(dist, "README.md"));
const licensePath = path.join(root, "LICENSE");
if (!fs.existsSync(licensePath)) {
  console.error("LICENSE не найден в корне репозитория");
  process.exit(1);
}
fs.copyFileSync(licensePath, path.join(dist, "LICENSE"));
fs.writeFileSync(path.join(dist, "README.txt"), utf8Bom(quickReadme));
fs.writeFileSync(path.join(dist, "version.txt"), version + "\n", "utf8");

const portableName = `DopeHub-${version}-portable.zip`;
const setupName = `DopeHub-${version}-setup.exe`;

// Remove artifacts from earlier runs/versions so dist carries only the current release.
for (const name of fs.readdirSync(dist)) {
  if (name !== portableName && /^DopeHub-.*-(portable\.zip|setup\.exe|setup\.zip)$/i.test(name)) {
    fs.rmSync(path.join(dist, name), { force: true, recursive: true });
  }
}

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
const portable = makeZip(
  {
    "DopeHub.exe": exe,
    ...loaderFiles,
    "portable.flag": new Uint8Array(0),
    "README.txt": fs.readFileSync(path.join(dist, "README.txt")),
    LICENSE: fs.readFileSync(path.join(dist, "LICENSE")),
    "version.txt": fs.readFileSync(path.join(dist, "version.txt")),
    ...Object.fromEntries(docs.map((name) => [`docs/${name}`, fs.readFileSync(path.join(dist, "docs", name))])),
  },
  path.join(dist, portableName),
);

function findIscc() {
  if (process.env.INNO_SETUP_ISCC) {
    return fs.existsSync(process.env.INNO_SETUP_ISCC) ? process.env.INNO_SETUP_ISCC : null;
  }
  const candidates = [];
  for (const dir of (process.env.PATH || "").split(path.delimiter)) {
    if (dir) candidates.push(path.join(dir, "ISCC.exe"));
  }
  const programDirs = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles];
  if (process.env.LOCALAPPDATA) programDirs.push(path.join(process.env.LOCALAPPDATA, "Programs"));
  for (const base of programDirs) {
    if (!base) continue;
    for (const version of ["Inno Setup 6", "Inno Setup 7"]) {
      candidates.push(path.join(base, version, "ISCC.exe"));
    }
  }
  return candidates.find((candidate) => fs.existsSync(candidate)) || null;
}

let setup = null;
const iscc = findIscc();
if (iscc) {
  const issPath = path.join(root, "scripts", "installer", "DopeHub.iss");
  const args = [issPath, `/DAppVersion=${version}`];
  if (Object.keys(loaderFiles).length > 0) args.push("/DIncludeWebView2Loader=1");
  console.log(`[release] Inno Setup: ${iscc}`);
  const result = spawnSync(iscc, args, { cwd: root, stdio: "inherit", windowsHide: true });
  if (result.error) {
    console.error(`[release] Не удалось запустить ISCC.exe: ${result.error.message}`);
    process.exit(1);
  }
  if (result.status !== 0) {
    console.error(`[release] ISCC.exe завершился с кодом ${result.status}`);
    process.exit(1);
  }
  const setupPath = path.join(dist, setupName);
  if (!fs.existsSync(setupPath)) {
    console.error(`[release] Установщик не создан: ${setupPath}`);
    process.exit(1);
  }
  setup = fs.readFileSync(setupPath);
} else if (requireInstaller) {
  console.error(
    "[release] Не найден ISCC.exe (Inno Setup 6.7+). Установите Inno Setup или задайте INNO_SETUP_ISCC, либо запустите build.ps1 с -SkipInstaller.",
  );
  process.exit(1);
} else {
  console.warn(
    "[release] ISCC.exe не найден: EXE-установщик не собран, в SHA256SUMS.txt только DopeHub.exe и portable.zip.",
  );
}

const checksumEntries = [
  { fileName: "DopeHub.exe", sha256: sha256(exe) },
  { fileName: portableName, sha256: sha256(portable) },
];
if (setup) checksumEntries.push({ fileName: setupName, sha256: sha256(setup) });
const checksums = checksumEntries.map(({ fileName, sha256: hash }) => `${hash} *${fileName}`).join("\n") + "\n";
fs.writeFileSync(path.join(dist, "SHA256SUMS.txt"), checksums, "utf8");

console.log(`[release] DopeHub ${version}`);
for (const entry of checksumEntries) {
  console.log(
    `  ${entry.fileName.padEnd(38)} ${String(fs.statSync(path.join(dist, entry.fileName)).size).padStart(9)} B  ${entry.sha256.slice(0, 12)}…`,
  );
}
console.log(`  SHA256SUMS.txt`);
