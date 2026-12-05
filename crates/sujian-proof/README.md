# 离线中文校对引擎

这个 crate 中的 proof 指 proofreading。它接收 UTF-8 文本，输出原文上的拼写建议。逐字创作证明、写作事件、检查点和回放包由 [Core writing_stats](../../core/writer_core/src/writing_stats/README.md)定义。

| 阶段 | 代码与边界 |
| --- | --- |
| 构造 | [CorrectionEngine](src/lib.rs)可持有共享的 NeuralPredictor、不可变 Lexicon 和规则，也可只启用规则。模型、词库与扫描请求调度由 [Core correction](../../core/writer_core/src/correction/README.md)管理。 |
| 文本与词表 | [BertTokenizer](src/tokenizer.rs)从随包 tokenizer 配置读取词表、normalizer 与 WordPiece 参数，旧资源可从 vocab.txt 读取。分词保留输入字节位置，窗口内的特殊 token 没有原文位置。 |
| 推理 | [ProofreadingModel](src/neural.rs)从本地模型目录建立 ONNX Session，通过 Mutex 串行访问可变 Session。长文本分成重叠窗口，结果按原始字节位置合并。会话限制 CPU 线程数与自旋，实际驻留内存及延迟取决于设备。 |
| 候选 | [Corrector::suggest](src/corrector.rs)组合作者确认的错写、[混淆词匹配](src/confusion.rs)、显式规则和可选神经候选。[后处理](src/postprocess.rs)核实原字符、保护范围和校准阈值，过滤重叠/失效的建议。 |
| 输出 | [CorrectionDiagnostic](src/diagnostic.rs)使用 UTF-8 半开区间，带原文、替换、来源、规则和严重度。神经路径对每个汉字最多给出一个等长替换。调用者处理 CorrectionError，是否应用建议由 Core 的编辑流程决定。 |

新增确定性词条走 [Lexicon](src/lexicon.rs) 和 [RuleSet](src/rules.rs)。更新候选算法时一起核对运行时筛选和[离线校准数据说明](tools/calibration/README.md)。打包、模型哈希、运行库版本和许可证集中在[模型资产](../../packaging/correction/README.md)。

[Cargo.toml](Cargo.toml) 固定 ort 的预发布版本并启用 load-dynamic；[锁文件](../../Cargo.lock)中为 2.0.0-rc.10。词串匹配使用 aho-corasick 1.1.4。上游 Session API 与模型资源版本需要分别核对。[ort Session](https://docs.rs/ort/2.0.0-rc.10/ort/session/struct.Session.html) · [AhoCorasick](https://docs.rs/aho-corasick/1.1.4/aho_corasick/struct.AhoCorasick.html)
