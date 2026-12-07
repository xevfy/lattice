# Архитектура Lattice

## Задача

Один вход ко всем моим проектам на Windows, macOS и Linux: увидеть каталог, поставить нужное,
обновить, запустить, при необходимости откатиться. Никакого «скачай zip с релизов руками».

## Принципы

1. **Реестр — данные, приложение — код.** Приложение читает один подписанный `index.json`.
   GitHub API нужен только боту, который этот индекс собирает.
2. **Ничей код не выполняется на этапе каталога.** Скачивание, проверка и установка — отдельные
   шаги с явными границами. Стратегия установки объявлена в манифесте, а не угадывается.
3. **Домен не знает про сеть и диск.** `lattice-core` — чистые типы и валидация, покрывается тестами
   без моков. Сеть спрятана за трейтом `Transport` в `lattice-registry`, диск — в `lattice-store`,
   а исполнение плана (HTTP, архивы, атомарный `rename`) живёт в `lattice-runtime`.
4. **Атомарность.** Установка идёт в staging-каталог, затем `rename` в целевой. Прерванная
   установка не оставляет полурабочий каталог.
5. **Доверие явное.** Публичный ключ вшит в бинарь; индекс без валидной подписи не принимается.

## Поток данных

```
GitHub releases ──(bot, cron)──> lattice-registry
                                     │
                          projects/*.project.json
                                     │ build-index + sign
                                     ▼
                              index.json + index.json.sig
                                     │ (static HTTPS: Pages/CDN)
                                     ▼
  ┌────────────────────────── Lattice (desktop) ──────────────────────────┐
  │ 1. GET index.json (ETag, кэш)                                       │
  │ 2. verify(ed25519): schema_version, generated_at, signature          │
  │ 3. выбрать проект → версию → артефакт под (os, arch)                 │
  │ 4. скачать артефакт → sha256 + size (+ подпись, если есть)           │
  │ 5. применить InstallStrategy (portable / native / package manager)   │
  │ 6. staging → atomic rename в каталог версии                          │
  │ 7. записать InstalledApp в локальный store (для обновлений/откатов)   │
  └──────────────────────────────────────────────────────────────────────┘
```

Обновление и откат не переустанавливают всё заново: `update` сравнивает версию из `installed.json`
с последней в канале, а `rollback` переключает `install_dir` на каталог `previous` и переписывает shim.
Каталоги старых версий остаются на диске — поэтому откат работает и офлайн.

## Модель данных

- `ProjectManifest` — метаданные проекта + список `Release`.
- `Release` — `semver::Version`, канал (`stable`/`beta`/`nightly`), список `Artifact`.
- `Artifact` — `Target { os, arch }`, `url`, `sha256`, `sizeBytes`, опциональная `signature`,
  `install: InstallStrategy`.
- `InstallStrategy`:
  - `portable` — распаковать архив, опционально срезать корневую папку, указать `executable`;
  - `native-installer` — запустить системный установщик (`msi`/`pkg`/`dmg`/`deb`/`rpm`/`appimage`)
    с заданными silent-аргументами;
  - `package-manager` — делегировать в `brew`/`winget`/`scoop`/`apt`/`dnf`/`pacman`;
  - `raw` — одиночный бинарник.
- `RegistryIndex` — упрощённый каталог (`id`, `name`, `latest`, `manifestPath`), чтобы UI открывался
  без загрузки всех манифестов.

Схемы: `lattice-registry/schema/*.schema.json`, человекочитаемо — `lattice-registry/SCHEMA.md`.

## Крейты

| Крейт            | Ответственность                                                             | Зависимости |
| ---------------- | --------------------------------------------------------------------------- | ----------- |
| `lattice-core`     | Типы, валидация `ProjectId`, выбор артефакта под target, проверка манифеста   | serde, semver, thiserror |
| `lattice-registry` | `Transport` (HTTP-абстракция), ETag-кэш, `TrustAnchor` (ed25519)             | ed25519-dalek, base64 |
| `lattice-install`  | `plan()` → шаги установки, sha256-хэшер, проверка размера/контрольной суммы   | sha2 |
| `lattice-store`    | `Paths` под каждую ОС, `StateStore` (SQLite + миграция JSON), откат          | rusqlite |
| `lattice-runtime`  | Исполнение плана: HTTPS (`ureq`), архивы, стратегии, staging → rename, shims  | ureq, tar, flate2, zip, lzma-rs |

`apps/desktop/src-tauri` — тонкая обвязка: команды Tauri вызывают крейты, вся логика снаружи.
`apps/cli` — тот же движок без GUI: `lattice list / show / install / installed / which / run / uninstall`.

## Интерфейс

Tauri v2 + React, стиль — **Material Design 3** (MUI, см. [ADR 0006](docs/adr/0006-ui-material-design.md)):

- тональные поверхности вместо тяжёлых теней, скругления 16 (карточки) и 28 (пилюли, поиск);
- Roboto, локализованный (`@fontsource/roboto`), без внешнего CDN — приложение работает офлайн;
- светлая и тёмная тема: переключатель в шапке, выбор запоминается в `localStorage`;
- каталог — сетка карточек `repeat(auto-fill, minmax(320px, 1fr))`, слева фильтры и теги;
- состояния: скелетоны при загрузке, пустое состояние, баннер при ошибке реестра, снэкбар на действия.

UI не знает про сеть: он вызывает команды Tauri и получает уже готовые данные.

## Пути на диске

| ОС      | Программы                          | Состояние                                      |
| ------- | ---------------------------------- | ---------------------------------------------- |
| macOS   | `~/Applications/Lattice/<id>/<ver>`  | `~/Library/Application Support/lattice`          |
| Linux   | `~/.local/share/lattice/apps/<id>/<ver>` | `~/.local/share/lattice`                     |
| Windows | `%LOCALAPPDATA%\Lattice\apps\<id>\<ver>` | `%LOCALAPPDATA%\Lattice`                     |

Плюс `bin/` со shim-скриптами (`~/.local/bin` на POSIX, `%LOCALAPPDATA%\Lattice\bin` на Windows)
и `.desktop`-файлы на Linux.

## Доверие и безопасность

- Индекс подписывается **ed25519** (raw base64 sig от `index.json`), ключ хранится в GitHub Secrets,
  публичная часть вшита в приложение на этапе сборки.
- Каждый артефакт проверяется по `sha256` и `sizeBytes` до распаковки/запуска.
- Необязательная `signature` артефакта — ed25519 над `sha256` в нижнем регистре. Если подпись
  указана, а `LATTICE_PUBKEY` не задан, установка останавливается: нельзя молча понизить доверие.
- URL только `https://` и только из белого списка хостов (`github.com`, `objects.githubusercontent.com`,
  свой CDN).
- Никаких `sh -c` из манифеста: аргументы передаются списком, silent-флаги — из объявленного набора.
- `package-manager` и `native-installer` запускаются без shell; их результат фиксируется как
  внешняя установка. Lattice не удаляет чужие файлы и не обещает откат там, где версиями управляет
  система.
- Подробнее — [ADR 0004](docs/adr/0004-trust-model.md).

## Не-цели (пока)

- Магазин сторонних разработчиков и модерация чужих проектов.
- Демоны/фоновые автозапуски, телеметрия.
- Синхронизация установленного между машинами.
