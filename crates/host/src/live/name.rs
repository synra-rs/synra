//! Serialize a rename with profile shutdown and other user decisions. A draft
//! belongs to the name the user saw, never to an arbitrary later snapshot.
use super::{Event, Host, Language};
use anyhow::{Context, Result, ensure};
use synra_core::{MAX_DISPLAY_NAME_LEN, NameError, check_display_name};
use synra_store::sqlite::now_ms;

impl Host {
    pub const NAME_BYTES: usize = MAX_DISPLAY_NAME_LEN;

    pub(super) fn check_name(name: &str, lang: Language) -> Result<String> {
        ensure!(
            !name.contains(['\u{2028}', '\u{2029}']),
            lang.text("名称必须是单行文本", "Enter a single line.")
        );
        check_display_name(name).map_err(|error| match error {
            NameError::Empty => {
                anyhow::anyhow!(lang.text("请输入设备名称", "Enter a device name."))
            }
            NameError::TooLong { .. } => match lang {
                Language::Chinese => anyhow::anyhow!("名称不能超过 {MAX_DISPLAY_NAME_LEN} 字节"),
                Language::English => {
                    anyhow::anyhow!("Device names can use up to {MAX_DISPLAY_NAME_LEN} bytes.")
                }
            },
            _ => anyhow::anyhow!(lang.text(
                "名称包含不支持的字符",
                "The name contains unsupported characters."
            )),
        })
    }

    /// Call off the UI thread. The next snapshot, handshake and discovery
    /// response use the committed name without restarting the network.
    pub fn rename(&self, expected: &str, name: &str) -> Result<String> {
        let lang = self.language();
        let checked = Self::check_name(name, lang)?;
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        ensure!(!state.stop.is_cancelled(), "宿主正在停止");
        ensure!(!state.name_overridden, "设备名称已由启动配置指定");
        let mut identity = state.kernel.lock().identity().clone();
        ensure!(
            identity.display_name == expected,
            lang.text(
                "设备名称已变化，请重新核对",
                "Device name changed. Check the latest name."
            )
        );
        if expected == checked {
            return Ok(checked);
        }
        // No networking lock across SQLite. Only publish after a successful write.
        identity
            .rename(&state.db.lock(), &checked, now_ms())
            .map_err(|_| {
                state.journal.record(Event::RenameFailed);
                anyhow::anyhow!(lang.text(
                    "未能保存设备名称，请检查资料目录",
                    "Could not save the name. Check the profile folder."
                ))
            })?;
        state.kernel.lock().rename_self(&checked)?;
        state.report(Event::Rename);
        Ok(checked)
    }
}
