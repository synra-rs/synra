use crate::Workspace;
use gpui::Context;
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use synra_host::FileAction;
use winsafe::{self as w, co};

impl Workspace {
    pub(super) fn open_document(&mut self, action: FileAction, cx: &mut Context<Self>) {
        if self.plugins.picker.is_some() {
            return;
        }
        // Shell extensions may need an STA. Keep it off the GPUI executor.
        let (send, result) = async_channel::bounded(1);
        let _ = std::thread::Builder::new()
            .name("synra-document".into())
            .spawn(move || {
                let _ = send.try_send(launch(action));
            });
        self.plugins.picker = Some(cx.spawn(async move |weak, cx| {
            let opened = result.recv().await.unwrap_or(false);
            let _ = weak.update(cx, |this, cx| {
                this.plugins.picker = None;
                if !opened {
                    this.plugins.error = Some(
                        crate::language::language(cx)
                            .text(
                                "无法打开文件，请在文件夹中查看",
                                "Cannot open the file. Show it in the folder instead.",
                            )
                            .into(),
                    );
                }
                cx.notify();
            });
        }));
    }
}

fn launch(action: FileAction) -> bool {
    let Ok(_apartment) = w::CoInitializeEx(co::COINIT::APARTMENTTHREADED) else {
        return false;
    };
    let Ok(path) = action.open_path() else {
        return false;
    };
    open_with(
        &path,
        |file| {
            w::ShellExecuteEx(&w::SHELLEXECUTEINFO {
                verb: Some("open"),
                file,
                mask: co::SEE_MASK::NOASYNC | co::SEE_MASK::FLAG_NO_UI,
                show: co::SW::SHOW,
                ..Default::default()
            })
        },
        || {
            let Ok(directory) = w::GetSystemDirectory() else {
                return false;
            };
            Command::new(PathBuf::from(directory).join("OpenWith.exe"))
                .arg(&path)
                .spawn()
                .is_ok()
        },
    )
}

fn open_with(
    path: &Path,
    default: impl FnOnce(&str) -> w::SysResult<()>,
    choose: impl FnOnce() -> bool,
) -> bool {
    let Some(file) = path.to_str() else {
        return false;
    };
    // Never use the shell's execution verb on received programs, scripts or shortcuts.
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "exe"
            | "msi"
            | "msp"
            | "com"
            | "lnk"
            | "url"
            | "bat"
            | "cmd"
            | "scr"
            | "pif"
            | "ps1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "hta"
            | "cpl"
            | "reg"
            | "chm"
            | "scf"
            | "jar"
            | "msc"
            | "application"
            | "appref-ms"
            | "gadget"
    ) {
        return false;
    }
    match default(file) {
        Ok(()) | Err(co::ERROR::CANCELLED) => true,
        Err(co::ERROR::NO_ASSOCIATION) => choose(),
        Err(_) => false,
    }
}

#[test]
fn only_missing_associations_trigger_the_system_picker() {
    let path = Path::new("文档 with spaces.txt");
    assert!(open_with(
        path,
        |file| {
            assert_eq!(Path::new(file), path);
            Ok(())
        },
        || panic!("already opened")
    ));
    assert!(open_with(path, |_| Err(co::ERROR::NO_ASSOCIATION), || true));
    assert!(open_with(
        path,
        |_| Err(co::ERROR::CANCELLED),
        || panic!("cancelled")
    ));
    assert!(!open_with(
        path,
        |_| Err(co::ERROR::ACCESS_DENIED),
        || panic!("denied")
    ));
}

#[test]
fn received_programs_are_not_executed() {
    for name in ["report.pdf.EXE", "shortcut.lnk", "script.Cmd"] {
        assert!(!open_with(
            Path::new(name),
            |_| panic!("shell"),
            || panic!("picker")
        ));
    }
}
