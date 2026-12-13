# macOS Finder 双向同步状态指示集成方案

> 本文档规划 **Milu Deer** 在 macOS **访达（Finder）** 中展示双向同步（`SyncMode::TwoWay`）状态角标的落地方案，供后续具备 macOS 打包与签名条件后实施。

---

## 1. 架构复用（无需改动领域层与用例层）

与 Linux / Windows 相同，macOS 集成完全复用内层已实现的：
- `crates/domain/src/entities/file_status.rs`（`FileStatusIndex`、`FileSyncIndicator`）
- `crates/domain/src/ports/file_status_publisher.rs`（`FileStatusPublisher`）

仅需新增：
1. Rust 侧 App Group Unix Domain Socket 路径解析（复用 `crates/infrastructure/src/shell/dolphin_status_server.rs` 现有 Unix Socket 服务端！）。
2. `integrations/macos/MiluDeerFinderSync/` Swift App Extension（`.appex`）工程与 `.app` 嵌入配置。

---

## 2. 两条技术路线对比与选型

| 维度 | 路线 A：Finder Sync Extension (`FIFinderSync`) | 路线 B：File Provider (`NSFileProviderReplicatedExtension`) |
| :--- | :--- | :--- |
| **适用场景** | **任意本地目录**的双向同步状态角标与右键菜单 | 完整云盘虚拟文件系统（目录强制位于 `~/Library/CloudStorage/`） |
| **对现有架构侵入性** | **极低**，直接复用 `FileStatusIndex` + Unix Socket 协议 | **极高**，需要重写文件读写、枚举、物化与回收生命周期 |
| **系统要求** | macOS 10.10+（需用户在系统设置中开启扩展） | macOS 11+（苹果现代云盘主推标准） |
| **打包与签名门槛** | 必须嵌套在 `.app` 中 + App Sandbox + 签名/公证 | 同左，且需额外 File Provider 权限配置与深度调试 |
| **实现复杂度** | ★★★★☆（主要难点在工程打包与签名） | ★★★★★（重构级工程） |

### 选型建议
- 针对 Milu Deer 当前**任意本地目录双向同步**的定位，优先采用 **路线 A（`FIFinderSync`）**。
- 仅当未来 Milu Deer 决定在 macOS 上提供类似 iCloud / OneDrive 的 `~/Library/CloudStorage/` 纯虚拟按需云盘时，再评估迁移到 **路线 B（File Provider）**。

---

## 3. 路线 A 详细设计：`FIFinderSync` + App Group Unix Socket

### 3.1 沙盒通信路径（关键约束）
macOS 强制要求 Finder Sync Extension 运行在 **App Sandbox** 下，**无法访问**常规 `/tmp` 或任意用户目录中的 Socket 文件。

解决方案：使用 **App Group 共享容器**：
1. 为主应用和 `.appex` 同时配置相同的 App Group Entitlement：
   ```xml
   <key>com.apple.security.application-groups</key>
   <array>
     <string>$(TeamIdentifierPrefix)io.github.dongfengweixiao.milu_deer</string>
   </array>
   ```
2. Socket 放置于共享容器目录内（注意 Unix Socket 路径长度上限 `sun_path` 为 104 字节，文件名务必简短！）：
   - 主应用（Rust）：`~/Library/Group Containers/<TEAM_ID>.io.github.dongfengweixiao.milu_deer/s.sock`
   - 扩展（Swift）：`FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: groupId)!.appendingPathComponent("s.sock")`
3. 通信协议**直接复用** Linux 侧已有文本行协议（`VERSION` / `REGISTER_PATH` / `UNREGISTER_PATH` / `RETRIEVE_FILE_STATUS` / `STATUS` / `UPDATE_VIEW`），因此 Rust 侧的 `DolphinStatusServer`（`LinuxFileStatusServer`）在 macOS 上只需调整默认 socket 路径即可零成本复用！

### 3.2 Swift `FIFinderSync` 扩展实现要点
在 `integrations/macos/MiluDeerFinderSync/FinderSync.swift` 中继承 `FIFinderSync`：

1. **初始化与注册徽章图标**：
   - 将 `integrations/icons/*.svg` 转为 macOS 模板/多倍图 PNG 或 PDF 向量资源放入 `.appex` Asset Catalog。
   - 在 `init()` 中向 `FIFinderSyncController.default()` 注册 7 种状态徽章：
     ```swift
     let ctrl = FIFinderSyncController.default()
     ctrl.setBadgeImage(okImg, label: "已同步", forBadgeIdentifier: "OK")
     ctrl.setBadgeImage(syncImg, label: "同步中", forBadgeIdentifier: "SYNC")
     ctrl.setBadgeImage(pendingImg, label: "待同步", forBadgeIdentifier: "PENDING")
     ctrl.setBadgeImage(errImg, label: "同步异常", forBadgeIdentifier: "ERROR")
     ctrl.setBadgeImage(conflictImg, label: "冲突副本", forBadgeIdentifier: "CONFLICT")
     ctrl.setBadgeImage(pausedImg, label: "已暂停", forBadgeIdentifier: "PAUSED")
     ctrl.setBadgeImage(ignoredImg, label: "已忽略", forBadgeIdentifier: "IGNORE")
     ```
2. **动态维护监控目录**：
   - 收到服务端 `REGISTER_PATH:<root>` / `UNREGISTER_PATH:<root>` 时，更新：
     ```swift
     FIFinderSyncController.default().directoryURLs = registeredURLs
     ```
   - 仅注册 `SyncMode::TwoWay` 任务目录，减少 Finder 回调开销并避免与其他同步盘冲突。
3. **非阻塞状态查询与实时刷新**：
   - 重写 `requestBadgeIdentifier(for url: URL)`：
     - 命中本地内存缓存时立即调用 `setBadgeIdentifier(code, for: url)`。
     - 未命中时异步经 `NWConnection` / `CFSocket` 发送 `RETRIEVE_FILE_STATUS:<path>\n`（绝不阻塞主线程）。
   - 收到服务端推送 `STATUS:<CODE>:<path>`：更新缓存并立即调用 `setBadgeIdentifier(code == "NOP" ? "" : code, for: url)`。
   - 收到 `UPDATE_VIEW:<dir>`：清理该子树缓存并对当前可见目录（`beginObservingDirectory(at:)` 追踪的 URL 集合）重新拉取状态。
   - Socket 断开时：清空 `directoryURLs` 或清空已展示角标，避免 Milu Deer 退出后残留过时状态。

### 3.3 Bundle 结构、签名与公证
Finder Sync Extension 不能独立安装，必须作为 App Extension 嵌入正式 `.app` Bundle：

```text
MiluDeer.app/
└─ Contents/
   ├─ MacOS/milu-deer
   ├─ Info.plist
   └─ PlugIns/
      └─ MiluDeerFinderSync.appex/
         ├─ Contents/
         │  ├─ Info.plist          (NSExtensionPointIdentifier = com.apple.FinderSync)
         │  ├─ MacOS/MiluDeerFinderSync
         │  └─ Resources/          (徽章图标资源)
         └─ _CodeSignature/
```

签名与分发要求：
1. **本地开发调试**：可用 Apple Development 证书或本地自签名（需启用 App Sandbox + App Group），通过以下命令手动注册与调试：
   ```bash
   pluginkit -a /path/to/MiluDeer.app/Contents/PlugIns/MiluDeerFinderSync.appex
   pluginkit -e use -i io.github.dongfengweixiao.milu_deer.FinderSync
   killall Finder
   ```
2. **对外正式分发**：
   - 必须使用付费 Apple Developer ID Application 证书对 `.appex` 与主 `.app` 由内向外分别签名（开启 Hardened Runtime）。
   - 提交 Apple `notarytool` 公证并 `stapler staple` 装订票据，否则 Gatekeeper 会阻止 Finder 加载扩展。
3. **首次启用引导**：
   - 首次启动时在 UI 中检测 `FIFinderSyncController.isExtensionEnabled`，若未启用可调用 `FIFinderSyncController.showExtensionManagementInterface()` 引导用户在“系统设置 → 通用 → 登录项与扩展 → 文件提供程序/Finder 扩展”中勾选开启。

---

## 4. 已知限制与规避策略

1. **Unix Socket 104 字节路径长度限制**：
   - macOS `sockaddr_un.sun_path` 仅 104 字节；若 App Group ID 较长，Socket 文件名必须极短（如 `s.sock`），并在代码中校验路径长度。
2. **目录重叠冲突**：
   - macOS Finder 对同一个目录同时只允许一个 Finder Sync 扩展渲染角标；若用户把 iCloud Drive / Dropbox 目录设为双向同步目录，角标可能会互相覆盖，可在文档或 UI 提示中告知用户。
3. **多进程隔离**：
   - `.appex` 由系统按需拉起且可能在内存紧张时被回收，客户端连接逻辑需具备无状态自动重连与全量 `GET_REGISTERED_PATHS` 同步能力（现有协议已天然支持）。

---

## 5. 验证清单（后续实施时执行）

- [ ] `pluginkit -m -v -p com.apple.FinderSync` 能正常识别已签名的 `MiluDeerFinderSync.appex`。
- [ ] 主应用与沙盒内 `.appex` 可通过 App Group Unix Socket 正常通信且不触发 Sandbox Violation 日志（用 `log stream --predicate 'subsystem == "com.apple.sandbox"'` 检查）。
- [ ] 在 Finder 列表视图、图标视图、分栏视图中均能实时看到 `OK` / `SYNC` / `PENDING` / `ERROR` / `CONFLICT` / `PAUSED` / `IGNORE` 状态切换。
- [ ] 退出 Milu Deer 后角标自动清除；重新启动 Milu Deer 后 3 秒内自动恢复角标。
