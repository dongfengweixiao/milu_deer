# CLAUDE.md

请阅读并严格遵守根目录的 [AGENTS.md](./AGENTS.md) 中的所有项目约束。

核心硬性提醒：
- **严禁**在代码修改后自行执行或验证打包/发布流程（如 `nsh package`、`nsh publish`），除非用户明确要求。
- 代码修改后的验证**仅限于快速检查和测试**（如 `cargo test`、`cargo check`、`nsh check`、`nsh test`）。
- 严格遵循整洁架构（`crates/domain` ← `crates/application` ← `crates/infrastructure` ← `ext/milu-deer-native` ← `src/adapters` ← `src/presentation`）的依赖方向。
- 遵守项目 GPL v3（`GPL-3.0-only`）协议。
