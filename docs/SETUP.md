# Среда и установка

## Сборка на Windows x64

Нужны rustup со stable-x86_64-pc-windows-msvc, MSVC Build Tools с компонентами C++ для настольных приложений и Windows SDK, Node.js LTS с npm. Для запуска нужен WebView2 Evergreen Runtime. Его автономный установщик включён в NSIS. Rust и Node нужны только для разработки.

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup component add rustfmt clippy
cargo install tauri-cli --version "^2" --locked
cargo install cargo-audit cargo-deny --locked
npm ci
cargo tauri build
```

Для воспроизведения аудита команды перечислены в AUDIT.md. Установщик предназначен для текущего пользователя. Сертификат подписи кода не предоставлялся.

## Среда этой сборки

Рабочая машина использует Linux x64. Node.js 24.22.3, npm 11.19.1, GCC и Chromium уже были доступны. Без прав администратора в рабочем каталоге установлены rustup, Rust stable 1.100.1, rustfmt, Clippy и стандартная библиотека x86_64-pc-windows-gnu. Для линковки распакованы Debian MinGW-w64 GCC 14 POSIX, binutils, заголовки и runtime. Для упаковки использован NSIS из Debian; Tauri загрузил свой проверяемый по хешу NSIS-плагин и официальный автономный WebView2 x64.

Установлены CLI Tauri 2.13.0, cargo-audit 0.23.0, cargo-deny 0.22.2, зависимости Cargo и npm. Для проверки использованы Playwright Core с системным Chromium, Prettier и 7-Zip. Кросс-сборка выполнялась командой cargo tauri build --target x86_64-pc-windows-gnu. MSVC, WebView2 и сам установщик на Linux не запускались. Пакеты и базы advisory загружались для сборки и аудита. Файлы сохранений обрабатывались локально.
