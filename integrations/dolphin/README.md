# Milu Deer — KDE Dolphin 文件状态指示与按需同步菜单插件（KF6）

本目录包含两个 KDE Frameworks 6 插件，用于在 **Dolphin**（以及基于 KIO 的文件对话框）中支持 **Milu Deer 双向同步（`twoWay`）** 与 **Linux FUSE3 按需同步（`open_cloud`）**：
- `miludeeroverlayplugin.so`（`kf6/overlayicon` / `KOverlayIconPlugin`）：实时显示文件与目录状态角标。
- `miludeercloudactions.so`（`kf6/kfileitemaction` / `KAbstractFileItemActionPlugin`）：在按需同步目录中提供右键菜单（下载到本地 / 释放本地空间 / 始终存储本地 / 取消始终存储本地）。

## 状态角标说明

### 同步根目录模式角标（6 种）

| 状态码 | 同步模式与属性 | 自定义图标名 | Breeze 回退图标 |
| :--- | :--- | :--- | :--- |
| `ROOT_TWO_WAY` | 双向同步（标准） | `milu-deer-root-two-way` | `folder-sync` |
| `ROOT_TWO_WAY_CLOUD` | 双向同步 + 按需同步 | `milu-deer-root-two-way-cloud` | `folder-cloud` |
| `ROOT_DOWNLOAD_ONLY` | 仅下载（标准） | `milu-deer-root-download-only` | `download` |
| `ROOT_DOWNLOAD_MIRROR` | 仅下载 + 镜像同步 | `milu-deer-root-download-mirror` | `folder-download` |
| `ROOT_UPLOAD_ONLY` | 仅上传（标准） | `milu-deer-root-upload-only` | `vcs-push` |
| `ROOT_UPLOAD_MIRROR` | 仅上传 + 镜像同步 | `milu-deer-root-upload-mirror` | `go-up` |

> 同步根目录处于同步中/暂停/异常/冲突时，会以逗号叠加显示（如 `ROOT_UPLOAD_MIRROR,SYNC`）。

### 子目录与文件状态角标（全部 3 种同步模式均支持）

| 状态码 | 含义 | 自定义图标名 | Breeze 回退图标 |
| :--- | :--- | :--- | :--- |
| `OK` | 已同步（本地可用） | `milu-deer-sync-ok` | `emblem-checked` |
| `CLOUD` | 云端占位符（按需同步，未占用本地磁盘） | `milu-deer-sync-cloud` | `folder-cloud` |
| `PINNED` | 始终存储本地（已锁定，不自动释放空间） | `milu-deer-sync-pinned` | `emblem-checked` |
| `SYNC` | 正在同步（上传/下载/按需水合） | `milu-deer-sync-syncing` | `emblem-synchronizing-symbolic` |
| `PENDING` | 本地有新增或修改，等待下次同步 | `milu-deer-sync-pending` | `vcs-locally-modified` |
| `ERROR` | 同步失败或任务处于异常状态 | `milu-deer-sync-error` | `emblem-error` |
| `CONFLICT` | 冲突副本 / 仅下载模式下本地偏离 | `milu-deer-sync-conflict` | `emblem-warning` |
| `PAUSED` | 同步任务已暂停 | `milu-deer-sync-paused` | `emblem-pause` |
| `IGNORE` | 被过滤规则排除或非镜像仅下载模式下的纯本地文件 | `milu-deer-sync-ignored` | `emblem-unavailable` |

> 内部临时目录 `.fnsync_temp_dir` 不会显示角标；右键“按需同步”菜单仅在开启 `open_cloud` 的双向同步目录中显示。

## 通信协议（Unix Domain Socket）

- 默认路径：`$XDG_RUNTIME_DIR/milu-deer/file-status.sock`（若未设置 `XDG_RUNTIME_DIR`，回退到 `/tmp/milu-deer-<uid>/file-status.sock`；支持 `MILU_DEER_STATUS_SOCKET` 覆盖；与 Nautilus 插件共享同一服务端）。
- 客户端查询：`VERSION`、`GET_REGISTERED_PATHS`、`RETRIEVE_FILE_STATUS:<abs_path>`、`RETRIEVE_FOLDER_STATUS:<abs_path>`。
- 服务端推送：`VERSION:1.0:milu-deer`、`REGISTER_PATH:<root>`、`UNREGISTER_PATH:<root>`、`STATUS:<CODE>:<abs_path>`、`UPDATE_VIEW:<abs_dir>`。

## 构建与安装

### 依赖（Arch Linux）

```bash
sudo pacman -S cmake extra-cmake-modules qt6-base kcoreaddons kio
```

### 方式一：系统级安装（推荐，Dolphin 重启后立即自动识别）

```bash
./install.sh --system
```

### 方式二：当前用户安装（无需 sudo）

```bash
./install.sh --user
```

安装脚本会同时写入 `~/.config/plasma-workspace/env/milu-deer-qt-plugins.sh` 配置 `QT_PLUGIN_PATH`。重新登录 Plasma 会话后生效；若要在当前会话立即测试：

```bash
QT_PLUGIN_PATH="$HOME/.local/lib/qt6/plugins:${QT_PLUGIN_PATH:-}" dolphin &
```

### 卸载

```bash
./uninstall.sh --user    # 或 ./uninstall.sh --system
```
