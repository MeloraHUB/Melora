# Melora Linux packaging

Melora's Linux desktop metadata lives in `packaging/linux/`. Flatpak and Snap
manifests use the Melora application ID `io.github.melorahub.Melora`.

- App ID: `io.github.melorahub.Melora`
- Runtime: `org.freedesktop.Platform` / `org.freedesktop.Sdk` 26.08
- Rust toolchain: `org.freedesktop.Sdk.Extension.rust-stable`
- Crates: `cargo-sources.json`, generated from the repository's `Cargo.lock`

## Build a local Flatpak bundle

Run from the repository root:

```sh
bash scripts/package-flatpak.sh
# -> dist/linux/Melora-<version>-x86_64.flatpak
```

The script generates the vendored crate source list and builds the current
checkout. It requires `flatpak`, `flatpak-builder`, and the 26.08 SDK.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y flathub \
  org.freedesktop.Platform//26.08 \
  org.freedesktop.Sdk//26.08 \
  org.freedesktop.Sdk.Extension.rust-stable//26.08
bash scripts/package-flatpak.sh
flatpak install --user ./dist/linux/Melora-*-x86_64.flatpak
flatpak run io.github.melorahub.Melora
```

## Attribution and licenses

Melora is an independent fork/adaptation of Rustify. Keep the upstream
MIT copyright notice and the separate PlayPlay CC BY-NC-SA 4.0 attribution.
See the repository's `LICENSE`, `ATTRIBUTION.md`, and PlayPlay `NOTICE.md`.
