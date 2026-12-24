//! Hidden WinForms editor and a separately opted-in Chrome fixture.
use super::*;
use std::{
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};

struct Editor(Child);

mod chrome;
mod probe;

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "requires PowerShell 7 and WinForms"]
fn real_text_pattern_returns_only_the_selected_range() -> anyhow::Result<()> {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/selection-fixture.ps1");
    let mut editor = Editor(
        Command::new("pwsh.exe")
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-STA",
                "-File",
            ])
            .arg(script)
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()?,
    );
    let mut line = String::new();
    let mut output = BufReader::new(editor.0.stdout.take().unwrap());
    output.read_line(&mut line)?;
    anyhow::ensure!(!line.trim().is_empty(), "editor fixture failed to start");
    let id: isize = line.trim().parse()?;
    assert_ne!(id, 0);
    let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).unwrap();
    let client = UIAutomation::new_direct().unwrap();
    let element = client.element_from_handle(id.into()).unwrap();
    assert_eq!(element.get_process_id().unwrap(), editor.0.id());
    assert_eq!(element.get_control_type().unwrap(), ControlType::Document);
    assert_eq!(
        selected_range(&element),
        Some(Selection::Text("local selection".into()))
    );
    line.clear();
    output.read_line(&mut line)?;
    let masked_id: isize = line.trim().parse()?;
    assert_ne!(masked_id, 0);
    let masked = client.element_from_handle(masked_id.into()).unwrap();
    assert_eq!(masked.get_process_id().unwrap(), editor.0.id());
    assert!(masked.is_password().unwrap());
    assert!(selected_range(&masked).is_none());
    Ok(())
}
