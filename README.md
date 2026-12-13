# Milu Deer

基于 **Rust** 与 **NSH** UI 框架（混合开发模式）重新实现的跨平台飞牛同步客户端，采用 **整洁架构（Clean Architecture）** 组织代码。

- **应用名称**：麋鹿（Milu Deer）
- **包名（App ID）**：`io.github.dongfengweixiao.milu_deer`
- **开源协议**：GNU General Public License v3.0（详见 [LICENSE](./LICENSE)）

## 核心功能

- **NAS 连接与发现**：支持 IP、域名、FN ID 连接，支持 `/trimfn`、`/fn-sync/` 服务检测与 `/sync/comm` 签名区域探测，支持局域网自动发现与 RSA+AES-256-CBC + HMAC-SHA256 WebSocket 认证登录。
- **同步任务管理**：支持双向同步、仅上传、仅下载三种模式，支持 Linux FUSE3 按需同步（双向同步）与镜像同步（仅上传/仅下载）、远程 NAS 目录浏览（我的文件 / 团队文件 / 新建目录）、本地文件夹浏览、暂停/继续、立即同步与任务校验（100 任务上限、32 字符名称、盘符根目录保护、路径重叠校验）。
- **过滤规则与选择性同步**：支持排除隐藏文件（`.` 前缀）、自定义扩展名过滤（默认 `lnk,pst,swp`，系统始终过滤 `tmp,temp` 与 `.fnsync_temp_dir`）、文件大小上下限过滤（上限 `< 100GB`）、BLAKE3 内容哈希与冲突副本命名（`<stem> Conflicted Copy <YYYY-MM-DD HH-MM-SS>.<ext>`）。
- **同步日志、全局设置与国际化**：支持按任务/状态/时间范围/关键词检索同步日志、导出 CSV 与清空日志；支持全局上传/下载限速、日志保留天数（默认 360 天）与数量（默认 100 万条）、浅色/深色主题切换、简体中文（麋鹿）/ English 多语言与跟随系统语言。
- **Linux 文件管理器集成**：支持 KDE Dolphin 与 GNOME Nautilus 的同步状态角标（含 6 种根目录模式标志及各模式子文件/文件夹状态）与按需同步右键操作。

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

## Linux 文件管理器集成（Dolphin / Nautilus）

Linux 下主程序启动后会自动监听本地 Unix Domain Socket（`$XDG_RUNTIME_DIR/milu-deer/file-status.sock`），为文件管理器提供：

- **6 种同步根目录模式角标**：区分双向同步、双向同步+按需同步、仅下载、仅下载+镜像同步、仅上传、仅上传+镜像同步（任务同步中/暂停/出错时会在根目录叠加实时状态角标）。
- **文件与子目录状态角标**：支持已同步、云端占位、始终本地保留、同步中、等待同步、错误、冲突、已暂停、已忽略 9 种状态。
- **按需同步（FUSE3）**：在双向同步任务开启“按需同步”且系统安装 `fuse3` 时，未下载文件仅以占位形式展示；在 Dolphin 中还可通过右键菜单对文件/目录执行「立即下载到本地」「始终保留在此设备」「释放本地空间」。

> **说明**：文件管理器扩展需要由宿主桌面的 `dolphin` / `nautilus` 进程直接加载，因此需安装在宿主系统中（无法仅靠 AppImage 或 Flatpak 单文件自动注入）。如果主程序使用 **AppImage** 或 **Flatpak** 运行，在宿主系统按下方步骤安装对应扩展后，主程序即可通过 `$XDG_RUNTIME_DIR/milu-deer/file-status.sock` 与扩展正常联动（注：Flatpak 沙箱受限于容器挂载权限，不支持 FUSE3 按需同步，需要按需同步请使用原生包或 AppImage）。

### KDE Dolphin（KF6 / Qt6）

1. **安装构建依赖**：
   - Arch Linux：`sudo pacman -S cmake ninja extra-cmake-modules qt6-base kcoreaddons kio`
   - Ubuntu 24.10+ / Debian 13+：`sudo apt install cmake ninja-build g++ extra-cmake-modules qt6-base-dev libkf6coreaddons-dev libkf6kio-dev`
   - Fedora：`sudo dnf install cmake ninja-build gcc-c++ extra-cmake-modules qt6-qtbase-devel kf6-kcoreaddons-devel kf6-kio-devel`
2. **编译并安装插件与图标**：
   ```sh
   ./integrations/dolphin/install.sh
   ```
3. **重启 Dolphin 使其生效**：
   ```sh
   dolphin --replace &
   ```
   并在 Dolphin「配置 Dolphin → 上下文菜单 / 服务」中确认已启用 **Milu Deer** 相关扩展（图标角标通常自动生效）。
4. **卸载**：
   ```sh
   ./integrations/dolphin/uninstall.sh
   ```

更多细节参见 [integrations/dolphin/README.md](./integrations/dolphin/README.md)。

### GNOME Nautilus（43+ / `libnautilus-extension-4`）

1. **安装构建依赖**：
   - Arch Linux：`sudo pacman -S meson ninja pkgconf glib2 libnautilus-extension`
   - Ubuntu 24.04 / Debian：`sudo apt install meson ninja-build gcc pkg-config libglib2.0-dev libnautilus-extension-dev`
   - Fedora：`sudo dnf install meson ninja-build gcc pkgconf-pkg-config glib2-devel nautilus-devel`
2. **编译并安装扩展与图标**：
   ```sh
   ./integrations/nautilus/install.sh
   ```
3. **重启 Nautilus 使其生效**：
   ```sh
   nautilus -q
   ```
4. **卸载**：
   ```sh
   ./integrations/nautilus/uninstall.sh
   ```

更多细节及跨平台（Windows / macOS）设计文档参见 [integrations/README.md](./integrations/README.md) 与 [integrations/nautilus/README.md](./integrations/nautilus/README.md)。

## 编译期关闭应用内检查更新（发行版 / 商店构建）

通过系统软件源（如 `pacman`、`apt`）或应用商店分发的构建应交由对应渠道管理更新，可在编译期间通过以下任一方式关闭应用内检查更新功能（关闭后设置页将隐藏“有新版本时自动更新”开关，并将底部“版本更新”卡片切换为无“检查更新”按钮的“关于”卡片）：

- **Cargo Feature**：禁用默认的 `update-check` feature（例如 `cargo check --workspace --no-default-features`）
- **编译期环境变量**：设置 `MILU_DEER_DISABLE_UPDATE_CHECK=1`（或 `MILU_DEER_ENABLE_UPDATE_CHECK=0`），适用于 `cargo` 与 `nsh` 构建流程

## 许可证

Copyright (C) 2026 Milu Deer Contributors

本项目采用 **GNU General Public License v3.0**（GPL-3.0-only）开源，详情请参阅 [LICENSE](./LICENSE)。
