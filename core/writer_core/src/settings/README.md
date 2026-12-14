# 设置 schema 与注册表

[mod.rs](mod.rs) 的 serde 模型和迁移函数定义磁盘字段，[settings_registry.rs](../settings_registry.rs) 的 `SettingItem` 描述 ID、分类、值类型、范围/步长、是否同步与敏感性；`SettingsRegistry::default_registry` 构造已有条目。[models.rs](models.rs) 另定义可嵌套的 `SettingsTree` 与带类型的叶节点。设置页面可以按外观、编辑器、保存、同步、AI、诊断及关于组织入口，磁盘键以模型为准。

| 文件 | 可写事实与读取规则 |
| --- | --- |
| `settings.local.json` | 设备外观 `appearanceMode`（system/light/dark）、`colorSource`、本机选中的主题/配色、locale；编辑器字号/行距、缩进、自动保存、文字/光标动画、AI 开关、统计身份、诊断开关与详细模式。旧 `themeMode` 由读入迁移，优先采用合法 `appearanceMode`。 |
| `settings.sync.json` | 旧版同步设置文件，已退出同步白名单。`fontSize` 仅兼容读取、不再写出；新版字号只存 `settings.local.json`。`themeMode` 也仅兼容读取。 |
| `device/current_device.json` | `DeviceInfo` 持有设备标识，`reconcile_platform_identity` 处理平台传入的身份。 |
| `app-meta/sync/config.local.json` | 全局 [SyncConfig](../sync/types.rs) 保存启用状态、active_provider、强类型 provider_config、自动同步开关、间隔与网络权限。URL、分支等在 provider 配置内，旧顶层键由 [sync_config_ops](../facade/sync_config_ops.rs) 迁移。令牌通过注入的安全存储及同步凭据入口管理。 |

`LocalSettings` 字段与默认值见 [定义](mod.rs)。例如自动缩进默认启用，缩进宽度默认 2；动画时长范围 30–1000 ms，字号 12–72，行距 1–3，自动保存延时 1000–10000 ms。诊断两项默认开启。设置 DTO 经 [settings_api.rs](../api/settings_api.rs) 获取/保存，写入返回变更集并更新搜索投影。数值范围与步长由 `local_settings_ranges()` 统一导出，平台经 `get_local_settings_ranges`（UniFFI/Qt JSON/NAPI）读取；复用 `ranges` 与已有转换，避免平台和文件各自发明范围或默认值。

字号是设备本地事实：`get_effective_font_size` 只读 `settings.local.json`，`set_editor_font_size` 也只写这个文件。不同设备的分辨率、密度和阅读距离不同，跨设备同步字号没有意义；旧 `settings.sync.json` 里的 `fontSize` 不再参与读取，也不再写出。设置文件整体不进入 Git 或近场同步。

`normalize_syncable_settings_content` 在原 JSON 对象上清除旧 `monetColor`、`themePalette`、`themePaletteJson` 及蛇形变体，将旧字号/主题别名归一，只在实际改动时输出新字节。它借用结果校验已知字段，保留该次迁移中的未知字段，再由文件入口原子替换、保留原 mtime。同步哈希使用规范化后实际字节。[serde_json 1.0.149 Value](https://docs.rs/serde_json/1.0.149/serde_json/value/enum.Value.html)

Android 本机配色按 `local-theme-palettes/<device_id>/<fingerprint>.json` 保存 Material 3 明暗快照、schema/version、来源、设备、捕获时间、variant 和 paletteId。旧 `themes/palettes/` 是升级输入；二者均不进入跨设备设置。其他端的设置页面只展示自身支持的能力。[Android 维护状态](../../../../apps/android/README.md)

写作证明设备名称只来自用户明确设置。按稳定设备 ID 独立存放在 `settings/proof-device-aliases/device-<id>.json`，随应用数据的 Global 组同步，不写入作品仓库、设备原始身份、证明摘要或导出包。清空同步显式的 `{"name":null}` 记录。回放响应从当前工作区读取本帧和分支的名称投影。跨设备显示这些名称需要使用识别该路径的新客户端。
