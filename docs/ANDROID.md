# Android

Melora's Android client is based on the Android implementation contributed to Rustify in [PR #114](https://github.com/Davidonchik/rustify/pull/114). It uses the shared `rust-glass` renderer with Vulkan and the native `rustify-mobile` crate.

## Implemented

- NativeActivity host and touch-oriented mobile interface.
- Spotify device-code sign-in, home, search, library, browse, recents, artist and album details.
- Streaming playback, queue, lyrics and saved session state.
- Android foreground playback service, MediaSession, audio focus and media notification controls.
- On-disk cover cache and GPU texture refresh after app resume.

## Project layout

| Path | Role |
|---|---|
| `android/` | Gradle project, manifest, Android resources |
| `crates/rustify-mobile/` | Mobile UI, playback/session state and Android entry point |
| `crates/rustify-playplay/` | Separately licensed PlayPlay engine and resources |
| `vendor/rust-glass/` | Shared renderer with Android host and touch support |
| `vendor/winit/` | Vendored windowing library with Android support |
| `scripts/android.ps1` | Windows build, install, run and log helper |

## Android identity

- Display name: **Melora**
- Application ID / Java package: `app.melora.music`
- Native library: `librustify_mobile.so` (kept for compatibility with the Rust crate and JNI entry points)
- Minimum Android version: API 26
- Vulkan is required by the manifest.

## Build on Windows

Install Android SDK platform-tools, Android NDK `29.0.14206865`, JDK 17 or newer, Rust toolchain `1.98.1`, the Android Rust targets and `cargo-ndk`. Then run:

```powershell
scripts/android.ps1 build
scripts/android.ps1 run
scripts/android.ps1 log
```

Set `MELORA_ANDROID_ROOT` to change the default Android SDK/AVD/Gradle directory. The script can target `arm64-v8a` or `x86_64`.

The app is an independent project and is not affiliated with Spotify AB. See [ATTRIBUTION.md](../ATTRIBUTION.md) for upstream credits and licensing boundaries.
