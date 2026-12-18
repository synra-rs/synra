//! Current-user startup registration. The value is a quoted executable with
//! no profile arguments, package paths or environment-variable expansion.
use std::{
    io::{self, ErrorKind},
    path::Path,
};
use winreg::{RegKey, enums::*, types::ToRegValue};

const VALUE: &str = "Synra.Native.Desktop";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Absent,
    Registered,
    Conflict,
    Unavailable,
    UnsupportedPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Refresh,
    Register,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Report {
    pub status: Status,
    pub failed: bool,
}

#[cfg(any(test, feature = "smoke"))]
mod simulation;

pub(crate) struct Registration {
    backend: Box<dyn Backend + Sync + Send>,
}

struct Registry {
    key: String,
}

trait Backend {
    fn access(&self, command: &str, action: Action) -> io::Result<Status>;
}

impl Default for Registration {
    fn default() -> Self {
        #[cfg(any(test, feature = "smoke"))]
        if cfg!(test) || crate::smoke_lifecycle() {
            return Self {
                backend: Box::<simulation::Memory>::default(),
            };
        }
        Self {
            backend: Box::new(Registry { key: RUN.into() }),
        }
    }
}

fn command(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if !path.is_absolute() || text.contains(['"', '\0', '\r', '\n']) {
        return None;
    }
    let quoted = format!("\"{text}\"");
    (quoted.encode_utf16().count() <= 260).then_some(quoted)
}

impl Registration {
    pub fn run(&self, action: Action) -> Report {
        match std::env::current_exe() {
            Ok(path) => self.apply(&path, action),
            Err(_) => Report {
                status: Status::Unavailable,
                failed: true,
            },
        }
    }

    fn apply(&self, path: &Path, action: Action) -> Report {
        let Some(command) = command(path) else {
            return Report {
                status: Status::UnsupportedPath,
                failed: action != Action::Refresh,
            };
        };
        let failed = action != Action::Refresh && self.backend.access(&command, action).is_err();
        // Even if writing failed, show the result of an independent read.
        let status = self
            .backend
            .access(&command, Action::Refresh)
            .unwrap_or(Status::Unavailable);
        let expected = match action {
            Action::Refresh => status,
            Action::Register => Status::Registered,
            Action::Remove => Status::Absent,
        };
        Report {
            status,
            failed: failed || status != expected,
        }
    }
}

impl Backend for Registry {
    fn access(&self, command: &str, action: Action) -> io::Result<Status> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let read = KEY_QUERY_VALUE | KEY_WOW64_64KEY;
        let write = read | KEY_SET_VALUE;
        let opened = match action {
            Action::Register => root
                .create_subkey_with_flags(&self.key, write)
                .map(|(key, _)| key),
            Action::Remove => root.open_subkey_with_flags(&self.key, write),
            Action::Refresh => root.open_subkey_with_flags(&self.key, read),
        };
        let key = match opened {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Status::Absent),
            other => other?,
        };
        let value = match key.get_raw_value(VALUE) {
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            other => Some(other?),
        };
        let status = inspect(value.as_ref(), command);
        // Decide on the freshly read value, never a cached screen snapshot.
        match transition(status, action)? {
            Mutation::Write => key.set_value(VALUE, &command)?,
            Mutation::Delete => key.delete_value(VALUE)?,
            Mutation::Keep => {}
        }
        Ok(status)
    }
}

fn inspect(value: Option<&winreg::RegValue<'_>>, command: &str) -> Status {
    match value {
        None => Status::Absent,
        Some(value) if *value == command.to_reg_value() => Status::Registered,
        Some(_) => Status::Conflict,
    }
}

enum Mutation {
    Write,
    Delete,
    Keep,
}

fn transition(current: Status, requested: Action) -> io::Result<Mutation> {
    match (current, requested) {
        (Status::Absent, Action::Register) => Ok(Mutation::Write),
        (Status::Registered, Action::Remove) => Ok(Mutation::Delete),
        (Status::Conflict, Action::Register | Action::Remove) => {
            Err(ErrorKind::AlreadyExists.into())
        }
        _ => Ok(Mutation::Keep),
    }
}

#[cfg(test)]
mod tests;
