# Roadmap

## M0 — Скелет (готово)

- [x] Workspace крейтов: `berth-core`, `berth-registry`, `berth-install`, `berth-store`
- [x] Модель манифеста/индекса + валидация (`ProjectId`, `sha256`, каналы, стратегии)
- [x] План установки и проверка артефакта (чистая логика + тесты)
- [x] Заготовка Tauri v2 + React/Vite
- [x] ADR 0001–0005
- [x] Скелеты `berth-registry` (схемы, скрипты, CI) и `berth-docs` (Starlight)

## M1 — Реестр оживает

- [ ] `berth-registry`: `sync.mjs` реально собирает индекс из релизов GitHub (topic `berth`)
- [ ] Подпись индекса в CI + публикация на GitHub Pages
- [ ] Генерация ed25519-ключей, публичный ключ в `berth/src/keys.rs` (build-time env)
- [ ] `berth-registry`: `reqwest`-реализация `Transport`, проверка подписи и схема-версии

## M2 — Установка работает (сначала CLI)

- [ ] `apps/cli`: `berth list / install <id> / update / uninstall`
- [ ] Распаковка архивов (`zip`, `tar.gz`, `tar.xz`) с защитой от path traversal
- [ ] shim-скрипты и `.desktop`-файлы
- [ ] `berth-store`: SQLite (rusqlite) вместо in-memory
- [ ] Откат на предыдущую версию

## M3 — Desktop UI

- [ ] Каталог с поиском/фильтрами по тегам и ОС
- [ ] Карточка проекта: версии, заметки к релизу, размер, источник
- [ ] Прогресс скачивания, пауза, отмена
- [ ] Настройки: канал (stable/beta), каталог установки, прокси

## M4 — Полировка релиза

- [ ] Подпись и нотаризация macOS, Authenticode для Windows
- [ ] Апдейтер самого приложения (`tauri-plugin-updater`)
- [ ] Первые собственные проекты в реестре (5+)
- [ ] Документация опубликована на Pages, README-бейджи
