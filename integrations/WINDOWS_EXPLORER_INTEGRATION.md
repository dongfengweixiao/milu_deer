# Windows File Explorer 集成实现文档（CfApi + Sparse Package / MSIX）

> 本文档说明 **Milu Deer** 在 Windows 10 (2004+) / Windows 11 **文件资源管理器（Explorer）** 中已落地的 **Cloud Files API (`CfApi`) + Sparse Package / MSIX** 集成架构、协议、构建与签名流程。

---

## 1. 两级优雅降级架构（Two-Tier Runtime）

Milu Deer 在 Windows 端采用两级渐进增强策略，确保无论用户通过普通安装包、本地源码构建，还是带签名的 MSIX / Sparse Package 运行，都能获得稳定体验：

| 级别 | 运行环境 | 已生效能力 |
| :--- | :--- | :--- |
| **Tier 1（无包身份 / 普通 EXE / 本地开发）** | 无需管理员权限、无需签名证书、任意 NTFS 目录 | • `StorageProviderSyncRootManager::Register` 左侧导航栏同步根<br>• `CfConnectSyncRoot` 原地按需水合（`FETCH_DATA`）与防误触发后台扫描过滤<br>• 原生“状态”列图标（云朵 / 本地可用 / 始终保留）与 Win11 原生右键“始终保留在此设备上 / 释放空间”<br>• Per-user Named Pipe 状态 IPC + 防抖 `SHChangeNotify` |
| **Tier 2（已附加签名 Sparse Package / MSIX）** | 同目录存在签名 `milu_deer_sparse.msix` 或以 MSIX 安装 | 在 Tier 1 全部能力之上额外激活：<br>• WinRT `IStorageProviderItemPropertySource` 自定义“状态”列图标（冲突、暂停、已忽略、同步失败、等待同步、正在同步）<br>• Win11 一级右键折叠菜单 **“麋鹿同步 (Milu Deer)”**（立即同步、下载到本地、始终保留在此设备上、取消始终保留、释放空间） |

> 非 NTFS 卷（如 FAT32 / exFAT / 网络映射盘）自动跳过 CfApi 注册并记录告警日志，常规同步不受影响。

---

## 2. 整洁架构分层与代码位置

```text
crates/domain
  ├─ src/entities/file_status.rs      Windows 大小写不敏感路径匹配 & find_task_id_for_path
  └─ src/ports/file_status_publisher.rs  CloudActionHandler::handle_sync_now 默认方法

crates/infrastructure
  ├─ src/fs/local_fs_adapter.rs       扫描时跳过脱水 CfApi 占位符 (OFFLINE / RECALL_ON_DATA_ACCESS / RECALL_ON_OPEN)
  ├─ src/vfs/process_filter.rs        Windows 后台索引器/杀软进程过滤 (SearchProtocolHost.exe / MsMpEng.exe 等)
  ├─ src/vfs/windows_cfapi.rs         CfApi 同步根注册、原地占位符协调、FETCH_DATA 暂存流式水合、删除/脱水回调
  ├─ src/vfs/mod.rs                   PlatformCloudVfsManager 跨平台门面（Linux FUSE3 / Windows CfApi）
  ├─ src/shell/windows_status_server.rs  Named Pipe 多客户端服务 + CfSetInSyncState + 100ms 防抖 SHChangeNotify
  ├─ src/shell/windows_sparse_pkg.rs  GetCurrentPackageFullName 检测 & PackageManager Sparse Package 自动附加
  └─ src/shell/mod.rs                 PlatformFileStatusServer 跨平台门面

ext/milu-deer-native
  └─ src/controllers/{sync_controller,cloud_bridge,worker}.rs  组合根接入跨平台门面

integrations/windows/
  ├─ shell_ext/                       进程内 COM/WinRT 扩展 DLL (milu_deer_shell_ext.dll)
  │   ├─ src/protocol.rs              协议解析、3 秒同步根前缀缓存与菜单可见性规则
  │   ├─ src/pipe_client.rs           30ms 短超时 Named Pipe 客户端（绝不阻塞 Explorer UI 线程）
  │   ├─ src/custom_state.rs          IStorageProviderItemPropertySource ({B4E1C2A0-7F3D-4B58-9A12-1D6EF5000001})
  │   ├─ src/context_menu.rs          IExplorerCommand + IEnumExplorerCommand ({B4E1C2A0-7F3D-4B58-9A12-1D6EF5000002})
  │   └─ src/lib.rs                   DllMain / DllGetClassObject / DllCanUnloadNow
  ├─ sparse_package/
  │   └─ AppxManifest.xml             uap10:AllowExternalContent + desktop3:CloudFiles + desktop4:FileExplorerContextMenus
  └─ scripts/
      ├─ build-sparse-package.ps1     编译 DLL、生成并可选签名 milu_deer_sparse.msix
      └─ register-dev-sparse-package.ps1  本地开发模式注册/注销 Sparse Package
```

---

## 3. Named Pipe IPC 协议

管道路径：`\\.\pipe\milu-deer-file-status-<sanitized_username>`（支持环境变量 `MILU_DEER_STATUS_PIPE` 覆盖），UTF-8 文本行协议（`\n` 结尾）：

| 请求 | 响应 | 说明 |
| :--- | :--- | :--- |
| `VERSION` | `VERSION:1.0:milu-deer` | 协议握手 |
| `GET_ROOTS_SUMMARY` | `ROOTS:<root1>\t<root2>` | 单行返回全部已注册同步根目录（供 DLL 3 秒缓存） |
| `GET_REGISTERED_PATHS` | 多行 `REGISTER_PATH:<root>` | 兼容 Linux 协议 |
| `RETRIEVE_FILE_STATUS:<path>` | `STATUS:<CODE_CSV>:<path>` | 返回统一状态码（见 [integrations/README.md](README.md)） |
| `GET_CUSTOM_STATE:<path>` | `CUSTOM_STATE:<id>:<CODE_CSV>:<path>` | `id=0` 表示使用原生 CfApi 图标；`1..=6` 映射冲突/暂停/已忽略/失败/等待/同步中 |
| `IS_CLOUD_PATH:<path>` | `CLOUD_PATH:<0\|1>:<path>` | 判断路径是否属于开启按需同步的双向任务 |
| `ACTION_SYNC_NOW:<path>` | `ACTION_OK:SYNC_NOW:<msg>` | 立即触发所属任务同步 |
| `ACTION_HYDRATE:<path>` | `ACTION_OK:HYDRATE:<msg>` | 下载云端占位符到本地 |
| `ACTION_PIN:<path>` | `ACTION_OK:PIN:<msg>` | 设为始终保留在此设备上 |
| `ACTION_UNPIN:<path>` | `ACTION_OK:UNPIN:<msg>` | 取消始终保留锁定 |
| `ACTION_DEHYDRATE:<path>` | `ACTION_OK:DEHYDRATE:<msg>` | 释放本地空间并恢复云端占位符 |

---

## 4. Sparse Package 打包与免费开源代码签名指南

> 本地开发与发布打包均需使用 [build-sparse-package.ps1](windows/scripts/build-sparse-package.ps1)（需要 Windows 10/11 SDK 中的 `makeappx.exe` 与 `signtool.exe`）。

### 4.1 本地开发调试（自签名证书）
1. 在 Windows **设置 → 系统 → 开发者选项** 中启用“开发人员模式”。
2. 生成测试证书并信任到本机 `TrustedPeople` / `Root`：
   ```powershell
   $cert = New-SelfSignedCertificate -Type Custom -Subject "CN=MiluDeerDev" -KeyUsage DigitalSignature -FriendlyName "MiluDeer Dev" -CertStoreLocation "Cert:\CurrentUser\My" -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
   Export-PfxCertificate -Cert $cert -FilePath .\milu-dev.pfx -Password (ConvertTo-SecureString "devpass" -Force -AsPlainText)
   ```
3. 打包并注册：
   ```powershell
   .\integrations\windows\scripts\build-sparse-package.ps1 -Publisher "CN=MiluDeerDev" -PfxPath .\milu-dev.pfx -PfxPassword devpass
   .\integrations\windows\scripts\register-dev-sparse-package.ps1 -ExternalLocation .\target\windows-explorer-stage -MsixPath .\target\windows-explorer-stage\milu_deer_sparse.msix
   ```

### 4.2 正式开源发行（免费受信任签名）
- **推荐方案 A — SignPath Foundation（免费 OSS 证书）**：面向 `GPL-3.0-only` 开源项目免费提供受 Windows / SmartScreen 信任的代码签名证书，集成在 GitHub Actions 中自动对 `milu-deer.exe`、`milu_deer_shell_ext.dll` 与 `milu_deer_sparse.msix` 签名（需将 `AppxManifest.xml` 的 `Publisher` 更新为 SignPath 颁发的 Subject DN）。
- **推荐方案 B — Microsoft Store 直接上架（免自购证书）**：提交完整 MSIX 后由微软商店自动完成签名，且用户安装时即原生拥有完整 Package Identity。

---

## 5. 依赖合规说明

- `windows` (`0.62`) / `windows-core` / `windows-collections` 均采用 `MIT OR Apache-2.0` 许可证，与本项目 `GPL-3.0-only` 完全兼容。
