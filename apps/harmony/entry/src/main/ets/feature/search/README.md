# 跨作品搜索

[SearchController](presentation/SearchController.ets) 管理关键字、scope、`SearchContext`、结果与游标。输入可去抖或立即提交，`requestPage` 调用 `globalSearchPage(query, scope, limit, cursor, context)`。Core 决定排序与下一页游标；新请求递增的 `requestSerial` 和页面释放标志用于丢弃晚到结果。下一页失败保留已有条目和游标，可从页脚重试。

[SearchScreen](ui/SearchScreen.ets) 呈现状态与结果；打开目标前可以用 `targetExists` 复核目标，再通过导航协调器切换栈。宽屏 [SearchOverlayController](presentation/SearchOverlayController.ets) 将同一页面挂进对应 `UIContext` 的 `ComponentContent`，关闭时释放内容。增加结果类型时同步扩展 [SearchDtos](../../corebridge/dto/SearchDtos.ets)、[NativeSearchBridge](../../corebridge/native/NativeSearchBridge.ets) 与目的页参数。[原生对话框与窗口 API](../../platform/API_MATRIX.md)
