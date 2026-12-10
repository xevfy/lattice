## Установка

Скачайте установщик для своей системы из раздела **Assets** ниже. Это обычные сборки
Lattice, а не исходники.

### macOS

- `*-aarch64.dmg` — Apple Silicon (M1/M2/M3/M4);
- `*-x64.dmg` — Intel.

Откройте DMG, перетащите **Lattice** в `Applications`. Сборка не нотаризована Apple,
поэтому при первом запуске macOS может показать предупреждение: нажмите на приложение
правой кнопкой → **Открыть** → **Открыть**.

### Windows

- `*-setup.exe` — установщик NSIS;
- `*.msi` — установщик MSI.

Если SmartScreen предупреждает о неизвестном издателе, нажмите **Подробнее** →
**Выполнить в любом случае**.

### Linux

- **AppImage** — портативный вариант:
  ```bash
  chmod +x Lattice*.AppImage
  ./Lattice*.AppImage
  ```
- **Debian/Ubuntu**:
  ```bash
  sudo apt install ./Lattice*.deb
  ```
- **Fedora/RHEL**:
  ```bash
  sudo dnf install ./Lattice*.rpm
  ```

### Проверка загрузки

В релизе лежит `SHA256SUMS`. Проверить файлы можно так:

```bash
sha256sum -c SHA256SUMS          # Linux
shasum -a 256 -c SHA256SUMS      # macOS
```

### После первого запуска

Lattice по умолчанию читает публичный подписанный реестр
`https://xevfy.github.io/lattice-registry`. Другой источник можно указать в настройках
приложения или через переменную окружения `LATTICE_REGISTRY` — локальную папку или
HTTPS-базовый URL.

Подробнее: [docs/INSTALL.md](https://github.com/xevfy/lattice/blob/main/docs/INSTALL.md).
