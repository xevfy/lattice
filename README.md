# Lattice

Кросс-платформенный хаб для моих open-source проектов: каталог, установка, обновление, откат и
запуск. Один движок для GUI и CLI.

> Статус: прототип. Публичный реестр и релизы уже работают; каталог пополняется манифестами.

## Возможности

- каталог из локальной папки или HTTPS, только подписанный `index.json`; GitHub API в рантайме
  не вызывается;
- установка `zip`, `tar.gz`, `tar.xz`, одиночных бинарников, а также внешних стратегий:
  `native-installer` (`.pkg`, `msi`, `exe`, `deb`, `rpm`);
- проверка `sha256`, атомарная активация версии;
- обновление, откат на предыдущую версию, удаление установки, отмена загрузки и очередь установок
  в UI;
- SQLite-состояние (`installed.db`) с миграцией старого `installed.json`.

## Установка

Готовые сборки лежат в [GitHub Releases](https://github.com/xevfy/lattice/releases/latest):

- macOS — `.dmg` для Apple Silicon и Intel;
- Windows — `.exe` (NSIS) и `.msi`;
- Linux — `.AppImage`, `.deb` и `.rpm`.

macOS-сборка не нотаризована Apple, поэтому при первом запуске может понадобиться
**правый клик → Открыть**. На Windows SmartScreen может попросить
**Подробнее → Выполнить в любом случае**. Контрольные суммы — в `SHA256SUMS`.

После запуска Lattice использует публичный подписанный реестр
`https://xevfy.github.io/lattice-registry`. Другой источник задаётся в настройках или
через `LATTICE_REGISTRY`.

Подробные инструкции для всех платформ: [docs/INSTALL.md](docs/INSTALL.md).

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
npm ci
npm run tauri dev
```

Источник реестра задаётся в настройках приложения — папка или HTTPS-базовый URL; он хранится в
`settings.json` рядом с `installed.db` и его же читает CLI. Если источник не задан:
`LATTICE_REGISTRY` → `https://xevfy.github.io/lattice-registry`. Для локальной разработки
задайте `LATTICE_REGISTRY=../lattice-registry`. Подпись индекса проверяется, если задан
`LATTICE_PUBKEY` (base64 ed25519).

## Релизы

Пуш тега `vX.Y.Z` запускает [`.github/workflows/release.yml`](.github/workflows/release.yml):
workflow собирает Windows-установщики, AppImage/deb/rpm и публикует GitHub Release.
macOS DMG собираются локально на macOS и прикрепляются к тому же релизу — в этом
аккаунте GitHub-hosted macOS runners недоступны. Версия в
`apps/desktop/src-tauri/tauri.conf.json` должна совпадать с тегом без `v`.
Порядок выпуска и проверки описан в [docs/RELEASES.md](docs/RELEASES.md).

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
docs/INSTALL.md     # установка из релизов
docs/RELEASES.md    # процесс релиза
docs/adr/           # архитектурные решения
```

## Репозитории

- `lattice` — код;
- `lattice-registry` — подписанные данные каталога;
- `lattice-site` — сайт и документация на [lattice.xevfy.xyz](https://lattice.xevfy.xyz).

## Лицензия

MIT, см. [LICENSE](LICENSE).
