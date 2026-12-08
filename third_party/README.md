# 第三方源码、运行库和许可

| 资产 | 来源、修改与消费方 |
| --- | --- |
| [libgit2-sys](libgit2-sys/) | 工作区 [patch.crates-io](../Cargo.toml)覆盖 git2 与 Core 直接使用的 sys crate。[Cargo.lock](../Cargo.lock)固定 git2 0.21.0 和 libgit2-sys 0.18.5+1.9.4。两侧启用 `unstable-sha256`，共用同一个 vendored ABI。当前 vendored 源码的 [OpenSSL 流](libgit2-sys/libgit2/src/libgit2/streams/openssl.c)按握手、读写、关闭阶段区分 EOF、TLS 错误和 BIO 网络错误。 |
| [MacBERT4CSC](macbert4csc/NOTICE) | 此处保存来源声明与 Apache-2.0 许可。[打包清单](../crates/sujian-proof/assets/model_manifest.json)锁定模型版本、尺寸及哈希，权重由打包流程取得。 |
| [ONNX Runtime](onnxruntime/NOTICE) | MIT 许可。Linux 和 Windows 按 manifest 获取官方二进制，HarmonyOS 的[arm64 构建](onnxruntime/harmony/README.md)另有 Native SDK、编译器、源提交、补丁与二进制摘要记录。[构建记录](onnxruntime/harmony/BUILDINFO.txt) |

## 何时可以移除 Git 补丁

截至 2026-12-05，上游 libgit2-sys 0.18.8+1.9.7 搭载的 libgit2 1.9.7 仍将 SSL_ERROR_NONE、SSL_ERROR_ZERO_RETURN 与默认分支合并成同一错误，缺少本地的阶段与关闭语义。直接换到该版本会丢失同步错误信息。评估后续版本时，对照握手/读写/关闭调用点、BIO 错误保留和 EOF 返回值，再核实 git2 版本约束与各目标的 vendored TLS 配置。[上游 1.9.7 实现](https://github.com/libgit2/libgit2/blob/v1.9.7/src/libgit2/streams/openssl.c#L299-L346) · [libgit2-sys 0.18.8+1.9.7](https://docs.rs/libgit2-sys/0.18.8+1.9.7/libgit2_sys/)

ONNX 运行库替换需同时满足目标架构、系统 ABI 和 Rust ort 调用所需 API。更新构建记录、manifest 与许可来源后，打包器按同一清单装配。[校对模型与平台运行库](../packaging/correction/README.md)
