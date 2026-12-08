#!/usr/bin/env bash
# Builds aterm-helper for the servers we support, as static programs, and puts them
# where src-tauri/build.rs embeds them into the app. `pnpm tauri dev|build` runs it.
set -euo pipefail
cd "$(dirname "$0")/.."

out=src-tauri/helpers
for arch in x86_64 aarch64; do
  target="$arch-unknown-linux-musl"
  if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
    rustup target add "$target"
  fi
  # A fixed folder: CARGO_TARGET_DIR or a user's cargo config could name another one.
  cargo build --quiet --package helper --profile helper --target "$target" --target-dir target
  built="target/$target/helper/aterm-helper"
  # Only when it is different: else the whole app is built again every time.
  if ! cmp --silent "$built" "$out/aterm-helper-$arch"; then
    cp "$built" "$out/aterm-helper-$arch"
  fi
done
ls -l "$out"
