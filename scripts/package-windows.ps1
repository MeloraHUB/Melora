$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = (Select-String '^version = "([^"]+)"' "$root/Cargo.toml").Matches[0].Groups[1].Value
$out = New-Item -ItemType Directory -Force -Path "$root/dist/windows"
$portable = Join-Path $out "Melora-$version-windows-x86_64.exe"
$setup = Join-Path $out "Melora-$version-windows-x86_64-Setup.exe"
Copy-Item "$root/target/release/melora.exe" $portable -Force
Copy-Item $portable $setup -Force
# Must match the 15-byte TRAILER in crates/rustify/src/setup/install.rs; the installer strips it from the payload.
[IO.File]::AppendAllText($setup, "Melora.Setup.v1", [Text.Encoding]::ASCII)
Get-Item $portable, $setup
