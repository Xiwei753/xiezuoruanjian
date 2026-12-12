package com.xiwei.sujian.feature.editor.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.editor.presentation.CorrectionResourceFeedbackLevel
import com.xiwei.sujian.feature.editor.presentation.EditorCorrectionResourceState
import com.xiwei.sujian.feature.editor.presentation.EditorViewModel
import com.xiwei.sujian.feature.editor.session.EditorCorrectionIgnoreScope
import com.xiwei.sujian.feature.editor.session.EditorCorrectionScanTrigger
import com.xiwei.sujian.feature.editor.session.EditorCorrectionState
import com.xiwei.sujian.feature.editor.session.EditorCorrectionSuggestion

@Composable
internal fun WritingPaneCorrectionPanel(
    params: WritingPaneEditorContentParams,
    suggestions: List<EditorCorrectionSuggestion>,
    selected: EditorCorrectionSuggestion,
    onSelect: (EditorCorrectionSuggestion) -> Unit,
) {
    CorrectionPanelUi.SuggestionPanel(
        suggestions = suggestions,
        selectedSuggestion = selected,
        onSelect = onSelect,
        actions =
            CorrectionSuggestionActions(
                onReplace = { params.viewModel.acceptCorrectionSuggestion(params.targetId, selected) },
                onIgnoreOnce = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.ONCE,
                    )
                },
                onIgnoreChapter = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.CHAPTER,
                    )
                },
                onAddDictionary = {
                    params.viewModel.addCorrectionDictionaryEntry(params.targetId, selected.original)
                },
                onDisableRule = {
                    params.viewModel.ignoreCorrectionSuggestion(
                        params.targetId,
                        selected,
                        EditorCorrectionIgnoreScope.RULE,
                    )
                },
            ),
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
    )
}

/**
 * 校对资源状态区 — 资源行、管理对话框与导入选择器。
 *
 * 从正文列拆出：授权开关与 picker 状态只服务本区块。
 */
@Composable
internal fun WritingPaneCorrectionResourceArea(params: WritingPaneEditorContentParams) {
    val viewModel = params.viewModel
    val resources by viewModel.correctionResourceState.collectAsStateWithLifecycle()
    var showCorrectionResources by rememberSaveable(params.targetId) { mutableStateOf(false) }
    var authorizedToUseResources by rememberSaveable(params.targetId) { mutableStateOf(false) }
    val modelPicker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            if (uri != null && authorizedToUseResources) viewModel.importCorrectionModel(uri)
        }
    val dictionaryPicker =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            if (uris.isNotEmpty() && authorizedToUseResources) {
                viewModel.importCorrectionDictionaries(uris)
            }
        }
    val correctionProgress =
        params.correctionState.takeIf {
            it.belongsToTarget(
                targetId = params.targetId,
                projectId = params.chapter.projectId,
                chapterId = params.chapter.chapterId,
                sessionId = params.sessionState.sessionId,
            )
        }
    CorrectionPanelUi.StatusRow(
        state = resources,
        correction = correctionProgress,
        onManage = { showCorrectionResources = true },
        onCheckChapter = { viewModel.requestCorrectionChapter(params.targetId) },
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
    )
    if (showCorrectionResources) {
        CorrectionPanelUi.ResourcesDialog(
            state = resources,
            authorized = authorizedToUseResources,
            onAuthorizedChange = { authorizedToUseResources = it },
            onImportModel = { modelPicker.launch(null) },
            onImportDictionaries = { dictionaryPicker.launch(arrayOf("*/*")) },
            onDismiss = { showCorrectionResources = false },
        )
    }
}

/** 校对状态是否属于当前编辑 target/项目/章节/会话。 */
private fun EditorCorrectionState.belongsToTarget(
    targetId: String,
    projectId: String,
    chapterId: String,
    sessionId: ULong?,
): Boolean =
    this.targetId == targetId &&
        this.projectId == projectId &&
        this.chapterId == chapterId &&
        this.sessionId == sessionId

/** 校对建议面板按钮动作 — 聚合 5 个回调，避免长参数列表。 */
internal data class CorrectionSuggestionActions(
    val onReplace: () -> Unit,
    val onIgnoreOnce: () -> Unit,
    val onIgnoreChapter: () -> Unit,
    val onAddDictionary: () -> Unit,
    val onDisableRule: () -> Unit,
)

/**
 * 校对面板 UI — 资源状态、进度、资源对话框与建议面板。
 *
 * 按区块拆成独立私有 Composable 并集中在本对象内：校对 UI 细节按职责归档，
 * WritingPaneRoute 只保留接线与调用，不再继续堆校对面板顶层函数。
 */
internal object CorrectionPanelUi {
    /** 当前正文 target 的校对建议；身份或文本修订不匹配时为空。 */
    fun currentSuggestions(
        correctionState: EditorCorrectionState,
        targetId: String,
        projectId: String,
        chapterId: String,
        sessionId: ULong?,
        textRevision: Long,
    ): List<EditorCorrectionSuggestion> {
        val sameTarget = correctionState.belongsToTarget(targetId, projectId, chapterId, sessionId)
        return if (sameTarget && correctionState.textRevision == textRevision) {
            correctionState.suggestions
        } else {
            emptyList()
        }
    }

    @Composable
    fun StatusRow(
        state: EditorCorrectionResourceState,
        correction: EditorCorrectionState?,
        onManage: () -> Unit,
        onCheckChapter: () -> Unit,
        modifier: Modifier = Modifier,
    ) {
        Card(modifier = modifier) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        StatusLines(state = state, correction = correction)
                    }
                    TextButton(onClick = onManage, enabled = !state.preparing) {
                        Text(stringResource(R.string.editor_correction_resource_manage))
                    }
                    Button(
                        onClick = onCheckChapter,
                        enabled = state.bundledLexiconAvailable && !state.preparing,
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_check_chapter))
                    }
                }
                state.feedback?.let { feedback ->
                    Text(
                        text = feedback.message,
                        style = MaterialTheme.typography.bodySmall,
                        color = correctionResourceFeedbackColor(feedback.level),
                    )
                }
            }
        }
    }

    /** 资源状态行文本 — 模型、词典与章节进度。 */
    @Composable
    fun StatusLines(
        state: EditorCorrectionResourceState,
        correction: EditorCorrectionState?,
    ) {
        Text(
            text = stringResource(R.string.editor_correction_resource_title),
            style = MaterialTheme.typography.labelLarge,
        )
        Text(
            text = modelStatus(state),
            style = MaterialTheme.typography.bodySmall,
        )
        Text(
            text =
                if (state.bundledLexiconAvailable) {
                    stringResource(R.string.editor_correction_resource_bundled_ready)
                } else {
                    stringResource(R.string.editor_correction_resource_bundled_unavailable)
                },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text =
                stringResource(
                    R.string.editor_correction_resource_dictionary_count,
                    state.dictionaryFiles.size,
                ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (correction != null) {
            ProgressLines(correction)
        }
    }

    /** 模型配置状态文案 — 从状态行拆出以降低嵌套层级。 */
    @Composable
    fun modelStatus(state: EditorCorrectionResourceState): String {
        val modelName = state.activeModelDisplayName
        return when {
            state.modelConfigured && !state.modelFileAvailable ->
                stringResource(R.string.editor_correction_resource_model_unavailable)
            state.modelFileAvailable && modelName != null ->
                stringResource(R.string.editor_correction_resource_model_configured, modelName)
            state.modelFileAvailable ->
                stringResource(R.string.editor_correction_resource_model_configured_unknown)
            else -> stringResource(R.string.editor_correction_resource_missing_model)
        }
    }

    /**
     * Issue #1064：面板进度 — Core 的 checked_ranges 覆盖比例即已校对/待校对进度，
     * 另显示正在检查、待检查改动或最近一次检查的时间与来源。
     */
    @Composable
    fun ProgressLines(state: EditorCorrectionState) {
        if (state.totalByteCount > 0) {
            val checkedPercent =
                ((state.checkedByteCount.toLong() * 100L) / state.totalByteCount.toLong())
                    .toInt()
                    .coerceIn(0, 100)
            LinearProgressIndicator(
                progress = checkedPercent / 100f,
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
            )
            Text(
                text =
                    stringResource(
                        R.string.editor_correction_progress,
                        checkedPercent,
                        100 - checkedPercent,
                    ),
                style = MaterialTheme.typography.bodySmall,
            )
            val status =
                when {
                    state.scanInProgress -> stringResource(R.string.editor_correction_status_scanning)
                    state.lastScanCompletedAtMillis != null -> lastScanStatus(state)
                    state.hasPendingScanWork -> stringResource(R.string.editor_correction_status_pending)
                    else -> stringResource(R.string.editor_correction_status_not_checked)
                }
            Text(
                text = status,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            Text(
                text = stringResource(R.string.editor_correction_status_not_checked),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    @Composable
    fun lastScanStatus(state: EditorCorrectionState): String {
        val completedAt =
            state.lastScanCompletedAtMillis
                ?: return stringResource(R.string.editor_correction_status_not_checked)
        val formatted =
            remember(completedAt) {
                java.text.DateFormat.getTimeInstance(java.text.DateFormat.SHORT)
                    .format(java.util.Date(completedAt))
            }
        return when (state.lastScanTrigger) {
            EditorCorrectionScanTrigger.MANUAL ->
                stringResource(R.string.editor_correction_status_last_manual, formatted)
            EditorCorrectionScanTrigger.PERIODIC ->
                stringResource(R.string.editor_correction_status_last_periodic, formatted)
            null -> stringResource(R.string.editor_correction_status_not_checked)
        }
    }

    @Composable
    fun ResourcesDialog(
        state: EditorCorrectionResourceState,
        authorized: Boolean,
        onAuthorizedChange: (Boolean) -> Unit,
        onImportModel: () -> Unit,
        onImportDictionaries: () -> Unit,
        onDismiss: () -> Unit,
    ) {
        AlertDialog(
            onDismissRequest = { if (!state.preparing) onDismiss() },
            title = { Text(stringResource(R.string.editor_correction_resource_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.editor_correction_resource_license_help))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Checkbox(checked = authorized, onCheckedChange = onAuthorizedChange)
                        Text(
                            text = stringResource(R.string.editor_correction_resource_authorization),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    Text(
                        text = stringResource(R.string.editor_correction_resource_dictionary_help),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    TextButton(
                        onClick = onImportModel,
                        enabled = authorized && !state.preparing,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_import_model))
                    }
                    TextButton(
                        onClick = onImportDictionaries,
                        enabled = authorized && !state.preparing,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.editor_correction_resource_import_dictionaries))
                    }
                    if (state.preparing) {
                        Text(
                            text = stringResource(R.string.editor_correction_resource_preparing),
                            color = MaterialTheme.colorScheme.primary,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    state.feedback?.let { feedback ->
                        Text(
                            text = feedback.message,
                            color = correctionResourceFeedbackColor(feedback.level),
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = onDismiss, enabled = !state.preparing) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }

    @Composable
    fun correctionResourceFeedbackColor(level: CorrectionResourceFeedbackLevel) =
        when (level) {
            CorrectionResourceFeedbackLevel.Success -> MaterialTheme.colorScheme.primary
            CorrectionResourceFeedbackLevel.Warning -> MaterialTheme.colorScheme.tertiary
            CorrectionResourceFeedbackLevel.Error -> MaterialTheme.colorScheme.error
        }

    @Composable
    fun SuggestionPanel(
        suggestions: List<EditorCorrectionSuggestion>,
        selectedSuggestion: EditorCorrectionSuggestion,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
        actions: CorrectionSuggestionActions,
        modifier: Modifier = Modifier,
    ) {
        Card(modifier = modifier) {
            Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                Text(
                    text = stringResource(R.string.editor_correction_suggestions),
                    style = MaterialTheme.typography.labelLarge,
                )
                SuggestionChips(
                    suggestions = suggestions,
                    selectedSuggestion = selectedSuggestion,
                    onSelect = onSelect,
                )
                SuggestionDetail(
                    selectedSuggestion = selectedSuggestion,
                    actions = actions,
                )
            }
        }
    }

    /** 建议切换 chips — 横向滚动，选中态决定容器/文字颜色。 */
    @Composable
    fun SuggestionChips(
        suggestions: List<EditorCorrectionSuggestion>,
        selectedSuggestion: EditorCorrectionSuggestion,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
    ) {
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
        ) {
            suggestions.forEach { suggestion ->
                SuggestionChip(
                    suggestion = suggestion,
                    isSelected = suggestion == selectedSuggestion,
                    onSelect = onSelect,
                )
            }
        }
    }

    @Composable
    fun SuggestionChip(
        suggestion: EditorCorrectionSuggestion,
        isSelected: Boolean,
        onSelect: (EditorCorrectionSuggestion) -> Unit,
    ) {
        Surface(
            modifier =
                Modifier
                    .padding(end = 6.dp, top = 6.dp, bottom = 4.dp)
                    .clickable { onSelect(suggestion) },
            shape = MaterialTheme.shapes.small,
            color =
                if (isSelected) {
                    MaterialTheme.colorScheme.secondaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceVariant
                },
        ) {
            Text(
                text = "${suggestion.original} → ${suggestion.replacement}",
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                style = MaterialTheme.typography.labelMedium,
                color =
                    if (isSelected) {
                        MaterialTheme.colorScheme.onSecondaryContainer
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
            )
        }
    }

    /** 选中建议详情与操作按钮。 */
    @Composable
    fun SuggestionDetail(
        selectedSuggestion: EditorCorrectionSuggestion,
        actions: CorrectionSuggestionActions,
    ) {
        Text(
            text = "${selectedSuggestion.original} → ${selectedSuggestion.replacement}",
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            text =
                stringResource(
                    R.string.editor_correction_reason,
                    localizedCorrectionSource(selectedSuggestion.source),
                    localizedCorrectionRule(selectedSuggestion.ruleId),
                ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SeverityBadge(selectedSuggestion.severity)
        Spacer(modifier = Modifier.height(2.dp))
        Row(modifier = Modifier.horizontalScroll(rememberScrollState())) {
            TextButton(onClick = actions.onReplace) {
                Text(stringResource(R.string.editor_correction_replace))
            }
            TextButton(onClick = actions.onIgnoreOnce) {
                Text(stringResource(R.string.editor_correction_ignore_once))
            }
            TextButton(onClick = actions.onIgnoreChapter) {
                Text(stringResource(R.string.editor_correction_ignore_chapter))
            }
        }
        Row(modifier = Modifier.horizontalScroll(rememberScrollState())) {
            TextButton(onClick = actions.onAddDictionary) {
                Text(stringResource(R.string.editor_correction_add_dictionary))
            }
            TextButton(onClick = actions.onDisableRule) {
                Text(stringResource(R.string.editor_correction_disable_rule))
            }
        }
    }

    @Composable
    fun SeverityBadge(severity: String) {
        val (containerColor, contentColor) =
            when (severity) {
                "error" ->
                    MaterialTheme.colorScheme.errorContainer to
                        MaterialTheme.colorScheme.onErrorContainer
                "warning" ->
                    MaterialTheme.colorScheme.tertiaryContainer to
                        MaterialTheme.colorScheme.onTertiaryContainer
                "hint" ->
                    MaterialTheme.colorScheme.secondaryContainer to
                        MaterialTheme.colorScheme.onSecondaryContainer
                else ->
                    MaterialTheme.colorScheme.surfaceVariant to
                        MaterialTheme.colorScheme.onSurfaceVariant
            }
        Surface(shape = MaterialTheme.shapes.small, color = containerColor) {
            Text(
                text = localizedCorrectionSeverity(severity),
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                color = contentColor,
                style = MaterialTheme.typography.labelSmall,
            )
        }
    }

    @Composable
    fun localizedCorrectionSource(source: String): String =
        when (source) {
            "confusion_word" -> stringResource(R.string.editor_correction_source_confusion_word)
            "proper_name" -> stringResource(R.string.editor_correction_source_proper_name)
            "neural_csc" -> stringResource(R.string.editor_correction_source_neural_csc)
            "rule" -> stringResource(R.string.editor_correction_source_rule)
            else -> if (source.isBlank()) stringResource(R.string.editor_correction_unknown) else source
        }

    @Composable
    fun localizedCorrectionRule(ruleId: String): String =
        when (ruleId) {
            "confusion.custom" -> stringResource(R.string.editor_correction_rule_confusion_custom)
            "proper.similarity" -> stringResource(R.string.editor_correction_rule_proper_similarity)
            "neural.macbert4csc" -> stringResource(R.string.editor_correction_rule_neural_macbert4csc)
            "punctuation.repeated" -> stringResource(R.string.editor_correction_rule_punctuation_repeated)
            "character.repeated" -> stringResource(R.string.editor_correction_rule_character_repeated)
            "fixed.should" -> stringResource(R.string.editor_correction_rule_fixed_should)
            "fixed.already" -> stringResource(R.string.editor_correction_rule_fixed_already)
            "particle.dei.urgent" -> stringResource(R.string.editor_correction_rule_particle_dei_urgent)
            "particle.dei.run" -> stringResource(R.string.editor_correction_rule_particle_dei_run)
            "particle.dei.slow" -> stringResource(R.string.editor_correction_rule_particle_dei_slow)
            else -> if (ruleId.isBlank()) stringResource(R.string.editor_correction_unknown) else ruleId
        }

    @Composable
    fun localizedCorrectionSeverity(severity: String): String =
        when (severity) {
            "error" -> stringResource(R.string.editor_correction_severity_error)
            "warning" -> stringResource(R.string.editor_correction_severity_warning)
            "hint" -> stringResource(R.string.editor_correction_severity_hint)
            else -> if (severity.isBlank()) stringResource(R.string.editor_correction_unknown) else severity
        }
}

@Composable
internal fun WritingPaneCorrectionHintCollector(
    viewModel: EditorViewModel,
    context: android.content.Context,
) {
    LaunchedEffect(viewModel, context) {
        viewModel.correctionHintEvents.collect { message ->
            android.widget.Toast.makeText(context, message, android.widget.Toast.LENGTH_SHORT).show()
        }
    }
}
