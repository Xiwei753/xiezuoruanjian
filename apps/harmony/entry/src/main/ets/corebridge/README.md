# ArkTS 与 Rust 的接口

星图搜索预检通过 `nativeStarMapObjectExists` 只接收布尔值；画布页面仍独立加载整图。

正文同步回填的 `readChapterVersion` 使用生成的异步 `nativeReadChapterVersion`，复用 Core 的持久化版本读取。它不序列化正文，整章加载仍由 `loadChapter` 负责。

[IWriterCoreBridge](IWriterCoreBridge.ets) 给 UI 提供作品、章节、星图、设置、搜索等稳定接口。[NativeWriterCoreBridge](NativeWriterCoreBridge.ets) 组装分域 bridge；`initialize` 向 `nativeInit` 传入真实目录、设备与网络参数，返回成功后才启用关联状态。未知网络在 ABI 上用 -1 传递。应用设置桥使用实际同步与连接诊断，不另暴露预演包装；生成的 Native/共享预演契约不变。日志采集和归档由平台诊断桥负责，普通设置保存不配置日志。同步配置和凭据由同一保存入口提交。

例如 [NativeChapterBridge](native/NativeChapterBridge.ets) 解析作品和卷的位置，调用导出的章节操作，再将 JSON 交给 [NativeCoreModule](native/NativeCoreModule.ets)。后者读取 `ResultEnvelope` 的成功标志、诊断信息、变更路径和实体。领域解码器把 `data` 转成 [DTO](dto)，缺字段或类型不符返回 `SCHEMA_MISMATCH`。

DTO 与 decoder 由 Rust serde DTO 通过 `tools/bridge_codegen` 生成（Issue #1077），共享 helper 在 [WireDecodeSupport](codec/WireDecodeSupport.ets)。decoder 按 DTO 域一文件，生成块外的手写区只保留旧字段兼容、错误码与 UI 输入类型。需要归一化线路字段的手写 DTO 与 decoder 成对保留，例如标注对象引用的可选 ID：

| DTO 域 | decoder |
| --- | --- |
| [ProjectDtos](dto/ProjectDtos.ets) | [ProjectWireDecoders](codec/ProjectWireDecoders.ets) |
| [StatsDtos](dto/StatsDtos.ets) | [StatsWireDecoders](codec/StatsWireDecoders.ets) |
| [StarMapDtos](dto/StarMapDtos.ets) | [StarMapWireDecoders](codec/StarMapWireDecoders.ets) |
| [SyncDtos](dto/SyncDtos.ets) | [SyncWireDecoders](codec/SyncWireDecoders.ets) |
| [SettingsDtos](dto/SettingsDtos.ets) | [SettingsWireDecoders](codec/SettingsWireDecoders.ets) |
| [SearchDtos](dto/SearchDtos.ets) | [SearchWireDecoders](codec/SearchWireDecoders.ets) |
| [AnnotationDtos](dto/AnnotationDtos.ets) | [AnnotationWireDecoders](codec/AnnotationWireDecoders.ets) |
| [EditorDtos](dto/EditorDtos.ets) | [EditorWireDecoders](codec/EditorWireDecoders.ets) |
| [EditorConflictDtos](dto/EditorConflictDtos.ets) | [EditorConflictWireDecoders](codec/EditorConflictWireDecoders.ets) |
| [ResultEnvelope](dto/ResultEnvelope.ets) | [ResultEnvelopeWireDecoders](codec/ResultEnvelopeWireDecoders.ets) |

修改线路字段只改 Rust DTO，再运行生成器；修改协议时同时看对应领域 decoder、Rust 类型和调用方。

| 边界 | 扩展入口 |
| --- | --- |
| 普通 ABI 方法 | 先改 Rust 导出签名。生成器维护 C 头文件、NAPI 普通 handler、注册表及 [NativeCoreExports](native/NativeCoreExports.generated.ets)。[生成器及手写特例](../../../../../../../tools/bridge_codegen/README.md) |
| 耗时查询/写入 | 搜索分页、统计 Explorer、带版本的章节保存返回 Promise；[napi_core_async.h](../../cpp/corebridge/napi/napi_core_async.h) 在 JS 线程取参数，execute 在线程池调用 Rust，complete 在 JS 线程交付结果并释放工作项。同步导出的线程语义由各自签名决定。 |
| 校对/生命周期 | 模型资源和运行时有独立所有权，[napi_correction.cpp](../../cpp/corebridge/napi/napi_correction.cpp) 持有 native resource manager 直至工作结束；[napi_lifecycle.cpp](../../cpp/corebridge/napi/napi_lifecycle.cpp) 处理初始化和诊断。 |

章节和星图的证明回放及导出读取已落盘记录，Node-API 工作池执行，不等待统计时长队列。统计读取的写入屏障见 [stats/StatsWriteBarrier](stats/StatsWriteBarrier.ets)，编辑器事务由 [NativeEditorSessionBridge](../feature/editor/interop/NativeEditorSessionBridge.ets) 接入。返回的显示文本、可本地化消息键、底层诊断应沿用 envelope 中各自的字段。[平台 API 与 SDK 版本](../platform/API_MATRIX.md)
