# Berth

Кросс-платформенный хаб для моих open-source проектов: каталог, установка, обновление и запуск.

«Berth» — причал. Проекты «швартуются» к хабу: находит их в реестре, ставит в изолированный
каталог, отслеживает версии и умеет откатываться назад.

> **Статус:** скелет. Работает только доменная модель (крейты + тесты). UI и сеть — следующие этапы,
> см. [ROADMAP.md](ROADMAP.md).

## Три репозитория

| Репозиторий       | Что это                                                | Технологии                  |
| ----------------- | ------------------------------------------------------ | --------------------------- |
| `berth`           | Приложение: ядро на Rust + UI, Tauri v2                | Rust, Tauri 2, React, MUI   |
| `berth-registry`  | **Данные**: манифесты проектов и подписанный `index.json` | JSON, Node-скрипты, Actions |
| `berth-docs`      | Документация для пользователей и контрибьюторов        | Astro Starlight             |

Разделение важное: реестр — это данные, а не код. Приложение не полагается на GitHub API в рантайме,
оно читает один подписанный файл индекса (см. [ADR 0001](docs/adr/0001-registry-as-data.md)).

## Стек

- **Rust 2024 edition** (1.85+), workspace из четырёх крейтов, никакой I/O-магии в доменной модели.
- **Tauri v2** — нативные бандлы (~5–10 МБ), системный webview, апдейтер приложения из коробки.
- **React + Vite + TypeScript** для UI.
- **Material Design 3** через MUI: тональные поверхности, скругления 16/28, Roboto. Токены темы —
  `apps/desktop/src/theme.ts`, решение — [ADR 0006](docs/adr/0006-ui-material-design.md).
- Никакой БД-сервер: локальное состояние в SQLite (позже), сейчас — трейт `StateStore`.

## Структура

```
berth/
├── apps/
│   └── desktop/          # Tauri-приложение (UI + команды)
│       ├── src/          # React + Vite
│       └── src-tauri/    # Rust-обвязка Tauri, отдельный crate
├── crates/
│   ├── berth-core/       # домен: манифест, индекс, target, стратегии установки
│   ├── berth-registry/   # загрузка/кэш/проверка подписи индекса (trait Transport)
│   ├── berth-install/   # план установки, sha256, выбор артефакта
│   └── berth-store/      # локальное состояние: что установлено, откат
├── docs/
│   └── adr/              # архитектурные решения (0001–0005)
├── ARCHITECTURE.md       # как всё устроено
└── ROADMAP.md            # этапы работ
```

## Сборка

```bash
# ядро: типы, тесты, без сети
cargo test --workspace

# UI (пока не подключён к ядру)
cd apps/desktop
npm install
npm run tauri dev      # нужен Rust + системные зависимости Tauri
```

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
