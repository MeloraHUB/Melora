# Attribution and licensing

Melora is an independent adaptation. The upstream authors have not reviewed, sponsored or endorsed Melora.

## Rustify project and Android port

- **Original project:** Rustify, by Davidonchik and Rustify contributors — https://github.com/Davidonchik/rustify
- **Android port:** Bourdon94m and contributors — https://github.com/Davidonchik/rustify/pull/114 and https://github.com/Bourdon94m/rustify/tree/android/base
- **License for the Rustify project code:** MIT — see [LICENSE](LICENSE).
- **Changes made in Melora:** imported the Android implementation into the Melora repository; adapted the Android application ID and Java package to `app.melora.music`; changed the Android display name, theme identifiers, Gradle project name, build-script package ID and project documentation. The Android port remains credited to its upstream contributors.

The original MIT copyright and permission notice must remain with copies or substantial portions of the MIT-licensed code.

## PlayPlay implementation and resources — CC BY-NC-SA 4.0

The PlayPlay implementation and its resource files are separately identified in [crates/rustify-playplay/src/data/NOTICE.md](crates/rustify-playplay/src/data/NOTICE.md) as originating from **SpotiRip-Lossless**, by **mcbabel**:

- Source: https://github.com/mcbabel/SpotiRip-Lossless
- License: [Creative Commons Attribution-NonCommercial-ShareAlike 4.0 International](https://creativecommons.org/licenses/by-nc-sa/4.0/)

Attribution: “SpotiRip-Lossless” by mcbabel, linked above, licensed under CC BY-NC-SA 4.0.

Changes: Melora incorporates the PlayPlay implementation and its resource files as part of the imported project. The crate source files and resource payloads were carried over from the upstream Android-port branch; the Melora integration changes the surrounding application, Android identity and documentation. No endorsement by mcbabel or the upstream Rustify authors is implied.

These resources, and adaptations of those resources, must be attributed, used only for non-commercial purposes, and distributed under CC BY-NC-SA 4.0 with the license link provided. Do not apply additional legal or technological restrictions that prevent recipients from exercising the license rights.

## Other third-party components

Vendored dependencies retain their own license and copyright notices in their respective directories. In particular, see `vendor/winit/LICENSE` and any other license/notice files shipped with vendored components.
