# Windows x64 预览安装包

应用由 Rust 和 GPUI 构建，安装器使用 NSIS 3。使用当前用户的固定安装目录 `%LOCALAPPDATA%\Programs\Synra`。正式安装器会写入 HKCU 下的卸载信息、`Synra.Native.Package` 和 `.synra\OpenWithProgids`，添加当前用户的开始菜单快捷方式。不设置默认应用，不设置开机启动或防火墙规则。安装和卸载都不遍历 `SynraNative` 资料目录。

### 安装前的运行库检查

打包脚本根据程序实际导入的 DLL 启用检查。新装和覆盖安装都在写入前检查原生系统目录中的 `VCRUNTIME140.dll` 和 `icuuc.dll`。缺少前者时提示安装或修复 Microsoft Visual C++ x64 运行库，缺少后者时提示更新或修复 Windows。静默模式以退出码 1 返回。安装器不会下载或加载待检查的文件，也不改动已有程序。

检查只确认文件存在，无法判断版本、完整性或其他依赖是否满足。直接启动独立程序不会经过安装器，仍需要可用的系统组件。

### 从其他应用打开分享链接

正式安装器在 `synra` 协议空闲时为当前用户注册 `synra://share` 和 `synra://device` 共用的协议入口。命令固定为 `"安装路径\synra-desktop.exe" --open-link "%1"`，只允许一个 Synra 链接，使用默认资料。若检测到已有注册则保留，包括其他版本或程序。卸载只在命令、安装标识、说明、协议标记和键结构均匹配时清理。外部修改过的注册可能需要原注册者处理。

用户可在实时模式下按 Ctrl+4，在“系统入口”注册登录启动。卸载器仅在当前用户的 `Run` 项中核对 `Synra.Native.Desktop`，要求类型为 `REG_SZ`，命令为带双引号的当前安装路径，大小写与字节数相符。保留不同安装、额外参数和其他类型的同名项。读取或删除失败会提示检查权限并重试卸载。

## 构建与隔离测试

在 Windows x64 MSVC 开发者环境的 PowerShell 7 中，从仓库根目录运行。要求 Rust 工具链、相邻的 [Core 工作区](../../README.md)、Windows SDK 的 `fxc.exe` 和 `rc.exe`、MSVC 的 `dumpbin.exe` 和 Unicode NSIS 3 的 `makensis.exe`。本机用 NSIS 3.13 验证。工具路径可通过 `-MakeNSIS` 和 `-Dumpbin` 指定。

```powershell
cargo fetch --locked --target x86_64-pc-windows-msvc
.\scripts\windows-package.ps1 -TestInstall
```

首次准备缓存需要网络。脚本使用 `--frozen` 检查依赖并构建默认功能的 Release 程序，检查 GUI 子系统、x64 架构和直接导入的 DLL。`target\windows` 内生成未签名的预览安装程序与 JSON 报告，报告记录应用和安装包的 SHA-256，DLL 名称转为小写后去重。启用隔离测试时先验证安装流程，随后在同一输出目录生成候选包与报告，完成压缩后才替换旧文件。两个文件分别替换，使用报告前应核对摘要。

### 图标、版本和 DPI

- [桌面资源](../../crates/desktop/windows/synra.rc)使用现有的十尺寸 Synra 图标。GPUI 0.3 的 Windows 窗口类和托盘都读取图标组 1。安装器和卸载器也使用同一份 ICO。图标已随本仓库提交，构建不读取旧工程。
- [构建脚本](../../crates/desktop/build.rs)从 Cargo 包版本生成字符串与四段数字版本。打包脚本对主程序和安装器回读产品名、描述、文件版本、产品版本与数字文件版本，拒绝与当前版本不匹配的产物。
- 使用 GPUI 自带的 Windows 清单。隔离测试检查安装后的演示窗口类有图标，窗口的 DPI 感知模式为 PerMonitorV2。另需在不同缩放比例的显示器之间拖动窗口，检查文字、鼠标命中和布局。托盘图标可通过 `cargo test --frozen -p synra-desktop tray_loads_the_window_icon_without_explorer` 单测资源加载，实际任务栏显示需另验。

### 如何读取依赖清单

- `dependencies` 只包含桌面构建用到的包，包含应用自身。对照同一平台的 Cargo 元数据，若找不到对应名称与版本或出现多个来源，则停止打包，避免错误归属。
- `normal` 表示可以沿普通依赖边到达，`build-only` 表示加入构建依赖边后才出现。普通依赖可能包含过程宏，不能将条目数直接视为动态库数量。
- 每项列出来源类别、Cargo 原始许可证声明与是否指定单独的许可文件。未声明时保留空值，禁止将本机工作区路径和私有来源地址写入报告。该清单供核对构建，未覆盖系统库、嵌入资源和安装器自身的许可证。
- 可单独运行 `./scripts/windows-inventory-check.ps1`，检查来源冲突、缺失条目、路径脱敏与重复 DLL 名称。

### 离线收集许可文本

在生成安装包后，用 PowerShell 7.3 及以上运行 `./scripts/windows-notices.ps1`。脚本使用冻结的 Cargo 元数据，核对依赖清单、主程序和安装器摘要。结果写入 `target/windows/Synra-<版本>-windows-x64-notices.json`，供人工复核。每次重新打包后都要重新生成。该文件不嵌入安装器。

- `packages` 保留名称、版本、来源分类、依赖范围和 Cargo 声明。`files` 将包内文件名映射到 SHA-256，`texts` 按摘要收录原始 UTF-8 文本，相同内容只存一份。
- 只看 crates.io 包根目录中的 LICENSE、COPYING、NOTICE、AUTHORS 等常见文件以及 LICENSES 下一级的 TXT、MD 文件。跳过重解析点，忽略父目录，不读取清单指定的任意路径。空白、二进制、非 UTF-8 或超过 256 KiB 的候选文件标记为跳过。
- `review` 汇总需关注的包，原因见 `issues`。例如 `no-license-text-found` 表示扫描范围内缺少可读取的许可文件，`outside-registry-scan` 包括本地工作区与其他来源。单独指定的文件和缺失的声明也需复核。找到文件仍需核对正文、例外、署名与实际分发内容。脚本不覆盖系统组件、安装器、嵌入资源或其他平台。
- `./scripts/windows-notices-check.ps1` 验证内容去重、摘要、路径与跳过规则。

### 补查上游许可文件

默认命令和 CI 保持离线。若 crates.io 包没有附带许可文件，可以用随仓库维护的[上游文件清单](./notice-pins.json)补充证据。在仓库根目录打包后，首次运行 Fetch，之后用 Cache 可在断网时复核。

```powershell
./scripts/windows-notices.ps1 -Upstream Fetch
./scripts/windows-notices.ps1 -Upstream Cache
```

- Fetch 只从 `raw.githubusercontent.com` 获取缓存中缺少的文件，不跟随重定向。Cache 缺文件就报错。两者都核对包名、版本、`.cargo_vcs_info.json` 内的提交、源码是否标记为 dirty 和文件 SHA-256。有仓库声明时还核对仓库。缓存位置为 `target/windows/notice-cache`。缓存损坏会停止，请核实后移除对应的摘要文件并重新执行 Fetch。
- 扩展报告单独写入 `target/windows/Synra-<版本>-windows-x64-notices-upstream.json`。查看 `packages[].upstream` 的仓库、提交及文件摘要，再按摘要查 `texts`。`missingRegistryTexts` 列出仍未找到候选文本的第三方注册表包。原有 `files`、`issues` 和 `review` 保留原始扫描结果，便于区分随包文件和上游根目录文件。
- 依赖升级后，先核对新包的来源与源码提交，检查上游根目录及包目录的许可和署名，再按原始字节计算 SHA-256 并更新清单。未匹配的版本不会套用旧版记录。上游证据仍需人工判断适用范围，不自动写入安装器。

### 隔离安装验证

`-TestInstall` 另编译只允许写入本次随机目录的测试安装器。预处理阶段排除 `shell.nsh`，因此不会运行真实安装器或改动系统注册。测试在含中文和空格的路径上执行以下操作。

1. 在临时目录分别模拟缺少每种受检 DLL，确认新装不创建目录，覆盖安装保留旧程序。正常静默安装后核对应用摘要，打开 `--demo 8`，采样主进程模块与直接子进程，关闭窗口。
2. 修改测试安装标记，确认安装器拒绝覆盖不属于自己的目录。
3. 模拟旧文件被占用，确认更新失败时原内容不变。释放文件后重新安装并核对应用摘要。
4. 静默卸载时，用样本验证启动项归属判断，覆盖匹配、类型变化、额外字节、同长度异名程序和带参数命令。另用协议样本检查命令是否限定为分享链接、程序是否匹配，以及归属和协议标记变化。测试不读写真实启动项或协议键。
5. 验证自建文件仍在，最后清理已知测试文件与空目录。失败时保留现场。

## 持续集成

[Native Windows 工作流](../../.github/workflows/windows.yml)在相关 PR 中运行桌面、宿主和 UI 的格式检查、默认测试与 Clippy。手动触发时还会验证真实窗口的生命周期、插件包交接、Release 依赖与隔离安装。构建使用与 Android 工作流相同的 Core 修订。测试在临时运行器内进行，未上传安装包，也未配置发布任务。

运行器没有可用托盘时允许明确跳过真实托盘检查。依赖独立插件构建的测试仍由各插件联调脚本覆盖，不能用普通 PR 测试代替。

## 发行前仍须验证

- 在干净的普通用户环境安装真实预览包，检查开始菜单、打开方式、浏览器分享、协议冲突与卸载保留、卸载列表、覆盖安装、卸载和用户资料。安装目录已有外部文件或上次更新残留时先核对来源，避免直接清空目录。
- 核对 Windows 版本与运行库要求。当前构建动态引用 `VCRUNTIME140.dll`，安装包尚未携带运行库。另测断网下的真实设备宿主、托盘和防火墙。`--demo` 使用本地数据，不能证明这些能力可用。
- 以已知旧版本验证升级与回退，并验证安装中断恢复。隔离脚本仅用替代文件模拟旧版本。当前脚本不发布安装器，不执行代码签名。

实现参考 [NSIS 命令行说明](https://nsis.sourceforge.io/Docs/Chapter3.html) 和 [Windows 打开方式注册](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-include-an-application-on-the-open-with-dialog-box)。
