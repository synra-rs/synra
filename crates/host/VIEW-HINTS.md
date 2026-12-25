# 原生页面的可选布局提示

插件可以在 `runtime.headless.hints` 中为协议 1 的节点指定展示方式。提示不改变 WIT、组件声明或本地事件。未提供提示时沿用原有渲染。旧宿主忽略提示，按原始控件顺序显示，因此每个操作都应有独立、清楚的文字。

```json
"hints": ["view.v1.section:10", "view.v1.action:12,15", "view.v1.feedback:14"]
```

例如让 Column 10 包含标题 Text 11 和操作行 Column 12、15。让 Column 12 包含 Button 13 和 Text 14。交互仍发给 13，14 只用于显示结果。

| 角色 | 节点结构 |
| --- | --- |
| section | Column 的首项为 Text 标题，后面至少一个内容节点。Android 与桌面均提供分组。 |
| device、action、copy、paste、download、upload | Android 的操作行。Column 首项为 Button、RequestFile、SelectFile 或无操作的 Text、Status。第二项为 Text 或 Status 说明。之后可添加 Status 进度或独立的 Button 辅助操作。 |
| feedback | Text 或 Status 的行内结果。 |
| progress | Status 的文本为整数百分比，如 `68%`，范围 0 至 100。Android 操作行内同时显示数值和进度条。 |

节点 ID 来自当前插件自己的视图。每个 ID 最多一个角色，解析数量以协议节点预算为限。未知角色忽略，重复或格式错误的 ID 使页面退回普通渲染，结构不符的节点也退回普通渲染。

提示只影响外观。设备身份、文件选择、接收确认、权限和按钮事件继续由原有宿主路径校验。文件选择器的按钮文案由宿主提供。不要通过插件 ID、事件名或翻译文本判断如何布局。
