//! Adapters are per profile. A loopback test never inherits an OS handler.
use super::{Handler, Network, ReviewAction};

#[derive(Default)]
pub(super) struct Handlers {
    clipboard: Option<Handler>,
    browser: Option<Handler>,
}

impl Handlers {
    pub(super) fn new(network: Network) -> Self {
        #[cfg(windows)]
        if network != Network::Loopback {
            use std::sync::Arc;
            return Self {
                clipboard: Some(Arc::new(|text| {
                    clipboard_win::set_clipboard_string(text).is_ok()
                })),
                browser: Some(Arc::new(open_link)),
            };
        }
        #[cfg(not(windows))]
        let _ = network;
        Self::default()
    }

    pub(super) fn get(&self, action: ReviewAction) -> Option<&Handler> {
        match action {
            ReviewAction::WriteClipboard => self.clipboard.as_ref(),
            ReviewAction::OpenUrl => self.browser.as_ref(),
        }
    }

    #[cfg(any(test, feature = "test-peer"))]
    pub(super) fn record(&mut self, action: ReviewAction, handler: Handler) {
        match action {
            ReviewAction::WriteClipboard => self.clipboard = Some(handler),
            ReviewAction::OpenUrl => self.browser = Some(handler),
        }
    }
}

#[cfg(windows)]
fn open_link(link: &str) -> bool {
    use winsafe::{self as w, co};
    // Shell extensions can require an STA. Do not change the shared worker's apartment.
    std::thread::scope(|scope| {
        let result = std::thread::Builder::new()
            .name("synra-link".into())
            .spawn_scoped(scope, || {
                let Ok(_apartment) = w::CoInitializeEx(co::COINIT::APARTMENTTHREADED) else {
                    return false;
                };
                w::ShellExecuteEx(&w::SHELLEXECUTEINFO {
                    verb: Some("open"),
                    file: link,
                    mask: co::SEE_MASK::NOASYNC | co::SEE_MASK::FLAG_NO_UI,
                    show: co::SW::SHOW,
                    ..Default::default()
                })
                .is_ok()
            });
        result.is_ok_and(|worker| worker.join().unwrap_or(false))
    })
}

#[test]
fn isolated_profiles_have_no_native_effects() {
    let handlers = Handlers::new(Network::Loopback);
    assert!(handlers.get(ReviewAction::WriteClipboard).is_none());
    assert!(handlers.get(ReviewAction::OpenUrl).is_none());
}
