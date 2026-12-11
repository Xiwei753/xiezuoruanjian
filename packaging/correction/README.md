# 随包离线校对资源

安装包提供 FP32 MacBERT4CSC、匹配的 tokenizer 和适用于目标系统的 ONNX Runtime。应用从本地读取权重。资源目录由 Core 解析，传给 [ProofreadingModel::open](../../crates/sujian-proof/src/neural.rs)的是目录；选择 model.onnx 时取其父目录，旧 .klm 路径会触发模型迁移提示。[Core 校对](../../core/writer_core/src/correction/README.md)

## 来源与布局

上游模型由 shibing624 发布，基于 hfl/chinese-macbert-base，采用 Apache-2.0。固定 revision 为 `615e6e09ef9a69ec487bc7c641ec3a311e2c11b9`。model.onnx 原始大小 474,336,933 字节，各文件源路径、大小和 SHA-256 由同一清单锁定。默认发行使用 FP32；[INT8 转换工具](../../crates/sujian-proof/tools/quantize_model.py)属于可选离线流程。[上游固定版本](https://huggingface.co/shibing624/macbert4csc-base-chinese/tree/615e6e09ef9a69ec487bc7c641ec3a311e2c11b9) · [model_manifest.json](../../crates/sujian-proof/assets/model_manifest.json) · [许可与署名](THIRD_PARTY_MODEL_NOTICES.md)

```text
macbert4csc/
  model.onnx
  vocab.txt
  config.json
  tokenizer.json
  tokenizer_config.json
  special_tokens_map.json
  calibrator.json
  licenses/                  # 获取工具汇集的来源及许可
```

[fetch-model.sh](fetch-model.sh)调用[资源获取器](../../crates/sujian-proof/tools/fetch_model.py)。它只获取清单中固定的模型及配置文件，逐个验证尺寸和 SHA-256；已验证的输出可供缓存复用。缓存优先级为显式 --cache-dir、SUJIAN_MODEL_CACHE、XDG 缓存目录、Windows 本地应用数据目录，最后为用户目录下 .cache/sujian/models。输出优先硬链接，跨文件系统时复制并校验。校准参数与许可证从仓库复制。指定运行平台后，再校验并提取归档或复制本地运行库。

## 各平台怎样装配

| 平台 | 模型与运行库 |
| --- | --- |
| Linux 原生包 | 在 /usr/share/sujian/models/macbert4csc 安装模型，库位于发行版的 lib 或 lib64 下的 sujian 目录。清单从官方 ONNX Runtime 1.22.0 Linux x64 wheel 提取共享库；无需随包安装 Python。由[启动器](../linux/sujian-launcher.sh)选择库路径。 |
| AppImage | [AppRun](../linux/AppRun-appimage.sh)设置 AppDir、Qt 插件和 QML 搜索路径，再进入启动器。SUJIAN_CORRECTION_MODEL_DIR 和 SUJIAN_ONNXRUNTIME_LIB 指向 AppDir 内的模型和共享库。 |
| Windows x64 | [build.ps1](../../apps/windows/qt/scripts/build.ps1)获取 1.22.0 官方 ZIP，[deploy.ps1](../../apps/windows/qt/scripts/deploy.ps1)将模型放至 models/macbert4csc，onnxruntime.dll 和 onnxruntime_providers_shared.dll 放至便携包根。 |
| HarmonyOS arm64 | [运行库构建记录](../../third_party/onnxruntime/harmony/BUILDINFO.txt)固定 ORT 1.26.0 源提交、Native SDK 26.0.0.105 和 Clang 15.0.4。补丁处理 SONAME、编译告警、线程亲和与 BF16/NEON FP16。构建时从固定 Git 提交下载 .so，按清单校验大小和 SHA-256 后缓存，缓存命中可离线复用，NAPI 初始化提供路径，Rust 打开模型时动态加载。设备实测以内存、加载和延迟记录为准。 |
| Android（暂停维护） | [Gradle](../../apps/android/app/build.gradle.kts)将模型作为 assets/correction/macbert4csc 随包交付，运行库来自官方 Android AAR 1.22.0。客户端首次使用时将模型准备到私有目录并校验。 |

FP32 权重约 474 MB；既有安装包预算为 1 GB。Android 若采用 Play Asset Delivery，应保留安装后本地可用的资源契约。打包产物的体积与运行时内存需分别衡量。

## 校准与词典

校准器只消费原词/候选的模型输出特征。[离线特征导出](../../crates/sujian-proof/tools/export_features.py)与[训练脚本](../../crates/sujian-proof/tools/train_calibrator.py)使用公开 CSC 数据和构造的匿名人名、小说负样本。运行时只接受通过校准阈值、仍匹配原文且未与保护词条冲突的候选。神经建议以 warning 返回。整词混淆或作者确认的错写走引擎的确定性规则。

拟合、选阈值和最终评估按样本组隔离；同一模板或实体留在同一组。标注位置的 top-1 正确才是正例，错误候选作为负例，无候选计入端到端漏报。阈值在校准集按精确率要求选定，公开留出的测试文本只作最终评估。分组和统计口径见[校准数据说明](../../crates/sujian-proof/tools/calibration/README.md)。

运行时词典保护完整词条和实体。word_freq.txt、person_name.txt、place_name.txt、proper_name.txt、ignored_words.txt 提供相应的保护范围，custom_confusion.txt 提供整词对应。新增保护或匹配规则见[校对引擎](../../crates/sujian-proof/README.md)。模型只提出等长替换；旧 KenLM、Jieba 和 THUOCL 资源不属于当前安装包。
