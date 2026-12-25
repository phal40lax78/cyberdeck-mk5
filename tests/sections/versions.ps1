# tests/sections/versions.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'versions'
# A release bumps the version in six files. The builds catch some of them
# (chatqd's and the overlay's build.rs, extension/build.js, publish.yml's
# CHANGELOG check), each only when that part is built; here one run names
# every file that missed the bump. The Cargo.lock lines follow from a
# build, and CI's --locked catches a stale one.
function Get-VsFirst([string]$Rel, [string]$Pattern) {
    $p = Join-Path $root $Rel
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $m = [regex]::Match([IO.File]::ReadAllText($p, $utf8), $Pattern)
    if ($m.Success) { $m.Groups[1].Value } else { $null }
}
$vsWant = Get-VsFirst 'Chat-Session-Agent-Mk5.ps1' "(?m)^\`$script:ChatVersion = '(\d+\.\d+\.\d+)'"
$vsGot = [ordered]@{
    'extension/package.json'             = Get-VsFirst 'extension\package.json' '"version":\s*"(\d+\.\d+\.\d+)"'
    'native/Cargo.toml'                  = Get-VsFirst 'native\Cargo.toml' '(?m)^version = "(\d+\.\d+\.\d+)"'
    'native/overlay/Cargo.toml'          = Get-VsFirst 'native\overlay\Cargo.toml' '(?m)^version = "(\d+\.\d+\.\d+)"'
    'native/overlay/collect/Cargo.toml'  = Get-VsFirst 'native\overlay\collect\Cargo.toml' '(?m)^version = "(\d+\.\d+\.\d+)"'
    'CHANGELOG.md'                       = Get-VsFirst 'CHANGELOG.md' '(?m)^## (\d+\.\d+\.\d+)'
}
$vsOff = @($vsGot.Keys | Where-Object { $vsGot[$_] -ne $vsWant })
Check 'the loader''s $script:ChatVersion, package.json, the three Cargo.toml and the CHANGELOG''s top section agree' (
    $vsWant -and -not $vsOff.Count) "loader $vsWant / $(@($vsOff | ForEach-Object { "${_}: $($vsGot[$_])" }) -join ', ')"

# The desk device's C copies of native/vectors/device-*.json (desk-device-spec
# 13.1): a changed vector must not leave the firmware's header behind.
$vsPy = Get-Command python -CommandType Application -EA SilentlyContinue | Select-Object -First 1
# the Store's stand-in answers to the name too, and runs nothing
if ($vsPy) { try { $null = & $vsPy.Source -I -c 'pass' 2>$null; if ($LASTEXITCODE) { $vsPy = $null } } catch { $vsPy = $null } }
if ($vsPy) {
    $vsSaid = @(& $vsPy.Source -I (Join-Path $root 'device\tools\vectors_to_c.py') --check)
    Check 'the C vectors in device/test are what native/vectors make of them' ($LASTEXITCODE -eq 0) ($vsSaid -join ' / ')
}
else { Write-Host '    (no python here - the desk device''s C vectors check skipped)' -ForegroundColor DarkGray }
