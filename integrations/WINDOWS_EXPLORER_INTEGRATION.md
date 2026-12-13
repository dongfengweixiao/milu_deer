# Windows File Explorer 双向同步状态指示集成方案

> 本文档规划 **Milu Deer** 在 Windows 10 / Windows 11 **文件资源管理器（Explorer）** 中展示双向同步（`SyncMode::TwoWay`）状态指示的落地方案，供后续开发直接实施。

---

## 1. 架构复用（无需改动领域层与用例层）

Milu Deer 已经在内层完成了平台无关的状态管理：

- **领域层**：`crates/domain/src/entities/file_status.rs`（`FileStatusIndex`、`FileSyncIndicator`、`LocalPathProbe`）与 `crates/domain/src/ports/file_status_publisher.rs`（`FileStatusPublisher`）。
- **应用层**：`RunSyncCycleUseCase`、`CreateTaskUseCase`、`UpdateTaskUseCase`、`MutateTaskStateUseCase` 已完整发布任务与单文件生命周期事件。

Windows 集成仅需新增：
1. `crates/infrastructure/src/shell/windows_status_server.rs`（实现 `FileStatusPublisher`）。
2. `integrations/windows/` 中的 Explorer 扩展模块与安装/注册逻辑。

---

## 2. 两条技术路线对比与选型

Windows Explorer 提供传统与现代两套机制，差异较大：

| 维度 | 路线 A：COM Icon Overlay (`IShellIconOverlayIdentifier`) | 路线 B：Cloud Files API (`CfApi` + WinRT `StorageProvider`) |
| :--- | :--- | :--- |
| **系统要求** | Windows 7 / 10 / 11 | Windows 10 1709+ / Windows 11 |
| **显示形式** | 文件图标左下角叠加角标 | Explorer 原生**“状态”列** + 自定义状态图标（与 OneDrive 体验一致） |
| **槽位限制** | **全系统共享 15 个槽位**（扣除系统自带仅剩约 11 个），易被 OneDrive / TortoiseGit / 其他网盘挤占 | **无数量限制** |
| **打包与签名** | 普通 EXE + DLL 注册即可（无需 MSIX） | 完整自定义状态列 & 右键菜单建议配合 **MSIX / Sparse Package + 代码签名** |
| **按需同步契合度** | 不支持占位符虚拟文件 | 天然支持 `milu_deer` 已有的 `open_cloud` 按需同步 |
| **实现复杂度** | ★★★☆☆（中等） | ★★★★☆（较高） |

### 选型建议
- **阶段一（快速落地 / 非 MSIX 安装包）**：采用 **路线 A（COM Overlay + Named Pipe）**，仅注册最核心的 **3~4 个状态**（`Synced`、`Syncing`、`Error`、`Paused/Conflict` 合并为 Warning）以尽量减少对系统 15 个槽位的占用。
- **阶段二（长期正式方案 / 启用 `open_cloud`）**：迁移至 **路线 B（`CfApi` Sync Root）**，彻底消除 15 槽位冲突并提供 OneDrive 级原生状态列体验。

---

## 3. 路线 A 详细设计：COM Overlay + Named Pipe

### 3.1 Rust 侧 IPC 服务（`crates/infrastructure/src/shell/windows_status_server.rs`）
- **通道**：Windows Named Pipe，路径 `\\.\pipe\milu-deer-file-status-<SID>`（按当前登录用户 SID 隔离，防止多用户冲突）。
- **协议**：直接沿用 Linux 侧的文本行协议（UTF-8，`\n` 结尾）：
  - 查询：`RETRIEVE_FILE_STATUS:<abs_path>` → 响应：`STATUS:<CODE>:<abs_path>`
  - 服务端路径归一化：注意 Windows 路径大小写不敏感与 `\` / `/` 统一，复用 `normalize_sync_path`。
- **主动通知 Explorer 刷新**：
  - 当 `FileStatusPublisher` 收到 `mark_path_syncing` / `mark_path_synced` / `mark_path_error` / `upsert_task` 时，除了更新 `FileStatusIndex`，直接调用 Win32 API：
    ```rust
    SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, wide_path_ptr, null());
    ```
  - 对同步根目录及父目录做防抖合并（例如 100ms 批量节流），避免同步大量文件时造成 Explorer 卡顿。

### 3.2 Explorer COM DLL（`integrations/windows/overlay_dll/`）
可使用 Rust（`windows` crate，MIT/Apache-2.0，与 `GPL-3.0-only` 兼容）或 C++ 编写进程内 COM DLL（需同时编译 `x86_64` 与按需 `aarch64`）：
- 每个状态图标导出一个独立 CLSID，实现 `IShellIconOverlayIdentifier`：
  1. `GetOverlayInfo(pwszIconFile, cchMax, pIndex, pdwFlags)`：返回嵌入式 `.ico` 资源路径与索引，`*pdwFlags = ISIOI_ICONFILE | ISIOI_ICONINDEX`。
  2. `GetPriority(pPriority)`：返回 `0`（最高优先级）。
  3. `IsMemberOf(pwszPath, dwAttrib)`：
     - **严禁长时间阻塞 Explorer UI 线程**！
     - 优先查 DLL 进程内短 TTL 缓存（含已注册 `TwoWay` 根目录前缀列表，非同步目录 O(1) 返回 `S_FALSE`）。
     - 缓存未命中时通过短超时（如 30ms）Named Pipe 查询或异步后台线程拉取，拉取完成后由后台线程触发 `SHChangeNotify(SHCNE_UPDATEITEM, ...)`。
- **建议精简为 4 个 COM CLSID**（控制槽位消耗）：
  1. `MiluDeerSynced`（`OK` → 绿勾 `.ico`）
  2. `MiluDeerSyncing`（`SYNC` / `PENDING` → 蓝色同步 `.ico`）
  3. `MiluDeerError`（`ERROR` → 红色错误 `.ico`）
  4. `MiluDeerWarning`（`CONFLICT` / `PAUSED` → 橙色/灰色提醒 `.ico`）

### 3.3 注册表与安装
- 注册 COM 服务器：`HKCU\Software\Classes\CLSID\{<GUID>}\InprocServer32` 指向 `milu_deer_shell_overlay.dll`（`ThreadingModel = Apartment`）。
- 注册 Overlay Handler：
  `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\ShellIconOverlayIdentifiers\`（或 `HKCU` 对应路径，注：部分 Windows 版本仅稳定读取 `HKLM`，故安装器通常需要 UAC 提权）：
  - `  MiluDeerSynced`（注意槽位按名称字典序加载前 15 个）
  - `  MiluDeerSyncing`
  - `  MiluDeerError`
  - `  MiluDeerWarning`
- 安装/卸载后提示或自动重启 `explorer.exe` 生效。

---

## 4. 路线 B 详细设计：Cloud Files API (`CfApi`)

适合需要原生“状态”列或同时实现 `open_cloud` 按需同步的场景：

1. **包身份（Package Identity）**：
   - 使用 **Sparse Package**（轻量 `.msix` 清单附着在现有非 MSIX 桌面安装器上，在启动时调用 `PackageManager::AddPackageByUriAsync` 绑定 `ExternalLocationUri`）或完整 MSIX 打包。
   - 在 `AppxManifest.xml` 中声明 `<desktop3:CloudFiles>` 扩展与自定义状态图标。
2. **注册 Sync Root**：
   - 每个 `SyncMode::TwoWay` 任务创建时，调用 WinRT `StorageProviderSyncRootManager::Register` 注册 `pc_path`（设置 `IconResource`、`DisplayNameResource`、`HydrationPolicy`、`PopulationPolicy`）。
   - 删除任务或切换出 `TwoWay` 时调用 `StorageProviderSyncRootManager::Unregister`。
3. **更新文件同步状态**：
   - 调用 `CfSetInSyncState(handle, CF_IN_SYNC_STATE_IN_SYNC / CF_IN_SYNC_STATE_NOT_IN_SYNC, ...)` 更新原生绿勾/同步中状态。
   - 对 `Error` / `Conflict` / `Paused` / `Ignored` 等扩展状态，实现 WinRT `IStorageProviderItemPropertySource`，返回 `StorageProviderItemProperty`（自定义状态文本 + `.ico` 图标，显示在 Explorer 的“状态”列中）。
4. **生命周期清理**：
   - 卸载软件前必须注销所有已注册 Sync Root，避免资源管理器左侧导航栏残留无效图标。

---

## 5. 依赖与协议合规检查

- Rust Win32 / WinRT 绑定推荐使用微软官方 `windows` crate（`MIT OR Apache-2.0`），与本项目 `GPL-3.0-only` 完全兼容。
- 图标资源可由 `integrations/icons/*.svg` 批量导出多分辨率 `.ico`（16×16 / 24×24 / 32×32 / 48×48）。

---

## 6. 验证清单（后续实施时执行）

- [ ] Named Pipe 单元测试：`cargo test` 验证多客户端并发查询、Windows 大小写路径匹配、`UploadOnly`/`DownloadOnly` 返回 `NOP`。
- [ ] Explorer 实机验证：新建双向同步目录、新建/修改文件触发 `PENDING -> SYNC -> OK`、制造双端冲突验证 `CONFLICT`、暂停任务验证 `PAUSED`、删除任务后角标自动消失。
- [ ] 性能验证：在包含 5,000+ 文件的同步目录中打开 Explorer，确认滚动与目录切换无 UI 卡顿。
