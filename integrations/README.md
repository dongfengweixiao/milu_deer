# Milu Deer 文件管理器状态指示集成

本目录包含 **Milu Deer** 在各操作系统文件管理器中显示**双向同步（`twoWay`）**状态角标的插件实现与跨平台设计文档。

## 总体架构

Milu Deer 通过整洁架构将“状态计算”与“各平台文件管理器 UI 扩展”完全解耦：

```text
crates/domain        FileStatusIndex + FileSyncIndicator + FileStatusPublisher (纯领域逻辑，零 IO)
       ▲
crates/application   RunSyncCycleUseCase / CreateTaskUseCase / UpdateTaskUseCase / MutateTaskStateUseCase
       ▲
crates/infrastructure/src/shell/
  ├─ Linux:   Unix Domain Socket ($XDG_RUNTIME_DIR/milu-deer/file-status.sock)
  ├─ Windows: Named Pipe (\\.\pipe\milu-deer-file-status-<user>) + CfApi Sync Root + Sparse Package
  └─ macOS:   App Group Unix Socket / XPC (待实现，见设计文档)
       ▲
integrations/
  ├─ icons/          共用 Freedesktop SVG 状态角标
  ├─ dolphin/        KDE Dolphin (KF6 KOverlayIconPlugin) —— 已实现
  ├─ nautilus/       GNOME Nautilus (libnautilus-extension-4) —— 已实现
  ├─ windows/        Windows Explorer (CfApi + COM Shell Extension DLL + Sparse Package) —— 已实现
  ├─ WINDOWS_EXPLORER_INTEGRATION.md —— Windows 集成文档
  └─ MACOS_FINDER_INTEGRATION.md     —— macOS 方案设计文档
```

## 当前支持矩阵

| 平台 | 文件管理器 | 接口技术 | 状态 | 位置 |
| :--- | :--- | :--- | :--- | :--- |
| Linux (KDE) | Dolphin 24+/26+ | KF6 `KOverlayIconPlugin` (C++/Qt6) | ✅ 已实现 | [dolphin/](dolphin/) |
| Linux (GNOME) | Nautilus 43+ | `libnautilus-extension-4` `NautilusInfoProvider` (C/GLib) | ✅ 已实现 | [nautilus/](nautilus/) |
| Windows | File Explorer | Cloud Files API (`CfApi`) + Sparse Package COM DLL | ✅ 已实现 | [windows/](windows/) / [WINDOWS_EXPLORER_INTEGRATION.md](WINDOWS_EXPLORER_INTEGRATION.md) |
| macOS | Finder | Finder Sync Extension (`FIFinderSync`) | 📋 设计完成 | [MACOS_FINDER_INTEGRATION.md](MACOS_FINDER_INTEGRATION.md) |

## 统一状态协议码

### 同步根目录模式标志（6 种，支持叠加状态如 `ROOT_TWO_WAY,SYNC`）

| 协议码 | `FileSyncIndicator` | 同步模式与属性 | 共用图标名 |
| :--- | :--- | :--- | :--- |
| `ROOT_TWO_WAY` | `RootTwoWay` | 双向同步（标准） | `milu-deer-root-two-way` |
| `ROOT_TWO_WAY_CLOUD` | `RootTwoWayCloud` | 双向同步 + 按需同步 | `milu-deer-root-two-way-cloud` |
| `ROOT_DOWNLOAD_ONLY` | `RootDownloadOnly` | 仅下载（标准） | `milu-deer-root-download-only` |
| `ROOT_DOWNLOAD_MIRROR` | `RootDownloadMirror` | 仅下载 + 镜像同步 | `milu-deer-root-download-mirror` |
| `ROOT_UPLOAD_ONLY` | `RootUploadOnly` | 仅上传（标准） | `milu-deer-root-upload-only` |
| `ROOT_UPLOAD_MIRROR` | `RootUploadMirror` | 仅上传 + 镜像同步 | `milu-deer-root-upload-mirror` |

### 文件与子目录状态标志

| 协议码 | `FileSyncIndicator` | 含义 | 共用图标名 |
| :--- | :--- | :--- | :--- |
| `OK` | `Synced` | 已与 NAS 同步一致（本地可用） | `milu-deer-sync-ok` |
| `CLOUD` | `CloudOnly` | 云端占位符（FUSE3 按需同步，本地 0 块占用） | `milu-deer-sync-cloud` |
| `PINNED` | `Pinned` | 始终存储本地（已锁定，禁止自动释放空间） | `milu-deer-sync-pinned` |
| `SYNC` | `Syncing` | 正在上传 / 下载 / 按需水合 | `milu-deer-sync-syncing` |
| `PENDING` | `Pending` | 本地有新建或修改，等待下次同步 | `milu-deer-sync-pending` |
| `ERROR` | `Error` | 同步失败或任务异常 | `milu-deer-sync-error` |
| `CONFLICT` | `Conflict` | 冲突副本或包含冲突副本的目录 | `milu-deer-sync-conflict` |
| `PAUSED` | `Paused` | 双向同步任务已暂停 | `milu-deer-sync-paused` |
| `IGNORE` | `Ignored` | 被过滤规则或选择性同步排除 | `milu-deer-sync-ignored` |
| `NOP` | `None` | 非双向同步目录或内部临时目录 | *(无角标)* |
