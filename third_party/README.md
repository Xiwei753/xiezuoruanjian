# 第三方源码、运行库和许可

| 资产 | 来源、修改与消费方 |
| --- | --- |
| [libgit2-sys](libgit2-sys/) | 工作区 [patch.crates-io](../Cargo.toml)覆盖 git2 与 Core 直接使用的 sys crate。[Cargo.lock](../Cargo.lock)固定 git2 0.21.0 和 libgit2-sys 0.18.8+1.9.7。两侧启用 `unstable-sha256`，共用同一个 vendored ABI。当前 vendored 源码的 [OpenSSL 流](libgit2-sys/libgit2/src/libgit2/streams/openssl.c)按握手、读写、关闭阶段区分 EOF、TLS 错误和 BIO 网络错误。 |
| [MacBERT4CSC](macbert4csc/NOTICE) | 此处保存来源声明与 Apache-2.0 许可。[打包清单](../crates/sujian-proof/assets/model_manifest.json)锁定模型版本、尺寸及哈希，权重由打包流程取得。 |
| [ONNX Runtime](onnxruntime/NOTICE) | MIT 许可。Linux 和 Windows 按 manifest 获取官方二进制，HarmonyOS 的[arm64 构建](onnxruntime/harmony/README.md)另有 Native SDK、编译器、源提交、补丁与二进制摘要记录。[构建记录](onnxruntime/harmony/BUILDINFO.txt) |

## 何时可以移除 Git 补丁

libgit2 1.9.7 包含自 1.9.5 起的 Smart 协议广告解析等上游安全修复；升级时已迁移本地 OpenSSL 阶段与 EOF 补丁。评估后续版本时，对照握手/读写/关闭调用点、BIO 错误保留和 EOF 返回值，再核实 git2 版本约束与各目标的 vendored TLS 配置。[上游 1.9.7 实现](https://github.com/libgit2/libgit2/blob/v1.9.7/src/libgit2/streams/openssl.c#L299-L346) · [libgit2-sys 0.18.8+1.9.7](https://docs.rs/libgit2-sys/0.18.8+1.9.7/libgit2_sys/)

Smart Git 路径另有一个兼容补丁：SHA-256 仓库会在 fetch 和 push 的首个请求包回报 `object-format=sha256`。替换 libgit2 时要用真实 HTTPS 的空仓首次推送和独立缓存拉取来验证；仅用本地路径不会走这段协议。

ONNX 运行库替换需同时满足目标架构、系统 ABI 和 Rust ort 调用所需 API。更新构建记录、manifest 与许可来源后，打包器按同一清单装配。[校对模型与平台运行库](../packaging/correction/THIRD_PARTY_MODEL_NOTICES.md)
