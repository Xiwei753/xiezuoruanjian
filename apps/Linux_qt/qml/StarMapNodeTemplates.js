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
        { kind: "Foreshadowing", label: qsTranslate("StarMapNodeTemplates", "伏笔") }
    ]
}

function filterRows(rows, kind) {
    return kind ? rows.filter(row => row.rowKind !== "node" || row.nodeKind === kind) : rows
}
