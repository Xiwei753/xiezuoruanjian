# Harmony C ABI

鸿蒙正文同步回填用 `writer_core_read_chapter_version` 取得对象代次、修订号和正文摘要，不在信封中携带整章。接口沿用 Core 版本读取和恢复语义，由 Native worker 执行。

开启 `harmony-ffi` 时，[mod.rs](mod.rs) 导出 C ABI。初始化经 bootstrap 将 `Arc<WriterAppService>` 放入 `OnceLock`，后续业务闭包只借用共享实例。并发控制在会话、工作区或领域锁中；NAPI 层决定在 ArkUI 线程还是 worker 调用。网络状态有独立的更新入口。

按域文件声明具体 ABI，例如 [editor_session_ops.rs](editor_session_ops.rs)、[project_ops.rs](project_ops.rs)、[starmap_ops.rs](starmap_ops.rs)。调用方负责保证输入 C 指针在调用期有效并以 NUL 结尾。对于返回的拥有型字符串，在 NAPI 端复制/解码后以 `writer_core_free_string` 释放一次。返回码、JSON envelope 与 `writer_core_get_last_error` 的具体约定看对应导出函数；全局最近错误是诊断信息，业务结果以本次回执为准。[CString 所有权](https://doc.rust-lang.org/std/ffi/struct.CString.html)

新增普通导出后按 [bridge_codegen](../../../../tools/bridge_codegen/README.md) 的源签名与 overrides 生成头文件、handler 和 ArkTS 声明。需要跨线程回调或原生资源的操作通过已登记的手写边界管理生命周期。

附近设备的 `writer_core_commit_peer_object_json` 接受完整对象路径、内容摘要、base64 字节和设备身份，返回是否已应用、是否冲突及实际落盘摘要；`writer_core_confirm_peer_agreement_json` 仅供 ACK 后推进 Peer 基线。冲突页仍用全局列表/预览/决议导出，按 `peer_app` / `peer_project` 路由到 Core 的独立 Peer 状态。

局部设置变更由 `patch_dto` 按 serde 顶层键覆盖当前 DTO；解析成功后把补丁对象的键值移入目标 map，再校验完整 DTO。坏 JSON、非对象或字段类型不符会返回本次调用的错误，不触发保存。

鸿蒙的普通冲突决议保留 Core 的错误码；返回提示不携带内部路径或原始错误文案，失败步骤由 Core 诊断事件记录。

动态手写字体的查询（`handwriting_ops.rs`）独立于正文会话，只认当前设备的已注册字体文件。Node-API 工作池读取一次该字体并按字符采样 SJHW 描边，返回动画帧或静态回退；不会读写正文或记录一次编辑。

正文与星图的回放和导出把 Core 已序列化的 JSON 作为同一结果信封的 data，不再为包装信封重新解析全文，也不接受直接来自调用方的字符串作为结果。
