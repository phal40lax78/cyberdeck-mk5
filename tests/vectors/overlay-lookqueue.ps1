# tests/vectors/overlay-lookqueue.ps1: native/vectors/overlay-lookqueue.json,
# the .shown markers the ask's announce leaves (addshown): Add-ChatqAskShown,
# which the Rust host does itself (native/overlay/collect/src/marks.rs,
# native/SPEC.md 3.10).

function Initialize-NvLookqueueAuto($Name, $Files) {
    $null = Enter-NvData $Name
    if (@($Files).Count) { $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force }
    foreach ($f in @($Files)) {
        $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
        if ($f.PSObject.Properties['isDir'] -and $f.isDir) { $null = New-Item -ItemType Directory -Path $p -Force; continue }
        [IO.File]::WriteAllText($p, [string]$f.text, $script:NvUtf8)
        if ($f.PSObject.Properties['mtime']) { [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)) }
    }
}

Register-NvVector -Name 'overlay-lookqueue' -About "Add-ChatqAskShown (an empty .shown for each key that fits, none over one there)" -Cases {
    $as = { param($n, $keys, $files = @()) [ordered]@{ name = "addshown $n"; input = [ordered]@{ kind = 'addshown'; files = @($files); keys = @($keys) } } }
    & $as 'no folder yet' @('aaa_u-1')
    & $as 'two keys' @('aaa_u-1', 'bbb_u-2')
    & $as 'a key that is already there is left as it was' @('aaa_u-1') @([ordered]@{ name = 'aaa_u-1.shown'; text = 'kept' })
    & $as 'a key in another case is a file of its own on a case-blind disk' @('AAA_u-1') @([ordered]@{ name = 'aaa_u-1.shown'; text = 'kept' })
    & $as 'keys that do not fit' @('aaa', 'a_b_c', '_x', 'a_', 'a b_c', 'aaa_u.1', '')
    & $as 'the same key twice' @('aaa_u-1', 'aaa_u-1')
}  -Expect {
    param($In, $Name)
    Initialize-NvLookqueueAuto $Name $In.files
    if (-not @($In.files).Count) { Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue }
    Add-ChatqAskShown -Keys ([string[]]@($In.keys))
    $left = @(if (Test-Path -LiteralPath $script:ChatqAutoDir) {
            Get-ChildItem -LiteralPath $script:ChatqAutoDir -Force | Sort-Object { $_.Name } | ForEach-Object {
                [ordered]@{ name = $_.Name; bytes = [int]$_.Length } } })
    $names = [string[]]@($left | ForEach-Object { $_.name })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    return [ordered]@{ left = @($names | ForEach-Object { $n = $_; $left | Where-Object { $_.name -ceq $n } | Select-Object -First 1 }) }
}
