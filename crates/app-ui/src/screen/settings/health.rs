use super::*;

pub(super) fn health(ui: &Palette, snapshot: &Snapshot, lang: synra_host::Language) -> Div {
    let library = &snapshot.plugins;
    let receiving = snapshot
        .transfers
        .iter()
        .filter(|row| row.status.active())
        .count();
    let plugins = if library.error.is_some() {
        ui.status(
            lang.text("插件列表读取失败", "Could not load plugins"),
            Tone::Warning,
        )
    } else if !library.ready {
        ui.status(lang.text("插件加载中", "Loading plugins"), Tone::Neutral)
    } else {
        let active = library
            .installed
            .iter()
            .filter(|plugin| plugin.active)
            .count();
        let failed = library
            .installed
            .iter()
            .filter(|plugin| plugin.failure.is_some())
            .count();
        if failed == 0 {
            ui.status(
                crate::localized!(
                    lang,
                    "运行中 {active} / {} 个插件",
                    "Plugins · {active} of {} active",
                    library.installed.len()
                ),
                Tone::Neutral,
            )
        } else {
            ui.status(
                crate::localized!(
                    lang,
                    "{active} 个运行中  ·  {failed} 个插件异常",
                    "Plugins · {active} active, {failed} failed"
                ),
                Tone::Warning,
            )
        }
    };
    let devices = if snapshot.devices_unavailable() {
        ui.status(
            lang.text("设备读取失败", "Devices unavailable"),
            Tone::Warning,
        )
    } else {
        ui.status(
            crate::localized!(lang, "已配对 {} 台", "Paired · {}", snapshot.paired_count),
            Tone::Neutral,
        )
    };
    row()
        .gap(px(10.))
        .child(devices)
        .child(ui.status(
            crate::localized!(lang, "接收任务 {receiving} 项", "Receiving · {receiving}"),
            Tone::Neutral,
        ))
        .child(plugins)
}
