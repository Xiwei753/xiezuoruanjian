# 共享桌面 QML

[main.qml](main.qml) 是两端同一个 Kirigami 根窗口，负责域对象接线和页面装配。[AppController.qml](AppController.qml)、[ProjectController.qml](ProjectController.qml) 等控制器协调页面操作；业务由启动时注入的[后端](../src/backend/README.md)处理。目录内文件保持平铺，下面按用户操作查找入口。

| 功能 | 页面、控制器与公共组件 |
| --- | --- |
| 工作台、作品与导航 | [CreativeHub](CreativeHub.qml)、[ProjectHomePage](ProjectHomePage.qml)、ProjectCard、CreateProjectDialog；[EmptyWorkspace](EmptyWorkspace.qml) 选择目录后使用后端的 QUrl 本地路径转换。DesktopTopBar、GlobalTopActions、DesktopLayoutState 连接窗口操作与布局。 |
| 正文、章节、校对 | [WritingWorkspace](WritingWorkspace.qml)、WritingTreeController、WritingChapterNavigation、[EditorController](EditorController.qml)、[EditorViewport](EditorViewport.qml)、EditorContextMenu、CorrectionPanel、[ChapterFindBar](ChapterFindBar.qml)、WritingStatusBar；正文 Item 与 IME 见[编辑器](../src/sujian_editor_item/README.md)。 |
| 星图、标注与搜索 | [StarMapWorkspace](StarMapWorkspace.qml) 装配工具栏、图书库和树；StarMapCanvas、StarMapActiveScene、StarMapInputRouter 分管镜头、场景和手势。TagsPanel、AnnotationLinkPicker、GlobalSearchOverlay 服务标签、链接与搜索。[视口及渲染实现](../src/starmap_view/README.md) |
| 统计、创作证明与同步 | [StatsPreviewPage](StatsPreviewPage.qml)、StatsCalendarHeatmap、StatsPeriodCard、StatsRecordPanel、ProofReplayDialog、StarMapProofReplayDialog；[SyncPage](SyncPage.qml)、SyncConflictPanel、SyncMessageKeys 对接领域状态和冲突操作。 |
| AI 与设置 | [AiToolPanel](AiToolPanel.qml)、AiConversationView、AgentCliPicker；SettingsDialog、[KdeSettingsPage](KdeSettingsPage.qml)、ActionRegistryPage。平台协议见[会话运行时](../src/agent_runtime/README.md)。 |
| 通用设计组件 | DesignTokens、MotionTokens、MotionDialog、MotionDisclosure、MotionMenu、MotionToolButton、PaneFoldButton、SectionHeader、StatusPill 等。宽屏布局参考保存在 [docs/ui/reference](../../../docs/ui/reference/widescreen/README.md)。 |

作品和星图封面共用 [HubCoverShelf](HubCoverShelf.qml) ：单击或 Enter 打开，Ctrl 加点切换选中，Shift 加点选择一段，键盘也可用空格选择。Delete 或右键菜单发起删除，确认前保留原数据。多选或单选封面时，引用关系浮层按作品/星图引用展示直接引用与回链，命中的相邻封面同步描边。

[同步历史](SyncPage.qml) 将远端发布失败、本地回执未确认或取消显示为整轮未完成，业务数据组的计数仍按报告原样显示。

普通界面文本使用主题 Label，星图画布和测量探针保留显式标注的原生 Text 以保持排版一致。表单复用 Qt Quick Controls 与 Kirigami Addons FormCard，色彩、图标和间距从 Kirigami.Theme、Icon、Units 获取；圆角优先用 `Kirigami.Units.cornerRadius`，应用自绘的界面过渡时长统一从 [MotionTokens](MotionTokens.qml) 取固定值并由设置页「界面动画」开关归零，不跟随系统动画倍率；KDE 控件样式自带的淡入（普通 Dialog/Menu/Popup、ComboBox 下拉等）仍随系统，不在该开关范围内。行列排版使用 QtQuick.Layouts；展开等局部变化使用 Behavior/NumberAnimation。列表优先绑定相关角色或带 NOTIFY 的属性，避免单项变化使整页重新解析数据；高频指针由已有 Pointer Handler 路由，星图批量几何交给 QSG 图层。[Kirigami](https://api.kde.org/kirigami-index.html) · [Qt Quick 性能](https://doc.qt.io/qt-6.10/qtquick-performance.html)

目录选择使用 QtQuick.Dialogs 的 `FolderDialog.selectedFolder`；该组件从 Qt 6.3 可用，仓库要求的 6.10 已具备。新增顶层页面进入 [Linux QRC](../src/main.rs)，Windows 的 [generate_qrc_resources](../../windows/qt/build.rs) 自动收录本目录非测试顶层 QML/JS。[Qt 6.10 FolderDialog](https://doc.qt.io/qt-6.10/qml-qtquick-dialogs-folderdialog.html)

[写作目录](WritingChapterNavigation.qml) 调整卷或卷内章节顺序失败时保留原顺序，由窗口用本地化错误键提示原因。卷的右键菜单首项新建章节，章节菜单首项回放，也可从「超链接」添加、打开或移除该章链接。选择器复用全库可链接对象搜索，可混选作品、章节、登记名称或星图节点等目标，不改写正文；菜单不为不适用的操作留空行。

[引用关系浮层](ReferenceOverlay.qml) 在选中可引用对象时同时列出它引用的对象和引用它的对象；当前视图可定位的章节文字、星图节点/子图、封面和素材行会同步描边。星图节点/子图同时按共享素材与画布实例查询，作品、章节、登记名称和素材库条目复用同一查询；引线只是界面提示，不写入星图连线，点条目可跳转。旧[星图回链](StarMapBacklinkOverlay.qml) 仍保留为仅入向来源组件。

[链接选择器](AnnotationLinkPicker.qml) 对仅有 nodeId 的搜索命中保存「所属图 + 节点实例 ID」，打开时直接定位该画布实例；明确提供 assetId 的命中仍可指向共享素材。链接整张星图时保留目标图自身的作品归属，独立图保持全局。

[同步冲突面板](SyncConflictPanel.qml) 区分空正文、缺少预览、读取失败和远端删除；操作失败保留当前冲突，界面只显示可读提示，不展示内部诊断。

[Qt 设置页](KdeSettingsPage.qml) 仅在用户编辑数值时写回该项；关闭只提交待保存改动，不把显示精度或旧的控件值写回。首行缩进允许为零。设置写入失败时保留待保存状态；切换工作区会等保存成功，关闭后可重新打开重试。

[全局搜索](GlobalSearchOverlay.qml) 每次打开默认搜「全部」，可按「星图」「节点」「标题」「设置」「正文」筛选。星图包含图名和图内对象，节点仅搜星图节点，标题包含作品、卷、章节和星图的名称。关键词或筛选变化时清空旧结果与分页游标，忽略迟到的回执；切换筛选保留关键词并立即重新查询。取消搜索回到原控件，打开结果由目标页决定焦点。

章内查找读取当前编辑器的未保存正文，用 UTF-8 范围展示字面匹配，并在切章后关闭；替换使用与校对共用的单处替换命令或 Core 批量替换事务。

一键排版的结果与原文相同时，继续保留当前会话和撤销记录。

在左侧目录右键章节名或从同一行的「⋯」菜单[回放整章](ProofReplayDialog.qml)，不会切换当前打开的章节。时间线随章节；每步显示来源设备和发生时间，「本步设备名称」可设置随工作区同步的别名。导出使用本步的证明记录。读帧失败时暂停并保留上一个显示成功的画面；Core 明确返回无记录时清空旧画面并显示空态。逐笔绘制期间暂停会保留当前位置及当前墨迹，继续时从冻结处接着画（最后一步也一样）。单步编辑较长时只对开头一段字形播放笔迹（前 `MAX_ACTIVE` 个字形），其余字符随换行后的正文静态显示，整步仍会回放，不再因为超过 8 个字就丢弃。仅有检查点时没有可播放的事件。自动向前时允许 Core 短时复用已检查的磁盘视图；打开或手动定位重新检查。

[星图创作记录](StarMapProofReplayDialog.qml)使用同一根星图在各设备上的创作时间轴，每步注明原设备，并自动切到该步实际编辑的画布。进度条支持方向键逐事件移动。手动查看当前历史帧可达的子图或返回上层时保留时间位置。设备级证明链和导出不变。读帧失败时暂停并保留最后成功的帧，用户可手动继续。历史帧的跨图连线落在当前图路径的第一个入口；回放直接读取 Core 路径枚举的 ID 字段。切换活动画布时，退场层直接复用旧画布已经发布的节点排版、几何、连线和预览，不再构建一份可编辑模型。祖先连线投影只在完整入口路径和祖先快照都相同的情况下复用；目录已有对应展开项时只更新路由高亮和定位。

素材抽屉上半区始终为全局素材库。绑定作品的根图在下方显示作品素材库；独立图只显示活动画布中真正登记为素材的节点与子图引用，普通画布内容不进入该列表。点击引用在当前层定位；只投影已经加载的画布，不从上一次选中的作品推断归属。

[素材库列表](StarMapLibraryPanel.qml)单击选择，双击或回车打开定位；Ctrl 单独增减，Shift 在当前库可见的素材之间连续选择，方向键也可配合 Shift。折叠隐藏的条目移出选区；切换作品作用域或工作区清空旧选区并关闭旧素材右键菜单。Delete 键和菜单都先确认删除，危险文案使用主题负面色，普通选中仍用主题高亮。删除素材只撤销库归属，节点/星图本体与画布引用保持共享，可再次登记恢复原归属。删除按项回到事件循环，结束后统一刷新两个库。选中素材时，引用关系浮层按库作用域查询节点素材/星图的直接关系，并在当前可见的行旁描边对端。

校对建议菜单可按当前作品或本机所有作品忽略相同规则与原文；「管理忽略项」从 Core 读取两个范围，恢复后下次校对重新提示。忽略规则变更前发出的校对回执不再覆盖当前建议；旧任务收尾后只补读现有缓存。界面只展示原文，不展示内部规则编号。

[星图路径测试](../tests/issue801_comment5900350140_starmap_path_resolve.rs) 用合成星图验证多级路径和失效入口。[手势测试](../tests/qml/tst_starmap_connect_gesture.qml) 通过 QtTest 按下、拖动和长按连线，逐步核对入口路径、对象类型、ID 和语义路径；不同实例中的同 ID 节点不互相命中。源码守卫只核对唯一输入入口和桥接边界，不要求保留旧函数名或已移除的动画。

星图点标签和点线共用同一关系选区；关系选中显示完整标签并提高标签层级。节点或入口选中时，当前画布所有出入边及其可见标签使用强调色；只读投影仍不可编辑。

星图新建普通节点只填写名称与可选正文，不自动附加标签或模板；标签继续由独立标签入口管理，左栏只在已展开的目录中同时有多种节点类别时显示类型筛选，只列实际存在的类别；根、子星图和传送门始终保留。星图节点单击在原位展开预览，双击进入编辑。标题、正文及占位文字按各自的节点字号乘当前画布缩放，预览和编辑使用同一套投影字号。章节正文继续使用全局正文字号。卡片从原位置展开而不改变相机，超出可用空间的长正文在卡片内纵向滚动。

[写作底栏](WritingStatusBar.qml)左侧「本次平均」按应用打开后的总用时计算，包含休息和切到其他窗口的时间，统计当前工作区内本次输入；统计页仍按历史数据展示。底栏进度按当前作品显示今日输入字数和每日目标。点击进度可编辑本作品目标（默认 2,000 字）；取消或切换作品不提交，保存失败时保留输入供重试。 右侧「本章」在打开、重载或格式化后直接统计已载入的正文，输入后防抖刷新；设置保存守卫仍保护草稿，字数展示不依赖保存成功。

[写作统计页](StatsPreviewPage.qml)在完成构造且可见时请求一次快照，隐藏的写作侧栏不提前查询。统计页保留最近成功的总览；热力图、纪录和逐日明细只使用与展开时段（包括自选日期）相同的快照。

[桌面布局](DesktopLayoutState.qml)的首次折叠记录也沿用未修改栏的页面默认，写作页右工具面板默认收起，保存后重开仍保持。窗口尺寸首次按屏幕可用区的 70% 打开，之后把用户调整后的尺寸写回本地 DesktopSettings 并在下次启动恢复。

诊断导出反馈将归档路径和错误原因当作纯文本显示，保留路径中的标点。

[工作台路由](AppController.qml)切换工作区时清除原作品和星图身份，随后搜索等动作只使用新工作区上下文。

星图画布 Del 只处理当前画布的节点选区，文字编辑保留自己的 Delete。删除提交与工作区事件合并为一次图和目录刷新，缺失共享本体的实例仍能删除。

写作时速从应用打开后首笔已验证输入开始计时，切页与休息均计入。统计页使用本机已记录的会话时长，旧版本未记录的时长不补算；作品字数与前台写作时长的统计口径不变。

外观设置通过 [HanddrawnThemeSettings](HanddrawnThemeSettings.qml) 导入、预览、启停和恢复设备本地的手绘资源包。预览可显式播放、停止并回到静态轮廓；[HanddrawnCanvas](HanddrawnCanvas.qml) 在实际全局搜索图标和作品／星图新建封面复用该轮廓。资源 ID 缺失、未开启或首帧尚未就绪时，保留原主题图标。

手绘搜索及新建图标共享 HanddrawnPlayback 控制器：实际图标显示时根据外观的动画开关启动单次笔迹播放；未提供动态笔迹或关闭动画时直接显示最终帧。

[外观门禁](../../../scripts/check_ui_tokens.sh) 使用 Qt 6 qmllint 的 JSON 结果判断语法和 required 绑定；用 QMLLINT 指定工具，必要时以 QMLLINT_IMPORT_PATH 补充模块搜索路径。外部模块未解析时仍需完整 Qt 构建核对。

「设置 → 外观 → 正文字体」统一选择系统默认、内置楷体/宋体/黑体、系统已安装的字体，或导入手写 TTF。选择只保存在当前设备；正文与回放共用该选项。

导入正文字体后，编辑区与回放都先用导入字体，缺字优先使用随包的[霞鹜文楷轻便版](fonts/README.md)，仍无字形才交给 Qt 的系统回退。未导入的默认字体保持不变；笔迹动画只读导入字体的 SJHW 表。覆盖原文件后再次导入同一路径，正文和回放会立即改用新版，无需重启。

星图 Canvas 的活动场景共用工作区事件偏移。首次读取图快照前先记录 Core 返回的完整行位置，后续只消费增量，父子场景切换不重放旧历程。节点卡片的标题和正文分别使用固定参数的真实 Qt 排版探针；同一排版批次内相同文本共享测量结果，跨批次按节点文本沿用已有精确尺寸。

星图拖动预览复用原生连线图层的端点分批，让关联边的旧位置透明；指针每步只更新关联边的临时折线与标签。取消恢复原几何；松手后后台写入正式坐标并完成全量路由，界面保留当前位置的临时预览，收到 Core 回执后才替换正式几何和命中缓存。关窗等待后台保存结果，不丢已提交的手势。
