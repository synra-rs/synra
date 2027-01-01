# Synra 共享设备页试点

Windows 的 [device_pilot](../../crates/desktop/examples/device_pilot.rs) 与 Android 的 [PilotActivity](./src/main/java/com/synra/pilot/PilotActivity.java) 都使用 [DevicePage](../../crates/app-ui/src/devices/mod.rs)。窗口宽度决定显示列表和详情双栏，或只显示当前一栏。桌面正式应用也复用设备列表模型、行组件及插图。

## 试用范围

两个预览入口使用真实宿主、局域网发现和持久化配对。第一次打开会创建独立身份，页面顶部显示本机名称。只开放设备页，当前入口没有插件管理或文件传输界面。

- Windows 直接打开 `Synra-Pilot.exe`，资料保存在 `%LOCALAPPDATA%\SynraDevicePilot`。关闭窗口会停止这个预览宿主。
- Android 安装 `Synra-Pilot.apk`，应用名为「Synra 预览」，包名 `com.synra.pilot`。支持 API 26 及以上的 ARM64 和 x86_64。资料保存在应用自己的 `noBackupFilesDir/profile`。可覆盖第 3 步预览包，正式应用的资料独立。
- 同一台设备同时只运行一个发现服务。先完全退出其他 Synra 实例，桌面端包括托盘，手机端必要时在系统设置里停止旧应用。两端连接同一可信局域网，允许本地网络访问。通知权限只影响后台提醒。

## 试用步骤

1. 打开两个预览入口，点击「扫描设备」。选择「附近」里与对方顶部名称一致的设备。取消扫描只会停止这一次主动扫描。
2. 在详情点击「发起配对」，核对两端名称、设备 ID 和六位配对码。接收端确认后检查双方的「已配对」，重新打开应用应保留配对关系。也可先尝试拒绝、撤回及屏蔽。
3. 测试提醒时先将手机切到后台，再从电脑发起请求。通知只用于返回应用，配对操作需要在页面内完成。服务随进程存活，系统终止进程后需要重新打开应用。
4. 在任一端解除配对，确认另一端也回到「附近」。若对方离线，重新发现后会重试。可立即重新发起配对。若一端还保留旧记录，需核码确认替换。对方离线后等发现地址过期，或重启本机预览应用。在「曾见」移除单项，或从更多菜单清空。即使列表有筛选，确认框核对的也是全部曾见记录。配对、屏蔽和附近设备均保留。

## 宿主与页面

- 应用层负责打开资料。Windows 持有 `Arc<Host>`，Android 使用 [SynraApplication](../app/src/main/kotlin/com/synra/app/SynraApplication.kt) 的进程级宿主。仅试点构建开启 `synra-mobile/device-pilot`，把 JNI 适配器静态链接到同一个 `libsynra_mobile.so`。脚本从该产物生成 UniFFI 绑定。
- Android 通过 `MobileHost.bindDevicePage()` 绑定同一个宿主，Activity 重建时校验所有者。GPUI 窗口订阅整份快照，后台通知只读订阅独立于表面。AccessKit 使用进程持有的无障碍视图，重建时重新挂载。
- 两端的 [共享命令](../../crates/app-ui/src/devices/state.rs) 都在工作线程调用宿主，确认绑定会话、关系和原始目标，配对响应绑定请求 ID。界面仅从新快照更新设备关系。

## 构建

按[Android 构建要求](../README.md)准备 JDK、SDK、NDK 和相邻 Core。试点使用工作区的 Rust 1.100.1。进入应用仓库根目录运行以下命令。

```powershell
rustup target add --toolchain 1.100.1 aarch64-linux-android x86_64-linux-android
./scripts/gpui-pilot.ps1
```

只构建单端可指定 `-WindowsOnly` 或 `-AndroidOnly`。调试产物位于 `target/gpui-pilot`。脚本不安装 APK。Android 入口通过 `-PgpuiPilot` 启用，Gradle 默认只包含原应用。

## 运行测试

```powershell
cargo test --locked -p synra-app-ui -p synra-desktop -p synra-host -p synra-ui -p synra-mobile --all-features -- --test-threads=1
./android/gradlew.bat -p android -PgpuiPilot :pilot:lintDebug :pilot:assembleDebugAndroidTest
```

在专用模拟器上先授予试验包运行时权限，再安装 `pilot-debug-androidTest.apk`。用目标序列号运行 `adb -s <serial> shell am instrument -w com.synra.pilot.test/androidx.test.runner.AndroidJUnitRunner`。测试通过无障碍节点触发扫描和取消，重建 Activity 后通过输入代理模拟拼音组合和中文上屏。双向配对可按[模拟器联调](../peer.md)使用端口转发，无法代替真机广播检查。真实输入法候选栏和 TalkBack 语音需另测。

## 平台边界与已知限制

- [GPUI Mobile 固定提交](https://github.com/itsbalamurali/gpui-mobile/tree/247d46235e3f5b09db8ef69c216d5ce3b354ce4e)提供托管渲染线程、输入代理与 AccessKit。构建脚本从锁定源码生成 Java 桥接，将 Activity 基类换为 AndroidX ComponentActivity，保持 JNI 回调类名。第三方授权文件在生成目录 `build/generated/deviceHost/LICENSE-gpui-mobile`。
- JNI 符号和唯一的原生 Surface 转换集中在 `native/src/bridge.rs`。GPUI 接收相对 Surface 的坐标。旋转和切后台仅重建表面，原生窗口的引用由 NDK 管理。
- 固定的 `accesskit_android 0.7.5` 在空字符串计算末尾索引时依赖回绕。仅这个依赖的开发构建使用与发行版相同的回绕行为。升级时检查其文本差异算法，移除临时配置后重跑中文输入测试。
- 本阶段只覆盖单指操作和一个前台窗口。已在 Android 15 x86_64 的 Lavapipe 模拟器运行。SwiftShader 模拟器曾在冷启动后退出，原因未确定。ARM64 真机的 GPU、触摸、输入法和系统返回行为仍需实际验证。
