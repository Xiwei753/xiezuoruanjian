# Linux 桌面适配

[Qt 主入口](../../../apps/Linux_qt/src/main.rs) 先启动早期诊断，调用 `init_default_config_store` 和 `create_platform_services`，再把 `PlatformInit`、安全存储及传输工厂交给后端。后台网络监控刷新缓存，查询方可取最近快照。crate 同时提供 cdylib 和供 Qt 直接链接的 rlib。[公开导出](src/lib.rs)

| 系统输入 | 实现和输出 |
| --- | --- |
| 用户环境 | [dirs](src/dirs.rs) 从 `XDG_CONFIG_HOME`、`XDG_CACHE_HOME`、`XDG_STATE_HOME` 或 HOME 推导配置、缓存、state 下的设备 ID。支持目录以 `~/.sujianxiezuo/diagnostics` 为根。[init](src/init.rs) 将路径、LANG 和时区填入 `PlatformInit`。 |
| 网络 | [network](src/network.rs) 从 nmcli 读取连通/计费状态，连通性也可回退到 sysfs 接口状态；读取代理环境变量。HTTP 传输与 Git HTTPS 分别受 `github-api`、`git-https` 控制。 |
| 凭据 | [secure_storage](src/secure_storage.rs) 使用 keyring 的 v1 接口访问 Secret Service。探测失败或禁用 feature 时无安全存储；查无条目时尝试将旧文件内容转存系统凭据库。 |

默认 feature 与编译产物见 [Cargo.toml](Cargo.toml)。桌面公共接口见 [shared](../shared/README.md)，系统 API 见 [keyring 4.1.5](https://docs.rs/keyring/4.1.5/keyring/v1/) 和 [XDG Base Directory](https://specifications.freedesktop.org/basedir-spec/latest/)。
