# Synra

原生桌面应用使用 Rust 和官方 GPUI，桌面组件由 Synra 维护。默认启动独立的设备宿主，支持局域网发现、配对、屏蔽和本地设备管理。无须安装插件即可配对。

## 在 Windows 上运行

仓库根目录是 Cargo workspace。将 [synra-core](https://github.com/synra-rs/synra-core) 放在相邻的 `../synra-core`。回环配对验证使用 [Core 67d744f](https://github.com/synra-rs/synra-core/commit/67d744f0cfc692678b8c12bc41f72aee80214b9c) 的设备服务。新工程无需旧 App、Node.js 或前端构建产物。

`rust-toolchain.toml` 选用 Rust 1.100.1。Windows 需要 MSVC C++ 构建工具和 Windows SDK。Release 构建需要 SDK 的 `fxc.exe`，参阅 [GPUI Windows 构建说明](https://gpui.rs/docs/platforms/windows/)。

```powershell
cargo run --locked -p synra-desktop
cargo run --locked -p synra-desktop -- --profile D:\SynraProfiles\test
cargo run --locked -p synra-desktop -- --demo 10000
cargo build --locked --release -p synra-desktop
```

- 默认使用系统本地数据目录的 `SynraNative` 子目录。Windows 下为 `%LOCALAPPDATA%\SynraNative`。`--profile <目录>` 可指定独立资料目录。每份资料只允许一个宿主使用。检测到没有原生标记的既有数据库时会拒绝启动。
- Windows 上再次启动同一份资料会唤醒已有主窗。托盘注册成功时，关窗保留后台连接，左键点击托盘图标、右键选择“显示 Synra”或按 Ctrl+Shift+Space 可恢复主窗。选择窗口或托盘菜单中的“退出 Synra”停止宿主。
- 底部提示说明关窗行为和快捷键可用性。托盘初始化失败时关窗退出。若关窗时才检测到托盘失效，本次保留主窗，再次关闭退出。快捷键冲突不影响配对。演示和快照窗口不注册这些系统入口。
- 在同一可信局域网的两台设备上运行程序，允许本地网络通信。宿主通过 UDP 32101 发现设备，用动态 TCP 端口处理配对。选择附近设备，点击“发起配对”，两边核对六位码后由接收方决定。当前沿用 Core 的明文通信协议。
- “附近可见”仅表示近期收到了设备地址。屏蔽阻止新的配对请求，解除屏蔽不会自动配对。解除配对只清除本机关系，再次配对前另一端也需解除。配对不授予插件权限。
- `--demo` 显示 8 条样例记录。`--demo 0` 测空列表，`--demo 10000` 测虚拟列表。仅在此模式下显示本地插件预览。
- `--snapshot <文件>` 以只读方式加载指定的 Synra SQLite 快照。使用独立导出的完整快照。不会搜索旧版资料目录，也不会创建快照文件或对其执行迁移。此模式隐藏演示插件。
- 演示和快照模式均不启动监听。刷新会重新读取当前来源，再次点击可取消等待。快照无法提供实时在线状态，详情显示“未检测”。
- Ctrl+F 聚焦搜索，方向键切换设备，Esc 清空查询或退出插件预览。Tab 和 Shift+Tab 移动焦点，Enter 或空格激活按钮。
- 当前设备监听入口只处理配对。文件传输、外部打开包和分享链接、真实 Wasm 组件和移动端尚未接入。

## 实现边界

| crate | 持有的职责 |
| --- | --- |
| `synra-host` | 管理资料和身份、发现、监听、配对、设备快照、取消与退出，校验和撤销视图会话。无窗口依赖 |
| `synra-plugin-view` | 平台无关的受限组件描述和验证。无 GPUI 依赖 |
| `synra-ui` | 统一主题、文本、按钮、状态标签、原生单行搜索框 |
| `synra-desktop` | 窗口与 Windows 系统入口、键盘导航、设备页、可取消的后台读取、插件节点到自建组件的映射 |

插件只能表达开放的语义组件。首版为单列的 Text、Status、Button。宿主校验节点数量、唯一 ID、文本预算与按钮状态，桌面渲染器穷举映射到同一套 `synra-ui` 控件。没有自定义脚本、样式、绘制回调、任意宿主命令或可信授权弹层入口。

`preview.rs` 使用本地计数示例演练交互。撤销后旧点击失效。这里的事件句柄只在宿主进程内使用。后续接入 WIT 和 Wasm 时还要在执行系统动作前复核身份、授权和预算。

## 验证

```powershell
cargo fmt -p synra-host -p synra-ui -p synra-desktop -p synra-plugin-view --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo tree --locked -p synra-desktop -e normal,build
cargo tree --locked -p synra-host -e normal
```

在有 Windows 图形会话的机器上，用可选的 `smoke` 特性验证原生窗口和键盘交互。演示测试至少需要 8 条记录。配对测试创建两个临时资料目录，只通过本机回环地址收发 UDP 和 TCP 数据，核对配对码并通过 Tab 和 Enter 接受请求。两项测试各生成三张截图，结束后自动退出。真实资料和快照不可用于截图测试。

```powershell
$previous = $env:SYNRA_SMOKE_DIR
try {
    $env:SYNRA_SMOKE_DIR = Join-Path (Get-Location) 'target/render'
    cargo run --locked -p synra-desktop --features smoke -- --demo 10000
    cargo run --locked -p synra-desktop --features smoke -- --smoke-pair
} finally {
    $env:SYNRA_SMOKE_DIR = $previous
}
```

自动化检查覆盖文本范围、中文查询、页面行为和回环配对。拼音输入法候选框位置、读屏、跨显示器缩放和两台物理设备互通仍需单独验证。

### Windows 进程和关窗检查

在本机交互式桌面串行运行。脚本只控制自己创建的测试子进程，使用临时回环资料，短暂注册唤醒快捷键、创建托盘和测试窗口。检查结果保存在 `target/lifecycle`。

```powershell
cargo build --locked -p synra-desktop --features smoke
.\scripts\lifecycle.ps1
```

第一组占用快捷键、模拟托盘故障，由父进程发送真实关窗请求，验证等待 350 ms 的后台停止过程没有被 GPUI 提前终止。第二组运行另一个进程唤醒，隐藏和恢复主窗 50 次，检查插件测试窗、宿主代次、句柄数，销毁全部窗口再重建，最后验证托盘失效后的关窗行为。

没有可访问的 Explorer 托盘时可用 `.\scripts\lifecycle.ps1 -AllowMissingTray` 单独验证原生窗口和退出。此时脚本明确输出 `SKIP`，直接调用窗口隐藏和恢复函数，跳过真实托盘检查。实体托盘点击、菜单、系统快捷键按键和 Explorer 重启须另行验证。
