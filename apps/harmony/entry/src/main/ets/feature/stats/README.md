# 写作统计页面

全年日历只在宽屏总览查询；折叠或打开时段详情时仅刷新该视图需要的统计。切回宽屏总览时补取当前年份，不重拉 Explorer。

[StatsScreen](ui/StatsScreen.ets) 分别请求 Explorer 时段快照、单年日历热力图和选定区间涉及的年份。[NativeStatsBridge](../../corebridge/native/NativeStatsBridge.ets) 在读之前调用 `StatsWriteBarrierRegistry.awaitCurrentWrites`，把屏障开始时已注册队列的写入等到完成；失败返回 `STATS_WRITE_PENDING`。查询工作由 Node-API 线程池执行。Explorer 和日历各自带请求序号，快速换时段或年份时只应用最新响应。 时段热力图重试只加载当前视口缺失的年份，保留已成功读取的日期。

日期范围传入 Core，日数、贡献与统计值使用返回的 DTO。[紧凑视图](ui/CompactStatsContent.ets)、[宽屏视图](ui/wide/WideStatisticsPage.ets)、[趋势图](ui/WritingStatsTrendChart.ets) 和 [日历热力图](ui/WritingStatsCalendarHeatmap.ets) 负责排版与交互。扩展指标时从 [StatsDtos](../../corebridge/dto/StatsDtos.ets) 和 [Core 统计](../../../../../../../../core/writer_core/src/writing_stats/README.md) 对照字段；选日期沿用 `UIContext.showDatePickerDialog`。 结束日期早于开始日期时只提示，不提交或替换当前时段。[API 矩阵](../../platform/API_MATRIX.md)
