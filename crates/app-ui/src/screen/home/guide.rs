use super::*;
use crate::model::home::Guide;

impl Workspace {
    pub(super) fn guidance(
        &self,
        snapshot: &Snapshot,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let guide = &self.home_model.guide;
        let (title, hint, action) = match guide {
            Guide::Connect => (
                lang.text("连接你的第一台设备", "Connect your first device"),
                lang.text("在同一局域网内打开 Synra，核对两台设备上的配对码。", "Open Synra on the same network and compare the pairing codes."),
                Some(lang.text("发现设备", "Find devices")),
            ),
            Guide::Install => (
                lang.text("添加第一款插件", "Add your first plugin"),
                lang.text("设备已配对。你可以安装本地插件包，或从已配置的来源发现插件。", "Your devices are paired. Choose a local package or browse a configured source."),
                Some(lang.text("添加插件", "Add plugins")),
            ),
            Guide::Review(_) => (
                lang.text("检查插件权限", "Review plugin access"),
                lang.text("核对插件来源和所需权限，再决定是否允许运行。", "Check the source and requested access before allowing this plugin to run."),
                Some(lang.text("查看详情", "Details")),
            ),
            Guide::Pending => (
                lang.text("有多个插件等待授权", "Plugins need approval"),
                lang.text("在待授权列表中逐项审核插件权限。", "Review each plugin in the pending list."),
                Some(lang.text("查看待授权", "Review pending")),
            ),
            Guide::Manage => (
                lang.text("检查插件状态", "Check plugin status"),
                lang.text("在插件页查看安装、授权和启用状态。", "Check installation, permissions and activation on the Plugins page."),
                Some(lang.text("管理插件", "Manage plugins")),
            ),
            Guide::Offline => (
                lang.text("未发现已配对设备", "Paired devices are out of range"),
                lang.text("请在另一台设备上打开 Synra，并检查局域网连接。", "Open Synra on the other device and check your local network."),
                Some(lang.text("查看设备", "View devices")),
            ),
            Guide::PluginError => (
                lang.text("无法读取插件", "Plugins unavailable"),
                lang.text("仍可管理设备、配对和接收附件。", "Device management, pairing and file reception remain available."),
                Some(lang.text("重试", "Retry")),
            ),
            Guide::DeviceError => (
                lang.text("无法读取设备", "Devices unavailable"),
                lang.text("请检查资料目录是否可访问。", "Check access to the profile directory."),
                Some(lang.text("重试", "Retry")),
            ),
            Guide::Ready | Guide::Waiting => (
                lang.text("暂无接收任务", "No incoming transfers"),
                lang.text("收到附件请求后，你可以在这里核对来源并决定是否接收。", "When someone sends a file, you can check the sender and decide whether to accept."),
                None,
            ),
        };
        let heading = if let Guide::Review(key) = guide
            && let Some(p) = snapshot.plugins.installed.iter().find(|p| p.key == *key)
        {
            format!("{title} · {}", p.title)
        } else {
            title.to_owned()
        };
        let button = action.map(|label| {
            let expected = guide.clone();
            ui.button(
                "home-next",
                label,
                if compact {
                    ButtonStyle::Quiet
                } else {
                    ButtonStyle::Primary
                },
            )
            .flex_none()
            .on_click(cx.listener(move |this, _, w, cx| this.home_step(&expected, w, cx)))
        });
        if compact {
            return row()
                .flex_none()
                .gap(px(12.))
                .child(art::Icon::Plugins.draw(20., ui.lilac))
                .child(
                    ui.note("guide-heading", heading)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .children(button);
        }
        let icon = match guide {
            Guide::Connect | Guide::Offline | Guide::DeviceError => art::Icon::Connect,
            Guide::Ready | Guide::Waiting => art::Icon::Folder,
            _ => art::Icon::Plugins,
        };
        row()
            .when(self.layout.compact, |el| {
                el.flex_col().items_start().flex_none()
            })
            .gap(px(16.))
            .p(px(20.))
            .bg(rgb(ui.raised))
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(ui.line))
            .when(!self.layout.short, |el| el.child(icon.tile(ui)))
            .child(
                column()
                    .min_w_0()
                    .when_else(
                        self.layout.compact,
                        |el| el.w_full().flex_none(),
                        |el| el.flex_1(),
                    )
                    .gap(px(6.))
                    .child(
                        ui.readable("guide-heading", heading)
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(19.)),
                    )
                    .child(ui.note("guide-hint", hint).text_size(px(14.))),
            )
            .children(button)
    }
}
