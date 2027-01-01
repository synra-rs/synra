//! Read the selected Shell items via automation without synthesizing input.
use super::{FileIssue, Instant, Path, PathBuf, Probe, Window};
use winsafe::{self as w, IDispatch, Variant, co, prelude::*};

fn object(value: Variant) -> Option<IDispatch> {
    match value {
        Variant::Dispatch(item) if !item.ptr().is_null() => Some(item),
        _ => None,
    }
}

fn number(value: Variant) -> Option<i64> {
    match value {
        Variant::I4(v) => Some(v.into()),
        Variant::I8(v) => Some(v),
        Variant::UI4(v) => Some(v.into()),
        Variant::UI8(v) => i64::try_from(v).ok(),
        _ => None,
    }
}

fn item(collection: &IDispatch, index: i32) -> Option<IDispatch> {
    let args = [&Variant::I4(index)];
    object(
        collection
            .invoke_method("Item", &args)
            .or_else(|_| collection.invoke_get("Item", &args))
            .ok()?,
    )
}

fn windows() -> w::HrResult<IDispatch> {
    let id = w::CLSIDFromString("{9BA05972-F6A8-11CF-A442-00A0C90A8F39}")?;
    w::CoCreateInstance(&id, None::<&w::IUnknown>, co::CLSCTX::LOCAL_SERVER)
}

pub(super) struct View(Option<IDispatch>);

/// A system Shell folder view can still support UIA or copying when Windows
/// refuses cross-process COM access. Other Shell surfaces are not file views.
pub(super) fn system_folder(target: &Window) -> bool {
    if !w::HWND::GetShellWindow()
        .is_some_and(|shell| shell.GetWindowThreadProcessId().1 == target.owner.1)
    {
        return false;
    }
    if target.focus.GetClassName().as_deref() == Ok("SHELLDLL_DefView") {
        return true;
    }
    let mut next = target.focus.GetAncestor(co::GA::PARENT);
    for _ in 0..16 {
        let Some(control) = next else {
            break;
        };
        if control.GetClassName().as_deref() == Ok("SHELLDLL_DefView") {
            return true;
        }
        if control == target.window {
            break;
        }
        next = control.GetAncestor(co::GA::PARENT);
    }
    false
}

pub(super) fn lookup(target: &Window, deadline: Instant) -> Option<View> {
    let collection = windows().ok()?;
    let count = number(collection.invoke_get("Count", &[]).ok()?)?;
    if !(1..=128).contains(&count) {
        return None;
    }
    let mut found = None;
    for index in 0..count as i32 {
        if Instant::now() >= deadline || !target.current() {
            return None;
        }
        let Some(browser) = item(&collection, index) else {
            continue;
        };
        let handle = browser.invoke_get("HWND", &[]).ok().and_then(number);
        if handle != Some(target.window.ptr() as isize as i64) {
            continue;
        }
        let Ok(Variant::Bstr(image)) = browser.invoke_get("FullName", &[]) else {
            continue;
        };
        if !image.eq_ignore_ascii_case(target.image()) {
            continue;
        }
        let Some(doc) = browser.invoke_get("Document", &[]).ok().and_then(object) else {
            continue;
        };
        if doc
            .invoke_get("Folder", &[])
            .ok()
            .and_then(object)
            .is_none()
        {
            continue;
        }
        // Several tabs can share one top-level HWND. Only a focus-bound
        // provider may disambiguate them, never take the first tab.
        if found.is_some() {
            return Some(View(None));
        }
        found = Some(View(Some(doc)));
    }
    found
}

impl View {
    pub(super) fn selection(self) -> Probe {
        let doc = self.0?;
        let selected = object(doc.invoke_method("SelectedItems", &[]).ok()?)?;
        let Some(count) = selected.invoke_get("Count", &[]).ok().and_then(number) else {
            return Some(Err(FileIssue::Unreadable));
        };
        match count {
            0 => Some(Err(FileIssue::NoSelection)),
            1 => Some(selected_file(&selected).ok_or(FileIssue::NotFile)),
            _ => Some(Err(FileIssue::Multiple)),
        }
    }
}

fn selected_file(items: &IDispatch) -> Option<PathBuf> {
    let file = item(items, 0)?;
    if !matches!(
        file.invoke_get("IsFileSystem", &[]),
        Ok(Variant::Bool(true))
    ) || !matches!(file.invoke_get("IsFolder", &[]), Ok(Variant::Bool(false)))
    {
        return None;
    }
    let Variant::Bstr(path) = file.invoke_get("Path", &[]).ok()? else {
        return None;
    };
    Some(PathBuf::from(path))
}

/// Only match a direct folder opener. Never execute a registry command, infer
/// an executable by basename or accept a launcher with additional arguments.
fn matches_command(command: &str, image: &str) -> bool {
    if command.len() > 4096 || !Path::new(image).is_absolute() {
        return false;
    }
    let Ok(args) = w::CommandLineToArgv(command) else {
        return false;
    };
    let [exe, placeholder] = args.as_slice() else {
        return false;
    };
    exe.eq_ignore_ascii_case(image)
        && matches!(placeholder.as_str(), "%1" | "%L" | "%l" | "%V" | "%v")
}

pub(super) fn folder_handler(image: &str) -> bool {
    let root = &w::HKEY::CLASSES_ROOT;
    ["Folder", "Directory", "Drive"].iter().any(|class| {
        let key = format!(r"{class}\shell");
        let verb = match root.RegGetValue(Some(&key), None, co::RRF::RT_REG_SZ) {
            Ok(w::RegistryValue::Sz(value))
                if !value.is_empty() && !value.eq_ignore_ascii_case("none") =>
            {
                value
            }
            _ => "open".into(),
        };
        if verb.len() > 64 || verb.contains(['\\', '/']) {
            return false;
        }
        let path = format!(r"{key}\{verb}\command");
        matches!(
            root.RegGetValue(Some(&path), None, co::RRF::RT_REG_SZ),
            Ok(w::RegistryValue::Sz(cmd)) if matches_command(&cmd, image)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a system folder handler with a direct open command"]
    fn registered_folder_handler_matches_the_running_image() {
        let image = std::env::var("SYNRA_TEST_FILE_MANAGER").unwrap();
        assert!(folder_handler(&image));
        assert!(!folder_handler(&format!("{image}.other")));
    }

    #[test]
    fn shell_items_expose_a_local_file_without_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("selection test.txt");
        std::fs::write(&path, b"file").unwrap();
        let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).unwrap();
        let id = w::CLSIDFromProgID("Shell.Application").unwrap();
        let app: IDispatch =
            w::CoCreateInstance(&id, None::<&w::IUnknown>, co::CLSCTX::INPROC_SERVER).unwrap();
        let parent = Variant::Bstr(dir.path().to_str().unwrap().into());
        let folder = object(app.invoke_method("NameSpace", &[&parent]).unwrap()).unwrap();
        let items = object(folder.invoke_method("Items", &[]).unwrap()).unwrap();
        // Shell expands 8.3 aliases in the runner's temporary directory.
        let selected = selected_file(&items).unwrap();
        assert_eq!(
            selected.canonicalize().unwrap(),
            path.canonicalize().unwrap()
        );
    }

    #[test]
    fn command_requires_full_executable_and_just_a_folder_argument() {
        let exe = r"C:\Program Files\Manager\view.exe";
        assert!(matches_command(
            r#""C:\Program Files\Manager\VIEW.EXE" "%1""#,
            exe
        ));
        for other in [
            r#"view.exe "%1""#,
            r#""D:\other\view.exe" "%1""#,
            r#""C:\Program Files\Manager\view.exe" /run "%1""#,
            r#""C:\Program Files\Manager\view.exe""#,
        ] {
            assert!(!matches_command(other, exe));
        }
    }

    #[test]
    #[ignore = "requires an interactive Windows Shell"]
    fn system_collection_supports_dispatch() {
        let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).unwrap();
        let _client = uiautomation::UIAutomation::new_direct().unwrap();
        let collection = windows().unwrap();
        let count = number(collection.invoke_get("Count", &[]).unwrap()).unwrap();
        assert!(count >= 0);
        if count > 0 {
            assert!(item(&collection, 0).is_some())
        }
    }
}
