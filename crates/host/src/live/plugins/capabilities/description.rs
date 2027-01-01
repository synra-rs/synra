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
                "在手机前台控制已授权的电脑，离开页面即停止",
                "Control a permitted computer while this page is in the foreground.",
            ),
            ReadClipboard => lang.text(
                "点击插件按钮时读取手机剪贴板文字，插件可将文字发送到已配对设备。",
                "Read clipboard text on a button press and allow the plugin to send it to a paired device.",
            ),
            PasteClipboard => lang.text(
                "将收到的文字自动粘贴到前台窗口，不会按回车。",
                "Paste received text into the foreground window without pressing Enter.",
            ),
            SendSelection => lang.text(
                "允许已配对设备直接获取前台文件管理器中选中的一个文件，无需再次确认。已授权快捷键时，必要时会按 Ctrl+C 并替换剪贴板。仅在可信网络中使用。",
                "Allow paired devices to get one selected file without confirmation. With shortcut permission, Ctrl+C may replace the clipboard. Use only on trusted networks.",
            ),
            ShareSelection => lang.text(
                "允许已配对设备直接获取前台窗口选中的文字，无需逐次确认。连接未加密。",
                "Allow paired devices to receive selected text without further prompts over an unencrypted connection.",
            ),
            ReadSelection => lang.text(
                "允许请求选中的文字。未授权直接分享时需逐次确认。连接未加密。",
                "Request selected text over an unencrypted connection. Requires confirmation unless direct sharing is granted.",
            ),
            SimulateKeys => lang.text(
                "允许已配对设备向当前前台窗口直接发送预设快捷键。",
                "Let paired devices send preset shortcuts directly to the foreground window.",
            ),
            OpenApplication => lang.text(
                "共享允许列表中的应用名称和编号，启动前需要本机确认。可在设置中管理列表。",
                "Share registered app names and IDs. Launches require your approval. Manage the list in Settings.",
            ),
            OpenUrl => lang.text(
                "允许已配对设备直接在默认浏览器打开 HTTPS 链接",
                "Let paired devices open HTTPS links directly in your default browser.",
            ),
            WriteClipboard => lang.text(
                "允许插件直接替换本机剪贴板文本",
                "Allow this plugin to replace clipboard text directly.",
            ),
            ControlPointer => lang.text(
                "允许已配对设备直接控制鼠标，可随时停止",
                "Let paired devices control the pointer directly. Stop at any time.",
            ),
            SendFile => lang.text(
                "发送你为指定设备选择的文件，或取消本插件的发送",
                "Send files you select for a device or cancel this plugin’s transfers",
            ),
            ReceiveFile => lang.text(
                "接收配对设备上同一插件发来的文件，普通来件需逐次确认",
                "Receive files from the same plugin on a paired device with your approval",
            ),
            CancelTransfer => lang.text("取消本插件自己的传输任务", "Cancel this plugin’s own transfers"),
            ListFiles => lang.text("查看本插件保存的文件信息", "List this plugin’s saved files"),
            ImportFile => lang.text("导入你选择的文件到本插件", "Import files you choose into this plugin"),
            ExportFile => lang.text("将本插件的文件另存到你选择的位置", "Export private copies to a destination you choose"),
            OpenFile => lang.text("使用系统应用打开本插件的文件", "Open private files with a system app"),
            RevealFile => lang.text("在文件管理器中定位本插件的文件", "Locate private copies in the file manager"),
            RemoveFile => lang.text("删除本插件保存的副本", "Delete this plugin’s private copies"),
            ReadTransfer => lang.text(
                "读取本插件的传输进度和结果",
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
