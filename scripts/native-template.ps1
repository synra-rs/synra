# Smoke-test the CLI output as an external project, without editing its dependencies.
param([string]$GuestToolchain = '1.99.1')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = (New-Item -ItemType Directory -Force -Path (Join-Path $root 'target')).FullName
$name = 'template-' + [Guid]::NewGuid().ToString('N')
$project = (New-Item -ItemType Directory -Path (Join-Path $target $name)).FullName
$previousGuest = $env:SYNRA_NATIVE_TEMPLATE_PACKAGE
$previousTarget = $env:CARGO_TARGET_DIR
$previousToolchain = $env:RUSTUP_TOOLCHAIN
$previousOutput = $env:SYNRA_SMOKE_DIR

function Assert-TemplateCommand([string]$Step) {
    if ($LASTEXITCODE -ne 0) { throw "$Step failed with exit code $LASTEXITCODE" }
}

Push-Location $root
try {
    $core = (Resolve-Path '../synra-core/Cargo.toml').Path
    $options = @('--locked', '--manifest-path', $core)
    cargo "+$GuestToolchain" build @options -p synra-plugin-cli
    Assert-TemplateCommand 'Build CLI'
    $metadata = cargo "+$GuestToolchain" metadata @options --no-deps --format-version 1
    Assert-TemplateCommand 'Locate CLI'
    $cli = Join-Path ($metadata | ConvertFrom-Json).target_directory 'debug/synra-plugin.exe'
    & $cli new '@acme/native-demo' --template native --dir $project
    Assert-TemplateCommand 'Create project'

    # Share compilation output across runs, keeping the new project's source isolated.
    $env:CARGO_TARGET_DIR = Join-Path $target 'independent-plugins'
    # The CLI starts Cargo itself when encoding the component.
    $env:RUSTUP_TOOLCHAIN = $GuestToolchain
    Push-Location $project
    try {
        cargo "+$GuestToolchain" fmt --check
        Assert-TemplateCommand 'Format'
        cargo "+$GuestToolchain" test
        Assert-TemplateCommand 'Generated Rust tests'
        cargo "+$GuestToolchain" clippy --locked --target wasm32-unknown-unknown -- -D warnings
        Assert-TemplateCommand 'Guest Clippy'
        & $cli build
        Assert-TemplateCommand 'Build component'
        & $cli verify --dir dist
        Assert-TemplateCommand 'Verify component'

        $key = Join-Path $project 'test.key'
        try {
            $bytes = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
            [IO.File]::WriteAllText($key, [Convert]::ToHexString($bytes))
            & $cli sign --dir dist --key $key
            Assert-TemplateCommand 'Sign'
        } finally {
            if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key }
        }
        & $cli sign --dir dist --verify dist/signature.json
        Assert-TemplateCommand 'Verify signature'
        & $cli pack --dir dist --out plugin.synra
        Assert-TemplateCommand 'Create local archive'
        foreach ($file in 'dist/plugin.wasm', 'plugin.synra') {
            $item = Get-Item -LiteralPath $file
            "$file $($item.Length) bytes  SHA-256 $((Get-FileHash -LiteralPath $file).Hash)"
        }
    } finally {
        Pop-Location
        $env:CARGO_TARGET_DIR = $previousTarget
        $env:RUSTUP_TOOLCHAIN = $previousToolchain
    }

    $env:SYNRA_SMOKE_DIR = Join-Path $target 'render-template'
    $env:SYNRA_NATIVE_TEMPLATE_PACKAGE = Join-Path $project 'plugin.synra'
    cargo run --locked -p synra-desktop --features smoke -- --smoke-pair
    Assert-TemplateCommand 'GPUI template smoke'
} finally {
    Pop-Location
    $env:SYNRA_NATIVE_TEMPLATE_PACKAGE = $previousGuest
    $env:SYNRA_SMOKE_DIR = $previousOutput
    $env:CARGO_TARGET_DIR = $previousTarget
    $env:RUSTUP_TOOLCHAIN = $previousToolchain
    $folder = Get-Item -LiteralPath $project
    if ($folder.Parent.FullName -ne $target -or $folder.Name -ne $name -or
        ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Unexpected temporary project location'
    }
    Remove-Item -LiteralPath $folder.FullName -Recurse -Force
}
