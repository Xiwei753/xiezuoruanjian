package com.xiwei.sujian.core.interop.annotations

import com.xiwei.sujian.core.interop.common.BridgeResult
import uniffi.writer_core.AnnotationNamedEntryDto

fun AnnotationBridge.createNamedEntry(
    projectId: String,
    canonicalName: String,
    aliases: List<String> = emptyList(),
    confirmedMisspellings: List<String> = emptyList(),
    autoLinkEnabled: Boolean = true,
): BridgeResult<AnnotationNamedEntryDto> =
    holder.wrapResult {
        holder.service.createNamedEntry(
            projectId,
            canonicalName,
            aliases,
            confirmedMisspellings,
            autoLinkEnabled,
        )
    }

fun AnnotationBridge.updateNamedEntry(
    projectId: String,
    entryId: String,
    canonicalName: String,
    aliases: List<String>,
    confirmedMisspellings: List<String>,
    autoLinkEnabled: Boolean,
): BridgeResult<AnnotationNamedEntryDto> =
    holder.wrapResult {
        holder.service.updateNamedEntry(
            projectId,
            entryId,
            canonicalName,
            aliases,
            confirmedMisspellings,
            autoLinkEnabled,
        )
    }

fun AnnotationBridge.deleteNamedEntry(
    projectId: String,
    entryId: String,
): BridgeResult<Boolean> = holder.wrapResult { holder.service.deleteNamedEntry(projectId, entryId) }

fun AnnotationBridge.listNamedEntries(projectId: String): BridgeResult<List<AnnotationNamedEntryDto>> =
    holder.wrapResult { holder.service.listNamedEntries(projectId) }
