$manifest = Get-Content -LiteralPath "$PSScriptRoot/Cargo.toml" -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+(?:-beta\.\d+)?)"') {
    throw 'Cargo.toml 缺少数字版本号'
}
$Matches[1]
