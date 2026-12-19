# Veloce JS 解析扩展开发指南

Veloce 内置基于纯 Rust **`boa_engine`** 的沙箱化 JavaScript 运行时，支持将任意网站分享链接、网盘口令文本或 API 接口解析为可勾选的下载文件清单。

## 目录结构

每个扩展是一个独立文件夹，包含 `manifest.json` 和入口脚本（默认 `index.js`）：

```
my-resolver/
├── manifest.json
└── index.js
```

## `manifest.json` 权限声明

```json
{
  "id": "author.my-resolver",
  "name": "我的解析器",
  "version": "1.0.0",
  "description": "简要描述",
  "entry": "index.js",
  "urlPatterns": ["https://example.com/share/*"],
  "textPatterns": ["*口令关键词*"],
  "permissions": {
    "hosts": ["api.example.com", "*.example.com"],
    "vault": ["example"],
    "storage": true
  }
}
```

- `hosts`: 网络请求域名白名单（留空则禁止任何 HTTP 请求）。
- `vault`: 允许读取的加密凭据保险箱 `siteKey` 列表。
- `storage`: 是否允许访问按 `id` 隔离的持久化 KV 存储。

## 沙箱宿主 API (`globalThis.veloce`)

- `veloce.http.fetch(url, { method, headers, body })` → `{ ok, status, url, body, headers }`（同步调用，宿主强制校验 `hosts` 白名单）
- `veloce.vault.getAccount(siteKey)` → `{ cookies, token, extraHeaders } | null`（强制校验 `vault` 权限）
- `veloce.storage.get(key)` / `veloce.storage.set(key, value)`（按扩展 ID 隔离）
- `veloce.log(...args)`（输出到 Veloce 日志）

## 入口函数

```js
globalThis.onResolve = function (ctx) {
  // ctx = { rawInput, url, extractionCode }
  return {
    title: '资源标题',
    items: [
      {
        name: 'file.zip',
        url: 'https://cdn.example.com/file.zip',
        size: 123456,
        headers: {},
        referer: null,
        selectedByDefault: true
      }
    ],
    note: '可选备注'
  };
};
```
