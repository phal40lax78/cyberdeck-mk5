# Cyberdeck Mk.5 one-line installer
#
#   iex (irm https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/install.ps1)
#
# Downloads the tool - Chat-Session-Agent-Mk5.ps1 and the src/ folder it loads -
# to a real folder and dot-sources it from there. It has to reach disk first:
# the script finds data/ and the line it writes into $PROFILE from its own file
# path, and the background watcher it starts re-loads the file by that path -
# running it out of memory leaves all three empty.
#
# One zip of the repo, never the files one by one: raw.githubusercontent.com
# caches each file on its own for minutes after a push, so files fetched singly
# can come from two versions - and a loader from one with parts from the other
# fails in ways that point nowhere near the cause. A zip is one commit.
#
# Under iex this runs in the caller's scope, which is the point - the dot-source
# at the end then lands the commands in the session you typed from. That also
# means it must not set $ErrorActionPreference or leave variables behind, and it
# cannot wrap itself in & { }, which would dot-source into a scope about to go.
#
# The zip holds no exe. On Windows the native one comes from the GitHub release
# of the version the zip holds, checked against its SHA256SUMS, and is put
# twice: as chatqd.exe (the watcher) and chatq-overlay.exe (the panel), one
# file that does what its name says. When it cannot be had nothing stops: the
# PowerShell watcher runs, and there is no overlay.
#
# Set CHAT_MANAGER_DIR beforehand to install somewhere other than
# ~/Tools/Chat-Session-Agent-Mk5. Where that does not exist and the folder
# from before 0.11.11, ~/Tools/Charlie-and-the-chat-factory, holds the tool,
# that one is updated, data/ and all (Get-ChatDefaultRoot decides the same).

$chatManagerUrl = 'https://github.com/phal40lax78/cyberdeck-mk5/archive/refs/heads/main.zip'
$chatManagerDir = if ($env:CHAT_MANAGER_DIR) { $env:CHAT_MANAGER_DIR } else { Join-Path (Join-Path $HOME 'Tools') 'Chat-Session-Agent-Mk5' }
$chatManagerWas = Join-Path (Join-Path $HOME 'Tools') 'Charlie-and-the-chat-factory'
if (-not $env:CHAT_MANAGER_DIR -and -not (Test-Path -LiteralPath $chatManagerDir) -and
    @('data', 'Charlie-and-the-chat-factory.ps1', 'Chat-Session-Agent-Mk5.ps1' | Where-Object { Test-Path -LiteralPath (Join-Path $chatManagerWas $_) })) {
    $chatManagerDir = $chatManagerWas
}
# in full: .NET, which the exes' part below uses, does not know PowerShell's ~
# or its current folder
$chatManagerDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($chatManagerDir)
$chatManagerFile = Join-Path $chatManagerDir 'Chat-Session-Agent-Mk5.ps1'
# in data/, like every file the tool writes, and gone once copied out
$chatManagerTmp = Join-Path (Join-Path $chatManagerDir 'data') 'download'

# an untouched 5.1 may still default to TLS 1.0, which GitHub refuses - add
# 1.2 rather than replacing whatever is already enabled
if ([Net.ServicePointManager]::SecurityProtocol -notmatch 'Tls12') {
    [Net.ServicePointManager]::SecurityProtocol =
    [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}

if (Test-Path -LiteralPath $chatManagerTmp) { Remove-Item -LiteralPath $chatManagerTmp -Recurse -Force -ErrorAction Stop }
New-Item -ItemType Directory -Path $chatManagerTmp -Force -ErrorAction Stop | Out-Null
Write-Host "  downloading Cyberdeck Mk.5 -> $chatManagerDir" -ForegroundColor DarkGray
Invoke-WebRequest $chatManagerUrl -OutFile (Join-Path $chatManagerTmp 'main.zip') -UseBasicParsing -ErrorAction Stop
Expand-Archive -LiteralPath (Join-Path $chatManagerTmp 'main.zip') -DestinationPath $chatManagerTmp -Force -ErrorAction Stop
# src/ before the file that loads it: stopped between the two, a copy from
# before src/ existed still loads whole, since it reads nothing there. The
# zip's one folder is the repo's name and the branch, whichever name the
# repo has had.
$chatManagerFrom = @(Get-ChildItem -LiteralPath $chatManagerTmp -Directory -ErrorAction Stop)[0].FullName
# The exes before the scripts, so the new loader finds its own version's when it
# first looks (native/SPEC.md 4.7). In & { }, as nothing here is for the session:
# what it sets is gone with it. Nothing in it throws.
# Deferred: DEFERRED.md "Signing chatq-overlay.exe" - no signature to check yet
if ($env:OS -eq 'Windows_NT') {
    & {
        param($Root, $From, $Tmp, $Releases)
        $ErrorActionPreference = 'Stop'
        # 5.1 redraws its progress bar so often that a download takes minutes
        $ProgressPreference = 'SilentlyContinue'
        $target = 'x86_64-pc-windows-msvc'
        $hash = { param($f) [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($f))) -replace '-' }
        # As stableExe in extension/setup.js: Windows will not write over an exe
        # that runs but lets it be renamed, so a different one there goes aside
        # to <name>.old-<n>.exe, which a later install deletes
        $put = {
            param($a, $b)
            $dir = [IO.Path]::GetDirectoryName($b)
            $stem = [IO.Path]::GetFileNameWithoutExtension($b)
            $ext = [IO.Path]::GetExtension($b)
            if (-not [IO.File]::Exists($b) -or (& $hash $a) -ne (& $hash $b)) {
                [void][IO.Directory]::CreateDirectory($dir)
                Copy-Item -LiteralPath $a -Destination "$b.new" -Force
                if ([IO.File]::Exists($b)) {
                    $n = 1
                    while ([IO.File]::Exists("$dir\$stem.old-$n$ext")) { $n++ }
                    [IO.File]::Move($b, "$dir\$stem.old-$n$ext")
                    try { [IO.File]::Move("$b.new", $b) }
                    catch { [IO.File]::Move("$dir\$stem.old-$n$ext", $b); throw }
                }
                else { [IO.File]::Move("$b.new", $b) }
            }
            Get-ChildItem -LiteralPath $dir -Filter "$stem.old-*$ext" | Remove-Item -Force -ErrorAction SilentlyContinue
        }
        $why = ''
        $sums = ''
        $v = ''
        try {
            $v = [regex]::Match([IO.File]::ReadAllText((Join-Path $From 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
            Write-Host "  downloading chatq-overlay.exe $v, which is chatqd.exe too" -ForegroundColor DarkGray
            Invoke-WebRequest "$Releases/v$v/SHA256SUMS" -OutFile (Join-Path $Tmp 'SHA256SUMS') -UseBasicParsing
            $sums = [IO.File]::ReadAllText((Join-Path $Tmp 'SHA256SUMS'))
        }
        catch { $why = "no release $v to download from: $($_.Exception.Message)" }
        $out = Join-Path $Tmp 'exe'
        try {
            if ($why) { throw $why }
            $zip = "chatq-overlay-$v-$target.zip"
            $sum = [regex]::Match($sums, '(?m)^([0-9a-fA-F]{64}) [ *]' + [regex]::Escape($zip) + '\r?$').Groups[1].Value
            if (-not $sum) { throw "release $v has no $zip" }
            $file = Join-Path $Tmp $zip
            Invoke-WebRequest "$Releases/v$v/$zip" -OutFile $file -UseBasicParsing
            if ((& $hash $file) -ne $sum) { throw "$zip is not what SHA256SUMS says" }
            Expand-Archive -LiteralPath $file -DestinationPath $out -Force
            & $put (Join-Path $out 'THIRD-PARTY-NOTICES.html') "$Root\bin\$v\$target\THIRD-PARTY-NOTICES.html"
        }
        catch { $why = $_.Exception.Message }
        # each name on its own: one that runs and cannot be replaced does not
        # keep the other back
        foreach ($name in 'chatqd', 'chatq-overlay') {
            try {
                if ($why) { throw $why }
                # a release with a chatqd zip of its own holds the panel alone
                # in this one, which under chatqd's name is no watcher. A loader
                # pushed before its next version is released names such a one
                if ($name -eq 'chatqd' -and $sums.Contains("chatqd-$v-$target.zip")) { throw "release $v has a chatqd zip of its own: its chatq-overlay.exe is the panel alone" }
                $exe = Join-Path $out 'chatq-overlay.exe'
                & $put $exe "$Root\bin\$v\$target\$name.exe"
                # the copy whose path no release moves, for the firewall rule and
                # the token saver's hook; the launch does without it
                try { & $put $exe "$Root\bin\current\$target\$name.exe" }
                catch { Write-Host "  could not replace bin\current\$target\$name.exe: $($_.Exception.Message)" -ForegroundColor DarkGray }
            }
            catch {
                Write-Host "  $(if ([IO.File]::Exists("$Root\bin\$v\$target\$name.exe")) { "$name.exe $v not downloaded again - the one already here stays" } elseif ($name -eq 'chatqd') { 'native watcher unavailable - the PowerShell watcher runs' } else { 'overlay unavailable - there is no panel until it is installed' })" -ForegroundColor Yellow
                Write-Host "    $($_.Exception.Message)" -ForegroundColor DarkGray
                Write-Host '    run the installer again to try again' -ForegroundColor DarkGray
            }
        }
    } $chatManagerDir $chatManagerFrom $chatManagerTmp ($chatManagerUrl -replace '/archive/.*$', '/releases/download')
}
New-Item -ItemType Directory -Path (Join-Path $chatManagerDir 'src') -Force -ErrorAction Stop | Out-Null
Copy-Item -Path (Join-Path (Join-Path $chatManagerFrom 'src') '*.ps1') -Destination (Join-Path $chatManagerDir 'src') -Force -ErrorAction Stop
Copy-Item -LiteralPath (Join-Path $chatManagerFrom 'Chat-Session-Agent-Mk5.ps1') -Destination $chatManagerFile -Force -ErrorAction Stop
Remove-Item -LiteralPath $chatManagerTmp -Recurse -Force -ErrorAction SilentlyContinue
# Other versions' exes, once the new scripts and an exe of theirs are in. A
# folder with an exe that runs stays whole, for the next install to take.
& {
    param($Bin, $Loader)
    $v = [regex]::Match([IO.File]::ReadAllText($Loader), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
    if (-not $v -or -not @(Get-ChildItem -LiteralPath (Join-Path $Bin $v) -Recurse -File -Filter *.exe -ErrorAction SilentlyContinue).Count) { return }
    foreach ($d in @(Get-ChildItem -LiteralPath $Bin -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+(\.prune)?$' -and $_.Name -ne $v })) {
        try {
            foreach ($e in @(Get-ChildItem -LiteralPath $d.FullName -Recurse -File -Filter *.exe)) { [IO.File]::Open($e.FullName, 'Open', 'ReadWrite', 'None').Dispose() }
            Remove-Item -LiteralPath $d.FullName -Recurse -Force -ErrorAction Stop
        }
        catch { Write-Host "  kept bin\$($d.Name), in use" -ForegroundColor DarkGray }
    }
} (Join-Path $chatManagerDir 'bin') $chatManagerFile
# The loader's name before 0.11.11, there from an older install: a stand-in
# that loads this one, as extension/setup.js writes, so whatever still names
# it - a watcher of the old version starting itself again, a profile line
# chatinstall below has not rewritten yet - loads this copy
# Deferred: DEFERRED.md "The old name's alias and loader"
$chatManagerWas = Join-Path $chatManagerDir 'Charlie-and-the-chat-factory.ps1'
if (Test-Path -LiteralPath $chatManagerWas) {
    $chatManagerVer = [regex]::Match([System.IO.File]::ReadAllText($chatManagerFile), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
    [System.IO.File]::WriteAllText($chatManagerWas, (@(
                "# Charlie-and-the-chat-factory.ps1 was the loader's name until 0.11.11; it is Chat-Session-Agent-Mk5.ps1 now.",
                '# This stand-in, which every update writes, loads that one for whatever still',
                '# names this file. chatinstall rewrites a profile line to the new name.',
                "`$script:ChatVersion = '$chatManagerVer'",
                ". ([System.IO.Path]::Combine(`$PSScriptRoot, 'Chat-Session-Agent-Mk5.ps1'))", '') -join "`r`n"))
}

. $chatManagerFile
chatinstall

Remove-Variable chatManagerUrl, chatManagerDir, chatManagerFile, chatManagerTmp, chatManagerFrom, chatManagerWas, chatManagerVer -ErrorAction SilentlyContinue
