# Milu Deer

基于 **Rust** 与 **NSH** UI 框架（混合开发模式）重新实现的跨平台飞牛同步客户端，采用 **整洁架构（Clean Architecture）** 组织代码。

- **应用名称**：Milu Deer
- **包名（App ID）**：`io.github.dongfengweixiao.milu_deer`
- **开源协议**：GNU General Public License v3.0（详见 [LICENSE](./LICENSE)）

## 核心功能

- **NAS 连接与发现**：支持 IP、域名、FN ID 连接，支持 `/trimfn`、`/fn-sync/` 服务检测与 `/sync/comm` 签名区域探测，支持局域网自动发现与 RSA+AES-256-CBC + HMAC-SHA256 WebSocket 认证登录。
- **同步任务管理**：支持双向同步、仅上传、仅下载三种模式，支持按需同步开关、远程 NAS 目录浏览（我的文件 / 团队文件 / 新建目录）、本地文件夹浏览、暂停/继续、立即同步与任务校验（100 任务上限、32 字符名称、盘符根目录保护、路径重叠校验）。
- **过滤规则与选择性同步**：支持排除隐藏文件（`.` 前缀）、自定义扩展名过滤（默认 `lnk,pst,swp`，系统始终过滤 `tmp,temp` 与 `.fnsync_temp_dir`）、文件大小上下限过滤（上限 `< 100GB`）、BLAKE3 内容哈希与冲突副本命名（`<stem> Conflicted Copy <YYYY-MM-DD HH-MM-SS>.<ext>`）。
- **同步日志与全局设置**：支持按任务/状态/时间范围/关键词检索同步日志、导出 CSV 与清空日志；支持全局上传/下载限速、日志保留天数（默认 360 天）与数量（默认 100 万条）、浅色/深色主题切换与传输状态栏。

## 架构概览

依赖方向严格由外向内：

```text
App.tsx / src/presentation   (TSX 表现层：页面、组件、细粒度信号状态)
          │
          ▼
    src/adapters             (TSX 适配器层：隔离 milu-deer-native 桥接)
          │
          ▼
  ext/milu-deer-native       (NSH 接口适配器 & 组合根：薄桥接层)
     │         │         │
     ▼         ▼         ▼
infrastructure  application
     │              │
     └──────┬───────┘
            ▼
       crates/domain         (最内层：实体、领域规则、端口 Trait，零框架依赖)
```

## 常用开发命令

```sh
# Rust 单元测试与实时服务器集成测试
cargo test

# TypeScript 与 Rust 原生绑定类型检查
nsh check

# 运行 NSH headless 测试
nsh test

# 开发运行
nsh run

# 后台无焦点截图验证
cargo run --bin milu-deer -- --screenshot shots/now.png
```

## 编译期关闭应用内检查更新（发行版 / 商店构建）

通过系统软件源（如 `pacman`、`apt`）或应用商店分发的构建应交由对应渠道管理更新，可在编译期间通过以下任一方式关闭应用内检查更新功能（关闭后设置页将隐藏“有新版本时自动更新”开关，并将底部“版本更新”卡片切换为无“检查更新”按钮的“关于”卡片）：

- **Cargo Feature**：禁用默认的 `update-check` feature（例如 `cargo check --workspace --no-default-features`）
- **编译期环境变量**：设置 `MILU_DEER_DISABLE_UPDATE_CHECK=1`（或 `MILU_DEER_ENABLE_UPDATE_CHECK=0`），适用于 `cargo` 与 `nsh` 构建流程

## 许可证

Copyright (C) 2026 Milu Deer Contributors

本项目采用 **GNU General Public License v3.0**（GPL-3.0-only）开源，详情请参阅 [LICENSE](./LICENSE)。
