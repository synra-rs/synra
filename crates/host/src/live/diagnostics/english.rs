use super::{Description, Event};
use crate::Language;

impl Event {
    pub fn describe_in(self, language: Language) -> Description {
        let base = self.describe();
        if language == Language::Chinese {
            return base;
        }
        let (message, detail) = match self {
            Self::HomeReady => (
                "Home ready",
                "Desktop rendered a host snapshot without waiting for the plugin catalog.",
            ),
            Self::Started => (
                "Host started",
                "Events are kept in memory for this session.",
            ),
            Self::Interrupted => (
                "Interrupted session detected",
                "The process may have exited unexpectedly or been stopped by the system.",
            ),
            Self::SafeMode => (
                "Plugins paused in safe mode",
                "Repeated interruptions detected. Disable suspect plugins before restoring the others.",
            ),
            Self::RecoveryUnavailable => (
                "Session record unavailable",
                "Plugins are paused. Check the profile folder, permissions and disk space.",
            ),
            Self::Stopped => ("Host stopped", "Connections closed and workers stopped."),
            Self::Scan => (
                "LAN scan requested",
                "The active discovery service handles the scan.",
            ),
            Self::ScanCancelled => (
                "Scan cancelled",
                "Background discovery continues. Existing devices are kept.",
            ),
            Self::ScanFinished => ("Scan finished", "Background discovery continues."),
            Self::ScanFailed => (
                "Could not broadcast the scan. Check the network and retry.",
                "All broadcast attempts failed. Background discovery and pairings are unchanged.",
            ),
            Self::Rename => (
                "Device renamed",
                "Discovery and pairing will use the new name.",
            ),
            Self::LocaleChanged => (
                "Language updated",
                "Language preference saved for Synra and plugins.",
            ),
            Self::LocaleFailed => (
                "Could not save language",
                "Check profile permissions and disk space.",
            ),
            Self::ThemeChanged => (
                "Appearance updated",
                "This profile now uses the selected theme.",
            ),
            Self::ThemeFailed => (
                "Could not save appearance",
                "Check profile permissions and disk space.",
            ),
            Self::RenameFailed => (
                "Could not save device name",
                "Check profile permissions and disk space.",
            ),
            Self::Paired => ("Devices paired", "Pairing saved in this profile."),
            Self::Cancelled => ("Pairing canceled", "This device withdrew the request."),
            Self::Blocked => ("Device blocked", "Unblock it from the device list."),
            Self::Unblocked => ("Device unblocked", "Pair again to communicate."),
            Self::HistoryRemoved => (
                "Device history removed",
                "Devices can appear nearby again if rediscovered.",
            ),
            Self::Forgotten => (
                "Device unpaired",
                "Transfers and controls for this device have stopped.",
            ),
            Self::Declined => ("Pairing declined", "This device declined the request."),
            Self::Refused => (
                "The other device declined pairing",
                "Check with the other person before retrying.",
            ),
            Self::PairTimeout => (
                "Pairing request expired",
                "Check that both devices are online and try again.",
            ),
            Self::PairStore => (
                "Could not save pairing",
                "Check profile access, disk space and the status of both devices.",
            ),
            Self::PairInvalid => (
                "Invalid pairing response",
                "Pairing was not saved. Check both app versions and try again.",
            ),
            Self::PairConnect => (
                "Pairing connection failed",
                "Check the other device and local network access.",
            ),
            Self::PairReply => (
                "Could not send pairing response",
                "Check the network connection and pairing status on both devices.",
            ),
            Self::DiscoveryStore => (
                "Could not save discovery data",
                "Check profile permissions and disk space.",
            ),
            Self::DeviceRead => (
                "Could not read device information",
                "Check access to the profile folder.",
            ),
            Self::Listener => (
                "Device listener error",
                "Check network access and local listening permissions.",
            ),
            Self::WorkerStart => (
                "Could not handle connection",
                "Check system resources and reconnect.",
            ),
            Self::WorkerExit => (
                "Connection handler stopped unexpectedly",
                "The connection has ended.",
            ),
            Self::AuditLost => (
                "Plugin audit may be incomplete",
                "Some entries could not be saved or pruned. Check disk space and profile access.",
            ),
            Self::PluginRead => (
                "Could not load plugins",
                "Check the plugin folder and refresh.",
            ),
            Self::PluginChanged => (
                "Plugin operation complete",
                "Check the current status in Plugins.",
            ),
            Self::PluginInstalled => ("Plugin update installed", "The plugin is not running."),
            Self::PluginReactivated => (
                "Plugin updated and reactivated",
                "The new version is running.",
            ),
            Self::PluginActivationFailed => (
                "Plugin updated but activation failed",
                "Check the error in Plugins and retry activation.",
            ),
            Self::PluginFailed => (
                "Plugin operation failed",
                "Check the source, permissions and status in Plugins.",
            ),
            Self::PluginReply => ("Plugin response failed", "Check the connection and retry."),
            Self::SelectionUnavailable => (
                "Cannot preview selection",
                "Select one line in a supported window, up to 500 characters and 1024 bytes.",
            ),
            Self::SelectionApproved => (
                "Selection approved",
                "Check the receipt on the requesting device.",
            ),
            Self::SelectionFailed(issue) => return issue.describe(language),
            Self::ShortcutSent => ("Shortcut sent", "Check the result in the target window."),
            Self::ApplicationStarted => (
                "Application started",
                "Each launch request requires separate approval.",
            ),
            Self::UrlDispatched => (
                "Link sent to the system",
                "Check the default browser to see whether the page loaded.",
            ),
            Self::ClipboardWritten => (
                "Copied to this clipboard",
                "You can revoke clipboard access in Plugins.",
            ),
            Self::DeviceEvent => (
                "Device change notification failed",
                "Plugins can request the device list again.",
            ),
            Self::Received => ("Transfer complete", "File verified."),
            Self::TransferStopped => ("Transfer canceled or declined", "No file was saved."),
            Self::TransferExpired => (
                "Transfer request expired",
                "Ask the sender to send it again.",
            ),
            Self::TransferFailed => (
                "Transfer failed",
                "Check the connection and disk space before retrying.",
            ),
        };
        Description {
            level: base.level,
            message,
            detail,
        }
    }
}
