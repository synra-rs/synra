use super::{Gesture, Operation, PageUpdate, PluginPage};
use crate::{Activation, ViewSession};
use anyhow::{Context, Result, ensure};

impl PluginPage {
    /// Freeze the current controls before queueing. The worker looks up the binding again.
    pub fn activate(
        &mut self,
        event: &Activation,
    ) -> Result<impl Future<Output = PageUpdate> + use<>> {
        ensure!(
            matches!(
                self.session()
                    .and_then(ViewSession::view)
                    .and_then(|v| v.component(event.node())),
                Some(
                    crate::view::Component::Button { .. }
                        | crate::view::Component::Navigation { .. }
                        | crate::view::Component::RequestFile { .. }
                )
            ),
            "此控件需要额外输入"
        );
        self.session.take_activation(event).context("按钮已失效")?;
        self.submit(Operation::Activate {
            revision: self.revision,
            node: event.node(),
            gesture: Gesture::Press,
        })
    }

    /// A draft belongs to the editor until this explicit action consumes its publication.
    pub fn submit_text(
        &mut self,
        event: &Activation,
        text: String,
    ) -> Result<impl Future<Output = PageUpdate> + use<>> {
        let Some(crate::view::Component::EditText { max_bytes, .. }) = self
            .session()
            .and_then(|s| s.view())
            .and_then(|v| v.component(event.node()))
        else {
            anyhow::bail!("输入控件已失效")
        };
        ensure!(
            crate::view::valid_submission(&text, *max_bytes),
            "请输入不超过 {max_bytes} 字节的单行文本"
        );
        self.session
            .take_activation(event)
            .context("输入控件已失效")?;
        self.submit(Operation::Activate {
            revision: self.revision,
            node: event.node(),
            gesture: Gesture::Submit(text),
        })
    }
}
