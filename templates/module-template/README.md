# Шаблон модуля DopeHub

Этот проект — стартовая точка для вашего модуля. Он уже содержит:

- `module.json` с примерами всех основных типов настроек и действий;
- backend на Node.js без зависимостей: `initialize`, `ping`, `call(getPanel)`, `call(runAction)`, `shutdown`, `settingsChanged`;
- сохранение данных в папке, которую хаб выдаёт модулю;
- упаковку в `.dhmod` и генерацию `SHA256SUMS.txt`;
- GitHub Actions workflow, публикующий релиз по тегу `v*`.

Полная спецификация: [`docs/MODULE_GUIDE.md`](../../docs/MODULE_GUIDE.md).

## 1. Сделайте проект своим

1. Измените `id` в `module.json` на свой reverse-DNS: `com.вашник.проект` (латиницей, строчными).
2. Замените `name`, `summary`, `description`, `author`, `icon`, `accent`.
3. После создания репозитория на GitHub впишите `owner/repo` в поле `repo` (и `homepage`, если нужно).
4. Реализуйте логику в `backend/index.mjs`. Данные храните только в `dataDir`, который приходит в
   `initialize.params.module.dataDir`.

## 2. Проверьте backend вручную

Создайте файл `requests.jsonl`:

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"settings":{},"module":{"id":"com.example.myproject","version":"1.0.0","dataDir":"C:\\Temp\\dopehub-template-data"},"hubVersion":"0.1.0"}}
{"jsonrpc":"2.0","id":2,"method":"call","params":{"method":"getPanel","params":{}}}
{"jsonrpc":"2.0","id":3,"method":"call","params":{"method":"runAction","params":{"action":"add_item","inputs":{"text":"Первая запись"}}}}
{"jsonrpc":"2.0","id":4,"method":"call","params":{"method":"getPanel","params":{}}}
{"jsonrpc":"2.0","id":5,"method":"shutdown","params":{}}
```

Запустите:

```powershell
Get-Content .\requests.jsonl | node backend/index.mjs
```

В stdout должны появиться строки JSON с полями `result`, а в stderr — только отладочные сообщения.

## 3. Соберите пакет

```powershell
npm install
npm run pack
```

Результат:

```text
dist/
├─ com.example.myproject-1.0.0.dhmod
└─ SHA256SUMS.txt
```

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

Workflow `.github/workflows/release.yml` соберёт модуль, проверит соответствие тега и `version`
и создаст GitHub Release с `.dhmod` и `SHA256SUMS.txt`.

## 5. Установите в DopeHub

Откройте DopeHub → **Модули** → **Установить из GitHub** → введите `OWNER/REPO`.
Хаб скачает последний релиз, проверит SHA-256, установит модуль и запомнит репозиторий для
будущих обновлений.

Чтобы модуль появился в общем каталоге, добавьте его описание в `catalog.json` вашего
каталога (см. раздел 10 руководства).

## Обновление версии

1. Поднимите `version` в `module.json`.
2. Закоммитьте и поставьте тег `v<новая версия>`.
3. Отправьте тег на GitHub. Хаб предложит или автоматически установит обновление при
   следующей проверке.

## Требования

- Node.js 18+ на компьютере пользователя (для этого шаблона). Нативный модуль можно собрать
  в `.exe` и указать его в `runtime.command` — тогда Node.js не нужен.
- Публичный GitHub-репозиторий с релизами (для приватных репозиториев нужен token в
  настройках DopeHub).
