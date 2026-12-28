# Шаблон внешнего модуля DopeHub

Модуль DopeHub 0.2+ — это **самостоятельная программа, драйвер или скрипт кастомизации Windows**,
а не панель внутри хаба. Хаб выступает каталогом, установщиком, запускатором и автообновлятором:
он скачивает пакет `.dhmod` из GitHub Release, проверяет `SHA256SUMS.txt`, распаковывает файлы и
запускает объявленные в манифесте команды.

В шаблоне — пример вида `program`: отдельное окно на WinForms (PowerShell входит в Windows).
Node.js, Python и другие среды не нужны.

## 1. Сделайте проект своим

1. Измените `id` на свой reverse-DNS (`com.вашник.проект`, строчными латинскими буквами).
2. Замените `name`, `summary`, `description`, `author`, `icon`, `accent`.
3. После создания репозитория на GitHub впишите `owner/repo` в `repo` и `homepage`.
4. Замените `scripts/app.ps1` своей программой или укажите в `run.command` путь к `.exe` внутри
   пакета (например, `"bin/my-app.exe"`).

### Другие виды модулей

**Твик Windows (`kind: "tweak"`)** — изменение настройки или внешнего вида Windows с обратимостью:

```json
{
  "schemaVersion": 2,
  "id": "com.example.mytweak",
  "name": "Мой твик",
  "version": "1.0.0",
  "kind": "tweak",
  "apply": {
    "command": "powershell.exe",
    "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/apply.ps1"],
    "elevation": "none"
  },
  "revert": {
    "command": "powershell.exe",
    "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/revert.ps1"],
    "elevation": "none"
  }
}
```

`apply` применяет изменение, `revert` обязан вернуть систему в исходное состояние. Если нужны
права администратора, укажите `"elevation": "admin"` — Windows покажет UAC. При удалении
применённого твика хаб сам вызовет `revert`; перед обновлением применённого твика — тоже, после
чего новую версию нужно применить заново.

**Драйвер (`kind: "driver"`)** — установка и удаление драйвера:

```json
{
  "schemaVersion": 2,
  "id": "com.example.mydriver",
  "name": "Мой драйвер",
  "version": "1.0.0",
  "kind": "driver",
  "install": {
    "command": "powershell.exe",
    "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/install-driver.ps1"]
  },
  "uninstall": {
    "command": "powershell.exe",
    "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/uninstall-driver.ps1"]
  }
}
```

Для `driver` права администратора используются по умолчанию: хаб запускает команды через
собственный elevated-помощник с запросом UAC. Скрипт `install-driver.ps1` может, например,
вызвать `pnputil /add-driver <inf> /install`. Установка пакета модуля не устанавливает драйвер:
он регистрируется только по кнопке «Установить драйвер». Перед обновлением установленного
драйвера хаб вызовет `uninstall`, после обновления драйвер нужно установить заново.

## 2. Проверьте программу вручную

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File scripts/app.ps1
```

Должно открыться отдельное окно. Для скриптов твика проверьте `apply.ps1` и `revert.ps1` на
безопасной для вас настройке.

## 3. Соберите пакет

```powershell
npm install
npm run pack
```

Результат:

```text
dist/
├─ com.example.myprogram-1.0.0.dhmod
└─ SHA256SUMS.txt
```

В корне архива лежит `module.json`. Упаковщик исключает `.git`, `.github`, `node_modules`,
`dist`, `.cache`, `__pycache__`, логи и архивы.

## 4. Опубликуйте релиз

```powershell
git init
git add .
git commit -m "Initial module"
git branch -M main
git remote add origin https://github.com/OWNER/REPO.git
git push -u origin main
git tag v1.0.0
git push origin v1.0.0
```

Workflow `.github/workflows/release.yml` соберёт пакет, проверит соответствие тега и `version`
и создаст GitHub Release с `.dhmod` и `SHA256SUMS.txt`.

## 5. Установите в DopeHub

**Модули → Установить из GitHub → `OWNER/REPO`**. Хаб скачает последний релиз, проверит SHA-256,
распакует пакет и покажет модуль в каталоге. Чтобы модуль появился в общем каталоге, добавьте его
описание в `catalog.json` (см. раздел 10 руководства).

## Обновление версии

1. Поднимите `version` в `module.json`.
2. Закоммитьте и поставьте тег `v<новая версия>`.
3. Отправьте тег. Хаб увидит новый релиз при проверке обновлений.

Полная спецификация: [`docs/MODULE_GUIDE.md`](../../docs/MODULE_GUIDE.md).
