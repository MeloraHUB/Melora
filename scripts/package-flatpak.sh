#!/bin/bash
# Build a self-contained Flatpak bundle from the current checkout.
# Requires flatpak + flatpak-builder + org.freedesktop.{Platform,Sdk}//26.08
# and org.freedesktop.Sdk.Extension.rust-stable//26.08.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
OUT="${OUT:-$ROOT/dist/linux}"
APP_ID="io.github.melorahub.Melora"
MANIFEST="$ROOT/packaging/flatpak/$APP_ID.yml"

test -f "$MANIFEST" || { echo "missing Flatpak manifest: $MANIFEST" >&2; exit 1; }

mkdir -p "$OUT"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

python3 "$ROOT/scripts/generate-flatpak-sources.py" \
  --lock "$ROOT/Cargo.lock" \
  --output "$ROOT/packaging/flatpak/cargo-sources.json"

MANIFEST_DIR="$WORK/manifest"
mkdir -p "$MANIFEST_DIR"
cp -a "$ROOT/packaging/flatpak/." "$MANIFEST_DIR/"

# The manifest is copied to a temporary directory, so rewrite its local
# checkout source to point back to this exact repository checkout.
python3 - "$MANIFEST" "$MANIFEST_DIR/$APP_ID.yml" "$ROOT" <<'PY'
import os
import re
import sys
from pathlib import Path

source, target, repo = sys.argv[1:4]
text = Path(source).read_text(encoding="utf-8")
relative_repo = os.path.relpath(repo, Path(target).parent).replace("\\", "/")
replacement = (
    "      - type: dir\n"
    f"        path: {relative_repo}\n"
)
new_text, count = re.subn(
    r"      - type: dir\n        path: [^\n]+\n",
    lambda _match: replacement,
    text,
    count=1,
)
if count != 1:
    raise SystemExit(f"expected exactly one local directory source in {source}, found {count}")
Path(target).write_text(new_text, encoding="utf-8", newline="\n")
PY

REPO_DIR="$WORK/repo"
BUILD_DIR="$WORK/build"
mkdir -p "$REPO_DIR"

cd "$WORK"
flatpak-builder --user --force-clean --default-branch=stable \
  --repo="$REPO_DIR" \
  "$BUILD_DIR" "$MANIFEST_DIR/$APP_ID.yml"

flatpak build-bundle --arch=x86_64 \
  "$REPO_DIR" "$OUT/Melora-${VERSION}-x86_64.flatpak" "$APP_ID" stable

ls -lh "$OUT/Melora-${VERSION}-x86_64.flatpak"
