# 桌面 Agent CLI 发现与选择

[AgentCliPicker.qml](../../qml/AgentCliPicker.qml) 通过 [AgentCliBackend](../backend/agent_cli_backend.rs) 发起刷新或选择。`refresh_inventory` 把 [scan(generation)](mod.rs) 排到后台，完成后按 generation 发布整批安装清单。QML 可读取扫描状态、已安装候选和选中项；执行对话使用[独立的会话运行时](../agent_runtime/README.md)。

- [discovery.rs](discovery.rs) 从用户指定的路径以及 PATH 按支持的程序名定位可执行文件，去重并排序。[adapters.rs](adapters.rs) 提供 OpenCode、Codex 的描述与启动参数；[probe.rs](probe.rs) 按描述探测版本及可启动性，超时后终止并回收子进程，失败进入探测结果。修改兼容范围时检查探测规则与对应协议适配器。
- [inventory.rs](inventory.rs) 定义发现路径、探测证据、安装项和 `AgentInventory`。检测结果只在本轮清单内有效。[preferences.rs](preferences.rs) 仅保存选中 ID、实际启动路径、自定义可执行文件，写入 XDG 配置目录或 Windows 漫游配置目录中的 `sujian/agent-cli.json`。
- 平台进程和 PATH 解析使用 Rust 标准库，消息回到 Qt 对象线程发布。增加可识别的执行器需同时核对程序名、描述、探测、可保存 ID 及运行时工厂。[Rust Command](https://doc.rust-lang.org/std/process/struct.Command.html) · [CXX-Qt 0.10.0](https://docs.rs/cxx-qt/0.10.0/cxx_qt/)
