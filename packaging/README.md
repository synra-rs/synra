# Synra 应用发布

```sh
cargo install cargo-bumpp --version '=0.4.1' --locked
cargo install harbor --version '=0.1.4' --locked
cargo harbor plan
```

在干净的 `main` 上运行 `cargo bumpp` 选择版本。核对计划后确认。工具会更新工作区版本和锁文件、签名提交并推送分支与 `v{version}` 标签。只推送分支会运行 [CI](../.github/workflows/ci.yml)，其中的插件包只作测试输入。PR 也运行检查。

应用版本独立于核心库，格式为三段数字。Android 从工作区读取版本，版本码为 major × 1000000 + minor × 1000 + patch。每个 minor 和 patch 不超过 999。Harbor 应确认所有应用成员都是私有包。

[标签发布](../.github/workflows/release.yaml) 重用 CI，校验版本后并行生成四份下载。全部成功后统一创建 GitHub Release，附加 SHA256SUMS。

| 平台 | 产物 |
| --- | --- |
| Windows x64 | 通过隔离安装检查的 NSIS 安装程序、清单和声明，未做 Authenticode 签名 |
| macOS Apple Silicon 和 Intel | 分别在对应芯片构建 .app 和 ZIP，使用 ad hoc 签名，未经 Apple 公证 |
| Android | 同时包含 arm64-v8a 和 x86_64 的正式签名 APK |

## Android 密钥

在仓库 Actions 设置只读的 `INITX_ENV_TOKEN`。只有标签发布的 Android 任务在检查未签名 APK 后才使用它。ix 的 `synra-android-release` 保存 `ANDROID_KEY_ALIAS`、`ANDROID_STORE_PASSWORD` 和通过 `ix env file add` 导入的 `ANDROID_KEYSTORE_BASE64` 文件对象。PKCS#12 文件和私钥共用密码。使用 `ix env file check synra-android-release` 检查完整性。

保留原始密钥和密码的独立备份。后续升级需要同一把密钥。签名脚本使用临时密钥文件，完成后删除，并用 `apksigner` 核对 APK 及固定的证书 SHA-256。
