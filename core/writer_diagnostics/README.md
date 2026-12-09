# 诊断事件与导出

平台传入日志目录、构建标识和开关，调用 [init](src/lib.rs) 设置进程级写线程、logger 和 panic hook。普通 Rust 日志由 log::Log 转为 App 来源的事件。用户操作、系统回调和平台结构化字段直接使用 [DiagnosticEvent](src/event.rs) 和 record_event。

| 阶段 | 接口与行为 |
| --- | --- |
| 入队前 | [logger](src/logger.rs)按 enabled/verbose 过滤，补全会话 ID 和递增序号，脱敏后序列化成 JSON 行。新增字段使用[字符串及 JSON 脱敏规则](src/redact.rs)。 |
| 后台写入 | [writer](src/writer.rs)以 Mutex + Condvar 管理同一队列，单一写线程批量落盘、在追加前检查当前日志是否达到 1 MiB，达到后轮转并清理旧文件。flush/clear 都通过有序屏障等待前序操作并返回成功状态，超时或写失败返回 false。 |
| 导出 | [export_diagnostics](src/export.rs)先等待 flush，再收集保留的构建日志、处理受限于暂存目录的附件并生成清单。逐文件流式压缩，在完整 ZIP 同步落盘后以唯一文件名发布。返回路径或错误；清单记录日志覆盖与缺失文件。 |

平台附件在采集时传入相对路径和字节；采集器应选择所需的诊断字段并先行脱敏。业务数据持久化与写作证明走 [Core](../writer_core/README.md)。已有日志输入优先复用 record_event；新平台接入可以参照 [Core 的诊断 DTO 与服务边界](../writer_core/src/api/diagnostics_api.rs)。

日志接口、正则与 ZIP 版本见 [Cargo.toml](Cargo.toml) 和[锁文件](../../Cargo.lock)。[log 0.4.29](https://docs.rs/log/0.4.29/log/trait.Log.html) · [regex 1.12.3](https://docs.rs/regex/1.12.3/regex/) · [zip 9.4.1](https://docs.rs/zip/9.4.1/zip/write/struct.ZipWriter.html)
