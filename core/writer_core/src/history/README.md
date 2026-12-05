# 文本命令历史

[TextEditCommand](command.rs) 保存 UTF-8 字节位置的正向 `Vec<EditorChange>`、反向操作和前后光标。正向按写入顺序应用，撤销必须逆序执行 inverse，才能让后一步的字节偏移仍然落在预期文本里。调用者将自己的 `&mut String` 和光标交给命令应用，历史只持有命令及其所需文本。

[HistoryManager](manager.rs) 管理线性双栈，新命令清除 redo 分支；默认容量 256，超过上限逐出最早的命令。该类型是内存工具，退出后没有磁盘回放记录。基于 Rope 的活动编辑器使用 [EditorKernel 自身的增量 undo/redo](../editor/kernel/history.rs)，作品版本历史使用 [workspace_git](../storage/README.md)，逐字创作回放使用[统计事实](../writing_stats/README.md)。
