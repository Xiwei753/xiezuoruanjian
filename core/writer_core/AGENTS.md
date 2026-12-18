# writer_core Agent 指南

`writer_core` 是素笺业务状态和规则的唯一事实来源。全局边界见上级 [AGENTS.md](../../AGENTS.md)；库 API 以源码 rustdoc 为准。

## 负责与不负责

- 负责作品、卷、章节与正文；编辑事务与正文 revision；设置 Schema；同步计划、删除和冲突语义；写作统计；星图数据与引用语义；数据目录格式与安全删除规则。
- 平台端只展示状态，不复制业务规则。
- 不把 Android/Qt/Compose/QML 类型、Activity/View/Window/Context、IME 协议/候选框/光标绘制、字体塑形/像素坐标/帧时钟/平台动画任务、平台权限/通知/生命周期/文件选择器、平台目录/密钥库/设备环境探测放进 Core。需要平台能力时扩展 `writer_platform_api` 已有契约，不在 Core 里判断当前平台。

## 稳定约束

- 正文持久化始终是纯文本。UTF-8 byte offset、range、revision、session generation 在进入编辑逻辑前验证。Core 决定正文事务是否成功；动画和渲染结果不能影响事务结果。平台临时状态（IME composing、选区视觉、光标动画）不能写进正文；Core 可以返回平台无关的视觉意图，但不计算像素位置或分配平台动画任务。
- 不要为了 UI 方便直接改变磁盘格式、设置键或同步语义。删除沿用现有安全删除链路，不要绕过 `delete_guard` 拼路径递归删除。先修改已有模块，不要为同一业务新建 `*_v2`、`legacy_*`、`fallback_*` 或并行状态机。
- 编辑事务、同步、设置、星图、统计和删除等行为以对应源码与测试为准；修改前先读现有实现、调用链和测试，不要只凭历史说明或猜测推断。
- Rust：`writer_core` 不依赖平台 crate；内部保持强类型，JSON 只留在确实需要文本协议的边界；外部输入、锁、磁盘和网络错误显式返回，不用 `unwrap`/`expect` 处理服务路径；不手写 `unsafe impl Send/Sync`、不伪造可变引用、不靠资源泄漏解决生命周期；新 `unsafe` 只允许必要 FFI 并写紧邻的 `SAFETY:` 说明；不用宽范围 `allow` 掩盖 warning。
