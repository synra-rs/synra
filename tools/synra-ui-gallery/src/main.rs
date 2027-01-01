//! Development-only control comparison using synthetic data and no live Host.
#[cfg(feature = "capture")]
mod capture;
mod controls;
mod gallery;
mod layout;
mod scenario;
#[cfg(test)]
mod tests;

use gallery::Gallery;
use gpui::{AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size};

const IMPLEMENTATION: &str = if cfg!(feature = "base") {
    "gpui-base"
} else {
    "Synra UI"
};

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            #[cfg(feature = "base")]
            gpui_base::init(cx);

            #[cfg(feature = "capture")]
            let capture = std::env::var_os("SYNRA_GALLERY_CAPTURE");
            let options = WindowOptions {
                #[cfg(feature = "capture")]
                show: capture.is_none(),
                #[cfg(feature = "capture")]
                focus: capture.is_none(),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1060.), px(720.)),
                    cx,
                ))),
                window_min_size: Some(size(px(600.), px(540.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("Synra UI Gallery · {IMPLEMENTATION}").into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            cx.spawn(async move |cx| {
                #[cfg(feature = "capture")]
                let gallery = std::rc::Rc::new(std::cell::OnceCell::new());
                #[cfg(feature = "capture")]
                let opened = gallery.clone();
                let window = cx
                    .open_window(options, move |w, cx| {
                        let content = cx.new(|cx| Gallery::new(w, cx));
                        #[cfg(feature = "capture")]
                        {
                            let _ = opened.set(content.clone());
                        }
                        #[cfg(feature = "base")]
                        let content = cx.new(|cx| gpui_base::Root::new(content, w, cx));
                        content
                    })
                    .await
                    .expect("open gallery");
                #[cfg(feature = "capture")]
                if let Some(dir) = capture {
                    capture::run(
                        window.into(),
                        gallery.get().unwrap().clone(),
                        std::path::Path::new(&dir),
                        cx,
                    )
                    .await
                    .expect("capture gallery");
                    cx.update(|cx| cx.quit());
                    return;
                }
                let _ = window;
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}
