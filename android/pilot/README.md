# Synra 共享设备页试点

Windows 的 [device_pilot](../../crates/desktop/examples/device_pilot.rs) 与 Android 的 [PilotActivity](./src/main/java/com/synra/pilot/PilotActivity.java) 都使用 [DevicePage](../../crates/app-ui/src/devices/mod.rs)。窗口宽度决定显示列表和详情双栏，或只显示当前一栏。桌面正式应用也复用设备列表模型、行组件及插图。

## 试用范围

两个试验入口都只使用内存数据。默认 12 条记录，其中 7 条曾见。扫描把一条曾见记录标为附近，取消扫描保留原数据。重置可恢复初始状态。没有网络发现、真实配对、文件传输、插件或自启动功能。

- Windows 直接打开 `Synra-Pilot.exe`，拖窄窗口看单栏。中键点击一条曾见记录，按 Esc 取消，或 Tab 后用 Enter 确认。
- Android 安装 `Synra-Pilot.apk`，应用名为「Synra 预览」，包名 `com.synra.pilot`。支持 API 26 及以上的 ARM64 和 x86_64。不会替换常规应用。
- 两端都可以选择「已配对」，在更多菜单选择「清空失效」。确认框应核对全部 7 条曾见记录。确认后切回「全部」应剩 5 台。重置后可继续测试单条移除、搜索、深浅色和扫描。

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

在已安装试验包的专用模拟器上安装 `pilot-debug-androidTest.apk`。用目标序列号运行 `adb -s <serial> shell am instrument -w com.synra.pilot.test/androidx.test.runner.AndroidJUnitRunner`。测试通过无障碍节点定位并注入触摸，通过系统输入代理模拟拼音组合和中文上屏。真实输入法候选栏和 TalkBack 语音需另测。

## 平台边界与已知限制

- [GPUI Mobile 固定提交](https://github.com/itsbalamurali/gpui-mobile/tree/247d46235e3f5b09db8ef69c216d5ce3b354ce4e)提供托管渲染线程、输入代理与 AccessKit。构建脚本从锁定源码生成 Java 桥接，将 Activity 基类换为 AndroidX ComponentActivity，保持 JNI 回调类名。第三方授权文件在生成目录 `build/generated/bridge/LICENSE-gpui-mobile`。
- JNI 符号和唯一的原生 Surface 转换集中在 `native/src/bridge.rs`。GPUI 接收相对 Surface 的坐标。旋转和切后台仅重建表面，原生窗口的引用由 NDK 管理。
- 固定的 `accesskit_android 0.7.5` 在空字符串计算末尾索引时依赖回绕。仅这个依赖的开发构建使用与发行版相同的回绕行为。升级时检查其文本差异算法，移除临时配置后重跑中文输入测试。
- 本阶段只覆盖单指操作和一个前台窗口。已在 Android 15 x86_64 的 Lavapipe 模拟器运行。SwiftShader 模拟器曾在冷启动后退出，原因未确定。ARM64 真机的 GPU、触摸、输入法和系统返回行为仍需实际验证。
