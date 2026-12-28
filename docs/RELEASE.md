# Сборка и публикация DopeHub 0.2

## 1. Версия

Версия хаба хранится в `hub/Cargo.toml` (`[package] version`). Перед релизом поднимите её по
SemVer, обновите при необходимости `package.json`/`ui/package.json` и `CHANGELOG.md`. Тег
релиза — `vX.Y.Z` — должен совпадать с версией из `Cargo.toml`.

## 2. Локальная сборка на Windows

Требования для сборки:

- Windows 10/11 x64 с WebView2 Runtime (в Windows 11 уже есть);
- Node.js 20.19+ (или 22.12+) — только для сборки UI и упаковки модулей;
- Rust 1.92+ (wry/tao используют edition 2024). Рекомендуется MSVC toolchain и Visual Studio
  Build Tools; поддерживается GNU-тулчейн с MinGW-w64 (gcc, binutils).

Node.js **не нужен** для работы демо-модулей: «Часы и аптайм» и «Расширения файлов» используют
встроенный Windows PowerShell.

```powershell
npm install
npm --prefix ui install
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
```

Скрипт:

1. собирает UI (`tsc --noEmit` + Vite single-file) в `hub/resources/index.html`;
2. упаковывает встроенные демо-модули (`clock`, `extensions`) в `hub/bundled/*.dhmod`;
3. запускает `cargo build -p dopehub --release`;
4. копирует `DopeHub.exe` (и `WebView2Loader.dll`, если он нужен GNU-сборке) в `dist/`;
5. пересобирает `dist/modules/<name>/`;
6. формирует `dist/DopeHub-<version>-portable.zip`, `dist/DopeHub-<version>-setup.zip`,
   `dist/SHA256SUMS.txt` и копии документации.

Отладочный запуск: `scripts/dev.ps1` (собирает debug, запускает с `DOPE_HUB_DATA_DIR=<repo>/.dev-data`,
открывает DevTools WebView). Полный набор проверок: `scripts/test.ps1` (UI, DOM-тесты, Rust-тесты,
smoke-тесты модулей).

> В рабочем каталоге этого задания использовался локальный GNU-тулчейн в `.cache/tools` (не
> входит в git); `scripts/env.ps1` подхватывает его автоматически. Для пользователей и CI
> используется штатный MSVC-тулчейн.

## 3. Артефакты релиза

| Файл | Назначение |
|---|---|
| `DopeHub.exe` | Основной исполняемый файл; его скачивает самообновление. Официальная MSVC-сборка самодостаточна. |
| `DopeHub-<version>-portable.zip` | Портативная сборка: exe, `portable.flag`, установщик, документация. |
| `DopeHub-<version>-setup.zip` | Установщик для пользователя: `Install.cmd`, скрипты, exe, документация. |
| `SHA256SUMS.txt` | Контрольные суммы `DopeHub.exe` и архивов; обязателен для автообновления. |
| `dist/modules/...` | Пакеты `.dhmod` и суммы демо-модулей — для их собственных релизов (в релиз хаба не входят). |

Для самообновления хаб ищет в последнем релизе `DopeHub.exe` и `SHA256SUMS.txt` со строкой для
него. Архивы `.zip` — для людей.

Установка: пользователь распаковывает `DopeHub-<version>-setup.zip`, запускает `Install.cmd`.
Скрипт копирует `DopeHub.exe` (и `WebView2Loader.dll`, если он есть) и файлы удаления в
`%LOCALAPPDATA%\Programs\DopeHub`, создаёт ярлыки на рабочем столе и в «Пуск», регистрирует
запись в `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\DopeHub` и запускает хаб.
Права администратора не требуются; данные лежат отдельно в `%LOCALAPPDATA%\DopeHub`.

Самообновление заменяет только `DopeHub.exe`. Если в новой версии изменился `WebView2Loader.dll`
(смена способа сборки), нужен новый установщик.

## 4. GitHub Actions

- `.github/workflows/ci.yml` — сборка UI, DOM-тесты, Rust-тесты, smoke-тесты на push/PR.
- `.github/workflows/release.yml` — по тегу `v*`: тесты, release-сборка MSVC, упаковка,
  публикация GitHub Release с `DopeHub.exe`, архивами и `SHA256SUMS.txt`.

Workflow запускается и при создании тега через `gh release create` для пользовательского
токена. Если релиз уже создан вручную, workflow обновит его вложения.

Релиз модулей (отдельные репозитории `dopehub-clock`, `dopehub-file-extensions`): тег `vX.Y.Z`
→ workflow `Release module` собирает `.dhmod` и `SHA256SUMS.txt` и публикует релиз модуля.

## 5. Чек-лист перед релизом

- [ ] `hub/Cargo.toml` version = тег без `v`; версии в `package.json`/`ui/package.json` согласованы.
- [ ] `npm --prefix ui run build` и `npm run test:ui` проходят.
- [ ] `cargo test -p dopehub` и `node scripts/smoke-modules.mjs` зелёные.
- [ ] `scripts/build.ps1` завершён, артефакты в `dist/`.
- [ ] SHA-256 в `dist/SHA256SUMS.txt` совпадают с файлами.
- [ ] Проверен запуск на чистой папке данных: демо-модули установились, «Часы» запускаются,
      твик не применён до нажатия кнопки.
- [ ] Проверены установка/удаление твика, запуск/остановка программы, установка из GitHub.
- [ ] Проверено обновление: применённого твика (revert → замена → требуется применить заново) и
      программы.
- [ ] Обновлены `CHANGELOG.md`, каталог, README.

## 6. Откат

Хаб считает актуальным только `releases/latest`. Чтобы откатить релиз, опубликуйте исправляющий
релиз с большей версией или удалите более новый. Уже установленные модули автоматически не
откатываются; пользователь может установить предыдущий `.dhmod`/`.exe` вручную.
