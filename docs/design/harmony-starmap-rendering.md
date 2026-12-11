# 鸿蒙星图渲染改造
- 交互与坐标：参照 [D3 Zoom](https://d3js.org/d3-zoom)，单指平移和双指缩放更新同一相机，命中使用相同矩阵的逆变换。手势接管不复用上次偏移。
- 渲染：按华为 [RenderNode](https://developer.huawei.com/consumer/cn/doc/HarmonyOS-references/js-apis-arkui-rendernode/) 与[原生排版](https://developer.huawei.com/consumer/en/doc/HarmonyOS-Guides/complex-text-arkts/) 拆开内容和镜头。节点尺寸、线路和排版跟着内容版本变；拖动与缩放只动绘制层。父子保留各自画面，圆形遮罩与镜头同轨。坐标内部统一 vp，仅进原生绘制、RenderService 位移时转成 px。
- 大图后续参考 [tldraw 的视口裁剪](https://tldraw.dev/sdk-features/culling)：先量小图和大图，再按世界坐标裁剪，不在每帧重排所有文字。
- 迁移顺序：独立只读对照先配齐平移、文字与父子穿越；随后接共享的选择、编辑、链接和无障碍；达到真机功能与性能验收后才替换鸿蒙正式入口。Core/Qt、作品数据及操作历史不变。
- 本阶段验收：Pocket 2 用同一张六月星图，拖动位移看得见，节点标题、正文预览和现有边标签可见，捏合进退仍能用。记录包含文字的主线程帧和内容重绘计数；无文字原型的数值只作结构验证。
