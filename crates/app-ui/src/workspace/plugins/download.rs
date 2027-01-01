use super::{Context, Source, Window, Workspace};
use synra_host::{DownloadTicket, Host};

pub(crate) struct Pending {
    pub plugin: String,
    pub ticket: DownloadTicket,
}

// Leaving the tab keeps the download visible on return. Destroying its
// workspace withdraws the request, including work already running off-thread.
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.ticket.cancel();
    }
}

impl Workspace {
    pub(super) fn download_package(
        &mut self,
        plugin: String,
        failure: &'static str,
        run: impl FnOnce(&Host, DownloadTicket) -> anyhow::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.plugins.busy() || !matches!(self.source, Source::Live(..)) {
            return;
        }
        let ticket = DownloadTicket::default();
        self.plugins.download = Some(Pending {
            plugin,
            ticket: ticket.clone(),
        });
        self.plugin_job(
            move |host| {
                run(host, ticket)
                    .map(|()| None)
                    .map_err(|_| anyhow::anyhow!(failure))
            },
            None,
            cx,
        );
    }

    pub(crate) fn cancel_download(
        &self,
        ticket: &DownloadTicket,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ticket.cancel() {
            self.focus_page(window, cx);
            cx.notify();
        }
    }
}

#[cfg(all(test, feature = "smoke"))]
mod tests {
    use super::*;
    use crate::workspace::Page;
    use gpui::{TestAppContext, VisualTestContext};
    use synra_host::{Catalog, HostConfig, Network};

    #[gpui::test]
    fn escape_and_window_close_withdraw_only_the_active_download(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let config = HostConfig {
            directory: directory.path().to_owned(),
            display_name: None,
            network: Network::Loopback,
        };
        let host = Host::start(config.clone()).unwrap();
        let window =
            cx.add_window(|w, cx| Workspace::new(Source::Local(Catalog::Sample(2)), w, cx));
        cx.run_until_parked();
        let first = DownloadTicket::default();
        let second = DownloadTicket::default();
        let pending = |ticket: &DownloadTicket| Pending {
            plugin: "@acme/note".into(),
            ticket: ticket.clone(),
        };
        window
            .update(cx, |view, w, cx| {
                // The plugin tab owns the focus handle only in the live header.
                view.source = Source::Live(config, Default::default());
                view.live.snapshot = Some(host.snapshot());
                view.page = Page::Plugins;
                view.plugins.download = Some(pending(&first));
                view.focus_page(w, cx);
                cx.notify();
            })
            .unwrap();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        visual.update(|w, cx| w.draw(cx).clear(cx));
        visual.simulate_keystrokes("escape");
        assert!(first.cancelled());
        window
            .update(cx, |view, w, cx| {
                view.plugins.download = Some(pending(&second));
                view.cancel_download(&first, w, cx);
                assert!(!second.cancelled());
                w.remove_window();
            })
            .unwrap();
        cx.run_until_parked();
        assert!(second.cancelled());
    }
}
