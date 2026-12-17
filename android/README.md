# Synra Android 原生预览

Android 工程使用 Kotlin 和 Compose。`crates/mobile-ffi` 将共享的 `synra-host` 暴露给移动端。Android 工程不依赖 GPUI、Tauri、WebView 或 Node.js。

## Windows 构建

使用 PowerShell 7、JDK 21、Visual Studio C++ 工具、Rustup 和 Android SDK。设置 `JAVA_HOME` 与 `ANDROID_HOME`。将[对应 Core](https://github.com/synra-rs/synra-core/commit/d5b620937b511ee54af12a5117c8e1c3cd8e328a) 放在仓库相邻的 `../synra-core`。安装 SDK Platform 37.0、Build Tools 36.0.0、Platform Tools 与 NDK 28.2.13676358。

在仓库根目录运行以下命令。生成器使用仓库工具链，Android 动态库使用 Rust 1.99.1。两者从同一个 `Cargo.lock` 读取 UniFFI 0.33.0。

```powershell
rustup toolchain install 1.99.1 --profile minimal --target aarch64-linux-android,x86_64-linux-android
cargo test --locked -p synra-mobile -- --test-threads=1
.\scripts\android.ps1
.\android\gradlew.bat -p android :app:lintDebug
```

- 脚本构建 arm64-v8a 和 x86_64，生成 Kotlin 和 Swift 绑定，打包后检查每个 ABI 的宿主与 JNA 动态库。不会自动安装、发布或上传包。
- 预览版标识为 `com.synra.app.nativepreview`。默认 APK 位于 `android/app/build/outputs/apk/debug/app-debug.apk`。最低 API 24，目标 API 37。只在可信局域网测试，连接未加密。
- 加 `-NativeOnly` 仅构建双架构库并生成绑定。Rust 源码或绑定配置改变、执行 Gradle clean 后，重新运行脚本。生成文件留在 `android/app/build/generated/synra` 和 `target/mobile-swift`。
- `-Release` 生成未签名的 `com.synra.app` 包。它与旧应用正式标识相同。不要将其直接安装到存有旧资料的设备上。
- 新建资料由进程级容器持有，保存在 `noBackupFilesDir/profile`。首次运行的名称取设备 ID 的末尾 8 位。宿主重启保留身份、替换会话代次。仅在前台持有 Wi-Fi 组播锁。
- Android 17 及以上先请求[局域网权限](https://developer.android.com/privacy-and-security/local-network-permission)。授权后启动发现。Kotlin 使用 [UniFFI 协程绑定](https://mozilla.github.io/uniffi-rs/latest/kotlin/gradle.html) 逐次等待最新快照，界面通过 `collectAsStateWithLifecycle` 收集。

## 模拟器验证

在专用测试设备上运行。按实际模拟器序列号替换 `emulator-5580`。测试会启动原生服务并在应用缓存目录中创建一份独立资料。API 37 以上先在应用内明确授予局域网访问权。

```powershell
$serial = 'emulator-5580'
$apk = 'android/app/build/outputs/apk'
adb -s $serial install -r -t "$apk/debug/app-debug.apk"
adb -s $serial install -r -t "$apk/androidTest/debug/app-debug-androidTest.apk"
adb -s $serial shell am instrument -w com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
adb -s $serial shell am start -S -W -n com.synra.app.nativepreview/com.synra.app.MainActivity
adb -s $serial logcat -d -s SynraStartup
```

`nativeLifecycle` 验证持有、订阅、取消、重复关闭与重新打开。`recreationKeepsTheProcessHost` 重建 Activity，核对身份与会话代次。`homeReadyMs` 记录 Activity 创建至首页就绪的耗时，`am start -W` 的总时间另计。

## 当前边界

- 首页显示本机信息、附近设备、已配对设备、屏蔽记录与插件数。配对确认使用本地请求编号，解除配对与解除屏蔽需再次确认。双方要核对配对码。
- Rust 测试使用两个独立回环资料。模拟器覆盖应用启动和生命周期。尚待 Android 真机与 Windows 联调、原生插件管理和渲染、文件导入、附件审批及后台策略验证。
- Swift 绑定已能生成，仍需对应 Apple 目标的库和 macOS 工具链验证。
