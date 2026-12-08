#!/usr/bin/env bash
# Builds the OpenIDEA plugin and packs it as build/<id>-<version>.oiplugin,
# the file Settings › Plugins › "Install Plugin from Package File…" takes.
# Also leaves dist/plugin.wasm in place, so this folder can be linked or
# installed as is during development.
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --target wasm32-wasip2
mkdir -p dist
cp target/wasm32-wasip2/release/code_review_report.wasm dist/plugin.wasm

id=$(sed -n 's/^id = "\(.*\)"$/\1/p' plugin.toml | head -n 1)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' plugin.toml | head -n 1)
cargo_version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
if [[ "$version" != "$cargo_version" ]]; then
  echo "plugin.toml version $version differs from Cargo.toml version $cargo_version" >&2
  exit 1
fi

package=build/package
archive="build/$id-$version.oiplugin"
rm -rf "$package" "$archive"
mkdir -p "$package/dist"
cp plugin.toml settings.schema.json ../LICENSE "$package/"
cp -r icons web "$package/"
cp dist/plugin.wasm "$package/dist/"
(cd "$package" && zip -qr -X "../$(basename "$archive")" .)
echo "$archive"
