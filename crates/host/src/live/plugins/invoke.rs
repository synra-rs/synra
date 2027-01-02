//! Dispatch a trusted local request to a declared action in one running plugin.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use synra_plugin_api::payload::{self, PayloadSchema};
use synra_plugin_host::{CallBudget, CallOutcome, Work};
use synra_protocol::{PluginId, TraceId};
use synra_store::sqlite::now_ms;

use super::{Command, Host, Manager, PluginKey};

impl Host {
    /// Invoke a manifest action off the UI thread. The returned JSON comes from
    /// this guest only. A queued send still needs a separate business reply.
    pub fn invoke_plugin(&self, key: PluginKey, name: &str, args: Value) -> Result<Value> {
        synra_plugin_api::manifest::validate_action_name(name)?;
        payload::check_budget(&args)?;
        let (reply, wait) = async_channel::bounded(1);
        self.request_plugin(Command::Invoke(key, name.to_owned(), args, reply))?;
        wait.recv_blocking().context("插件服务已停止")?
    }
}

impl Manager {
    pub(super) fn invoke(&self, key: PluginKey, name: &str, args: &Value) -> Result<Value> {
        let (id, approved, enabled) = self.current(key)?;
        ensure!(approved && enabled, "插件没有运行许可或已停用");
        let version = self
            .db
            .active_plugin(id.as_str())?
            .context("插件没有安装版本")?;
        let cached = self.manifest(&id, &version.version)?;
        let action = cached
            .manifest
            .actions
            .iter()
            .find(|a| a.name == name)
            .context("插件未声明此动作")?;
        if let Some(schema) = &action.args {
            PayloadSchema::compile(schema)?.validate(args)?;
        }
        let work = Work::InvokeAction {
            name: name.to_owned(),
            args_json: args.to_string(),
        };
        let result = self.call_guest(&id, &work, || true)?;
        let output = result.into_result().map_err(|e| anyhow::anyhow!("{e}"))?;
        ensure!(
            output.len() <= payload::MAX_PAYLOAD_BYTES,
            "动作返回内容过大"
        );
        let value = if output.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&output)?
        };
        payload::check_budget(&value)?;
        if let Some(schema) = &action.returns {
            PayloadSchema::compile(schema)?.validate(&value)?;
        }
        Ok(value)
    }

    pub(super) fn call_guest(
        &self,
        id: &PluginId,
        work: &Work,
        current: impl FnOnce() -> bool,
    ) -> Result<CallOutcome> {
        let runtime = self.runtime.as_ref().context("插件未启动")?;
        call_guest(runtime, id, work, current)
    }
}

pub(super) fn call_guest(
    runtime: &parking_lot::Mutex<synra_core::dispatch::PluginSet>,
    id: &PluginId,
    work: &Work,
    current: impl FnOnce() -> bool,
) -> Result<CallOutcome> {
    let set = synra_core::dispatch::PluginSet::ready(runtime, id);
    // An event may have discarded the instance while this worker waited for the set.
    ensure!(current(), "插件页面已关闭");
    let quota = set.quota(id).context("插件未激活")?;
    Ok(synra_core::dispatch::PluginSet::call_shared(
        set,
        id,
        work,
        CallBudget::from_quota(&quota),
        synra_core::reading_millis(now_ms()),
        Some(TraceId::new()),
    )?)
}
