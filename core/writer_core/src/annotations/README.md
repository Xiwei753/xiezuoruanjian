# 标签、文字锚点和链接

[model.rs](model.rs) 定义 `Tag`、`TagBinding`、`NamedEntry`、`TextAnchor` 和 `ObjectLink`。共享 [ObjectRef](../object_ref.rs) 表达对象种类、作用域、画布实例与路由；标签归属和它所绑定的对象各有身份。命名条目及别名的文本自动匹配使用 [matcher.rs](matcher.rs)，真实锚点的区间变换见 [ranges.rs](ranges.rs)。

[AnnotationStore](store.rs) 在显式 project_root 或全局 app_data_root 下按 `annotations/{tags,bindings,entries,anchors,links}/<id>.json` 保存记录。业务写从 [annotation_ops.rs](../api/service/annotation_ops.rs) 进入，在工作区写锁内提交并更新路径/搜索投影。正文快照相关的锚点应随同一章节事务准备和发布，避免正文回滚后留下失效偏移。

五类记录各自作为同步对象：作品记录走作品目标，全局记录走 App Global 组；其他 `annotations/` 文件不进入同步。HarmonyOS 附近设备同步同样按独立记录交换，同一路径两端都修改时保留本地并记录对端冲突副本。[同步范围](../sync/README.md)

星图跳转 Link 的持久所有者也是本仓库；[link_repository.rs](../starmap/store/link_repository.rs) 将其投影成当前画布的 Link 集合及索引。Qt 将用户选定的数据根作为 app_data_root，并把其下的 projects 目录作为 projects_root；HarmonyOS 在应用内数据根下采用相同布局。因此当前两端的作品注解与画布 Link 位于同一作品目录。Core API 允许单独注入 projects_root，而画布 Link 适配器仍固定使用 app_data_root/projects；只有调用方传入不同的作品根时，这两个入口才会出现路径差异。跨画布语义及删除保护见[星图契约](../starmap/README.md)。

`NamedEntry` 可设置 canonical_name、aliases 及自动链接开关。自动匹配采用原文字节区间，取最左起点、同起点最长名，同长度同文本可保留多个候选供选择；手工锚点覆盖的范围优先。编辑后的锚点依照事务返回的局部 byte ranges 变换，旧文本全部消失时按锚点规则处理。[匹配规则](matcher.rs) · [区间映射](ranges.rs)


双向引用查询 `list_reference_neighbors` 以一组被选中的对象引用为输入，合并每个对象的出向链接目标和入向回链来源；同一对端只返回一行并标记方向与链接 ID，标题仍按当前磁盘对象即时解析。指向纯画布导航路由的链接没有稳定对象引用，不进入该结果。
