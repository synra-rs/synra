use super::*;
use crate::InstallReview;
use anyhow::ensure;

impl Desk {
    pub(in crate::live) fn decide(&self, action: TransferAction) -> Result<()> {
        use TransferAction::*;
        use TransferState::*;
        let id = match action {
            Later(id) | Inspect(id) | Accept(id) | AcceptAndInstall(id) | Decline(id)
            | Cancel(id) => id,
        };
        let mut ledger = self.ledger.lock();
        let entry = ledger
            .active
            .iter_mut()
            .find(|e| e.row.id == id)
            .ok_or_else(|| anyhow::anyhow!("接收请求已失效"))?;
        let row = &mut entry.row;
        if matches!(action, Cancel(_)) {
            ensure!(
                matches!(row.status, Requesting | Receiving) && !entry.approved,
                "任务已结束或正在取消"
            );
            row.status = Cancelling;
            entry.socket.cancel();
        } else {
            ensure!(
                row.status.awaiting() && Instant::now() < row.deadline,
                "请求已处理或过期"
            );
            match action {
                Later(_) => row.deferred = true,
                Decline(_) => row.status = Declined,
                Inspect(_) => {
                    ensure!(row.status == Pending && row.is_plugin(), "只能审核插件包");
                    entry.inspect = true;
                    row.status = Receiving;
                }
                Accept(_) => {
                    ensure!(row.status == Pending, "请单独确认安装权限");
                    row.status = Receiving;
                }
                AcceptAndInstall(_) => {
                    ensure!(
                        row.status == Reviewing && row.review.is_some() && entry.inspect,
                        "请先核对插件身份和权限"
                    );
                    entry.approved = true;
                    row.status = Receiving;
                }
                Cancel(_) => unreachable!(),
            }
        }
        drop(ledger);
        self.changed.notify_all();
        self.notify();
        Ok(())
    }

    // The connection worker holds the verified candidate. Waiting releases the
    // ledger lock and never occupies the plugin manager or a database connection.
    pub(in crate::live) fn review_install(
        &self,
        id: RequestId,
        review: InstallReview,
        waiting: &mut dyn FnMut() -> bool,
    ) -> Result<()> {
        let mut ledger = self.ledger.lock();
        let entry = ledger
            .active
            .iter_mut()
            .find(|e| e.row.id == id)
            .ok_or_else(|| anyhow::anyhow!("安装请求已失效"))?;
        ensure!(
            entry.inspect && entry.row.status == TransferState::Receiving,
            "接收已取消"
        );
        entry.row.review = Some(Arc::new(review));
        entry.row.status = TransferState::Reviewing;
        entry.row.deferred = false;
        self.notify();
        while let Some(entry) = ledger.active.iter_mut().find(|e| e.row.id == id) {
            if entry.row.status != TransferState::Reviewing {
                ensure!(
                    entry.approved && entry.row.status == TransferState::Receiving,
                    "安装未获确认"
                );
                return Ok(());
            }
            let left = entry.row.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                entry.row.status = TransferState::Expired;
                break;
            }
            drop(ledger);
            let connected = waiting();
            ledger = self.ledger.lock();
            if !connected {
                if let Some(entry) = ledger
                    .active
                    .iter_mut()
                    .find(|e| e.row.id == id && e.row.status.active())
                {
                    entry.row.status = TransferState::Cancelling;
                }
                anyhow::bail!("发送方已断开");
            }
        }
        anyhow::bail!("安装请求已失效")
    }

    pub(in crate::live) fn confirmed_grants(&self, id: RequestId) -> Option<Arc<InstallReview>> {
        self.ledger
            .lock()
            .active
            .iter()
            .find(|e| e.row.id == id && e.approved && e.row.status == TransferState::Receiving)
            .and_then(|e| e.row.review.clone())
    }

    pub(in crate::live) fn declined(&self, id: RequestId) -> bool {
        self.ledger.lock().active.iter().any(|e| {
            e.row.id == id
                && matches!(
                    e.row.status,
                    TransferState::Declined | TransferState::Expired
                )
        })
    }

    pub(in crate::live) fn installation_error(&self, id: RequestId) {
        if let Some(entry) = self
            .ledger
            .lock()
            .active
            .iter_mut()
            .find(|e| e.row.id == id && e.row.status == TransferState::Receiving)
        {
            entry.row.status = if entry.approved {
                TransferState::InstallFailed
            } else {
                TransferState::InvalidPackage
            };
        }
    }
}
