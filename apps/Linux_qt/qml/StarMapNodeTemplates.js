.pragma library

// The persisted node kind is the filter key; localized labels never become IDs.
function options() {
    return [
        { kind: "Note", label: qsTranslate("StarMapNodeTemplates", "空白节点") },
        { kind: "Character", label: qsTranslate("StarMapNodeTemplates", "人物") },
        { kind: "Organization", label: qsTranslate("StarMapNodeTemplates", "势力") },
        { kind: "Location", label: qsTranslate("StarMapNodeTemplates", "地点") },
        { kind: "Event", label: qsTranslate("StarMapNodeTemplates", "事件") },
        { kind: "Item", label: qsTranslate("StarMapNodeTemplates", "物品") },
        { kind: "Concept", label: qsTranslate("StarMapNodeTemplates", "设定") },
        { kind: "Plot", label: qsTranslate("StarMapNodeTemplates", "剧情") },
        { kind: "Foreshadowing", label: qsTranslate("StarMapNodeTemplates", "伏笔") },
        { kind: "Theme", label: qsTranslate("StarMapNodeTemplates", "主题") },
        { kind: "Timeline", label: qsTranslate("StarMapNodeTemplates", "时间线") },
        { kind: "Chapter", label: qsTranslate("StarMapNodeTemplates", "章节") },
        { kind: "Custom", label: qsTranslate("StarMapNodeTemplates", "自定义") }
    ]
}

function availableOptions(rows, kinds) {
    const present = new Set()
    for (const row of rows) {
        if (row.rowKind === "node" && row.nodeKind)
            present.add(row.nodeKind)
    }
    const available = kinds.filter(option => present.has(option.kind))
    return available.length > 1 ? available : []
}

function filterRows(rows, kind) {
    return kind ? rows.filter(row => row.rowKind !== "node" || row.nodeKind === kind) : rows
}
