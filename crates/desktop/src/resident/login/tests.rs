use super::{Action::*, Status::*, *};

fn original() -> &'static Path {
    Path::new(r"C:\程序 文件\Synra\synra-desktop.exe")
}

#[test]
fn registration_is_explicit_and_does_not_overwrite_another_installation() {
    let entry = Registration::default();
    let path = original();
    let other = Path::new(r"D:\New\synra-desktop.exe");
    assert_eq!(
        command(path).unwrap(),
        r#""C:\程序 文件\Synra\synra-desktop.exe""#
    );
    assert_eq!(entry.apply(path, Refresh).status, Absent);
    assert_eq!(
        entry.apply(path, Register),
        Report {
            status: Registered,
            failed: false
        }
    );
    for action in [Refresh, Register, Remove] {
        let report = entry.apply(other, action);
        assert_eq!(report.status, Conflict);
        assert_eq!(report.failed, action != Refresh);
        assert_eq!(entry.apply(path, Refresh).status, Registered);
    }
    assert_eq!(
        entry.apply(path, Remove),
        Report {
            status: Absent,
            failed: false
        }
    );
}

#[test]
fn changed_arguments_or_type_are_never_ours() {
    let quoted = command(original()).unwrap();
    let mut raw = quoted.to_reg_value();
    raw.vtype = REG_EXPAND_SZ;
    assert_eq!(inspect(Some(&raw), &quoted), Conflict);
    let altered = format!("{quoted} --demo 8");
    assert_eq!(inspect(Some(&altered.to_reg_value()), &quoted), Conflict);
    assert_eq!(inspect(Some(&1u32.to_reg_value()), &quoted), Conflict);
    assert!(transition(Conflict, Remove).is_err());
    assert!(transition(Conflict, Register).is_err());
}

#[test]
fn denied_and_lost_writes_use_the_readback_instead_of_the_request() {
    for deny_write in [true, false] {
        let entry = Registration {
            backend: Box::new(simulation::Memory {
                deny_write,
                lose_write: !deny_write,
                ..Default::default()
            }),
        };
        assert_eq!(
            entry.apply(original(), Register),
            Report {
                status: Absent,
                failed: true
            }
        );
        assert_eq!(entry.apply(original(), Refresh).status, Absent);
    }
}

#[test]
fn windows_registry_round_trip_or_explicit_access_denial() -> io::Result<()> {
    let key = format!(r"Software\Synra-Test-{}", synra_host::RequestId::new());
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let entry = Registration {
        backend: Box::new(Registry { key: key.clone() }),
    };
    assert_eq!(entry.apply(original(), Refresh).status, Absent);
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER)
                .delete_subkey_with_flags(&self.0, KEY_WOW64_64KEY);
        }
    }
    let created =
        root.create_subkey_with_flags(&key, KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY);
    if let Err(e) = &created
        && e.kind() == ErrorKind::PermissionDenied
    {
        assert_eq!(entry.apply(original(), Refresh).status, Absent);
        println!("SKIP: isolated HKCU key creation denied. Verified access denial and absence.");
        return Ok(());
    }
    let (handle, disposition) = created?;
    assert_eq!(disposition, REG_CREATED_NEW_KEY);
    let _cleanup = Cleanup(key);
    handle.set_value("sentinel", &123u32)?;
    assert_eq!(
        entry.apply(original(), Register),
        Report {
            status: Registered,
            failed: false
        }
    );
    assert_eq!(
        handle.get_value::<String, _>(VALUE)?,
        command(original()).unwrap()
    );
    assert_eq!(
        entry.apply(original(), Remove),
        Report {
            status: Absent,
            failed: false
        }
    );
    assert_eq!(handle.get_value::<u32, _>("sentinel")?, 123);
    println!("OK: isolated HKCU registration and removal");
    Ok(())
}

#[test]
fn command_bounds_count_quotes_and_utf16_code_units() {
    let path = |n| std::path::PathBuf::from(format!("C:\\{}", "x".repeat(n)));
    assert!(command(&path(255)).is_some());
    assert!(command(&path(256)).is_none());
    assert!(command(Path::new("relative.exe")).is_none());
    assert!(command(Path::new(&format!("C:\\{}", "😀".repeat(128)))).is_none());
    assert!(command(Path::new("C:\\app.exe\" --demo")).is_none());
}
