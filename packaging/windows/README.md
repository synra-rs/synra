# Windows x64 预览安装包

应用由 Rust 和 GPUI 构建，安装器使用 NSIS 3。使用当前用户的固定安装目录 `%LOCALAPPDATA%\Programs\Synra`。正式安装器会写入 HKCU 下的卸载信息、`Synra.Native.Package` 和 `.synra\OpenWithProgids`，添加当前用户的开始菜单快捷方式。不设置默认应用，不设置开机启动或防火墙规则。安装和卸载都不遍历 `SynraNative` 资料目录。

### 从其他应用打开分享链接

正式安装器在 `synra` 协议空闲时为当前用户注册 `synra://share`。命令固定为 `"安装路径\synra-desktop.exe" --open-link "%1"`，只允许一个 Synra 链接，使用默认资料。若检测到已有注册则保留，包括其他版本或程序。卸载只在命令、安装标识、说明、协议标记和键结构均匹配时清理。外部修改过的注册可能需要原注册者处理。

用户可在实时模式下按 Ctrl+4，在“系统入口”注册登录启动。卸载器仅在当前用户的 `Run` 项中核对 `Synra.Native.Desktop`，要求类型为 `REG_SZ`，命令为带双引号的当前安装路径，大小写与字节数相符。保留不同安装、额外参数和其他类型的同名项。读取或删除失败会提示检查权限并重试卸载。

## 构建与隔离测试

在 Windows x64 MSVC 开发者 PowerShell 中，从仓库根目录运行。要求 Rust 工具链、相邻的 [Core 工作区](../../README.md)、Windows SDK 的 `fxc.exe`、MSVC 的 `dumpbin.exe` 和 Unicode NSIS 3 的 `makensis.exe`。本机用 NSIS 3.13 验证。工具路径可通过 `-MakeNSIS` 和 `-Dumpbin` 指定。

```powershell
cargo fetch --locked --target x86_64-pc-windows-msvc
.\scripts\windows-package.ps1 -TestInstall
```

首次准备缓存需要网络。脚本使用 `--frozen` 检查依赖并构建默认功能的 Release 程序，检查 GUI 子系统、x64 架构和直接导入的 DLL。`target\windows` 内生成未签名的预览安装程序与 JSON 报告，报告包含两个 SHA-256、正常依赖与构建依赖的名称及版本、DLL 名称。其内容用于核对构建，不覆盖第三方许可证审查。

`-TestInstall` 另编译只允许写入本次随机目录的测试安装器。预处理阶段排除 `shell.nsh`，因此不会运行真实安装器或改动系统注册。测试在含中文和空格的路径上执行以下操作。

1. 静默安装后核对应用摘要，打开 `--demo 8`，采样主进程模块与直接子进程，关闭窗口。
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
