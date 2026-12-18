# 贡献指南

## 开始前

先读 Issue 中已确定的方案，以及适用的 AGENTS.md。按平台构建从[项目首页](README.md#平台维护状态)进入。

新增功能、依赖或更换实现前，先检索仓库已有接口。按锁文件、构建配置和 SDK 声明确认实际版本，对照官方 API、发行说明、弃用与迁移指南，再查最新稳定版的能力、成熟项目的实际调用和上游讨论。记录当前可用的接口、需要升级的部分，以及平台、兼容性、性能与维护成本对选择的影响。

## 提交修改

1. Fork 仓库并创建分支，一次围绕一个明确问题。
2. 行为变化补充对应测试，验证对外行为，避免绑定内部实现细节。
3. 提交 Pull Request，说明问题、改法和验证结果。构建产物、临时日志、密钥和签名材料不入库。

技术选型、接口、状态、数据格式或调用关系发生变化时，在同一次提交更新源码注释（Rust 字段和签名用 rustdoc）与测试；仓库不维护模块 README 或设计文档，需要长期保留且无法由代码/测试表达的产品规则写入对应 Issue 或 AGENTS.md。一次性实施方案与待定的跨模块协议取舍留在对应 Issue。

## 报告问题

普通 Bug 和功能建议请提 [GitHub Issue](https://github.com/Xiwei753/xiezuoruanjian/issues)。
安全问题按 [SECURITY.md](SECURITY.md) 私下报告。交流遵循[行为准则](CODE_OF_CONDUCT.md)。

## 许可

提交代码即表示同意以 [GPL-3.0](LICENSE) 发布贡献。


## GitHub 静态检查

[静态检查工作流](.github/workflows/static_analysis.yml)的 `Lint & Security Audit` 保留共享门禁。格式、严格 Clippy、依赖审计以及文档、Qt 和鸿蒙契约检查在各自前置条件满足时继续运行，任一失败仍记为失败。安卓的 Gradle、架构和翻译专项在 `Android Quality Checks` 单独报告；Linux Qt Clippy 继续独立运行。共享脚本仍扫描其原有范围。
