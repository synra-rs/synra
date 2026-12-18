//! A verified receipt, never byte progress alone, proves delivery.
use std::fmt;

use synra_core::SessionError;
use synra_protocol::session::TransferAbortReason;

use crate::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncFailure {
    NotSent,
    Stopped,
    PeerDeclined,
    Unconfirmed,
}

impl SyncFailure {
    pub(super) fn during_send(error: &SessionError, all_acknowledged: bool) -> Self {
        match error {
            SessionError::Aborted {
                reason: TransferAbortReason::UserCancelled | TransferAbortReason::PeerRejected,
            } => Self::PeerDeclined,
            SessionError::Aborted { .. } => Self::Stopped,
            // Core only sends Complete after every distinct block is acknowledged.
            // From that point on the peer may have saved the package before we lost the reply.
            _ if all_acknowledged => Self::Unconfirmed,
            _ => Self::Stopped,
        }
    }

    pub fn message(self, lang: Language) -> &'static str {
        match self {
            Self::NotSent => lang.text(
                "插件包未发送。请检查插件状态和设备连接后重新确认。",
                "Package not sent. Check the plugin and device connection, then confirm again.",
            ),
            Self::Stopped => lang.text(
                "插件包传输已中止。请检查设备连接和插件状态后重试。",
                "Transfer stopped. Check the connection and plugin before retrying.",
            ),
            Self::PeerDeclined => lang.text(
                "对方已拒收或取消接收插件包。",
                "The recipient declined or cancelled the transfer.",
            ),
            Self::Unconfirmed => lang.text(
                "未确认送达。请先核对对方的接收记录，避免重复发送。",
                "Delivery unconfirmed. Check the recipient’s transfer history before resending.",
            ),
        }
    }
}

impl fmt::Display for SyncFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message(Language::Chinese))
    }
}

impl std::error::Error for SyncFailure {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_receipt_differs_from_incomplete_transfer_and_explicit_refusal() {
        for error in [SessionError::Cancelled, SessionError::TimedOut] {
            assert_eq!(
                SyncFailure::during_send(&error, false),
                SyncFailure::Stopped
            );
            assert_eq!(
                SyncFailure::during_send(&error, true),
                SyncFailure::Unconfirmed
            );
        }
        let abort = |reason| SessionError::Aborted { reason };
        assert_eq!(
            SyncFailure::during_send(&abort(TransferAbortReason::DigestMismatch), true),
            SyncFailure::Stopped
        );
        assert_eq!(
            SyncFailure::during_send(&abort(TransferAbortReason::PeerRejected), false),
            SyncFailure::PeerDeclined
        );
    }
}
