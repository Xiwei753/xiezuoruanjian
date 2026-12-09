# writer_core Agent 指南

这里是素笺的业务核心。先读[全局规则](../../AGENTS.md)、[crate 技术索引](README.md)和本次改动模块的 README；涉及库 API 时对照 workspace 锁定版本的 rustdoc。

## 负责什么

`writer_core` 是以下数据和规则的唯一事实来源：

- 作品、卷、章节与正文；
- 编辑事务与正文 revision；
- 设置 Schema；
- 同步计划、删除和冲突语义；
- 写作统计；回放检查点用于恢复文本，匹配编辑事件的来源与发生时间仍取事件事实，事件位置优先于序号定位缺口；
- 星图数据与引用语义；画布只读加载时，路径可确定的唯一默认字段保留在内存，写入与素材迁移见[星图存储契约](src/starmap/README.md)；
- 数据目录格式和安全删除规则。

平台端可以展示这些状态，但不能复制一套自己的业务规则。

## 不负责什么

不要把这些东西放进 Core：

- Android/Qt/Compose/QML 类型；
- Activity、View、Window、Context；
- IME 协议、候选框、光标绘制；
- 字体塑形、像素坐标、帧时钟、平台动画任务；
- 平台权限、通知、生命周期和文件选择器；
- 平台目录猜测、系统密钥库实现、设备环境探测。

需要平台能力时，使用 `writer_platform_api` 已有契约；缺少契约就扩展契约，不在 Core 里判断当前平台。

## 主要入口

- `api/`：稳定 DTO、错误和服务边界。
- `facade` / `app_service`：Core 的业务入口与聚合服务。
- `editor/`：正文事务、revision 和平台无关的编辑/视觉意图。
- `handwriting_font/`：只读 SJHW 数据与源时间采样；平台负责塑形、实际帧时间和绘制。
- `project`、`volume`、`chapter`：作品结构和正文持久化。
- `settings`：设置规则。
- `sync`：同步协议和状态机。
- `starmap`：星图业务数据。
- `writing_stats`：统计。 回放的设备展示元数据来自既有事件，不写入证明链。 Explorer 的贡献事件在一次查询内共享。 本机实时字速通过来源分区读取，保留同源去重和校验。
- `storage`：原子写入。
- `delete_guard`：删除边界。

搜索索引重建从 `chapter.meta.json` 的 `note` 字段读取章节备注；备注与正文分开存储，`chapter.md` 只包含正文。按作品重建搜索时原地保留其他作品及失败来源的旧条目。同步部分成功时，按已落盘的搜索来源刷新索引，内部同步状态不算来源。星图归属变化按真实共享定义刷新节点搜索，渲染占位不入索引。按 MCP 分类提取作品与星图资料时只保留必要的上级标题和当前分类内容。搜索先按分类和授权筛选，再按统一排序键分页；不预排候选 ID，正常游标只排序当前页的命中；结果路径按完整作品、卷、章节身份查标题。

先修改已有模块；不要为同一业务再建 `*_v2`、`legacy_*`、`fallback_*` 或并行状态机。

## 编辑事务

- 正文持久化始终是纯文本。
- UTF-8 byte offset、range、revision、session generation 在进入编辑逻辑前验证。
- Core 决定正文事务是否成功；动画和渲染结果不能影响事务结果。
- 平台临时状态（IME composing、选区视觉、光标动画）不能写进正文。
- Core 可以返回平台无关的视觉意图，但不计算像素位置或分配平台动画任务。

## 数据与同步

改格式或语义前先看：

- [磁盘、工作区与恢复](src/storage/README.md)
- [设置与注册表](src/settings/README.md)
- [同步对象比较与发布](src/sync/README.md)
- [星图身份与视口契约](src/starmap/README.md)

不要为了 UI 方便直接改变磁盘格式、设置键或同步语义。

分组同步扫描按路径组件剪枝，保留扫描根的祖先与全部后代；文件资格由同步白名单和组归属另行校验。

默认回放按章节统一展示各来源的实际步骤；设备只标注本步来源。同步镜像须能对应原始事件才去重，断点明示，不从导入正文反推步骤。单设备校验和导出仍走独立证明链。

发布超时不能确认旧批次；GitHub 的网络后备须重新读取远端并重新规划。自动重试等待期不报告同步成功，手动同步不受等待期限制。

报告的组数只统计数据组。推送或回执的全局失败另外写入报告明细，不能因各组已处理而报告整轮成功。

Git 同一轮复用路由探测的分支事实，抓取完成后仍以实际抓取的提交为准；不要为已确认存在的分支额外建立一次查询连接。

统计追加和归档由来源设备持久化。同步计划按本机分区的实际文件发现未发布版本，不把别的设备的统计副本当成新写入，也不从文件缺失生成删除记录。

删除作品、卷、章节或目录时沿用现有安全删除链路；不要绕过 `delete_guard` 直接拼路径递归删除。节点素材删除优先按命中的归属对象登记回滚；旧布局迁移仍需覆盖整个归属目录。批量删除复用同一份带锁引用核验及回滚日志，不能用界面预查代替实例校验。 整图删除的引用扫描跳过 UI 专用诊断，但对象或相关路径无法读取时仍拒绝删除。

## Rust 约束

- `writer_core` 不依赖平台 crate。
- Rust 内部保持强类型；JSON 只留在确实需要文本协议的边界。
- 外部输入、锁、磁盘和网络错误显式返回，不用 `unwrap`/`expect` 处理服务路径。
- 不手写 `unsafe impl Send/Sync`，不伪造可变引用，不靠资源泄漏解决生命周期。
- 新 `unsafe` 只允许必要 FFI，并写紧邻的 `SAFETY:` 说明。
- 不用宽范围 `allow` 掩盖 warning。

## 常用命令

> 以下命令全部属于测试/构建/静态检查；除非用户本轮明确要求，否则不要执行，这里只是备查。

通用 Core 测试：

```bash
cargo test -p writer_core
```

AI 专项：

```bash
cargo test -p writer_core --features ai --test ai_feature
```

完整 Core Clippy：

```bash
cargo clippy --package writer_core --all-targets --all-features -- -D warnings
```

格式：

```bash
cargo fmt --all --check
```

Rust 安全守卫：

```bash
python3 tools/test_check_rust_safety_patterns.py
python3 tools/check_rust_safety_patterns.py .
```

星图标签吸附只复用路由几何和调用方提供的文档尺寸，标签显隐和强调色由平台决定。
