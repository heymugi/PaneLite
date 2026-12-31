# Run build.ps1 -Check first. Only listed files go into either candidate.
$ErrorActionPreference = 'Stop'
$version = & "$PSScriptRoot/version.ps1"
$app = "PaneLite-$version"
$dist = Join-Path $PSScriptRoot 'dist'
$stamp = Get-Date -Format yyyyMMdd-HHmmss-fff
$work = Join-Path $PSScriptRoot "tmp/package/$stamp"
New-Item -ItemType Directory -Path $work | Out-Null

function Write-VKLightArchive([string]$Name, [hashtable]$Entries) {
    $archive = Join-Path $work "$Name.zip"
    $zip = [IO.Compression.ZipFile]::Open($archive, 'Create')
    try {
        foreach ($rel in ($Entries.Keys | Sort-Object)) {
            $item = Get-Item -LiteralPath $Entries[$rel] -Force
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "拒绝链接 $rel" }
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $zip, $item.FullName, "$Name/$rel", [IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    } finally { $zip.Dispose() }
    $out = Join-Path $dist "$Name.zip"
    if (Test-Path -LiteralPath $out) {
        Copy-Item -LiteralPath $out -Destination "$work/previous-$Name.zip"
    }
    Move-Item -LiteralPath $archive -Destination $out -Force
    Get-FileHash -LiteralPath $out -Algorithm SHA256
}

$common = @{}
foreach ($rel in @('README.md','README_EN.md','SECURITY.md','CHANGELOG.md','THIRD-PARTY.txt',
        'third-party/pawnio/COPYING','third-party/pawnio/IntelMSR.bin',
        'third-party/pawnio/PawnIO.Modules-0.2.12-source.zip')) {
    $common[$rel] = Join-Path $PSScriptRoot $rel
}
if (Test-Path -LiteralPath "$PSScriptRoot/LICENSE") {
    $common['LICENSE'] = Join-Path $PSScriptRoot 'LICENSE'
} else {
    Write-Warning '尚未选择项目许可证。仅生成本地候选包。'
}
$fanFiles = Import-PowerShellDataFile "$PSScriptRoot/fan/files.psd1"
foreach ($name in ($fanFiles.Archives + $fanFiles.Notices)) {
    $common["fan/$name"] = Join-Path "$dist/$app/fan" $name
}
# Ship the exact library sources, edits, notices and helper build recipe with both archives.
foreach ($name in $fanFiles.Source) {
    $common["fan/$name"] = Join-Path "$PSScriptRoot/fan" $name
}
$source = $common.Clone()
foreach ($rel in @('.gitignore','build.ps1','build.rs','verify.ps1','version.ps1','package.ps1',
        'CONTRIBUTING.md','Cargo.toml','Cargo.lock','assets/dial_obsidian.jpg','assets/dial_stone.jpg',
        'assets/art_vangogh_atelier.jpg','assets/vfd_sony_es03.jpg',
        'assets/pixel_morandi_oatmeal.png','assets/pixel_morandi_dusk.png',
        'assets/sunset_ebony_lip.png','assets/sunset_ebony_hifi.png','assets/sunset_ebony_cockpit.png')) {
    $source[$rel] = Join-Path $PSScriptRoot $rel
}
if (Test-Path -LiteralPath "$PSScriptRoot/.github") {
    foreach ($file in Get-ChildItem -LiteralPath "$PSScriptRoot/.github" -Recurse -File) {
        $source[[IO.Path]::GetRelativePath($PSScriptRoot,$file.FullName).Replace('\','/')] = $file.FullName
    }
}
if (Test-Path -LiteralPath "$PSScriptRoot/docs") {
    foreach ($file in Get-ChildItem -LiteralPath "$PSScriptRoot/docs" -Recurse -File) {
        $source[[IO.Path]::GetRelativePath($PSScriptRoot,$file.FullName).Replace('\','/')] = $file.FullName
    }
}
foreach ($file in Get-ChildItem -LiteralPath "$PSScriptRoot/src" -Recurse -File -Filter '*.rs') {
    $source[[IO.Path]::GetRelativePath($PSScriptRoot,$file.FullName).Replace('\','/')] = $file.FullName
}
$binary = $common.Clone()
foreach ($name in $fanFiles.Runtime) {
    $binary["fan/$name"] = Join-Path "$dist/$app/fan" $name
}
foreach ($exe in @('PaneLite.exe','PaneLite-Sensors.exe','PaneLite-Video.exe')) {
    $binary[$exe] = (Get-Item -LiteralPath "$dist/$app/$exe").FullName
}
foreach ($clipName in @('rain_glass.pclip', 'sunset_drive.pclip')) {
    $optionalClip = Join-Path $PSScriptRoot "assets/$clipName"
    if (Test-Path -LiteralPath $optionalClip) {
        $source["assets/$clipName"] = $optionalClip
        $binary["assets/$clipName"] = $optionalClip
    }
}
$h1 = Write-VKLightArchive "$app-source" $source
$h2 = Write-VKLightArchive "$app-win-x64" $binary
$h1
$h2
$sums = @(
    "$($h2.Hash.ToLowerInvariant())  $app-win-x64.zip",
    "$($h1.Hash.ToLowerInvariant())  $app-source.zip"
)
$sumsName = if ($version.Contains('-beta.')) { "SHA256SUMS-$version.txt" } else { 'SHA256SUMS.txt' }
$sums | Set-Content -LiteralPath (Join-Path $dist $sumsName) -Encoding ascii
