# Установка Lattice

Готовые сборки публикуются в
[GitHub Releases](https://github.com/xevfy/lattice/releases/latest). В релиз попадают
установщики для macOS, Windows и Linux, собранные из тега `vX.Y.Z`.

## Что скачать

| Система | Файл | Примечание |
| --- | --- | --- |
| macOS, Apple Silicon | `Lattice_*_aarch64.dmg` | M1/M2/M3/M4 |
| macOS, Intel | `Lattice_*_x64.dmg` | x86_64 |
| Windows | `Lattice_*_x64-setup.exe` | NSIS, рекомендуется |
| Windows | `Lattice_*_x64_*.msi` | MSI для управляемой установки |
| Linux | `Lattice_*_amd64.AppImage` | портативный вариант |
| Linux | `Lattice_*_amd64.deb` | Debian/Ubuntu |
| Linux | `Lattice-*.x86_64.rpm` | Fedora/RHEL |

Точные имена файлов зависят от версии. Ориентируйтесь на расширение и архитектуру.
В релизе также лежит `SHA256SUMS` для проверки целостности.

## macOS

1. Скачайте DMG для своей архитектуры.
2. Откройте образ и перетащите **Lattice** в `Applications`.
3. Запустите приложение из `Applications`.

Сборки не нотаризованы Apple. Если система пишет, что приложение нельзя открыть,
нажмите на него в Finder правой кнопкой → **Открыть** → **Открыть**. После первого
подтверждения приложение запускается обычным способом.

## Windows

1. Скачайте `.exe` (NSIS) или `.msi`.
2. Запустите установщик и следуйте подсказкам.
3. Если SmartScreen предупреждает о неизвестном издателе, нажмите **Подробнее** →
   **Выполнить в любом случае**.

Для работы Lattice нужен WebView2. На актуальных Windows 10/11 он уже установлен;
если нет — установщик предложит поставить компонент.

## Linux

### AppImage

```bash
chmod +x Lattice_*_amd64.AppImage
./Lattice_*_amd64.AppImage
```

AppImage не требует установки. Для интеграции с рабочим столом можно использовать
AppImageLauncher или создать `.desktop`-файл вручную.

### Debian / Ubuntu

```bash
sudo apt install ./Lattice_*_amd64.deb
```

### Fedora / RHEL

```bash
sudo dnf install ./Lattice-*.x86_64.rpm
```

Для сборок нужны WebKitGTK 4.1 и GTK 3 — они есть в стандартных репозиториях
современных дистрибутивов.

## Проверка контрольной суммы

Скачайте `SHA256SUMS` из того же релиза и положите рядом с установщиком:

```bash
sha256sum -c SHA256SUMS          # Linux
shasum -a 256 -c SHA256SUMS      # macOS
```

## Первый запуск

Lattice по умолчанию читает публичный подписанный каталог:

```text
https://xevfy.github.io/lattice-registry
```

Подпись `index.json` проверяется встроенным публичным ключом. Если нужен другой
реестр, укажите его в настройках приложения. Для локальной разработки можно задать
переменную окружения:

```bash
export LATTICE_REGISTRY=/path/to/lattice-registry
```

Значением может быть локальная папка с `index.json` или HTTPS-базовый URL. Настройка
из UI имеет приоритет над переменной окружения.

## Обновление и удаление

- Новые версии Lattice ставятся из нового GitHub Release: скачайте установщик
  заново. Проекты, установленные через Lattice, и их состояние сохраняются.
- macOS: удалите `Lattice.app` из `Applications`.
- Windows: **Параметры → Приложения → Установленные приложения → Lattice → Удалить**.
- Linux: удалите пакет (`sudo apt remove lattice` / `sudo dnf remove lattice`) или
  удалите AppImage.

## Сборка из исходников

Если готовой сборки нет или нужна своя:

```bash
git clone https://github.com/xevfy/lattice.git
cd lattice/apps/desktop
npm ci
npm run tauri build
```

Для macOS/Windows/Linux нужны зависимости Tauri v2: Rust, Node.js 22+, WebKitGTK 4.1
и GTK 3 на Linux. Полный список команд и разработка через `npm run tauri dev` — в
[README](../README.md).
