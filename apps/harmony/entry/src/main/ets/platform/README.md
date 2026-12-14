# HarmonyOS 系统服务

[能力矩阵](API_MATRIX.md) 登记所用接口、SDK 下限、SystemCapability、权限和能力不可用时的行为。稳定的 Service 为页面呈现平台无关的状态，[PlatformApiResolver](version/PlatformApiResolver.ets) 读取 `deviceInfo.sdkApiVersion` 并检索 `canIUse`。[CapabilityRegistry](capability/CapabilityRegistry.ets) 聚合服务快照。新能力要同时考虑运行版本、设备、授权与发行资格。

| 功能 | 入口与边界 |
| --- | --- |
| 注入与生命周期 | [NativeInitParams](init/NativeInitParams.ets) 采集沙箱、设备、网络；[HarmonyLifecycle](lifecycle/HarmonyLifecycle.ets) 派发前后台事件，[HarmonyBackgroundSaveTask](lifecycle/HarmonyBackgroundSaveTask.ets) 为保存争取有限的后台时间。网络状态未知单独传给 Core。 |
| 接续与附近设备 | [ContinuationEntrypoint](continuity/ContinuationEntrypoint.ets) 接收 Want，配合页面就绪恢复路由。[TrustedDeviceService](device/TrustedDeviceService.ets) 提供可信设备与协作连接；[PeerSyncSession](peer/PeerSyncSession.ets) 交换对象和 ACK。[PeerObjectStore](peer/PeerObjectStore.ets) 枚举应用与作品的传输对象，暂存收到的内容，再调用 Core 的单对象提交入口。Core 按独立 Peer 基线裁决、落盘并保存冲突；[PeerStarMapMerge](peer/PeerStarMapMerge.ets) 只提供稳定 ID 合并候选，Core 复核本地版本后提交。Git/GitHub 的规则位于 [Core 同步](../../../../../../../core/writer_core/src/sync/README.md)。 |
| 诊断 | [HarmonyCrashEventWatcher](diagnostics/HarmonyCrashEventWatcher.ets) 收集系统故障事件；归档经 [Worker 客户端](diagnostics/HarmonyDiagnosticsArchiveWorkerClient.ets) 投递，文件与 ZIP 操作在 Worker，用户导出由 Picker/系统分享处理。 |
| 输入、窗口和分享 | [InputDeviceService](input/InputDeviceService.ets) 接收设备变更；[TabletWindowPolicy](window/TabletWindowPolicy.ets) 应用平板策略；[KeyboardAvoidService](window/KeyboardAvoidService.ets) 在写作页切到「压缩 + 光标二次避让」并在离开时还原。分享、握姿、材质分别复用 `share/`、`awareness/`、`material/` 的版本实现。普通窗口隐私与仅 ACL 产品装配的防窥 HSP 各自声明能力。 |

系统能力的失败由服务转换为调用方可处理的结果或状态。例如后台短时任务申请失败仍进入保存流程，连接授权失败交由设备界面提示。查接口时从 [HarmonyOS API 参考](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/development-intro-api/) 对照构建 SDK 的具体重载。
