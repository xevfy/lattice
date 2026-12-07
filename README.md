# Lattice

Кросс-платформенный хаб для моих open-source проектов: каталог, установка, обновление, откат и
запуск. Один движок для GUI и CLI.

> Статус: прототип. Реестр пока пуст — проекты добавляются манифестами.

## Возможности

- каталог из локальной папки или HTTPS, только подписанный `index.json`; GitHub API в рантайме
  не вызывается;
- установка `zip`, `tar.gz`, `tar.xz`, одиночных бинарников, а также внешние стратегии:
  `package-manager` (`brew`, `winget`, `scoop`, `apt`, `dnf`, `pacman`) и `native-installer`
  (`.pkg`, `msi`, `exe`, `deb`, `rpm`);
- проверка `sha256`, опциональная ed25519-подпись артефактов, атомарная активация версии;
- обновление, откат на предыдущую версию, удаление установки, отмена загрузки и очередь установок
  в UI;
- SQLite-состояние (`installed.db`) с миграцией старого `installed.json`.

## CLI

```bash
cargo run -p lattice-cli -- --registry ../lattice-registry list
cargo run -p lattice-cli -- --registry ../lattice-registry install ion
cargo run -p lattice-cli -- install ion --version 0.1.0
cargo run -p lattice-cli -- update
cargo run -p lattice-cli -- rollback ion
cargo run -p lattice-cli -- run ion --version
cargo run -p lattice-cli -- installed
cargo run -p lattice-cli -- uninstall ion
```

`ion` — пример id из стандарта имён; ставить можно любой проект, который есть в реестре.

## Сборка

```bash
cargo test --workspace

cd apps/desktop
npm install
npm run tauri dev
```

Источник реестра задаётся в настройках приложения — папка или HTTPS-базовый URL; он хранится в
`settings.json` рядом с `installed.db` и его же читает CLI. Если источник не задан:
`LATTICE_REGISTRY` → `~/Projects/lattice-registry`. Подпись индекса проверяется, если задан
`LATTICE_PUBKEY` (base64 ed25519). Артефакты подписываются тем же ключом в реестре:
`npm run sign-artifacts`.

## Структура

```
apps/cli/           # CLI
apps/desktop/       # Tauri v2 + React + MUI
crates/
  lattice-core/     # домен: манифест, индекс, target, стратегии
  lattice-registry/ # загрузка, кэш и проверка подписи индекса
  lattice-install/  # план установки, sha256, выбор артефакта
  lattice-store/    # пути ОС и состояние (SQLite)
  lattice-runtime/  # HTTP, архивы, установка, shims
docs/adr/           # архитектурные решения
```

## Репозитории

- `lattice` — код;
- `lattice-registry` — подписанные данные каталога;
- `lattice-docs` — документация.

## Лицензия

MIT, см. [LICENSE](LICENSE).
