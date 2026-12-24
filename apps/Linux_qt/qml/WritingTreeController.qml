// =============================================================================
// WritingTreeController.qml — 写作树控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 逻辑控制器）
// 职责：将 flat tree 数组转换为层级列表，供 WorkspaceTree 渲染
// 约束：
//   - 纯数据转换，不包含 UI 渲染
//   - 不直接操作文件系统或 Core 层
//   - 输出 items 数组供 WorkspaceTree 绑定
// =============================================================================

import QtQuick

QtObject {
    id: controller

    property var tree: []
    property string projectId: ""
    property var items: []

    function rebuild() {
        var next = [];
        if (!tree || !projectId) {
            items = next;
            return;
        }

        // 扁平树按项目/分卷/章节各扫一遍线性分组，避免原先按分卷逐章
        // 双重扫描的 O(卷 × 章节) 开销。
        var project = null;
        var volumes = [];
        var chaptersByVolume = {};
        for (var i = 0; i < tree.length; i++) {
            var node = tree[i];
            if (!node) continue;
            if (node.type === "project") {
                if (project === null && node.id === projectId) project = node;
            } else if (node.type === "volume") {
                if (node.projectId === projectId) volumes.push(node);
            } else if (node.type === "chapter") {
                if (node.projectId !== projectId) continue;
                var volumeKey = String(node.volumeId);
                var bucket = chaptersByVolume[volumeKey];
                if (!bucket) {
                    bucket = [];
                    chaptersByVolume[volumeKey] = bucket;
                }
                bucket.push(node);
            }
        }
        if (project === null) {
            items = next;
            return;
        }
        next.push(normalize(project, project.id, ""));
        for (var v = 0; v < volumes.length; v++) {
            var volume = volumes[v];
            next.push(normalize(volume, volume.projectId, volume.id));
            var chapters = chaptersByVolume[String(volume.id)] || [];
            for (var c = 0; c < chapters.length; c++) {
                var chapter = chapters[c];
                next.push(normalize(chapter, chapter.projectId, chapter.volumeId));
            }
        }
        items = next;
    }

    function normalize(item, projectIdValue, volumeIdValue) {
        return {
            id: item.id || "",
            type: item.type || "",
            title: item.title || "",
            projectId: projectIdValue || "",
            volumeId: volumeIdValue || ""
        };
    }

    onTreeChanged: rebuild()
    onProjectIdChanged: rebuild()
}
