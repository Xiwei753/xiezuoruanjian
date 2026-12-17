# 跨作品搜索

星图对象预检仅按类型和实例 ID 调用 Core；存在或读取出错按原逻辑导航，明确不存在时留在搜索页，整图由目的页加载。

[SearchController](presentation/SearchController.ets) 管理关键字、`SearchContext`、结果与游标。输入可去抖或立即提交，`requestPage` 使用全范围 `globalSearchPage(query, "all", limit, cursor, context)`。Core 决定排序与下一页游标；新请求递增的 `requestSerial` 和页面释放标志用于丢弃晚到结果。下一页失败保留已有条目和游标，可从页脚重试。设置结果复用本端设置定位表过滤；即使一页全被过滤，只要有下一页游标就保留加载更多入口。

[SearchScreen](ui/SearchScreen.ets) 呈现状态与结果；打开目标前可以用 `targetExists` 复核目标，再通过导航协调器切换栈。整图查询失败时，仅在完整星图列表确认目标缺失后提示已删除；列表读取失败则交由目的页处理。全局放大镜在窄屏与宽屏均由 [SearchOverlayController](presentation/SearchOverlayController.ets) 将同一内容挂到当前 `UIContext` 的浮层，关闭不切页；窄屏使用带关闭按钮的紧凑搜索面板。设备接续仍支持恢复既有搜索路由。增加结果类型时同步扩展 [SearchDtos](../../corebridge/dto/SearchDtos.ets)、[NativeSearchBridge](../../corebridge/native/NativeSearchBridge.ets) 与目的页参数。[原生对话框与窗口 API](../../platform/API_MATRIX.md)
