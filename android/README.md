# Synra Android

默认应用 `:app` 与 Windows 共用 [GPUI 工作区](../crates/app-ui/src)。首页、设备、插件、设置、消息、确认弹窗及插件界面均在同一份 Rust 代码中维护。适配层使用 [GPUI Mobile](./native/Cargo.toml) 托管在 `ComponentActivity` 的 `SurfaceView` 上。

- [SynraApplication](./app/src/main/kotlin/com/synra/app/SynraApplication.kt) 持有唯一的生产宿主。`MobileHost.bindWorkspace` 将同一个宿主交给工作区。窗口重建只重绑表面、输入和系统回调。
- [MainActivity](./app/src/main/java/com/synra/app/MainActivity.java) 转发窗口、返回键、键盘、鼠标和原始触摸。输入代理及 AccessKit 回调从锁定的上游源码生成。升级上游时复查 JNI 名称、父类替换和 R8 保留规则。
- [Android 适配层](./native/src) 仅负责平台事件及系统能力。主界面、插件内容和审核层由 GPUI 绘制。系统选择器、通知、触点捕获及启动前的权限提示使用 Android 原生组件。

## Windows 构建

使用 PowerShell 7、JDK 21、Visual Studio C++ 工具、Rustup 和 Android SDK。设置 `JAVA_HOME` 与 `ANDROID_HOME`。Cargo 从 crates.io 获取[联调版本表](../scripts/native-revisions.ps1)指定的 Core 和插件 CLI。安装 SDK Platform 37.0、Build Tools 36.0.0、Platform Tools 与 NDK 28.2.13676358。

在仓库根目录运行以下命令。生成器与 Android 动态库统一使用仓库工具链。两者从同一个 `Cargo.lock` 读取 UniFFI 0.33.0。

```powershell
rustup toolchain install 1.100.1 --profile minimal --target aarch64-linux-android,x86_64-linux-android
cargo test --locked -p synra-mobile -- --test-threads=1
.\scripts\android.ps1
.\android\gradlew.bat -p android :app:lintDebug
```

- 脚本构建 arm64-v8a 和 x86_64，生成 Kotlin 和 Swift 绑定，打包后检查包名、测试资源、每个 ABI 的宿主与 JNA 动态库、所有原生库的 ELF 架构和 [16 KiB 对齐](https://developer.android.com/guide/practices/page-sizes)。不会自动安装、发布或上传包。
- 预览版标识为 `com.synra.app.nativepreview`。默认 APK 位于 `android/app/build/outputs/apk/debug/app-debug.apk`。最低 API 26（Android 8.0），目标 API 37。只在可信局域网测试，文字和插件同步使用明文。
- 加 `-NativeOnly` 仅构建双架构库并生成绑定。Rust 源码或绑定配置改变、执行 Gradle clean 后，重新运行脚本。生成文件留在 `android/app/build/generated/synra` 和 `target/mobile-swift`。
- `-Release` 生成未签名的 `com.synra.app` 包。它与旧应用正式标识相同。不要将其直接安装到存有旧资料的设备上。
- 新建资料由进程级容器持有，保存在 `noBackupFilesDir/profile`。首次运行的名称取设备 ID 的末尾 8 位。宿主重启保留身份、替换会话代次。仅在前台持有 Wi-Fi 组播锁。
- Android 17 及以上先请求[局域网权限](https://developer.android.com/privacy-and-security/local-network-permission)。授权后启动发现。进程内单独订阅待处理请求，后台通知只提示用户回到应用核对。

## 本机设置与设备

从「设备」发起扫描，在两端核对配对码。「清空失效」需要确认，范围为全部曾见设备。在设置复制本机设备链接。打开 `synra://device?id=…` 后，已知设备可以查看，未知设备需点击「扫描查找」，不会自动配对。

系统分享纯文字（`text/plain`）和 `synra://share?text=…` 或 `?url=…` 进入与桌面相同的预览。仅在点「查看」后展开，复制与忽略分别执行，不会打开 URL。文字上限为 4096 字节，链接和文字共用 4 项队列，同一文字 2 秒内去重，待处理请求 2 分钟后失效。

「设置 → 运行诊断 → 导出文本」使用系统创建文档，保存点击时的筛选结果。取消后可重新选择位置。

## 从其他应用打开插件包

在「插件」选择「本地安装」。也可以用系统打开或分享 MIME 为 `application/x-synra` 的插件包。点击「审核」后才读取临时授权，确认插件 ID、版本、发布者指纹和权限后再安装。密钥和额度在设置、插件详情中管理。

## 普通附件

普通文件与安装包在同一组临时文档队列中按请求类型分别处理。每次最多 8 个 `content://` 项，同一批次去重。处理插件须启用、有界面、声明支持文件分享且已获发送授权。选择插件、在线设备和发送入口后才能「预览发送」，核对文件与目标后再次确认。传输一份文件的上限为 256 MiB，系统路径和 URI 不提供给 Wasm。

## 获取选中文件

在两端安装同一版本的 Synra 插件，即可使用发送和获取。目标设备可以是电脑或手机。电脑的选中文件探测失败时，可先在前台文件管理器复制选中的文件。Android 通过系统文件选择器提供文件，通过系统创建文档窗口另存。撤销授权后无法继续导出。

触控板需要在前台单独确认连接，暂停、窗口失焦或停止都会撤销控制。只在可信局域网测试。文件通道的加密保证不适用于文字、控制或插件同步。

## 插件同步

在运行中的插件卡片选择「同步到其他设备」。选择在线的已配对设备，检查对方是否已经安装。核对目标 ID、插件 ID 和版本后再发送。退出选择页、切至后台或确认超时均放弃尚未提交的请求。插件页面也可以在同一次前台交互中，凭宿主返回的缺失凭据请求确认。

在任意页面核对来源、插件 ID 及版本，点击「接收并审核」。校验通过后核对发布者、签名状态和权限，点「接收并启用」才安装并授权。暂缓的请求可以从插件页或首页继续。不会复制发送端配置。校验失败、配对失效或本机已安装该插件时拒绝安装。

## 模拟器验证

在专用空白模拟器运行。下列命令给测试包授予运行时权限。另做权限拒绝测试时省略 `-g`，通过系统设置撤销并恢复。独立测试资料只监听回环地址，不与运行中的局域网宿主争用端口。

```powershell
$serial = 'emulator-5580'
$apk = 'android/app/build/outputs/apk'
adb -s $serial install -r -t -g "$apk/debug/app-debug.apk"
adb -s $serial install -r -t "$apk/androidTest/debug/app-debug-androidTest.apk"
# 下列交互用例使用中文标签。在 API 33 及以上测试机上为测试包指定中文。
adb -s $serial shell cmd locale set-app-locales com.synra.app.nativepreview --locales zh-CN
adb -s $serial shell am instrument -w com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
adb -s $serial shell am start -S -W -n com.synra.app.nativepreview/com.synra.app.MainActivity
```

`DevicePageTest` 操作实际触摸、无障碍树和输入连接，`HostTest` 连续执行 20 次后台恢复和窗口重建。`DeviceLinkIntentTest`、`ExternalPackageTest`、`SharedFilesTest` 和 `DocumentReaderTest` 验证跨应用临时授权、取消及历史重放。`GestureForegroundTest` 验证延迟连接不会在失焦后继续。共享布局、焦点、确认和插件生命周期的回归测试在 Rust 侧运行。

## 插件管理与签名样例

[移动端联调脚本](../scripts/android-plugins.ps1)构建往返组件和四个独立包，用一次性测试密钥签名 Hotkey 副本，测试后恢复调用者原有的包路径。该副本只加入测试 APK，每次签名都会改变摘要与指纹，不能证明发布者身份。联调只跑依赖这些包的移动端用例，不运行连续回执和设备列表计时。手动 Android 工作流传入 `-WithHostTests` 追加独立插件和宿主测试。普通移动端测试单独运行。

```powershell
rustup target add --toolchain 1.99.1 wasm32-unknown-unknown
rustup component add --toolchain 1.99.1 clippy rustfmt
.\scripts\android-plugins.ps1
.\scripts\android.ps1
$serial = 'emulator-5580'
$apk = 'android/app/build/outputs/apk'
adb -s $serial install -r -t -g "$apk/debug/app-debug.apk"
adb -s $serial install -r -t "$apk/androidTest/debug/app-debug-androidTest.apk"
adb -s $serial shell am instrument -w -e requireHotkey true com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
```

未生成样例时，签名插件用例会跳过。指定 `requireHotkey` 后缺少样例会报错。测试密钥只用于本次联调。

[模拟器与 Windows 测试宿主联调](./peer.md)包含临时签名、冷启动、转发和双向同步步骤。运行 `android-release-smoke.ps1` 需要一台尚未安装正式包名应用的专用模拟器。脚本检查 R8 产物中首页的可访问操作，计时包含系统无障碍树抓取开销。CI 不会自动操作手机。Swift 绑定可生成，Apple 目标仍需独立验证。
