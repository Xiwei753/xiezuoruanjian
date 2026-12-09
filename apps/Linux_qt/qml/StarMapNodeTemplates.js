.pragma library

// The persisted node kind is the filter key; localized labels never become IDs.
function options() {
    return [
        { kind: "Note", label: qsTranslate("StarMapNodeTemplates", "空白节点"), fields: [] },
        { kind: "Character", label: qsTranslate("StarMapNodeTemplates", "人物"), fields: [
            qsTranslate("StarMapNodeTemplates", "身份"),
            qsTranslate("StarMapNodeTemplates", "外貌"),
            qsTranslate("StarMapNodeTemplates", "性格"),
            qsTranslate("StarMapNodeTemplates", "能力"),
            qsTranslate("StarMapNodeTemplates", "目标"),
            qsTranslate("StarMapNodeTemplates", "重要关系")
        ] },
        { kind: "Organization", label: qsTranslate("StarMapNodeTemplates", "势力"), fields: [
            qsTranslate("StarMapNodeTemplates", "目标"),
            qsTranslate("StarMapNodeTemplates", "领导与成员"),
            qsTranslate("StarMapNodeTemplates", "据点与影响范围"),
            qsTranslate("StarMapNodeTemplates", "资源"),
            qsTranslate("StarMapNodeTemplates", "盟友与对手")
        ] },
        { kind: "Location", label: qsTranslate("StarMapNodeTemplates", "地点"), fields: [
            qsTranslate("StarMapNodeTemplates", "位置"),
            qsTranslate("StarMapNodeTemplates", "环境与外观"),
            qsTranslate("StarMapNodeTemplates", "控制者"),
            qsTranslate("StarMapNodeTemplates", "相关事件")
        ] },
        { kind: "Event", label: qsTranslate("StarMapNodeTemplates", "事件"), fields: [
            qsTranslate("StarMapNodeTemplates", "时间"),
            qsTranslate("StarMapNodeTemplates", "地点"),
            qsTranslate("StarMapNodeTemplates", "参与者"),
            qsTranslate("StarMapNodeTemplates", "起因"),
            qsTranslate("StarMapNodeTemplates", "经过"),
            qsTranslate("StarMapNodeTemplates", "结果与影响")
        ] },
        { kind: "Item", label: qsTranslate("StarMapNodeTemplates", "物品"), fields: [
            qsTranslate("StarMapNodeTemplates", "外观"),
            qsTranslate("StarMapNodeTemplates", "来历"),
            qsTranslate("StarMapNodeTemplates", "持有者"),
            qsTranslate("StarMapNodeTemplates", "用途"),
            qsTranslate("StarMapNodeTemplates", "限制")
        ] },
        { kind: "Concept", label: qsTranslate("StarMapNodeTemplates", "设定"), fields: [
            qsTranslate("StarMapNodeTemplates", "定义"),
            qsTranslate("StarMapNodeTemplates", "规则与限制"),
            qsTranslate("StarMapNodeTemplates", "例外"),
            qsTranslate("StarMapNodeTemplates", "相关人物与事件")
        ] },
        { kind: "Plot", label: qsTranslate("StarMapNodeTemplates", "剧情"), fields: [
            qsTranslate("StarMapNodeTemplates", "起点"),
            qsTranslate("StarMapNodeTemplates", "冲突"),
            qsTranslate("StarMapNodeTemplates", "转折"),
            qsTranslate("StarMapNodeTemplates", "落点")
        ] },
        { kind: "Foreshadowing", label: qsTranslate("StarMapNodeTemplates", "伏笔"), fields: [
            qsTranslate("StarMapNodeTemplates", "埋设位置"),
            qsTranslate("StarMapNodeTemplates", "表面含义"),
            qsTranslate("StarMapNodeTemplates", "真实含义"),
            qsTranslate("StarMapNodeTemplates", "回收时机")
        ] }
    ]
}

function bodyFor(template, values, notes) {
    const sections = template.fields.map(field => {
        const value = String(values[field] || "").trim()
        return field + "：" + (value ? "\n" + value : "")
    })
    if (notes.trim())
        sections.push(notes.trim())
    return sections.join("\n\n")
}

function filterRows(rows, kind) {
    return kind ? rows.filter(row => row.rowKind !== "node" || row.nodeKind === kind) : rows
}
