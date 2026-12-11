# writer_core

素笺的 Rust 业务库拥有作品结构、可提交的纯文本、星图与注释、统计事实及同步裁决。平台传入目录、身份、安全存储和传输实现；排版、IME 协议、窗口与进程调度留在客户端。导出的 Rust 模块及 UniFFI scaffolding 从 [lib.rs](src/lib.rs) 进入。

```text
平台适配器 ──→ WriterAppService（应用会话）──→ WriterCoreApi（类型、错误）
Harmony NAPI ──→ C ABI ───────────────────→ 服务入口
WriterCoreApi ──→ WriterCore（根路径、缓存、注入能力）──→ 领域操作
编辑命令 → EditorKernel → EditorEditResult → 平台请求保存
章节保存 → commit_chapter → 工作区写锁 + journal → chapter.md / chapter.meta.json
本地数据 → 同步 staging → 对象比较 → provider → 远端 HEAD
```

| 开发入口 | 负责的事实 |
| --- | --- |
| [api](src/api/README.md)、[app_service](src/app_service/README.md)、[facade](src/facade/README.md)、[ffi](src/ffi/README.md) | 公共 DTO 与错误、平台会话、内部服务、C 字符串所有权 |
| [editor](src/editor/README.md)、[history](src/history/README.md)、[platform_interaction](src/platform_interaction/README.md) | 字符串边界、编辑事务、撤销与平台输入协议 |
| [handwriting_font](src/handwriting_font/README.md) | SJHW 字体索引、按需字形解码和真实笔迹时间采样 |
| [project](src/project/README.md)、[volume](src/volume/README.md)、[chapter](src/chapter/README.md)、[trash](src/trash/README.md) | 作品树、版本化保存和删除 |
| [storage](src/storage/README.md)、[sync](src/sync/README.md) | 磁盘格式、写锁、恢复、本地 Git 历史与远端同步 |
| [starmap](src/starmap/README.md)、[annotations](src/annotations/README.md) | 画布实例、共享本体、路由、标签和持久链接；共享身份见 [object_ref.rs](src/object_ref.rs) |
| [correction](src/correction/README.md)、[search](src/search/README.md) | 校对资源和增量扫描、派生搜索索引 |
| [writing_stats](src/writing_stats/README.md)、[recent_edits](src/recent_edits/README.md) | 写作事实、回放、计时和最近编辑入口（按设备分区同步） |
| [settings](src/settings/README.md)、[agent](src/agent/README.md) | 本机设置与旧同步设置兼容、AI 请求与 Agent 会话 |

[app_config.rs](src/app_config.rs) 与 [settings_registry.rs](src/settings_registry.rs) 提供配置及设置项定义，[action_registry.rs](src/action_registry.rs) 定义动作，[ai_service.rs](src/ai_service.rs) 组织 AI 请求；文件删除边界集中在 [delete_guard.rs](src/delete_guard.rs)。Rust 平台能力从 [writer_platform_api](../writer_platform_api/README.md) 注入。

## 依赖与编译边界

[Cargo.toml](Cargo.toml) 声明 `rlib` 与可选能力，[Cargo.lock](../../Cargo.lock) 记录 workspace 实际解析版本。默认 feature 为空。基础库仍含本地 Git（vendored libgit2）及 UniFFI；`git-https` 开启 git2 的 HTTPS，`git-https-vendored-openssl` 另选内置 OpenSSL，`github-api` 启用 GitHub provider 路径。`harmony-ffi` 编入 C ABI 并引入 once_cell。`ai` 控制可选 AI 能力，公共绑定所需的 AI 数据类型始终编入库。校对依赖的 [sujian-proof](../../crates/sujian-proof/README.md) 提供扫描器，写作事件和回放属于 writing_stats。

Serde 负责持久格式与协议边界，借用、会话锁和对象所有权仍使用 Rust 类型表达。新增平台操作从对应领域和已有服务向外导出。接口签名以源码 rustdoc 为准。[Serde 1.0.228](https://docs.rs/serde/1.0.228/serde/) · [UniFFI 0.28.3](https://docs.rs/uniffi/0.28.3/uniffi/)

正文证明回放为实际编辑帧提供来源设备 ID。显示名称使用可同步的独立元数据：用户别名优先于平台提供的系统名称；两者都不参与证明哈希和历史导出。

GitHub 同步选路时已读取远端分支版本；本轮第一次轻量探测复用这个结果，避免重复建立 Git 连接。路由探测遇到网络中断当轮切到 GitHub API；证书、权限等错误仍原样报告。

回退到 GitHub API 后，同一轮的目录读取复用固定提交的完整对象清单。按目标范围从这份清单取子集，不逐组拉取整棵树；截断响应不用于同步比对。

Qt 画布读取可额外取得缺失节点本体的实例 ID；该显示元数据不进入持久快照、同步清单或创作证明。

通用手绘外观包由 [handdrawn](src/handdrawn/README.md) 负责，和正文及动态手写字体分别管理。

## 单元测试布局

同步（对象比较、计划、发布和 API）、星图素材及嵌入式子图、写作统计 FFI 的较长单元测试集中在对应源码旁的独立文件，例如[同步对象比较测试](src/sync/object_compare_tests.rs)。原模块通过 `#[cfg(test)]` 加载这些私有子模块，保持现有测试名称、功能开关和运行入口；生产构建不会加载这些文件。
