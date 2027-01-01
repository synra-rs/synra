//! Test storage for the Windows lifecycle runner. No registry writes.
use super::*;
use parking_lot::Mutex;
use winreg::RegValue;

#[derive(Default)]
pub(super) struct Memory {
    pub(super) value: Mutex<Option<RegValue<'static>>>,
    pub(super) deny_write: bool,
    pub(super) lose_write: bool,
}

impl Backend for Memory {
    fn access(&self, command: &str, action: Action) -> io::Result<Status> {
        let mut value = self.value.lock();
        let status = inspect(value.as_ref(), command);
        let change = transition(status, action)?;
        if matches!(change, Mutation::Keep) {
            return Ok(status);
        }
        if self.deny_write {
            return Err(ErrorKind::PermissionDenied.into());
        }
        if !self.lose_write {
            *value = matches!(change, Mutation::Write).then(|| {
                let raw = command.to_reg_value();
                RegValue {
                    bytes: raw.bytes.into_owned().into(),
                    vtype: raw.vtype,
                }
            });
        }
        Ok(status)
    }
}
