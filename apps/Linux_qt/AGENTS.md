# 共享 Qt 客户端

先读[仓库约定](../../AGENTS.md)、[客户端技术入口](README.md)和要修改模块的 README。Linux 与 Windows 共用本目录的 QML、Rust 业务桥和 Quick Item。修改共享接口时同时对照 [Windows 装配与覆盖](../windows/qt/README.md)。

查 Qt API 以两端构建脚本要求的最低 Qt 6.10 为准，Rust 绑定以根 Cargo.lock 为准。CXX-Qt 的新增桥登记在 [cxxqt_bridge_files.txt](cxxqt_bridge_files.txt)。涉及 IME、QTextLayout 或场景图时，区分 GUI 线程、渲染同步阶段和 Core 的 UTF-8 坐标；改接口或职责的同次提交更新就地文档。

素材库列表按当前作用域和条目 ID 维护选区；删本体前复核可见条目；多选节点共用 Core 带锁核验，整图仍单独删除。批量操作结束后由工作区刷新目录。

连线标签的定位点来自实际渲染折线，边与标签共用选择身份；节点高亮按可见端点实例区分不同入口。

正文编辑和星图节点内联编辑消费同一个全局正文字号；仅编辑浮层使用此字号，不改画布节点的预览度量。编辑浮层随节点投影展开，以可见画布为上限。

作品和星图首页共用封面：普通左键打开，Ctrl 或 Shift 加左键选中；删除入口保留在键盘和右键菜单。
