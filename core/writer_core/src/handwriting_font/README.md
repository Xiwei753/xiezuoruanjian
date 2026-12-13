# 动态手写字体

[SJHW v1 格式](https://github.com/Xiwei753/sujian_handmade/blob/main/tools/compiler/SJHW.md)由手作仓定义。内核从独立 sfnt 定位 `head` 和 `SJHW`，检查表和索引范围，并按 Unicode scalar 惰性读取、缓存字形。平台将实例保留到切换字体，用原生字形的基线和像素字号把 font units 映射到屏幕。

`Glyph::outline_at` 接受原始相对毫秒，返回 Y 向上、支持非零环绕填充的轮廓。它遵循采样和笔间停顿；完成播放后，平台画回原生字体。空缺或无法读取的动态字形直接使用静态排版。模块不改动文档、历史、选区或输入法。

跨仓验收：在手作仓用 `build_font.py --dynamic` 生成含 0、1 的样本后，将路径填入环境变量 `SUJIAN_SJHW_SAMPLE`，执行 `cargo test --locked -p writer_core --test handwriting_interop -- --ignored`。

章节回放在相邻、可校验的单笔编辑帧上提供可选的 `inkEdit` 展示提示。插入从笔迹时间轴起点播放，删除保留原排版并从终点倒放，结束才换成删除后的完整正文。超过平台单次墨迹上限的长编辑同样作为一整块步骤记录：提示保留整段原文与起始偏移，平台只对开头一段字形播放笔迹（Qt 前 32 个字形，鸿蒙前 8 个字形），其余字符在换行后的正文里静态显示。该提示使用既有插删原文和偏移，不增加证明记录字段，也不更改已导出的证明。
