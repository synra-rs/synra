use std::{os::windows::ffi::OsStrExt, path::Path};
use uuid::Uuid;
use winsafe::{
    GUID, NOTIFYICONDATA, Shell_NotifyIcon,
    co::{NIF, NIM},
};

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
    }
}
