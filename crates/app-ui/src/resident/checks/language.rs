use super::*;
use gpui::Focusable;
use settings::key;
use synra_host::{Language, Locale};

async fn applied(main: Main, mode: Locale, cx: &mut AsyncApp) -> Result<()> {
    until(cx, "language preference", |cx| {
        main.read_with(cx, |v, cx| {
            let Source::Live(_, slot) = &v.source else {
                return false;
            };
            let host = slot.get().unwrap();
            v.language.saving.is_none()
                && !v.language.failed
                && host.locale() == mode
                && host.language() == mode.resolve(Language::Chinese)
                && crate::language::language(cx) == host.language()
        })
    })
    .await
}

pub(super) fn capture(main: Main, name: &str, cx: &mut AsyncApp) -> Result<()> {
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    AnyWindowHandle::from(main)
        .update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??
        .save(std::path::Path::new(&directory).join(name))?;
    Ok(())
}

pub(super) async fn keyboard(main: Main, cx: &mut AsyncApp) -> Result<()> {
    applied(main, Locale::System, cx).await?;
    main.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    // Walk past the three section buttons, then the theme and language choices.
    for _ in 0..9 {
        key(main, "tab", cx)?;
    }
    key(main, "enter", cx)?;
    applied(main, Locale::Fixed(Language::English), cx).await?;
    let original = main.update(cx, |_, w, _| {
        let size = w.viewport_size();
        w.resize(gpui::size(gpui::px(860.), gpui::px(620.)));
        size
    })?;
    until(cx, "narrow settings", |cx| {
        main.update(cx, |_, w, _| w.viewport_size().width <= gpui::px(864.))
    })
    .await?;
    capture(main, "settings-en.png", cx)?;
    super::system::exercise(main, cx).await?;
    super::publishers::exercise(main, cx).await?;
    super::updates::exercise(main, cx).await?;
    super::installed::exercise(main, cx).await?;
    main.update(cx, |v, w, cx| v.open_diagnostics(w, cx))?;
    capture(main, "diagnostics-en.png", cx)?;
    main.update(cx, |_, w, _| w.resize(original))?;
    key(main, "escape", cx)?;
    main.update(cx, |v, _, cx| {
        v.choose_locale(Locale::Fixed(Language::Chinese), cx)
    })?;
    applied(main, Locale::Fixed(Language::Chinese), cx).await?;
    settings::activate(main, 2, cx)?;
    capture(main, "publishers-zh.png", cx)?;
    key(main, "escape", cx)
}

pub(super) async fn draft(main: Main, cx: &mut AsyncApp) -> Result<()> {
    let epoch = main.read_with(cx, |v, _| v.live.snapshot.as_ref().unwrap().epoch)?;
    for mode in [Locale::Fixed(Language::English), Locale::System] {
        main.update(cx, |v, _, cx| v.choose_locale(mode, cx))?;
        applied(main, mode, cx).await?;
        ensure!(main.update(cx, |v, w, cx| {
            let editor = v.settings.editor.as_ref().unwrap();
            editor.field.focus_handle(cx).is_focused(w)
                && editor.field.read(cx).draft() == Some("保留草稿")
                && v.live.snapshot.as_ref().unwrap().epoch == epoch
        })?);
    }
    println!("OK: language keyboard switch, diagnostics, draft, focus and epoch");
    Ok(())
}
