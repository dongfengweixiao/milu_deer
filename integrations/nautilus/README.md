# Milu Deer — GNOME Nautilus 文件状态指示插件（`libnautilus-extension-4`）

本插件基于 GNOME 43+ 的原生 C 扩展接口 **`libnautilus-extension-4`**（`NautilusInfoProvider`），在 **Nautilus（GNOME Files）** 中为 **Milu Deer 双向同步（`twoWay`）** 目录及内部文件实时显示同步状态角标，无需安装 `python-nautilus`。

## 工作原理

- 与 Dolphin 插件共享同一个 Rust 侧 Unix Domain Socket 服务：`$XDG_RUNTIME_DIR/milu-deer/file-status.sock`（回退 `/tmp/milu-deer-<uid>/file-status.sock`，支持 `MILU_DEER_STATUS_SOCKET` 覆盖）。
- `milu_status_client.c` 基于 GLib/GIO 异步 I/O（`GSocketClient` + `GDataInputStream` + 写队列），完全非阻塞运行在 Nautilus 主循环中。
- `milu_nautilus_extension.c` 实现 `NautilusInfoProviderInterface`：
  - 缓存命中时同步调用 `nautilus_file_info_add_emblem()` 返回 `NAUTILUS_OPERATION_COMPLETE`。
  - 缓存未命中时返回 `NAUTILUS_OPERATION_IN_PROGRESS` 并异步请求状态，返回后通过 `nautilus_info_provider_update_complete_invoke()` 通知 Nautilus。
  - 使用 `g_object_weak_ref` 追踪视图中的 `NautilusFileInfo`，收到服务端实时推送（`STATUS` / `UPDATE_VIEW` / `REGISTER_PATH` / `UNREGISTER_PATH`）时自动调用 `nautilus_file_info_invalidate_extension_info()` 刷新角标。

## 状态角标映射

共用 [../icons/](../icons/) 中的 15 个 Freedesktop `hicolor` SVG 徽章（6 种根目录同步模式 + 9 种文件/子目录状态，根目录活跃状态下支持多徽章叠加）：

| 状态码 | 含义 | Emblem 图标名 |
| :--- | :--- | :--- |
| `ROOT_TWO_WAY` | 根目录：双向同步（标准） | `milu-deer-root-two-way` |
| `ROOT_TWO_WAY_CLOUD` | 根目录：双向同步 + 按需同步 | `milu-deer-root-two-way-cloud` |
| `ROOT_DOWNLOAD_ONLY` | 根目录：仅下载（标准） | `milu-deer-root-download-only` |
| `ROOT_DOWNLOAD_MIRROR` | 根目录：仅下载 + 镜像同步 | `milu-deer-root-download-mirror` |
| `ROOT_UPLOAD_ONLY` | 根目录：仅上传（标准） | `milu-deer-root-upload-only` |
| `ROOT_UPLOAD_MIRROR` | 根目录：仅上传 + 镜像同步 | `milu-deer-root-upload-mirror` |
| `OK` | 已同步 | `milu-deer-sync-ok` |
| `CLOUD` | 云端占位符（按需同步） | `milu-deer-sync-cloud` |
| `PINNED` | 始终存储本地 | `milu-deer-sync-pinned` |
| `SYNC` | 同步中 | `milu-deer-sync-syncing` |
| `PENDING` | 本地待同步 | `milu-deer-sync-pending` |
| `ERROR` | 同步异常 | `milu-deer-sync-error` |
| `CONFLICT` | 冲突副本 / 本地偏离 | `milu-deer-sync-conflict` |
| `PAUSED` | 任务已暂停 | `milu-deer-sync-paused` |
| `IGNORE` | 已忽略 / 纯本地保留 | `milu-deer-sync-ignored` |

## 依赖安装

```bash
# Arch Linux
sudo pacman -S libnautilus-extension meson ninja pkgconf

# Ubuntu / Debian
sudo apt install libnautilus-extension-dev libglib2.0-dev meson ninja-build pkg-config

# Fedora
sudo dnf install nautilus-devel glib2-devel meson ninja-build pkgconf-pkg-config
```

## 构建与安装

```bash
# 系统级安装（推荐，安装到 pkg-config extensiondir）
./install.sh --system
nautilus -q

# 或仅运行单元测试（即使未安装 libnautilus-extension-4 也可通过内置 ABI mock 测试）
meson setup build && meson test -C build --print-errorlogs
```

## 卸载

```bash
./uninstall.sh --system   # 或 ./uninstall.sh --user
```
