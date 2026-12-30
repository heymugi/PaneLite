param([switch]$Probe)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $version = & "$PSScriptRoot/version.ps1"
    $program = "$PSScriptRoot/dist/PaneLite-$version/PaneLite.exe"
    if (!(Test-Path -LiteralPath $program)) { throw '请先运行 build.ps1' }
    $tasks = @('resident-check','stress','bench','eco','frames')
    $out = "reports/$version"
    if ($Probe) { $tasks += 'probe' }
    foreach ($task in $tasks) {
        $p = Start-Process -FilePath $program -WorkingDirectory $PSScriptRoot -ArgumentList "--$task $out" -WindowStyle Hidden -PassThru -Wait
        if ($p.ExitCode) { throw "$task 未通过，退出码 $($p.ExitCode)，请检查 $out/$task.txt" }
        Get-Content -LiteralPath "$out/$task.txt" -Encoding utf8
    }
} finally { Pop-Location }
