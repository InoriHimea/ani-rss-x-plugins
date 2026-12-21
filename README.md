# ANI-RSS-X Plugins

`ANI-RSS-X` 多运行时官方/自用插件集合与插件源仓库（支持 **WASM / IPC / JAR**）。

## 插件源地址（Plugin Repository URL）

```text
https://raw.githubusercontent.com/InoriHimea/ani-rss-x-plugins/main/plugins.json
```

## 语言与运行时支持矩阵（详见 [docs/ABI-v1.md](docs/ABI-v1.md)）

| 语言 | 运行时 | SDK 路径 | 示例 / 试点插件 | 典型体积 |
|---|---|---|---|---|
| **Rust** (`wasm32-unknown-unknown`) | WASM (Core) | `sdk/rust/ani-rss-x-sdk` | `plugins/rss-bangumi-moe` | ~212 KB (zip 75 KB) |
| **Zig** (`wasm32-freestanding`) | WASM (Core) | `sdk/zig/anirssx.zig` | `examples/zig-rss-pilot` | ~54 KB |
| **Go** (`GOOS=wasip1 -buildmode=c-shared` / TinyGo) | WASM (WASI Preview 1 沙箱) | `sdk/go/anirssx` | `examples/go-rss-pilot` | TinyGo ~300 KB / Go std ~4.3 MB |
| **AssemblyScript / C / C++** | WASM（预留特性） | 遵循 `docs/ABI-v1.md` | — | ~30–150 KB |
| **Python / Node.js / 其他语言** | **IPC** (`stdio` / `http`) | `sdk/ipc/README.md` | — | 独立进程 / Sidecar |

## 本地构建命令

### Rust
```bash
rustup target add wasm32-unknown-unknown
cargo test
cargo build --release --target wasm32-unknown-unknown -p rss-bangumi-moe
```

### Zig
```bash
cd examples/zig-rss-pilot
zig build -Doptimize=ReleaseSmall
```

### Go (1.24+ / TinyGo)
```bash
cd examples/go-rss-pilot
GOOS=wasip1 GOARCH=wasm go build -buildmode=c-shared -ldflags="-s -w" -o pilot-go-wasm.wasm .
# 或使用 TinyGo 进一步压缩体积：
# tinygo build -target=wasip1 -buildmode=c-shared -o pilot-go-wasm.wasm .
```
