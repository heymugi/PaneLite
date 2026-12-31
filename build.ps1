param([switch]$Check)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $cache = [IO.Path]::GetFullPath("$PSScriptRoot/../.cache/vkr")
    $work = Join-Path $PSScriptRoot 'tmp/build'
    $version = & "$PSScriptRoot/version.ps1"
    New-Item -ItemType Directory -Path $work -Force | Out-Null
    $env:TEMP = $env:TMP = $work
    $fanFiles = Import-PowerShellDataFile "$PSScriptRoot/fan/files.psd1"
    $fanStage = & "$PSScriptRoot/fan/build.ps1" -Check:$Check
    # Only the sensor installer embeds the verified runtime. A SYSTEM service
    # must never load code from the ordinary user's application directory.
    $env:VKLIGHT_FAN_STAGE = $fanStage
    if (Test-Path -LiteralPath "$cache/toolchain/bin/cargo.exe") {
        $env:PATH = "$cache/toolchain/bin;$env:PATH"
        $env:CARGO_HOME = Join-Path $cache 'cargo'
        $env:CARGO_TARGET_DIR = Join-Path $cache 'target'
        $env:RUSTFLAGS = '-C linker-flavor=ld.lld -C linker=rust-lld -C link-self-contained=yes'
    } elseif (!$env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
    }
    # Rust panic locations can include absolute paths to the Cargo registry.
    $flags = if ($env:CARGO_ENCODED_RUSTFLAGS) { $env:CARGO_ENCODED_RUSTFLAGS.Split([char]31) }
             elseif ($env:RUSTFLAGS) { $env:RUSTFLAGS -split '\s+' }
    $homeDir = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags = @($flags) + @("--remap-path-prefix=$([IO.Path]::GetFullPath($homeDir))=cargo", "--remap-path-prefix=$PSScriptRoot=vklight")
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    if ($Check) {
        cargo fmt --check
        if ($LASTEXITCODE) { throw "格式检查失败" }
        cargo clippy --release --all-targets --locked -- -D warnings
        if ($LASTEXITCODE) { throw "Clippy 检查失败" }
        cargo test --release --locked
        if ($LASTEXITCODE) { throw "单元测试失败" }
    }
    cargo build --release --locked
    if ($LASTEXITCODE) { throw "编译失败" }
    $targets = @{'vklight-sensors.exe'='PaneLite-Sensors.exe';'vklight.exe'='PaneLite.exe';'vklight-video.exe'='PaneLite-Video.exe'}
    $dist = Join-Path $PSScriptRoot "dist/PaneLite-$version"
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $stamp = Get-Date -Format yyyyMMdd-HHmmss-fff
    foreach ($name in $targets.Values) {
        $output = Join-Path $dist $name
        if (Test-Path -LiteralPath $output) {
            Copy-Item -LiteralPath $output -Destination "$work/$stamp-$name"
        }
    }
    foreach ($source in $targets.Keys) {
        $output = Join-Path $dist $targets[$source]
        Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/release/$source" -Destination $output
        Get-Item -LiteralPath $output | Select-Object FullName,Length
    }
    New-Item -ItemType Directory -Path "$dist/fan" -Force | Out-Null
    foreach ($name in ($fanFiles.Runtime + $fanFiles.Notices + $fanFiles.Archives)) {
        $output = Join-Path "$dist/fan" $name
        if (Test-Path -LiteralPath $output) {
            Copy-Item -LiteralPath $output -Destination "$work/$stamp-fan-$name"
        }
        Copy-Item -LiteralPath "$fanStage/$name" -Destination $output
    }
    $pclips = Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'assets') -Filter '*.pclip' -File -ErrorAction SilentlyContinue
    if ($pclips) {
        New-Item -ItemType Directory -Path "$dist/assets" -Force | Out-Null
        foreach ($clip in $pclips) {
            Copy-Item -LiteralPath $clip.FullName -Destination (Join-Path "$dist/assets" $clip.Name) -Force
        }
    }
} finally { Pop-Location }
