# 贡献指南

## 开始前

项目边界和仓库约定见 [AGENTS.md](AGENTS.md)。按平台构建请从[项目首页](README.md#平台维护状态)进入。

## 提交修改

1. Fork 仓库并创建分支，一次围绕一个明确问题。
2. 行为变化补充对应测试，验证对外行为，避免绑定内部实现细节。
3. 提交 Pull Request，说明问题、改法和验证结果。构建产物、临时日志、密钥和签名材料不入库。

一次性实施方案留在对应 Issue；接口或数据格式变了，再更新[对应契约](docs/README.md)。

## 报告问题

普通 Bug 和功能建议请提 [GitHub Issue](https://github.com/Xiwei753/xiezuoruanjian/issues)。
安全问题按 [SECURITY.md](SECURITY.md) 私下报告。交流遵循[行为准则](CODE_OF_CONDUCT.md)。

## 许可

提交代码即表示同意以 [GPL-3.0](LICENSE) 发布贡献。
