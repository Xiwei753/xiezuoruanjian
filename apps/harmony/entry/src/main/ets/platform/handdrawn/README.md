# 手绘主题资源

[HanddrawnTheme](HanddrawnTheme.ets) 在 Ability 启动时读取设备本地资源槽。原生桥只向 Core 传递私有目录、导入路径和资源 ID；格式验证、安装切换与按时间采样由 Core 处理。普通搜索和新建只在主题状态变化时采样静态轮廓，预览播放选择的单个资源。资源缺失或未启用时保留平台图标。

[HanddrawnCanvas](HanddrawnCanvas.ets) 用 ArkUI Canvas 按原比例绘制动态／静态共用的轮廓，随主题重取前景与强调色，固定色保留透明度。[文件选择器](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/js-apis-file-picker/) 与[文件操作](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/js-apis-file-fs/)只用于导入，不访问作品目录。

实际搜索、新建按钮由 HanddrawnLiveIcon 执行单次播放。显示或开启动画时读取缓存包的逐笔时间帧；切换包、关闭开关或离开组件时取消旧播放。按钮自身的点击区域与原生回退不变。

手绘画布和实际图标组件用 `iconSize` 指定图标边长，以区别于 ArkUI 自带的 `.size()` 布局属性。
