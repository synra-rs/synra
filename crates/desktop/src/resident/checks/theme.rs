//! Exercise profile-backed changes without changing Windows appearance.
use super::*;
use gpui::{Focusable, WindowAppearance};
use synra_host::Theme;
use synra_ui::palette::Appearance;

async fn choose(main: Main, mode: Theme, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |view, _, cx| view.choose_theme(mode, cx))?;
    until(cx, "theme persisted", |cx| {
        main.read_with(cx, |v, _| v.theme.saving.is_none())
    })
    .await?;
    ensure!(main.read_with(cx, |v, _| v.theme.error.is_none())?);
    Ok(())
}

fn capture(main: Main, expected: Appearance, file: &str, cx: &mut AsyncApp) -> Result<()> {
    let frame = AnyWindowHandle::from(main).update(cx, |_, w, cx| {
        ensure!(cx.try_global::<Appearance>() == Some(&expected));
        w.draw(cx).clear(cx);
        let frame = w.render_to_image()?;
        let rgb = synra_ui::palette::current(cx).screen.to_be_bytes();
        ensure!(
            frame.pixels().filter(|p| p.0[..3] == rgb[1..]).count() > 5000,
            "screen background didn't change for {expected:?}"
        );
        Ok::<_, anyhow::Error>(frame)
    })??;
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    frame.save(std::path::Path::new(&directory).join(file))?;
    Ok(())
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    let system = main.update(cx, |_, w, _| w.appearance())?;
    let epoch = main.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().epoch)?;
    capture(main, Appearance::Dark, "settings-dark.png", cx)?;
    choose(main, Theme::Light, cx).await?;
    main.update(cx, |view, _, cx| {
        view.system_theme_changed(WindowAppearance::Dark, cx)
    })?;
    capture(main, Appearance::Light, "settings-light.png", cx)?;
    choose(main, Theme::System, cx).await?;
    capture(main, Appearance::Dark, "system-dark.png", cx)?;
    main.update(cx, |view, _, cx| {
        view.system_theme_changed(WindowAppearance::VibrantLight, cx)
    })?;
    capture(main, Appearance::Light, "system-light.png", cx)?;
    main.update(cx, |view, _, cx| view.system_theme_changed(system, cx))?;
    choose(main, Theme::Dark, cx).await?;
    ensure!(main.update(cx, |v, w, cx| {
        let editor = v.settings.editor.as_ref().unwrap();
        editor.field.focus_handle(cx).is_focused(w)
            && editor.field.read(cx).draft() == Some("保留草稿")
            && v.live.snapshot.as_ref().unwrap().epoch == epoch
    })?);
    println!("OK: theme, light and dark pixels, simulated system changes, draft and focus");
    Ok(())
}
