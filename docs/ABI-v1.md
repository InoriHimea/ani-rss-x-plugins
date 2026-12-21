# ANI-RSS-X Multi-Language Plugin ABI v1

`ANI-RSS-X` 对所有非 JVM 插件（**WASM / IPC / Native**）定义统一 JSON Envelope 与 4 项 Host Capabilities。

## 语言支持分层

| 层级 | 语言 | 运行时 | 产物体积 | 状态 |
|---|---|---|---|---|
| **Tier 1（主力）** | **Rust** (`wasm32-unknown-unknown`) | WASM (Core) | ~150–300 KB | 已落地（`sdk/rust/ani-rss-x-sdk` + `plugins/rss-bangumi-moe`） |
| **Tier 1（主力）** | **Zig** (`wasm32-freestanding`) | WASM (Core) | ~10–120 KB | 已落地（`sdk/zig/ani-rss-x-sdk` + `examples/zig-rss-pilot`） |
| **Tier 1（主力）** | **Go** (`GOOS=wasip1 -buildmode=c-shared` / TinyGo) | WASM (WASI Preview 1 沙箱) | TinyGo ~300 KB / Go std ~4 MB | 已落地（`sdk/go/anirssx` + `examples/go-rss-pilot`） |
| **预留特性** | **AssemblyScript / C / C++** | WASM (Core / WASI) | ~30–150 KB | 遵循下方同一 ABI v1 导出/导入表即可直接运行 |
| **通用隔离** | **Python / Node.js / TypeScript / 其他任意语言** | **IPC** (`ipc.stdio` / `ipc.http`) | 独立进程/Sidecar | 通过 NDJSON 或 HTTP Envelope 接入（见 `sdk/ipc/`） |

## 1. WASM ABI v1 符号表

### 1.1 插件导出函数（Exports）
- `memory`：线性内存
- `ani_abi_version() -> i32`（可选）：返回 `1`
- `_initialize() -> ()`（可选）：WASI Reactor 模块（Go `-buildmode=c-shared` / TinyGo）由宿主加载时自动调用一次
- `ani_alloc(len: i32) -> i32`：在插件线性内存中分配 `len` 字节并返回偏移
- `ani_free(ptr: i32, len: i32)`（可选）：释放线性内存块
- `ani_invoke(req_ptr: i32, req_len: i32) -> i64`：接收 UTF-8 `EnvelopeRequest` JSON，返回 packed `i64 = ((resp_ptr as u64) << 32) | (resp_len as u32)`

### 1.2 宿主导入函数（Imports，module `"ani_host"`）
- `host_log(level_ptr: i32, level_len: i32, msg_ptr: i32, msg_len: i32) -> ()`
- `host_http_fetch(req_ptr: i32, req_len: i32) -> i64`：受 `permissions.httpAllowHosts` 与 `allowLocalNetwork` 管控，自动继承宿主代理
- `host_kv_get(key_ptr: i32, key_len: i32) -> i64`：不存在返回 `0`
- `host_kv_set(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32) -> ()`：`val_len < 0` 删除该键

### 1.3 WASI Preview 1 沙箱策略
- 宿主提供无宿主机目录挂载的最小 `wasi_snapshot_preview1`（仅 `stdout`/`stderr` 重定向至 `host_log`、时钟与随机数可用），禁止任何宿主机文件系统访问。

## 2. 预留语言接入说明（AssemblyScript / C / C++）
- **AssemblyScript**：编译参数 `--exportRuntime` 或手写导出 `ani_alloc`/`ani_free`/`ani_invoke`，通过 `@external("ani_host", "host_http_fetch")` 声明 4 个宿主函数即可。
- **C / C++**：使用 `clang --target=wasm32 -nostdlib -Wl,--no-entry -Wl,--export=ani_alloc -Wl,--export=ani_invoke`（或 `wasi-sdk`）导出上述符号，并使用 `__attribute__((import_module("ani_host"), import_name("...")))` 声明宿主函数。
