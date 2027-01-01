use super::*;
use gpui::Stateful;
pub(super) fn device_row(
    ui: &Palette,
    device: &DeviceCard,
    selected: bool,
    subtitle: String,
    label: &'static str,
    tone: Tone,
) -> Stateful<Div> {
    let name = device.display_name.clone();
    ui.option_row(
        format!("device-{}", device.device_id),
        format!("{name} · {} · {label}", device.platform),
        selected,
        true,
    )
    .child(art::thumbnail(ui, &device.platform))
    .child(
        column()
            .min_w_0()
            .flex_1()
            .gap(px(3.))
            .child(ui.text(name).truncate().font_weight(FontWeight::MEDIUM))
            .child(ui.caption(subtitle).truncate()),
    )
    .child(ui.status(label, tone))
}
