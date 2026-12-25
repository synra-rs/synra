# Synra

原生桌面应用使用 Rust 和官方 GPUI，桌面组件由 Synra 维护。默认启动独立的设备宿主，支持局域网发现、配对、屏蔽和本地设备管理。无需插件即可配对，可在任意页面确认来件。

[Android 原生预览](./android/README.md)使用 Kotlin、Compose 与相同的 Rust 宿主。已接入设备配对、插件包审核、一次授权、启停与原生插件面板。Android 15 模拟器与 Windows 测试宿主已跑通双向同步和签名 Hotkey 回执。[联调步骤](./android/peer.md)使用本机转发和按键记录器，真机与系统按键仍待验证。

## 在 Windows 上运行

[Windows x64 预览安装包](./packaging/windows/README.md)提供独立的 NSIS 构建与隔离安装测试。运行和调试应用无需安装。

仓库根目录是 Cargo workspace。[联调版本](./scripts/native-revisions.ps1)统一记录 Windows 与 Android 工作流使用的 Core、SDK 和插件提交。将版本表指定的 [Core](https://github.com/synra-rs/synra-core) 放在相邻的 `../synra-core`。宿主和打包 CLI 使用 `core`，Synra 插件 SDK 使用 `synraSdk`，三个示例插件的 SDK 使用 `demoSdk`。Starter、Hotkey、Touchpad 均可在选中电脑后点「检查对端安装与权限…」，仅在确认对方未安装时提供同步入口。新模板的 SDK 版本记录在生成的 Cargo.toml 中。

`rust-toolchain.toml` 选用 Rust 1.100.1。Windows 需要 MSVC C++ 构建工具和 Windows SDK。Release 构建需要 SDK 的 `fxc.exe`，参阅 [GPUI Windows 构建说明](https://gpui.rs/docs/platforms/windows/)。

```powershell
cargo run --locked -p synra-desktop
cargo run --locked -p synra-desktop -- --profile D:\SynraProfiles\test
cargo run --locked -p synra-desktop -- --profile D:\SynraProfiles\test "D:\插件包\示例 插件.synra"
cargo run --locked -p synra-desktop -- --profile D:\SynraProfiles\test "synra://share?text=Hello+Synra"
cargo run --locked -p synra-desktop -- --demo 10000
cargo build --locked --release -p synra-desktop
```

- 默认使用系统本地数据目录的 `SynraNative` 子目录。Windows 下为 `%LOCALAPPDATA%\SynraNative`。`--profile <目录>` 可指定独立资料目录。每份资料只允许一个宿主使用。检测到没有原生标记的既有数据库时会拒绝启动。
- 实时模式按 Ctrl+4 打开设置，选择“修改名称”，按 Ctrl+S 保存。输入上限为 64 个 UTF-8 字节，保存时去掉首尾空白。局域网发现和后续配对使用新名称，设备 ID 与配对关系保留。启动配置指定的名称只读，不覆盖已保存的名称。
- 编辑名称、审计保留天数或插件来源时，按 Esc 或跳转到其他页面会先确认未保存的修改。再次按 Esc 返回编辑，草稿保留。保存失败后可修正并重试，目标页保持不变。
- Ctrl+4 中的语言可选跟随系统、简体中文或 English，默认按启动时的系统首选语言匹配中文或英语，无匹配时用英语。`ui.locale` 按资料保存。环境变量 `SYNRA_LOCALE=system`、`zh-CN` 或 `en` 仅覆盖本次启动，此时语言只读。新打开的插件页面和后续的 `env_locale` 查询使用生效语言，插件自有内容由插件翻译。
- Windows 实时模式下，Ctrl+4 → 系统入口可查看托盘、唤醒快捷键和当前用户的登录启动项。托盘或快捷键不可用时可以重试。只有点击“注册登录启动”才写入带引号的当前程序路径。登录时使用默认资料，不带本次启动参数。安装位置变化或同名项内容不符时不会覆盖，请从原安装中移除。注册后仍需在“Windows 启动应用”核对系统是否允许启动。
- 设置中的外观可选深色、浅色、跟随系统。默认深色，选择保存在当前资料的 `ui.theme`。可在启动进程前设置 `SYNRA_THEME=system`、`light` 或 `dark`，此时外观只读，用户偏好保留。插件界面复用宿主配色，插件没有注入样式的入口。
- 首页「收件箱」汇总待处理、传输中和已完成的任务。可按提示发现设备、添加插件或检查权限。只有一个待授权插件时直接查看详情，有多个时进入待授权列表。跳转不会自动批准。
- 在 Ctrl+3 的已安装插件详情中选择「收藏到首页」。仅带界面的插件支持收藏。运行中可从首页直接打开，未授权或停用时进入管理。收藏随资料保存，卸载会取消收藏。安全模式下收藏入口只进入管理，无法更改收藏。
- 在 Ctrl+3 的插件详情打开「额度与审计」，可查看运行时的资源上限和受权限检查的调用。记录按插件 ID 保存，停用或卸载不会清空。清空当前插件的记录需要确认。Ctrl+4 的「审计保留天数」默认 14 天，支持 1 到 3650 天。缩短保留期会永久删除过期记录，影响当前资料中的所有插件。
- 在设置中选择“查看事件”进入运行诊断，Ctrl+F 聚焦搜索，Esc 返回。可展开、按级别过滤、暂停或跟随最新事件。只保留本次运行最近 512 条。按 Ctrl+Enter 查看展开的事件，未展开时查看最新匹配项。在弹层按 Ctrl+C 复制单条，Esc 返回搜索。列表中的复制和导出使用当前筛选结果，导出请选择新文件名。诊断事件不包含设备名、路径、插件输入或原始错误。顶部的配对、接收和插件状态始终跟随宿主。
- Windows 实时模式可在启动时传入一个本机盘符路径的 `.synra` 包，或把单个包拖入主窗。首次启动和已有窗口都先显示文件名和目录。选择“查看并审核”后才读取包，核对权限后点击“安装并启用”即可授予本机可用的声明权限并运行插件。选择“忽略”或等待 2 分钟会丢弃请求。同一路径待处理时合并。安装版可加入「打开方式」，不改变默认应用。
- Windows 还支持 `synra://share?text=...` 或 `synra://share?url=...`。值按 UTF-8 表单编码，最多 4096 字节。点击「查看」才显示正文，「复制全文」才写入剪贴板。URL 和文件名都按纯文本处理。不会自动打开链接、安装插件或发送给设备。分享、设备链接与插件包共用 4 个待处理位置，两分钟后失效。命令行可能被系统或启动方记录，避免通过深链传递秘密。
- Windows 按 Ctrl+4 可复制本机设备链接。在另一台电脑打开 `synra://device?id=<设备 UUID>`。未发现时可点「扫描查找」，发现后点「查看设备」定位。链接仅含设备 ID，不能证明身份，不会自动扫描或配对。
- 异常退出后，下次启动会在导航下方提示。若最近 5 分钟内启动的会话中有 3 次未正常结束且未确认，安全模式会暂停全部插件。仍可配对、收取附件或停用、撤权、卸载插件。选择“下次启动恢复插件”后，退出 Synra 再打开，仍启用的插件才会运行。若提示退出记录不可用，请检查资料目录中的 `native-session.json` 和可用空间。
- Windows 上再次启动同一份资料会唤醒已有主窗。托盘注册成功时，关窗保留后台连接，左键点击托盘图标、右键选择“显示 Synra”或按 Ctrl+Shift+Space 可恢复主窗。选择窗口或托盘菜单中的“退出 Synra”停止宿主。
- 底部提示说明关窗行为和快捷键可用性。托盘初始化失败时关窗退出。若关窗时才检测到托盘失效，本次保留主窗，再次关闭退出。快捷键冲突不影响配对。演示和快照窗口不注册这些系统入口。
- 在同一可信局域网的两台设备上运行程序，允许本地网络通信。宿主通过 UDP 32101 发现设备，用动态 TCP 端口处理配对和附件提议。进入设备页，选择附近设备，点击“发起配对”，两边核对六位码后由接收方决定。
- Ctrl+2 进入设备页。「已配对」「附近」「曾见」「已屏蔽」互斥。「附近」仅包含近期发现且未配对、未屏蔽的设备，「曾见」保留暂时找不到的未配对设备。演示与快照模式将「附近」和「曾见」合并显示为「未配对」。
- 点击「扫描设备」临时提高发现频率，点击「取消扫描」仅结束本轮扫描。后台发现继续运行，已有的设备记录保留。扫描可以重试，结果仍按设备 ID 合并。
- 解除配对或解除屏蔽时，请在弹窗中核对名称和设备 ID。默认选中「取消」。按 Tab 切换，Esc 返回。解除配对会中断与该设备的传输。
- “附近可见”仅表示近期收到了设备地址。屏蔽阻止新的配对请求，解除屏蔽不会自动配对。解除配对只清除本机关系，再次配对前另一端也需解除。配对不授予插件权限。
- `--demo` 显示 8 条样例记录。`--demo 0` 测空列表，`--demo 10000` 测虚拟列表。设备列表获得焦点后，Home 和 End 跳到首尾，Page Up 和 Page Down 按当前视口翻页。搜索框保留原有编辑按键。仅在此模式下显示本地插件预览。
- `--snapshot <文件>` 以只读方式加载指定的 Synra SQLite 快照。使用独立导出的完整快照。不会搜索旧版资料目录，也不会创建快照文件或对其执行迁移。此模式隐藏演示插件。
- 演示和快照模式均不启动监听。刷新会重新读取当前来源，再次点击可取消等待。快照无法提供实时在线状态，详情显示“未检测”。
- 实时模式点击顶部「搜索」，或按 Ctrl+K（macOS 用 ⌘K）。焦点在输入框外时也可按 `/`。按名称或 ID 查找本机设备、已安装插件，也可用中英文搜索页面和设置。↑↓ 或 Tab、Shift+Tab 切换结果，Enter 定位，Esc 关闭。全局查询留在本机。插件列表加载失败时按 F5 重试。选择设备或插件会清除对应列表的筛选并定位详情，不会自动配对、授权或启用插件。
- 实时模式默认进入首页，Ctrl+1 返回首页，Ctrl+2 进入设备页。在设备页按 Ctrl+F 聚焦设备搜索，方向键切换设备，Esc 清空查询或退出插件预览。Tab 和 Shift+Tab 移动焦点，Enter 或空格激活按钮。

## 附件接收

1. 只在可信网络中测试。普通来件使用明文，设备 ID 无法单独证明身份。请向对方核实设备、来源地址、文件名与大小。
2. 宿主只提示已配对且未屏蔽的设备 ID 发来的普通附件。新请求会唤醒隐藏的 Windows 主窗，不会自动同意。当前页弹窗逐件确认，Esc 或「稍后处理」将请求留在收件箱，120 秒未处理则拒绝。最多同时处理 3 项。
3. 选择「接收」后才创建独立目录，保存到 `<资料目录>/inbox/received-<请求编号>/file-<原文件名>`。同名文件分开存放。取消、断线、解除配对和校验失败会清理未完成的文件。
4. 各页面显示进度和取消入口，收件箱保留本次运行最近 32 条结束记录。重启后历史清空，已保存的文件仍在收件箱。宿主不自动打开文件。主动获取的单个文件沿配对验证的加密连接返回，免二次确认，详见[获取选中文件](./android/README.md#获取选中文件)。
5. Windows 实时模式按 Ctrl+4 → 系统入口 → 文件接收提醒。默认开启，按资料保存到 `transfers.notifyOnReceive`。普通文件校验并保存后，Synra 通过托盘提交提醒，不显示文件名、设备名或路径。密集完成的接收可能共用一次提醒。托盘不可用或系统静音时仍可查看收件箱。关闭提醒不影响请求唤醒和逐次确认，重新开启不补发。

普通构建支持从原生插件页面选择文件。宿主在独立确认页显示插件 ID、配对设备、设备 ID、文件名和大小。Esc 放弃本次选择。发送后仍需对端同意接收。Android 插件页通过系统选择器发起，收到的文件可从[文件收件箱](android/README.md#普通附件)另存。Windows 可以从系统打开插件包和接收分享链接。Android 可通过文件管理器或分享面板[导入插件包](android/README.md#从其他应用打开插件包)。

## 本地 Wasm 插件

使用默认启动方式或 `--profile`。接受含 Wasm 组件的 `.synra` 包，可以声明原生页面，不接收旧 Web UI。`--demo` 的计数器是独立的控件示例。

按 Ctrl+3 进入插件页。Ctrl+F 聚焦当前页的搜索框。已安装列表在本机匹配名称、ID、发布者和描述，可叠加「待授权」或「运行中」筛选。↑↓ 切换插件，Enter 聚焦列表，Tab 进入详情操作。Esc 从列表返回查询框，再按 Esc 可依次清空查询和状态筛选。目标卸载后需要重新选择。

1. 点击“选择插件包”。检查来源、插件 ID、版本、发布者和权限。未签名包无法验证作者身份，只在了解来源时继续。点击“安装并启用”即同意本机支持的全部声明权限，包括可选权限。
2. 安装后插件直接运行。缺少必需能力时无法启用。已安装但尚未授权的插件默认选中可用权限，点“保存并启用”即可。重启后宿主会尝试加载已启用的插件。
3. 宿主提供插件私有存储、已配对且未屏蔽的设备列表、日志元数据、本机事件和定向设备消息。没有接入的能力显示“暂不支持”。插件不能广播。Windows 的远程指针接收还需要[每次确认](#原生触点和指针接收)。
4. 停用后可调整授权、卸载或选择更高版本的包升级。升级须保持发布者 ID 和签名指纹一致，未签名包也必须重新审核。手动升级时重新核对新版本权限，确认后按新的声明授权并启动。撤销权限会停止运行，卸载还会删除插件文件及该插件的本地数据。
5. Ctrl+4 → 插件更新，可配置按空格分隔的 npm 站点和 `static:` 静态目录。手动检查会向这些来源发送所选插件 ID。已停用且签名有效的插件可选择「下载并审核」。桌面端只接受与元数据同源的包，核对摘要、签名和版本后再展示实际权限。取消会保留原安装。
   桌面端默认仅通知。配置来源后，插件列表首次就绪时及之后每 5 分钟判断哪些插件到期，通常每个插件每天查询一次，查询会向来源发送已安装插件 ID。选择关闭或进入安全模式可停用后台检查。选择自动升级时，仅接受由原受信密钥签名、未新增权限并符合版本策略的更新。
6. Ctrl+4 → 发布者密钥可查看当前资料记录的发布者、签名指纹、决定和使用该密钥的插件。与发布者核对后可选择信任、吊销或重置。Esc 取消确认，再按一次返回设置。安全模式下只读。
7. 信任密钥不授予插件权限。吊销会停用所有使用该指纹的插件，并结束相关的远程指针会话。卸载插件保留密钥决定，重置不会自动启用插件。首版每个发布者 ID 记录一把密钥，暂不支持换钥。
8. Ctrl+3 → 发现插件。返回已安装列表可点击「返回已安装」或按 Esc，两边分别保留查询。没有来源时可先输入查询，进入来源设置，保存后返回。按 Enter 或点击「搜索」才会发送查询。npm 来源支持关键词和留空浏览，静态目录只支持完整 ID，例如 `@acme/note`。点击「下载审核」后会重新核对来源、版本和签名。下载新插件或升级包时，在插件页点击「取消下载」或按 Esc。取消期间等待当前网络读取或校验结束，随后可以重试。核对权限后点击「安装并启用」或「升级并启用」。

### 打开插件窗口

从首页收藏或 Ctrl+3 的详情选择「打开插件」。同一个插件在当前宿主下只打开一扇 GPUI 窗口，再次打开会请求系统激活已有窗口。主窗仍可管理设备和插件。没有界面的插件不创建窗口。

插件窗中按 Tab 和 Shift+Tab 移动焦点，Esc 优先取消发送或同步确认，否则关闭插件窗。关窗后已启用的插件仍能处理获准的后台事件。停用或撤权会结束前台会话并关闭对应窗口。

窗口失焦或不可见时会遮住内容、清除未提交的草稿和待确认操作，恢复时重新读取已授权的页面。宿主打开文件选择器期间保留这次选择，选好后仍要回到窗口核对目标和文件，明确确认才会发送。

### 填写插件表单

每页最多 8 个单行输入框。输入、撤销和输入法组词由宿主管理，只有点击“提交给插件”才把该字段的文本交给插件。刷新时保留相同字段的草稿，提交、切换目标或离开页面会清空草稿。超长或多行粘贴会被拒绝，修改后再提交。

Starter 的链接页接受 HTTPS 地址，输入和规范化后的网址均不得超过 2,048 个 UTF-8 字节。Windows 接收端需要为插件授权 `platform:open-url`。宿主校验链接后直接交给默认浏览器。回执只说明系统已接受请求，网页是否加载成功请在浏览器中查看。

Starter 的剪贴板页接受单行文本，最多 1,024 个 UTF-8 字节。[Synra 基础插件](./android/synra-plugin.md)支持手机复制电脑选区、向前台窗口粘贴多行文字、双向传文件和 Android 系统分享。Windows 接收端需要为插件授权 `platform:write-clipboard`。授权后接收端直接写入剪贴板，若要关闭，可停用后调整权限。

Windows 接收端可在设置的「允许请求启动的应用」中选择本机 `.exe` 并确认登记，最多 32 个。程序应来自固定磁盘，大小不超过 512 MiB。只登记信任的应用。更新程序后请移除旧条目并重新登记。

授予 `platform:open-path` 后，插件可以把已登记的文件名和编号发给已配对设备。Starter 通过「查询允许打开的应用」取得列表。选择应用后，接收方在首页核对本地路径并点「启动一次」。远端不能提供路径或启动参数。

读取选区和启动已登记应用仍需本机确认，30 秒后过期。链接、剪贴板写入和快捷键在独立队列执行，保留配对、插件实例和权限校验。连接未加密，仅在可信局域网使用，不要发送密码等敏感内容。

Starter 的远程诊断等待回执最多 5 秒。链接、剪贴板、选区和启动应用请求最多等待 40 秒。对端未安装插件或回执丢失时，页面会恢复操作并提示核实结果。超时后不会自动重发，原操作仍有可能在对端执行。每页用一个计时器处理最多 16 个刷新期限，最远可安排到 60 秒后。提交新计划时整批替换，关闭页面后失效。

### 创建插件

在 PowerShell 7 中使用相邻的 Core 仓库。原生插件只需一个 Rust 组件，页面通过宿主控件展示。首次运行需要下载 SDK 和依赖。

```powershell
rustup target add wasm32-unknown-unknown --toolchain 1.99.1
cargo +1.99.1 install --locked --path ../synra-core/tools/synra-plugin-cli
synra-plugin new @acme/native-demo --template native --dir native-demo
Set-Location native-demo
cargo test
synra-plugin build
synra-plugin verify --dir dist
synra-plugin pack --dir dist --out plugin.synra
```

默认模板 `headless` 没有视图，也不申请能力。两种模板的 `rust-toolchain.toml` 都指定了 Wasm 编译目标。`native` 模板包含 `src/lib.rs` 和 `src/view.rs`。选择 `plugin.synra` 并确认「安装并启用」后，打开页面可看到配对设备。停用插件，在「调整授权」中取消 `device:list`，再点击「保存并启用」。重新打开页面，计数按钮仍可用，设备列表不再显示。默认的 `.tgz` 用于注册表，桌面安装请选择 `.synra`。

只有清单中显式声明 `"optional": true` 的能力允许组件在缺少该授权时导入对应接口。宿主仍逐次校验实际权限。插件用 `host::env_can` 检查当前授权，并处理查询时可能发生的拒绝。未授权的必需导入仍会阻止启动。

在应用仓库运行 `.\scripts\native-template.ps1`，从空目录重建签名示例并在隔离的 GPUI 回环资料中检查两种授权状态、计数、刷新、撤权和卸载。脚本会清理项目与一次性密钥，截图保存在 `target/render-template`。不要把示例签名作为发布者身份证明。

### 独立 Hotkey 插件

将 [Hotkey](https://github.com/synra-rs/synra-plugin-hotkey) 检出到 `../synra-plugin-hotkey`。在本仓库运行 `.\scripts\hotkey.ps1`。使用 `-Plugin` 可指定其他路径，`-HostOnly` 跳过实窗。脚本构建未签名的 `dist/hotkey.synra`，验证两个独立实例的请求去重、乱序响应、超时、关页重开、布局保存与撤权。

Windows 安装并启用 Hotkey 后，先将电脑上的目标窗口置于前台，再在手机点击预设快捷键。宿主校验当前窗口和焦点后直接发送，无需切回 Synra。窗口切换、按键占用或目标程序权限更高时可能失败。粘贴可能执行剪贴板中的命令，请只向可信设备开放。

回环测试只记录组合键，覆盖 9 个固定快捷键及失败回执。控制端不保存目标，手机真机和真实 Windows 按键仍待验证。截图保存在 `target/render-hotkey`。

### 独立 Starter 插件

将 [Starter](https://github.com/synra-rs/synra-plugin-starter) 检出到 `../synra-plugin-starter`。在本仓库用 PowerShell 7 运行 `.\scripts\starter.ps1`，或传入 `-Plugin` 指定其路径。CLI 与 SDK 的修订分别按上面的版本固定。脚本生成未签名的 `dist/starter.synra`，用两个隔离资料进行安装、授权、配对和回执验证。`-HostOnly` 可跳过移动端绑定与实窗检查。只使用你已检查的源码和依赖。

前台从已配对电脑中明确选择目标，后台可在没有打开页面时响应诊断。GPUI 用例通过键盘检查版本、等待回执自动刷新、查看系统能力拒绝提示、更换电脑和卸载。截图保存在 `target/render-starter`。该流程不执行真实系统操作。除了预设示例，还会输入自定义链接，刷新后回放旧按钮，确认草稿未被清空且对端没有收到额外事件。

Starter 0.2.7 在初始页提供「发送文件…」。仅发送端需要安装插件并授权设备列表、设备发送、文件发送和进度读取。电脑与手机都能作为目标。发送端选择附件并确认，接收端在宿主中核对。保持插件运行，重新打开「查看文件发送记录」可跟踪或取消本次发送。只在接收端完成校验并确认后显示已送达。

Starter 在 Windows 上的选区共享需要在接收端单独授权 `platform:read-selection`。请求前先在电脑的可访问编辑器里选中一段文字。在接收端首页点击「在本机预览选区」，核对窗口路径和实际内容，再决定是否共享。限单行 500 个字符及 1024 字节，不读取剪贴板。确认后插件可读取并发送预览文字，当前连接未加密，请勿共享敏感信息。

全量运行忽略的测试时，将 `SYNRA_STARTER_PACKAGE` 指向构建出的 `starter.synra`，并将 `SYNRA_ROUNDTRIP_WASM` 指向 `.\scripts\roundtrip.ps1 -GuestOnly` 生成的 `fixtures/roundtrip/dist/plugin.wasm`。普通构建与常规测试均无需独立插件仓库。

### 原生插件页面

声明 `runtime.view` 并启用后，在详情页点击“打开插件”。使用 Tab 和 Enter 操作，Esc 返回详情。刷新会重读状态，关闭后重新打开会创建新会话。页面运行在当前插件的 Wasm 实例中，控件由宿主提供。见 `fixtures/roundtrip/src/view.rs`。

```json
{ "headless": { "artifact": "plugin.wasm", "stateful": true }, "view": { "protocol": 1, "components": { "desktop": ["selectFile"], "mobile": ["selectFile"] }, "entry": "counter", "bindings": ["increment", "attach", "checkPeer", "syncPeer"] } }
```

上面是清单的 `runtime` 字段。可在 `headless.hints` 中声明[分组、操作行和进度等布局提示](crates/host/VIEW-HINTS.md)。入口和本地事件名由插件声明。使用 `synra_plugin_sdk::export!(Guest, views)`，实现打开、读取、交互和关闭。无页面插件沿用 `export!(Guest)`，SDK 自动给出不可用的页面响应。只有交互可以调用产生外部效果的宿主能力，仍需相应权限。

后台事件或动作执行后，宿主通知该插件的可见页面合并重读。撤权直接中断页面等待，重开后的页面忽略旧通知和点击。设备变更仍须声明事件并获得对应权限。发送进度只通知有 `file:transfer:read` 的当前发送插件。页面内容没变时保留原有控件。前台文件选择和确认优先，后台通知不会替用户操作。刷新出错时可手动重试。

Windows 关闭到托盘时丢弃未确认的文件选择和同步请求，清空页面并暂停刷新。唤醒时重新核对权限，读取仍在运行的插件。插件失权或实例异常退出后旧按钮立即失效，需重新打开。

## 无界面插件通讯

从可信宿主代码在后台调用 `Host::invoke_plugin`，传入当前插件修订、清单中声明的动作和 JSON 参数。插件自行选择设备、定义事件内容、匹配响应。宿主负责检查配对、授权、目标、事件格式和期限。当前链路为明文，请只在可信网络中使用，切勿将收到的消息直接映射为系统操作。

- `device:list` 返回已配对且未屏蔽设备的 ID、名称、种类、平台和在线状态。上次连接的地址不能证明设备在线。插件应区分空列表、授权被拒和读取失败。
- 需要持续刷新时，声明 `handles` 匹配 `_synra.device.changed`，并同时申请 `event:subscribe:_synra.device.changed` 和 `device:list`。本机提示只携带空对象，收到后重新读取列表。多次变化可能合并，打开选择器时应主动查询。
- `device:send:<设备 ID>` 或 `device:send:*` 控制定向发送。只允许发送本插件声明的事件。`device_send` 成功表示进入本机发送队列。设备离线、权限失效或队列满时可立即拒绝。
- `event:subscribe:…` 控制订阅。接收插件必须已启用，声明对应的 `handles`，并在实际执行时仍然获准。`event:emit:…` 用于本机事件。订阅和发送独立授权。
- `Host::plugin_events` 分别提供对端入队结果与本机回调记录。诊断只保留近期请求、追踪 ID、目标和状态等元数据。确定业务结果还需组件收到并匹配对应响应。超时后宿主不重发。

### 通过插件发附件

用 `device:list` 读取配对设备。插件返回 `ViewNode::select_file(node, peer.id, "attach")`，其中 `attach` 必须出现在 `runtime.view.bindings`。宿主核对授权、配对和在线地址后打开系统文件选择器。确认后仅本次 `interact` 的 `event.input` 以 `ViewInput::Attachment(handle)` 携带句柄，在本次调用内消费。普通按钮没有句柄。

从打开选择器前的校验开始，选择最多有效 120 秒。超时、取消或换页后需重新选择。发送时再次核对目标和插件授权修订。已提交任务由宿主管理。示例插件自动显示最近一次发送的状态，退出页面后不保存任务 ID。

| SDK 调用 | 授权 | 结果 |
| --- | --- | --- |
| `transfer_send(handle)` | `file:transfer:send` 及绑定设备的 `device:send` | 一次性句柄换取任务 ID，目标已锁定 |
| `transfer_status(id)` | `file:transfer:read` | 当前插件对应任务的 `state`、`acknowledged`、`total` |
| `transfer_cancel(id)` | `file:transfer:send` | 请求中止。随后查终态，已完成的任务保持原结果 |

状态按 `queued`、`transferring`、`cancelling` 和终态 `completed`、`failed`、`cancelled`、`unconfirmed` 区分。只有接收端校验、保存文件并回复后才显示 `completed`。发出完成消息后，如果回执丢失、校验不通过或本机取消等待，会返回 `unconfirmed`。此时对端可能已保存，先核对对方收件箱，再决定是否重发。对端明确中止时仍返回取消或失败。记录限本次运行、同一插件与授权修订。组件得不到文件内容或本机路径。旧版带三个参数的 `transfer_send` 已移除，需要使用对应 SDK 重编译。

### 对端状态与插件同步

1. 在运行中的插件详情点击“同步到设备”，选择一台在线的已配对设备，点击“检查”。只有对方明确答复未安装，才会出现包含本机包版本、设备名称和设备 ID 的确认页。按 Esc 取消。
2. 核实设备后点击“确认发送”。宿主重新检查版本、授权、配对和地址。只传输原始清单、已安装的 Wasm 和对应的发布者签名。本地设置、密钥与授权记录留在本机。当前连接未加密，请只在可信测试环境使用。
3. 对方核对来源、插件 ID 和版本后点「接收并审核」。接收端校验配对关系、包摘要、身份、版本和签名。核对发布者、签名状态和本机将授予的权限，点「接收并启用」才安装，成功后回传回执。仅接收可信来源，不覆盖已有插件。普通附件即使后缀为 `.synra` 也不会安装。

插件使用 `device_plugin_status` 查询所选设备上自身的状态。需要 `device:list` 和对应的 `device:send` 授权。可选的具体权限须在本插件清单内声明。返回值为请求 ID，私有回调 `_synra.plugin.status.checked` 提供 `missing`、`awaitingConsent`、`disabled`、`permissionRequired` 或 `enabled`。错误单独返回，不能据此判断缺包。

从插件页面发起时，用户先点击“检查对端插件”。插件在这次交互中查询并保留设备和请求 ID。收到匹配的 `missing` 后显示“同步插件…”。用户再次点击时，插件返回 `ViewEffect::request_sync(ticket)`。见 `fixtures/roundtrip/src/view/peer.rs`。宿主只接受同一页面本次可见期间的查询，每次查询只能打开一次确认。Esc 取消后需重新检查。

桌面管理页和插件窗都会核对当前插件和收件设备。确认期间如检测到插件停用、授权修订变化、目标离线、改名或配对失效，原确认会取消。设备重新上线后请重新检查。插件选取文件后也按相同规则核对收件设备，失效后需要重新选取文件。

确认期限为缺包回执送达后 120 秒。暂停、关闭、刷新确认所属的页面或授权变化会使确认失效。无页面动作可由可信调用方通过 `Host::plan_plugin_sync` 处理，其请求 ID 无法挪用到插件页面。两条路径都由宿主决定包和目标，发送前必须由用户核对并确认。

### 两个真实组件的回环测试

需要和 Core 一致的 Rust 1.99.1 及 `wasm32-unknown-unknown` 目标。以下脚本使用相邻 Core 的 SDK 和 CLI 构建并验证 `fixtures/roundtrip`，再运行插件管理和消息测试。依赖此组件的用例在常规测试中显式跳过。

```powershell
rustup target add wasm32-unknown-unknown --toolchain 1.99.1
.\scripts\roundtrip.ps1
```

两个隔离宿主通过回环网络配对，各安装同一个包。发送端调用 `probe`，接收端插件给请求值加一并回送。发送端只接受指定设备与请求标识匹配的响应，随后发布本机完成事件。测试从双方存储核对实际结果，然后更换清单中的插件 ID 与事件命名空间，复用同一份 Wasm 再测一次。产品代码不依赖此测试包。

`targets` 用例在独立数据库写入不同平台的配对记录，验证插件读取的是设备种类。Android 和 iOS 均显示为 `mobile`，未知平台暂不返回。离线设备仍可见，屏蔽或解除配对后从列表消失。

`check` 和 `requestSync` 用例验证异步检查及请求宿主确认。覆盖切换目标、失权、超时、用户拒收、磁盘篡改、签名校验、单独收包及确认权限后启用。`--smoke-pair` 还通过真实 GPUI 窗口测试键盘选设备、取消和重新确认。

`sendFile`、`fileStatus`、`cancelFile` 用例通过真实 SDK 组件和回环连接验证传输、取消和隔离。用 `SYNRA_ROUNDTRIP_WASM` 指向重建的测试组件运行 `--smoke-pair`，可验证键盘选择文件、Esc 取消、确认发送、接收后自动显示回执、页面恢复和解除配对后移除目标。隔离夹具额外声明设备变更订阅，默认以临时文件代替系统选框的返回值。

在 Windows 图形会话中用 PowerShell 7.4 或更高版本运行 `.\scripts\roundtrip.ps1 -GuestOnly`，再运行 `.\scripts\windows-picker.ps1`。脚本会构建测试版桌面端并打开四次真实系统文件选择器。它通过 Windows UI 自动化操作测试进程自己的选框，请等待脚本结束。覆盖取消、等待超时、选取临时文件并核对回执，以及选框打开时关闭插件窗并重开。日志与 GPUI 截图保存在 `target/picker-<GUID>`。只有超时场景将选框等待缩短为 4 秒，正常选择与确认共用 120 秒。

运行 `.\scripts\measure-plugin.ps1 -Samples 20` 测量 Release 宿主。每次启动独立测试进程，使用全新资料，依次记录审核到安装、授权到激活、停用后重新启用三段耗时。各段计到宿主发布对应状态，包含等待快照的时间，排除外部构建、设备配对和人工操作。输出 `target/plugin-*.csv`，含组件摘要与每次耗时，单位为毫秒。该测试使用无窗口宿主。

## 原生触点和指针接收

Windows 局域网模式支持接收远端指针请求。对端须已配对且未被屏蔽，本机同名插件须已获信任、启用并获授 `platform:control-pointer`。授权后无需在电脑上重复确认。连接未加密，设备 ID 无法证明对方身份，仅限可信网络。可随时在窗口内按 Esc 或点“停止控制”。撤权、停用插件、解除配对或退出也会结束控制。

[Touchpad b2e120a](https://github.com/synra-rs/synra-plugin-touchpad/commit/b2e120aca73abd180718356ba9d39f148549357b) 已使用原生页面。插件选择电脑、发起请求并识别手势。宿主通过 `gestures.sample` 提交最多 8 个样本，每个样本内联最多两个触点。Android 通过宿主原生触摸区采样，手势解释留在插件中。

手机和电脑安装同一个包。手机授权 `device:list`、`device:input` 和 `device:send:*`，电脑只需 `platform:control-pointer`。手机选择电脑，点“开始控制”即可连接。失焦、切后台或点击“停止控制”都会断开。需要再次操作时，点“停止并返回”，重新选择设备。见[模拟器复验方法](./android/peer.md#触控板前台控制)。

将插件检出至相邻的 `../synra-plugin-touchpad`。运行 `.\scripts\touchpad.ps1 -HostOnly` 构建、校验和打包，回放合成轨迹并验证回环停止、两端独立授权和旧动作拒绝。还会在真实附件传输期间拖拽，并让输入连接保持打开但停止传递数据，检查接收端能否独立释放按键。测试记录器不会移动真实系统指针。已有组件和包时可单独复测。

```powershell
$env:SYNRA_TOUCHPAD_WASM = (Resolve-Path ../synra-plugin-touchpad/dist/plugin.wasm).Path
cargo test --locked -p synra-host --lib -- surface:: live::tests::pointer:: --include-ignored --test-threads=1
$env:SYNRA_TOUCHPAD_PACKAGE = (Resolve-Path ../synra-plugin-touchpad/dist/touchpad.synra).Path
cargo test --locked --release -p synra-host --all-features --lib live::tests::touchpad:: -- --ignored --nocapture --test-threads=1
```

`--smoke-pair` 还会在 GPUI 实窗验证授权后自动连接、切页后按 Esc 停止及按键释放。该模式只安装回环记录器。

## 实现边界

| crate | 持有的职责 |
| --- | --- |
| `synra-host` | 管理资料和身份、发现、监听、配对、附件确认与存储、状态快照、取消与退出。提供有界触点采样和指针接收授权。管理插件安装、授权、Wasm 实例、动作和定向事件。校验和撤销视图会话。无窗口依赖 |
| `synra-plugin-ui::view`（Core） | 约束视图结构、文本和按钮事件，输出平台无关的只读快照 |
| `synra-ui` | 统一主题、文本、按钮、状态标签、原生单行搜索框和插件输入框 |
| `synra-desktop` | 窗口与 Windows 系统入口、键盘导航、首页、设备页与插件管理、可取消的后台读取、插件节点到自建组件的映射 |

视图开放 Column、Grid、Text、Status、Button、EditText、SelectFile 和 GestureSurface。每页至多一个触摸区域，声明区域不会授予控制权限。Core 校验树结构、嵌套深度、可见文本和本地事件绑定。网格限 2 到 5 列，仅允许按钮作为直接子节点。桌面渲染器按子节点顺序映射到同一套 `synra-ui` 控件。插件无法提交脚本、样式、绘制回调或任意宿主命令。可信确认面板由宿主独立绘制。

`preview.rs` 和真实的 Wasm 页面共用渲染器。每次读取都冻结旧按钮，只有最新结果可发布。刷新失败保留只读画面，撤销会话则清空内容。事件句柄只在宿主进程内使用。打开真实插件时由工作线程调用 WIT，GPUI 只读取已校验的快照。

插件窗口的定向检查可在本地运行。先执行 `./scripts/roundtrip.ps1 -GuestOnly`，然后运行 `./scripts/windows-plugin-tests.ps1`。脚本在测试平台创建 GPUI 窗口，使用真实 Wasm 组件，检查焦点、刷新、同版本重装和双窗口释放。它会验证泄漏检测确实开启，也会检查关键用例是否执行。Windows CI 在相关 PR 和手动运行时执行这组检查。

在运行 `--smoke-pair` 前先用 `.\scripts\roundtrip.ps1 -GuestOnly` 构建测试组件，再将 `SYNRA_ROUNDTRIP_WASM` 指向 `fixtures/roundtrip/dist/plugin.wasm`，可额外验证真实插件的键盘激活、关闭和重开。该步骤会在隔离资料中自动授予测试组件声明的权限，仅使用本仓库构建的测试组件。

## 验证

在仓库根目录运行 `cargo run --manifest-path ../synra-core/Cargo.toml --locked -q -p guards -- --lines-only`，检查手写源码是否超过 300 行。测试、注释和空行计入总数。

```powershell
cargo fmt -p synra-host -p synra-ui -p synra-desktop --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo tree --locked -p synra-desktop -e normal,build
cargo tree --locked -p synra-host -e normal
```

在有 Windows 图形会话的机器上，用可选的 `smoke` 特性验证原生窗口和键盘交互。演示测试至少需要 8 条记录，生成 3 张截图。`--smoke-pair` 创建两份临时资料，仅通过回环地址收发 UDP 和 TCP 数据，核对配对码，用键盘确认配对，再拒绝和接收同名附件，逐字节核对内容。随后注入本地包路径，跳过系统选取框，用键盘验证取消安装、安装并启用、撤权、重新授权和停用。双向同步检查取消、再次确认，以及接收方确认后自动安装并启用。提供测试组件后还会检查插件独立窗口的复用、失焦恢复和关闭重开。隐藏窗口由测试驱动激活状态，文件选取使用临时文件。测试结束自动退出。真实资料和快照不可用于截图测试。

输出目录还包含未签名测试包 `activation-check.synra`。可用独立的 `--profile` 手动选择此包，核对“写入和删除此插件的本地数据”权限并点击“安装并启用”。组件将激活配置写入自身 SQLite 存储的 `activation` 键。拒绝写入时激活失败，适合核对错误状态。

```powershell
$previous = $env:SYNRA_SMOKE_DIR
$previousGuest = $env:SYNRA_ROUNDTRIP_WASM
try {
    .\scripts\roundtrip.ps1 -GuestOnly
    $env:SYNRA_ROUNDTRIP_WASM = (Resolve-Path 'fixtures/roundtrip/dist/plugin.wasm').Path
    $env:SYNRA_SMOKE_DIR = Join-Path (Get-Location) 'target/render'
    cargo run --locked -p synra-desktop --features smoke -- --demo 10000
    cargo run --locked -p synra-desktop --features smoke -- --smoke-pair
} finally {
    $env:SYNRA_SMOKE_DIR = $previous
    $env:SYNRA_ROUNDTRIP_WASM = $previousGuest
}
```

在启用 `smoke` 并设置 `SYNRA_SMOKE_DIR` 时，`--demo 10000` 还会用相同窗口分别显示 100、1,000 和 10,000 条记录，打印三组 `device-probe`，并保存 `devices-reordered.png`。它会检查重排、插入和移除时的阅读位置，以及离屏选择、翻页和下一帧前的目标变更。绘制间隔只用于定位布局回归，无法反映显示器实际呈现帧率。

自动化检查覆盖文本范围、中文查询、页面行为和回环配对。拼音输入法候选框位置、读屏、跨显示器缩放和两台物理设备互通仍需单独验证。

### Windows 进程和关窗检查

在本机交互式桌面串行运行。脚本只控制自己创建的测试子进程，使用临时回环资料，短暂注册唤醒快捷键、创建托盘和测试窗口。检查结果保存在 `target/lifecycle`。

```powershell
cargo build --locked -p synra-desktop --features smoke
.\scripts\lifecycle.ps1
```

脚本按顺序启动两个独立进程，每个进程使用临时资料。

1. 在第一个进程中验证启动项、签名密钥、设置、搜索、包审核、拖放和分享。启动项用内存实现。占用测试快捷键后释放，检查应用可以重试注册。重复唤醒、隐藏和恢复主窗 50 次，核对宿主代次和句柄数。隐藏时的配对与附件审批仍需确认。文件接收提醒只构造系统消息。销毁窗口后重新打开，最后验证托盘失效时的关窗行为。
2. 等待首个进程退出，在第二个进程中重新注册同一快捷键。此时模拟托盘不可用和快捷键冲突，父进程发送真实关窗请求，确认等待 350 毫秒的后台停止流程能完成。若开始时快捷键已被其他应用占用，脚本明确跳过注册检查。

没有可访问的 Explorer 托盘时可用 `.\scripts\lifecycle.ps1 -AllowMissingTray` 单独验证原生窗口和退出。此时脚本明确输出 `SKIP`，直接调用窗口隐藏和恢复函数，跳过真实托盘检查。实体托盘点击、菜单、系统快捷键按键和 Explorer 重启须另行验证。
