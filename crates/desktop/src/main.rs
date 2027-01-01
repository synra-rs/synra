#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "smoke")),
    windows_subsystem = "windows"
)]

fn main() -> anyhow::Result<()> {
    let result = synra_app_ui::run_desktop(gpui_platform::application);
    #[cfg(all(windows, not(debug_assertions), not(feature = "smoke")))]
    if let Err(error) = &result {
        use winsafe::{HWND, co::MB, prelude::Handle};
        let _ = HWND::NULL.MessageBox(&format!("{error:#}"), "Synra", MB::ICONERROR);
    }
    result
}

// Only the platform executable links the resources used by the window and tray.
#[cfg(all(windows, test))]
#[test]
fn tray_loads_the_window_icon_without_explorer() {
    tray_icon::Icon::from_resource(1, None)
        .expect("Synra icon group 1 must be linked into the application");
}
