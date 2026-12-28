# DopeHub — руководство разработчика модулей

Версия документа: 0.1.0 · соответствует DopeHub 0.1.x и `schemaVersion: 1`.

Это руководство описывает весь путь проекта: от папки с `module.json` и backend-процесса до
GitHub Release, установки через каталог и автообновления внутри DopeHub.

---

## 1. Что такое модуль DopeHub

Модуль — это самостоятельный проект, который упакован в один файл `.dhmod` (ZIP) и описан
манифестом `module.json`. DopeHub берёт на себя:

- единый интерфейс, навигацию, уведомления и тему оформления;
- отрисовку настроек и форм действий по декларативной схеме;
- установку, удаление, включение и отключение;
- запуск backend-процесса по требованию и остановку после простоя;
- проверку обновлений, загрузку и проверку контрольных сумм;
- передачу настроек и данных в модуль.

Сам модуль не присылает HTML, CSS или JavaScript для интерфейса. Вместо этого он:

1. объявляет настройки и быстрые действия в `module.json`;
2. запускает свой backend-процесс (на любом языке) и общается с хабом через JSON-RPC 2.0
   поверх stdin/stdout;
3. возвращает данные для панели в виде стандартных блоков (`stats`, `list`, `text`, `callout`).

Так все модули выглядят и ведут себя одинаково, а хаб остаётся маленьким и быстрым.

### Принципы

| Принцип | Что это значит на практике |
|---|---|
| Ленивый запуск | При старте DopeHub процессы модулей не запускаются. Процесс стартует при первом открытии панели, нажатии действия или явном запуске. |
| Единый дизайн | Интерфейс модуля собирается из компонентов хаба. Модуль влияет только на иконку, акцентный цвет, тексты и содержимое блоков. |
| Изоляция файлов | Пакет модуля лежит в `modules/<id>`, данные — в `module-data/<id>`, журнал — в `logs/modules/<id>.log`. Обновление пакета не затрагивает данные. |
| Обновление из GitHub | Источник истины — последний опубликованный релиз GitHub с тегом `vX.Y.Z`. |
| Проверка целостности | Перед установкой из GitHub хаб обязан найти `SHA256SUMS.txt` и сверить SHA-256 скачанного файла. |

> **Важно о безопасности.** Backend модуля — обычный процесс с правами вашего пользователя.
> Песочницы нет. Список `permissions` в манифесте носит информационный характер и показывается
> пользователю при просмотре модуля. Устанавливайте только тот код, которому доверяете.

---

## 2. Из чего состоит модуль

Минимальная структура проекта:

```text
my-module/
├─ module.json              # обязательно, в корне пакета
├─ backend/
│  └─ index.mjs             # ваш backend (пример на Node.js)
├─ README.md
├─ package.json             # только для сборки/упаковки, в пакет может не входить
└─ scripts/
   └─ pack.mjs              # упаковка в .dhmod
```

Пакет `.dhmod` — это обычный ZIP, в корне которого лежит `module.json`. Не упаковывайте саму
папку `my-module/` внутрь архива: `module.json` должен быть на верхнем уровне.

Готовый стартовый проект: [`templates/module-template`](../templates/module-template).
Два полноценных примера: [`modules/notes`](../modules/notes) и [`modules/pulse`](../modules/pulse).

### Что умеет backend

Backend — долгоживущий процесс, который хаб запускает командой из `runtime`. Он читает строки
JSON из stdin и пишет строки JSON в stdout. Всё, что не является протоколом (отладочные сообщения,
предупреждения, стек ошибок), пишите в **stderr** — хаб сохранит это в журнал модуля.

Подойдёт любой язык: Node.js, Python, Rust, Go, C#, C++. Для быстрого старта в примерах
используется Node.js 18+ без внешних зависимостей. Для нативного модуля положите собранный
`.exe` внутрь пакета и укажите его в `runtime.command`, например `"bin/my-module.exe"`.

---

## 3. Быстрый старт

1. Скопируйте `templates/module-template` в новый репозиторий.
2. Придумайте свой `id` в формате reverse-DNS: `com.yourname.myproject` (строчные латинские
   буквы, цифры, точка, дефис, подчёркивание; длина 3–80; хотя бы одна точка).
3. Измените `name`, `summary`, `description`, `icon`, `accent`, `repo`, `homepage` в `module.json`.
4. Реализуйте backend. В шаблоне уже есть `initialize`, `ping`, `call` → `getPanel` / `runAction`,
   `shutdown` и обработка `settingsChanged`.
5. Проверьте backend вручную (см. раздел 12) и соберите пакет:

   ```powershell
   npm install
   npm run pack
   ```

   В папке `dist/` появятся `<id>-<version>.dhmod` и `SHA256SUMS.txt`.
6. Выложите проект на GitHub и опубликуйте релиз (раздел 9). Проверьте установку в DopeHub:
   **Модули → Установить из GitHub → `owner/repo`**.
7. После проверки добавьте модуль в `catalog.json` своего каталога (раздел 10), чтобы он
   появился в общем списке.

---

## 4. Манифест `module.json`

Пример из демо-модуля «Быстрые заметки»:

```json
{
  "schemaVersion": 1,
  "id": "com.dopehub.notes",
  "name": "Быстрые заметки",
  "version": "1.0.0",
  "summary": "Короткие заметки с закреплением и локальным хранением.",
  "description": "Демонстрационный модуль DopeHub…",
  "author": "DopeHub",
  "category": "Продуктивность",
  "icon": "notebook-pen",
  "accent": "#F6B44B",
  "homepage": "https://github.com/your-org/dopehub-notes",
  "license": "MIT",
  "minHubVersion": "0.1.0",
  "timeoutMs": 8000,
  "runtime": {
    "command": "node",
    "args": ["backend/index.mjs"]
  },
  "permissions": ["storage"],
  "settings": [
    {
      "key": "sort_order",
      "type": "select",
      "label": "Порядок заметок",
      "description": "Как располагать заметки на панели.",
      "default": "newest",
      "options": [
        { "value": "newest", "label": "Сначала новые" },
        { "value": "oldest", "label": "Сначала старые" }
      ]
    },
    {
      "key": "max_preview",
      "type": "range",
      "label": "Заметок на панели",
      "default": 4,
      "min": 2,
      "max": 8,
      "step": 1,
      "unit": "шт."
    }
  ],
  "actions": [
    {
      "id": "add_note",
      "label": "Добавить заметку",
      "icon": "plus",
      "style": "primary",
      "inputs": [
        {
          "key": "text",
          "type": "textarea",
          "label": "Текст заметки",
          "required": true,
          "rows": 4,
          "maxLength": 2000
        }
      ]
    }
  ]
}
```

### 4.1. Поля верхнего уровня

| Поле | Обязательно | Описание |
|---|---|---|
| `schemaVersion` | да | Всегда `1`. Другие версии будут отклонены. |
| `id` | да | Уникальный reverse-DNS идентификатор. Менять после публикации нельзя: к нему привязаны настройки, данные и обновления. |
| `name` | да | Отображаемое имя, 1–64 символа. |
| `version` | да | SemVer: `1.0.0`, `1.2.0-beta.1`. Должна совпадать с версией в теге релиза без `v`. |
| `summary` | нет | Короткое описание для карточки, до 400 символов. |
| `description` | нет | Подробное описание для страницы модуля, до 6000 символов. Переносы строк сохраняются. |
| `author` | нет | Автор или команда, до 80 символов. |
| `category` | нет | Категория для карточки, до 40 символов. |
| `icon` | нет | Имя встроенной иконки (список ниже). По умолчанию `package`. |
| `accent` | нет | Акцентный цвет `#RRGGBB` для плитки и подсветки. По умолчанию `#C8F560`. |
| `repo` | нет | `owner/repo` на GitHub. Нужен для обновлений, если модуль установлен из каталога. При установке по ссылке хаб запоминает репозиторий сам. |
| `homepage` | нет | `https://…` или `http://…`. |
| `license` | нет | Например, `MIT`. |
| `minHubVersion` | нет | Минимальная версия DopeHub. Если она новее установленной, модуль будет помечен несовместимым. |
| `timeoutMs` | нет | Тайм-аут одного RPC-запроса, 1000–120000, по умолчанию 15000. |
| `runtime` | да | Как запускать backend. |
| `permissions` | нет | До 16 строковых меток, например `storage`, `network`, `system-info`. Показываются пользователю; не ограничивают процесс. |
| `settings` | нет | Массив полей настроек (раздел 5). |
| `actions` | нет | Массив быстрых действий (раздел 5.3). |

### 4.2. `runtime`

```json
{
  "command": "node",
  "args": ["backend/index.mjs"],
  "env": { "MY_MODULE_MODE": "prod" }
}
```

- `command` — либо имя программы из `PATH` (`node`, `python`, `powershell`), либо путь
  относительно папки модуля (`bin/module.exe`, `./backend/run.cmd`). Относительный путь обязан
  находиться внутри папки модуля.
- `args` — до 32 аргументов, каждый до 2048 символов. Оболочка не используется: аргументы
  передаются процессу как есть, без интерполяции.
- `env` — дополнительные переменные окружения (до 32). Хаб дополнительно выставляет свои:
  `DOPE_HUB_MODULE_ID`, `DOPE_HUB_DATA_DIR`, `DOPE_HUB_VERSION` (их нельзя переопределить).
- Если указываете `.cmd`/`.bat`, запускайте через `cmd`: `"command": "cmd", "args": ["/C", "backend/run.cmd"]`.
- Рабочий каталог процесса — папка установленного модуля.

### 4.3. Иконки

Доступные значения `icon` (и `actions[].icon`):

`activity`, `alert`, `arrow-left`, `arrow-up-right`, `bell`, `blocks`, `book`, `book-open`, `bot`,
`box`, `calculator`, `camera`, `chart`, `check`, `check-circle`, `chevron-down`, `chevron-right`,
`clock`, `cloud`, `code`, `coffee`, `compass`, `database`, `download`, `external-link`, `eye`,
`flask`, `folder`, `folder-open`, `gauge`, `globe`, `heart`, `image`, `info`, `key`, `layers`,
`link`, `list`, `list-checks`, `lock`, `mail`, `map`, `message`, `monitor`, `moon`, `more`, `music`,
`notebook-pen`, `package`, `palette`, `pencil`, `play`, `plus`, `power`, `puzzle`, `radio`,
`refresh`, `rocket`, `rotate-ccw`, `save`, `search`, `settings`, `shield`, `shield-check`, `sliders`,
`sparkles`, `star`, `sun`, `terminal`, `timer`, `trash-2`, `triangle-alert`, `unplug`, `wrench`, `x`,
`zap`.

Неизвестное имя не ломает интерфейс — будет показана иконка `package`.

---

## 5. Настройки и действия

### 5.1. Поля (`FieldDef`)

Один и тот же формат используется в `settings` и в `actions[].inputs`.

| Поле | Тип | Описание |
|---|---|---|
| `key` | string | Уникальный ключ: `a-z`, `0-9`, `_`, начинается с буквы, до 48 символов. |
| `type` | string | `toggle`, `text`, `textarea`, `password`, `number`, `range`, `select`, `color`. |
| `label` | string | Подпись, до 100 символов. |
| `description` | string | Пояснение под подписью, до 500 символов. |
| `default` | any | Значение по умолчанию, должно соответствовать типу. |
| `options` | array | Только для `select`: `[{ "value": "…", "label": "…" }]`, 1–64 варианта, значения уникальны. |
| `min`, `max`, `step` | number | Для `range` обязательны `min` и `max`; для `number` ограничения необязательны. `step` > 0. |
| `placeholder` | string | Подсказка в пустом поле. |
| `unit` | string | Единица измерения справа от числа/диапазона (`%`, `шт.`, `с`). |
| `required` | boolean | Для полей действий: пустое значение не даст отправить форму. |
| `rows` | number | Высота `textarea`, по умолчанию 4. |
| `maxLength` | number | Ограничение длины строки. По умолчанию 4000 для `text`, 20000 для `textarea`, 1024 для `password`. |

Правила значений:

- `toggle` — только `true`/`false`;
- `text`, `textarea`, `password` — строка;
- `number`, `range` — конечное число в пределах `min`/`max` и кратное `step` (если задан);
- `select` — строка из списка `options`;
- `color` — строка `#RRGGBB`.

Хаб валидирует и значения по умолчанию при установке, и каждое изменение настройки из UI.
Некорректная схема — причина отклонить пакет ещё до установки.

### 5.2. Настройки модуля

- Пользователь меняет настройки на вкладке **«Настройки»** страницы модуля. Изменения
  сохраняются автоматически.
- Хаб хранит настройки у себя (`config.json` в папке данных) и присылает их модулю:
  - при запуске — в параметрах `initialize`;
  - при каждом изменении — уведомлением `settingsChanged`.
- Если модуль не запущен, уведомление не отправляется: актуальные настройки придут при
  следующем `initialize`.
- Если ключ отсутствует или значение не проходит проверку, хаб подставит `default`.
- В `actions[].inputs` поля работают так же, но их значения приходят только в момент вызова
  действия и не сохраняются.

### 5.3. Действия

```json
{
  "id": "clear_notes",
  "label": "Очистить всё",
  "description": "Удаляет все заметки.",
  "icon": "trash-2",
  "style": "danger",
  "confirm": "Удалить все заметки? Это действие нельзя отменить."
}
```

- `id` — уникальный в пределах модуля (`a-z`, `0-9`, `-`, `_`, `.`).
- `style` — `primary`, `secondary` (по умолчанию) или `danger`.
- `inputs` — необязательные поля формы. Если массив не пуст, хаб сначала покажет модальную
  форму, проверит поля и отправит значения.
- `confirm` — необязательный текст подтверждения. Для действия без полей появится отдельное
  окно подтверждения; для действия с полями текст показывается предупреждением внутри формы.
- Результат действия: `{ "message": "Текст для уведомления" }` (или просто строка). Если
  `message` не возвращён, хаб покажет «Действие выполнено».
- После успешного действия хаб сам запрашивает `getPanel`, чтобы обновить панель.

---

## 6. Протокол backend

### 6.1. Транспорт

- stdin/stdout процесса, UTF-8, **одно JSON-сообщение на строку**, разделитель — `\n`.
- Формат сообщений — JSON-RPC 2.0. Поле `jsonrpc: "2.0"` рекомендуется всегда.
- В stdout пишите только протокол. Любой отладочный вывод — в stderr.
- Процесс должен читать stdin построчно и отвечать на запросы в разумное время. Долгие
  операции учитывайте в `timeoutMs`.

### 6.2. Методы, которые вызывает хаб

#### `initialize`

Первый запрос после запуска процесса.

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "settings": { "sort_order": "newest", "max_preview": 4 },
    "module": {
      "id": "com.example.notes",
      "version": "1.0.0",
      "dataDir": "C:\\Users\\me\\AppData\\Local\\DopeHub\\module-data\\com.example.notes"
    },
    "hubVersion": "0.1.0"
  }
}
```

Ответ — любой JSON-объект, например `{ "ready": true }`. Если процесс не ответил или вернул
ошибку, запуск считается неудачным: хаб покажет ошибку и остановит процесс.

#### `ping`

Проверка живости: `{"jsonrpc":"2.0","id":2,"method":"ping","params":{}}` → `{"pong":true}`.
Рекомендуется реализовать, хотя хаб проверяет живость и по `initialize`.

#### `call`

Единая обёртка для прикладных операций:

```json
{ "method": "getPanel", "params": {} }
{ "method": "runAction", "params": { "action": "add_note", "inputs": { "text": "Привет" } } }
```

Полное сообщение:

```json
{ "jsonrpc": "2.0", "id": 3, "method": "call", "params": { "method": "getPanel", "params": {} } }
```

Хаб использует две операции:

| `method` внутри `call` | `params` | Что вернуть |
|---|---|---|
| `getPanel` | `{}` | `{ "blocks": [ … ] }` (раздел 7) |
| `runAction` | `{ "action": "<id>", "inputs": { … } }` | `{ "message": "…" }` или строку |

#### `shutdown`

Уведомление/запрос перед остановкой процесса (по простою, при отключении модуля, удалении,
обновлении или выходе из хаба). Ответьте `{ "ok": true }` и завершитесь. Если процесс не
завершился за ~0,7 с, хаб завершит его принудительно.

#### Уведомление `settingsChanged`

Без `id`:

```json
{ "jsonrpc": "2.0", "method": "settingsChanged", "params": { "settings": { "…": "…" } } }
```

Ответ не требуется. Обновите внутренние настройки; следующие `getPanel`/`runAction` уже
должны использовать новые значения.

### 6.3. Сообщения от модуля

Ответ на запрос:

```json
{ "jsonrpc": "2.0", "id": 3, "result": { "blocks": [] } }
```

Ошибка:

```json
{ "jsonrpc": "2.0", "id": 3, "error": { "code": -32602, "message": "Текст заметки не может быть пустым." } }
```

Текст ошибки показывается пользователю, поэтому пишите его по-русски и без технических
подробностей; подробности — в stderr.

События (без `id`):

```json
{
  "jsonrpc": "2.0",
  "method": "event",
  "params": { "type": "toast", "title": "Напоминание", "body": "Пора сделать перерыв", "level": "info" }
}
```

- `toast` — всплывающее уведомление. `level`: `info`, `success`, `warning`, `error`.
  `title` до 100 символов, `body` до 400.
- `panelInvalidate` — просьба перезагрузить панель (например, после фонового события).

### 6.4. Последовательность вызовов

```text
Пользователь открывает модуль
  DopeHub → backend: initialize
  DopeHub → backend: call(getPanel)
  backend → DopeHub: blocks[…]
Пользователь меняет настройку
  DopeHub → backend: settingsChanged
Пользователь нажимает «Добавить заметку»
  DopeHub → backend: call(runAction, {action, inputs})
  backend → DopeHub: {message}
  DopeHub → backend: call(getPanel)
Пользователь отключает модуль / выходит из хаба / истёк тайм-аут простоя
  DopeHub → backend: shutdown
```

Backend **не должен** запускать собственные фоновые процессы, которые переживут его
завершение. При закрытии stdin процесс обязан завершиться (в Node.js:
`process.stdin.on("end", () => process.exit(0))`).

### 6.5. Тайм-ауты и ошибки

- Каждый вызов ограничен `timeoutMs` (по умолчанию 15 с, минимум 1 с, максимум 120 с).
- Если процесс завершился, хаб помечает модуль как «Ошибка запуска», показывает последнюю
  строку stderr и перестаёт слать запросы до следующей попытки запуска.
- Если процесс упал, следующее открытие панели/действие снова попробует его запустить.
- Пустой stdout или не-JSON строки не ломают хаб: они попадают в журнал модуля.
- Ответы на просроченные запросы игнорируются.

---

## 7. Панель модуля: блоки

Метод `getPanel` возвращает:

```json
{ "blocks": [ … ] }
```

Ограничения: не более 24 блоков и 512 КБ сериализованного JSON. Неизвестные типы блоков хаб
игнорирует, поэтому новые типы можно добавлять обратно совместимо.

### `stats`

```json
{
  "type": "stats",
  "items": [
    { "label": "Всего заметок", "value": "12" },
    { "label": "Закреплено", "value": "3", "hint": "показываются первыми" }
  ]
}
```

`items` — 1–6 элементов (лучше 3–4): `label`, `value` (строка), необязательный `hint`.

### `list`

```json
{
  "type": "list",
  "title": "Последние заметки",
  "empty": "Пока нет ни одной заметки.",
  "items": [
    { "title": "Проверить обновления", "subtitle": "28 дек., 14:20", "badge": "Закреплено" }
  ]
}
```

`title` и `empty` необязательны. В `items` до 20–30 элементов: `title`, необязательные
`subtitle` и `badge`.

### `text`

```json
{ "type": "text", "title": "Подсказка", "text": "Текст с переносами\nстрок." }
```

### `callout`

```json
{
  "type": "callout",
  "tone": "warning",
  "title": "Процессор под нагрузкой",
  "text": "Загрузка 91% достигла порога 85%."
}
```

`tone`: `info`, `success`, `warning`, `danger` (по умолчанию `info`).

---

## 8. Полный пример backend на Node.js

Ниже — сокращённая версия [`modules/notes/backend/index.mjs`](../modules/notes/backend/index.mjs).
Полный код с хранением, сортировкой и форматированием смотрите в репозитории.

```js
#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { randomUUID } from "node:crypto";

let settings = {};
let dataDir = "";
let notes = [];
let dataFile = "";

function send(message) {
  process.stdout.write(JSON.stringify(message) + "\n");
}

function loadNotes() {
  try {
    const raw = JSON.parse(fs.readFileSync(dataFile, "utf8"));
    return Array.isArray(raw) ? raw : [];
  } catch {
    return [];
  }
}

function saveNotes() {
  fs.mkdirSync(dataDir, { recursive: true });
  fs.writeFileSync(dataFile, JSON.stringify(notes, null, 2), "utf8");
}

function buildPanel() {
  return {
    blocks: [
      { type: "stats", items: [{ label: "Всего заметок", value: String(notes.length) }] },
      {
        type: "list",
        title: "Последние заметки",
        empty: "Пока пусто. Добавьте первую заметку.",
        items: notes.slice(0, settings.max_preview).map((note) => ({
          title: note.text,
          subtitle: new Date(note.createdAt).toLocaleString("ru-RU"),
        })),
      },
    ],
  };
}

function runAction(action, inputs) {
  if (action === "add_note") {
    const text = String(inputs?.text ?? "").trim();
    if (!text) {
      const error = new Error("Текст заметки не может быть пустым.");
      error.code = -32602;
      throw error;
    }
    notes.unshift({ id: randomUUID(), text, createdAt: Date.now() });
    saveNotes();
    return { message: "Заметка добавлена" };
  }
  const error = new Error(`Неизвестное действие: ${action}`);
  error.code = -32601;
  throw error;
}

function handle(request) {
  switch (request.method) {
    case "initialize":
      dataDir = String(request.params.module.dataDir);
      dataFile = path.join(dataDir, "notes.json");
      settings = { max_preview: 4, ...(request.params.settings || {}) };
      fs.mkdirSync(dataDir, { recursive: true });
      notes = loadNotes();
      return { ready: true };
    case "ping":
      return { pong: true };
    case "call":
      if (request.params.method === "getPanel") return buildPanel();
      if (request.params.method === "runAction") {
        return runAction(request.params.params.action, request.params.params.inputs);
      }
      throw Object.assign(new Error("Неизвестный метод"), { code: -32601 });
    case "shutdown":
      setTimeout(() => process.exit(0), 10);
      return { ok: true };
    default:
      throw Object.assign(new Error("Неизвестный метод"), { code: -32601 });
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
process.stdin.on("end", () => process.exit(0));
rl.on("line", (line) => {
  if (!line.trim()) return;
  const message = JSON.parse(line);
  if (message.id === undefined) {
    if (message.method === "settingsChanged") {
      settings = { max_preview: 4, ...(message.params?.settings || {}) };
    }
    return;
  }
  try {
    send({ jsonrpc: "2.0", id: message.id, result: handle(message) });
  } catch (error) {
    send({
      jsonrpc: "2.0",
      id: message.id,
      error: { code: error.code ?? -32603, message: error.message || "Ошибка модуля" },
    });
  }
});
```

---

## 9. Упаковка и публикация релиза

### 9.1. Сборка `.dhmod`

В шаблоне:

```powershell
npm install
npm run pack
```

Скрипт создаёт:

```text
dist/
├─ com.example.myproject-1.0.0.dhmod
└─ SHA256SUMS.txt
```

Что попадает в архив: `module.json`, backend, необходимые ассеты и всё остальное содержимое
папки. Не попадают: `.git`, `.github`, `node_modules`, `dist`, `.cache`, `__pycache__`,
`.idea`, `.vscode`, файлы `.log`, `.dhmod`, `.zip`, `.DS_Store`, `Thumbs.db`, `desktop.ini`.
Если backend использует зависимости, либо вендорьте их в папку модуля (например,
`backend/node_modules` → переименуйте в `vendor/` и импортируйте оттуда), либо собирайте
самодостаточный бинарник. Для простых модулей зависимостей быть не должно.

Если вы работаете в репозитории DopeHub, можно использовать общий упаковщик:

```powershell
node scripts/package-module.mjs путь/к/модулю --out dist
```

### 9.2. Требования к релизу GitHub

1. Тег релиза — `vX.Y.Z` (например, `v1.2.0`). Он должен совпадать с `version` в
   `module.json` без учёта ведущей `v`, иначе хаб отклонит пакет.
2. Релиз должен быть **последним опубликованным** (не draft, не prerelease) — хаб запрашивает
   `GET /repos/{owner}/{repo}/releases/latest`.
3. В релиз прикреплён файл `.dhmod`. Если файлов `.dhmod` несколько, имя нужного должно
   содержать суффикс id после последней точки (`notes` для `com.example.notes`) или полный id.
   Надёжнее прикреплять ровно один `.dhmod`.
4. В релиз прикреплён `SHA256SUMS.txt` со строкой для этого `.dhmod`:

   ```text
   a1b2c3…  com.example.myproject-1.0.0.dhmod
   ```

   Допустимы форматы `hash  file`, `hash *file`, пути вида `dist/file` (сравнивается имя файла).
5. Без `SHA256SUMS.txt`, без строки для нужного файла или при несовпадении хеша установка и
   обновление отклоняются. Это не подпись кода, а защита от повреждения/подмены при загрузке;
   доверие к коду обеспечивается выбранным GitHub-репозиторием.

Пример рабочего процесса GitHub Actions (он же лежит в шаблоне):

```yaml
name: Release module

on:
  push:
    tags: ["v*"]

permissions:
  contents: write

jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      - run: npm install
      - run: npm run pack
      - name: Check tag matches manifest
        run: |
          node -e "const m=require('./module.json'); const t=process.env.GITHUB_REF_NAME.replace(/^v/,''); if(m.version!==t){console.error('Tag',t,'!= manifest',m.version);process.exit(1)}"
      - uses: softprops/action-gh-release@v2
        with:
          files: |
            dist/*.dhmod
            dist/SHA256SUMS.txt
          generate_release_notes: true
```

### 9.3. Первая публикация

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

После завершения workflow проверьте, что релиз `v1.0.0` опубликован и содержит `.dhmod` и
`SHA256SUMS.txt`.

### 9.4. Как выкатить обновление

1. Поднимите `version` в `module.json` по SemVer (исправление — patch, новая функциональность —
   minor, несовместимые изменения — major).
2. Закоммитьте изменения.
3. Поставьте новый тег и отправьте его: `git tag v1.1.0; git push origin v1.1.0`.
4. Дождитесь релиза. Хаб увидит его при следующей проверке обновлений:
   - если включено «Автоматически обновлять модули», обновление установится само;
   - иначе появится бейдж «Есть обновление» и кнопка «Обновить» на странице модуля и в разделе
     «Обновления».

Пользовательские настройки и папка данных при обновлении сохраняются: заменяется только
пакет в `modules/<id>`.

---

## 10. Каталог модулей

Каталог — публичный репозиторий, в корне ветки которого лежит `catalog.json`. По умолчанию
хаб читает:

```text
https://raw.githubusercontent.com/<catalogRepo>/<catalogBranch>/catalog.json
```

Формат:

```json
{
  "schemaVersion": 1,
  "modules": [
    {
      "id": "com.example.myproject",
      "name": "Мой проект",
      "version": "1.0.0",
      "summary": "Короткое описание для карточки.",
      "description": "Подробное описание.",
      "author": "Ваше имя",
      "category": "Утилиты",
      "icon": "wrench",
      "accent": "#A78BFA",
      "repo": "OWNER/dopehub-myproject",
      "homepage": "https://github.com/OWNER/dopehub-myproject"
    }
  ]
}
```

- `schemaVersion` — `1`.
- `modules` — до 200 записей, `id` уникальны.
- `repo` — необязателен для встроенных демо-модулей, но обязателен для обычного модуля:
  именно из этого репозитория хаб берёт последний релиз при установке.
- `version` в каталоге — справочная (показывается до установки). Реальную версию хаб узнаёт из
  релиза и `module.json`.
- Встроенные демо-модули DopeHub показываются всегда, даже если удалённый каталог их не
  содержит. Запись каталога с тем же `id` перекрывает встроенное описание (например, можно
  указать `repo`, чтобы демо-модуль обновлялся с GitHub).
- Если загрузка каталога не удалась, хаб использует сохранённый кэш и встроенные модули,
  показывая предупреждение.

Как подключить:

1. Создайте репозиторий каталога (например, `dopehub-catalog`), положите `catalog.json` в
   ветку `main`.
2. В DopeHub откройте **Настройки → GitHub**, укажите `owner/dopehub-catalog` в поле
   «Репозиторий каталога» и нажмите «Сохранить и обновить каталог».
3. После добавления нового модуля обновляйте `catalog.json` (commit + push), затем нажимайте
   «Обновить каталог» на странице «Модули» или перезапускайте проверку.

Установка без каталога тоже работает: **Модули → Установить из GitHub → `owner/repo`**.
Хаб запомнит репозиторий в `repoOverrides`, поэтому будущие обновления будут приходить, даже
если модуля нет в `catalog.json`.

---

## 11. Версионирование и совместимость

- Версия модуля — строгий SemVer. Тег релиза `vX.Y.Z`; допускаются pre-release/build
  суффиксы (`v1.2.0-beta.1`), но `releases/latest` их обычно не выбирает.
- `minHubVersion` проверяется при установке, включении и запуске. Если версия хаба меньше,
  установка отклоняется, а уже установленный модуль помечается «Нужно обновить хаб».
- Меняйте `schemaVersion` манифеста только при несовместимых изменениях формата. Хабы
  версии 0.1.x понимают только `schemaVersion: 1`.
- Не переименовывайте ключи настроек без миграции: старые значения будут проигнорированы и
  заменены значениями по умолчанию. Если миграция нужна, делайте её внутри backend по
  содержимому `dataDir`.
- Меняйте `id` только при создании фактически нового модуля: иначе это будет другая установка
  без старых настроек и данных.

---

## 12. Локальная отладка

### 12.1. Проверка backend без хаба

Backend можно запустить вручную и подавать ему строки JSON:

```powershell
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"settings":{},"module":{"id":"com.example.myproject","version":"1.0.0","dataDir":"C:\\Temp\\module-data"},"hubVersion":"0.1.0"}}' |
  node backend/index.mjs
```

В PowerShell удобнее пользоваться файлом:

```powershell
Get-Content .\requests.jsonl | node backend/index.mjs
```

где `requests.jsonl` — несколько строк JSON (initialize, call getPanel, call runAction, shutdown).
Ответы должны быть одним JSON на строку; сообщения об ошибках — в stderr.

### 12.2. Проверка через DopeHub

- Установите собранный `.dhmod` через GitHub-релиз (по ссылке `owner/repo`) или добавьте
  запись в `catalog.json`.
- Журнал модуля: `%LOCALAPPDATA%\DopeHub\logs\modules\<id>.log` (кнопка «Журнал» на панели
  модуля или в настройках модуля). В журнал пишется stdout вне протокола, весь stderr, события
  запуска/остановки и аварийные завершения.
- Общий журнал хаба: `%LOCALAPPDATA%\DopeHub\logs\hub.log`.
- В DopeHub 0.1.x сборка для разработки (`cargo run -p dopehub`) открывает DevTools WebView (F12 /
  контекстное меню); в release-сборке DevTools отключены.
- Папка данных модуля: `%LOCALAPPDATA%\DopeHub\module-data\<id>`. Кнопка «Папка данных» —
  на вкладке настроек модуля.
- Чтобы не засорять реальные данные при экспериментах, задайте переменную окружения
  `DOPE_HUB_DATA_DIR` перед запуском DopeHub или `cargo run`.
- Локальный тестовый сервер: переменные `DOPE_HUB_GITHUB_API=http://127.0.0.1:PORT` и
  `DOPE_HUB_RAW_BASE=http://127.0.0.1:PORT` позволяют направить API GitHub и загрузку каталога
  на локальный mock (только http на localhost или https). Это отладочный хук, не для
  пользовательской сборки. Для загрузки ассетов используйте URL, которые возвращает ваш mock.

### 12.3. Частые проблемы

| Симптом | Причина и решение |
|---|---|
| «Не удалось запустить процесс модуля (команда `node`)» | Node.js не установлен или не в `PATH`. Установите Node 18+ либо укажите в `runtime.command` полный путь/свой бинарник. |
| «Модуль не прошёл инициализацию: …» | Backend не ответил на `initialize` или вернул ошибку. Смотрите журнал модуля, проверьте, что метод `initialize` возвращает результат и читает `params.settings`. |
| «Модуль не ответил на запрос … за N с» | Операция дольше `timeoutMs` или процесс завис. Увеличьте `timeoutMs` (до 120000) или оптимизируйте backend; проверьте, нет ли ожидания ввода из stdin. |
| «В релизе … нет файла SHA256SUMS.txt» | Добавьте контрольные суммы в релиз (раздел 9). |
| «Версия в module.json не совпадает с версией релиза» | Тег `vX.Y.Z` должен совпадать с `version`; обновите тег или манифест и выпустите новый релиз. |
| «Репозиторий или релиз не найден (404)» | Опечатка в `owner/repo`, репозиторий приватный (нужен token) или нет опубликованного релиза. |
| «Лимит запросов GitHub исчерпан» | Укажите GitHub token в настройках или повторите позже. |
| Кракозябры в русском тексте | Читайте/пишите stdin/stdout в UTF-8. В Python задайте `encoding="utf-8"` для потоков. |
| Лишние строки в stdout | Уберите `console.log`/`print` из протокольного потока — отладка только в stderr. |

---

## 13. Чек-лист нового проекта

- [ ] `module.json` в корне, `schemaVersion: 1`, уникальный reverse-DNS `id`.
- [ ] `version` обновлена и совпадает с будущим тегом `vX.Y.Z`.
- [ ] Указаны `icon`, `accent`, `summary`, `description`, `author`, `category` — карточка
      выглядит аккуратно в едином дизайне.
- [ ] Backend реализует `initialize`, `ping`, `call(getPanel)`, `call(runAction)`, `shutdown`,
      обрабатывает `settingsChanged`, пишет отладку только в stderr.
- [ ] Долгие операции укладываются в `timeoutMs`; процесс завершается по закрытию stdin.
- [ ] Данные пишутся только в `dataDir` из `initialize.params.module.dataDir`.
- [ ] Настройки описаны декларативно, значения по умолчанию валидны, `key` стабильны.
- [ ] `npm run pack` собирает `.dhmod` с `module.json` в корне архива.
- [ ] GitHub Release `vX.Y.Z` опубликован, содержит `.dhmod` и `SHA256SUMS.txt`.
- [ ] Установка через «Установить из GitHub» и обновление до следующей версии проверены.
- [ ] Модуль добавлен в `catalog.json`, каталог обновлён в настройках DopeHub.
- [ ] Проверены светлая/тёмная? — в DopeHub 0.1.x единая тёмная тема; проверьте читаемость
      длинных списков, пустых состояний и предупреждений в `callout`.
- [ ] В README модуля описан способ запуска, требования (например, Node.js 18+), используемые
      `permissions` и порядок получения обновлений.

---

## 14. Справочник по файлам DopeHub

```text
%LOCALAPPDATA%\DopeHub\              (или папка рядом с portable.flag при portable-режиме)
├─ config.json                      # настройки хаба, включённые модули, настройки модулей
├─ catalog-cache.json               # последний успешно загруженный удалённый каталог
├─ modules\<id>\                    # распакованный установленный пакет
├─ module-data\<id>\                # данные модуля (не удаляются при обновлении)
├─ logs\hub.log                     # события ядра
├─ logs\modules\<id>.log            # stdout/stderr и события процесса модуля
├─ updates\                         # загруженные обновления хаба
└─ guide\MODULE_GUIDE.md            # эта инструкция, извлекается по кнопке «Руководство»
```

Пользователь может задать `DOPE_HUB_DATA_DIR` — тогда все данные хранятся в указанной папке.
В portable-режиме рядом с `DopeHub.exe` кладётся пустой файл `portable.flag`, и данные
хранятся в подпапке `data`.

---

## 15. Требования к хабу для самообновления

Чтобы DopeHub обновлял сам себя, в настройках указывается репозиторий хаба (`owner/repo`).
В его последнем релизе должны быть:

- `DopeHub.exe` — исполняемый файл новой версии;
- `SHA256SUMS.txt` со строкой `sha256  DopeHub.exe`.

Тег релиза — `vX.Y.Z`, где `X.Y.Z` — новая версия. Если версия в теге старше или равна
текущей, обновление не предлагается. Хаб скачивает файл, сверяет SHA-256, копирует его во
временную папку и запускает помощник, который ждёт завершения текущего процесса, заменяет
исполняемый файл и перезапускает DopeHub. Установка в папку пользователя (например,
`%LOCALAPPDATA%\Programs\DopeHub`) не требует прав администратора и обновляется штатно.

Исходники и релизный workflow хаба — в корне репозитория DopeHub (`.github/workflows/release.yml`).
