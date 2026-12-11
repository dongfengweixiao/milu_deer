# AI 开发约束（AGENTS.md）

本文件定义了在 **Milu Deer**（`io.github.dongfengweixiao.milu_deer`）项目中协作开发时必须遵守的工程与架构约束。

## 1. 项目概况

- **应用名称**：`Milu Deer`
- **包名（App ID）**：`io.github.dongfengweixiao.milu_deer`
- **技术栈与模式**：Rust + NSH UI 框架（混合开发模式：`TSX UI` + `Rust nshm`）
- **架构风格**：整洁架构（Clean Architecture）
- **开源协议**：GNU General Public License v3.0（`GPL-3.0-only`）

---

## 2. 验证与构建红线（最高优先级）

1. **禁止擅自执行或验证打包/发布流程**
   - 代码修改后，**严禁**执行或验证任何打包、发布、签名流程（包括但不限于 `nsh package`、`nsh publish`、`nsh update-manifest`、`nsh certify`、`nsh verify`），**除非用户明确要求**。
2. **仅使用快速检查与测试进行验证**
   - 代码修改后的验证**仅限于快速静态检查与测试**，包括：
     - `cargo test`（运行 Rust workspace 全量测试）
     - `cargo check` / `cargo clippy`（Rust 编译与静态检查）
     - `nsh check`（TypeScript 类型检查与原生绑定检查）
     - `nsh test`（NSH headless 测试）
3. **测试范围与增量原则**
   - 修改领域层、应用层或基础设施层时，优先添加/更新对应的 Rust 单元测试并使用 `cargo test` 验证。
   - 修改原生桥接层（`ext/milu-deer-native`）或 TSX 表现层时，使用 `nsh check` 与 `nsh test` 验证。

---

## 3. 整洁架构（Clean Architecture）分层与依赖规则

必须严格遵守依赖规则——**依赖方向只能由外层指向内层**，严禁反向依赖或跨层泄漏：

```text
App.tsx / src/presentation   (TSX 表现层：页面、组件、响应式 ViewModel)
          │
          ▼
    src/adapters             (TSX 适配器层：隔离 milu-deer-native 桥接)
          │
          ▼
  ext/milu-deer-native       (NSH 接口适配器 & 组合根：薄桥接层，不含业务规则)
     │         │         │
     ▼         ▼         ▼
infrastructure  application
     │              │
     └──────┬───────┘
            ▼
       crates/domain         (最内层：实体、值对象、领域错误、端口 Trait)
```

各层职责与禁止事项：

- **`crates/domain`（`milu-deer-domain`）**
  - 存放核心实体（`entities`）、值对象、领域错误（`errors`）与端口抽象（`ports` trait）。
  - **严禁**依赖 `application`、`infrastructure`、`milu-deer-native` 或任何 `nsh-*` / UI / IO 框架。
- **`crates/application`（`milu-deer-application`）**
  - 存放用例（`use_cases`）与 DTO（`dto`），编排领域实体与端口 trait。
  - **仅允许依赖 `milu-deer-domain`**，严禁依赖具体基础设施实现或 `nsh-*`。
- **`crates/infrastructure`（`milu-deer-infrastructure`）**
  - 实现 `milu-deer-domain` 中定义的端口 trait（存储、文件系统、网络、系统服务等）。
  - 依赖 `milu-deer-domain`，不直接依赖 `nsh-*` UI 层。
- **`ext/milu-deer-native`（`milu-deer-native`）**
  - NSH 原生扩展（`#[native_module("milu-deer-native")]`），负责组装基础设施与用例并向 TSX 暴露组件（`components/`）、模块（`modules/`）和控制器（`controllers/`）。
  - 保持为薄适配层，**严禁在此层编写核心业务逻辑**。
- **`src/adapters/`**
  - 封装对 `milu-deer-native` 的原生调用，向上层暴露清晰的 TypeScript 接口（便于替换与测试）。
- **`src/presentation/` 与 `App.tsx`**
  - 仅负责界面渲染、布局和响应式交互状态（`state/`、`components/`、`pages/`）。
  - **严禁**在 UI 组件中编写核心业务规则或直接耦合底层存储/系统实现。

---

## 4. NSH 混合开发规范

- 不要手动编辑 `.nsh/` 目录中的生成文件（如 `.nsh/types/`、`.nsh/tsconfig.json`、`.nsh/rust/`）。
- 不要擅自修改 `nsh.json` 中的应用名称（`Milu Deer`）和包名（`io.github.dongfengweixiao.milu_deer`）。
- 保持 `ext/milu-deer-native/Cargo.toml` 中的 `nsh-core`、`nsh-base` 版本与本地 `nsh` CLI 版本一致，且包元信息保持显式字面量以兼容 `nsh` CLI 解析。
- NSH 使用细粒度响应式（`signal` / `Accessor<T>`），向子组件传递响应式状态时请传递 `Accessor<T>` 函数并在 JSX 表达式中调用，避免提前解包导致失去响应性。

---

## 5. 开源协议与 Git 规范

- 本项目遵循 **GPL-3.0-only** 协议（见根目录 `LICENSE`）。引入任何第三方 Rust crate 或前端依赖前，必须确认其许可证与 GPL v3 兼容。
- 不要将构建产物和自动生成目录（`.nsh/`、`target/` 等）提交到 Git 仓库。
- 未经用户明确同意，不要执行破坏性 Git 操作（如 `git reset --hard`、`git push --force`）。
