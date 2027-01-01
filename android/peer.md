# Android 模拟器与 Windows 测试宿主

本流程只连接本机一次性模拟器和临时资料。Windows 端运行共享宿主的 `android_peer` 示例，按键只进入内存记录器。不要在真实收件人或生产桌面上做连续点击实验。普通附件和插件同步使用明文。主动获取文件使用经过配对验证的加密连接。

## 准备调试包和优化包

按 [Android 构建与签名样例](./README.md) 配好 SDK、工具链和两个相邻仓库，构建调试包、仪器测试 APK 和一次性签名 Hotkey。使用 PowerShell 7.2 以上，从应用仓库根目录执行。保持同一份插件包，重新签名会改变摘要和指纹。

```powershell
.\scripts\android.ps1 -Release
$serial = 'emulator-5580'
$avd = 'SynraP5'
.\scripts\android-release-smoke.ps1 -Serial $serial -AvdName $avd -Rounds 5
```

选择已启动的 API 35 x86_64 空白 AVD。脚本核对模拟器名称和标识，遇到已安装的 `com.synra.app` 就退出。使用 [apksigner](https://developer.android.com/tools/apksigner) 签署一份临时副本，验证签名后安装，清理临时私钥和副本。原未签名 APK 保持不变。每次采样强制停止后重启，单列系统总耗时和首次读取到首页可操作节点的耗时上限（包含无障碍树采集）。结果不代表真机表现。

调试包和优化包只能有一个运行中的发现服务。切换前停止当前测试应用。每次进程重启都需重新确认 TCP 端口。

## 配对

Android 端进入设备页，再在第一个终端执行以下命令。Windows 示例始终只监听回环。模拟器转发仅用于联调，不能验证真实局域网广播。参考 [Android Emulator 网络地址](https://developer.android.com/studio/run/emulator-networking-address)。

```powershell
$serial = 'emulator-5580'
adb -s $serial emu avd name
adb -s $serial emu redir add udp:45821:32101
Get-NetUDPEndpoint -LocalPort 45821
$package = 'android/app/build/generated/synra/fixtures/hotkey.synra'
cargo run --locked -p synra-host --features test-peer --example android_peer -- 45821 $package
```

核对 UDP 转发地址为 `127.0.0.1`。示例每两秒查询一次。输入 `status` 查看 `mobile` 和 `tcp=Ok(PORT)`，核对手机本机 ID 后，在第二个终端建立 TCP 转发。不要覆盖已有转发，也不要使用上一轮端口。

```powershell
$serial = 'emulator-5580'
$port = Read-Host '本次报告的 Android TCP 端口'
adb -s $serial forward --no-rebind "tcp:$port" "tcp:$port"
```

在手机上向 `Synra Lab` 发起配对。第一终端输入 `status` 获取请求编号和六位码，核对双方一致后输入 `pair 请求编号 六位码`。确认双方均只新增一个已配对设备。

也可用另一个空白测试资料验证 Windows 主动发起请求。确认 TCP 转发已就绪后，在示例输入 `request DEVICE`，其中 DEVICE 为本轮 `status` 返回的手机 ID。再次输入 `status` 查看 `waiting` 行。对照手机上的六位码后在手机确认。执行 `quit` 退出示例，并移除本次建立的 TCP、UDP 转发。共享 GPUI 试点只需配对步骤。

## 两个方向分别测试

每个方向使用独立的空白接收方。下列命令中的编号均取自当前 `status`，不要重用旧编号。示例只审核签名 Hotkey，正常应用无需指定插件 ID。

- 手机发送。在手机上导入、授权并启用签名样例。在插件卡片选择「同步到其他设备」，先取消并确认 Windows 无接收任务。再次发送，在 Windows 输入 `decline 接收编号`。重新发送后输入 `accept 接收编号`，完成后输入 `review 接收编号`。审核前示例会逐字节比对收到的文件和命令行指定的包。
- Windows 发送。输入 `local-review` 进入本地审核。完成下方安装和授权后，输入 `send 手机完整设备ID`。手机确认来源后点「接收并审核」，核对发布者和权限后选择「接收并启用」，核对插件直接进入可用状态。等待接收时示例暂停读取命令。
- Windows 安装及授权。核对身份、指纹和版本后输入 `install 审核编号`。用 `grant` 排除模拟按键后再 `enable`，在手机点「复制」，核对拒绝回执和空记录。依次执行 `revoke`、`grant-keys` 和 `enable`。再次点击，检查回执与 `status` 的记录器仅新增一次 `Ctrl+C`。撤权并重新排除模拟按键后复测。
- 收尾。示例输入 `quit`，第二终端执行 `adb -s $serial forward --remove "tcp:$port"` 和 `adb -s $serial emu redir del udp:45821`。销毁本轮专用 AVD。无需在真实手机上安装该测试副本。

## 验证获取电脑文件

准备独立的手机测试资料和同版本的 Synra 插件。将配对步骤中的 Windows 命令替换为以下命令。
`--synra` 接受一个明确指定的测试文件，用它模拟前台选中的单个文件。测试宿主不会读取资源管理器或剪贴板。

```powershell
$selected = 'android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk'
Get-FileHash $selected
cargo run --locked -p synra-host --features test-peer --example android_peer -- 45821 ../synra-plugin-synra/dist/synra.synra --synra $selected
```

1. 建立 UDP 和 TCP 转发，核对六位码并配对。Windows 端输入 `local-review`，再通过 `status` 查看插件 ID、版本和审核编号。
2. 仅对本次构建的测试包执行 `synra install 审核编号`。确认插件运行后输入 `synra send 手机完整设备ID`。在手机审核插件包、核对权限并启用。
3. 在手机点「传文字和文件」和「获取电脑文件」。确认直接保存，未出现普通接收弹窗或 APK 安装界面。从「我的文件」查看记录，核对字节数与另存副本的 SHA-256 摘要。
4. 使用 `synra revoke` 撤销授权，检查再次获取不会写入文件。输入 `quit` 并移除转发。

## 可选的界面计时

仅在本机 API 33 以上模拟器、Release 已打开 Hotkey 并选中上述测试宿主时运行。安装调试包及其测试 APK 以提供测试运行器，不启动调试应用。`recordingPeer` 取 Windows 测试宿主 ID 的末 8 位。未传入时跳过此项。该用例只识别前台 Release 中的 `Synra Lab` 和指定后缀，测试期间不得切换应用。

```powershell
$runner = 'com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner'
$suffix = Read-Host 'Windows 测试宿主 ID 末 8 位'
adb -s $serial shell am instrument -w -e class com.synra.app.HotkeyProbe -e recordingPeer $suffix -e samples 100 -e intervalMs 0 $runner
adb -s $serial logcat -d -s SynraProbe:I
```

`intervalMs 0` 等待本次按钮禁用、重新启用及成功回执后再点。正数按最小间隔注入，忙碌期点击仍计入总数。统计起点为注入前，终点为无障碍节点中观察到按钮恢复和成功回执。包含界面刷新、节点查询和轮询成本。测试完成只表示采样已结束，另核对 `busy`、`confirmed`、`unconfirmed` 和记录器增量。单次最多 100 次，记录器单进程容量 256。

## 双向附件

使用「获取选中文件」步骤中以 `--synra` 启动的测试端。两端安装并启用同一 Synra 插件，允许收发文件。将该构建的插件包同时作为普通测试文件，检查普通文件无法触发安装。

```powershell
$package = '../synra-plugin-synra/dist/synra.synra'
adb -s $serial push $package /sdcard/Download/sample.bin
```

1. 在手机插件页向 Synra Lab 选择 sample.bin。取消确认，检查 Windows 的 `status` 没有新增传输。再次选择并确认，在 Windows 输入 `accept-file 请求编号`，收到后用 `verify-file 请求编号` 比对全部字节。核对手机回执。
2. 手机停留在任一页面。Windows 输入 `send-file 手机设备ID`，在测试发送器的 12 秒期限内确认接收。检查只出现文件操作。重启手机应用，从「我的文件」另存到空白下载目录，核对摘要。再删除应用内副本，核对导出的文件仍在。
3. 文件与包的接收命令分开。拒收普通附件用 `decline-file 请求编号`。Windows 测试资料随 `quit` 清理，在退出前完成比对。

```powershell
Get-FileHash -LiteralPath $package
adb -s $serial shell sha256sum /sdcard/Download/hotkey.synra
```

## 区分模拟器网络与应用耗时

仅在本机空白 SynraP5 上比较。保持原来的 Windows 测试宿主、配对、签名包与 Android TCP 转发。不要对真实桌面或其他模拟器运行。以下日志仅包含阶段和单调时钟，不记录插件内容、输入或凭据。

1. 先按上文使用模拟器 UDP 转发完成配对，打开热键并选中记录器。执行 `adb -s $serial shell setprop log.tag.SynraPanel DEBUG`，在终端一记录 `status` 的初始计数。
2. 用下面的批量模式采样。正常路径采用 800 ms 间隔。一次只采集一批，结束后立即保存日志。回执较快时，连续两次无障碍读取可能都看不到等待状态，逐次确认模式会报告未确认。
3. 比较路径时仅移除上文配置的 `adb -s $serial emu redir del udp:45821`。在新终端执行 `.\scripts\android-loopback.ps1 -Serial emulator-5580 -Seconds 180`。脚本只转发本机示例的发现报文到模拟器内的回环地址，让应用通过 adb reverse 连接同一台 Windows 测试宿主。看到第一条发现应答后，在两端核对设备在线且身份未变，按相同步骤重新测量。可将间隔缩短至 200 ms。结束后脚本释放 reverse，手动恢复原 UDP 规则或直接收尾。
4. 核对两次记录器增量和失败数。每组必须有独立的注入、提交、分发、变更通知、页面更新和绘制，末次 UI 有匹配回执。批量模式不根据上次显示的文字推断单次成功。单进程记录器容量 256 次，开始前要留足空间。操作期间不切换窗口。完成后执行 `adb -s $serial shell setprop log.tag.SynraPanel INFO`。

```powershell
$since = adb -s $serial shell date +%s
adb -s $serial shell am instrument -w -e class com.synra.app.HotkeyProbe -e recordingPeer $suffix -e batch true -e samples 100 -e intervalMs 800 $runner
$log = "target/batch-$since.log"
adb -s $serial logcat -d -v epoch -s SynraProbe:I SynraPanel:D |
    Where-Object { $_ -match '^\s*(\d+)\.' -and [long]$Matches[1] -ge [long]$since } |
    Set-Content -LiteralPath $log
.\scripts\android-timing.ps1 -Path $log -Samples 100 | Format-Table
```

计时单位毫秒。`SubmitToUpdate` 从应用提交到宿主返回变更树，`SubmitToDraw` 计到这棵树第一次执行绘制，`InputToDraw` 还包括注入和输入处理。绘制回调早于物理屏幕显示。遇到歧义、缺项或顺序重叠时保留原始日志并调查。模拟器结果仅用于定位，真机仍需单列。

## 触控板前台控制

使用一次性 `SynraP5` 模拟器和空白应用资料。此测试只记录指令。先退出其他 `android_peer` 实例。构建调试 APK 后在应用仓库执行以下命令，序列号按本机实际值替换。

```powershell
.\scripts\touchpad.ps1 -HostOnly
$serial = 'emulator-5582'
$package = (Resolve-Path ../synra-plugin-touchpad/dist/touchpad.synra).Path
adb -s $serial push $package /sdcard/Download/touchpad.synra
cargo run --locked -p synra-host --features test-peer --example android_peer -- 45821 $package --touchpad
```

1. 启动 Android 应用。新终端运行 `.\scripts\android-loopback.ps1 -Serial emulator-5582 -Seconds 540`，此路径不另建 UDP 转发。等应答后，在示例中用 `status` 查手机端口。按上文建立 adb forward 并核对配对码。脚本限时，超时需重新启动。
2. 示例输入 `local-review`，再输入 `status`。确认是本次构建的 `@synra-plugin/touchpad`。这个本地包未签名，仅供隔离测试。输入 `touch install 请求ID`。等待安装后依次执行 `touch grant`、`touch enable`，每步用 `status` 检查。授权仅包含 `platform:control-pointer`。如需从录制端同步同一包，配对后输入 `touch send 手机完整设备ID`，在模拟器审核来源和权限。
3. 手机端导入同一个包，点「安装并启用」。选择 Synra Lab 后点「开始控制」，宿主直接发起连接。
4. 用 `touch` 查看会话及手机 ID。确认收到 `Created`，无需手动同意。先测试轻点和滑动，再轻点后立即按住并拖动。看到 `LeftDown` 后切到手机桌面，检查 `Released` 与 `Ended`，恢复应用不应自动连接。
5. 新会话分别验证手机停止、`touch stop 会话ID` 和 `touch revoke`。每次都重新核对会话 ID。结束时输入 `quit`，等转发脚本退出，移除本次的 adb forward 并核对 reverse 已清理。

### 单独验证前台控制的取消时机

Android 的控制请求从手机端确认前就能取消。窗口失焦、Activity 暂停、用户停止和触摸页移除都会撤销本次请求。即使连接仍在工作线程里，或用户立即回到前台，也必须重新发起请求。

安装同一次构建的调试 APK 和仪器测试 APK，在专用 API 33 以上模拟器执行。测试使用真实的 Android 触控确认对话框和延迟返回的本地连接。分别在连接期间暂停 Activity 和弹出另一个窗口，检查旧连接被停止且无法续期。不会向系统注入鼠标输入。

```powershell
adb -s $serial shell am instrument -w -e class com.synra.app.GestureForegroundTest com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
```

本机另用已构建的 Touchpad 包复测 Rust 端在建连前、等待同意期间和拖拽中的取消。两个宿主走回环 TCP，接收端记录输入与释放。测试独立于模拟器。

```powershell
$env:SYNRA_TOUCHPAD_PACKAGE = (Resolve-Path '../synra-plugin-touchpad/dist/touchpad.synra').Path
cargo test --frozen -p synra-host --all-features --lib foreground_revocation -- --ignored --test-threads=1
```

## Android 多指和回执测量

需要 API 33 以上的临时 `SynraP5` 或 `SynraPilot`。使用后者时给 `android-loopback.ps1` 加上 `-AvdName SynraPilot`。按上文用 `android-release-smoke.ps1` 安装一次性签名的优化版，另安装同次构建的调试 APK 和仪器测试 APK 提供测试运行器。只启动优化版应用。示例和配对步骤同上一节。测量前在应用仓库运行下列命令。

```powershell
$serial = 'emulator-5582'
adb -s $serial shell setprop log.tag.SynraTouch DEBUG
```

每项测试都在手机重新选择目标并开始控制，用 `touch` 核对会话。在另一个终端运行下列命令，把 `$peer` 设置为示例输出的完整 `host` 值。测试期间保持优化版控制页面在前台。

```powershell
.\scripts\android-touch.ps1 -Serial $serial -Peer $peer -Trace multi
```

测试完成后在示例输入 `touch check multi`。它消费本次记录并检查顺序，允许后到检查前不要执行会取走记录的裸 `touch`。每次只测一项，切换时将两条命令中的 `multi` 换成同一个名称。

| 名称 | 预期 |
| --- | --- |
| `multi` | 双指轻点、滚动、单击后按住拖拽，系统取消后释放一次 |
| `third` | 第三指进入，后续清理前已结束，零条指针命令 |
| `palm` | 第二指以取消标志抬起，第一指抬起前已结束，零条指针命令 |
| `clicks` | 24 次独立轻点对应 24 个左击和 24 次确认 |
| `motion` | 约两秒内注入 120 个移动事件，水平往返两次，无点击 |

慢回执对照在批准前执行 `touch delay 40`，记录器每条命令增加 40 ms 等待。下一次正常测试前执行 `touch delay 0`。该延迟不改变生产端。记录器最多缓冲 256 条事件，测试间必须取走记录。

`SynraTouch` 默认关闭。测量结束后执行 `adb -s $serial shell setprop log.tag.SynraTouch INFO`。计时只记录本次控制的汇总，最多覆盖前 1024 个交给插件的样本。`anchorMs` 是对时调用耗时，`bracketMaxUs` 是取回回执时最长的宿主调用区间。`ackUs` 取合并范围最新的样本，`oldestAckUs` 取最早生成命令的样本。`dispatchUs` 覆盖采样后到宿主取出批次，`guestCallUs` 覆盖整批插件调用，`frameUs` 覆盖采样到请求入网。报告不含触点、命令参数、设备标识和令牌。
