# Быстрые заметки — демо-модуль DopeHub

Учебный модуль, на котором видно все возможности платформы:

- декларативные настройки (`select`, `toggle`, `range`);
- быстрые действия: «Добавить заметку» с обязательным текстовым полем и «Очистить всё» с подтверждением;
- панель из блоков `stats` и `list`;
- хранение данных в `initialize.params.module.dataDir` (`notes.json`), а не рядом с кодом;
- обработка `settingsChanged` без перезапуска процесса.

## Запуск

Модуль уже встроен в DopeHub как демо. Для отдельного репозитория:

```powershell
npm run pack   # если используется корневой упаковщик DopeHub: node ../../scripts/package-module.mjs . --out dist
```

Исходники не требуют зависимостей: нужен только Node.js 18+.

## Протокол

`backend/index.mjs` реализует `initialize`, `ping`, `call(getPanel)`, `call(runAction)`, `shutdown`
и обрабатывает уведомление `settingsChanged`. Полная спецификация — в
[`docs/MODULE_GUIDE.md`](../../docs/MODULE_GUIDE.md).
