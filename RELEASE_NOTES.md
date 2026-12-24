# Melora 0.1.8

Первый публичный выпуск Melora — независимого музыкального клиента на Rust.

## Возможности

- Нативное приложение для Windows, Linux и macOS.
- Android-приложение с фоновым воспроизведением, MediaSession и системными медиакнопками.
- Авторизация Spotify, поиск, библиотека, альбомы, исполнители, тексты песен и очередь.
- Потоковое воспроизведение, сохранение сессии и кэширование обложек.

## Android

Сборки Android включают следующие ABI:
- `arm64-v8a` — современные 64-битные ARM-устройства.
- `armeabi-v7a` — 32-битные ARM-устройства.
- `x86` — 32-битные x86-эмуляторы.
- `x86_64` — 64-битные x86-эмуляторы и устройства.

| Platform | Files |
| --- | --- |
| Windows x64 | `Rustify-0.1.8-windows-x86_64-Setup.exe` (installer) or `Rustify-0.1.8-windows-x86_64.exe` (portable) |
| macOS 12+ (Apple Silicon and Intel) | `Rustify-0.1.8-macos-universal.dmg` or `.zip` |
| Linux x86_64 (glibc 2.39+) | `.deb`, `.rpm`, Arch `.pkg.tar.zst`, AppImage, `.tar.gz`, or the standalone binary |
| NixOS / Nix | `nix run github:MeloraHUB/Melora` or `nix profile install github:MeloraHUB/Melora` |

The macOS app is ad-hoc signed. See the [macOS guide](https://github.com/MeloraHUB/Melora/blob/v0.1.8/MACOS.md#running-on-a-mac) for first-launch instructions.

[Full changelog](https://github.com/MeloraHUB/Melora/compare/v0.1.7...v0.1.8) · [License and third-party resources](https://github.com/MeloraHUB/Melora/tree/v0.1.8#license-and-third-party-resources)
