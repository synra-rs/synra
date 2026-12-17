# Android 模拟器与 Windows 测试宿主

本流程只连接本机一次性模拟器和临时资料。Windows 端运行共享宿主的 `android_peer` 示例，按键只进入内存记录器。不要在真实收件人或生产桌面上做连续点击实验。测试网络没有加密。

## 准备调试包和优化包

按 [Android 构建与签名样例](./README.md) 配好 SDK、工具链和两个相邻仓库，构建调试包、仪器测试 APK 和一次性签名 Hotkey。使用 PowerShell 7.2 以上，从应用仓库根目录执行。保持同一份插件包，重新签名会改变摘要和指纹。

```powershell
.\scripts\android.ps1 -Release
$serial = 'emulator-5580'
$avd = 'SynraP5'
.\scripts\android-release-smoke.ps1 -Serial $serial -AvdName $avd -Rounds 5
```

选择已启动的 API 35 x86_64 空白 AVD。脚本核对模拟器名称和标识，遇到已安装的 `com.synra.app` 就退出。使用 [apksigner](https://developer.android.com/tools/apksigner) 签署一份临时副本，验证签名后安装，清理临时私钥和副本。原未签名 APK 保持不变。每次采样强制停止后重启，单列系统总耗时和应用内首页就绪耗时。结果不代表真机表现。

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

## 两个方向分别测试

每个方向使用独立的空白接收方。下列命令中的编号均取自当前 `status`，不要重用旧编号。示例只审核签名 Hotkey，正常应用无需指定插件 ID。

- 手机发送。在手机上导入、授权并启用签名样例。在插件卡片选择「同步到其他设备」，先取消并确认 Windows 无接收任务。再次发送，在 Windows 输入 `decline 接收编号`。重新发送后输入 `accept 接收编号`，完成后输入 `review 接收编号`。审核前示例会逐字节比对收到的文件和命令行指定的包。
- Windows 发送。输入 `local-review` 进入本地审核。完成下方安装和授权后，输入 `send 手机完整设备ID`。手机点「插件 · 待接收」，确认来源后接收。从接收记录审核，独立决定安装、授权和启用。等待接收时示例暂停读取命令。
- Windows 安装及授权。核对身份、指纹和版本后输入 `install 审核编号`。用 `grant` 排除模拟按键后再 `enable`，在手机点「复制」，核对拒绝回执和空记录。依次执行 `revoke`、`grant-keys` 和 `enable`。再次点击，检查回执与 `status` 的记录器仅新增一次 `Ctrl+C`。撤权并重新排除模拟按键后复测。
- 收尾。示例输入 `quit`，第二终端执行 `adb -s $serial forward --remove "tcp:$port"` 和 `adb -s $serial emu redir del udp:45821`。销毁本轮专用 AVD。无需在真实手机上安装该测试副本。

## 可选的界面计时

仅在本机 API 33 以上模拟器、Release 已打开 Hotkey 并选中上述测试宿主时运行。安装调试包及其测试 APK 以提供测试运行器，不启动调试应用。`recordingPeer` 取 Windows 测试宿主 ID 的末 8 位。未传入时跳过此项。该用例只识别前台 Release 中的 `Synra Lab` 和指定后缀，测试期间不得切换应用。

```powershell
$runner = 'com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner'
$suffix = Read-Host 'Windows 测试宿主 ID 末 8 位'
adb -s $serial shell am instrument -w -e class com.synra.app.HotkeyProbe -e recordingPeer $suffix -e samples 100 -e intervalMs 0 $runner
adb -s $serial logcat -d -s SynraProbe:I
```

`intervalMs 0` 等待本次按钮禁用、重新启用及成功回执后再点。正数按最小间隔注入，忙碌期点击仍计入总数。统计起点为注入前，终点为无障碍节点中观察到按钮恢复和成功回执。包含界面刷新、节点查询和轮询成本。测试完成只表示采样已结束，另核对 `busy`、`confirmed`、`unconfirmed` 和记录器增量。单次最多 100 次，记录器单进程容量 256。
