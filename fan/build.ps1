# Standalone build. Does not call Cargo, launch the reader or modify dist.
param([switch]$Check)
$ErrorActionPreference = 'Stop'
$files = Import-PowerShellDataFile "$PSScriptRoot/files.psd1"
$cache = [IO.Path]::GetFullPath("$PSScriptRoot/../../.cache/vkr/fan")
$work = [IO.Path]::GetFullPath("$PSScriptRoot/../../tmp/vklight-fan/$([guid]::NewGuid().ToString('N'))")
$stage = Join-Path $work 'stage'
New-Item -ItemType Directory -Force -Path $cache, $stage | Out-Null
$sdk = if (Test-Path -LiteralPath "$cache/sdk/dotnet.exe") { "$cache/sdk/dotnet.exe" } else { 'dotnet.exe' }
$csc = Join-Path ([Environment]::GetFolderPath('Windows')) 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source

function Get-FanArchive([string]$Name, [string]$Url, [string]$Sha) {
    $source = Join-Path $PSScriptRoot $Name
    if (!(Test-Path -LiteralPath $source)) {
        $source = Join-Path $cache $Name
        if (!(Test-Path -LiteralPath $source)) {
            $download = Join-Path $work $Name
            Invoke-WebRequest -Uri $Url -OutFile $download
            if ((Get-FileHash -LiteralPath $download).Hash -ne $Sha) { throw "下载校验失败 $Name" }
            [IO.File]::Copy($download, $source)
        }
    }
    if ((Get-FileHash -LiteralPath $source).Hash -ne $Sha) { throw "源码校验失败 $Name" }
    [IO.File]::Copy($source, "$stage/$Name")
}

Get-FanArchive $files.Archives[0] 'https://codeload.github.com/LibreHardwareMonitor/LibreHardwareMonitor/zip/refs/tags/v0.9.6' '28100b87fcd7a9a213c58fabe1174e4f3064975b5ab11799224766993ca1fbfc'
Get-FanArchive $files.Archives[1] 'https://codeload.github.com/namazso/PawnIO.Modules/zip/refs/tags/0.2.2' '26ec69b610968a32cdc90139ef75fac22f50188d920c0faa3f454210258ed781'
[IO.Compression.ZipFile]::ExtractToDirectory("$stage/$($files.Archives[0])", $work)
$lib = "$work/LibreHardwareMonitor-0.9.6/LibreHardwareMonitorLib"
$module = "$lib/Resources/PawnIo/LpcIO.bin"
if ((Get-FileHash -LiteralPath $module).Hash -ne '3dcf8b2bc80ff642d97c4608511a818642b5bf315ff53df3df393d043e71d101') {
    throw '签名 LPC 模块与已验证版本不符'
}
$saved = @{}
Push-Location $lib
try {
    $settings = @{
        TEMP=$work; TMP=$work; DOTNET_CLI_HOME="$cache/home"; NUGET_PACKAGES="$cache/packages"
        NUGET_HTTP_CACHE_PATH="$cache/nuget-http"; DOTNET_CLI_TELEMETRY_OPTOUT='1'
        DOTNET_GENERATE_ASPNET_CERTIFICATE='false'; DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE='true'
    }
    foreach ($key in $settings.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $settings[$key])
    }
    $lpc = "$lib/Hardware/Motherboard/Lpc/LpcIO.cs"
    [IO.File]::WriteAllText($lpc, [IO.File]::ReadAllText($lpc).Replace("`r`n","`n"))
    $patch = [IO.File]::ReadAllText("$PSScriptRoot/read-only.patch").Replace("`r`n","`n")
    [IO.File]::WriteAllText("$work/read-only.patch", $patch)
    & $git -c core.autocrlf=false apply --no-index --whitespace=nowarn "$work/read-only.patch"
    if ($LASTEXITCODE) { throw '无法应用 LHM 只读补丁' }
    # git apply can skip paths when invoked inside another working tree.
    $verified = @{
        'Hardware/Motherboard/Lpc/Nct677X.cs' = '4ad1f1eb9e82934bfb5a2f58cb499f3cbea3ee41e7d7908c76152a41f0b65455'
        'Hardware/Motherboard/Lpc/LpcIO.cs' = '360d796431955fb6de0884a30a9d86a6f5007ea8569caac5b1690842c6f23a95'
        'Hardware/Mutexes.cs' = '608e5ebd40a9633137ca476e7f96a2d4d3e6e65322ad6d2ba4608485e5b6b626'
        'PawnIo/PawnIo.cs' = '5699860f1898de62c6f86877fe2c9b388354f079fd6d6911208ad7b2029179ec'
    }
    foreach ($path in $verified.Keys) {
        if ((Get-FileHash -LiteralPath "$lib/$path").Hash -ne $verified[$path]) { throw "只读源码不匹配 $path" }
    }
    Copy-Item -LiteralPath "$PSScriptRoot/packages.lock.json" -Destination $lib
    # Exclude every other driver module from this motherboard-only companion,
    # and pin net472 reference assemblies explicitly so --locked-mode matches
    # both machines with and without the Visual Studio 4.7.2 Targeting Pack.
    @'
<Project>
  <ItemGroup>
    <PackageReference Include="Microsoft.NETFramework.ReferenceAssemblies" Version="1.0.3" PrivateAssets="All" />
    <EmbeddedResource Remove="Resources\PawnIo\*.bin" />
    <EmbeddedResource Include="Resources\PawnIo\LpcIO.bin" />
  </ItemGroup>
</Project>
'@ | Set-Content -LiteralPath "$lib/Directory.Build.targets" -Encoding utf8
    $flags = @('-p:TargetFrameworks=net472','-p:RuntimeIdentifiers=','-p:Platform=x64',
        '-p:AutomaticallyUseReferenceAssemblyPackages=false',
        '-p:GeneratePackageOnBuild=false','-p:GenerateDocumentationFile=false',
        '-p:UseSharedCompilation=false','-p:DebugType=None')
    & $sdk restore LibreHardwareMonitorLib.csproj @flags --locked-mode --source https://api.nuget.org/v3/index.json --disable-build-servers | Out-Host
    if ($LASTEXITCODE) { throw 'LHM 依赖还原失败' }
    & $sdk build LibreHardwareMonitorLib.csproj --no-restore -c Release @flags --disable-build-servers -o "$work/lib" -p:CopyLocalLockFileAssemblies=true | Out-Host
    if ($LASTEXITCODE) { throw 'LHM 只读库构建失败' }
    foreach ($name in $files.Runtime) {
        if ($name.EndsWith('.dll')) { Copy-Item -LiteralPath "$work/lib/$name" -Destination $stage }
    }
    Copy-Item -LiteralPath "$lib/../LICENSE" -Destination "$stage/MPL-2.0.txt"
    Copy-Item -LiteralPath "$lib/Resources/PawnIo/COPYING" -Destination "$stage/PawnIO-COPYING.txt"
    Copy-Item -LiteralPath "$cache/packages/hidsharp/2.6.4/LICENSE.txt" -Destination "$stage/HidSharp-LICENSE.txt"
    Copy-Item -LiteralPath "$cache/packages/system.security.accesscontrol/6.0.0/LICENSE.TXT" -Destination "$stage/DotNet-LICENSE.txt"
    Copy-Item -LiteralPath "$cache/packages/microsoft.windows.cswin32/0.3.269/NOTICE.txt" -Destination "$stage/CsWin32-NOTICE.txt"
    $argsCs = @('/nologo','/optimize+','/platform:x64','/warnaserror+',
        "/reference:$stage\LibreHardwareMonitorLib.dll","$PSScriptRoot\FanReader.cs")
    & $csc /target:winexe "/out:$stage\VKLight-Fan.exe" @argsCs | Out-Host
    if ($LASTEXITCODE) { throw '风扇助手构建失败' }
    if ($Check) {
        & $csc /target:exe /main:FanReaderTests "/out:$stage\FanReaderTests.exe" @argsCs "$PSScriptRoot\FanReader.Tests.cs" | Out-Host
        if ($LASTEXITCODE) { throw '风扇助手测试构建失败' }
        & "$stage/FanReaderTests.exe" | Out-Host
        if ($LASTEXITCODE) { throw '风扇助手离线测试失败' }
    }
    $stage
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key, $saved[$key]) }
    Pop-Location
}
