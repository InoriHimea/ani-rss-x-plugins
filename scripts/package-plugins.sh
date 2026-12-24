#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

if [ "$#" -eq 0 ]; then
  PLUGINS=(rss-bangumi-moe rss-nyaa rss-dmhy rss-acgnx)
else
  PLUGINS=("$@")
fi

mkdir -p dist

for plugin in "${PLUGINS[@]}"; do
  crate_underscored="${plugin//-/_}"
  stage="dist/$plugin"
  rm -rf "$stage" "dist/$plugin.zip"
  mkdir -p "$stage"
  if [ -f "plugins/$plugin/go.mod" ]; then
    echo "==> Building $plugin (Go wasip1/wasm c-shared)"
    (cd "plugins/$plugin" && GOOS=wasip1 GOARCH=wasm go build -buildmode=c-shared -ldflags="-s -w" -o "../../$stage/plugin.wasm" .)
  else
    echo "==> Building $plugin (Rust wasm32-unknown-unknown)"
    cargo build --release --target wasm32-unknown-unknown -p "$plugin"
    cp "target/wasm32-unknown-unknown/release/${crate_underscored}.wasm" "$stage/plugin.wasm"
  fi
  wasm_sha="$(sha256sum "$stage/plugin.wasm" | awk '{print $1}')"

  python3 - "$plugin" "$wasm_sha" "$stage" "dist/${plugin}.zip" << 'PY'
import json, pathlib, sys, zipfile
plugin, wasm_sha, stage_dir, zip_path = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3]), pathlib.Path(sys.argv[4])
manifest = json.loads(pathlib.Path(f"plugins/{plugin}/plugin.json").read_text(encoding="utf-8"))
manifest["sha256"] = wasm_sha
(stage_dir / "plugin.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for item in sorted(stage_dir.rglob("*")):
        if item.is_file():
            zf.write(item, item.relative_to(stage_dir).as_posix())
PY

  zip_sha="$(sha256sum "dist/${plugin}.zip" | awk '{print $1}')"
  wasm_size="$(ls -lh "$stage/plugin.wasm" | awk '{print $5}')"
  zip_size="$(ls -lh "dist/${plugin}.zip" | awk '{print $5}')"
  echo "OK $plugin: wasm=${wasm_size} (${wasm_sha}), zip=${zip_size} (${zip_sha})"
done
