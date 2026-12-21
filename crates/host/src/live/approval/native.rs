//! Adapters are per profile. A loopback test never inherits an OS handler.
use super::{Effect, Handler, Network, ReviewAction};
use std::sync::Arc;
use synra_core::plugin_events::ActionOutcome;

pub(super) enum Adapter {
    #[cfg_attr(
        not(any(windows, test, feature = "test-peer")),
        expect(
            dead_code,
            reason = "only Windows and test profiles register action providers"
        )
    )]
    Direct(Handler),
    #[cfg(windows)]
    Keyboard,
    #[cfg(windows)]
    Selection,
    #[cfg(any(test, feature = "test-peer"))]
    Sample(Arc<dyn Fn() -> Option<String> + Send + Sync>),
}

impl Adapter {
    pub(super) fn bind_direct(
        &self,
        text: &str,
        origin: &mut Option<Arc<str>>,
        _copy: bool,
    ) -> Option<Effect> {
        #[cfg(windows)]
        if matches!(self, Self::Selection) {
            return super::selection::bind(origin, true, _copy);
        }
        self.bind(text, origin)
    }

    pub(super) fn bind(&self, _text: &str, _origin: &mut Option<Arc<str>>) -> Option<Effect> {
        match self {
            Self::Direct(handler) => {
                let handler = Arc::clone(handler);
                Some(Effect::Apply(Box::new(move |value| handler(value))))
            }
            #[cfg(windows)]
            Self::Keyboard => super::keyboard::bind(_text),
            #[cfg(windows)]
            Self::Selection => super::selection::bind(_origin, false, false),
            #[cfg(any(test, feature = "test-peer"))]
            Self::Sample(reader) => {
                *_origin = Some("Sample editor".into());
                let reader = Arc::clone(reader);
                Some(Effect::Preview(Box::new(move || reader())))
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Handlers {
    clipboard: Option<Adapter>,
    browser: Option<Adapter>,
    application: Option<Adapter>,
    keyboard: Option<Adapter>,
    pub(super) selection: Option<Adapter>,
}

#[test]
fn paste_reports_the_last_successful_step() {
    for (written, sent, expected) in [
        (false, false, ActionOutcome::Failed),
        (true, false, ActionOutcome::ClipboardOnly),
        (true, true, ActionOutcome::PasteSent),
    ] {
        let adapters = Handlers {
            clipboard: Some(Adapter::Direct(Arc::new(move |_| written))),
            keyboard: Some(Adapter::Direct(Arc::new(move |keys| {
                assert!(written);
                assert_eq!(keys, "Ctrl+V");
                sent
            }))),
            ..Handlers::default()
        };
        let Some(Effect::Paste(run)) = adapters.bind_paste() else {
            panic!()
        };
        assert_eq!(run("test"), expected);
    }
}

impl Handlers {
    pub(super) fn bind_paste(&self) -> Option<Effect> {
        let Effect::Apply(write) = self.clipboard.as_ref()?.bind("", &mut None)? else {
            return None;
        };
        let Effect::Apply(paste) = self.keyboard.as_ref()?.bind("Ctrl+V", &mut None)? else {
            return None;
        };
        #[cfg(windows)]
        if matches!(self.keyboard, Some(Adapter::Keyboard)) {
            return Some(super::keyboard::paste(paste));
        }
        Some(Effect::Paste(Box::new(move |text| {
            if !write(text) {
                ActionOutcome::Failed
            } else if paste("Ctrl+V") {
                ActionOutcome::PasteSent
            } else {
                ActionOutcome::ClipboardOnly
            }
        })))
    }

    pub(super) fn new(network: Network) -> Self {
        #[cfg(windows)]
        if network != Network::Loopback {
            return Self {
                clipboard: Some(Adapter::Direct(Arc::new(|text| {
                    clipboard_win::set_clipboard_string(text).is_ok()
                }))),
                browser: Some(Adapter::Direct(Arc::new(open_link))),
                application: Some(Adapter::Direct(Arc::new(start_application))),
                keyboard: Some(Adapter::Keyboard),
                selection: Some(Adapter::Selection),
            };
        }
        #[cfg(not(windows))]
        let _ = network;
        Self::default()
    }

    pub(super) fn get(&self, action: ReviewAction) -> Option<&Adapter> {
        match action {
            ReviewAction::WriteClipboard => self.clipboard.as_ref(),
            ReviewAction::OpenUrl => self.browser.as_ref(),
            ReviewAction::OpenApplication => self.application.as_ref(),
            ReviewAction::SimulateKeys => self.keyboard.as_ref(),
            ReviewAction::ReadSelection => self.selection.as_ref(),
            ReviewAction::SendSelection => None,
        }
    }

    #[cfg(any(test, feature = "test-peer"))]
    pub(super) fn record(&mut self, action: ReviewAction, handler: Handler) {
        let handler = Adapter::Direct(handler);
        match action {
            ReviewAction::WriteClipboard => self.clipboard = Some(handler),
            ReviewAction::OpenUrl => self.browser = Some(handler),
            ReviewAction::OpenApplication => self.application = Some(handler),
            ReviewAction::SimulateKeys => self.keyboard = Some(handler),
            ReviewAction::ReadSelection | ReviewAction::SendSelection => {
                unreachable!("use the selection fixture")
            }
        }
    }
}

#[cfg(windows)]
fn start_application(path: &str) -> bool {
    use std::process::{Command, Stdio};
    let path = std::path::Path::new(path);
    let Some(directory) = path.parent() else {
        return false;
    };
    // Only the verified local path reaches this adapter. No arguments or shell.
    Command::new(path)
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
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
    assert!(handlers.get(ReviewAction::OpenApplication).is_none());
    assert!(handlers.get(ReviewAction::SimulateKeys).is_none());
    assert!(handlers.get(ReviewAction::ReadSelection).is_none());
}
