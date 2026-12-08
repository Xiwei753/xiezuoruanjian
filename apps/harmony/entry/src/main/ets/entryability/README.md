# UIAbility 与窗口生命周期

[EntryAbility](EntryAbility.ets) 是 [entry 清单](../../module.json5) 的 mainElement。`onCreate` 先注入 `UIAbilityContext`、在首个生命周期事件前初始化标准级诊断日志与颜色模式，再装配系统事件监听及自动同步调度；旧本地设置不能关闭日志。调度器先监听生命周期，等作品页成功初始化 Core 后才读取同步配置。

`onWindowStageCreate` 和 `onWindowStageRestore` 等待平板窗口策略，再调用 `WindowStage.loadContent('pages/Index')`。加载成功后从已创建的窗口初始化 `AdaptiveContext`，通知颜色控制器；此时可以取实际尺寸。`onWindowStageDestroy` 释放旧窗口监听。`onForeground/onBackground` 将事件送给 `HarmonyLifecycle` 与诊断检查点；后台保存由观察者和短时任务管理，Ability 回调只负责发出事件。

`onContinue`、接续时的 `onNewWant` 交给 `ContinuationEntrypoint`。目标端收到数据后由导航协调器在栈就绪时重建页面。`onCollaborate` 把附近设备的连接交给 `TrustedDeviceService`。接入新的系统回调可沿用对应服务管理订阅、回收和错误。[平台服务](../platform/README.md) · [UIAbility 参考](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/js-apis-app-ability-uiability/)
