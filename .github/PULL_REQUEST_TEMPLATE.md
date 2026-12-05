# Pull Request

## 变更说明

请简要描述此 PR 的目的和实现方式。

## 变更类型

- [ ] 新功能 (feature)
- [ ] Bug 修复 (fix)
- [ ] 重构 (refactor)
- [ ] 文档 (docs)
- [ ] 测试 (test)
- [ ] 构建/CI (build)

## 关联 Issue

关闭 #

## 涉及模块

- [ ] `core/writer_core` (Rust 核心)
- [ ] `apps/android` (Android 客户端)
- [ ] `apps/Linux_qt` (Linux 客户端)
- [ ] `apps/harmony` (HarmonyOS 客户端)
- [ ] `bindings` (跨平台绑定)
- [ ] `docs` (文档)

## 检查清单

- [ ] 我已阅读 [AGENTS.md](../AGENTS.md) 中的架构约束
- [ ] Rust 核心变更已运行 `cargo test`
- [ ] 未在客户端中引入业务逻辑
- [ ] 正文保存仍为纯文本（未引入 HTML 保存路径）
- [ ] 已核对磁盘格式影响，需要时同步更新 [存储契约](../core/writer_core/src/storage/README.md)
- [ ] 提交信息用中文，聚焦一个明确目标
- [ ] 未提交构建产物、密钥或临时文件

## 安全确认

- [ ] 未在代码、日志或截图中泄露 API Key / Token
- [ ] 未上传用户稿件内容
