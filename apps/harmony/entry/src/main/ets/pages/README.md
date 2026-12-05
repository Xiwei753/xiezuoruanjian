# 根页面

[main_pages.json](../../resources/base/profile/main_pages.json) 注册 `pages/Index`。[Index.ets](Index.ets) 是带 `@Entry` 的 ArkUI 宿主，按窗口尺寸铺满 `Column` 并创建 `AppNavigation`。[EntryAbility](../entryability/README.md) 在普通启动和接续恢复时都装载这个入口。作品、编辑器、统计等目的页通过[应用导航](../app/README.md)注册；导航栈与路由参数由该层持有。
