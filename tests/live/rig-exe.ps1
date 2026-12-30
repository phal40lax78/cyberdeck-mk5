<#
Dot-sourced by the live rigs that make a tool folder of their own. The
PowerShell commands hand their work to chatq-cli.exe in the tool folder's
bin\ (src/shell.ps1, Get-ChatCliPath), so a copy of the loader and src/ alone
runs nothing. The exes are taken from the folder CHATQ_RIG_BIN names, else
from native\target's release build. Pure ASCII.
#>

function Get-RigExeFolder {
    param([Parameter(Mandatory)][string]$Repo)
    if ($env:CHATQ_RIG_BIN) { return $env:CHATQ_RIG_BIN }
    foreach ($t in 'native\target\x86_64-pc-windows-msvc\release', 'native\target\release') {
        $d = Join-Path $Repo $t
        if (Test-Path -LiteralPath (Join-Path $d 'chatq-cli.exe')) { return $d }
    }
    return $null
}

function Copy-RigExe {
    # chatq-cli.exe and chatqd.exe into <Tool>\bin\current\<target>
    param([Parameter(Mandatory)][string]$Repo, [Parameter(Mandatory)][string]$Tool)
    $from = Get-RigExeFolder -Repo $Repo
    if (-not $from) { throw 'no built exes: build native/ for release, or name their folder in CHATQ_RIG_BIN' }
    $to = Join-Path $Tool 'bin\current\x86_64-pc-windows-msvc'
    $null = New-Item -ItemType Directory -Path $to -Force
    foreach ($n in 'chatq-cli.exe', 'chatqd.exe') { Copy-Item -LiteralPath (Join-Path $from $n) -Destination $to -Force }
}
