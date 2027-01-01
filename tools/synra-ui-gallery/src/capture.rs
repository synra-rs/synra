//! Render deterministic frames in a real, hidden Windows GPUI window.
use super::{
    Gallery,
    scenario::{Case, Command},
};
use gpui::{AnyWindowHandle, AsyncApp, Entity, px, size};
use std::path::Path;
use synra_ui::palette::Appearance;

pub async fn run(
    window: AnyWindowHandle,
    gallery: Entity<Gallery>,
    dir: &Path,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (theme, english, width, height) in [
        (Appearance::Dark, false, 1060., 720.),
        (Appearance::Light, true, 600., 540.),
    ] {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        window.update(cx, |_, w, _| w.resize(size(px(width), px(height))))?;
        loop {
            let actual = window.update(cx, |_, w, _| w.viewport_size())?;
            if actual.width > px(width - 45.)
                && actual.width <= px(width + 24.)
                && actual.height > px(height - 80.)
            {
                break;
            }
            anyhow::ensure!(
                std::time::Instant::now() < deadline,
                "invalid viewport {actual:?}"
            );
            cx.background_executor()
                .timer(std::time::Duration::from_millis(16))
                .await;
        }
        for case in Case::ALL {
            let image = window.update(cx, |_, w, cx| {
                cx.set_global(theme);
                gallery.update(cx, |v, cx| {
                    v.reset(case, w, cx);
                    v.english = english;
                });
                w.draw(cx).clear(cx);
                gallery.update(cx, |v, cx| match case {
                    Case::Button => v.execute(Command::Register, w, cx),
                    Case::Select => {
                        v.execute(Command::Toggle, w, cx);
                        v.state.step(false);
                        v.execute(Command::Reorder, w, cx);
                    }
                    Case::Dialog => v.execute(Command::Pair, w, cx),
                    Case::Input => v.execute(Command::Snapshot, w, cx),
                    Case::Mixed => v.execute(Command::Offline, w, cx),
                });
                w.draw(cx).clear(cx);
                w.draw(cx).clear(cx);
                let size = w.viewport_size();
                println!(
                    "{} {theme:?} {:?} dpi_scale={}",
                    case.label(),
                    size,
                    w.scale_factor()
                );
                w.render_to_image()
            })??;
            anyhow::ensure!(image.width() > 500 && image.height() > 400, "empty capture");
            image.save(dir.join(format!("{}-{theme:?}.png", case.label())))?;
        }
    }
    Ok(())
}
