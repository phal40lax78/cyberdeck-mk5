# Runs a VS Code task's script and ends with its exit code; stopped with
# Ctrl+C, with Windows' own code for that (STATUS_CONTROL_C_EXIT):
#
#     -Command "& tools\task.ps1 { & tools\pack.ps1 -From Head }"
#
# By itself PowerShell ends with 1 there (0 with -File), so Chat Manager
# alerted "failed" for a task stopped by hand. With this code it sends no
# alert and says "was stopped" of a queue it ends (extension.js, CTRL_C_EXIT).
# Only finally runs on Ctrl+C, never catch: $code is then still the first one.
# The child the script waited for can end before PowerShell itself stops, and
# the script then runs on to its end or a throw: the short sleeps let that
# stop land first. On a busy PC they can be too short, so a child that ended
# with Ctrl+C's code counts as the stop too. Measured with a real Ctrl+C: a
# stopped child read as 0 in 1 run of 48, 2 of 40 with the short sleep taken
# out, 0 of 40 once its code counted. The script as it is gave Ctrl+C's code
# in 128 of 128 runs under 5.1 and 7 (a sleep, a native child in a finally, a
# throw after a child), and each other end its own code in 36 of 36. A stop
# took 0.3 to 0.7 s (once 2.5, cause not found), and the process ended within
# 0.24 s of the last line.
param([Parameter(Mandatory)][scriptblock]$Do)
$code = -1073741510
try {
    # $? is read inside the block: after one it is always true
    . ([scriptblock]::Create("$Do`n`$ok = `$?"))
    Start-Sleep -Milliseconds 300
    $code = if ($LASTEXITCODE -eq $code) { $code } elseif ($ok) { 0 } elseif ($LASTEXITCODE) { $LASTEXITCODE } else { 1 }
}
catch {
    Start-Sleep -Milliseconds 300
    Write-Host ($_ | Out-String) -ForegroundColor Red
    if ($LASTEXITCODE -ne $code) { $code = 1 }
}
# Not [Environment]::Exit: in Windows PowerShell it takes 2.3 seconds, at
# every end, against 0.1 for this. PowerShell's main thread is STA, and .NET
# Framework's shutdown seems to wait for that thread, which is itself waiting
# in Exit, until a time limit ends it (with -MTA there is no wait, 0.05;
# PowerShell 7 has none either).
finally { $host.SetShouldExit($code) }
