<p align="center">
  <img src="assets/melora_logo.webp" width="104" alt="Melora logo">
</p>

<h1 align="center">Melora</h1>

<p align="center">
  <strong>English</strong>
  &nbsp;·&nbsp;
  <a href="README_RU.md">Русский</a>
</p>

<p align="center">
  <strong>An independent native Spotify client written in Rust — its own playback engine, catalog, and Liquid Glass UI.</strong>
</p>

<p align="center">
  <a href="https://github.com/MeloraHUB/Melora/releases/latest"><img src="https://img.shields.io/github/v/release/MeloraHUB/Melora?style=flat-square&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-5A67D8?style=flat-square" alt="Platforms: Windows, Linux, macOS">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/MeloraHUB/Melora?style=flat-square" alt="MIT license"></a>
  <a href="https://github.com/MeloraHUB/Melora/discussions"><img src="https://img.shields.io/badge/Discussions-GitHub-181717?style=flat-square&amp;logo=github&amp;logoColor=white" alt="GitHub Discussions"></a>
  <a href="https://github.com/MeloraHUB/Melora/discussions"><img src="https://img.shields.io/badge/Community-GitHub-181717?style=flat-square&amp;logo=github&amp;logoColor=white" alt="GitHub Discussions"></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/MeloraHUB/Melora/discussions"><strong>GitHub Discussions</strong></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/MeloraHUB/Melora/discussions">Community</a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Linux notes</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">macOS notes</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Melora home screen" width="100%">
</p>

Melora is not affiliated with Spotify AB. Playback, login, catalog, caching, and audio processing are implemented in this project; the app does not require the official Spotify client to be installed.

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/don-toliver.png" alt="Artist page — Don Toliver">
      <br>
      <sub><b>Artist pages</b> — top tracks, albums, singles, bio and verified badges</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/equalizer.png" alt="Equalizer — 6-band Basic mode with Underwater effect">
      <br>
      <sub><b>Equalizer &amp; effects</b> — 6/12 bands, presets, auto preamp, limiter, spectrum and effects</sub>
    </td>
  </tr>
</table>

## Download

The first official Melora release is being prepared. No Rustify or upstream build is distributed as a Melora release.

When the release is published, verified installers and packages will be available from the [official Melora Releases page](https://github.com/MeloraHUB/Melora/releases). The release will include Windows, macOS, Linux packages, Android APK/AAB, Flatpak and Snap artifacts where their platform checks pass.

For Linux repository installs, the Flatpak and Snap store listings will be linked here after their first-party publication is complete.

## Features

- OAuth device-flow login;
- Home with filters, search, library, playlists, albums, artists, and podcasts;
- queue, shuffle, repeat, autoplay, and smooth track transitions;
- Incremental playback of Ogg Vorbis, FLAC, and local files with a small audio buffer and a disk cache;
- Basic/Pro equalizer (6/12 bands), presets, auto preamp, limiter, spectrum, and effects: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- Two versions of the interface, Spotify and Liquid Glass, chosen on the first start and in Settings;
- Mix: songs of a playlist blend into each other on the beat, with tempo, key and an editor for every transition;
- Lyrics from Spotify and LRCLIB, highlighted by word, by line, or as a fill;
- Furigana above kanji, and Japanese, Korean and Chinese lyrics in Latin letters, worked out offline;
- Canvas and Discord Rich Presence with a built-in application;
- system media keys and headphone controls: SMTC on Windows, MPRIS2 on Linux, Now Playing on macOS;
- Spotify DJ for eligible Premium accounts: open DJ beside the volume slider, then type a request, pick a suggestion, or let DJ choose. DJ's spoken introductions bypass the music equalizer. Use **Skip speech** to skip one introduction or **Auto-skip voice** to skip all of them;
- [Spotify Connect (beta)](#spotify-connect-beta) for two-way playback control and device switching;
- GitHub Releases auto-updates in an iOS-style sheet: **Update Now / Not Now**, download progress/pause, and SHA-256 verification;
- one running copy: launching Melora again brings the open window forward, and reinstalling closes it automatically;
- Windows: per-user installer and portable `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz`, Flatpak, Snap, AUR, and NixOS/Nix flake; macOS: universal `.dmg` and `.zip`.

## Discord Rich Presence

Open the Discord desktop app and enable **Settings → Discord Rich Presence → Share listening activity** in Melora. Melora uses its registered Discord application (`1583970475883626640`) through [Discord's desktop RPC](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence#rich-presence-without-authentication). No bot token or separate launcher is needed.

The activity shows the title, artist, and playback progress. For public Spotify tracks and episodes, click the title or cover art to open Spotify. The **GitHub** button opens the [Melora repository](https://github.com/MeloraHUB/Melora). Discord only shows this button to other viewers. Pausing or stopping playback clears the activity. Resuming restores it at the current track position. Discord's Activity Privacy settings control who can see it.

Spotify Connect reports playback as a regular session, so completed plays can appear in Spotify listening history, Last.fm, Wrapped, and Spotify's own Discord integration. Melora's Discord Rich Presence shows the Melora activity.

## Spotify Connect (beta)

Sign in to the same Spotify account on both devices and enable **Settings → Playback → Spotify Connect (beta)** in Melora.

- To control Melora from your phone, select **Melora** in Spotify’s device picker.
- To control another device from Melora, start playback on that device and use Melora’s player bar.
- To move playback, open **Connect** in the player bar and choose a device.

Remote volume control depends on the device. If the slider is disabled, adjust the volume on the device playing the music.

## Proxy

Choose the proxy in **Settings → Proxy**, or with **Proxy settings** on the sign-in screen:

- **Auto** (default) uses the system proxy on Windows and macOS, and the `HTTPS_PROXY` and `ALL_PROXY` variables on every system. It does not read PAC scripts or a system proxy that is SOCKS only.
- **No proxy** always connects directly.
- **HTTP**, **SOCKS4**, and **SOCKS5** need a host and a port. HTTP and SOCKS5 also take a username and password. A SOCKS5 proxy looks up host names itself; with SOCKS4 your system does.

**Apply and reconnect** stops playback and running downloads, and connects to Spotify again. The choice covers everything Melora loads, including Spotify Connect and updates. The password is stored like your sign-in: encrypted on Windows and macOS, in a file only you can read on Linux.

## Windows installation

Run the portable `.exe` directly or use **Setup** to install Melora for your Windows account.

Open **Setup** or choose **Settings → Install Melora** in a portable copy. The default folder is `%LOCALAPPDATA%\Programs\Melora`. Click the free space indicator to switch drives, or use **Browse** to choose a folder. The bar shows how much space is in use. Setup adds a Start menu shortcut and, by default, a desktop shortcut. Melora opens automatically when installation finishes. You can delete the downloaded installer afterwards.

Updates replace `Melora.exe` in place and show a short list of changes once on Home. Reinstalling closes any open Melora window before replacing the app, and launching Melora while it is already open brings that window forward. To remove the app, use **Settings → Apps → Installed apps** in Windows. Uninstalling keeps your local data and sign-in. Sign out first if you want to remove the saved Melora session.

## Platforms

| OS | Build / run |
| --- | --- |
| Windows | `cargo build --locked --release --workspace`, then run `target\release\Melora.exe`. Run `.\scripts\package-windows.ps1` to create both downloads in `dist\windows`. |
| Linux | Build from source with `cargo build --release --workspace`; dependencies and run notes are in [LINUX.md](LINUX.md) |
| macOS | The GitHub Actions workflow `.github/workflows/release.yml` builds universal `.app`/`.dmg`/`.zip` bundles; see [MACOS.md](MACOS.md) |

## Building from source

You need Rust (edition 2021) and the system audio/graphics libraries:

- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libvulkan-dev`, `libssl-dev`, `build-essential`, `pkg-config`;
- macOS: Xcode Command Line Tools (CI uses `macos-15-intel`);
- Windows: MSVC toolchain and Windows SDK.

```sh
cargo build --release --workspace
cargo test --offline --workspace
```

## Support

Melora is a free, independent project. If you find it useful, you can support development on [GitHub Discussions](https://github.com/MeloraHUB/Melora/discussions).

## Community

Updates and discussion: [GitHub Discussions](https://github.com/MeloraHUB/Melora/discussions).

## Data and privacy

Spotify Connect is enabled by default. It registers this installation with Spotify and shares playback state, including the current Spotify track, position, volume, and upcoming tracks. Local files are excluded. You can turn it off in **Settings → Playback**.

When Connect is enabled, Melora also reports completed plays to Spotify (recently played / play history, stream summaries, and listening-activity presence) so Recents, Last.fm and stats match the official client. It sends two playback events plus resume-point and presence updates per play, not the full desktop telemetry stream.

Melora keeps a local `connect.log` in its data directory for troubleshooting. It records timestamps, connection and playback events, status codes, and retry delays. It resets at 64 KiB and excludes tokens, device IDs, and track details.

Tokens and settings are stored locally:

- Windows: `%LOCALAPPDATA%\rustify`
- Linux: `~/.local/share/melora` (`$XDG_DATA_HOME/melora`)
- macOS: `~/Library/Application Support/melora`

Tokens, keys, and `session.json` are never committed to the repository.

## Limitations

- Widevine / MP4 video tracks (music videos, video podcasts) are not supported;
- audiobooks on a free account may require Premium (PlayPlay license 403);
- Connect is experimental. Remote queue reordering, local network pairing, and Jam are unavailable;
- Spotify DJ plays spoken introductions between tracks.

## License and third-party resources

The project code is licensed under [MIT](LICENSE). The binary embeds clean-room PlayPlay resources from [SpotiRip-Lossless](https://github.com/mcbabel/SpotiRip-Lossless), licensed under CC BY-NC-SA 4.0; see `crates/rustify-playplay/src/data/NOTICE.md` for details.

Readings of lyrics come from IPADIC (Nara Institute of Science and Technology) and the Unihan database (Unicode, Inc.); their terms are in `crates/rustify-core/src/readings/data/NOTICE.md`.


## Origin and attribution

Melora is an independent fork and adaptation of [Rustify](https://github.com/Davidonchik/rustify). The Android port is based on work by [Bourdon94m and contributors](https://github.com/Davidonchik/rustify/pull/114). This attribution does not imply endorsement by the original authors. See [ATTRIBUTION.md](ATTRIBUTION.md) for license terms and a summary of changes.
