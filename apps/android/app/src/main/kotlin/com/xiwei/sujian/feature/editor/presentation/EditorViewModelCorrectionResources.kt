package com.xiwei.sujian.feature.editor.presentation

// ! # 编辑器校对资源（从 EditorViewModel 拆分）
// !
// ! 模型导入、内置模型准备、词典导入与 Core 资源状态刷新；失败只回反馈，
// ! 不阻断编辑。

import android.app.Application
import android.net.Uri
import androidx.lifecycle.viewModelScope
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.editor.data.CorrectionResourceRepository
import com.xiwei.sujian.feature.editor.data.ImportedCorrectionModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

internal fun EditorViewModel.importCorrectionModelFromUri(uri: Uri) {
    if (_correctionResourceState.value.preparing) return
    val viewModel = this
    this.viewModelScope.launch {
        _correctionResourceState.value = _correctionResourceState.value.copy(preparing = true, feedback = null)
        var importedModel: ImportedCorrectionModel? = null
        try {
            val model = withContext(Dispatchers.IO) { correctionResourceRepository.stageModel(uri) }
            importedModel = model
            val result =
                withContext(Dispatchers.IO) {
                    _appServiceBridge?.setCorrectionModelPath(model.file.absolutePath)
                }
            when (result) {
                is com.xiwei.sujian.core.interop.common.BridgeResult.Success -> {
                    withContext(Dispatchers.IO) { correctionResourceRepository.setActiveModel(model) }
                    withContext(Dispatchers.IO) { viewModel.removeReleasedCorrectionModelCopies() }
                    // Issue #1064: model identity changed — only mark the
                    // chapter dirty; the next periodic/manual check revalidates.
                    correctionCoordinator?.markScanPending()
                    viewModel.loadCorrectionResourceState(
                        CorrectionResourceFeedback(
                            CorrectionResourceFeedbackLevel.Success,
                            viewModel.getApplication<Application>().getString(
                                R.string.editor_correction_resource_model_configured_feedback,
                            ),
                        ),
                    )
                }
                is com.xiwei.sujian.core.interop.common.BridgeResult.Error,
                com.xiwei.sujian.core.interop.common.BridgeResult.NotLoaded,
                null,
                -> {
                    withContext(Dispatchers.IO) { correctionResourceRepository.discardModel(model) }
                    viewModel.loadCorrectionResourceState(
                        CorrectionResourceFeedback(
                            CorrectionResourceFeedbackLevel.Error,
                            viewModel.getApplication<Application>().getString(
                                R.string.editor_correction_resource_model_failed,
                            ),
                        ),
                    )
                }
            }
        } catch (_: Exception) {
            importedModel?.let { model ->
                withContext(Dispatchers.IO) { correctionResourceRepository.discardModel(model) }
            }
            viewModel.loadCorrectionResourceState(
                CorrectionResourceFeedback(
                    CorrectionResourceFeedbackLevel.Error,
                    viewModel.getApplication<Application>().getString(R.string.editor_correction_resource_model_failed),
                ),
            )
        }
    }
}

/** Removes superseded model copies only when Core confirms no active or leased reference. */
internal fun EditorViewModel.removeReleasedCorrectionModelCopies() {
    val bridge = _appServiceBridge ?: return
    val activePath =
        correctionResourceRepository.activeModelFile()
            ?.let { runCatching { it.canonicalFile }.getOrNull() ?: it }
    val previousModels =
        correctionResourceRepository.installedModels()
            .filter { file -> activePath == null || runCatching { file.canonicalFile }.getOrNull() != activePath }
    previousModels.forEach { file ->
        val statusResult =
            runCatching { bridge.getCorrectionModelPathStatus(file.absolutePath) }.getOrNull()
        if (statusResult is com.xiwei.sujian.core.interop.common.BridgeResult.Success) {
            runCatching {
                correctionResourceRepository.deleteModelIfCoreReleased(
                    file = file,
                    configured = statusResult.data.configured,
                    inUse = statusResult.data.inUse,
                    deletionEligible = statusResult.data.deletionEligible,
                )
            }
        }
    }
}

internal fun EditorViewModel.importCorrectionDictionariesFromUris(uris: List<Uri>) {
    if (_correctionResourceState.value.preparing || uris.isEmpty()) return
    val viewModel = this
    this.viewModelScope.launch {
        _correctionResourceState.value = _correctionResourceState.value.copy(preparing = true, feedback = null)
        try {
            val result = withContext(Dispatchers.IO) { correctionResourceRepository.importDictionaries(uris) }
            val feedback =
                when {
                    result.importedFiles.isEmpty() ->
                        CorrectionResourceFeedback(
                            CorrectionResourceFeedbackLevel.Warning,
                            viewModel.getApplication<Application>().getString(
                                R.string.editor_correction_resource_dictionary_unsupported,
                            ),
                        )
                    result.unsupportedFiles.isNotEmpty() ->
                        CorrectionResourceFeedback(
                            CorrectionResourceFeedbackLevel.Warning,
                            viewModel.getApplication<Application>().getString(
                                R.string.editor_correction_resource_dictionary_partial,
                                result.importedFiles.distinct().size,
                                result.unsupportedFiles.size,
                            ),
                        )
                    else ->
                        CorrectionResourceFeedback(
                            CorrectionResourceFeedbackLevel.Success,
                            viewModel.getApplication<Application>().getString(
                                R.string.editor_correction_resource_dictionary_imported,
                            ),
                        )
                }
            if (result.importedFiles.isNotEmpty()) {
                // Issue #1064: dictionary resources changed the scanner
                // fingerprint — mark dirty and wait for the periodic round.
                correctionCoordinator?.markScanPending()
            }
            viewModel.loadCorrectionResourceState(feedback)
        } catch (_: Exception) {
            viewModel.loadCorrectionResourceState(
                CorrectionResourceFeedback(
                    CorrectionResourceFeedbackLevel.Error,
                    viewModel.getApplication<Application>().getString(
                        R.string.editor_correction_resource_dictionary_failed,
                    ),
                ),
            )
        }
    }
}

/**
 * #985：启动时准备内置 MacBERT4CSC ONNX 资源包 — 随 APK 打包的模型在首次
 * 使用时复制到应用私有目录（只复制一次），再交给 Core 作为离线纠错模型。
 *
 * 用户自行导入且完整的模型目录始终优先；旧版 `.klm` 配置视为待迁移，
 * 自动切换到内置 ONNX 资源。任何一步失败都静默跳过，Core 继续使用固定
 * 规则纠错，不阻断编辑。
 */
internal suspend fun EditorViewModel.ensureBundledCorrectionModel() {
    val active = correctionResourceRepository.activeModelFile()
    if (active.isCompleteCorrectionModelDirectory()) return
    val model =
        try {
            withContext(Dispatchers.IO) { correctionResourceRepository.ensureBundledModel() }
        } catch (_: Exception) {
            return
        }
    val result =
        withContext(Dispatchers.IO) {
            runCatching { _appServiceBridge?.setCorrectionModelPath(model.absolutePath) }.getOrNull()
        }
    if (result !is com.xiwei.sujian.core.interop.common.BridgeResult.Success) {
        // 内置模型交给 Core 失败时不写任何应用状态：Core 继续用规则纠错。
        return
    }
    withContext(Dispatchers.IO) {
        correctionResourceRepository.setActiveModel(
            ImportedCorrectionModel(
                file = model,
                displayName = getApplication<Application>().getString(R.string.editor_correction_model_builtin),
                contentHash = "",
                createdByImport = false,
            ),
        )
    }
}

private fun File?.isCompleteCorrectionModelDirectory(): Boolean {
    val directory = this ?: return false
    val requiredFiles =
        listOf(
            CorrectionResourceRepository.MODEL_FILE_NAME,
            CorrectionResourceRepository.VOCAB_FILE_NAME,
            CorrectionResourceRepository.TOKENIZER_FILE_NAME,
        )
    return requiredFiles.all { fileName -> File(directory, fileName).isFile }
}

internal suspend fun EditorViewModel.loadCorrectionResourceState(feedback: CorrectionResourceFeedback? = null) {
    val files = withContext(Dispatchers.IO) { correctionResourceRepository.currentFiles() }
    val coreStatus =
        withContext(Dispatchers.IO) {
            when (val result = _appServiceBridge?.getCorrectionResourceStatus()) {
                is com.xiwei.sujian.core.interop.common.BridgeResult.Success -> result.data
                else -> null
            }
        }
    _correctionResourceState.value =
        EditorCorrectionResourceState(
            activeModelDisplayName = files.activeModelDisplayName,
            modelConfigured = coreStatus?.modelConfigured ?: files.activeModelDisplayName != null,
            modelFileAvailable = coreStatus?.modelFileAvailable ?: files.activeModelDisplayName != null,
            bundledLexiconAvailable = coreStatus?.bundledLexiconAvailable ?: false,
            dictionaryFiles = coreStatus?.installedDictionaryFiles ?: files.dictionaryFiles,
            feedback = feedback,
        )
}
