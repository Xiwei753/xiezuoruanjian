# 鸿蒙星图渲染改造
- 交互与坐标：参照 [D3 Zoom](https://d3js.org/d3-zoom)，单指平移和双指缩放更新同一相机，命中使用相同矩阵的逆变换。手势接管不复用上次偏移。
- 渲染：按华为 [RenderNode](https://developer.huawei.com/consumer/cn/doc/HarmonyOS-references/js-apis-arkui-rendernode/) 与[原生排版](https://developer.huawei.com/consumer/en/doc/HarmonyOS-Guides/complex-text-arkts/) 拆开内容和镜头。节点尺寸、线路和排版跟着内容版本变；拖动与缩放只动绘制层。父子保留各自画面，圆形遮罩与镜头同轨。坐标内部统一 vp，仅进原生绘制、RenderService 位移时转成 px。
- 大图后续参考 [tldraw 的视口裁剪](https://tldraw.dev/sdk-features/culling)：先量小图和大图，再按世界坐标裁剪，不在每帧重排所有文字。
- 正式入口：节点卡片、正文预览、关系线和标签由保留层绘制；相机移动不重录静态内容。连线拖到空白处时仍由临时画层显示悬空线。ArkUI 的透明热区和子图入口继续处理手势、无障碍及菜单，Core 路由和保存不变。
- 子图概览：用正式布局的节点中心和边路径绘制点线，无箭头；预览点径和线宽以子图视口单位计算，避免局部适配把线宽压到不可见。
- 验收从正式星图入口进入：图层切换、显示、选中、平移、缩放和编辑分别检查。写入测试使用合成图，不改用户作品。原「绘制对照」入口已移除。
