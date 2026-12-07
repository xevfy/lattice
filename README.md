# Berth

Кросс-платформенный хаб для моих open-source проектов: каталог, установка, обновление и запуск.

«Berth» — причал. Проекты «швартуются» к хабу: находит их в реестре, ставит в изолированный
каталог, отслеживает версии и умеет откатываться назад.

> **Статус:** рабочий прототип. Каталог читается из локального реестра (или HTTPS), установка
> реально скачивает артефакт, проверяет `sha256`, распаковывает и запускает — и в CLI, и в UI.
> Что ещё не сделано — [ROADMAP.md](ROADMAP.md).

## Что уже работает

```bash
# каталог из папки реестра
cargo run -p berth-cli -- --registry ../berth-registry list

# установка: скачивание, проверка sha256, распаковка в ~/Applications/Berth, shim в ~/.local/bin
cargo run -p berth-cli -- --registry ../berth-registry install ripgrep

# конкретная версия, обновления и откат
cargo run -p berth-cli -- install ripgrep --version 15.2.0
cargo run -p berth-cli -- update            # все установленные, или `update <id>`
cargo run -p berth-cli -- rollback ripgrep  # и обратно — повторным вызовом

# запуск, состояние, удаление
cargo run -p berth-cli -- run ripgrep --version
cargo run -p berth-cli -- installed
cargo run -p berth-cli -- uninstall ripgrep
```

Поддержаны архивы `zip`, `tar.gz` и `tar.xz`, одиночные бинарники (`raw`), а также внешние
стратегии: `package-manager` (`brew`, `winget`, `scoop`, `apt`, `dnf`, `pacman`) и
`native-installer` (`.pkg`, `msi`, `exe`, `deb`, `rpm`). Внешние установки помечены в UI и не
обещают откат — версиями управляет система.

Установка в UI показывает этапы (скачивание с процентом, проверка, распаковка, активация),
умеет отменяться, ставит несколько проектов в очередь по одному и откатывается на предыдущую
версию. В настройках — канал `stable`/`beta`/`nightly`, пути и статус ключа.

В реестре лежит `ripgrep` как настоящий пример: артефакты GitHub Releases, реальные `sha256` и
размеры. Демо-проекты (`lyrix`, `gitty`) показывают формат, но их артефакты — заглушки.

## Три репозитория

| Репозиторий       | Что это                                                | Технологии                  |
| ----------------- | ------------------------------------------------------ | --------------------------- |
| `berth`           | Приложение: ядро на Rust + UI, Tauri v2                | Rust, Tauri 2, React, MUI   |
| `berth-registry`  | **Данные**: манифесты проектов и подписанный `index.json` | JSON, Node-скрипты, Actions |
| `berth-docs`      | Документация для пользователей и контрибьюторов        | Astro Starlight             |

Разделение важное: реестр — это данные, а не код. Приложение не полагается на GitHub API в рантайме,
оно читает один подписанный файл индекса (см. [ADR 0001](docs/adr/0001-registry-as-data.md)).

## Стек

- **Rust 2024 edition** (1.85+), workspace из крейтов: домен, реестр, установка, состояние и
  «реальный движок» (сеть + архивы), плюс CLI.
- **Tauri v2** — нативные бандлы (~5–10 МБ), системный webview, апдейтер приложения из коробки.
- **React + Vite + TypeScript** для UI.
- **Material Design 3** через MUI: тональные поверхности, скругления 16/28, Roboto. Токены темы —
  `apps/desktop/src/theme.ts`, решение — [ADR 0006](docs/adr/0006-ui-material-design.md).
- Локальное состояние — SQLite (`installed.db`) через трейт `StateStore`; старый `installed.json`
  мигрирует автоматически при первом запуске.

## Структура

```
berth/
├── apps/
│   ├── cli/              # `berth`: list / show / install / run / uninstall
│   └── desktop/          # Tauri-приложение (UI + команды)
│       ├── src/          # React + Vite
│       └── src-tauri/    # Rust-обвязка Tauri, отдельный crate
├── crates/
│   ├── berth-core/       # домен: манифест, индекс, target, стратегии установки
│   ├── berth-registry/   # загрузка/кэш/проверка подписи индекса (trait Transport)
│   ├── berth-install/    # план установки, sha256, выбор артефакта
│   ├── berth-store/      # локальное состояние: что установлено, откат
│   └── berth-runtime/    # исполнение: HTTP, zip/tar.gz, атомарная установка, shims
├── docs/
│   └── adr/              # архитектурные решения (0001–0007)
├── ARCHITECTURE.md       # как всё устроено
└── ROADMAP.md            # этапы работ
```

## Сборка

```bash
# ядро и CLI: тесты без сети
cargo test --workspace

# CLI
cargo run -p berth-cli -- --help

# UI + приложение (реестр подхватится из ~/Projects/berth-registry)
cd apps/desktop
npm install
npm run tauri dev
```

Приложение ищет реестр в таком порядке: переменная `BERTH_REGISTRY` → `~/Projects/berth-registry` →
встроенный демо-каталог (в UI это явно подписано). Подпись индекса проверяется, если задан
`BERTH_PUBKEY` (base64 ed25519): переменной окружения или на этапе сборки — CI передаёт её в
`tauri build`, и ключ попадает в бинарь. Отдельные артефакты можно подписать тем же ключом:
`npm run sign-artifacts` в реестре, проверка — до распаковки.

Иконки для бандла генерируются один раз: `npm run tauri icon path/to/logo.png`
(подробности — в `apps/desktop/src-tauri/icons/README.md`).

## Переименование

`berth` — рабочее имя. Если меняешь, учти: имя встречается в `Cargo.toml`, `tauri.conf.json`
(`identifier`, `productName`), в путях реестра и в текстах документации:

```bash
grep -ril berth . --exclude-dir=node_modules --exclude-dir=target
```

## Лицензия

MIT, см. [LICENSE](LICENSE).
