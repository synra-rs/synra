//! Validate each rendered tree before exposing a revision to the UI.
use super::*;

impl Page {
    pub(super) fn read(&mut self, manager: &Manager, call: ViewCall) -> Result<Frame> {
        // Detach first so an invalid read cannot leave old controls actionable.
        let previous = self.tree.take();
        let CallOutcome::View { root, nodes } = self.call(manager, call)? else {
            bail!("无法读取插件页面");
        };
        let tree = Tree { root, nodes }
            .validate_for(&self.bindings, self.components)
            .inspect_err(|_| self.lease.close())
            .context("页面校验失败")?;
        if let Some((_, _, binding, _)) = tree.navigation(false)
            && self.toolbar.as_deref() != Some(binding)
        {
            self.lease.close();
            bail!("插件工具栏操作未声明");
        }
        if let Some(view) = previous.filter(|old| **old == tree) {
            self.tree = Some(view.clone());
            return Ok(Frame {
                file_action: None,
                sync: None,
                revision: self.revision,
                view,
            });
        }
        self.publish(Arc::new(tree))
    }

    pub(super) fn publish(&mut self, view: Arc<View>) -> Result<Frame> {
        ensure!(self.lease.active(), "插件页面已关闭");
        self.revision = self.revision.checked_add(1).context("页面修订耗尽")?;
        self.tree = Some(view.clone());
        Ok(Frame {
            file_action: None,
            sync: None,
            revision: self.revision,
            view,
        })
    }
}
