# Qt 原生桥与星图渲染

[mod.rs](mod.rs) 汇集 Rust 中通过 C++ 调用的 Qt/KF6 功能。Linux 的 [kde_color_scheme.rs](kde_color_scheme.rs) 调 [kde_color_scheme_bridge.cpp](kde_color_scheme_bridge.cpp) 的 `sujian_kde_color_scheme_apply`；桥在已有 QApplication 上通过 `KColorSchemeManager` 应用系统、浅色或深色方案，将失败返回调用端。[KF6 KColorScheme](https://api.kde.org/kcolorscheme-index.html)

[starmap_edge_layer.rs](starmap_edge_layer.rs) 合批普通/选中边，[starmap_object_layer.rs](starmap_object_layer.rs) 合批卡片、描边和圆壳，[starmap_grid_item.rs](starmap_grid_item.rs) 绘制背景点阵。GUI 侧接收布局和相机属性并请求 `update()`；各 Item 在场景图同步回调复用或更新 `QSGGeometryNode`、变换与材质。自定义材质加载[预编译着色器](shaders/)。两个图层的诊断快照分别拆在 [starmap_edge_layer/diagnostics.rs](starmap_edge_layer/diagnostics.rs)、[starmap_object_layer/diagnostics.rs](starmap_object_layer/diagnostics.rs)，C++ 材质与着色器在各自的 [starmap_edge_layer/shaders.rs](starmap_edge_layer/shaders.rs)、[starmap_object_layer/shaders.rs](starmap_object_layer/shaders.rs)，对象批次顶点在 [starmap_object_layer/geometry.rs](starmap_object_layer/geometry.rs)；父文件保留 QML 属性与 `update_paint_node()`。圆形穿越的子项裁剪见 [starmap_circle_clip.rs](starmap_circle_clip.rs)。添加渲染内容时沿用现有图层、几何与材质的失效范围。[Qt 官方自定义几何示例](https://doc.qt.io/qt-6.10/qtquick-scenegraph-customgeometry-example.html) · [Qt 星图显示链](../starmap_view/README.md)

Windows 的构建脚本镜像这些 Rust Quick Item；同名配色入口由 [windows_appearance.cpp](../../../windows/qt/src/windows_overrides/windows_appearance.cpp) 实现，另采集实际 Qt Quick 图形后端。窗口、焦点及 IME 的其他调用分布在 [platform](../platform/README.md) 和 [editor/input](../editor/README.md)。

星图边层将普通边与高亮边分别合批。选边匹配边 ID；选节点或入口匹配任一可见端点 ID。线和箭头共用几何批次，改变选区不重新求路由。
