package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.app.WriterAppServiceHolder

/**
 * Typed Android boundary for the Core annotation API.
 *
 * 具体分组操作作为扩展函数放在同包 `Annotation*Bridge.kt` 中，避免单个
 * 桥接类堆到 20+ 个方法；调用方仍按 `bridge.listTags(...)` 使用。
 */
class AnnotationBridge internal constructor(
    internal val holder: WriterAppServiceHolder,
)
