//! Trusted host copy for both installation review and runtime consent.
//! Show the raw grant separately and label any plugin-supplied reason.
use super::Capability;
use crate::Language;

impl Capability {
    pub fn description(&self, lang: Language) -> &'static str {
        use super::CapabilityKind::*;
        match self.kind {
            ReadLocal => lang.text("读取此插件的本地数据", "Read this plugin’s local data"),
            WriteLocal => lang.text(
                "写入和删除此插件的本地数据",
                "Write and delete this plugin’s local data",
            ),
            LocalStorage => lang.text(
                "读写此插件的本地数据",
                "Read and write this plugin’s local data",
            ),
            Devices => lang.text(
                "查看未屏蔽的已配对设备",
                "View paired devices that are not blocked",
            ),
            Send if self.name == "device:send:*" => lang.text(
                "可向所有未屏蔽的已配对设备发送消息，包括今后配对的设备。连接未加密。",
                "Send messages to all unblocked paired devices, including future pairings. Connections are unencrypted.",
            ),
            Send => lang.text(
                "此权限仅允许向下方标识对应的已配对设备发送消息。连接未加密。",
                "This permission allows messages only to the paired device identified below. The connection is unencrypted.",
            ),
            Input => lang.text(
                "在手机前台请求远端输入，需要两端确认",
                "Request remote input from a foreground phone app. Both devices must confirm.",
            ),
            ReadSelection => lang.text(
                "允许请求预览原窗口选区。你逐次确认后，插件能读取并发送该段文字。连接未加密。",
                "Allow selection requests. Once approved, the plugin can read and send the previewed text over an unencrypted connection.",
            ),
            SimulateKeys => lang.text(
                "允许请求固定快捷键。每次都需核对原窗口和按键，确认后会切回该窗口。",
                "Review each preset shortcut and its original window before switching back and sending.",
            ),
            OpenApplication => lang.text(
                "共享允许列表中的应用名称和编号，启动前需要本机确认。可在设置中管理列表。",
                "Share registered app names and IDs. Launches require your approval. Manage the list in Settings.",
            ),
            OpenUrl => lang.text(
                "允许已配对设备请求打开 HTTPS 链接，每次都需你查看网址并确认",
                "Let paired devices request an HTTPS link. Review each address before opening.",
            ),
            WriteClipboard => lang.text(
                "允许已配对设备请求写入本机剪贴板，每次都需你查看内容并确认",
                "Let paired devices request a clipboard write. Review and approve each text first.",
            ),
            ControlPointer => lang.text(
                "接收远端指针操作，每次连接仍需你在本机同意",
                "Receive pointer input with your approval for each connection",
            ),
            SendFile => lang.text(
                "发送你为指定设备选择的文件，或取消本插件的发送",
                "Send files you select for a device or cancel this plugin’s transfers",
            ),
            ReadTransfer => lang.text(
                "读取本插件的发送进度和结果",
                "Read progress and results of this plugin’s transfers",
            ),
            Emit => lang.text(
                "在本机发布此插件声明的事件",
                "Publish events declared by this plugin on this device",
            ),
            Subscribe => lang.text(
                "接收本机及已配对设备发来的匹配事件",
                "Receive matching events from this device and paired devices",
            ),
            WatchDevices => lang.text(
                "接收已配对设备的变化提醒，需要设备列表权限",
                "Watch paired devices. Requires device list access.",
            ),
            Log => lang.text("记录插件日志元数据", "Record plugin log metadata"),
            Unavailable => lang.text("当前宿主尚未提供此能力", "Unavailable on this host"),
        }
    }
}

#[test]
fn sending_scope_is_explicit_even_if_the_plugin_provides_a_different_reason() {
    let mut cap = Capability {
        name: "device:send:*".into(),
        kind: super::CapabilityKind::Send,
        optional: true,
        granted: false,
        reason: Some("only my laptop".into()),
    };
    assert!(cap.description(Language::Chinese).contains("所有"));
    assert!(
        cap.description(Language::English)
            .contains("future pairings")
    );
    cap.name = format!("device:send:{}", crate::DeviceId::new());
    assert!(cap.description(Language::Chinese).contains("仅允许"));
    assert!(cap.description(Language::English).contains("only to"));
}
