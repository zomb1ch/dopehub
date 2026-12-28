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
  Build Tools; поддерживается GNU-тулчейн с MinGW-w64 (gcc, binutils);
- Inno Setup 6.7+ (`ISCC.exe`) — для EXE-установщика. Можно установить обычным способом или
  скачать портативный компилятор в кэш разработки:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install-inno.ps1 -Dir .cache\tools\innosetup-portable
```

`scripts/env.ps1` автоматически подхватывает `ISCC.exe` из `.cache/tools/innosetup-portable`
(или переменную `INNO_SETUP_ISCC`). Без компилятора сборка завершится ошибкой; чтобы собрать
только `DopeHub.exe` и portable-архив, используйте `scripts/build.ps1 -SkipInstaller`.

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
6. формирует `dist/DopeHub-<version>-portable.zip`;
7. компилирует `scripts/installer/DopeHub.iss` через `ISCC.exe` в
   `dist/DopeHub-<version>-setup.exe`;
8. пишет `dist/SHA256SUMS.txt` и копии документации/README.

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
| `DopeHub-<version>-portable.zip` | Портативная сборка: exe, `portable.flag`, README, лицензия и документация. Данные — в `data` рядом с exe. |
| `DopeHub-<version>-setup.exe` | Установщик для текущего пользователя (Inno Setup, русский мастер): `%LOCALAPPDATA%\Programs\DopeHub`, ярлыки в «Пуск» и на рабочем столе, удаление в параметрах Windows. |
| `SHA256SUMS.txt` | Контрольные суммы `DopeHub.exe`, portable-архива и setup-установщика; строка для `DopeHub.exe` обязательна для автообновления. |
| `dist/modules/...` | Пакеты `.dhmod` и суммы демо-модулей — для их собственных релизов (в релиз хаба не входят). |

Для самообновления хаб ищет в последнем релизе `DopeHub.exe` и `SHA256SUMS.txt` со строкой для
него. Архивы и установщик — для людей.

Установка: пользователь запускает `DopeHub-<version>-setup.exe` и проходит мастер на русском.
Права администратора не требуются. Установщик копирует `DopeHub.exe` (и `WebView2Loader.dll`,
если он есть), README, лицензию, версию и `docs/` в `%LOCALAPPDATA%\Programs\DopeHub`, создаёт
ярлыки, регистрирует штатное удаление (Inno Setup, ключ
`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{B6C4A7D1-2E5F-4A8B-9C3D-7E1F5A2B6C8D}_is1`)
и по желанию запускает хаб после установки. При установке поверх старой версии из ZIP удаляются
файлы `Install.cmd`/`install.ps1`/`Uninstall.cmd`/`uninstall.ps1` и прежняя запись удаления
`...\Uninstall\DopeHub`; пользовательские данные в `%LOCALAPPDATA%\DopeHub` не затрагиваются.

`CloseApplications=force`: если хаб запущен (в том числе свёрнут в трей), Inno Setup через Windows
Restart Manager предложит закрыть его и при необходимости закроет принудительно. Запущенные
программы модулей при этом не завершаются (они отдельные процессы). Тихая установка
(`/VERYSILENT`) закрывает запущенный хаб без вопросов; для тестовых сценариев, когда хаб трогать
нельзя, используйте `/NOCLOSEAPPLICATIONS`.

Перед удалением `InitializeUninstall` в `.iss` проверяет мьютекс `Local\DopeHub.Single`, вызывает
`{app}\DopeHub.exe --quit` и до 5 секунд ждёт завершения хаба (включая скрытое в трее окно).
Команда `--quit` только сигналит именованное событие `Local\DopeHub.Quit`; если хаб не запущен,
она завершается с кодом 1. Если запущена очень старая версия без поддержки `--quit`,
деинсталлятор покажет стандартное сообщение Windows о занятом файле.

Самообновление заменяет только `DopeHub.exe`. Если в новой версии изменился `WebView2Loader.dll`
(смена способа сборки), нужен новый установщик. Тихая установка: `DopeHub-<version>-setup.exe
/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`; для нестандартного каталога добавьте `/DIR="..."`.

## 4. GitHub Actions

- `.github/workflows/ci.yml` — сборка UI, DOM-тесты, Rust-тесты, smoke-тесты модулей, а также
  установка портативного Inno Setup и smoke-сборка релизных артефактов с заглушкой вместо exe
  (проверяет `.iss` и `scripts/package-release.mjs` на каждом push/PR).
- `.github/workflows/release.yml` — по тегу `v*`: тесты, release-сборка MSVC, установка
  Inno Setup, упаковка и публикация GitHub Release с `DopeHub.exe`,
  `DopeHub-<version>-portable.zip`, `DopeHub-<version>-setup.exe` и `SHA256SUMS.txt`.

Inno Setup скачивается workflow-скриптом `scripts/install-inno.ps1` (портативный режим,
закреплённые версия 6.7.4 и SHA-256). Workflow также запускается вручную (`workflow_dispatch`).

Релиз модулей (отдельные репозитории `dopehub-clock`, `dopehub-file-extensions`): тег `vX.Y.Z`
→ workflow `Release module` собирает `.dhmod` и `SHA256SUMS.txt` и публикует релиз модуля.

## 5. Чек-лист перед релизом

- [ ] `hub/Cargo.toml` version = тег без `v`; версии в `package.json`/`ui/package.json` согласованы.
- [ ] `npm --prefix ui run build` и `npm run test:ui` проходят.
- [ ] `cargo test -p dopehub` и `node scripts/smoke-modules.mjs` зелёные.
- [ ] `scripts/build.ps1` завершён, артефакты в `dist/`, включая `DopeHub-<version>-setup.exe`.
- [ ] SHA-256 в `dist/SHA256SUMS.txt` совпадают с файлами.
- [ ] Проверены установка/удаление EXE-установщика (без администратора), ярлыки и запись в
      «Приложениях», а также очистка старых файлов установки из ZIP.
- [ ] Проверен запуск на чистой папке данных: демо-модули установились, «Часы» запускаются,
      твик не применён до нажатия кнопки.
- [ ] Проверены значок в трее, закрытие окна в трей, повторный запуск (показывает окно) и
      «Выход» из меню трея.
- [ ] Проверено, что новая запись в `catalog.json` появляется после запуска без ручного
      обновления каталога, а при исчерпанном лимите GitHub API установка и проверка обновлений
      продолжают работать через запасной путь без API.
- [ ] Проверены установка/удаление твика, запуск/остановка программы, установка из GitHub.
- [ ] Проверено обновление: применённого твика (revert → замена → требуется применить заново) и
      программы.
- [ ] Обновлены `CHANGELOG.md`, каталог, README.

## 6. Откат

Хаб считает актуальным только `releases/latest`. Чтобы откатить релиз, опубликуйте исправляющий
релиз с большей версией или удалите более новый. Уже установленные модули автоматически не
откатываются; пользователь может установить предыдущий `.dhmod`/`.exe` вручную.

## 7. Ограничения

- Визуальная работа окна, трея и мастера установки не проверяется в песочнице, где запрещены
  именованные каналы WebView2 и запись в ключи удаления HKCU. Компиляция установщика, состав
  файлов и откат при ошибке проверяются; полный цикл установки/удаления — вручную на рабочем
  столе. Smoke-проверка упаковки в CI компилирует установщик с заглушкой вместо exe и не
  запускает его.
