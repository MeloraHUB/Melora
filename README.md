# Melora

**Melora** is an open-source music player built with Rust. It brings a native Android experience to the Rustify codebase, using a Vulkan-powered renderer and a shared playback engine.

## Android

- Spotify sign-in through device-code authorization;
- Home, search, library, browse, recent items, artist and album pages;
- streaming playback, queue management and synchronized lyrics;
- background playback with Android media-session and notification controls;
- persistent sessions, cached cover art and texture recovery after app resume.

Melora is an independent third-party project and is **not affiliated with, endorsed by, or sponsored by Spotify AB**. Spotify is a trademark of its respective owner. Access to Spotify features depends on Spotify account availability and applicable Spotify terms.

## Build

The Android project is in `android/`; the native Rust application is in `crates/rustify-mobile/`.

On Windows, with the Android SDK, NDK, JDK 17+, Rust 1.98.1 and `cargo-ndk` installed:

```powershell
scripts/android.ps1 build
scripts/android.ps1 run
```

The build script targets the connected device when available, otherwise x86_64. See the script and Gradle files for toolchain versions and configuration.

## Project identity and upstream

Melora is an independent adaptation of [Rustify](https://github.com/Davidonchik/rustify). The Android implementation was contributed in [Bourdon94m/rustify#114](https://github.com/Davidonchik/rustify/pull/114). Melora changes the Android application identity and project documentation and integrates that Android port with the Melora repository. These changes do not imply endorsement by the upstream authors.

See [ATTRIBUTION.md](ATTRIBUTION.md) for author credits, license links and the changes made in this fork.

## Licensing

The Rustify/Melora project code is distributed under the [MIT License](LICENSE), with original copyright and license notices retained.

The separately identified **PlayPlay crate (its implementation and resource files)** is subject to **CC BY-NC-SA 4.0**. Their attribution and terms are documented in [the PlayPlay notice](crates/rustify-playplay/src/data/NOTICE.md) and [ATTRIBUTION.md](ATTRIBUTION.md). The PlayPlay code and resources, and adaptations of them, must be attributed, used non-commercially and shared under the same license. The CC license does not replace the MIT license for the rest of the codebase.

Third-party components in `vendor/` retain their own license files and notices.
