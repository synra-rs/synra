//! Mobile adapters for the shared native Host. No platform UI objects cross this boundary.
mod audit;
mod devices;
mod directory;
#[cfg(target_os = "android")]
mod handoff;
mod library;
mod package;
mod panel;
mod publishers;
mod requests;
mod rules;
mod saved;
mod snapshot;
mod sync;
#[cfg(test)]
mod tests;
mod updates;

pub use audit::*;
pub use devices::*;
pub use directory::*;
pub use library::*;
pub use panel::*;
pub use publishers::*;
pub use requests::*;
pub use saved::*;
pub use snapshot::{Device, Home, PairPrompt};
use std::{path::PathBuf, sync::Arc, time::Duration};
pub use sync::{SendProblem, SyncOffer};
use synra_host::{Host, HostConfig, Network, Profile};
pub use updates::{AppUpdate, Applied, Updates};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error, PartialEq)]
pub enum MobileError {
    #[error("profile not available")]
    Profile,
    #[error("profile already in use")]
    InUse,
    #[error("host startup failed")]
    Start,
    #[error("host shutdown incomplete")]
    Shutdown,
    #[error("invalid device or request id")]
    InvalidId,
    #[error("request is no longer current")]
    Stale,
    #[error("action unavailable")]
    Unavailable,
    #[error("package could not be read or verified")]
    Package,
    #[error("attachment could not be read or saved")]
    Attachment,
    #[error("input is too large")]
    TooLarge,
    #[error("package was not sent")]
    SyncNotSent,
    #[error("package transfer stopped")]
    SyncStopped,
    #[error("recipient declined or cancelled the package")]
    SyncDeclined,
    #[error("package delivery was not confirmed")]
    Delivery,
    #[error("page could not be rendered")]
    Page,
}

#[derive(uniffi::Object)]
pub struct MobileHost {
    directory: PathBuf,
    imports: package::Imports,
    outbound: parking_lot::Mutex<Option<sync::PendingSync>>,
    host: Arc<Host>,
}

/// Use a local-only profile without claiming a second LAN discovery port.
#[uniffi::export]
pub fn start_isolated_host(directory: String) -> Result<Arc<MobileHost>, MobileError> {
    let path = PathBuf::from(directory);
    if !path.is_absolute() {
        return Err(MobileError::Profile);
    }
    MobileHost::start(path, Network::Loopback)
}

#[uniffi::export]
pub fn start_mobile_host(directory: String) -> Result<Arc<MobileHost>, MobileError> {
    let path = PathBuf::from(directory);
    if !path.is_absolute() {
        return Err(MobileError::Profile);
    }
    MobileHost::start(path, Network::Lan)
}

#[uniffi::export]
pub fn start_localized_host(
    directory: String,
    tags: String,
) -> Result<Arc<MobileHost>, MobileError> {
    let path = PathBuf::from(directory);
    if !path.is_absolute() {
        return Err(MobileError::Profile);
    }
    MobileHost::localized(
        path,
        Network::Lan,
        synra_host::Language::detect(tags.split(',')),
    )
}

impl MobileHost {
    fn start(directory: PathBuf, network: Network) -> Result<Arc<Self>, MobileError> {
        Self::localized(directory, network, Default::default())
    }

    fn localized(
        directory: PathBuf,
        network: Network,
        system_language: synra_host::Language,
    ) -> Result<Arc<Self>, MobileError> {
        let imports = package::Imports::new(directory.join("mobile-imports"));
        let mut profile = Profile::claim(HostConfig {
            directory: directory.clone(),
            network,
            display_name: None,
        })
        .map_err(|_| MobileError::Profile)?
        .ok_or(MobileError::InUse)?;
        imports.clear_abandoned()?;
        let host = profile
            .start_with_preferences(synra_host::StartupPreferences {
                system_language,
                system_dark: true,
                ..Default::default()
            })
            .map_err(|_| MobileError::Start)?;
        Ok(Arc::new(Self {
            host: Arc::new(host),
            directory,
            imports,
            outbound: Default::default(),
        }))
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn language_code(&self) -> String {
        self.host.language().code().to_owned()
    }

    pub fn snapshot(&self) -> Home {
        Home::from(self.host.snapshot().as_ref())
    }

    pub fn subscribe(&self) -> Arc<Updates> {
        Arc::new(Updates::new(self.host.subscribe()))
    }

    /// Call on an IO worker when the process owner releases its host.
    pub fn shutdown(&self) -> Result<(), MobileError> {
        self.imports.close();
        self.outbound.lock().take();
        self.host
            .shutdown(Duration::from_secs(8))
            .map_err(|_| MobileError::Shutdown)
    }
}

#[uniffi::export(callback_interface)]
pub trait PlatformPresenter: Send + Sync {
    fn present(&self, offer: Arc<TouchOffer>);
    fn export_file(&self, reader: Arc<FileExport>) -> Option<bool>;
    fn notifications(&self);
}

#[cfg(target_os = "android")]
#[uniffi::export]
impl MobileHost {
    /// Keep ownership in SynraApplication. No pointer or second host crosses JNI.
    pub fn bind_workspace(
        &self,
        clipboard: Box<dyn PhoneClipboard>,
        presenter: Box<dyn PlatformPresenter>,
    ) -> Result<(), MobileError> {
        let clipboard = Arc::<dyn PhoneClipboard>::from(clipboard);
        let service = synra_android::ClipboardService(Arc::new(move |page| {
            let read = clipboard.clone();
            let write = clipboard.clone();
            page.attach_clipboard(move || read.read_text(), move |text| write.write_text(text));
        }));
        let presenter = Arc::<dyn PlatformPresenter>::from(presenter);
        let notify = presenter.clone();
        let save = presenter.clone();
        let text = presenter.clone();
        let dialogs = synra_android::SystemDialogs {
            save_text: Arc::new(move |name, body| {
                text.export_file(Arc::new(FileExport::text(name, body)))
            }),
            notifications: Arc::new(move || notify.notifications()),
            export: Arc::new(move |action| save.export_file(Arc::new(FileExport::new(action)))),
        };
        let touch = synra_android::TouchService(Arc::new(move |offer| {
            presenter.present(TouchOffer::new(offer))
        }));
        synra_android::bind(&self.host, &self.directory, service, touch, dialogs)
            .then_some(())
            .ok_or(MobileError::InUse)
    }
}
