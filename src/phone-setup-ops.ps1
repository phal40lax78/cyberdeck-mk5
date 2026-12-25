# One op of the native phone-setup window (docs/phone-setup-slint-spec.md 4.1),
# what the window starts, with no window of its own, as
#   <powershell> -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <this file>
# One JSON object in on stdin ({"op": "read", ...}), one JSON line out on
# stdout (Invoke-ChatqPhoneSetupOp, src/phone-setup.ps1), exit 0. Exit 3 is a
# load that failed, which phone-setup.log says why. Not a part of the script:
# it loads the loader's default parts, the overlay's own among them left out.
$ProgressPreference = 'SilentlyContinue'
$env:CHATQ_OVERLAY = '1'
# a test run's every-part switch is no business of a helper
Remove-Item -LiteralPath 'env:CHATQ_ALLPARTS' -EA SilentlyContinue
# Windows PowerShell started by a host pwsh 7 started inherits pwsh 7's
# module path: its own again, as src/overlay-step.ps1 gives itself
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $env:PSModulePath = [Environment]::GetFolderPath('MyDocuments') + '\WindowsPowerShell\Modules;' + $env:ProgramFiles + '\WindowsPowerShell\Modules;' +
    $PSHOME + '\Modules;' + [Environment]::GetEnvironmentVariable('PSModulePath', 'Machine')
}
try { . (Join-Path (Split-Path -Parent $PSScriptRoot) 'Chat-Session-Agent-Mk5.ps1') *> $null }
catch {
    try {
        $logDir = Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) 'data') 'logs'
        [void][IO.Directory]::CreateDirectory($logDir)
        [IO.File]::AppendAllText((Join-Path $logDir 'phone-setup.log'), "$((Get-Date).ToString('o'))  ops: load failed - $($_.Exception.Message)`n", [Text.UTF8Encoding]::new($false))
    }
    catch {}
    exit 3
}
# a watcher this starts inherits neither
Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference', 'env:CHATQ_OVERLAY' -EA SilentlyContinue

# 5.1's console input encoding is the OEM page: read the bytes as UTF-8
$reader = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.UTF8Encoding]::new($false))
$text = try { $reader.ReadToEnd() } catch { '' }
$in = try { $text | ConvertFrom-Json } catch { $null }
# Host lines (Write-Host lands on stdout under -File) never go out: the op
# takes the one it needs, the watcher that would not start, itself
$result = & { Invoke-ChatqPhoneSetupOp $in } 3>$null 4>$null 5>$null 6>$null
$result = @($result)[-1]
$json = $result | ConvertTo-Json -Compress -Depth 8
try {
    $bytes = [Text.UTF8Encoding]::new($false).GetBytes($json + "`n")
    $out = [Console]::OpenStandardOutput()
    $out.Write($bytes, 0, $bytes.Length)
    $out.Flush()
}
catch {}
exit 0
