# ANI-RSS-X IPC 插件开发说明（Python / Node.js / 任意语言）

对于依赖浏览器反爬（Playwright）、Python 生态、Node.js 生态或重型网络协议栈的插件，推荐直接使用 `runtime: "ipc"`。

## `ipc.stdio` 模式（行分隔 JSON / NDJSON）
1. `plugin.json` 示例：
```json
{
  "id": "rss-custom-py",
  "name": "Custom Python Source",
  "version": "0.1.0",
  "type": "rss-source",
  "runtime": "ipc",
  "abiVersion": 1,
  "ipc": {
    "transport": "stdio",
    "command": ["python3", "plugin.py"],
    "timeoutMs": 15000
  }
}
```
2. 宿主向 `stdin` 写入一行 `EnvelopeRequest` JSON；
3. 插件可先向 `stdout` 写入任意条反向宿主调用 `{"hostCall":"host_http_fetch","callId":"1","params":{...}}` 并从 `stdin` 读回宿主结果；
4. 最后向 `stdout` 写入一行 `EnvelopeResponse` JSON（`{"ok":true,"data":...}`）完成本次调用。

## `ipc.http` 模式（Sidecar）
设置 `ipc.transport = "http"`、`ipc.endpoint` 与可选 `ipc.token`（Bearer 鉴权），Sidecar 接收 `POST` JSON `EnvelopeRequest` 并返回 `EnvelopeResponse`。
