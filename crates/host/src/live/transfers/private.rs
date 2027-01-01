//! Resolve every operation from the caller's current grants. Only the native
//! platform adapter can receive a path and only for a fresh user interaction.
use super::{State, file_name, vault};
use crate::PluginKey;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};
use synra_plugin_host::{CallError, host_calls::FileCall};
use synra_protocol::PluginId;
use synra_store::sqlite::files::{FileRecord, FileScope};

fn unavailable() -> CallError {
    CallError::new("fileUnavailable", "文件不可用或访问已失效")
}

fn metadata(file: &FileRecord) -> Value {
    let created = time::OffsetDateTime::from_unix_timestamp(file.created_ms.div_euclid(1000))
        .ok()
        .map(|t| format!("{} {:02}:{:02} UTC", t.date(), t.hour(), t.minute()));
    json!({"id":file.id,"task":file.task,"name":file.name,"bytes":file.bytes,
        "source":file.source,"createdMs":file.created_ms,"createdUtc":created})
}

impl State {
    fn current_scope(&self, owner: &PluginKey) -> Result<FileScope, CallError> {
        self.db
            .lock()
            .file_scope(owner.id.as_str(), owner.revision)
            .map_err(|_| unavailable())
    }

    fn verified_copy(&self, scope: FileScope, file: &FileRecord) -> Result<PathBuf, CallError> {
        file_name(&file.name).ok_or_else(unavailable)?;
        let folder = vault::folder(&self.directory, scope.space(), file.id, false)
            .map_err(|_| unavailable())?;
        let path = folder.join(format!("file-{}", file.name));
        let info = path.symlink_metadata().map_err(|_| unavailable())?;
        if !info.is_file() || info.len() != file.bytes {
            return Err(unavailable());
        }
        Ok(path)
    }

    pub(in crate::live) fn platform_copy(
        &self,
        owner: &PluginKey,
        call: FileCall,
    ) -> Result<(FileRecord, PathBuf), CallError> {
        let id = match call {
            FileCall::Open(id) => id,
            FileCall::Reveal(id) if !self.mobile_input() => id,
            FileCall::Export(id) if self.mobile_input() => id,
            _ => return Err(unavailable()),
        };
        if self.attachment_owner(&owner.id, call.permission())?.0 != *owner {
            return Err(unavailable());
        }
        let scope = self.current_scope(owner)?;
        let file = self
            .db
            .lock()
            .file_info(scope, id)
            .map_err(|_| unavailable())?;
        let path = self.verified_copy(scope, &file)?;
        Ok((file, path))
    }

    pub(in crate::live) fn private_file(
        self: &Arc<Self>,
        plugin: &PluginId,
        call: FileCall,
    ) -> Result<String, CallError> {
        let (owner, _) = self.attachment_owner(plugin, call.permission())?;
        let scope = self.current_scope(&owner)?;
        match call {
            FileCall::List(cursor) => {
                let page = self
                    .db
                    .lock()
                    .file_page(scope, cursor)
                    .map_err(|_| unavailable())?;
                let items: Vec<_> = page
                    .items
                    .iter()
                    .filter(|file| self.verified_copy(scope, file).is_ok())
                    .map(metadata)
                    .collect();
                self.current_scope(&owner)?;
                Ok(json!({"items":items,"next":page.next}).to_string())
            }
            FileCall::Info(id) => {
                let file = self
                    .db
                    .lock()
                    .file_info(scope, id)
                    .map_err(|_| unavailable())?;
                self.verified_copy(scope, &file)?;
                Ok(metadata(&file).to_string())
            }
            FileCall::Remove(id) => {
                let ticket = self
                    .db
                    .lock()
                    .begin_file_removal(scope, id)
                    .map_err(|_| unavailable())?;
                self.views.transfer(&owner);
                if vault::erase(&self.directory, ticket).is_ok() {
                    self.db
                        .lock()
                        .finish_file_cleanup(ticket)
                        .map_err(|_| unavailable())?;
                    Ok("removed".into())
                } else {
                    // No longer visible. The pending row retains its budget until recovery.
                    Ok("cleanupPending".into())
                }
            }
            FileCall::Open(_) | FileCall::Reveal(_) | FileCall::Export(_) => {
                let (file, _) = self.platform_copy(&owner, call)?;
                crate::live::plugins::queue_file_action(&owner, call, file.name)
            }
            FileCall::Import(handle) => self.import_file(&owner, handle),
        }
    }
}
