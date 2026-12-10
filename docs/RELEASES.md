# Релизы Lattice

Релиз — это тег `vX.Y.Z` и опубликованный GitHub Release с установщиками для macOS,
Windows и Linux. Сборку и публикацию выполняет
[`.github/workflows/release.yml`](../.github/workflows/release.yml).

## Перед релизом

1. Обновите версию в трёх местах:
   - `apps/desktop/package.json`;
   - `apps/desktop/src-tauri/tauri.conf.json`;
   - `Cargo.toml` (`workspace.package.version`, если меняется версия workspace).
2. Убедитесь, что версия в `tauri.conf.json` совпадает с тегом без `v`.
3. Прогоните проверки:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cd apps/desktop && npm ci && npm run build
   ```

4. Закоммитьте изменения и запушьте `main`.

## Публикация

```bash
git tag v0.1.0
git push origin v0.1.0
```

Тег запускает workflow. Он собирает Linux и Windows:

- Linux: `.AppImage`, `.deb`, `.rpm` для `x86_64-unknown-linux-gnu`;
- Windows: `.exe` (NSIS) и `.msi` для `x86_64-pc-windows-msvc`.

После успешной сборки job `publish` создаёт **опубликованный** (не draft) GitHub
Release, прикрепляет установщики и `SHA256SUMS`. Текст релиза берётся из
[`.github/RELEASE_NOTES.md`](../.github/RELEASE_NOTES.md).

### macOS

В этом аккаунте GitHub-hosted macOS runners не запускаются: jobs висят в очереди и
отменяются через 15 минут. Поэтому macOS DMG собираются локально на Mac и
прикрепляются к уже созданному релизу:

```bash
cd apps/desktop
export LATTICE_PUBKEY="$(gh variable get LATTICE_PUBKEY)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target aarch64-apple-darwin
npm run tauri build -- --target x86_64-apple-darwin

gh release upload v0.1.0 \
  src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/Lattice_*_aarch64.dmg \
  src-tauri/target/x86_64-apple-darwin/release/bundle/dmg/Lattice_*_x64.dmg \
  --clobber
```

После добавления DMG пересоберите контрольные суммы из **всех** файлов релиза:

```bash
mkdir -p /tmp/lattice-release && cd /tmp/lattice-release
gh release download v0.1.0 --dir .
rm -f SHA256SUMS
sha256sum -- * > SHA256SUMS
gh release upload v0.1.0 SHA256SUMS --clobber
```

Если macOS runner снова доступен, включите repository variable `BUILD_MACOS=true`:
workflow соберёт обе архитектуры сам и включит их в `SHA256SUMS`.

## Ручной запуск и перезапуск

Если нужно пересобрать уже существующий тег:

1. Откройте **Actions → release → Run workflow**.
2. Укажите существующий тег, например `v0.1.0`.
3. Запустите workflow.

Workflow проверяет, что версия в `tauri.conf.json` совпадает с тегом. Если релиз уже
существует, ассеты обновляются через `gh release upload --clobber`, а заголовок и
описание — через `gh release edit`.

## Публичный ключ реестра

В релизную сборку компилируется `LATTICE_PUBKEY` из repository variable. Это тот же
ed25519-ключ, которым подписан публичный `index.json` в `lattice-registry`. Без него
приложение не сможет проверить подпись каталога.

Проверить значение:

```bash
gh variable list --repo xevfy/lattice
```

## Подпись приложений

Сейчас macOS-сборка не нотаризована, а Windows-установщик не подписан коммерческим
сертификатом. Поэтому в документации описаны обходы Gatekeeper и SmartScreen. Если
появятся сертификаты, добавьте соответствующие секреты
(`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`,
`TAURI_SIGNING_PRIVATE_KEY` и т.п.) и обновите workflow.

## Что проверить после релиза

- [ ] В Release есть DMG для обеих архитектур macOS.
- [ ] В Release есть `.exe`/`.msi` для Windows.
- [ ] В Release есть `.AppImage`, `.deb` и `.rpm` для Linux.
- [ ] `SHA256SUMS` прикреплён и совпадает с файлами.
- [ ] Ссылка `https://github.com/xevfy/lattice/releases/latest` открывает новый релиз.
- [ ] Установленная сборка видит публичный реестр и показывает проекты.
