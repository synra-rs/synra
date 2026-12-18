//! Reuse the existing tray icon. Never expose a path, remote display name
//! or filename on the lock screen and never take focus for a receipt.
use std::{os::windows::ffi::OsStrExt, path::Path};
use synra_host::Language;
use uuid::Uuid;
use winsafe::{
    GUID, NOTIFYICONDATA, Shell_NotifyIcon,
    co::{NIF, NIIF, NIM},
};

use super::Controls;

pub(super) fn icon_id(profile: &Path, executable: &Path) -> Uuid {
    // Explorer binds a GUID to its binary. Side-by-side installations and
    // concurrently running profiles must not address one another's icon.
    let namespace = Uuid::new_v5(&Uuid::NAMESPACE_DNS, b"tray.synra.desktop");
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let install = Uuid::new_v5(&namespace, &wide(executable));
    Uuid::new_v5(&install, &wide(profile))
}

fn target(icon: Uuid, flags: NIF) -> NOTIFYICONDATA {
    let mut data = NOTIFYICONDATA::default();
    data.uFlags = NIF::GUID | flags;
    data.guidItem = GUID::from_str(&icon.to_string());
    data
}

// tray-icon 0.25.1 sets its tooltip using HWND + counter even for GUID
// icons. Probe with the same identifier used at registration instead.
pub(super) fn probe(icon: Uuid) -> anyhow::Result<()> {
    let mut data = target(icon, NIF::TIP);
    data.set_szTip("Synra");
    Shell_NotifyIcon(NIM::MODIFY, &data)?;
    Ok(())
}

fn message(icon: Uuid, language: Language) -> NOTIFYICONDATA {
    let mut data = target(icon, NIF::INFO);
    data.dwInfoFlags = NIIF::INFO | NIIF::RESPECT_QUIET_TIME;
    data.set_szInfoTitle("Synra");
    data.set_szInfo(language.text(
        "文件已保存。打开 Synra 查看接收记录。",
        "File saved. Open Synra to view received files.",
    ));
    data
}

impl Controls {
    pub(crate) fn receipt_target(&self) -> Option<Uuid> {
        let desktop = self.desktop.upgrade()?;
        if self.signals.stopping() {
            return None;
        }
        #[cfg(feature = "smoke")]
        if crate::smoke_lifecycle() {
            return Some(desktop.entries.tray_id);
        }
        self.tray.then_some(desktop.entries.tray_id)
    }
}

pub(crate) fn submit(icon: Uuid, language: Language) -> bool {
    let data = message(icon, language);
    #[cfg(feature = "smoke")]
    if crate::smoke_lifecycle() {
        return data.szInfoTitle() == "Synra" && !data.szInfo().is_empty();
    }
    Shell_NotifyIcon(NIM::MODIFY, &data).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_stable_per_installation_and_profile() {
        let profile = Path::new(r"C:\资料");
        let exe = Path::new(r"C:\Apps\Synra.exe");
        let icon = icon_id(profile, exe);
        assert_eq!(icon, icon_id(profile, exe));
        assert_ne!(icon, icon_id(Path::new(r"C:\另一个资料"), exe));
        assert_ne!(icon, icon_id(profile, Path::new(r"D:\Synra.exe")));
        let probe = target(icon, NIF::TIP);
        assert_eq!(probe.uFlags, NIF::GUID | NIF::TIP);
        assert_eq!(probe.guidItem.to_string(), icon.to_string());
        for lang in [Language::Chinese, Language::English] {
            let data = message(icon, lang);
            assert_eq!(data.guidItem.to_string(), icon.to_string());
            assert_eq!(data.szInfoTitle(), "Synra");
            assert_eq!(data.uFlags, NIF::GUID | NIF::INFO);
            assert_eq!(data.dwInfoFlags, NIIF::INFO | NIIF::RESPECT_QUIET_TIME);
            assert!(
                data.szInfo()
                    .contains(lang.text("文件已保存", "File saved"))
            );
        }
    }
}
