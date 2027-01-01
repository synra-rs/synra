# Synra Android 原生预览

默认的 `:app` 使用 Kotlin 和 Compose。`crates/mobile-ffi` 将共享的 `synra-host` 暴露给移动端。默认应用不依赖 GPUI、Tauri、WebView 或 Node.js。[共享 GPUI 设备页试点](./pilot/README.md)通过单独的 Gradle 模块、应用标识和构建脚本运行。

## Windows 构建

使用 PowerShell 7、JDK 21、Visual Studio C++ 工具、Rustup 和 Android SDK。设置 `JAVA_HOME` 与 `ANDROID_HOME`。将[联调版本表](../scripts/native-revisions.ps1)指定的 Core 放在仓库相邻的 `../synra-core`。安装 SDK Platform 37.0、Build Tools 36.0.0、Platform Tools 与 NDK 28.2.13676358。

在仓库根目录运行以下命令。生成器使用仓库工具链，Android 动态库使用 Rust 1.99.1。两者从同一个 `Cargo.lock` 读取 UniFFI 0.33.0。

```powershell
rustup toolchain install 1.99.1 --profile minimal --target aarch64-linux-android,x86_64-linux-android
cargo test --locked -p synra-mobile -- --test-threads=1
.\scripts\android.ps1
.\android\gradlew.bat -p android :app:lintDebug
```

- 脚本构建 arm64-v8a 和 x86_64，生成 Kotlin 和 Swift 绑定，打包后检查包名、测试资源、每个 ABI 的宿主与 JNA 动态库、所有原生库的 ELF 架构和 [16 KiB 对齐](https://developer.android.com/guide/practices/page-sizes)。不会自动安装、发布或上传包。
- 预览版标识为 `com.synra.app.nativepreview`。默认 APK 位于 `android/app/build/outputs/apk/debug/app-debug.apk`。最低 API 24，目标 API 37。只在可信局域网测试，文字和插件同步使用明文。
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

## 本机设置与设备

- 在首页点「本机设置」查看完整设备 ID 或修改名称。名称限 64 个 UTF-8 字节，保存时移除首尾空白。另一处已经改名时，需先核对并载入当前名称。改名不改变设备 ID，其他设备在下次发现或配对时可看到新名称。
- 「扫描设备」会短时加快局域网发现。「取消扫描」只结束本轮额外查询。扫描结束不表示所有设备均已响应。
- 可以在当前分组中按名称、平台或 ID 搜索。分组优先级为已屏蔽、已配对、附近、曾见。曾见设备需要重新发现后才能发起配对。已配对设备离线后仍可解除配对。
- 收到请求时核对双方的六位配对码。可拒绝本次请求，或选择「拒绝并屏蔽」后再次确认。解除屏蔽不会自动配对。解除配对会中断相关传输，并通知对端解除配对，离线时在重新发现后重试。主动获取文件时使用这次核对的设备凭据。

`DeviceTest` 在 API 33 及以上测试本机设置和扫描，另用测试数据检查设备分组、搜索和配对请求变化。Rust 回环测试覆盖另一端看到的新名称、重启保留配对、取消扫描与屏蔽请求校验。

### 用设备链接定位

在「本机设置」点「复制设备链接」。链接仅包含本机设备 ID，分享给可信的人。Android 与 Windows 均使用 `synra://device?id=<设备 ID>`。浏览器或其他应用可能不会打开自定义协议。可将完整 ID 粘贴到已有设备列表的搜索框，完整小写 ID 仅按 ID 匹配。

- 接收方在设备页点「查看链接」。已知设备可点「查看设备」按 ID 筛选，未发现的设备可点「扫描查找」，然后再次查看链接。扫描仍通过局域网发现。链接不会自动发起扫描、配对或解除屏蔽。
- 配对和名称编辑期间暂不显示入口。插件打开时，先返回设备页。只保留最近一条有效链接，重复投递不增加提示，进程结束后需重新打开。忽略时保留原有筛选。链接无法验证身份。
- 运行 `DeviceLinkTest` 核对链接格式与同名设备。已安装调试版和测试 APK 的专用模拟器可使用下列命令，示例 ID 为测试值。

```powershell
adb -s $serial shell am instrument -w -e class com.synra.app.DeviceLinkIntentTest com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
adb -s $serial shell am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "synra://device?id=abcdef01-2345-4678-9abc-123456789abc" -p com.synra.app.nativepreview
```

## 从其他应用打开插件包

安装并启用 [Synra 基础插件](./synra-plugin.md)后，可从首页「传文字和文件」直接使用，也可通过 Android 系统分享向电脑发送普通文件。

系统文件管理器或分享面板提供 `application/x-synra` 类型时，可以选择 Synra。支持打开、单个分享和多选分享。发送方需通过 `content://` 提供临时读取权限。若系统只识别为普通二进制文件，请在 Synra 的「插件」页点「导入插件包」自行选择。

1. 在首页点「插件 · 待导入」。已有草稿或安装审核时可以先完成当前操作。待导入列表最多保留 8 个不同的内容地址，仅在内存中保存。多选超出余量时整批拒绝。进程被回收后需重新分享。
2. 核对来源后选择「读取并审核」。每次只读一个包。也可以跳过当前项或全部忽略。读取期间可取消，底层文件提供方若暂时无响应，需等待本次读取返回。
3. 校验完毕后核对插件名称、版本、发布者指纹和权限，再决定放弃或安装。内容提供方只负责交付文件。每个包都要单独审核，同意后授予本机可用权限并启用。

`ExternalPackageTest` 使用独立测试 APK 内的文件提供方与发送 Activity。测试包覆盖实际跨应用临时授权、损坏包、签名 Hotkey、取消慢速读取、忽略、重建和已有审核。正式应用不会打包测试发送端或样例文件。

## 插件管理与签名样例

在首页打开「插件」，选择「导入插件包」。系统文件选择器返回的内容仅供宿主分块读取，上限 96 MiB。核对包名、版本、发布者和指纹。选择「安装并启用」将授予本机支持的全部声明权限。更新、改权或卸载前先停用。撤销授权会同时停用插件。

Hotkey 的移动端控制页需要设备列表、设备发送和两项事件订阅。布局保存另需本地存储。手机不开放模拟按键。打开插件后先选择已配对的在线电脑，返回键退出面板。切至后台会使旧控件失效。

在仓库根目录使用 PowerShell 7.2 以上版本。按[联调版本](../scripts/native-revisions.ps1)将 Core、Starter、Hotkey、Touchpad 和 Synra 分别检出到 `../synra-core`、`../synra-plugin-starter`、`../synra-plugin-hotkey`、`../synra-plugin-touchpad` 和 `../synra-plugin-synra`。宿主、CLI 和 Synra 基础插件的 SDK 使用 core，三个示例插件使用 sdk。日常构建应用不需要插件仓库。

[移动端联调脚本](../scripts/android-plugins.ps1)构建往返组件和四个独立包，用一次性测试密钥签名 Hotkey 副本，测试后恢复调用者原有的包路径。该副本只加入测试 APK，每次签名都会改变摘要与指纹，不能证明发布者身份。联调只跑依赖这些包的移动端用例，不运行连续回执和设备列表计时。手动 Android 工作流传入 `-WithHostTests` 追加独立插件和宿主测试。普通移动端测试单独运行。

```powershell
rustup target add --toolchain 1.99.1 wasm32-unknown-unknown
rustup component add --toolchain 1.99.1 clippy rustfmt
.\scripts\android-plugins.ps1
.\scripts\android.ps1
$serial = 'emulator-5580'
$apk = 'android/app/build/outputs/apk'
adb -s $serial install -r -t "$apk/debug/app-debug.apk"
adb -s $serial install -r -t "$apk/androidTest/debug/app-debug-androidTest.apk"
adb -s $serial shell am instrument -w -e requireHotkey true com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner
```

未生成测试包时常规仪器测试跳过 `signedController`、`AuditTest`、`PublisherTest` 和 `ExternalPackageTest` 中需要签名样例的用例。传入 `requireHotkey true` 会在缺包时报错。`signedController` 创建独立资料，检查损坏包、签名、安装、权限、启用、移动端视图、隐藏与恢复、带订阅退出、撤权和卸载。Rust 回环测试另验网格、一次性操作和模拟按键回执。执行 Gradle clean 后需重新生成测试包和绑定。

## 发布者密钥

在「插件」列表点「发布者密钥」，通过独立渠道核对发布者 ID 和指纹。确认框显示同一指纹关联的所有已安装插件。目录变化后请取消并重新核对，离开前台会取消尚未提交的确认。

- 「信任密钥」只记录本机的信任决定，无法替代对单个插件的安装确认。
- 「吊销密钥」会停用所有使用同一指纹的插件，阻止后续安装和启用。即使发布者 ID 不同也会受到影响。只想停用单个插件时，可在该插件卡片选择「停用」或「撤销授权」。
- 「重置信任」保留指纹，清除本条决定。不会自动启用插件，其他记录对同一指纹的吊销仍然有效。卸载后仍可在这里管理密钥。

`PublisherTest` 使用 API 33 以上的专用模拟器和签名测试插件，覆盖确认失效、信任、吊销、停用、卸载后重置和指纹保留。

## 额度与审计

在插件卡片打开「额度与审计」。运行中的插件会显示本次额度。审计记录按 UTC 倒序展示，每页最多 12 条。点「刷新」回到第一页。「清空记录」需要再次确认，删除这个插件在本资料中的全部审计历史。停用后仍可查看历史，卸载后记录按保留期清理。

插件列表的「审计保留期」对当前资料中的所有插件生效。默认 14 天，可填 1 到 3650 天。缩短期限会触发过期清理，之后调长也无法恢复删除的记录。若另一处修改了期限，请核对后选择「载入当前设置」再编辑。

`AuditTest` 在 API 33 及以上使用独立缓存资料和测试包操作 Compose 控件。覆盖翻页、确认框失效、取消、清空、无效输入、保留期冲突与保存。使用已解锁的专用模拟器执行，建议 API 35。

## 获取选中文件

1. 两端启用同版本的 Synra 插件。在 Windows 文件资源管理器中选中一个本地普通文件，保持窗口在前台。请只选择不超过 256 MiB 的文件。
2. 在手机首页点「传文字和文件」，选定电脑，点「获取电脑文件」。如果提示重新配对，请从未配对的一端重新发起并核对六位码。若两端均显示已配对，先在一端解除。
3. 等待电脑响应时可以撤回。开始接收后可从插件页取消。文件校验并保存后显示「获取完成」，在「我的文件」可以另存。APK 只作为文件保存。

这次操作只接收同一条已验证加密连接返回的一份文件。电脑读取资源管理器选区会覆盖电脑剪贴板。30 秒内没有收到合格的文件提议时，请检查前台选区、电脑插件和文件权限，再点一次获取。

## 普通附件

插件页的「选择文件」只打开 Android 系统选择器。由 Synra 读取文件，核对插件 ID、文件名、实际字节数、设备名称和 ID 后再点「发送文件」。对方仍须同意。文件经配对验证的加密通道交付。对端须启用相同 ID 的插件并授权接收。

- 每次选择、读取和确认共用 120 秒期限。单次发送最多 256 MiB，读取时需要足够的应用私有临时空间。云端文件下载也计时。系统选择器打开时暂停插件交互，返回后先核对请求。读取或确认期间进入后台将放弃此次选择。
- 在当前页的接收弹窗核对来源、接收插件、名称和大小。返回或点「稍后处理」，可在有效期内从首页「待处理请求」继续。普通附件即便以 `.synra` 结尾也只按文件处理。拒收不生成已保存项，接收时可取消。只有内容校验成功的文件才进入插件私有空间。
- 本次接收记录随进程结束清空。私有文件每页最多 32 条，同名文件按文件编号区分，重启后仍能从接收插件另存。删除只影响应用内副本。卸载前请另存需要保留的文件。导出中断时，所选位置可能有不完整的副本。
- 在「设置」允许通知后，应用进程在后台运行时可以提醒待确认请求，点击通知回到应用核对。

## 插件同步

在运行中的插件卡片选择「同步到其他设备」。选择在线的已配对设备，检查对方是否已经安装。核对目标 ID、插件 ID 和版本后再发送。退出选择页、切至后台或确认超时均放弃尚未提交的请求。插件页面也可以在同一次前台交互中，凭宿主返回的缺失凭据请求确认。

在任意页面核对来源、插件 ID 及版本，点击「接收并审核」。校验通过后核对发布者、签名状态和权限，点「接收并启用」才安装并授权。暂缓的请求可以从插件页或首页继续。不会复制发送端配置。校验失败、配对失效或本机已安装该插件时拒绝安装。

[模拟器与 Windows 测试宿主联调](./peer.md)包含 Release 临时签名、冷启动、转发和双向同步步骤。手动触发 Android 工作流时，另行检出固定版本的 Hotkey，构建签名测试包，运行含忽略用例的移动宿主测试并打包未签名 Release。CI 不会自动操作手机。

## 当前边界

- Rust 测试使用两个独立回环资料。模拟器覆盖应用启动、生命周期、签名包管理和控制页。模拟器和 Windows 测试宿主可双向同步插件包和收发普通附件。真机与 Windows 联调、密钥轮换和后台策略仍待完成。
- Swift 绑定已能生成，仍需对应 Apple 目标的库和 macOS 工具链验证。
