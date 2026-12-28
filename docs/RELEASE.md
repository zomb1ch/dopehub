# Сборка и публикация DopeHub

## 1. Версия

Версия хаба хранится в `hub/Cargo.toml` (`[package] version`). Перед релизом:

1. Поднимите версию по SemVer (например, `0.1.0` → `0.1.1` или `0.2.0`).
2. Обновите при необходимости `ui/package.json` и `CHANGELOG.md`.
3. Убедитесь, что тег будет вида `vX.Y.Z` — он должен совпадать с версией из `Cargo.toml`.

## 2. Локальная сборка на Windows

Требования:

- Windows 10/11 x64 с WebView2 Runtime (в Windows 11 установлен по умолчанию);
- Node.js 20.19+ (или 22.12+);
- Rust 1.92+ (edition 2024 в зависимостях wry/tao). Рекомендуется MSVC toolchain
  (`stable-x86_64-pc-windows-msvc`) и Visual Studio Build Tools; также поддерживается GNU
  toolchain при наличии MinGW-w64 (gcc, binutils, as).
- Для запуска демо-модулей — Node.js 18+ в `PATH` (тот же Node подходит).

Команды:

```powershell
npm install
npm --prefix ui install
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
```

Скрипт:

1. собирает UI (`tsc --noEmit` + Vite single-file) в `hub/resources/index.html`;
2. упаковывает встроенные демо-модули в `hub/bundled/*.dhmod`;
3. запускает `cargo build -p dopehub --release`;
4. копирует `DopeHub.exe` в `dist/DopeHub.exe` (и `WebView2Loader.dll`, если он нужен сборке);
5. пересобирает `dist/modules/<name>/`;
6. формирует `dist/DopeHub-<version>-portable.zip`, `dist/DopeHub-<version>-setup.zip` и
   `dist/SHA256SUMS.txt`.

Для отладочной сборки:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev.ps1
```

Скрипт собирает debug-версию, запускает её с `DOPE_HUB_DATA_DIR=<repo>/.dev-data` (если
переменная не задана) и оставляет DevTools WebView доступными.

> Примечание для окружений без MSVC. В этом рабочем каталоге использовался локальный
> GNU-тулчейн (`.cache/tools`, не входит в поставку и игнорируется git). `scripts/env.ps1`
> автоматически подхватывает его, если находит. Для обычных пользователей и CI используется
> штатный MSVC-тулчейн.

## 3. Артефакты релиза

В `dist/`:

| Файл | Назначение |
|---|---|
| `DopeHub.exe` | Основной исполняемый файл. Его скачивает самообновление. |
| `WebView2Loader.dll` | Загрузчик WebView2 для GNU-сборки; кладётся рядом с exe и входит в архивы. При MSVC-сборке может отсутствовать. |
| `DopeHub-<version>-portable.zip` | Портативная сборка: exe (+ загрузчик WebView2), `portable.flag`, установщик, документация. |
| `DopeHub-<version>-setup.zip` | Установщик для пользователя: `Install.cmd` + скрипты + exe (+ загрузчик WebView2). |
| `SHA256SUMS.txt` | Контрольные суммы `DopeHub.exe` и архивов. Обязателен для автообновления. |
| `modules/<name>/<id>-<version>.dhmod` + `SHA256SUMS.txt` | Пакеты демо-модулей (для их собственных релизов). |
| `README.md`, `docs/*.md` | Копии документации. |

Важно: для самообновления хаб ищет в релизе именно `DopeHub.exe` и `SHA256SUMS.txt` со
строкой для него. Архивы `.zip` — для людей; обновление их не использует.

Самообновление заменяет только `DopeHub.exe`. Если в новой версии изменился загрузчик
`WebView2Loader.dll` (это возможно при смене версии `webview2-com` или переходе между GNU- и
MSVC-сборками), пользователям нужно поставить новый установщик. Для обычных релизов с тем же
способом сборки загрузчик остаётся совместимым. Для публикации в интернете рекомендуется
подписывать `DopeHub.exe` сертификатом Authenticode, чтобы снизить предупреждения SmartScreen.

### Установка для пользователя

1. Пользователь распаковывает `DopeHub-<version>-setup.zip` в любую папку.
2. Запускает `Install.cmd`.
3. Скрипт копирует `DopeHub.exe`, `WebView2Loader.dll` (если есть) и файлы удаления в `%LOCALAPPDATA%\Programs\DopeHub`,
   создаёт ярлыки на рабочем столе и в меню «Пуск», регистрирует запись в
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\DopeHub` и запускает приложение.
4. Данные пользователя хранятся отдельно в `%LOCALAPPDATA%\DopeHub` и не удаляются при
   обновлении/удалении программы.

Установка не требует прав администратора. Каталог в `%LOCALAPPDATA%` доступен для записи,
поэтому самообновление работает штатно.

## 4. GitHub Actions

В репозитории лежат workflow:

- `.github/workflows/ci.yml` — сборка UI, тесты Rust, smoke-тесты модулей на каждый push/PR;
- `.github/workflows/release.yml` — сборка и публикация GitHub Release по тегу `v*`.

Релиз:

```powershell
git tag v0.1.0
git push origin v0.1.0
```

Workflow `release.yml`:

1. ставит Node.js 22 и Rust stable (MSVC);
2. собирает UI и встроенные модули;
3. запускает тесты Rust и smoke-тесты;
4. собирает release-бинарник;
5. формирует `dist/DopeHub.exe`, архивы, `SHA256SUMS.txt` и пакеты модулей;
6. создаёт GitHub Release с вложениями.

После публикации:

1. Укажите `owner/repo` этого репозитория в настройках DopeHub как «Репозиторий хаба».
2. Для следующего релиза поднимите версию в `hub/Cargo.toml`, закоммитьте и поставьте новый
   тег `vX.Y.Z`.
3. Проверьте обновление на предыдущей версии: центр обновлений должен показать новую версию,
   скачать её, сверить SHA-256 и перезапустить приложение.

## 5. Чек-лист перед релизом

- [ ] `hub/Cargo.toml` version = тег без `v`.
- [ ] `npm --prefix ui run build` проходит без ошибок типов.
- [ ] `cargo test -p dopehub` — зелёный.
- [ ] `node scripts/smoke-modules.mjs` — зелёный.
- [ ] `scripts/build.ps1` завершён успешно, артефакты в `dist/` на месте.
- [ ] `dist/SHA256SUMS.txt` содержит `DopeHub.exe`, архивы; хеши совпадают с файлами.
- [ ] Проверен запуск `dist/DopeHub.exe` на чистой папке данных (встроенные модули
      установились, UI открывается, ошибок в `logs/hub.log` нет).
- [ ] Проверены установка через `Install.cmd` и удаление через `Uninstall.cmd`.
- [ ] Проверены установка модуля из GitHub, обновление модуля, самообновление хаба.
- [ ] Обновлён `CHANGELOG.md`.
- [ ] В `catalog.json` каталога добавлены новые модули/версии.

## 6. Отдельные релизы модулей

Каждый модуль живёт в своём репозитории и публикует свой GitHub Release (см.
[MODULE_GUIDE.md](MODULE_GUIDE.md), разделы 9–10). В корневом релизе хаба пакеты модулей из
`dist/modules/` приложены для удобства, но хаб обновляет модули только из их собственных
репозиториев, указанных в `repo` или `repoOverrides`.

## 7. Откат

GitHub Release можно удалить или сделать предыдущий релиз последним (draft/delete более
нового). Хаб считает актуальным только `releases/latest`; уже установленные модули/хаб при
этом не откатываются автоматически. Для ручного отката пользователь может установить
предыдущий `.exe`/`.dhmod` или опубликовать исправляющий релиз с большей версией.
