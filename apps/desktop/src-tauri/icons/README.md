# Иконки

Здесь лежат иконки бандла (`icon.icns`, `icon.ico`, `32x32.png`, `128x128.png`, `128x128@2x.png`).

Они генерируются из исходника `apps/desktop/app-icon.png` (1024×1024):

```bash
cd apps/desktop
npm install
npm run tauri icon app-icon.png
```

Команда создаёт весь набор файлов в этой папке; `gen/` остаётся в `.gitignore`. Если появились
`icons/android/` и `icons/ios/`, а мобильные таргеты не используются — их можно удалить.
До генерации `npm run tauri dev` может ругаться на отсутствие иконок — это ожидаемо.
