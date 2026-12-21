# ANI-RSS-X Plugins

`ANI-RSS-X` 多运行时官方/自用插件集合与插件源仓库（支持 **WASM / IPC / JAR**）。

## 插件源地址（Plugin Repository URL）

```text
https://raw.githubusercontent.com/InoriHimea/ani-rss-x-plugins/main/plugins.json
```

## 目录结构

- `plugins.json`：供 `ANI-RSS-X` 插件市场拉取的统一索引清单
- `sdk/rust/ani-rss-x-sdk/`：Rust WASM 插件 SDK（ABI v1，封装 `ani_alloc` / `ani_invoke` / `ani_host` 宿主回调）
- `plugins/rss-bangumi-moe/`：首个 WASM 订阅源试点插件 — **萌番组（Bangumi.moe）**

## 本地构建 WASM 插件

```bash
rustup target add wasm32-unknown-unknown
cargo test
cargo build --release --target wasm32-unknown-unknown -p rss-bangumi-moe
```
