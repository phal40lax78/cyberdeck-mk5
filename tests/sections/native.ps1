# tests/sections/native.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- the native watcher's launch (native/SPEC.md 4.1, 4.2) -------------------
Section 'native watcher launch'

# Each check runs in a throwaway root of its own, never the sandbox's tool/:
# the paths the launch reads and writes are pointed there and put back.
$nvKeys = 'ChatRoot', 'ChatqData', 'ChatqLockPath', 'ChatqPidPath', 'ChatqConfigPath', 'ChatqLogDir', 'ChatqScriptPath', 'ChatVersion', 'ChatqSpawn'
$nvWas = @{}
foreach ($k in $nvKeys) { $nvWas[$k] = Get-Variable -Name $k -Scope Script -ValueOnly }
$nvFnWas = @{}
foreach ($k in 'Test-ChatqNativeAlive', 'Invoke-ChatqNativePreflight', 'Send-ChatqAlert', 'Get-ChatqConfig', 'Read-ChatqJson', 'Get-ChatqLoaderVersion') { $nvFnWas[$k] = (Get-Item "function:$k").ScriptBlock }

function Enter-NvRoot([string]$Name, [string]$Version) {
    # a root with a fake loader of $Version, as native/crates/chatqd/tests/watch.rs makes one
    $r = Join-Path (Join-Path $sb 'native') $Name
    if (Test-Path -LiteralPath $r) { Remove-Item -LiteralPath $r -Recurse -Force }
    $null = New-Item -ItemType Directory -Path (Join-Path $r 'data') -Force
    $l = Join-Path $r 'Chat-Session-Agent-Mk5.ps1'
    [IO.File]::WriteAllText($l, "# a fake loader`r`n`$script:ChatVersion = '$Version'`r`n", $utf8)
    $d = Join-Path $r 'data'
    $script:ChatRoot = $r
    $script:ChatqData = $d
    $script:ChatqLockPath = Join-Path $d 'watcher.lock'
    $script:ChatqPidPath = Join-Path $d 'watcher.pid'
    $script:ChatqConfigPath = Join-Path $d 'config.json'
    $script:ChatqLogDir = Join-Path $d 'logs'
    $script:ChatqScriptPath = $l
    $script:ChatVersion = $Version
    return $r
}
function Exit-NvRoot {
    foreach ($k in $nvKeys) { Set-Variable -Name $k -Scope Script -Value $nvWas[$k] }
    foreach ($k in $nvFnWas.Keys) { Set-Item "function:$k" $nvFnWas[$k] }
    foreach ($n in 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_ENGINE_HOOKS', 'CHATQ_NATIVE_SEAMS') { Remove-Item "env:$n" -EA SilentlyContinue }
}
function Write-NvJson([string]$Path, $Value) {
    $null = New-Item -ItemType Directory -Path (Split-Path $Path -Parent) -Force
    [IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 6 -Compress), $utf8)
}
function Read-NvShared([string]$Path) {
    # a log chatqd may be appending to: ReadAllText shares it for reading
    # only, and an append that meets that fails, its line lost
    $s = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
    try { (New-Object IO.StreamReader($s, $utf8)).ReadToEnd() } finally { $s.Dispose() }
}
function Get-NvAgo([double]$Seconds) { (Get-Date).ToUniversalTime().AddSeconds(-$Seconds).ToString('o') }
function Wait-Nv([scriptblock]$What, [int]$Secs = 15) {
    $until = (Get-Date).AddSeconds($Secs)
    while (-not (& $What)) { if ((Get-Date) -gt $until) { return $false }; Start-Sleep -Milliseconds 100 }
    return $true
}
function Get-NvWhys { @((Get-ChatqNativeFuse).Strikes | ForEach-Object { [string]$_.why }) }
# what the probes see, set per check: pids that are a live chatqd, and pids
# alive as something else
$script:nvLive = @()
$script:nvAlive = @()
$nvAliveFake = { param($ProcessId, [switch]$Chatqd) $n = [long]$ProcessId; if ($Chatqd) { $script:nvLive -contains $n } else { ($script:nvLive + $script:nvAlive) -contains $n } }

# --- the decision table, case by case as launch.rs runs it -------------------
# native/vectors/launch.json, which crates/chatq-core/tests/launch_vectors.rs
# reads too: one table, so the two launchers cannot drift apart
$nvVec = [IO.File]::ReadAllText((Join-Path $root 'native\vectors\launch.json'), $utf8) | ConvertFrom-Json
$nvBad = @()
$nvN = 0
try {
    # the watcher's cases, then the hooks' set (Get-ChatqHookEngine: no strike, no fuse)
    foreach ($c in @($nvVec.cases) + @($nvVec.hooks)) {
        $nvN++
        $nvHooks = $nvN -gt @($nvVec.cases).Count
        $g = $c.given
        $e = $c.expect
        $r = Enter-NvRoot "v$nvN" $nvVec.version
        $nd = Join-Path $script:ChatqData 'native'
        $script:nvLive = @($g.live | Where-Object { $null -ne $_ } | ForEach-Object { [long]$_ })
        $script:nvAlive = @($g.alive | Where-Object { $null -ne $_ } | ForEach-Object { [long]$_ })
        $script:nvPreRan = $false
        $script:nvAsked = $false
        $script:nvPreFail = ($g.preflight -eq 'fail')
        $script:nvCurOther = ($g.stable -eq 'other')
        $script:nvAlerts = 0
        $cur = Get-ChatqNativeStablePath
        # the stable copy's look and the binary's preflight are one call, told
        # apart by the file asked
        $script:nvCurFull = [IO.Path]::GetFullPath($cur)
        Set-Item function:Test-ChatqNativeAlive $nvAliveFake
        Set-Item function:Invoke-ChatqNativePreflight {
            param($Exe, $Version)
            if ($Exe -eq $script:nvCurFull) { $script:nvAsked = $true; $no = $script:nvCurOther } else { $script:nvPreRan = $true; $no = $script:nvPreFail }
            if ($no) { "exit 2, said 'chatqd 0.0.0 x'" } else { $null }
        }
        Set-Item function:Send-ChatqAlert { $script:nvAlerts++; $true }
        if ($null -ne $g.engine) { $env:CHATQ_ENGINE = $g.engine } else { Remove-Item env:CHATQ_ENGINE -EA SilentlyContinue }
        if ($null -ne $g.hooksEnv) { $env:CHATQ_ENGINE_HOOKS = $g.hooksEnv } else { Remove-Item env:CHATQ_ENGINE_HOOKS -EA SilentlyContinue }
        if ($g.config) { Write-NvJson $script:ChatqConfigPath $g.config }
        if ($g.binary) {
            $bin = Join-Path $r 'chatqd-under-test.exe'
            [IO.File]::WriteAllText($bin, 'not a real binary', $utf8)
            $env:CHATQ_CHATQD = $bin
        }
        else {
            Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue
            $bin = Get-ChatqNativePath $nvVec.version
        }
        foreach ($f in @(if ($g.versioned) { $bin }) + @(if ($g.stable) { $cur })) {
            $null = New-Item -ItemType Directory -Path (Split-Path $f -Parent) -Force
            [IO.File]::WriteAllText($f, 'not a real binary', $utf8)
        }
        $passed = @(foreach ($k in @(@($g.verified, $bin), @($g.stableVerified, $cur))) {
                if (-not $k[0]) { continue }
                $id = Get-ChatqNativeIdentity $k[1]
                $size = if ($k[0] -eq 'stale') { $id.size + 1 } else { $id.size }
                $x = [ordered]@{ path = $id.path; size = $size; mtime = $id.mtime; at = Get-NvAgo 60 }
                if ($k[0] -eq 'otherVersion') { $x.version = '0.9.0' } elseif ($k[0] -ne 'noVersion') { $x.version = $nvVec.version }
                $x
            })
        if ($passed.Count) { Write-NvJson (Join-Path $nd 'verified.json') @{ passed = $passed } }
        if ($g.stableMissed) {
            $id = Get-ChatqNativeIdentity $cur
            $size = if ($g.stableMissed -eq 'stale') { $id.size + 1 } else { $id.size }
            Write-NvJson (Join-Path $nd 'missed.json') ([ordered]@{ path = $id.path; size = $size; mtime = $id.mtime; version = $(if ($g.stableMissed -eq 'otherVersion') { '0.9.0' } else { $nvVec.version }); at = Get-NvAgo 60 })
        }
        if ($g.pending) {
            # id and pid only where the case has them: no id is an older
            # launcher's record, no pid a launcher between its two writes
            $pj = [ordered]@{}
            if ($null -ne $g.pending.id) { $pj.id = $g.pending.id }
            if ($null -ne $g.pending.pid) { $pj.pid = $g.pending.pid }
            $pj.version = $g.pending.version
            if ($null -ne $g.pending.ageSeconds) { $pj.at = Get-NvAgo $g.pending.ageSeconds }
            Write-NvJson (Join-Path $nd 'pending.json') $pj
        }
        foreach ($s in @($g.steps)) {
            if ($null -eq $s) { continue }
            if ($s.ack) { Remove-ChatqNativePending ([string]$s.ack.id) ([long]$s.ack.pid) }
            else { Add-ChatqNativePendingPid ([string]$s.addPid.id) ([long]$s.addPid.pid) }
        }
        if ($g.last) { Write-NvJson (Join-Path $nd 'last.json') ([ordered]@{ pid = $g.last.pid; version = $g.last.version; engine = $g.last.engine; state = $g.last.state; at = Get-NvAgo 60 }) }
        if ($g.pidFile) { [IO.File]::WriteAllText($script:ChatqPidPath, "$($g.last.pid)`r`n", $utf8) }
        $before = 0
        if ($g.fuse) {
            $st = @(foreach ($s in $g.fuse.strikes) { [ordered]@{ at = Get-NvAgo ($s.hoursAgo * 3600); why = $s.why; pid = $s.pid } })
            Write-NvJson (Join-Path $nd 'fuse.json') ([ordered]@{ version = $g.fuse.version; strikes = $st; alerted = [bool]$g.fuse.alerted })
            if ($g.fuse.version -ceq $nvVec.version) { $before = $st.Count }
        }
        $lock = if ($g.lockHeld) { [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') } else { $null }
        $fuseFile = Join-Path $nd 'fuse.json'
        $fuseBefore = if (Test-Path -LiteralPath $fuseFile) { [IO.File]::ReadAllText($fuseFile, $utf8) } else { $null }
        try { $got = if ($nvHooks) { Get-ChatqHookEngine } else { Get-ChatqWatcherEngine } }
        finally { if ($lock) { $lock.Dispose() } }
        $fuseAfter = if (Test-Path -LiteralPath $fuseFile) { [IO.File]::ReadAllText($fuseFile, $utf8) } else { $null }
        $whys = @(Get-NvWhys)
        $new = @(if ($whys.Count -gt $before) { $whys[$before..($whys.Count - 1)] })
        # verified.json holds the file's identity for this version, in one
        # entry for its path
        $nvVerOf = {
            param($F)
            $id = Get-ChatqNativeIdentity $F
            if (-not $id) { return $false }
            $v = Read-ChatqJson (Join-Path $nd 'verified.json')
            (Test-ChatqNativeVerified $id $nvVec.version) -and @($v.passed | Where-Object { [string]$_.path -eq $id.path }).Count -eq 1
        }
        $exeWant = if ($e.exe) { [string]$e.exe } elseif ($g.binary) { 'env' } else { 'versioned' }
        $exeAt = Get-ChatqNativeIdentity $(if ($exeWant -eq 'stable') { $cur } else { $bin })
        $have = [ordered]@{ engine = $got.Engine; strikes = ($new -join '|'); preflight = $script:nvPreRan; asked = $script:nvAsked
            exe = $(if ($got.Engine -ne 'native') { '' } elseif ($exeAt -and $got.Exe -eq $exeAt.path) { $exeWant } else { "$($got.Exe)" })
            pending = (Test-Path -LiteralPath (Join-Path $nd 'pending.json')); pid = $(if ($e.PSObject.Properties['pid']) { $pl = Read-ChatqJson (Join-Path $nd 'pending.json'); if ($pl -and $null -ne $pl.pid) { [string]$pl.pid } else { '' } } else { '-' }); verified = (& $nvVerOf $bin); alert = ($script:nvAlerts -eq 1)
            stableVerified = $(if ($g.stable) { & $nvVerOf $cur } else { $false })
            stableMissed = $(if ($g.stable) { $cid = Get-ChatqNativeIdentity $cur; [bool]($cid -and (Test-ChatqNativeMissed $cid $nvVec.version)) } else { $false })
        }
        $want = [ordered]@{ engine = $e.engine; strikes = (@($e.strikes) -join '|'); preflight = [bool]$e.preflight; asked = [bool]$e.asked
            exe = $(if ($e.engine -ne 'native') { '' } else { $exeWant })
            pending = [bool]$e.pending; pid = $(if (-not $e.PSObject.Properties['pid']) { '-' } elseif ($null -eq $e.pid) { '' } else { [string]$e.pid }); verified = [bool]$e.verified; alert = [bool]$e.alert
            stableVerified = $(if ($g.stable) { [bool]$e.stableVerified } else { $false })
            stableMissed = $(if ($g.stable) { [bool]$e.stableMissed } else { $false })
        }
        $diff = @(foreach ($k in $want.Keys) { if ([string]$have[$k] -ne [string]$want[$k]) { "$k=$($have[$k]) not $($want[$k])" } })
        if ($script:nvAlerts -gt 1) { $diff += "$($script:nvAlerts) alerts" }
        if ($e.fuseUntouched -and $fuseAfter -cne $fuseBefore) { $diff += 'fuse.json changed' }
        if ($e.alert -and -not (Get-ChatqNativeFuse).Alerted) { $diff += 'fuse.json not marked alerted' }
        if ($diff) { $nvBad += "'$($c.name)': $($diff -join ', ') ($($got.Why))" }
        Exit-NvRoot
    }
}
finally { Exit-NvRoot }
Check "the engine decision: all $nvN cases of native/vectors/launch.json, as launch.rs decides them" ($nvN -ge 65 -and @($nvVec.hooks).Count -ge 20 -and -not $nvBad) ($nvBad -join '; ')

# --- with no binary, a launch is what it always was --------------------------
# the sandbox's own root, which has no bin/: no config read, no JSON read,
# no loader read, nothing written, and the seam handed the very launch it was before.
# Under run-tests.ps1 -Chatqd that root has a bin/, and a data/native from
# its preflight: both out of the way until the check is done
$nvAside = @(if ($suiteChatqd) {
        @{ At = (Join-Path $script:ChatRoot 'bin'); Aside = (Join-Path $sb 'nv-aside-bin') }
        @{ At = (Join-Path $script:ChatqData 'native'); Aside = (Join-Path $sb 'nv-aside-native') }
    })
foreach ($a in $nvAside) { Move-Item -LiteralPath $a.At -Destination $a.Aside }
$script:nvCfgReads = 0
$script:nvJsonReads = 0
$script:nvLoaderReads = 0
# each file as it is, and each folder by its name alone: a C# compile
# anywhere in the run makes and removes a folder of its own in data/tmp
# (Invoke-ChatCompile), which moves that folder's time and nothing else
$nvFiles = { @(Get-ChildItem -LiteralPath $script:ChatqData -Recurse -Force -EA SilentlyContinue | ForEach-Object { if ($_.PSIsContainer) { $_.FullName } else { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" } }) -join "`n" }
$nvBefore = & $nvFiles
try {
    $script:ChatqSpawn = { param($l) $script:nvGotL = $l; $true }
    Set-Item function:Get-ChatqConfig { $script:nvCfgReads++; & $nvFnWas['Get-ChatqConfig'] }
    Set-Item function:Read-ChatqJson { $script:nvJsonReads++; & $nvFnWas['Read-ChatqJson'] @args }
    Set-Item function:Get-ChatqLoaderVersion { $script:nvLoaderReads++; & $nvFnWas['Get-ChatqLoaderVersion'] @args }
    $nvOk = Start-ChatqWatcherProcess
    $nvCfgAt = $script:nvCfgReads
    $nvJsonAt = $script:nvJsonReads
    $nvLoaderAt = $script:nvLoaderReads
    $nvAfter = & $nvFiles
}
finally { Exit-NvRoot }
$nvPsL = Get-ChatqWatcherLaunch $script:ChatqScriptPath
Check 'with no chatqd, a launch is the PowerShell watcher''s, its launch unchanged, and it reads and writes nothing more' ($nvOk -and
    $script:nvGotL.Engine -eq 'ps' -and $script:nvGotL.Exe -eq $nvPsL.Exe -and $script:nvGotL.Command -eq $nvPsL.Command -and
    ($script:nvGotL.Args -join ' ') -eq ($nvPsL.Args -join ' ') -and $nvCfgAt -eq 0 -and $nvJsonAt -eq 0 -and $nvLoaderAt -eq 0 -and
    -not (Test-Path -LiteralPath (Join-Path $script:ChatqData 'native')) -and $nvAfter -eq $nvBefore) "started $nvOk, engine $($script:nvGotL.Engine), exe $($script:nvGotL.Exe -eq $nvPsL.Exe), command $($script:nvGotL.Command -eq $nvPsL.Command), config read $nvCfgAt, json read $nvJsonAt, loader read $nvLoaderAt, changed: $(@(Compare-Object @($nvBefore -split "`n") @($nvAfter -split "`n") | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')"
foreach ($a in $nvAside) { Remove-Item -LiteralPath $a.At -Recurse -Force -EA SilentlyContinue; Move-Item -LiteralPath $a.Aside -Destination $a.At }

# --- the native launch's arguments -------------------------------------------
$nvNl = Get-ChatqWatcherLaunch 'C:\x y\loader.ps1' -Native 'C:\b\chatqd.exe'
$nvCi = [Globalization.CultureInfo]::CurrentCulture
$nvB64 = $nvNl.Args[8].Replace('-', '+').Replace('_', '/')
$nvB64 += '=' * ((4 - $nvB64.Length % 4) % 4)
$nvCj = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($nvB64)) | ConvertFrom-Json
$nvNl2 = Get-ChatqWatcherLaunch 'C:\x y\loader.ps1' -Native 'C:\b\chatqd.exe'
Check 'the native launch: watch --root --script --ps --culture --launch-id, its culture this shell''s, base64url with no padding, a new id each time' ($nvNl.Engine -eq 'native' -and
    $nvNl.Args.Count -eq 11 -and $nvNl.Args[9] -eq '--launch-id' -and $nvNl.Args[10] -match '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' -and
    $nvNl.Args[10] -eq $nvNl.Id -and $nvNl2.Id -ne $nvNl.Id -and
    $nvNl.Exe -eq 'C:\b\chatqd.exe' -and $null -eq $nvNl.Command -and
    ($nvNl.Args[0..6] -join '|') -eq "watch|--root|$($script:ChatRoot)|--script|C:\x y\loader.ps1|--ps|$((Get-Process -Id $PID).Path)" -and
    $nvNl.Args[7] -eq '--culture' -and $nvNl.Args[8] -notmatch '[=+/]' -and $nvCj.name -eq $nvCi.Name -and
    $nvCj.timeSep -eq $nvCi.DateTimeFormat.TimeSeparator -and $nvCj.groupSep -eq $nvCi.NumberFormat.NumberGroupSeparator) ($nvNl.Args -join ' ')

# --- every strike kind makes this launch the PowerShell watcher's -----------
# a stand-in binary already verified, so only the strike decides
function Enter-NvFake([string]$Name) {
    $r = Enter-NvRoot $Name '1.0.0'
    $b = Join-Path $r 'chatqd-under-test.exe'
    [IO.File]::WriteAllText($b, 'not a real binary', $utf8)
    $env:CHATQ_CHATQD = $b
    Add-ChatqNativeVerified (Get-ChatqNativeIdentity $b)
    $script:nvLive = @()
    $script:nvAlive = @()
    $script:nvAlerts = 0
    $script:nvLaunches = @()
    Set-Item function:Test-ChatqNativeAlive $nvAliveFake
    $script:ChatqSpawn = { param($l) $script:nvLaunches += $l.Engine; $true }
}
$nvNd = { Join-Path $script:ChatqData 'native' }
try {
    Enter-NvFake 'fallback'
    Set-Item function:Send-ChatqAlert { $script:nvAlerts++; $true }
    $nvR = @()
    $nvR += Start-ChatqWatcherProcess                                      # native
    Write-NvJson (Join-Path (& $nvNd) 'pending.json') ([ordered]@{ pid = 4000000001; version = '1.0.0'; at = Get-NvAgo 60 })
    $nvR += Start-ChatqWatcherProcess                                      # no ack
    $nvR += Start-ChatqWatcherProcess                                      # native again
    Remove-Item -LiteralPath (Join-Path (& $nvNd) 'fuse.json')
    Write-NvJson (Join-Path (& $nvNd) 'last.json') ([ordered]@{ pid = 4000000002; version = '1.0.0'; engine = 'native'; state = 'holding'; at = Get-NvAgo 60 })
    [IO.File]::WriteAllText($script:ChatqPidPath, "4000000002`r`n", $utf8)
    $nvR += Start-ChatqWatcherProcess                                      # crash
    $nvCrashWhys = @(Get-NvWhys)
    Remove-Item -LiteralPath (Join-Path (& $nvNd) 'fuse.json'), (Join-Path (& $nvNd) 'verified.json'), $script:ChatqPidPath
    Set-Item function:Invoke-ChatqNativePreflight { param($Exe) "exit 2, said 'chatqd 9.9.9 x'" }
    $nvR += Start-ChatqWatcherProcess                                      # preflight
    $nvPreWhys = @(Get-NvWhys)
    $nvPreLog = [IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'chatqd.log'), $utf8)
    Remove-Item -LiteralPath (Join-Path (& $nvNd) 'fuse.json')
    Add-ChatqNativeVerified (Get-ChatqNativeIdentity $env:CHATQ_CHATQD)
    $script:ChatqSpawn = { param($l) if ($l.Engine -eq 'native') { throw 'the native start was refused' }; $script:nvLaunches += $l.Engine; $true }
    $nvR += Start-ChatqWatcherProcess                                      # start failed
    $nvStartWhys = @(Get-NvWhys)
}
finally { Exit-NvRoot }
Check 'a launch never acked is a strike, and this launch the PowerShell watcher''s; the next is native again' (($nvLaunches[0..2] -join ',') -eq 'native,ps,native') ($nvLaunches -join ',')
Check 'a native watcher dead holding the lock is a strike, and this launch the PowerShell watcher''s' ($nvLaunches[3] -eq 'ps' -and ($nvCrashWhys -join ',') -eq 'crash') "$($nvLaunches -join ','); $($nvCrashWhys -join ',')"
Check 'a failed preflight is a strike, said in chatqd.log, and this launch the PowerShell watcher''s' ($nvLaunches[4] -eq 'ps' -and ($nvPreWhys -join ',') -eq 'preflight' -and
    $nvPreLog -like "*fuse strike: preflight failed: exit 2, said 'chatqd 9.9.9 x'*") "$($nvLaunches -join ','); $($nvPreWhys -join ',')"
Check 'a native start that throws is a strike, and the same launch then starts the PowerShell watcher' ($nvLaunches[5] -eq 'ps' -and $nvLaunches.Count -eq 6 -and
    ($nvStartWhys -join ',') -eq 'start failed' -and @($nvR | Where-Object { $_ -ne $true }).Count -eq 0 -and $script:nvAlerts -eq 0) "$($nvLaunches -join ','); $($nvStartWhys -join ','); returned $($nvR -join ',')"

# --- the scripts' version on disk, not this process's ------------------------
# a shell or a watcher loaded before an update keeps its old ChatVersion, and
# its launch - a watcher's restart among them - starts the new scripts on
# disk: their bin/ folder, their records, their preflight, as chatqd's
# respawn reads them (launch.rs read_loader_version)
try {
    $r = Enter-NvRoot 'update' '1.0.1'
    $script:ChatVersion = '1.0.0'
    foreach ($v in '1.0.0', '1.0.1') {
        $b = Get-ChatqNativePath $v
        $null = New-Item -ItemType Directory -Path (Split-Path $b -Parent) -Force
        [IO.File]::WriteAllText($b, "chatqd $v", $utf8)
    }
    $nvUpBin = Get-ChatqNativePath '1.0.1'
    $script:nvLive = @()
    $script:nvAlive = @()
    Set-Item function:Test-ChatqNativeAlive $nvAliveFake
    $script:nvPreAsk = @()
    Set-Item function:Invoke-ChatqNativePreflight { param($Exe, $Version) $script:nvPreAsk += "$Version|$Exe"; $null }
    Write-NvJson (Join-Path (& $nvNd) 'pending.json') ([ordered]@{ pid = 4000000005; version = '1.0.1'; at = Get-NvAgo 60 })
    $nvUp1 = Get-ChatqWatcherEngine
    $nvUpFuse = Read-ChatqJson (Join-Path (& $nvNd) 'fuse.json')
    $nvUp2 = Get-ChatqWatcherEngine
    Remove-Item -LiteralPath $script:ChatqScriptPath
    $nvUp3 = Get-ChatqWatcherEngine
}
finally { Exit-NvRoot }
Check 'a launch from a process older than the scripts on disk decides for the scripts: their bin/ folder, strikes and preflight; none readable, PowerShell' ($nvUp1.Engine -eq 'ps' -and
    [string]$nvUpFuse.version -eq '1.0.1' -and @($nvUpFuse.strikes).Count -eq 1 -and $nvUp2.Engine -eq 'native' -and $nvUp2.Exe -eq $nvUpBin -and
    $nvUp2.Version -eq '1.0.1' -and ($script:nvPreAsk -join ',') -eq "1.0.1|$nvUpBin" -and $nvUp3.Engine -eq 'ps' -and $null -eq $nvUp3.Version) "$($nvUp1.Why); fuse $($nvUpFuse | ConvertTo-Json -Compress -Depth 4); $($nvUp2.Engine) $($nvUp2.Exe) $($nvUp2.Version); preflight $($script:nvPreAsk -join ','); $($nvUp3.Engine) $($nvUp3.Why)"

# --- a relative CHATQ_CHATQD -------------------------------------------------
# against the process's folder, as launch.rs's std::path::absolute resolves
# it, never PowerShell's location, which a shell moves on its own
$nvCwdWas = [Environment]::CurrentDirectory
try {
    $r = Enter-NvRoot 'relative' '1.0.0'
    $nvCwd = Join-Path $r 'cwd'
    $nvLoc = Join-Path $r 'loc'
    foreach ($d in $nvCwd, $nvLoc) {
        $null = New-Item -ItemType Directory -Path $d -Force
        [IO.File]::WriteAllText((Join-Path $d 'chatqd-under-test.exe'), $d, $utf8)
    }
    Push-Location -LiteralPath $nvLoc
    [Environment]::CurrentDirectory = $nvCwd
    $env:CHATQ_CHATQD = 'chatqd-under-test.exe'
    Set-Item function:Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
    $nvRelPath = Get-ChatqNativePath
    $nvRel = Get-ChatqWatcherEngine
    $nvRelV = Read-ChatqJson (Join-Path (& $nvNd) 'verified.json')
}
finally {
    [Environment]::CurrentDirectory = $nvCwdWas
    Pop-Location
    Exit-NvRoot
}
$nvRelWant = Join-Path $nvCwd 'chatqd-under-test.exe'
Check 'a relative CHATQ_CHATQD is the process folder''s binary, as chatqd resolves it, not the one at PowerShell''s location' ($nvRelPath -eq $nvRelWant -and
    $nvRel.Engine -eq 'native' -and $nvRel.Exe -eq $nvRelWant -and @($nvRelV.passed).Count -eq 1 -and [string]$nvRelV.passed[0].path -eq $nvRelWant) "path $nvRelPath; $($nvRel.Engine) $($nvRel.Exe) $($nvRel.Why); verified $($nvRelV | ConvertTo-Json -Compress -Depth 4)"

# --- the fuse: 3 strikes in a day, alerted once ------------------------------
# through the real Send-ChatqAlert, whose toast the sandbox's seam catches
$nvToasts = $script:Toasts.Count
try {
    Enter-NvFake 'fuse'
    Write-NvJson (Join-Path (& $nvNd) 'pending.json') ([ordered]@{ pid = 4000000003; version = '1.0.0'; at = Get-NvAgo 60 })
    $null = Start-ChatqWatcherProcess
    Write-NvJson (Join-Path (& $nvNd) 'last.json') ([ordered]@{ pid = 4000000004; version = '1.0.0'; engine = 'native'; state = 'holding'; at = Get-NvAgo 60 })
    [IO.File]::WriteAllText($script:ChatqPidPath, "4000000004`r`n", $utf8)
    $null = Start-ChatqWatcherProcess
    $nvToasts2 = $script:Toasts.Count
    $script:ChatqSpawn = { param($l) if ($l.Engine -eq 'native') { throw 'refused' }; $script:nvLaunches += $l.Engine; $true }
    $null = Start-ChatqWatcherProcess
    $nvToasts3 = $script:Toasts.Count
    $nvFuse = Get-ChatqNativeFuse
    $nvEng = Get-ChatqWatcherEngine
    $script:ChatqSpawn = { param($l) $script:nvLaunches += $l.Engine; $true }
    $null = Start-ChatqWatcherProcess
    $nvToasts4 = $script:Toasts.Count
    $nvFuseLog = [IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'chatqd.log'), $utf8)
    $nvAlertLog = try { [IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'alerts.log'), $utf8) } catch { '' }
}
finally { Exit-NvRoot }
Check 'the third strike in a day blows the fuse: the PowerShell watcher, one failed alert, said in chatqd.log, and no second alert' (($nvLaunches -join ',') -eq 'ps,ps,ps,ps' -and
    $nvToasts2 -eq $nvToasts -and $nvToasts3 -eq $nvToasts + 1 -and $nvToasts4 -eq $nvToasts3 -and $nvFuse.Alerted -and @($nvFuse.Strikes).Count -eq 3 -and
    $nvEng.Engine -eq 'ps' -and $nvEng.Why -like '*failed 3 times for 1.0.0' -and $nvAlertLog -like '*failed*the native watcher failed 3 times*' -and
    $nvFuseLog -like '*the native watcher failed 3 times for 1.0.0 - the PowerShell watcher runs instead*') "$($nvLaunches -join ','); toasts $nvToasts/$nvToasts2/$nvToasts3/$nvToasts4; alerted $($nvFuse.Alerted); $($nvEng.Why)"

# --- the launch records under launch.lock ------------------------------------
# (a) pending.json holds {id, version, at} and no pid when Start-Process runs,
# and the pid is added after, only to the record of the same id; (b) of two
# callers of Send-ChatqNativeFuseAlert on a blown fuse, one sends; (c) a strike
# waits for launch.lock, then writes
try {
    Enter-NvFake 'records'
    $script:ChatqSpawn = $null
    $script:nvOrderFile = Join-Path (& $nvNd) 'pending.json'
    $script:nvAtStart = $null
    Set-Item function:Start-Process {
        [CmdletBinding()] param($FilePath, $ArgumentList, $WindowStyle, $WorkingDirectory, [switch]$PassThru, $RedirectStandardOutput, $RedirectStandardError)
        $script:nvAtStart = Read-ChatqJson $script:nvOrderFile
        [pscustomobject]@{ Id = 4000000009 }
    }
    $nvOl = [pscustomobject]@{ Id = 'order-id-1'; Exe = 'C:\b\chatqd.exe'; Args = @('watch', '--launch-id', 'order-id-1') }
    $nvOk = Start-ChatqNativeProcess $nvOl '1.0.0'
    $nvAfter = Read-ChatqJson $script:nvOrderFile
    Add-ChatqNativePendingPid 'another-id' 5
    $nvAfterOther = Read-ChatqJson $script:nvOrderFile
    Add-ChatqNativePendingPid 'order-id-1' 4000000009
    Remove-Item function:Start-Process
    # (b)
    $script:nvAlerts = 0
    Set-Item function:Send-ChatqAlert { $script:nvAlerts++; $true }
    Write-NvJson (Join-Path (& $nvNd) 'fuse.json') ([ordered]@{ version = '1.0.0'; alerted = $false; strikes = @(1..3 | ForEach-Object { [ordered]@{ at = Get-NvAgo 60; why = 'no ack'; pid = $_ } }) })
    Send-ChatqNativeFuseAlert '1.0.0'
    Send-ChatqNativeFuseAlert '1.0.0'
    $nvOnce = $script:nvAlerts
    $nvOnceFuse = Get-ChatqNativeFuse '1.0.0'
    # (c)
    Remove-Item -LiteralPath (Join-Path (& $nvNd) 'fuse.json')
    $nvHold = Join-Path $sb 'hold-lock.ps1'
    $nvHeld = Join-Path $sb 'hold-lock.up'
    [IO.File]::WriteAllText($nvHold, 'param($Lock, $Up) $h = [IO.File]::Open($Lock, ''OpenOrCreate'', ''ReadWrite'', ''None''); [IO.File]::WriteAllText($Up, ''1''); Start-Sleep -Milliseconds 1500; $h.Dispose()', $utf8)
    $nvHolder = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList (ConvertTo-ChatqArgLine @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $nvHold, (Join-Path (& $nvNd) 'launch.lock'), $nvHeld)) -WindowStyle Hidden -PassThru
    $nvUpBy = (Get-Date).AddSeconds(30)
    while (-not (Test-Path -LiteralPath $nvHeld) -and (Get-Date) -lt $nvUpBy) { Start-Sleep -Milliseconds 100 }
    $nvT0 = Get-Date
    Add-ChatqNativeStrike 'no ack' 1 'held' '1.0.0'
    $nvWaited = ((Get-Date) - $nvT0).TotalMilliseconds
    $nvHeldFuse = Get-ChatqNativeFuse '1.0.0'
    $null = $nvHolder.WaitForExit(10000)
}
finally {
    if (Test-Path function:Start-Process) { Remove-Item function:Start-Process }
    Exit-NvRoot
}
Check 'a native launch writes pending.json with its id and no pid before the start, and the pid after, to the same id only' ($nvOk -eq $true -and
    [string]$nvAtStart.id -ceq 'order-id-1' -and [string]$nvAtStart.version -eq '1.0.0' -and $nvAtStart.at -and -not $nvAtStart.PSObject.Properties['pid'] -and
    [string]$nvAfter.id -ceq 'order-id-1' -and $nvAfter.pid -eq 4000000009 -and $nvAfterOther.pid -eq 4000000009) "at start $($nvAtStart | ConvertTo-Json -Compress); after $($nvAfter | ConvertTo-Json -Compress); other $($nvAfterOther | ConvertTo-Json -Compress)"
Check 'two callers of the fuse alert on a blown fuse: one sends, the fuse says alerted' ($nvOnce -eq 1 -and $nvOnceFuse.Alerted) "alerts $nvOnce; alerted $($nvOnceFuse.Alerted)"
Check 'a strike waits for launch.lock held by another process, then writes' ($nvWaited -ge 500 -and @($nvHeldFuse.Strikes).Count -eq 1) "waited $nvWaited ms; strikes $(@($nvHeldFuse.Strikes).Count)"

# --- the real chatqd ---------------------------------------------------------
# a developer's build, never staged in a checkout's bin/: where cargo puts it
# (native/SPEC.md 3.1). With none built, or one built before Cargo.toml's
# version - a version bump not built yet - these checks say so and are
# skipped.
$nvExe = Get-RealChatqd
$nvVer = if (Test-Path -LiteralPath (Join-Path $root 'native\Cargo.toml')) { [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'native\Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value }
$nvBuilt = $null
if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $nvExe) -and $nvVer) {
    # the build's own version, in its answer to scripts of one no build has
    try {
        $null = Enter-NvRoot 'built' '9.9.9'
        if ((Invoke-ChatqNativePreflight $nvExe) -match "said 'chatqd (\d+\.\d+\.\d+) ") { $nvBuilt = $Matches[1] }
    }
    finally { Exit-NvRoot }
}
if (-not $script:ChatqIsWindows -or -not (Test-Path -LiteralPath $nvExe) -or -not $nvVer) {
    Write-Host "  skip  the real chatqd: no build at native\target\release or native\target\x86_64-pc-windows-msvc\release" -ForegroundColor Yellow
}
elseif ($nvBuilt -and $nvBuilt -ne $nvVer) {
    Write-Host "  skip  the real chatqd: the build at $nvExe is $nvBuilt, native/Cargo.toml $nvVer - build it again (TESTING.md, S55)" -ForegroundColor Yellow
}
else {
    # preflight through the call SPEC 4.2 names: a GUI-subsystem exe, which &
    # would neither wait for nor read
    try {
        $r = Enter-NvRoot 'preflight' $nvVer
        $nvT0 = Get-Date
        $nvPf = Invoke-ChatqNativePreflight $nvExe
        $nvPfMs = ((Get-Date) - $nvT0).TotalMilliseconds
        [IO.File]::WriteAllText($script:ChatqScriptPath, "# a fake loader`r`n`$script:ChatVersion = '9.9.9'`r`n", $utf8)
        $nvPfBad = Invoke-ChatqNativePreflight $nvExe
        $nvPfNone = Invoke-ChatqNativePreflight (Join-Path $r 'no-such-chatqd.exe')
    }
    finally { Exit-NvRoot }
    Check 'preflight runs the real chatqd version and reads its answer, within 5 s' ($null -eq $nvPf -and $nvPfMs -lt 5000) "said '$nvPf' in $nvPfMs ms"
    Check 'preflight fails on scripts of another version (exit 2), and on a binary that will not start' ($nvPfBad -like "exit 2, said 'chatqd $nvVer x86_64-pc-windows-msvc: the scripts are 9.9.9'" -and
        $nvPfNone -like 'did not start: *') "'$nvPfBad'; '$nvPfNone'"

    # native/stage.ps1 -NoBuild: this build put where its cargo build puts
    # one, in a throwaway target folder; never a cargo build here
    try {
        $r = Enter-NvRoot 'stage' $nvVer
        $nvStT = Join-Path $r 'target'
        $nvStSrc = [IO.Path]::Combine($nvStT, 'x86_64-pc-windows-msvc', 'release', 'chatqd.exe')
        $null = New-Item -ItemType Directory -Path (Split-Path $nvStSrc -Parent) -Force
        Copy-Item -LiteralPath $nvExe -Destination $nvStSrc
        $nvStPs = (Get-Process -Id $PID).Path
        $nvStScript = Join-Path $root 'native\stage.ps1'
        # its refusals are on stderr, which Stop would make this run's error
        $nvStRun = { param([string[]]$More) $ErrorActionPreference = 'Continue'; $o = @(& $nvStPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $nvStScript -NoBuild -Root $nvStRoot -TargetDir $nvStT @More 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
        $nvStRoot = $r
        $nvSt0 = & $nvStRun @()
        $nvSt0Bin = Test-Path -LiteralPath (Join-Path $r 'bin')
        $nvSt1 = & $nvStRun @('-NoOverlay')
        $nvStTo = [IO.Path]::Combine($r, 'bin', $nvVer, 'x86_64-pc-windows-msvc', 'chatqd.exe')
        $nvStLen = if (Test-Path -LiteralPath $nvStTo) { (Get-Item -LiteralPath $nvStTo).Length } else { -1 }
        $nvStCur = [IO.Path]::Combine($r, 'bin', 'current', 'x86_64-pc-windows-msvc', 'chatqd.exe')
        $nvStOld = Join-Path (Split-Path $nvStCur -Parent) 'chatqd.old-1.exe'
        $nvStCurLen = if (Test-Path -LiteralPath $nvStCur) { (Get-Item -LiteralPath $nvStCur).Length } else { -1 }
        # a root that ends in a backslash reaches chatqd whole
        $nvStRoot = $r + '\'
        $nvSt2 = & $nvStRun @('-NoOverlay')
        $nvStRoot = $r
        # a stale copy is replaced; one held open is refused and left as it was
        [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
        $nvSt4 = & $nvStRun @('-NoOverlay')
        $nvSt4Len = (Get-Item -LiteralPath $nvStTo).Length
        [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
        $nvStHold = [IO.File]::Open($nvStTo, 'Open', 'Read', 'Read')
        try { $nvSt5 = & $nvStRun @('-NoOverlay') }
        finally { $nvStHold.Dispose() }
        $nvSt5Len = (Get-Item -LiteralPath $nvStTo).Length
        # a stale stable copy held as a running exe holds it - open, with
        # delete shared - is renamed aside and the build copied in its place;
        # the next run deletes the copy set aside once it is let go
        [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
        $nvStHold = [IO.File]::Open($nvStCur, 'Open', 'Read', 'Read, Delete')
        try {
            $nvSt7 = & $nvStRun @('-NoOverlay')
            $nvSt7Old = (Test-Path -LiteralPath $nvStOld) -and (Get-Item -LiteralPath $nvStOld).Length -eq 5
        }
        finally { $nvStHold.Dispose() }
        $nvSt7Len = (Get-Item -LiteralPath $nvStCur).Length
        $nvSt8 = & $nvStRun @('-NoOverlay')
        $nvSt8Old = Test-Path -LiteralPath $nvStOld
        # one held so it cannot be renamed is refused, and bin/<v> is left
        [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
        [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
        $nvStHold = [IO.File]::Open($nvStCur, 'Open', 'Read', 'Read')
        try { $nvSt9 = & $nvStRun @('-NoOverlay') }
        finally { $nvStHold.Dispose() }
        $nvSt9Len = (Get-Item -LiteralPath $nvStCur).Length
        $nvSt9To = (Get-Item -LiteralPath $nvStTo).Length
        $nvSt9Old = Test-Path -LiteralPath $nvStOld
        $null = & $nvStRun @('-NoOverlay')
        # the same stable copy is already staged while a stale bin/<v> is
        # replaced
        [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
        $nvSt10 = & $nvStRun @('-NoOverlay')
        $nvSt10To = (Get-Item -LiteralPath $nvStTo).Length
        # a copy set aside that still runs - held, delete not shared - is
        # left by the sweep, and the next stale copy goes aside beside it
        $nvStOld2 = Join-Path (Split-Path $nvStCur -Parent) 'chatqd.old-2.exe'
        [IO.File]::WriteAllText($nvStOld, 'held', $utf8)
        [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
        $nvStHold = [IO.File]::Open($nvStOld, 'Open', 'Read', 'Read')
        try { $nvSt11 = & $nvStRun @('-NoOverlay') }
        finally { $nvStHold.Dispose() }
        $nvSt11Old = (Test-Path -LiteralPath $nvStOld) -and (Test-Path -LiteralPath $nvStOld2)
        $nvSt11Len = (Get-Item -LiteralPath $nvStCur).Length
        $null = & $nvStRun @('-NoOverlay')
        $nvSt11Gone = -not (Test-Path -LiteralPath $nvStOld) -and -not (Test-Path -LiteralPath $nvStOld2)
        # a copy into the stable path cut short - a full disk, played by a
        # Copy-Item that leaves part of a file and throws - removes the part
        # and puts the old copy back, bin/<v> not yet touched
        [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
        [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
        $nvStQ = { param([string]$S) "'" + $S.Replace("'", "''") + "'" }
        $nvStCmd = 'function Copy-Item { param([string]$LiteralPath, [string]$Destination, [switch]$Force) if ($Destination -like ''*\current\*'') { [IO.File]::WriteAllText($Destination, ''part''); throw ''the disk is full'' }; Microsoft.PowerShell.Management\Copy-Item -LiteralPath $LiteralPath -Destination $Destination -Force:$Force }; & ' +
            (& $nvStQ $nvStScript) + ' -NoBuild -NoOverlay -Root ' + (& $nvStQ $nvStRoot) + ' -TargetDir ' + (& $nvStQ $nvStT)
        $nvSt12 = & { $ErrorActionPreference = 'Continue'; $o = @(& $nvStPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command $nvStCmd 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
        $nvSt12Cur = [IO.File]::ReadAllText($nvStCur)
        $nvSt12To = (Get-Item -LiteralPath $nvStTo).Length
        $nvSt12Old = Test-Path -LiteralPath $nvStOld
        $null = & $nvStRun @('-NoOverlay')
        # a panel that does not say chatq-overlay <v> is refused
        $nvStPanel = Join-Path (Split-Path $nvStSrc -Parent) 'chatq-overlay.exe'
        Copy-Item -LiteralPath $nvExe -Destination $nvStPanel
        $nvSt6 = & $nvStRun @()
        [IO.File]::WriteAllText($script:ChatqScriptPath, "# a fake loader`r`n`$script:ChatVersion = '9.9.9'`r`n", $utf8)
        $nvSt3 = & $nvStRun @('-NoOverlay')
        $nvSt3Bin = Test-Path -LiteralPath (Join-Path $r 'bin\9.9.9')
    }
    finally { Exit-NvRoot }
    Check 'native/stage.ps1 -NoBuild copies the build into bin/<version>/x86_64-pc-windows-msvc/, then says already staged' ($nvSt1.Code -eq 0 -and
        $nvStLen -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt1.Out -like "*staged chatqd $nvVer at *" -and
        $nvSt2.Code -eq 0 -and $nvSt2.Out -like '*already staged:*chatqd.exe*' -and $nvSt2.Out -like "*chatqd $nvVer was already staged*") "exit $($nvSt1.Code), size ${nvStLen}:$($nvSt1.Out); again with root\ exit $($nvSt2.Code): $($nvSt2.Out)"
    Check 'native/stage.ps1 copies chatqd to the stable bin/current/x86_64-pc-windows-msvc/ too, then says it is already staged' ($nvStCurLen -eq (Get-Item -LiteralPath $nvExe).Length -and
        $nvSt1.Out -like '*staged *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*' -and $nvSt2.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*') "size $nvStCurLen; $($nvSt1.Out); $($nvSt2.Out)"
    Check 'native/stage.ps1 renames a stale stable copy that runs aside, copies the build, and deletes the old one on the next run' ($nvSt7.Code -eq 0 -and $nvSt7Old -and
        $nvSt7Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt7.Out -like '*set aside *chatqd.old-1.exe*' -and $nvSt8.Code -eq 0 -and -not $nvSt8Old -and
        $nvSt8.Out -like '*removed *chatqd.old-1.exe*') "aside: exit $($nvSt7.Code), old $nvSt7Old, size $nvSt7Len, $($nvSt7.Out); next: exit $($nvSt8.Code), old $nvSt8Old, $($nvSt8.Out)"
    Check 'native/stage.ps1 refuses a stable copy it cannot rename, and copies nothing' ($nvSt9.Code -ne 0 -and $nvSt9.Out -like '*cannot be renamed aside*nothing was copied*' -and
        $nvSt9Len -eq 5 -and $nvSt9To -eq 5 -and -not $nvSt9Old) "exit $($nvSt9.Code), stable $nvSt9Len, bin/<v> $nvSt9To, old $nvSt9Old, $($nvSt9.Out)"
    Check 'native/stage.ps1 says an identical stable copy is already staged and still replaces a stale bin/<version>' ($nvSt10.Code -eq 0 -and
        $nvSt10.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*' -and $nvSt10To -eq (Get-Item -LiteralPath $nvExe).Length -and
        $nvSt10.Out -like "*staged chatqd $nvVer at *") "exit $($nvSt10.Code), bin/<v> $nvSt10To, $($nvSt10.Out)"
    Check 'native/stage.ps1 leaves a set-aside copy still held, sets the next aside beside it, and deletes both once let go' ($nvSt11.Code -eq 0 -and $nvSt11Old -and
        $nvSt11Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt11.Out -like '*set aside *chatqd.old-2.exe*' -and $nvSt11Gone) "exit $($nvSt11.Code), both $nvSt11Old, size $nvSt11Len, gone $nvSt11Gone, $($nvSt11.Out)"
    Check 'native/stage.ps1 puts the old stable copy back when the copy over it fails, and leaves bin/<version> untouched' ($nvSt12.Code -ne 0 -and
        $nvSt12.Out -like '*the disk is full*' -and $nvSt12Cur -eq 'stale' -and $nvSt12To -eq 5 -and -not $nvSt12Old) "exit $($nvSt12.Code), stable '$nvSt12Cur', bin/<v> $nvSt12To, old $nvSt12Old, $($nvSt12.Out)"
    Check 'native/stage.ps1 replaces a stale copy, refuses one held open and leaves it, and refuses a panel of another version' ($nvSt4.Code -eq 0 -and
        $nvSt4Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt5.Code -ne 0 -and $nvSt5.Out -like '*cannot be replaced*nothing was copied*' -and
        $nvSt5Len -eq 5 -and $nvSt6.Code -ne 0 -and $nvSt6.Out -like "*is not chatq-overlay $nvVer*") "stale: exit $($nvSt4.Code), size $nvSt4Len; held: exit $($nvSt5.Code), size $nvSt5Len, $($nvSt5.Out); panel: exit $($nvSt6.Code), $($nvSt6.Out)"
    Check 'native/stage.ps1 copies nothing for a loader of another version, or with no panel built' ($nvSt3.Code -ne 0 -and -not $nvSt3Bin -and
        $nvSt3.Out -like '*is not chatqd 9.9.9*' -and $nvSt0.Code -ne 0 -and -not $nvSt0Bin -and $nvSt0.Out -like '*no build at*chatq-overlay.exe*') "9.9.9: exit $($nvSt3.Code), bin $nvSt3Bin, $($nvSt3.Out); no panel: exit $($nvSt0.Code), bin $nvSt0Bin, $($nvSt0.Out)"

    # a real launch: chatqd takes the lock in the throwaway root, finds the
    # queue empty, acks and leaves. Its spawn seam stands in for any watcher
    # it would start after.
    try {
        $r = Enter-NvRoot 'live' $nvVer
        $nvCap = Join-Path $r 'capture'
        $nvSeams = Join-Path $r 'seams.json'
        Write-NvJson $nvSeams ([ordered]@{ spawn = $true; capture = $nvCap })
        $env:CHATQ_NATIVE_SEAMS = $nvSeams
        $env:CHATQ_CHATQD = $nvExe
        $script:ChatqSpawn = $null
        $nvNd2 = Join-Path $script:ChatqData 'native'
        $nvLast = Join-Path $nvNd2 'last.json'
        $nvWl = Join-Path $script:ChatqLogDir 'watcher.log'
        $nvEng = Get-ChatqWatcherEngine
        $nvOk = $nvEng.Engine -eq 'native' -and (Start-ChatqWatcherProcess)
        $nvDone = Wait-Nv { (Test-Path -LiteralPath $nvWl) -and ((Read-NvShared $nvWl) -like '* stopped*') -and -not (Test-ChatqLockHeld $script:ChatqLockPath) }
        $nvL = Read-ChatqJson $nvLast
        $nvV1 = Read-ChatqJson (Join-Path $nvNd2 'verified.json')
        $nvLines = if (Test-Path -LiteralPath $nvWl) { @((Read-NvShared $nvWl) -split '\r?\n' | Where-Object { $_ }) } else { @() }
        $nvPend1 = Test-Path -LiteralPath (Join-Path $nvNd2 'pending.json')
        $nvFuse1 = Test-Path -LiteralPath (Join-Path $nvNd2 'fuse.json')
        $nvCap1 = Test-Path -LiteralPath (Join-Path $nvCap 'spawn-1.json')

        # then a restart: chatqd hands over, and its own decision finds the
        # pass PowerShell cached, and starts the same arguments PowerShell did
        [IO.File]::WriteAllText((Join-Path $script:ChatqData 'restart'), '', $utf8)
        $nvV1raw = [IO.File]::ReadAllText((Join-Path $nvNd2 'verified.json'))
        $nvOk2 = Start-ChatqWatcherProcess
        $nvDone2 = Wait-Nv { (Test-Path -LiteralPath (Join-Path $nvCap 'spawn-1.json')) -and -not (Test-ChatqLockHeld $script:ChatqLockPath) }
        Start-Sleep -Milliseconds 300
        $nvSp = try { [IO.File]::ReadAllText((Join-Path $nvCap 'spawn-1.json')) | ConvertFrom-Json } catch { $null }
        $nvV2raw = [IO.File]::ReadAllText((Join-Path $nvNd2 'verified.json'))
        $nvV2 = $nvV2raw | ConvertFrom-Json
        $nvWant = Get-ChatqWatcherLaunch $script:ChatqScriptPath -Native $nvEng.Exe
        $nvL2 = Read-ChatqJson $nvLast
        $nvPend2 = Test-Path -LiteralPath (Join-Path $nvNd2 'pending.json')
        $nvFuse2 = Test-Path -LiteralPath (Join-Path $nvNd2 'fuse.json')
    }
    finally { Exit-NvRoot }
    Check 'a real native launch: chatqd holds the lock, acks, finds the queue empty and leaves; no strike' ($nvOk -and $nvDone -and
        $nvL.state -eq 'empty' -and $nvL.engine -eq 'native' -and [string]$nvL.version -eq $nvVer -and -not $nvPend1 -and -not $nvFuse1 -and -not $nvCap1 -and
        @($nvV1.passed).Count -eq 1 -and @($nvLines | Where-Object { $_ -like "* started ($nvVer)" }).Count -eq 1 -and
        @($nvLines | Where-Object { $_ -like '*  queue empty' }).Count -eq 1) "started $nvOk, done $nvDone, last $($nvL | ConvertTo-Json -Compress), pending $nvPend1, fuse $nvFuse1; $($nvLines -join ' | ')"
    Check 'its respawn decides as PowerShell does: the pass PowerShell cached, the same arguments, no preflight again' ($nvOk2 -and $nvDone2 -and
        $nvSp.engine -eq 'native' -and $nvSp.exe -eq $nvEng.Exe -and (@($nvSp.args)[0..8] -join '|') -eq (@($nvWant.Args)[0..8] -join '|') -and @($nvSp.args).Count -eq 11 -and $nvSp.args[9] -eq '--launch-id' -and $nvSp.args[10] -match '^[0-9a-f-]{36}$' -and
        $nvL2.state -eq 'handed-over' -and @($nvV2.passed).Count -eq 1 -and $nvV2raw -ceq $nvV1raw -and -not $nvPend2 -and -not $nvFuse2) "started $nvOk2, done $nvDone2, spawn $($nvSp | ConvertTo-Json -Compress -Depth 4); verified $nvV2raw"

    # the contracts no vector file can hold - DPAPI, this PC's own zone -
    # asked of this build (native/SPEC.md 6.1)
    . (Join-Path $here 'vectors\live.ps1')
    . (Join-Path $here 'vectors\live-run.ps1')
    foreach ($nvLc in @(Invoke-NvLiveChecks $nvExe) + @(Invoke-NvLiveRunChecks $nvExe)) { Check "the real chatqd, live: $($nvLc.name)" ([bool]$nvLc.ok) $nvLc.detail }

    # --- the twin run: jobs run (native/SPEC.md 6.5; chatqd's own run, M5) ---
    # Each case is a fixture D of its own beside a copy of the tool - its real
    # loader and src/, native-step.ps1 among them - holding the jobs' files,
    # a config with no toast, no handover and no phone, and the harness's
    # seams file. It runs once under the PS watcher (Invoke-ChatqWatchLoop in
    # a child, the seams applied as src/native-step.ps1 applies them) and
    # once under this chatqd, and the two are compared with stamps, clock
    # times, pids and the root masked: watcher.log, jobs.log and alerts.log
    # line for line, the job files and state.json as read, queue.md as text,
    # and the captures. The CLIs are the sandbox's fake behind a .cmd of the
    # fixture's own: codex replays codex-done.jsonl, a claude run (--resume)
    # of $nvFailId replays error.jsonl, and any claude run sleeps
    # NV_RUN_SLEEP s when that is set. --version gets no stdin: the fake reads
    # its stdin to the end, and a step's hidden console never ends it.
    $nvPs = (Get-Process -Id $PID).Path
    $nvTool = Join-Path $sb 'tool'
    $nvStepText = [IO.File]::ReadAllText((Join-Path $nvTool 'src\native-step.ps1'), $utf8)
    $nvSeamAt = $nvStepText.IndexOf('function Save-StepCapture')
    $nvSeamText = $nvStepText.Substring($nvSeamAt, $nvStepText.IndexOf('# The parent test') - $nvSeamAt)
    $nvWatchPs1 = "param([string]`$Seams)`r`ntry { . (Join-Path `$PSScriptRoot 'Chat-Session-Agent-Mk5.ps1') } catch { exit 3 }`r`n" +
    "Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference' -EA SilentlyContinue`r`n$nvSeamText" +
    "# the harness's spawnFail: chatqd's own seam makes its start fail; the PS twin starts a run on a folder,`r`n# so .NET's start throws (its text differs from chatqd's by design). The probe and the version call, one exe, are left alone`r`n" +
    "if (& `$stepHas 'spawnFail') { `$script:nvRealStart = `${function:Start-ChatqProcess}; function Start-ChatqProcess { param(`$Psi) if (`$Psi.Arguments -notmatch '--no-session-persistence|--ephemeral|--version') { `$Psi.FileName = Split-Path -Parent `$Psi.FileName }; & `$script:nvRealStart `$Psi } }`r`n" +
    "# the harness's fake ntfy: the seams file's nvFeed, the batch chatqd's fake`r`n# ntfy answers with; else a reply topic nothing is posted to`r`n" +
    "`$nvFeed = if (& `$stepHas 'nvFeed') { [string]`$stepSeams.nvFeed } else { '' }`r`n" +
    "# nvFeedFile (a phone that answers what it is sent): the file's text as it stands at each poll`r`n" +
    "`$nvFeedFile = if (& `$stepHas 'nvFeedFile') { [string]`$stepSeams.nvFeedFile } else { '' }`r`n" +
    "`$script:ChatqReplyPollSeam = { param(`$Url) if (`$nvFeedFile) { try { [IO.File]::ReadAllText(`$nvFeedFile) } catch { '' } } else { `$nvFeed } }.GetNewClosure()`r`nInvoke-ChatqWatchLoop`r`n"
    # the seams' ntfyBase taken only for a loopback host, as chatqd's
    # seams.rs takes it: the seam text above, run once per seams file in a
    # child, says which reply server it left
    $nvNbDir = Join-Path $sb 'native\ntfy-base'
    $null = New-Item -ItemType Directory -Path $nvNbDir -Force
    $nvNbCases = [ordered]@{ 'http://127.0.0.1:8080' = $true; 'http://localhost:1' = $true; 'http://[::1]:2' = $true
        'https://ntfy.sh' = $false; 'http://127.0.0.1.example:80' = $false; 'http://10.0.0.1' = $false; 'not a url' = $false
    }
    $nvNbN = 0
    $nvNbFiles = @(foreach ($u in $nvNbCases.Keys) { $f = Join-Path $nvNbDir "$(($nvNbN++)).json"; Write-NvJson $f ([ordered]@{ ntfyBase = $u }); $f })
    [IO.File]::WriteAllText((Join-Path $nvNbDir 'nb.ps1'), "param([string]`$Files)`r`nfunction Test-NvBase([string]`$Seams) {`r`n`$script:ChatqReplyServer = '<default>'`r`n$nvSeamText`r`n`$script:ChatqReplyServer`r`n}`r`n" +
        "foreach (`$f in (`$Files -split '\|')) { [Console]::Out.WriteLine((Test-NvBase `$f)) }`r`n", $utf8)
    $nvNbOut = @(& {
        # 5.1 makes a native command's stderr line an error, which Stop throws
        $ErrorActionPreference = 'Continue'
        @(& $nvPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $nvNbDir 'nb.ps1') -Files ($nvNbFiles -join '|') 2>&1 | ForEach-Object { "$_" })
    })
    $nvNbBad = @(for ($i = 0; $i -lt $nvNbCases.Count; $i++) {
            $u = @($nvNbCases.Keys)[$i]
            $want = if ($nvNbCases[$u]) { $u } else { '<default>' }
            if ($nvNbOut[$i] -cne $want) { "$u -> '$($nvNbOut[$i])'" }
        })
    Check 'a step''s ntfyBase seam is taken only for a loopback host, as chatqd takes it' (-not $nvNbBad -and $nvNbOut.Count -eq $nvNbCases.Count) (($nvNbBad + $nvNbOut) -join ' | ')
    $nvCfg = [ordered]@{ toast = $false; handover = $false }
    $nvToastsAt = $script:Toasts.Count
    $nvNtfysAt = $script:Ntfys.Count
    # each job made by chatq in the sandbox, its files kept aside, then removed
    $nvStash = Join-Path $sb 'native\twin-jobs'
    $null = New-Item -ItemType Directory -Path $nvStash -Force
    function New-NvJob([string]$Target, [string]$Text, [hashtable]$Set = @{}) {
        $j = New-TestJob $Target $Text
        foreach ($k in $Set.Keys) { Set-ChatqProp $j $k $Set[$k] }
        if ($Set.Count) { $null = Save-ChatqJob $j -Existing }
        foreach ($f in "$($j.id).json", $j.promptFile) { Copy-Item -LiteralPath (Join-Path $script:ChatqQueueDir $f) -Destination $nvStash -Force }
        $null = Remove-ChatqJob (Find-ChatqJob $j.id -Exact) 'test'
        return $j
    }
    # $Probe: the scenario (a .jsonl) the fixture's CLIs answer their probe
    # with - claude (--no-session-persistence in the arguments), claudeModel
    # (the same when --model is there too) and codex (--ephemeral) - the
    # run's own scenario otherwise. Each probe is recorded, as the fake saw
    # it, in fake\probe\<n>\argv.txt and stdin.bin (Read-NvRun). $Seams:
    # more seams, merged into seams.json ({root} in them is this fixture's
    # folder). $Scen: claude = the scenarios (a .jsonl, or '' for a plain
    # success) of the claude runs by their number, the last one for the rest -
    # a probe is not a run. $Files: a path under the fixture's folder and
    # what it holds, made before either engine starts.
    function New-NvFixture([string]$Name, $Jobs, $Cfg, [hashtable]$Probe = @{}, [hashtable]$Seams = @{}, [hashtable]$Scen = @{}, [hashtable]$Files = @{}) {
        $r = Join-Path (Join-Path $sb 'native') $Name
        if (Test-Path -LiteralPath $r) { Remove-Item -LiteralPath $r -Recurse -Force }
        $d = Join-Path $r 'data'
        foreach ($x in (Join-Path $d 'queue'), (Join-Path $d 'native'), (Join-Path $r 'capture'), (Join-Path $r 'fake')) { $null = New-Item -ItemType Directory -Path $x -Force }
        Copy-Item -LiteralPath (Join-Path $nvTool 'Chat-Session-Agent-Mk5.ps1') -Destination $r -Force
        Copy-Item -LiteralPath (Join-Path $nvTool 'src') -Destination $r -Recurse -Force
        foreach ($j in @($Jobs)) { foreach ($f in "$($j.id).json", $j.promptFile) { Copy-Item -LiteralPath (Join-Path $nvStash $f) -Destination (Join-Path $d 'queue') -Force } }
        # {root} in a job file or the config: this fixture's folder (a new chat's path, an alert command's file)
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $d 'queue') -Filter '*.json' -File)) { Expand-NvRoot $f.FullName $r }
        # answers from the phone off: neither engine's start runs a claude
        # plugin pass on the fake claude (Sync-ChatqAskHook)
        if ($Cfg -is [System.Collections.IDictionary] -and -not $Cfg.Contains('ask')) { $Cfg['ask'] = [ordered]@{ on = $false } }
        Write-NvJson (Join-Path $d 'config.json') $Cfg
        Expand-NvRoot (Join-Path $d 'config.json') $r
        # parallel 1: N is 4 where nothing says, and a twin of the
        # PowerShell watcher is M5's one run at a time; a case that wants side by side says so
        $sm = [ordered]@{ capture = (Join-Path $r 'capture'); spawn = $true; idleSeconds = 99999; handoverOff = $true; parallel = 1 }
        # a plain run's twin: chatqd says its stream state
        if ($script:nvRuns) { $sm['stDump'] = $true }
        foreach ($k in $Seams.Keys) { $sm[$k] = $Seams[$k] }
        # parallel 'config': no seam, so the config key's value (4 where it is absent) decides
        if ($sm['parallel'] -is [string]) { $sm.Remove('parallel') }
        Write-NvJson (Join-Path $r 'seams.json') $sm
        Expand-NvRoot (Join-Path $r 'seams.json') $r
        foreach ($k in $Files.Keys) {
            $fp = Join-Path $r $k
            $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
            [IO.File]::WriteAllText($fp, [string]$Files[$k], $utf8)
        }
        # $script:nvAskText (a case's stand-in for answers the phone sent, see the ask cases): put in
        # ahead of each engine's own loop, the PS watcher's nv-watch.ps1 and the step script chatqd runs
        $watch = $nvWatchPs1
        if ($script:nvAskText) {
            [IO.File]::WriteAllText((Join-Path $r 'nv-ask.ps1'), $script:nvAskText, $utf8)
            $watch = $watch.Replace("Invoke-ChatqWatchLoop`r`n", ". (Join-Path `$PSScriptRoot 'nv-ask.ps1')`r`nInvoke-ChatqWatchLoop`r`n")
            $stepPs1 = Join-Path $r 'src\native-step.ps1'
            [IO.File]::WriteAllText($stepPs1, [IO.File]::ReadAllText($stepPs1, $utf8).Replace("Invoke-ChatqNativeStep -In `$In -Out `$Out", ". '$(Join-Path $r 'nv-ask.ps1')'`r`nInvoke-ChatqNativeStep -In `$In -Out `$Out"), $utf8)
        }
        [IO.File]::WriteAllText((Join-Path $r 'nv-watch.ps1'), $watch, $utf8)
        $st = Join-Path $here 'fixtures\stream'
        $run = "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $here 'fake-agent.ps1')`""
        $head = "@echo off`r`nsetlocal EnableDelayedExpansion`r`nset `"FAKE_ARGV=%*`"`r`n"
        $tail = "if not `"!FAKE_ARGV:--version=!`"==`"!FAKE_ARGV!`" (`r`n$run <nul`r`nexit /b`r`n)`r`n$run`r`n"
        # a record's folder: cmd seeds %RANDOM% by the second, so two calls in one second
        # get the same number - the time's last two digits (hundredths) keep them apart
        $rec = Join-Path $r 'fake\probe'
        $isProbe = { param($Flag) "if not `"!FAKE_ARGV:$Flag=!`"==`"!FAKE_ARGV!`"" }
        # a plain run's twin: each run, not a probe or a version call, is recorded as the fake saw it
        $runRec = { param($Probe) if ($script:nvRuns) { "if `"!FAKE_ARGV:$Probe=!`"==`"!FAKE_ARGV!`" if `"!FAKE_ARGV:--version=!`"==`"!FAKE_ARGV!`" set `"FAKE_RECORD=$(Join-Path $r 'fake\run')\%RANDOM%%RANDOM%%TIME:~-2%`"`r`n" } else { '' } }
        $cl = "if not `"!FAKE_ARGV:--resume=!`"==`"!FAKE_ARGV!`" if defined NV_RUN_SLEEP set `"FAKE_SLEEP=!NV_RUN_SLEEP!`"`r`n" + (& $runRec '--no-session-persistence') +
        "if not `"!FAKE_ARGV:$nvFailId=!`"==`"!FAKE_ARGV!`" set `"FAKE_SCENARIO=$st\error.jsonl`"`r`n" +
        "$(& $isProbe '--no-session-persistence') set `"FAKE_RECORD=$rec\%RANDOM%%RANDOM%%TIME:~-2%`"`r`n"
        # the run's scenario by its number: the runs recorded so far count (a run is neither a probe nor a version call)
        # (@(if ...) keeps a one-scenario list a list: the bare if would hand back its one string, and $nvAt[0] a character)
        $nvAt = @(if ($Scen.ContainsKey('claude')) { $Scen['claude'] })
        if ($nvAt.Count) {
            $isRun = "if `"!FAKE_ARGV:--no-session-persistence=!`"==`"!FAKE_ARGV!`" if `"!FAKE_ARGV:--version=!`"==`"!FAKE_ARGV!`" "
            $cl += "set N=0`r`nfor /d %%d in (`"$r\fake\run\*`") do set /a N+=1`r`n"
            for ($i = 0; $i -lt $nvAt.Count; $i++) {
                $pick = if ($i -lt $nvAt.Count - 1) { "if `"!N!`"==`"$i`"" } else { "if !N! GEQ $i" }
                $cl += "$isRun$pick set `"FAKE_SCENARIO=$($nvAt[$i])`"`r`n"
            }
        }
        # claude '@soon': the probe says limited until soonSec s from now - the fixture's own scenario, made as it is - and allowed
        # once <root>\probe-ok is there (run-reset)
        if ($Probe['claude'] -eq '@soon') {
            $soon = Join-Path $r 'fake\soon.jsonl'
            $until = [DateTimeOffset]::UtcNow.AddSeconds([int]$Probe['soonSec']).ToUnixTimeSeconds()
            [IO.File]::WriteAllText($soon, ([IO.File]::ReadAllText((Join-Path $st 'rejected.jsonl'), $utf8)).Replace('{{RESETS}}', "$until"), $utf8)
            $cl += "$(& $isProbe '--no-session-persistence') if not exist `"$r\probe-ok`" set `"FAKE_SCENARIO=$soon`"`r`n"
        }
        elseif ($Probe['claude']) { $cl += "$(& $isProbe '--no-session-persistence') set `"FAKE_SCENARIO=$($Probe['claude'])`"`r`n" }
        if ($Probe['claudeModel']) { $cl += "$(& $isProbe '--no-session-persistence') $(& $isProbe '--model') set `"FAKE_SCENARIO=$($Probe['claudeModel'])`"`r`n" }
        [IO.File]::WriteAllText((Join-Path $r 'fake\claude.cmd'), $head + $cl + $tail, [Text.Encoding]::ASCII)
        $cx = "set `"FAKE_SCENARIO=$st\codex-done.jsonl`"`r`n" + (& $runRec '--ephemeral') + "$(& $isProbe '--ephemeral') set `"FAKE_RECORD=$rec\%RANDOM%%RANDOM%%TIME:~-2%`"`r`n"
        if ($Probe['codex']) { $cx += "$(& $isProbe '--ephemeral') set `"FAKE_SCENARIO=$($Probe['codex'])`"`r`n" }
        [IO.File]::WriteAllText((Join-Path $r 'fake\codex.cmd'), $head + $cx + $tail, [Text.Encoding]::ASCII)
        # agy has no probe and no version call: its run is the whole of what the fake sees
        $ag = "set `"FAKE_SCENARIO=$st\agy-done.jsonl`"`r`n"
        [IO.File]::WriteAllText((Join-Path $r 'fake\agy.cmd'), $head + $ag + $tail, [Text.Encoding]::ASCII)
        return $r
    }
    # chatqrun -Now's wake, as Send-ChatqWake writes it
    function Send-NvNow([string]$Root) { [IO.File]::WriteAllText((Join-Path $Root 'data\wake'), "now`r`n", [Text.Encoding]::ASCII) }
    # a watcher as each engine is started, in your home folder, on the
    # fixture's CLIs and seams, with the watcher's parts and no FAKE_ of the
    # runner's; stdin closed at once, as a hidden console's never is
    function Start-NvEngine([string]$Root, [string]$Engine, [hashtable]$Env = @{}) {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $seams = Join-Path $Root 'seams.json'
        if ($Engine -eq 'ps') {
            $psi.FileName = $nvPs
            $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $Root 'nv-watch.ps1')`" -Seams `"$seams`""
        }
        else {
            $a = @((Get-ChatqWatcherLaunch (Join-Path $Root 'Chat-Session-Agent-Mk5.ps1') -Native $nvExe).Args)
            $a[2] = $Root
            $psi.FileName = $nvExe
            $psi.Arguments = ConvertTo-ChatqArgLine $a
        }
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.WorkingDirectory = $HOME
        $psi.RedirectStandardInput = $true
        $ev = $psi.EnvironmentVariables
        foreach ($n in @($ev.Keys)) { if ($n -like 'FAKE_*' -or $n -like 'NV_*') { $ev.Remove($n) } }
        foreach ($n in 'CHATQ_ALLPARTS', 'CHATQ_CHATQD', 'CHATQ_ENGINE') { $ev.Remove($n) }
        $ev['CHATQ_WATCHER'] = '1'
        $ev['CHATQ_NATIVE_SEAMS'] = $seams
        $ev['CHATQ_CLAUDE'] = Join-Path $Root 'fake\claude.cmd'
        $ev['CHATQ_CODEX'] = Join-Path $Root 'fake\codex.cmd'
        $ev['CHATQ_ANTIGRAVITY'] = Join-Path $Root 'fake\agy.cmd'
        foreach ($k in $Env.Keys) { $ev[$k] = ([string]$Env[$k]).Replace('{root}', $Root) }
        $p = [System.Diagnostics.Process]::Start($psi)
        $p.StandardInput.Close()
        return $p
    }
    # a process this test started, and what it started in turn
    function Stop-NvTree([int]$Id) {
        foreach ($c in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $Id" -EA SilentlyContinue)) { Stop-NvTree ([int]$c.ProcessId) }
        Stop-Process -Id $Id -Force -EA SilentlyContinue
    }
    # its exit, within $Secs; meanwhile, every 200 ms, the pids a running
    # job is under (its runnerPid, state.json's pid, watcher.pid) and the
    # case's $During
    function Wait-NvEngine($P, [string]$Root, [scriptblock]$During, [int]$Secs = 300) {
        $d = Join-Path $Root 'data'
        $seen = [System.Collections.Generic.List[string]]::new()
        # state.json's set of runs beside it: the running job's id = its runs, and slots
        $sets = [System.Collections.Generic.List[string]]::new()
        $until = (Get-Date).AddSeconds($Secs)
        while (-not $P.HasExited -and (Get-Date) -lt $until) {
            foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $d 'queue') -Filter '*.json' -File -EA SilentlyContinue)) {
                $j = try { [IO.File]::ReadAllText($f.FullName) | ConvertFrom-Json } catch { $null }
                if (-not $j -or $j.state -ne 'running') { continue }
                $s = try { [IO.File]::ReadAllText((Join-Path $d 'state.json')) | ConvertFrom-Json } catch { $null }
                # state.json caught mid-write reads as nothing: no sample
                if (-not $s) { continue }
                $w = try { [IO.File]::ReadAllText((Join-Path $d 'watcher.pid')).Trim() } catch { '' }
                $seen.Add("$($j.runnerPid)/$($s.pid)/$w")
                $sets.Add("$($j.id)=$(@($s.runs) -join ',')|$($s.slots)")
            }
            if ($During) { & $During }
            Start-Sleep -Milliseconds 200
        }
        $exited = $P.HasExited
        if (-not $exited) { Stop-NvTree $P.Id }
        return [pscustomobject]@{ Pid = $P.Id; Exited = $exited; Pids = @($seen); Sets = @($sets) }
    }
    # {root} in a fixture's JSON file, the folder as JSON writes it
    function Expand-NvRoot([string]$Path, [string]$Root) {
        $x = [IO.File]::ReadAllText($Path)
        if ($x.Contains('{root}')) { [IO.File]::WriteAllText($Path, $x.Replace('{root}', $Root.Replace('\', '\\')), $utf8) }
    }
    function Get-NvMask([string]$Text, [int]$WPid, [string]$Root) {
        $t = $Text
        if ($Root) { $t = $t -replace [regex]::Escape($Root.Replace('\', '\\')), '<root>' -replace [regex]::Escape($Root), '<root>' }
        $t = $t -replace '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)?', '<at>' -replace '\b\d\d?:\d\d(:\d\d)?\b', '<hh:mm>'
        # a run's length in a done alert ("<1m, 2 turns"): a loaded PC makes one engine's run a minute
        $t = $t -replace '(?<= )(<1m|\d+[mhd]( \d+m)?)(?=, \d+ turns?\b)', '<dur>'
        # the footer's time left until a limit resets ("5h 100% (1h35m)"): the engines run one after the other, and a minute may pass between
        $t = $t -replace '(?<=%|limited) \((\d+d\d+h|\d+h\d+m|\d+m)\)', ' (<left>)'
        # the footer's chat counts: chatqd shows them only from a fresh overlay.json (the registry rebuild is the overlay's, and slow), PowerShell always
        $t = $t -replace " $([char]0xB7) \d+ working(, \d+ waiting)?", ''
        if ($WPid) { $t = $t -replace "\b$WPid\b", '<pid>' }
        return $t
    }
    # a JSON value as one string, each object's names in order: two files
    # that read the same are the same string
    function ConvertTo-NvCanon($V) {
        if ($null -eq $V) { return 'null' }
        if ($V -is [System.Management.Automation.PSCustomObject]) { return '{' + ((@($V.PSObject.Properties | Sort-Object Name) | ForEach-Object { "$($_.Name)=$(ConvertTo-NvCanon $_.Value)" }) -join ';') + '}' }
        if ($V -is [System.Collections.IList]) { return '[' + ((@($V) | ForEach-Object { ConvertTo-NvCanon $_ }) -join ',') + ']' }
        return (ConvertTo-Json $V -Compress)
    }
    # what a run left: the logs, the job files and state.json, masked
    function Read-NvRun([string]$Root, $Run) {
        $d = Join-Path $Root 'data'
        $txt = { param($p) if (Test-Path -LiteralPath $p) { Read-NvShared $p } else { '' } }
        $logs = @{}
        foreach ($n in 'watcher.log', 'jobs.log', 'alerts.log', 'replies.log', 'chatqd.log') { $logs[$n] = Get-NvMask (& $txt (Join-Path $d "logs\$n")) $Run.Pid $Root }
        $jobs = [ordered]@{}
        $states = [ordered]@{}
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $d 'queue') -Filter '*.json' -File | Sort-Object Name)) {
            $j = (Get-NvMask (& $txt $f.FullName) 0 $Root) | ConvertFrom-Json
            $jobs[$f.Name] = ConvertTo-NvCanon $j
            $states[$f.Name] = "$($j.state)"
        }
        $st = (Get-NvMask (& $txt (Join-Path $d 'state.json')) 0 $Root) | ConvertFrom-Json
        # each probe the CLI was asked, in order: its arguments and its stdin
        $probes = @(Get-ChildItem -LiteralPath (Join-Path $Root 'fake\probe') -Directory -EA SilentlyContinue | Sort-Object CreationTimeUtc, Name | ForEach-Object {
                $in = Join-Path $_.FullName 'stdin.bin'
                (Get-NvMask (& $txt (Join-Path $_.FullName 'argv.txt')) 0 $Root) + ' <' + $(if (Test-Path -LiteralPath $in) { $utf8.GetString([IO.File]::ReadAllBytes($in)) } else { '(none)' })
            })
        # each run the CLI was given, in order: its arguments, stdin and the environment names it saw
        $runs = @(Get-ChildItem -LiteralPath (Join-Path $Root 'fake\run') -Directory -EA SilentlyContinue | Sort-Object CreationTimeUtc, Name | ForEach-Object {
                $in = Join-Path $_.FullName 'stdin.bin'
                Get-NvMask ((& $txt (Join-Path $_.FullName 'argv.txt')) + ' <' + $(if (Test-Path -LiteralPath $in) { $utf8.GetString([IO.File]::ReadAllBytes($in)) } else { '(none)' }) + '> ' + ((& $txt (Join-Path $_.FullName 'env.txt')) -replace "`r?`n", ',')) 0 $Root
            })
        # a permit run's record of the bridge (the fake's permit.jsonl: whether it came up, each answer it gave, whether it left),
        # and what data\permit still holds: the bridge's time and the ids it was given masked
        $permit = @(Get-ChildItem -LiteralPath (Join-Path $Root 'fake\run') -Directory -EA SilentlyContinue | Sort-Object CreationTimeUtc, Name | ForEach-Object {
                (Get-NvMask (& $txt (Join-Path $_.FullName 'permit.jsonl')) 0 $Root) -replace '"ms":\d+', '"ms":<n>'
            })
        $launch = @(Get-ChildItem -LiteralPath (Join-Path $Root 'fake\run') -Directory -EA SilentlyContinue | Sort-Object CreationTimeUtc, Name | ForEach-Object { (Get-NvMask (& $txt (Join-Path $_.FullName 'launch.txt')) 0 $Root).Trim() })
        $permitLeft = (@(Get-ChildItem -LiteralPath (Join-Path $d 'permit') -Recurse -Force -EA SilentlyContinue | ForEach-Object { $_.Name -replace '^[0-9a-z]{10,}\.', '<rid>.' }) -join ',')
        # the chats' transcripts under the fixture's own home, the names and ids masked
        $jsonl = @(Get-ChildItem -LiteralPath (Join-Path $Root 'home') -Recurse -Filter '*.jsonl' -File -EA SilentlyContinue | Sort-Object Name | ForEach-Object {
                (Get-NvMask ($_.Name + ':' + (& $txt $_.FullName)) 0 $Root) -replace '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', '<uuid>'
            })
        # what else was left in data\ and the hook's record, the run-state as it ended
        $files = (@(Get-ChildItem -LiteralPath $d -File | Where-Object { $_.Name -notin 'watcher.pid', 'state.json', 'queue.md', 'config.json' } | Sort-Object Name | ForEach-Object { $_.Name }) -join ',')
        $stPid = if ($st) { $st.pid } else { $null }
        if ($st) { $st.PSObject.Properties.Remove('pid') }
        return [pscustomobject]@{ Root = $Root; Pid = $Run.Pid; Exited = $Run.Exited; Pids = $Run.Pids; Sets = $Run.Sets; Logs = $logs; Jobs = $jobs; States = $states
            State = (ConvertTo-NvCanon $st); StatePid = $stPid; Probes = $probes; Board = (Get-NvMask (& $txt (Join-Path $d 'queue.md')) $Run.Pid $Root)
            Captures = (@(Get-ChildItem -LiteralPath (Join-Path $Root 'capture') -File | Sort-Object Name | ForEach-Object { $_.Name }) -join ',')
            Runs = $runs; Permit = $permit; Launch = $launch; PermitLeft = $permitLeft; Jsonl = $jsonl; Files = $files; RunState = ((Get-NvMask (& $txt (Join-Path $d 'run-state')) $Run.Pid $Root) -replace '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', '<uuid>'); Hook = (Get-NvMask (& $txt (Join-Path $Root 'hook.txt')) $Run.Pid $Root); Usage = ((Get-NvMask (& $txt (Join-Path $d 'usage-alerts.json')) 0 $Root) -replace '\d{7,}', '<min>' -replace '\s*[\r\n]+\s*', '' -replace '":\s+"', '":"'); Auto = (Get-NvMask (& $txt (Join-Path $d 'auto-continue.json')) 0 $Root)
            Dumps = @(Get-ChildItem -LiteralPath (Join-Path $d 'native') -Filter 'st-*.json' -File -EA SilentlyContinue | Sort-Object Name | ForEach-Object { (& $txt $_.FullName) })
        }
    }
    # a case under each engine in turn, on fixtures alike but for their name
    # -StopOn: a watcher.log pattern; the case writes data\stop once a line
    # matches it, which ends a watcher that would otherwise wait for good
    # -Phone: @{ Act = 'permit'|'refuse'|'stop'|$null; Note } - a phone that answers each permission push
    # the engine sends it (Invoke-NvPhone, in the case's -During or on its own) with a sealed reply put in
    # <root>\feed.txt: the PS watcher's poll seam reads it, chatqd's fake ntfy serves it
    function Invoke-NvTwin([string]$Name, $Jobs, [switch]$Now, [scriptblock]$During, [hashtable]$Env = @{}, $Cfg = $nvCfg, [hashtable]$Probe = @{}, [hashtable]$Seams = @{}, [string]$StopOn, [switch]$Runs, [hashtable]$Run = @{}, [hashtable]$Files = @{}, [int]$Secs = 300, [hashtable]$Phone, [scriptblock]$Before, [scriptblock]$After) {
        $out = [ordered]@{}
        $script:nvRuns = [bool]$Runs
        # a permission push opens the reply window, and a watcher with one open listens on for good: -StopOn it
        if ($Phone -and -not $During) { $During = { Invoke-NvPhone; if ($script:nvCase.StopOn) { & $nvStopOn } } }
        if ($StopOn -and -not $During) { $During = $nvStopOn }
        foreach ($e in 'ps', 'native') {
            $fake = $null
            $ctx = $null
            try {
                $sm = @{} + $Seams
                # neither engine looks for this PC's own VS Code Codex: with one
                # running, a rollout the other twin's CLI still held sent one
                # twin's Codex job through the sidebar and the other's through exec
                if (-not $sm.ContainsKey('codexSidebarProcs')) { $sm['codexSidebarProcs'] = $false }
                if ($Phone) {
                    if ($e -eq 'ps') { $sm['nvFeedFile'] = '{root}\feed.txt' }
                    else {
                        $fake = Start-NvFakeNtfy '' (Join-Path (Join-Path (Join-Path $sb 'native') "$Name-$e") 'feed.txt')
                        $sm['ntfyBase'] = $fake.Base
                    }
                }
                $r = New-NvFixture "$Name-$e" $Jobs $Cfg $Probe $sm $Run $Files
                # (a case's own -Files feed.txt stands: messages on the phone before the engine starts)
                if ($Phone -and -not (Test-Path -LiteralPath (Join-Path $r 'feed.txt'))) { [IO.File]::WriteAllText((Join-Path $r 'feed.txt'), '', $utf8) }
                if ($Now) { Send-NvNow $r }
                # -Before { param($Root) }: what the case sets up outside the fixture (a window's processes) before the
                # engine starts, its result kept as the run's Ctx for -During and the comparison; -After tears it down
                $ctx = if ($Before) { & $Before $r } else { $null }
                $script:nvCase = @{ Root = $r; Done = $false; StopOn = $StopOn; Ctx = $ctx; Phone = $(if ($Phone) { @{ Act = $Phone['Act']; Note = [string]$Phone['Note']; Answered = @{}; Lines = @() } }) }
                $p = Start-NvEngine $r $e $Env
                $out[$e] = Read-NvRun $r (Wait-NvEngine $p $r $During $Secs)
                $out[$e] | Add-Member -NotePropertyName Ctx -NotePropertyValue $ctx
            }
            finally {
                if ($fake) { $fake.Listener.Stop(); $null = $fake.Rs.Stop(); $fake.Rs.Dispose() }
                if ($After -and $ctx) { & $After $ctx }
            }
        }
        return $out
    }
    # the phone of a -Phone case: each permission push in the capture it has not answered is answered as
    # the case's Act says (a permit names the card's own h), sealed as the page seals it, and the whole
    # feed put where the engine reads it
    function Invoke-NvPhone {
        $c = $script:nvCase
        $ph = $c.Phone
        if (-not $ph -or -not $ph.Act) { return }
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $c.Root 'capture') -Filter 'join-*.json' -File -EA SilentlyContinue | Sort-Object { [int]($_.BaseName -replace '\D', '') })) {
            $j = try { Read-ChatqJson $f.FullName } catch { $null }
            if (-not $j -or -not $j.url) { continue }
            $pu = Get-JoinPush $j.url
            $aid = $pu.F['a']
            if ($pu.F['e'] -cne 'permission' -or $ph.Answered.ContainsKey($aid)) { continue }
            $card = Unprotect-ChatqPermitCard $pu.F['r'] ([byte[]](1..32))
            if (-not $card.Ok) { continue }
            $o = [ordered]@{ v = 1; act = $ph.Act; text = $ph.Note; nonce = (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16)); ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
            if ($ph.Act -eq 'permit') { $o['h'] = [string]$card.Payload.h }
            $lines = @($ph.Lines) + (& $nvLsLine "nvph$($ph.Answered.Count + 1)" (Protect-ChatqReplyMessage -Key $nvLsKey -Aid $aid -Payload ($o | ConvertTo-Json -Compress)))
            # the writer holds the file while it writes, and a poll that meets it reads nothing this time
            # (a sharing violation, never half a line); then tried again at the next sample
            try { [IO.File]::WriteAllText((Join-Path $c.Root 'feed.txt'), ($lines -join "`n") + "`n", $utf8) } catch { continue }
            $ph.Lines = $lines
            $ph.Answered[$aid] = $true
        }
    }
    # the stop line of a case with -StopOn
    $nvStopOn = {
        $c = $script:nvCase
        $wl = Join-Path $c.Root 'data\logs\watcher.log'
        if (-not $c.Done -and (Test-Path -LiteralPath $wl) -and (Read-NvShared $wl) -like $c.StopOn) {
            [IO.File]::WriteAllText((Join-Path $c.Root 'data\stop'), '', $utf8)
            $c.Done = $true
        }
    }
    # -Kinds: what was captured is compared by kind (toast, join, ...) and
    # not required to be nothing, for a case whose alerts are pushed
    function Compare-NvTwin($T, [switch]$Kinds) {
        $a = $T.ps
        $b = $T.native
        $bad = @()
        if (-not $a.Exited -or -not $b.Exited) { $bad += "exited: ps $($a.Exited), native $($b.Exited)" }
        foreach ($n in 'watcher.log', 'jobs.log', 'alerts.log', 'replies.log') {
            # why a job waits is said at the next pass over the queue: whether one
            # comes before the stop, or before a retry is due, is the engine's
            # speed. The words themselves are held alike by timers.json
            $x = @($a.Logs[$n] -split "`n" | Where-Object { $_ -notmatch '^<at>  #\d+ waits: ' })
            $y = @($b.Logs[$n] -split "`n" | Where-Object { $_ -notmatch '^<at>  #\d+ waits: ' })
            for ($i = 0; $i -lt [Math]::Max($x.Count, $y.Count); $i++) {
                if ($x[$i] -cne $y[$i]) { $bad += "$n line $($i + 1): ps '$($x[$i])', native '$($y[$i])'"; break }
            }
        }
        foreach ($n in @(@($a.Jobs.Keys) + @($b.Jobs.Keys) | Select-Object -Unique)) { if ($a.Jobs[$n] -cne $b.Jobs[$n]) { $bad += "$n`: ps $($a.Jobs[$n]) / native $($b.Jobs[$n])" } }
        if ($a.State -cne $b.State) { $bad += "state.json: ps $($a.State) / native $($b.State)" }
        if ($a.StatePid -ne $a.Pid -or $b.StatePid -ne $b.Pid) { $bad += "state.json pid: ps $($a.StatePid) of $($a.Pid), native $($b.StatePid) of $($b.Pid)" }
        if ($a.Board -cne $b.Board) { $bad += "queue.md: ps '$($a.Board)' / native '$($b.Board)'" }
        if ($Kinds) {
            $ka = (@($a.Captures -split ',' | Where-Object { $_ } | ForEach-Object { $_ -replace '-\d+\.json$', '' }) | Sort-Object) -join ','
            $kb = (@($b.Captures -split ',' | Where-Object { $_ } | ForEach-Object { $_ -replace '-\d+\.json$', '' }) | Sort-Object) -join ','
            if ($ka -cne $kb) { $bad += "captured kinds: ps '$ka', native '$kb'" }
        }
        elseif ($a.Captures -or $b.Captures) { $bad += "captured: ps '$($a.Captures)', native '$($b.Captures)'" }
        # the probes the CLI was asked: its arguments and stdin, as the fake saw them
        # a plain run's records: the CLI's calls, the transcripts, the files in data\, the run-state, the hook's lines
        if ($script:nvRuns) {
            if ((@($a.Runs) -join "`n") -cne (@($b.Runs) -join "`n")) { $bad += "runs: ps '$(@($a.Runs) -join ' // ')', native '$(@($b.Runs) -join ' // ')'" }
            if ((@($a.Jsonl) -join "`n") -cne (@($b.Jsonl) -join "`n")) { $bad += "transcripts: ps '$(@($a.Jsonl) -join ' // ')', native '$(@($b.Jsonl) -join ' // ')'" }
            if ($a.Files -cne $b.Files) { $bad += "data files: ps '$($a.Files)', native '$($b.Files)'" }
            if ($a.RunState -cne $b.RunState) { $bad += "run-state: ps '$($a.RunState)', native '$($b.RunState)'" }
            if ($a.Usage -cne $b.Usage) { $bad += "usage-alerts.json: ps '$($a.Usage)', native '$($b.Usage)'" }
            if ($a.Hook -cne $b.Hook) { $bad += "hook: ps '$($a.Hook)', native '$($b.Hook)'" }
            if ((@($a.Permit) -join "`n") -cne (@($b.Permit) -join "`n")) { $bad += "the bridge's record: ps '$(@($a.Permit) -join ' // ')', native '$(@($b.Permit) -join ' // ')'" }
            if ($a.PermitLeft -cne $b.PermitLeft) { $bad += "data\permit left: ps '$($a.PermitLeft)', native '$($b.PermitLeft)'" }
            # as values: the two engines space a file differently
            $ca = if ($a.Auto) { ConvertTo-NvCanon ($a.Auto | ConvertFrom-Json) } else { '' }
            $cb = if ($b.Auto) { ConvertTo-NvCanon ($b.Auto | ConvertFrom-Json) } else { '' }
            if ($ca -cne $cb) { $bad += "auto-continue.json: ps '$ca', native '$cb'" }
        }
        if ((@($a.Probes) -join "`n") -cne (@($b.Probes) -join "`n")) { $bad += "probes: ps '$(@($a.Probes) -join ' // ')', native '$(@($b.Probes) -join ' // ')'" }
        return $bad
    }
    # the capture folder's numbers: chatqd and the
    # steps that still alert from PowerShell write by the same first-free rule,
    # so each kind's numbers are 1..n with no gap and no file empty or half
    # written; what is wrong, as lines
    function Get-NvCaptureGaps([string]$Root) {
        foreach ($g in @(Get-ChildItem -LiteralPath (Join-Path $Root 'capture') -File -Filter '*-*.json' | Group-Object { $_.BaseName -replace '-\d+$', '' })) {
            $n = @($g.Group | ForEach-Object { [int]($_.BaseName -replace '^.*-', '') } | Sort-Object)
            if (($n -join ',') -cne ((1..$n.Count) -join ',')) { "$($g.Name) numbers $($n -join ',')" }
            foreach ($f in $g.Group) { if (-not (Read-ChatqJson $f.FullName)) { "$($f.Name) holds no JSON" } }
        }
    }
    # every sample of a running job: runnerPid = state.json's pid = watcher.pid = the watcher's
    function Test-NvPids($R) { $R.Pids.Count -gt 0 -and -not @($R.Pids | Where-Object { $_ -cne "$($R.Pid)/$($R.Pid)/$($R.Pid)" }).Count }
    # and state.json's set of runs: the running job's id alone, as soon as the watcher has saved it (a sample
    # can come between the job file and that save: no runs yet), one slot - and seen so at least once
    function Test-NvSets($R) {
        $bad = 0; $seen = 0
        foreach ($x in @($R.Sets)) {
            $id, $rest = $x -split '=', 2
            $runs, $slots = $rest -split '\|', 2
            if ($slots -ne '1' -or ($runs -and $runs -cne $id)) { $bad++ } elseif ($runs) { $seen++ }
        }
        $seen -gt 0 -and -not $bad
    }

    # a Claude job and a Codex job done, and a run that fails, past the
    # sandbox's limited lanes by a fresh -Now; each Claude run 3 s long, so
    # it is seen running
    $nvA = @((New-NvJob 'plugin' 'twin: a Claude job'), (New-NvJob 'Codex gitignore thread' 'twin: a Codex job'), (New-NvJob 'Old chat about gitignore rules' 'twin: a run that fails'))
    $nvFailId = $nvA[2].sessionId
    $nvTa = Invoke-NvTwin 'twin-pick' $nvA -Now -Env @{ NV_RUN_SLEEP = '3' }
    $nvTaWant = @(foreach ($j in $nvA) { "$($j.id).json" }) -join ','
    $nvTaBad = @(Compare-NvTwin $nvTa)
    foreach ($e in 'ps', 'native') {
        $t = $nvTa[$e]
        if ((@($t.States.Values) -join ',') -cne 'done,done,failed' -or (@($t.States.Keys) -join ',') -cne $nvTaWant) { $nvTaBad += "$e`: jobs $(@($t.States.Keys) -join ',') $(@($t.States.Values) -join ',')" }
        if ($t.Logs['watcher.log'] -notlike '*  woken: -Now*' -or $t.Logs['watcher.log'] -notlike '*  queue empty*') { $nvTaBad += "$e`: watcher.log $($t.Logs['watcher.log'])" }
        if (-not (Test-NvPids $t)) { $nvTaBad += "$e`: pids $($t.Pid) / $($t.Pids -join ' ')" }
        if (-not (Test-NvSets $t)) { $nvTaBad += "$e`: runs/slots in state.json while a job ran: $($t.Sets -join ' ')" }
    }
    Check 'the twin run: a Claude job and a Codex job done and a run failed alike under the PS watcher and chatqd - the logs line for line, job files, state.json, queue.md, nothing captured; a running job''s runnerPid, state.json and watcher.pid the watcher''s, and state.json''s runs the job alone, one slot' (
        $nvA[1].provider -eq 'codex' -and -not $nvTaBad) ($nvTaBad -join ' || ')

    # -Now mid-wait: a job put off an hour on a limited lane; once the
    # watcher waits (state.json has its next), chatqrun -Now
    $nvB = @(New-NvJob 'plugin' 'twin: woken mid-wait' @{ deferUntil = (Get-Date).AddHours(1).ToUniversalTime().ToString('o') })
    $nvWakeMid = {
        $c = $script:nvCase
        if ($c.Done) { return }
        $s = try { [IO.File]::ReadAllText((Join-Path $c.Root 'data\state.json')) | ConvertFrom-Json } catch { $null }
        if ($s -and $s.next) { Start-Sleep -Seconds 1; Send-NvNow $c.Root; $c.Done = $true }
    }
    $nvTb = Invoke-NvTwin 'twin-now' $nvB -During $nvWakeMid
    $nvTbBad = @(Compare-NvTwin $nvTb)
    foreach ($e in 'ps', 'native') {
        $t = $nvTb[$e]
        $wk = Read-TestFile (Join-Path $t.Root 'data\wake')
        if ((@($t.States.Values) -join ',') -cne 'done' -or $t.Logs['watcher.log'] -notlike '*  woken: -Now*' -or "$wk".Trim() -cne 'seen' -or $t.Jobs[0] -notlike '*;deferUntil=null;*') {
            $nvTbBad += "$e`: $(@($t.States.Values) -join ','), wake '$wk', $($t.Jobs[0]) | $($t.Logs['watcher.log'])"
        }
    }
    Check 'the twin run: -Now mid-wait ends the wait, clears the job''s deferUntil, says woken and seen, and the job runs - alike under both' (-not $nvTbBad) ($nvTbBad -join ' || ')

    # a fake ntfy on loopback, for the ntfyBase seam: $Body for every request.
    # -File: the body is that file's text as it stands at each request
    function Start-NvFakeNtfy([string]$Body, [string]$File) {
        $l = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $l.Start()
        $seen = [System.Collections.ArrayList]::Synchronized([System.Collections.ArrayList]::new())
        $rs = [powershell]::Create()
        $null = $rs.AddScript({
                param($L, [string]$Body, $Seen, [string]$File)
                while ($true) {
                    try { $c = $L.AcceptTcpClient() } catch { return }
                    try {
                        $b = if ($File) { try { [IO.File]::ReadAllBytes($File) } catch { [byte[]]@() } } else { [Text.Encoding]::UTF8.GetBytes($Body) }
                        $h = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: application/x-ndjson`r`nContent-Length: $($b.Length)`r`nConnection: close`r`n`r`n")
                        $s = $c.GetStream()
                        $head = [System.Text.StringBuilder]::new()
                        while (-not $head.ToString().EndsWith("`r`n`r`n")) { $x = $s.ReadByte(); if ($x -lt 0) { break }; $null = $head.Append([char]$x) }
                        $null = $Seen.Add(($head.ToString() -split "`r`n")[0])
                        $s.Write($h, 0, $h.Length); $s.Write($b, 0, $b.Length); $s.Flush()
                    }
                    catch { }
                    finally { $c.Close() }
                }
            }).AddArgument($l).AddArgument($Body).AddArgument($seen).AddArgument($File)
        $null = $rs.BeginInvoke()
        [pscustomobject]@{ Base = "http://127.0.0.1:$($l.LocalEndpoint.Port)"; Seen = $seen; Listener = $l; Rs = $rs }
    }

    # a run that opens the reply window: chatqd listens on (M3), with the
    # caches the `reply` step of its loop sent back in its W, and an answer
    # the phone sent lands by chatqd's own look; nothing is handed over. One
    # engine: the PS watcher has listened all along. chatqd's poll fetches a
    # reply to an alert used up from a fake ntfy, which starts the step (junk
    # chatqd refuses by itself); the answer's entry
    # is a stand-in, put in once by the fixture's own native-step.ps1 (a real
    # one needs an answer to a chat that asks). It is looked at 20 s on.
    $nvDp0 = New-NvJob 'plugin' 'a job no CLI takes' @{ runModel = 'bad"model' }   # the next check's; made first, so picked first
    $nvD = New-NvJob 'plugin' 'a run that opens the reply window'
    $nvDcfg = [ordered]@{ toast = $false; handover = $false
        join = [ordered]@{ apiKey = (Protect-ChatqSecret '0123456789abcdef0123456789abcdef'); device = 'group.phone' }
        reply = [ordered]@{ on = $true; topic = (Protect-ChatqSecret 'nvtwintopic'); key = (Protect-ChatqSecret (ConvertTo-ChatqB64Url ([byte[]](1..32)))) }
    }
    $nvDr = New-NvFixture 'listening' @($nvD) $nvDcfg
    Write-NvJson (Join-Path $nvDr 'data\replies.json') ([ordered]@{ alerts = [ordered]@{ nvuseduppq = [ordered]@{
                    at = (Get-NvAgo 3600); expires = (Get-NvAgo -3600); event = 'done'; uses = 20 } } })
    $nvDf = Start-NvFakeNtfy ([ordered]@{ id = 'nvdused001'; time = 1; event = 'message'; topic = 'nvtwintopic'
            message = (Protect-ChatqReplyMessage -Key (ConvertTo-ChatqB64Url ([byte[]](1..32))) -Aid 'nvuseduppq' -Act prompt -Text 'one more') } | ConvertTo-Json -Compress)
    Write-NvJson (Join-Path $nvDr 'seams.json') ([ordered]@{ capture = (Join-Path $nvDr 'capture'); spawn = $true; idleSeconds = 99999; handoverOff = $true; parallel = 1; ntfyBase = $nvDf.Base })
    $nvDt = Join-Path $nvDr 'ask-chat.jsonl'
    [IO.File]::WriteAllText($nvDt, '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_nv","content":"B"}]},"toolUseResult":{"answers":{"Which?":"B"}}}' + "`n", $utf8)
    $nvDstep = Join-Path $nvDr 'src\native-step.ps1'
    $nvDin = "# the harness's stand-in for an answer the phone sent (tests/sections/native.ps1)`r`n" +
    "`$nvPoll = `${function:Invoke-ChatqReplyPoll}`r`n`${function:Invoke-ChatqReplyPoll} = {`r`n    & `$nvPoll @args`r`n" +
    "    if (Test-Path -LiteralPath '$nvDt.in') { return }`r`n    [IO.File]::WriteAllText('$nvDt.in', '')`r`n" +
    "    `$a = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)`r`n    `$a['Which?'] = 'B'`r`n" +
    "    `$script:ChatqAskSent['nvaskrid22'] = @{ Rid = 'nvaskrid22'; At = (Get-Date); ToolUseId = 'toolu_nv'; Answers = `$a; Transcript = '$nvDt'; SessionId = 's-nv'; Title = 'nv ask chat' }`r`n}`r`n"
    [IO.File]::WriteAllText($nvDstep, [IO.File]::ReadAllText($nvDstep, $utf8).Replace("Invoke-ChatqNativeStep -In `$In -Out `$Out", "$nvDin`Invoke-ChatqNativeStep -In `$In -Out `$Out"), $utf8)
    Send-NvNow $nvDr
    $nvDd = Join-Path $nvDr 'data'
    $nvDreplies = Join-Path $nvDd 'logs\replies.log'
    $nvDstop = {
        if (-not $script:nvCase.Done -and (Test-Path -LiteralPath $nvDreplies) -and (Read-NvShared $nvDreplies) -like '*ask nvaskrid22 nv ask chat: landed*') {
            [IO.File]::WriteAllText((Join-Path $nvDd 'stop'), '', $utf8)
            $script:nvCase.Done = $true
        }
    }
    $script:nvCase = @{ Done = $false }
    try {
        $nvDp = Start-NvEngine $nvDr 'native'
        $nvDrun = Wait-NvEngine $nvDp $nvDr $nvDstop 150
    }
    finally { $nvDf.Listener.Stop(); $null = $nvDf.Rs.Stop(); $nvDf.Rs.Dispose() }
    $nvDs = Read-ChatqJson (Join-Path $nvDd 'state.json')
    $nvDl = Read-ChatqJson (Join-Path $nvDd 'native\last.json')
    $nvDcap = @(Get-ChildItem -LiteralPath (Join-Path $nvDr 'capture') -File | ForEach-Object { $_.Name -replace '-\d+\.json$', '' } | Sort-Object -Unique) -join ','
    $nvDwl = Read-NvShared (Join-Path $nvDd 'logs\watcher.log')
    $nvDbad = @()
    if (-not $nvDrun.Exited -or -not $script:nvCase.Done -or
        $nvDwl -notlike "*watcher $($nvDrun.Pid) started*#$($nvD.seq) done*listening for phone replies*ask nvaskrid22 nv ask chat: landed*stop requested*") {
        $nvDbad += "exited $($nvDrun.Exited), landed $($script:nvCase.Done) | $nvDwl"
    }
    # carry.clixml is not looked at: every step leaves one, kept to chatqd's
    # next start (SPEC 4.5), handoff or not
    $nvDho = Test-Path -LiteralPath (Join-Path $nvDd 'native\handoff.json')
    $nvDover = (Read-NvShared (Join-Path $nvDd 'logs\chatqd.log')) -like '*handing over*'
    if ($nvDs.handoff -ne $false -or [int]$nvDs.pid -ne $nvDrun.Pid -or $nvDl.state -cne 'stopped' -or $nvDcap -cne 'down,join' -or $nvDho -or $nvDover) {
        $nvDbad += "state handoff $($nvDs.handoff) pid $($nvDs.pid) (chatqd $($nvDrun.Pid)), last $($nvDl.state), captured $nvDcap, handoff.json $nvDho, handing over $nvDover"
    }
    # a step took the loopback ntfyBase too (the board's down message), and so does chatqd's own
    # whole-answer message for its done alert, as the PowerShell send takes it
    # ($script:ChatqReplyServer): the config names no server
    $nvDdown = @(Get-ChildItem -LiteralPath (Join-Path $nvDr 'capture') -Filter 'down-*.json' -File | ForEach-Object { [string](Read-ChatqJson $_.FullName).url })
    if (-not $nvDdown.Count -or @($nvDdown | Where-Object { $_ -notlike "$($nvDf.Base)/*" }).Count) { $nvDbad += "down to $($nvDdown -join ', ')" }
    Check 'a run that opens the reply window: chatqd listens on, an answer the reply step took in lands by its own look, and nothing is handed over' (
        -not $nvDbad) ($nvDbad -join ' || ')

    # the same jobs with chatqd's connect refused, as a firewall that blocks
    # programs by default refuses it (WSAEACCES; the connectForbidden seam):
    # chatqd hands the window over as 0.10.20 did, W and its caches in
    # handoff.json, and the PS watcher it would start (started here in its
    # place, the spawn seam having recorded it) carries on from them: an
    # answer the phone sent, put into chatqd's handoff.json in between, lands.
    # Both engines, one after the other. The first job, a model no CLI can be
    # handed, is refused: its failed alert opens the window, so chatqd hands
    # over before the second job, which that watcher then runs.
    $nvFr = New-NvFixture 'forbidden' @($nvDp0, $nvD) $nvDcfg
    Write-NvJson (Join-Path $nvFr 'seams.json') ([ordered]@{ capture = (Join-Path $nvFr 'capture'); spawn = $true; idleSeconds = 99999; handoverOff = $true; parallel = 1; ntfyBase = 'http://127.0.0.1:9'; connectForbidden = $true })
    Send-NvNow $nvFr
    $nvFd = Join-Path $nvFr 'data'
    $nvFp = Start-NvEngine $nvFr 'native'
    $nvFrun = Wait-NvEngine $nvFp $nvFr $null 150
    $nvFho = Join-Path $nvFd 'native\handoff.json'
    $nvFask = [ordered]@{ k = 'nvaskrid22'; v = [ordered]@{ _type = 'hashtable'; Rid = 'nvaskrid22'; At = (Get-Date).ToUniversalTime().ToString('o'); ToolUseId = 'toolu_nv'
            Answers = @([ordered]@{ k = 'Which?'; v = 'B' }); Transcript = $nvDt; SessionId = 's-nv'; Title = 'nv ask chat' } } | ConvertTo-Json -Compress -Depth 6
    if (Test-Path -LiteralPath $nvFho) { [IO.File]::WriteAllText($nvFho, ([regex]'"ChatqAskSent"\s*:\s*\[\s*\]').Replace([IO.File]::ReadAllText($nvFho, $utf8), "`"ChatqAskSent`": [$($nvFask.Replace('$', '$$'))]"), $utf8) }
    $nvFh = Read-ChatqJson (Join-Path $nvFd 'native\handoff.json')
    $nvFw = if ($nvFh) { try { ConvertFrom-ChatqStepW $nvFh.w } catch { $null } } else { $null }
    $nvFs = Read-ChatqJson (Join-Path $nvFd 'state.json')
    $nvFl = Read-ChatqJson (Join-Path $nvFd 'native\last.json')
    $nvFsp = Read-ChatqJson (Join-Path $nvFr 'capture\spawn-1.json')
    $nvFcap = @(Get-ChildItem -LiteralPath (Join-Path $nvFr 'capture') -File | ForEach-Object { $_.Name -replace '-\d+\.json$', '' } | Sort-Object -Unique) -join ','
    $nvFbad = @()
    if (-not $nvFrun.Exited -or -not $nvFh -or [int]$nvFh.v -ne 1 -or [int]$nvFh.watcherPid -ne $nvFrun.Pid -or $nvFh.w.handoff -ne $true -or -not $nvFw -or
        -not $nvFw.Caches.ChatqAskSent.ContainsKey('nvaskrid22') -or -not $nvFw.W.scannedAt.Count) { $nvFbad += "handoff.json: exited $($nvFrun.Exited), $($nvFh | ConvertTo-Json -Compress -Depth 3)" }
    if ($nvFs.handoff -ne $true -or [int]$nvFs.pid -ne $nvFrun.Pid -or $nvFl.state -cne 'handed-over' -or $nvFsp.engine -cne 'ps' -or
        $nvFsp.command -notlike "*$(Join-Path $nvFr 'Chat-Session-Agent-Mk5.ps1')*Invoke-ChatqWatchLoop" -or $nvFcap -cne 'join,spawn' -or
        (Read-NvShared (Join-Path $nvFd 'logs\chatqd.log')) -notlike '*handing over to the PowerShell watcher: Windows does not let chatqd connect (a firewall?)*') {
        $nvFbad += "state handoff $($nvFs.handoff) pid $($nvFs.pid), last $($nvFl.state), spawn $($nvFsp.engine) '$($nvFsp.command)', captured $nvFcap"
    }
    $nvFreplies = Join-Path $nvFd 'logs\replies.log'
    # the answer can land before the queued job has run, so the stop waits for
    # the listening line too: it comes only once the queue is empty
    $nvFstop = {
        if (-not $script:nvCase.Done -and (Test-Path -LiteralPath $nvFreplies) -and (Read-NvShared $nvFreplies) -like '*ask nvaskrid22 nv ask chat: landed*' -and
            (Read-NvShared (Join-Path $nvFd 'logs\watcher.log')) -like '*listening for phone replies*') {
            [IO.File]::WriteAllText((Join-Path $nvFd 'stop'), '', $utf8)
            $script:nvCase.Done = $true
        }
    }
    $script:nvCase = @{ Done = $false }
    $nvFpp = Start-NvEngine $nvFr 'ps'
    $nvFps = Wait-NvEngine $nvFpp $nvFr $nvFstop 150
    $nvFwl = Read-NvShared (Join-Path $nvFd 'logs\watcher.log')
    $nvFwant = "*watcher $($nvFrun.Pid) started*#$($nvDp0.seq) refused*the firewall blocks chatqd, so the PowerShell watcher listens for phone replies instead*watcher $($nvFrun.Pid) stopped*" +
    "watcher $($nvFpp.Id) started*carrying on from the watcher before it*#$($nvD.seq) done*listening for phone replies*stop requested*"
    if (-not $nvFps.Exited -or -not $script:nvCase.Done -or $nvFwl -notlike $nvFwant -or
        (Test-Path -LiteralPath (Join-Path $nvFd 'native\handoff.json')) -or (Test-Path -LiteralPath (Join-Path $nvFd 'native\carry.clixml'))) {
        $nvFbad += "the PS watcher: exited $($nvFps.Exited), landed $($script:nvCase.Done) | $nvFwl"
    }
    Check 'a reply window that opens with chatqd''s connect refused (a firewall): chatqd hands over W and its caches in handoff.json as 0.10.20 did, its PS watcher recorded; that watcher carries on from them, the job still queued runs, the phone''s answer lands, and both files go' (
        -not $nvFbad) ($nvFbad -join ' || ')

    # --- chatqd's own duties, no step (docs/m7-spec.md 3.3, 4.2) -----------------
    # A stray file three days old is swept on the first pass and its line said
    # in watcher.log, the waiting job's lane is scanned for a limit, and no
    # step starts: the job waits an hour, so the pass has nothing to run.
    # chatqd alone: what it shows is that no step starts.
    $nvSj = New-NvJob 'plugin' 'a job that waits' @{ notBefore = (Get-Date).AddHours(1).ToUniversalTime().ToString('o') }
    $nvSr = New-NvFixture 'own-duties' @($nvSj) ([ordered]@{ toast = $false; handover = $false })
    $nvSd = Join-Path $nvSr 'data'
    $nvSstray = Join-Path $nvSd 'queue\nvstray.bin'
    [IO.File]::WriteAllText($nvSstray, 'x', $utf8)
    (Get-Item -LiteralPath $nvSstray).CreationTime = (Get-Date).AddDays(-3)
    (Get-Item -LiteralPath $nvSstray).LastWriteTime = (Get-Date).AddDays(-3)
    $nvSstop = {
        if (-not $script:nvCase.Done -and -not (Test-Path -LiteralPath $nvSstray) -and (Test-Path -LiteralPath (Join-Path $nvSd 'state.json')) -and
            ([string](Read-ChatqJson (Join-Path $nvSd 'state.json')).next)) {
            [IO.File]::WriteAllText((Join-Path $nvSd 'stop'), '', $utf8)
            $script:nvCase.Done = $true
        }
    }
    $script:nvCase = @{ Done = $false }
    $nvSp = Start-NvEngine $nvSr 'native'
    $nvSrun = Wait-NvEngine $nvSp $nvSr $nvSstop 120
    $nvSwl = Read-NvShared (Join-Path $nvSd 'logs\watcher.log')
    $nvSdl = Read-NvShared (Join-Path $nvSd 'logs\chatqd.log')
    $nvSjob = Read-ChatqJson (Join-Path $nvSd "queue\$($nvSj.id).json")
    $nvSbad = @()
    if (-not $nvSrun.Exited -or -not $script:nvCase.Done -or $nvSwl -notlike '*removed 1 stray file(s) and folder(s) from data/queue*') { $nvSbad += "exited $($nvSrun.Exited), swept $($script:nvCase.Done) | $nvSwl" }
    if ($nvSdl -like '*step * exited*' -or $nvSdl -like '*helper step*' -or $nvSdl -like '*block scan*' -or $nvSjob.state -cne 'queued') { $nvSbad += "a step started, or the scan failed, or the job moved: $($nvSjob.state) | $nvSdl" }
    Check 'chatqd sweeps a three-day-old stray file on its first pass and says so in watcher.log, scans the waiting job''s lane, and starts no step' (
        -not $nvSbad) ($nvSbad -join ' || ')

    # --- the twin run: listening (native/SPEC.md 3.7, 6.5) ---------------------
    # An open reply window and an empty queue, under each engine: chatqd
    # fetches the batch from a fake ntfy on loopback (the ntfyBase seam), the
    # PS watcher is given the same text through its poll seam. Each is
    # stopped once it says it listens, or ends by itself. Compared as the
    # twin runs are, replies.log too, and the captures by kind and Join text.
    function Invoke-NvListenTwin([string]$Name, $Cfg, $Replies, [string]$Feed) {
        $f = Start-NvFakeNtfy $Feed
        $out = [ordered]@{}
        try {
            foreach ($e in 'ps', 'native') {
                $r = New-NvFixture "$Name-$e" @() $Cfg
                if ($Replies) { Write-NvJson (Join-Path $r 'data\replies.json') $Replies }
                Write-NvJson (Join-Path $r 'seams.json') ([ordered]@{ capture = (Join-Path $r 'capture'); spawn = $true; idleSeconds = 99999; handoverOff = $true; parallel = 1; ntfyBase = $f.Base; nvFeed = $Feed })
                $script:nvCase = @{ Root = $r; Done = $false }
                $stopper = {
                    $c = $script:nvCase
                    $wl = Join-Path $c.Root 'data\logs\watcher.log'
                    if (-not $c.Done -and (Test-Path -LiteralPath $wl) -and (Read-NvShared $wl) -like '*listening for phone replies*') {
                        [IO.File]::WriteAllText((Join-Path $c.Root 'data\stop'), '', $utf8)
                        $c.Done = $true
                    }
                }
                $p0 = $f.Seen.Count
                $p = Start-NvEngine $r $e
                $t = Read-NvRun $r (Wait-NvEngine $p $r $stopper 150)
                # a refusal's age, and a ping's, moves on between the two runs
                foreach ($n in @($t.Logs.Keys)) { $t.Logs[$n] = $t.Logs[$n] -replace 'sent \d+ s ago', 'sent <n> s ago' -replace 'after \d+ s\b', 'after <n> s' }
                $joins = @(Get-ChildItem -LiteralPath (Join-Path $r 'capture') -Filter 'join-*.json' -File | Sort-Object { [int]($_.BaseName -replace '\D', '') } |
                        ForEach-Object { (Get-NvMask ([string](Get-JoinPush (Read-ChatqJson $_.FullName).url).Q['text']) 0 $r) -replace 'sent \d+ s ago', 'sent <n> s ago' -replace 'after \d+ s\b', 'after <n> s' })
                $t | Add-Member -NotePropertyName Polls -NotePropertyValue ($f.Seen.Count - $p0)
                $t | Add-Member -NotePropertyName Kinds -NotePropertyValue ((@($t.Captures -split ',' | Where-Object { $_ } | ForEach-Object { $_ -replace '-\d+\.json$', '' }) | Sort-Object) -join ',')
                $t | Add-Member -NotePropertyName Joins -NotePropertyValue ($joins -join ' / ')
                $out[$e] = $t
            }
        }
        finally { $f.Listener.Stop(); $null = $f.Rs.Stop(); $f.Rs.Dispose() }
        return $out
    }
    function Compare-NvListenTwin($T) {
        $bad = @(Compare-NvTwin $T | Where-Object { $_ -notlike 'captured: *' })
        $x = @($T.ps.Logs['replies.log'] -split "`n")
        $y = @($T.native.Logs['replies.log'] -split "`n")
        for ($i = 0; $i -lt [Math]::Max($x.Count, $y.Count); $i++) {
            if ($x[$i] -cne $y[$i]) { $bad += "replies.log line $($i + 1): ps '$($x[$i])', native '$($y[$i])'"; break }
        }
        if ($T.ps.Kinds -cne $T.native.Kinds) { $bad += "captured: ps '$($T.ps.Kinds)', native '$($T.native.Kinds)'" }
        if ($T.ps.Joins -cne $T.native.Joins) { $bad += "Join texts: ps '$($T.ps.Joins)', native '$($T.native.Joins)'" }
        if ($T.ps.Polls) { $bad += "the PS watcher fetched $($T.ps.Polls) time(s)" }
        return $bad
    }
    $nvLsKey = ConvertTo-ChatqB64Url ([byte[]](1..32))
    $nvLsTopic = 'nvlistentopic'
    $nvLsJoin = [ordered]@{ apiKey = (Protect-ChatqSecret '0123456789abcdef0123456789abcdef'); device = 'group.phone' }
    $nvLsLine = { param([string]$Id, [string]$Message) ([ordered]@{ id = $Id; time = 1; event = 'message'; topic = $nvLsTopic; message = $Message } | ConvertTo-Json -Compress) }
    $nvLsAt = { param([double]$Hours) (Get-Date).AddHours($Hours).ToUniversalTime().ToString('o') }

    # paired: junk, then a reply to an alert that has expired, one sent 13 h
    # ago, and one to an alert answered 20 times already - one batch, so one
    # reply step; each refusal one Join push with no link. An alert id is
    # ten base32 letters (a-z, 2-7), or the reply is format junk
    $nvLsCfg = [ordered]@{ toast = $false; handover = $false; join = $nvLsJoin
        reply = [ordered]@{ on = $true; topic = (Protect-ChatqSecret $nvLsTopic); key = (Protect-ChatqSecret $nvLsKey) }
    }
    $nvLsAlerts = [ordered]@{
        nvexpiredq = [ordered]@{ at = (& $nvLsAt -2); expires = (& $nvLsAt -0.1); event = 'done'; uses = 0 }
        nvtoooldqq = [ordered]@{ at = (& $nvLsAt -1); expires = (& $nvLsAt 1); event = 'done'; uses = 0 }
        nvuseduppq = [ordered]@{ at = (& $nvLsAt -1); expires = (& $nvLsAt 1); event = 'done'; uses = 20 }
    }
    $nvLsFeed = @(
        (& $nvLsLine 'nvlsjunk01' 'hello'),
        (& $nvLsLine 'nvlsexp001' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvexpiredq' -Act status)),
        (& $nvLsLine 'nvlsold001' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvtoooldqq' -Act ping -Ts ([DateTimeOffset]::UtcNow.AddHours(-13).ToUnixTimeMilliseconds()))),
        (& $nvLsLine 'nvlsused01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvuseduppq' -Act prompt -Text 'one more'))
    ) -join "`n"
    $nvLs = Invoke-NvListenTwin 'twin-listen' $nvLsCfg ([ordered]@{ openUntil = (& $nvLsAt 0.5); alerts = $nvLsAlerts }) $nvLsFeed
    $nvLsBad = @(Compare-NvListenTwin $nvLs)
    $nvLsN = $nvLs.native
    $nvLsWant = "*watcher <pid> started*phone: reply nvlsjunk01 refused - format: *expired*too old: sent <n> s ago*nvlsused01 refused - used up*listening for phone replies*stop requested*watcher <pid> stopped*"
    if ($nvLsN.Logs['watcher.log'] -notlike $nvLsWant -or $nvLsN.Polls -lt 1 -or $nvLsN.Logs['chatqd.log'] -notlike '* reply exited 0 after *' -or
        $nvLsN.Logs['chatqd.log'] -like '* board exited *' -or
        $nvLsN.Logs['chatqd.log'] -like '*handing over*' -or $nvLsN.Kinds -notlike '*join*') { $nvLsBad += "native: polls $($nvLsN.Polls), captured $($nvLsN.Kinds) | $($nvLsN.Logs['watcher.log'])" }
    Check 'the twin run, listening: junk and three refusals (expired, too old, used up) in one batch alike under the PS watcher and chatqd - watcher.log, replies.log, state.json, queue.md and the Join pushes; chatqd fetched and stepped, the PS watcher only read its seam' (
        -not $nvLsBad) ($nvLsBad -join ' || ')

    # the acts chatqd takes itself (native/SPEC.md 3.7): no reply step at all
    $nvLnAlerts = [ordered]@{
        nvtoooldqq = $nvLsAlerts.nvtoooldqq
        nvuseduppq = $nvLsAlerts.nvuseduppq
        nvpingqqqq = [ordered]@{ at = (& $nvLsAt -1); expires = (& $nvLsAt 1); event = 'done'; uses = 0 }
        nvliveqqqq = [ordered]@{ at = (& $nvLsAt -1); expires = (& $nvLsAt 1); event = 'needs-input'; uses = 0; live = $true; sessionId = 's-nv'; provider = 'claude'; title = 'nv live chat' }
        nvsoonqqqq = [ordered]@{ at = (& $nvLsAt -1); expires = (& $nvLsAt 1); event = 'usage'; usage = 'soon'; uses = 0 }
    }
    $nvLnFeed = @(
        (& $nvLsLine 'nvlnjunk01' 'hello'),
        (& $nvLsLine 'nvlnold001' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvtoooldqq' -Act ping -Ts ([DateTimeOffset]::UtcNow.AddHours(-13).ToUnixTimeMilliseconds()))),
        (& $nvLsLine 'nvlnused01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvuseduppq' -Act stop)),
        (& $nvLsLine 'nvlnping01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvpingqqqq' -Act ping)),
        (& $nvLsLine 'nvlnskip01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvliveqqqq' -Act skip)),
        (& $nvLsLine 'nvlnwake01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvsoonqqqq' -Act wake))
    ) -join "`n"
    $nvLn = Invoke-NvListenTwin 'twin-acts' $nvLsCfg ([ordered]@{ openUntil = (& $nvLsAt 0.5); alerts = $nvLnAlerts }) $nvLnFeed
    $nvLnBad = @(Compare-NvListenTwin $nvLn)
    $nvLnN = $nvLn.native
    $nvLnWant = "*phone: reply nvlnjunk01 refused - format: *too old: sent <n> s ago*nvlnused01 refused - used up*reply nvlnping01 to done: ping*-> reply reached * after <n> s*reply nvlnskip01 to needs-input: skip*-> that chat is one you run yourself*reply nvlnwake01 to usage: wake*-> nothing queued - nothing to send*"
    if ($nvLnN.Logs['watcher.log'] -notlike $nvLnWant -or $nvLnN.Polls -lt 1 -or $nvLnN.Logs['chatqd.log'] -like '* reply exited *' -or
        $nvLnN.Kinds -notlike '*join*') { $nvLnBad += "native: polls $($nvLnN.Polls), captured $($nvLnN.Kinds) | $($nvLnN.Logs['watcher.log'])" }
    Check 'the twin run, listening: a ping, a skip, a wake and two refusals alike under the PS watcher and chatqd, which acts on them itself - no reply step' (
        -not $nvLnBad) ($nvLnBad -join ' || ')

    # a pairing waiting for the phone, nothing paired (PS survey 0 item 3):
    # with a window open both listen; with none both find the queue empty
    $nvLpCfg = [ordered]@{ toast = $false; handover = $false
        reply = [ordered]@{ on = $true; topic = (Protect-ChatqSecret $nvLsTopic)
            pairing = [ordered]@{ id = 'nvpairing1'; expires = (& $nvLsAt 0.2); key = (Protect-ChatqSecret '{}') }
        }
    }
    $nvLpFeed = & $nvLsLine 'nvlpjunk01' 'hello'
    $nvLp = Invoke-NvListenTwin 'twin-pairing' $nvLpCfg ([ordered]@{ openUntil = (& $nvLsAt 0.5) }) $nvLpFeed
    $nvLpBad = @(Compare-NvListenTwin $nvLp)
    if ($nvLp.native.Logs['watcher.log'] -notlike '*listening for phone replies*stop requested*' -or $nvLp.native.Polls -lt 1) { $nvLpBad += "native: polls $($nvLp.native.Polls) | $($nvLp.native.Logs['watcher.log'])" }
    $nvLq = Invoke-NvListenTwin 'twin-pairing-shut' $nvLpCfg $null $nvLpFeed
    $nvLqBad = @(Compare-NvListenTwin $nvLq)
    if ($nvLq.native.Logs['watcher.log'] -notlike '*queue empty*' -or $nvLq.native.Logs['watcher.log'] -like '*listening*' -or $nvLq.native.Polls) { $nvLqBad += "native: polls $($nvLq.native.Polls) | $($nvLq.native.Logs['watcher.log'])" }
    Check 'the twin run, a pairing pending: an open window listened to alike by both engines, and with no window both find the queue empty and poll nothing' (
        -not $nvLpBad -and -not $nvLqBad) (($nvLpBad + $nvLqBad) -join ' || ')
    # the phone's answer to a pairing, sealed here as the page seals it:
    # chatqd opens it in its own poll, no reply step (native/SPEC.md 3.7)
    $nvPaRsa = New-ChatqRsa 2048
    try { $nvPaKp = $nvPaRsa.ExportParameters($true) } finally { $nvPaRsa.Dispose() }
    $nvPaPriv = [ordered]@{}
    foreach ($n in 'Modulus', 'Exponent', 'D', 'P', 'Q', 'DP', 'DQ', 'InverseQ') { $nvPaPriv[$n] = [Convert]::ToBase64String($nvPaKp.$n) }
    $nvPaD = [byte[]](33..64)
    $nvPaPlain = [ordered]@{ v = 2; d = (ConvertTo-ChatqB64Url $nvPaD); label = 'Twin phone'; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() } | ConvertTo-Json -Compress
    $nvPaPub = New-Object System.Security.Cryptography.RSAParameters
    $nvPaPub.Modulus = $nvPaKp.Modulus
    $nvPaPub.Exponent = $nvPaKp.Exponent
    $nvPaRsa = New-ChatqRsa
    try { $nvPaRsa.ImportParameters($nvPaPub); $nvPaCt = $nvPaRsa.Encrypt($utf8.GetBytes($nvPaPlain), [System.Security.Cryptography.RSAEncryptionPadding]::OaepSHA256) }
    finally { $nvPaRsa.Dispose() }
    $nvPaCfg = [ordered]@{ toast = $false; handover = $false
        reply = [ordered]@{ on = $true; topic = (Protect-ChatqSecret $nvLsTopic)
            pairing = [ordered]@{ id = 'nvpairingq'; expires = (& $nvLsAt 0.2); key = (Protect-ChatqSecret ($nvPaPriv | ConvertTo-Json -Compress)) }
        }
    }
    $nvPaFeed = & $nvLsLine 'nvlpans001' ('chatq2p.nvpairingq.' + (ConvertTo-ChatqB64Url $nvPaCt))
    $nvPa = Invoke-NvListenTwin 'twin-pairing-answer' $nvPaCfg ([ordered]@{ openUntil = (& $nvLsAt 0.5) }) $nvPaFeed
    $nvPaBad = @(Compare-NvListenTwin $nvPa)
    $nvPaN = $nvPa.native
    $nvPaWant = "*pairing answer from Twin phone, code $(Get-ChatqPairCode $nvPaD -Spaced)*"
    if ($nvPaN.Logs['replies.log'] -notlike $nvPaWant -or $nvPaN.Polls -lt 1 -or $nvPaN.Logs['chatqd.log'] -like '* reply exited *') {
        $nvPaBad += "native: polls $($nvPaN.Polls) | $($nvPaN.Logs['replies.log'])"
    }
    Check 'the twin run, a pairing answer: logged alike by both engines with the same code, and chatqd takes it with no reply step' (
        -not $nvPaBad) ($nvPaBad -join ' || ')
    # --- the twin run: the lane gate --------------
    # One queued job and a scenario for the probe's CLI, under each engine:
    # the gate's own lines in watcher.log, the job as it is left, alerts.log,
    # the alerts' kinds (the Join pushes the config makes of them, compared
    # with their texts), state.json, and the probe's arguments and stdin as
    # the fake saw them. A case that holds its job ends by the gate's line.
    # The "limited until" and "next check" times are masked (Get-NvMask):
    # lane.json pins them.
    $nvGs = Join-Path $here 'fixtures\stream'
    $nvGcfg = [ordered]@{ toast = $false; handover = $false; join = $nvLsJoin }
    # the Join pushes' texts, in order, the stamps masked
    $nvGjoins = { param($R) (@(Get-ChildItem -LiteralPath (Join-Path $R.Root 'capture') -Filter 'join-*.json' -File | Sort-Object { [int]($_.BaseName -replace '\D', '') } |
                ForEach-Object { Get-NvMask ([string](Get-JoinPush (Read-ChatqJson $_.FullName).url).Q['text']) 0 $R.Root })) -join ' / ' }
    # the twin compared, then what each engine said and left: the lines of
    # watcher.log, the jobs' states, alerts.log and the number of probes
    $nvGate = { param($T, [string]$Log, [string]$States, [string]$Alerts, [int]$Probes)
        $bad = @(Compare-NvTwin $T -Kinds)
        if ((& $nvGjoins $T.ps) -cne (& $nvGjoins $T.native)) { $bad += "Join texts: ps '$(& $nvGjoins $T.ps)', native '$(& $nvGjoins $T.native)'" }
        foreach ($e in 'ps', 'native') {
            $x = $T[$e]
            if ($x.Logs['watcher.log'] -notlike $Log) { $bad += "$e`: watcher.log $($x.Logs['watcher.log'])" }
            if ((@($x.States.Values) -join ',') -cne $States) { $bad += "$e`: jobs $(@($x.States.Values) -join ',')" }
            if ($x.Logs['alerts.log'] -notlike $Alerts) { $bad += "$e`: alerts.log $($x.Logs['alerts.log'])" }
            if (@($x.Probes).Count -ne $Probes) { $bad += "$e`: $(@($x.Probes).Count) probe(s) $(@($x.Probes) -join ' // ')" }
        }
        if ($T.native.Logs['chatqd.log'] -like '*handing over*') { $bad += 'native: handed over' }
        $bad
    }

    # allowed: the default scenario; the job then runs as after any gate
    $nvG1 = New-NvJob 'plugin' 'twin gate: allowed'
    $nvTg1 = Invoke-NvTwin 'twin-allowed' @($nvG1) -Now -Cfg $nvGcfg
    $nvTg1Bad = @(& $nvGate $nvTg1 '*claude|* allowed*queue empty*' 'done' '*' 1)
    Check 'the twin run, the gate allows: the probe is asked once, with the same arguments and stdin; the lane says allowed and the job runs - alike under the PS watcher and chatqd' (
        -not $nvTg1Bad) ($nvTg1Bad -join ' || ')

    # limited: the probe reads the rejection; the lane is blocked, with its type
    $nvG2 = New-NvJob 'plugin' 'twin gate: limited'
    $nvTg2 = Invoke-NvTwin 'twin-limited' @($nvG2) -Now -Cfg $nvGcfg -Probe @{ claude = "$nvGs\rejected.jsonl" } -StopOn '*still limited until*'
    $nvTg2Bad = @(& $nvGate $nvTg2 '*claude|* still limited until <hh:mm>*' 'queued' '*' 1)
    foreach ($e in 'ps', 'native') { if ($nvTg2[$e].State -notlike '*blocked={*type="five_hour"*') { $nvTg2Bad += "$e`: state.json $($nvTg2[$e].State)" } }
    Check 'the twin run, the gate finds the lane limited: still limited until, blocked in state.json with its type, the job left queued - alike under both' (
        -not $nvTg2Bad) ($nvTg2Bad -join ' || ')

    # overloaded: a 529, and the status page (a file) says major_outage
    $nvGstatus = Join-Path $sb 'native\status-major.json'
    [IO.File]::WriteAllText($nvGstatus, '{"components":[{"name":"Claude Code","status":"major_outage"}]}', $utf8)
    $nvG3 = New-NvJob 'plugin' 'twin gate: overloaded'
    $nvTg3 = Invoke-NvTwin 'twin-overloaded' @($nvG3) -Now -Cfg $nvGcfg -Probe @{ claude = "$nvGs\overloaded.jsonl" } -Seams @{ statusUrl = $nvGstatus } -StopOn '*overloaded (*next check*'
    $nvTg3Bad = @(& $nvGate $nvTg3 '*claude|* overloaded (the probe got 529 Overloaded) * status.claude.com: major outage - next check <hh:mm>*' 'queued' "*`toverloaded`t*" 1)
    Check 'the twin run, the gate meets a 529: the outage line with the status page''s major outage and its next check, and the overloaded alert - alike under both' (
        -not $nvTg3Bad) ($nvTg3Bad -join ' || ')

    # auth: the login block, said once, with the CLI's text
    $nvG4 = New-NvJob 'plugin' 'twin gate: auth'
    $nvTg4 = Invoke-NvTwin 'twin-auth' @($nvG4) -Now -Cfg $nvGcfg -Probe @{ claude = "$nvGs\auth.jsonl" } -StopOn '*error text:*'
    $nvTg4Bad = @(& $nvGate $nvTg4 '*claude|* login refused: *claude|* error text: *' 'queued' "*`tfailed`t*" 1)
    Check 'the twin run, the gate meets a login that expired: the lane''s said line, error text, and the failed alert - alike under both' (
        -not $nvTg4Bad) ($nvTg4Bad -join ' || ')

    # a probe that fails: the first strike
    $nvG5 = New-NvJob 'plugin' 'twin gate: probe fails'
    $nvTg5 = Invoke-NvTwin 'twin-probe-fail' @($nvG5) -Now -Cfg $nvGcfg -Probe @{ claude = "$nvGs\network.jsonl" } -StopOn '*probe failed (1):*'
    $nvTg5Bad = @(& $nvGate $nvTg5 '*claude|* probe failed (1): *' 'queued' '*' 1)
    Check 'the twin run, the probe fails: probe failed (1) with its error, the job left queued - alike under both' (
        -not $nvTg5Bad) ($nvTg5Bad -join ' || ')

    # a chat's model the account has lost: asked again without it
    $nvG6 = New-NvJob 'plugin' 'twin gate: no model' @{ model = 'claude-nv-lost' }
    $nvTg6 = Invoke-NvTwin 'twin-nomodel' @($nvG6) -Now -Cfg $nvGcfg -Probe @{ claudeModel = "$nvGs\error.jsonl" }
    $nvTg6Bad = @(& $nvGate $nvTg6 '*claude|* allowed*' 'done' '*' 2)
    foreach ($e in 'ps', 'native') {
        $pr = @($nvTg6[$e].Probes)
        if ($pr.Count -eq 2 -and ($pr[0] -notlike '*--model*claude-nv-lost*' -or $pr[1] -like '*--model*')) { $nvTg6Bad += "$e`: probes $($pr -join ' // ')" }
    }
    Check 'the twin run, a chat''s model the CLI refuses: the probe is asked again without --model, the lane allowed - the two records alike under both' (
        -not $nvTg6Bad) ($nvTg6Bad -join ' || ')

    # a run's model the .cmd cannot carry: the job's own failure, no probe
    $nvG7 = New-NvJob 'plugin' 'twin gate: refused' @{ runModel = 'bad"model' }
    $nvTg7 = Invoke-NvTwin 'twin-refused' @($nvG7) -Now -Cfg $nvGcfg
    $nvTg7Bad = @(& $nvGate $nvTg7 "*#$($nvG7.seq) refused: *" 'failed' "*`tfailed`t*" 0)
    if ($nvTg7.native.Logs['chatqd.log'] -like '* exited * after *') { $nvTg7Bad += "a step ran: $($nvTg7.native.Logs['chatqd.log'])" }
    Check 'the twin run, a -Model the .cmd cannot carry: refused, the job failed and its alert sent, no probe asked, no PowerShell step - alike under both' (
        -not $nvTg7Bad) ($nvTg7Bad -join ' || ')

    # codex: the account's own figures at 100%, so no turn is spent
    $nvGas = Join-Path $sb 'native\appserver-full'
    $null = New-Item -ItemType Directory -Path $nvGas -Force
    foreach ($f in Get-ChildItem -LiteralPath (Join-Path $here 'fixtures\appserver') -File) {
        $txt = [IO.File]::ReadAllText($f.FullName, $utf8)
        if ($f.Name -eq 'account_rateLimits_read.json') {
            $txt = $txt.Replace('"usedPercent":0', '"usedPercent":100').Replace('1793505773', "$([DateTimeOffset]::UtcNow.AddHours(3).ToUnixTimeSeconds())")
        }
        [IO.File]::WriteAllText((Join-Path $nvGas $f.Name), $txt, $utf8)
    }
    $nvG8 = New-NvJob 'Codex gitignore thread' 'twin gate: codex, no turn'
    $nvTg8 = Invoke-NvTwin 'twin-codex-noturn' @($nvG8) -Now -Cfg $nvGcfg -Env @{ FAKE_APPSERVER = $nvGas; FAKE_VERSION = 'codex-cli 0.159.2' } -StopOn '*no turn spent*'
    $nvTg8Bad = @(& $nvGate $nvTg8 '*codex|* still limited until <hh:mm> - account/rateLimits/read: *, no turn spent*' 'queued' '*' 0)
    Check 'the twin run, Codex''s own figures say the account is full: still limited with no turn spent, no exec asked - alike under both' (
        $nvG8.provider -eq 'codex' -and -not $nvTg8Bad) ($nvTg8Bad -join ' || ')

    # --- the twin run: the plain runs --------------
    # chatqd runs the job itself here (stDump on too), the
    # PS watcher as it always has. Besides M4's records the twin compares
    # replies.log, the CLI's own calls (arguments, stdin, environment names),
    # the chats' transcripts under the fixture's home, the files left in data\,
    # run-state and an alert command's record. {root} in a job file, the
    # config or an environment value is the fixture's folder.
    $nvHome = '{root}\home\.claude'
    $nvRunGate = { param($T, [string]$Log, [string]$States, [int]$Runs, [switch]$Kinds, [int]$Dumps = -1)
        $bad = @(Compare-NvTwin $T -Kinds:$Kinds)
        foreach ($e in 'ps', 'native') {
            $x = $T[$e]
            if ($x.Logs['watcher.log'] -notlike $Log) { $bad += "$e`: watcher.log $($x.Logs['watcher.log'])" }
            if ((@($x.States.Values) -join ',') -cne $States) { $bad += "$e`: jobs $(@($x.States.Values) -join ',')" }
            if ($Runs -ge 0 -and @($x.Runs).Count -ne $Runs) { $bad += "$e`: $(@($x.Runs).Count) run(s) of the CLI $(@($x.Runs) -join ' // ')" }
        }
        if ($T.native.Logs['chatqd.log'] -like '*handing over*') { $bad += 'native: handed over' }
        $bad += @(Test-NvReplay $T.native)
        if ($Runs -ge 0 -and @($T.native.Dumps).Count -ne $(if ($Dumps -ge 0) { $Dumps } else { [Math]::Min($Runs, 1) })) { $bad += "native: $(@($T.native.Dumps).Count) stream state(s) dumped" }
        $bad
    }
    # the stream state chatqd dumped (stDump), against the PS functions' own over the run's log:
    # Update-ChatqClaudeState, Update-ChatqCodexState or Update-ChatqAgyState from New-ChatqRunState, St as native/SPEC.md 3.8 carries it
    function Get-NvReplayCanon([string]$Provider, [string[]]$Lines) {
        $st = New-ChatqRunState
        $raw = @{}
        foreach ($k in 'Result', 'Rate', 'Limit') { $raw[$k] = @{ Value = $null; Line = $null } }
        foreach ($l in $Lines) {
            $mark = [object]::new()
            foreach ($k in 'Result', 'Rate', 'Limit') { $st[$k] = $mark }
            if ($Provider -eq 'codex') { Update-ChatqCodexState $st $l } elseif ($Provider -eq 'antigravity') { Update-ChatqAgyState $st $l } else { Update-ChatqClaudeState $st $l }
            # the caller marks the start, as Invoke-ChatqJobProcess does
            if ($st.Init -and -not $st.Started) { $st.Started = $true }
            foreach ($k in 'Result', 'Rate', 'Limit') {
                if ([object]::ReferenceEquals($st[$k], $mark)) { $st[$k] = $raw[$k].Value; continue }
                $raw[$k] = @{ Value = $st[$k]; Line = $(if ($null -eq $st[$k]) { $null } else { $l }) }
            }
        }
        $o = [ordered]@{}
        foreach ($k in @($st.Keys | Sort-Object)) {
            $v = $st[$k]
            $o[$k] = if ($k -in 'Result', 'Rate', 'Limit') { $raw[$k].Line } elseif ($k -in 'Tools', 'Denied') { , @($v.ToArray()) } elseif ($k -eq 'ToolIds') { $v.Clone() } else { $v }
        }
        return (ConvertTo-NvCanon ((ConvertTo-Json $o -Compress -Depth 8) | ConvertFrom-Json))
    }
    function Test-NvReplay($R) {
        $bad = @()
        foreach ($txt in @($R.Dumps)) {
            $d = $txt | ConvertFrom-Json
            if (-not (Test-Path -LiteralPath $d.log)) { $bad += "stream state: the log $($d.log) is gone"; continue }
            # only this run's lines: the log keeps every run of the job (a retry appends), and the dump says where this one's lie
            $bytes = [IO.File]::ReadAllBytes($d.log)
            $to = if ([long]$d.jsonlTo -ge [long]$d.jsonlFrom -and [long]$d.jsonlTo -le $bytes.Length) { [int]$d.jsonlTo } else { $bytes.Length }
            $own = [regex]::Split($utf8.GetString($bytes, [int]$d.jsonlFrom, $to - [int]$d.jsonlFrom), '\r?\n')
            if ($own.Count -and -not $own[-1]) { $own = @($own[0..($own.Count - 2)]) }
            $want = Get-NvReplayCanon $d.provider @($own)
            $got = ConvertTo-NvCanon $d.st
            if ($want -cne $got) { $bad += "stream state: PS replays $want, chatqd dumped $got" }
        }
        $bad
    }
    # a new chat's job: its transcript under the fixture's own home
    function New-NvNewJob([string]$Prompt, [hashtable]$Set = @{}) {
        $dir = Join-Path $sb 'work\fresh project'
        $null = New-Item -ItemType Directory -Path $dir -Force
        $j = (New-ChatqJob -Kind new -Cwd $dir -Prompt $Prompt).Job
        Set-ChatqProp $j 'home' $nvHome
        Set-ChatqProp $j 'path' (Join-Path (Join-Path (Join-Path $nvHome 'projects') ($dir -replace '[^A-Za-z0-9]', '-')) "$($j.sessionId).jsonl")
        foreach ($k in $Set.Keys) { Set-ChatqProp $j $k $Set[$k] }
        $null = Save-ChatqJob $j -Existing
        foreach ($f in "$($j.id).json", $j.promptFile) { Copy-Item -LiteralPath (Join-Path $script:ChatqQueueDir $f) -Destination $nvStash -Force }
        $null = Remove-ChatqJob (Find-ChatqJob $j.id -Exact) 'test'
        return $j
    }
    # a job that has begun its run (the fake CLI has been called for it)
    $nvRunStarted = { param($R) @(Get-ChildItem -LiteralPath (Join-Path $R 'fake\run') -Directory -EA SilentlyContinue | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'argv.txt') }).Count -gt 0 }

    $nvM1 = New-NvJob 'plugin' 'twin run: done'
    $nvTm1 = Invoke-NvTwin 'twin-run-done' @($nvM1) -Now -Runs
    $nvTm1Bad = @(& $nvRunGate $nvTm1 '*  queue empty*' 'done' 1)
    Check 'the twin run, a Claude job run by chatqd itself: done alike under the PS watcher and chatqd - the logs, the job, state.json, queue.md, the CLI''s call, run-state and the files in data' (-not $nvTm1Bad) ($nvTm1Bad -join ' || ')

    $nvM2 = New-NvJob 'Codex gitignore thread' 'twin run: a Codex job'
    $nvTm2 = Invoke-NvTwin 'twin-run-codex' @($nvM2) -Now -Runs
    $nvTm2Bad = @(& $nvRunGate $nvTm2 '*  queue empty*' 'done' 2)
    Check 'the twin run, a Codex job: done alike under both, the exec''s arguments and stdin the same' ($nvM2.provider -eq 'codex' -and -not $nvTm2Bad) ($nvTm2Bad -join ' || ')

    $nvM3 = New-NvNewJob "twin run: a new chat`nwith a second line"
    $nvTm3 = Invoke-NvTwin 'twin-run-new-chat' @($nvM3) -Now -Runs -Env @{ FAKE_NEW_CHAT = '1'; CLAUDE_CONFIG_DIR = $nvHome }
    $nvTm3Bad = @(& $nvRunGate $nvTm3 '*  queue empty*' 'done' 1)
    foreach ($e in 'ps', 'native') { if (@($nvTm3[$e].Jsonl).Count -ne 1) { $nvTm3Bad += "$e`: $(@($nvTm3[$e].Jsonl).Count) transcript(s)" } }
    Check 'the twin run, a new chat: its first run starts the chat with its id and name, the transcript it lands in and the reload request alike under both' (-not $nvTm3Bad) ($nvTm3Bad -join ' || ')

    # an alert command that records CHATQ_JOB: the run's own alerts carry the job
    $nvHookCfg = [ordered]@{ toast = $false; handover = $false; command = "[IO.File]::AppendAllText('{root}\hook.txt', `$env:CHATQ_EVENT + '|' + `$env:CHATQ_JOB + [char]10)" }
    $nvM4 = New-NvJob 'plugin' 'twin run: the alert command'
    $nvTm4 = Invoke-NvTwin 'twin-run-hook' @($nvM4) -Now -Runs -Cfg $nvHookCfg
    $nvTm4Bad = @(& $nvRunGate $nvTm4 '*  queue empty*' 'done' -1 -Kinds)
    foreach ($e in 'ps', 'native') { if ($nvTm4[$e].Hook -notlike "*|#$($nvM4.seq)*") { $nvTm4Bad += "$e`: hook record '$($nvTm4[$e].Hook)'" } }
    Check 'the twin run, an alert command: each of a run''s alerts reaches it with CHATQ_JOB=#<seq>, alike under both' (-not $nvTm4Bad) ($nvTm4Bad -join ' || ')

    # a run the launch refuses: a model the .cmd CLI cannot carry
    $nvM5 = New-NvJob 'plugin' 'twin run: refused' @{ runModel = 'bad"model' }
    $nvTm5 = Invoke-NvTwin 'twin-run-refused' @($nvM5) -Now -Runs
    $nvTm5Bad = @(& $nvRunGate $nvTm5 "*#$($nvM5.seq) refused: *" 'failed' 0)
    if ($nvTm5.native.Logs['chatqd.log'] -like '* exited * after *') { $nvTm5Bad += "a step ran: $($nvTm5.native.Logs['chatqd.log'])" }
    Check 'the twin run, a launch refused (a model a .cmd cannot carry): the job failed and its alert sent, the CLI never run, no PowerShell step, alike under both' (-not $nvTm5Bad) ($nvTm5Bad -join ' || ')

    # a start that fails: chatqd's seam, the PS watcher on a folder (the texts differ by design: chatqd's own, no PS frame)
    # the PS line's frame ends in the CR its own split leaves
    $nvSpawnRx = 'Exception calling \\?"Start\\?" with \\?"1\\?" argument\(s\): \\?".*?Access is denied\.?\\?"( @ at [^\n]*)?|seam spawnFail: the process was not started'
    $nvM6 = New-NvJob 'plugin' 'twin run: the start fails'
    $nvTm6 = Invoke-NvTwin 'twin-run-spawn-fail' @($nvM6) -Now -Runs -Seams @{ spawnFail = $true }
    foreach ($e in 'ps', 'native') {
        $x = $nvTm6[$e]
        foreach ($n in @($x.Logs.Keys)) { $x.Logs[$n] = $x.Logs[$n] -replace $nvSpawnRx, '<spawn>' }
        foreach ($n in @($x.Jobs.Keys)) { $x.Jobs[$n] = $x.Jobs[$n] -replace $nvSpawnRx, '<spawn>' }
        $x.Board = $x.Board -replace $nvSpawnRx, '<spawn>'
    }
    $nvTm6Bad = @(& $nvRunGate $nvTm6 '*' 'failed' 0)
    Check 'the twin run, a start that fails: the job failed and its alert sent, alike under both but for the exception''s own text' (-not $nvTm6Bad) ($nvTm6Bad -join ' || ')

    # a cancel written while the CLI runs
    $nvCancelDuring = {
        $c = $script:nvCase
        if ($c.Done -or -not (& $nvRunStarted $c.Root)) { return }
        Start-Sleep -Seconds 1
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $c.Root 'data\queue') -Filter '*.json' -File)) { [IO.File]::WriteAllText((Join-Path $c.Root "data\queue\$($f.BaseName).cancel"), '', $utf8) }
        $c.Done = $true
    }
    $nvM7 = New-NvJob 'plugin' 'twin run: cancelled'
    $nvTm7 = Invoke-NvTwin 'twin-run-cancel' @($nvM7) -Now -Runs -Env @{ NV_RUN_SLEEP = '30' } -During $nvCancelDuring
    $nvTm7Bad = @(& $nvRunGate $nvTm7 '*' 'failed' 1)
    Check 'the twin run, a cancel while the CLI runs: the run ended and the job cancelled, alike under both' (-not $nvTm7Bad) ($nvTm7Bad -join ' || ')

    # chatqrun -Stop while the CLI runs
    $nvStopDuring = {
        $c = $script:nvCase
        if ($c.Done -or -not (& $nvRunStarted $c.Root)) { return }
        Start-Sleep -Seconds 1
        [IO.File]::WriteAllText((Join-Path $c.Root 'data\stop'), '', $utf8)
        $c.Done = $true
    }
    $nvM8 = New-NvJob 'plugin' 'twin run: stopped'
    $nvTm8 = Invoke-NvTwin 'twin-run-bystop' @($nvM8) -Now -Runs -Env @{ NV_RUN_SLEEP = '30' } -During $nvStopDuring
    $nvTm8Bad = @(& $nvRunGate $nvTm8 '*' 'failed' 1)
    Check 'the twin run, data/stop while the CLI runs: the run ended by it, the job and the watcher alike under both' (-not $nvTm8Bad) ($nvTm8Bad -join ' || ')

    # a run that outlasts its deadline (runTimeout 3 s; the fake sleeps 30)
    $nvM9 = New-NvJob 'plugin' 'twin run: the deadline'
    $nvTm9 = Invoke-NvTwin 'twin-run-deadline' @($nvM9) -Now -Runs -Env @{ NV_RUN_SLEEP = '30' } -Seams @{ runTimeout = 3 } -StopOn '*timed out*'
    $nvTm9Bad = @(& $nvRunGate $nvTm9 '*' 'failed' 1)
    Check 'the twin run, a run past its deadline: stopped as timed out, alike under both' (-not $nvTm9Bad) ($nvTm9Bad -join ' || ')

    # a lane that was limited, probed allowed with two jobs queued in it: the usage reset goes first, before the run
    $nvM10 = @((New-NvJob 'plugin' 'twin run: reset, the first'), (New-NvJob 'plugin' 'twin run: reset, the second'))
    $nvLiftDuring = {
        $c = $script:nvCase
        $wl = Join-Path $c.Root 'data\logs\watcher.log'
        if (-not $c.Done -and (Test-Path -LiteralPath $wl) -and (Read-NvShared $wl) -like '*still limited until*') {
            [IO.File]::WriteAllText((Join-Path $c.Root 'probe-ok'), '', $utf8)
            $c.Done = $true
        }
    }
    $nvTm10 = Invoke-NvTwin 'twin-run-reset' $nvM10 -Now -Runs -During $nvLiftDuring -Probe @{ claude = '@soon'; soonSec = 40 }
    $nvTm10Bad = @(& $nvRunGate $nvTm10 '*still limited until*allowed*limit reset with 2 queued - reset alert sent*queue empty*' 'done,done' 2 -Kinds -Dumps 2)
    foreach ($e in 'ps', 'native') { if ($nvTm10[$e].Usage -notlike '*r|claude|*|<min>*') { $nvTm10Bad += "$e`: usage-alerts.json '$($nvTm10[$e].Usage)'" } }
    Check 'the twin run, a limited lane probed allowed with two jobs queued: the reset alert and its key in usage-alerts.json before the first run, both jobs done, alike under both' (-not $nvTm10Bad) ($nvTm10Bad -join ' || ')

    # --- chatqd's own alerts ------------------------
    # The done, held, soon and reset alerts are sent by chatqd itself, no step
    # for any of them, and its capture seam records each in the files a step's
    # seam did (toast-<n>, ntfy-<n>, join-<n>, down-<n>). One engine, chatqd:
    # the PS watcher's alerts are the twins' above. A watch.log or chatqd.log
    # line "step <n> alert|held|soon exited" would be a step run for one.
    function Invoke-NvNative([string]$Root, [string]$StopOn, [int]$Secs = 150, [scriptblock]$During, [switch]$NoNow) {
        if (-not $NoNow) { Send-NvNow $Root }
        $script:nvCase = @{ Root = $Root; Done = $false; StopOn = $StopOn; Ctx = $null; Phone = $null }
        $p = Start-NvEngine $Root 'native'
        Read-NvRun $Root (Wait-NvEngine $p $Root $(if ($During) { $During } elseif ($StopOn) { $nvStopOn }) $Secs)
    }
    # what chatqd captured of one kind, in the number order of the files
    function Get-NvCaptured([string]$Root, [string]$Kind) {
        @(Get-ChildItem -LiteralPath (Join-Path $Root 'capture') -Filter "$Kind-*.json" -File -EA SilentlyContinue | Sort-Object { [int]($_.BaseName -replace '\D', '') } | ForEach-Object { Read-ChatqJson $_.FullName })
    }
    function Get-NvStepOps([string]$Root) {
        $log = Read-NvShared (Join-Path $Root 'data\logs\chatqd.log')
        @([regex]::Matches($log, 'step \d+ (alert|held|soon) exited') | ForEach-Object { $_.Value })
    }
    $script:nvRuns = $false
    $nvAlPaired = [ordered]@{ on = $true; topic = (Protect-ChatqSecret $nvLsTopic); key = (Protect-ChatqSecret $nvLsKey); phone = 'Test phone' }

    # a done alert, ntfy and a phone paired: ntfy-<n>.json with the link, and the alert in data\replies.json
    $nvAl1 = New-NvJob 'plugin' 'native alerts: a done alert'
    $nvAl1Cfg = [ordered]@{ toast = $false; handover = $false; ntfy = [ordered]@{ topic = (Protect-ChatqSecret 'nvalertntfytopic'); server = 'https://ntfy.sh' }; reply = $nvAlPaired }
    $nvAl1R = New-NvFixture 'alert-done' @($nvAl1) $nvAl1Cfg @{} @{ ntfyBase = 'http://127.0.0.1:9' }
    $nvAl1Run = Invoke-NvNative $nvAl1R '*listening for phone replies*'
    $nvAl1Bad = @()
    $nvAl1Done = @(Get-NvCaptured $nvAl1R 'ntfy' | ForEach-Object { $_.body | ConvertFrom-Json } | Where-Object { $_.message -like 'done *' })
    $nvAl1Rep = Read-ChatqJson (Join-Path $nvAl1R 'data\replies.json')
    $nvAl1Aid = if ($nvAl1Done.Count -and $nvAl1Done[0].click -match '[#&]a=([a-z2-7]{10})') { $Matches[1] } else { '' }
    $nvAl1Ent = if ($nvAl1Aid -and $nvAl1Rep) { $nvAl1Rep.alerts.$nvAl1Aid } else { $null }
    if (-not $nvAl1Run.Exited -or (@($nvAl1Run.States.Values) -join ',') -cne 'done') { $nvAl1Bad += "run: exited $($nvAl1Run.Exited), jobs $(@($nvAl1Run.States.Values) -join ',')" }
    if ($nvAl1Done.Count -ne 1 -or $nvAl1Done[0].click -notmatch '[#&]i=' -or $nvAl1Done[0].click -notmatch '[#&]f=1') { $nvAl1Bad += "ntfy: $(@($nvAl1Done | ForEach-Object { $_.click }) -join ' | ')" }
    if (-not $nvAl1Ent -or $nvAl1Ent.event -cne 'done' -or $nvAl1Ent.jobId -cne $nvAl1.id) { $nvAl1Bad += "replies.json: $($nvAl1Rep | ConvertTo-Json -Compress -Depth 4)" }
    if (@(Get-NvCaptured $nvAl1R 'down').Count -lt 1) { $nvAl1Bad += 'no whole answer sent to the down topic' }
    if (@(Get-NvStepOps $nvAl1R)) { $nvAl1Bad += "a step ran: $(@(Get-NvStepOps $nvAl1R) -join ', ')" }
    Check 'chatqd''s done alert: ntfy-<n>.json with the link (i= and f=), the whole answer in down-<n>.json, the alert registered in data\replies.json by chatqd, and no alert step' (-not $nvAl1Bad) ($nvAl1Bad -join ' || ')

    # a held alert in quiet hours, then the summary after them: the clock seam moves the day, no step for either
    $nvAl2 = New-NvJob 'plugin' 'native alerts: a held alert'
    $nvAl2Now = Get-Date
    $nvAl2Cfg = [ordered]@{ toast = $false; handover = $false; join = $nvLsJoin
        quietHours = [ordered]@{ from = $nvAl2Now.AddHours(-1).ToString('HH:mm'); to = $nvAl2Now.AddHours(1).ToString('HH:mm'); urgent = @('failed') } }
    $nvAl2R = New-NvFixture 'alert-held' @($nvAl2) $nvAl2Cfg @{} @{ clock = 60 }
    $nvAl2In = Invoke-NvNative $nvAl2R
    $nvAl2Held = Read-NvShared (Join-Path $nvAl2R 'data\held.jsonl')
    $nvAl2Bad = @()
    if (@(Get-NvCaptured $nvAl2R 'join').Count -or $nvAl2Held -notmatch '"event":"done"') { $nvAl2Bad += "in the window: $(@(Get-NvCaptured $nvAl2R 'join').Count) push(es), held.jsonl '$nvAl2Held'" }
    Write-NvJson (Join-Path $nvAl2R 'seams.json') ([ordered]@{ capture = (Join-Path $nvAl2R 'capture'); spawn = $true; idleSeconds = 99999; handoverOff = $true; parallel = 1; clock = 7200 })
    $nvAl2Out = Invoke-NvNative $nvAl2R
    $nvAl2Push = @(Get-NvCaptured $nvAl2R 'join' | ForEach-Object { [string](Get-JoinPush $_.url).Q['text'] })
    if ($nvAl2Push.Count -ne 1 -or $nvAl2Push[0] -notlike 'held *: *done*' -or (Test-Path -LiteralPath (Join-Path $nvAl2R 'data\held.jsonl'))) { $nvAl2Bad += "after the window: pushes '$($nvAl2Push -join ' | ')', held.jsonl left $(Test-Path -LiteralPath (Join-Path $nvAl2R 'data\held.jsonl'))" }
    if (@(Get-NvStepOps $nvAl2R)) { $nvAl2Bad += "a step ran: $(@(Get-NvStepOps $nvAl2R) -join ', ')" }
    Check 'chatqd''s held alert: a done alert in quiet hours is held (held.jsonl, no push), and once the clock seam is past them one summary goes, held.jsonl gone, no alert or held step for either' (-not $nvAl2Bad) ($nvAl2Bad -join ' || ')

    # a soon alert: w=1 on its link, its key in usage-alerts.json, and capture numbers that stand beside a file a step left
    $nvAl3 = New-NvJob 'plugin' 'native alerts: a soon alert'
    $nvAl3Cfg = [ordered]@{ toast = $false; handover = $false; join = $nvLsJoin; reply = $nvAlPaired; usage = [ordered]@{ soonMinutes = 40 } }
    $nvAl3R = New-NvFixture 'alert-soon' @($nvAl3) $nvAl3Cfg @{ claude = '@soon'; soonSec = 2100 } @{ ntfyBase = 'http://127.0.0.1:9' }
    [IO.File]::WriteAllText((Join-Path $nvAl3R 'capture\join-1.json'), '{"url":"a step''s own"}', $utf8)
    $nvAl3Run = Invoke-NvNative $nvAl3R '*soon alert sent*'
    $nvAl3Bad = @()
    $nvAl3Files = @(Get-ChildItem -LiteralPath (Join-Path $nvAl3R 'capture') -Filter 'join-*.json' -File | ForEach-Object { [int]($_.BaseName -replace '\D', '') } | Sort-Object)
    $nvAl3Soon = @(Get-NvCaptured $nvAl3R 'join' | Where-Object { $_.url -like 'http*' } | ForEach-Object { Get-JoinPush $_.url } | Where-Object { $_.F['e'] -ceq 'usage' })
    if ($nvAl3Soon.Count -ne 1 -or $nvAl3Soon[0].F['w'] -cne '1' -or $nvAl3Soon[0].Q['text'] -notlike '*resets *1 queued*') { $nvAl3Bad += "push: $(@($nvAl3Soon | ForEach-Object { $_.Url }) -join ' | ')" }
    if ((Get-Content -LiteralPath (Join-Path $nvAl3R 'capture\join-1.json') -Raw) -notlike '*a step''s own*' -or $nvAl3Files.Count -lt 2 -or $nvAl3Files[0] -ne 1 -or $nvAl3Files[-1] -ne $nvAl3Files.Count) { $nvAl3Bad += "join numbers $($nvAl3Files -join ',')" }
    if ($nvAl3Run.Usage -notlike '*s|claude|*<min>*' -or $nvAl3Run.Logs['watcher.log'] -notlike '*soon alert sent*') { $nvAl3Bad += "usage-alerts.json '$($nvAl3Run.Usage)', watcher.log $($nvAl3Run.Logs['watcher.log'])" }
    if (@(Get-NvStepOps $nvAl3R)) { $nvAl3Bad += "a step ran: $(@(Get-NvStepOps $nvAl3R) -join ', ')" }
    Check 'chatqd''s soon alert: its Join link has w=1, its key is in usage-alerts.json, no step for it, and its capture takes the first free number beside a file a step left' (-not $nvAl3Bad) ($nvAl3Bad -join ' || ')

    # the reset alert (twin-run-reset above): chatqd's, once, before the first of the two runs, in alerts.log
    $nvAl4Bad = @()
    $nvAl4Reset = @($nvTm10.native.Logs['alerts.log'] -split '\r?\n' | Where-Object { $_ -like '*usage*limit reset*sending #*' })
    if ($nvAl4Reset.Count -ne 1) { $nvAl4Bad += "reset pushes: $($nvAl4Reset.Count)" }
    if (@(Get-NvStepOps $nvTm10.native.Root)) { $nvAl4Bad += "a step ran: $(@(Get-NvStepOps $nvTm10.native.Root) -join ', ')" }
    Check 'chatqd''s reset alert before a run with two queued: one push, "sending #<seq> now", no alert step' (-not $nvAl4Bad) ($nvAl4Bad -join ' || ')

    # no reset for a job that is not queued any more when its run starts: the lane is limited, then
    # allowed (probe-ok), and the allowed probe ends the first of three queued jobs (nv-gone.ps1, run
    # by the fake CLI on that probe). The other two are still queued in the lane, so it is the job's
    # own state that keeps the reset back, not the count
    $nvAl5 = @(1..3 | ForEach-Object { New-NvJob 'plugin' "native alerts: no reset, $_" })
    $nvAl5R = New-NvFixture 'alert-reset-gone' $nvAl5 ([ordered]@{ toast = $false; handover = $false }) @{ claude = '@soon'; soonSec = 40 }
    $nvAl5Gone = Join-Path $nvAl5R 'nv-gone.ps1'
    [IO.File]::WriteAllText($nvAl5Gone, (@(
                "`$p = '$(Join-Path $nvAl5R "data\queue\$($nvAl5[0].id).json")'"
                "[IO.File]::WriteAllText(`$p, ([IO.File]::ReadAllText(`$p) -replace '`"state`"\s*:\s*`"queued`"', '`"state`": `"done`"'))"
            ) -join "`r`n"), $utf8)
    $nvAl5Cmd = Join-Path $nvAl5R 'fake\claude.cmd'
    $nvAl5Tail = 'if not "!FAKE_ARGV:--version=!"=="!FAKE_ARGV!" ('
    $nvAl5Hook = "if not `"!FAKE_ARGV:--no-session-persistence=!`"==`"!FAKE_ARGV!`" if exist `"$nvAl5R\probe-ok`" powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$nvAl5Gone`" <nul`r`n"
    $nvAl5Text = [IO.File]::ReadAllText($nvAl5Cmd)
    [IO.File]::WriteAllText($nvAl5Cmd, $nvAl5Text.Replace($nvAl5Tail, $nvAl5Hook + $nvAl5Tail), [Text.Encoding]::ASCII)
    $nvAl5Run = Invoke-NvNative $nvAl5R '' 200 $nvLiftDuring
    $nvAl5Bad = @()
    if (-not $nvAl5Run.Exited -or $nvAl5Run.Logs['watcher.log'] -notlike '*still limited until*allowed*' -or $nvAl5Run.States["$($nvAl5[0].id).json"] -cne 'done') {
        $nvAl5Bad += "run: exited $($nvAl5Run.Exited), jobs $(@($nvAl5Run.States.Values) -join ',') | $($nvAl5Run.Logs['watcher.log'])"
    }
    if ($nvAl5Run.Logs['watcher.log'] -like '*limit reset*' -or $nvAl5Run.Logs['alerts.log'] -like '*limit reset*' -or $nvAl5Run.Usage -like '*r|*') { $nvAl5Bad += "a reset went: usage-alerts.json '$($nvAl5Run.Usage)', alerts.log $($nvAl5Run.Logs['alerts.log'])" }
    if (@(Get-NvStepOps $nvAl5R)) { $nvAl5Bad += "a step ran: $(@(Get-NvStepOps $nvAl5R) -join ', ')" }
    Check 'chatqd''s reset alert, a job no longer queued when its run starts: none, though two others still wait in the lane' (-not $nvAl5Bad) ($nvAl5Bad -join ' || ')

    # a job the probe refuses, its lane in an outage for 6 h (so the lane has a reminder to say): the
    # reminder goes before the failed alert, and no step runs. The outage comes in
    # with state.json (a restart carries it on), so no -Now wake: it would empty the outage. Without
    # it the lane's limits are scanned, so the job's home is an empty one, which holds none.
    $nvAl6Page = Join-Path $sb 'native\status-operational.json'
    [IO.File]::WriteAllText($nvAl6Page, '{"components":[{"name":"Claude Code","status":"operational"}]}', $utf8)
    $nvAl6Cfg = [ordered]@{ toast = $true; handover = $false }
    $nvAl6 = New-NvJob 'plugin' 'native alerts: a refusal' @{ runModel = 'bad"model'; home = '{root}/claude-empty' }
    $nvAl6R = New-NvFixture 'alert-refused' @($nvAl6) $nvAl6Cfg @{} @{ statusUrl = $nvAl6Page }
    $null = New-Item -ItemType Directory -Path (Join-Path $nvAl6R 'claude-empty/projects') -Force
    # the fixture re-homes its jobs: the lane is the copy's
    $nvAl6Job = Read-ChatqJson (Join-Path $nvAl6R "data\queue\$($nvAl6.id).json")
    $nvAl6Lane = if ($nvAl6Job.home) { "$($nvAl6Job.provider)|$($nvAl6Job.home)" } else { [string]$nvAl6Job.provider }
    Write-NvJson (Join-Path $nvAl6R 'data\state.json') ([ordered]@{ handoff = $true; outage = [ordered]@{ $nvAl6Lane = [ordered]@{
                    since = (Get-NvAgo 25200); next = (Get-NvAgo 60); lastProbe = (Get-NvAgo 25200); attempts = 2; status = 'major_outage'; alerted = $true; reminded = $false } } })
    $nvAl6Run = Invoke-NvNative $nvAl6R '' -NoNow
    $nvAl6Events = @($nvAl6Run.Logs['alerts.log'] -split '\r?\n' | Where-Object { $_ } | ForEach-Object { ($_ -split "`t")[1] }) -join ','
    $nvAl6Bad = @()
    if (-not $nvAl6Run.Exited -or $nvAl6Run.Logs['watcher.log'] -notlike "*#$($nvAl6.seq) refused: *") { $nvAl6Bad += "run: exited $($nvAl6Run.Exited) | $($nvAl6Run.Logs['watcher.log'])" }
    $nvAl6Want = 'overloaded,failed'
    if ($nvAl6Events -cne $nvAl6Want -or $nvAl6Run.States["$($nvAl6.id).json"] -cne 'failed') { $nvAl6Bad += "alerts '$nvAl6Events' (want '$nvAl6Want'), job $($nvAl6Run.States["$($nvAl6.id).json"]) | $($nvAl6Run.Logs['alerts.log']) | watcher: $($nvAl6Run.Logs['watcher.log'])" }
    # toast on: each alert shows one toast (recorded, the capture seam), so the failed alert's is there only when it went
    $nvAl6Toasts = @(Get-NvCaptured $nvAl6R 'toast')
    $nvAl6WantToasts = @($nvAl6Want -split ',').Count
    if ($nvAl6Toasts.Count -ne $nvAl6WantToasts) { $nvAl6Bad += "toasts: $($nvAl6Toasts.Count) (want $nvAl6WantToasts) | $(@($nvAl6Toasts | ForEach-Object { $_.title }) -join ' | ')" }
    if ($nvAl6Run.Logs['chatqd.log'] -like '* exited * after *') { $nvAl6Bad += "a step ran: $($nvAl6Run.Logs['chatqd.log'])" }
    Check 'chatqd''s refused job: the lane''s reminder goes first, then the failed alert (with its toast), and no step runs' (-not $nvAl6Bad) ($nvAl6Bad -join ' || ')

    # capture numbers beside a reply step: chatqd's done alert opens the
    # reply window, its poll gets a reply to an alert used up, and the reply step answers it with a
    # push of its own - one folder, the numbers each kind's 1..n
    $nvAl7 = New-NvJob 'plugin' 'native alerts: numbering beside a reply step'
    $nvAl7F = Start-NvFakeNtfy (& $nvLsLine 'nvlsused01' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvuseduppq' -Act prompt -Text 'one more'))
    try {
        $nvAl7R = New-NvFixture 'alert-numbers-reply' @($nvAl7) $nvLsCfg @{} @{ ntfyBase = $nvAl7F.Base }
        Write-NvJson (Join-Path $nvAl7R 'data\replies.json') ([ordered]@{ alerts = [ordered]@{ nvuseduppq = $nvLsAlerts.nvuseduppq } })
        $nvAl7Run = Invoke-NvNative $nvAl7R '*used up*'
    }
    finally { $nvAl7F.Listener.Stop(); $null = $nvAl7F.Rs.Stop(); $nvAl7F.Rs.Dispose() }
    $nvAl7Bad = @(Get-NvCaptureGaps $nvAl7R)
    $nvAl7Join = @(Get-NvCaptured $nvAl7R 'join' | ForEach-Object { (Get-JoinPush $_.url).F['e'] })
    # chatqd's own done push carries its link (e=done); the reply step's refusal has none
    if (-not $nvAl7Run.Exited -or $nvAl7Join.Count -lt 2 -or $nvAl7Join -cnotcontains 'done' -or @($nvAl7Join | Where-Object { $_ -cne 'done' }).Count -lt 1) { $nvAl7Bad += "run: exited $($nvAl7Run.Exited), join pushes' events '$($nvAl7Join -join ',')' | $($nvAl7Run.Logs['watcher.log'])" }
    if ($nvAl7Run.Logs['chatqd.log'] -notlike '* reply exited 0 after *') { $nvAl7Bad += "no reply step ran: $($nvAl7Run.Logs['chatqd.log'])" }
    Check 'capture numbering with a reply step alerting in the same pass as chatqd''s own alert: one folder, each kind''s files numbered 1..n by the first free number, none lost or empty' (-not $nvAl7Bad) ($nvAl7Bad -join ' || ')

    # --- the twin run: the retry policy -------------
    # A run the CLI ends with a limit, a dropped connection, a login gone or a
    # 529: the job goes back in the queue (or fails), alike under both. The
    # fixture's CLI answers its runs by number ($Run); a job's chat is a
    # transcript in the fixture, the prompt reaching it or not (FAKE_LAND).
    $nvRs = Join-Path $here 'fixtures\stream'
    $nvChatSeed = '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"earlier"}]},"timestamp":"2026-01-01T00:00:00.000Z","uuid":"nv-chat-0","sessionId":"nv"}' + "`n"
    $nvChatFiles = @{ 'land\chat.jsonl' = $nvChatSeed }
    $nvChatPath = '{root}\land\chat.jsonl'
    # a job back in the queue with its retryAt ahead: that moved to now (the wait is minutes; the watcher looks again within 30 s, and
    # a wake would put a 'woken' line in one log or the other by which of the two it met first)
    $nvRetryDuring = {
        $c = $script:nvCase
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $c.Root 'data\queue') -Filter '*.json' -File -EA SilentlyContinue)) {
            $t = try { [IO.File]::ReadAllText($f.FullName) } catch { continue }
            $j = try { $t | ConvertFrom-Json } catch { continue }
            # the stamp as the file spells it: pwsh 7 reads it into a date, and spells that otherwise
            if (-not $j -or $j.state -ne 'queued' -or $t -notmatch '"retryAt"\s*:\s*"([^"]+)"') { continue }
            $raw = $Matches[1]
            $at = [DateTimeOffset]::MinValue
            if (-not [DateTimeOffset]::TryParse($raw, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$at) -or $at -le [DateTimeOffset]::UtcNow.AddSeconds(5)) { continue }
            $was = [regex]::Escape($raw)
            $now = [DateTime]::UtcNow.AddSeconds(-5).ToString('o')
            [IO.File]::WriteAllText($f.FullName, ($t -replace ('("retryAt"\s*:\s*")' + $was + '(")'), ('${1}' + $now + '${2}')), $utf8)
        }
    }

    $nvM11 = New-NvJob 'plugin' 'twin run: limited, landed' @{ path = $nvChatPath }
    $nvTm11 = Invoke-NvTwin 'twin-run-limited-landed' @($nvM11) -Now -Runs -Run @{ claude = @("$nvRs\rejected.jsonl") } -Files $nvChatFiles -Env @{ FAKE_LAND = '{root}\land\chat.jsonl' } -StopOn '*limited until*'
    $nvTm11Bad = @(& $nvRunGate $nvTm11 '*#* limited until <hh:mm>*' 'queued' 1)
    foreach ($e in 'ps', 'native') {
        $x = $nvTm11[$e]
        if (@($x.Jobs.Values)[0] -cnotlike '*retryAs="continue"*' -or @($x.Jobs.Values)[0] -cnotlike '*autoContinue=true*') { $nvTm11Bad += "$e`: job $(@($x.Jobs.Values)[0])" }
        if ($x.Logs['alerts.log'] -notlike "*`tlimited`t*") { $nvTm11Bad += "$e`: no limited alert $($x.Logs['alerts.log'])" }
        if ($x.State -notlike '*blocked={*type="five_hour"*') { $nvTm11Bad += "$e`: state.json $($x.State)" }
    }
    Check 'the twin run, a limit mid-run with the prompt landed: queued to continue, the lane blocked, the limited alert sent, alike under both' (-not $nvTm11Bad) ($nvTm11Bad -join ' || ')

    $nvM12 = New-NvJob 'plugin' 'twin run: limited, not landed' @{ path = $nvChatPath }
    $nvTm12 = Invoke-NvTwin 'twin-run-limited-not' @($nvM12) -Now -Runs -Run @{ claude = @("$nvRs\rejected.jsonl") } -Files $nvChatFiles -StopOn '*limited until*'
    $nvTm12Bad = @(& $nvRunGate $nvTm12 '*#* limited until <hh:mm>*' 'queued' 1)
    foreach ($e in 'ps', 'native') {
        $x = $nvTm12[$e]
        if (@($x.Jobs.Values)[0] -cnotlike '*retryAs="full"*' -or @($x.Jobs.Values)[0] -cnotlike '*autoContinue=false*') { $nvTm12Bad += "$e`: job $(@($x.Jobs.Values)[0])" }
        if ($x.Logs['alerts.log'] -like "*`tlimited`t*") { $nvTm12Bad += "$e`: a limited alert $($x.Logs['alerts.log'])" }
    }
    Check 'the twin run, a limit mid-run with the prompt not landed: queued as it was, no limited alert, alike under both' (-not $nvTm12Bad) ($nvTm12Bad -join ' || ')

    # the connection drops on every run: three retries, then given up
    $nvM13 = New-NvJob 'plugin' 'twin run: the network drops'
    $nvTm13 = Invoke-NvTwin 'twin-run-network' @($nvM13) -Now -Runs -Run @{ claude = @("$nvRs\network.jsonl") } -During $nvRetryDuring -Secs 900
    $nvTm13Bad = @(& $nvRunGate $nvTm13 '*network: Connection error - retry 1/3 at <hh:mm>*retry 2/3 at <hh:mm>*retry 3/3 at <hh:mm>*gave up after 3 retries*' 'failed' 4)
    Check 'the twin run, the connection dropping on every run: three retries, then failed with the alert, alike under both' (-not $nvTm13Bad) ($nvTm13Bad -join ' || ')

    # a login gone: the lane waits, one alert
    $nvM14 = New-NvJob 'plugin' 'twin run: the login is gone'
    $nvTm14 = Invoke-NvTwin 'twin-run-auth' @($nvM14) -Now -Runs -Run @{ claude = @("$nvRs\auth.jsonl") } -StopOn '*error text:*'
    $nvTm14Bad = @(& $nvRunGate $nvTm14 '*claude*error text: *' 'queued' 1)
    foreach ($e in 'ps', 'native') { if ($nvTm14[$e].State -notlike '*blocked={*') { $nvTm14Bad += "$e`: state.json $($nvTm14[$e].State)" } }
    Check 'the twin run, a login that expired mid-run: the login block said with the CLI''s text, the job queued, the failed alert once, alike under both' (-not $nvTm14Bad) ($nvTm14Bad -join ' || ')

    # a 529, the status page down, then up: the job runs again
    $nvStatusDown = '{"components":[{"name":"Claude Code","status":"major_outage"}]}'
    $nvStatusUp = '{"components":[{"name":"Claude Code","status":"operational"}]}'
    $nvOverDuring = {
        $c = $script:nvCase
        $wl = Join-Path $c.Root 'data\logs\watcher.log'
        if (-not $c.Done -and (Test-Path -LiteralPath $wl) -and (Read-NvShared $wl) -like '*next check*') {
            [IO.File]::WriteAllText((Join-Path $c.Root 'status.json'), $nvStatusUp, $utf8)
            $c.Done = $true
        }
    }
    $nvM15 = New-NvJob 'plugin' 'twin run: overloaded'
    $nvTm15 = Invoke-NvTwin 'twin-run-overloaded' @($nvM15) -Now -Runs -Run @{ claude = @("$nvRs\overloaded.jsonl", '') } -Files @{ 'status.json' = $nvStatusDown } -Seams @{ statusUrl = '{root}\status.json' } -During $nvOverDuring -Secs 900
    foreach ($e in 'ps', 'native') { $nvTm15[$e].Logs['watcher.log'] = $nvTm15[$e].Logs['watcher.log'] -replace 'back after \d+ min', 'back after <n> min' }
    $nvTm15Bad = @(& $nvRunGate $nvTm15 '*overloaded (*status.claude.com: major outage - next check <hh:mm>*Claude Code operational*back after <n> min*allowed*queue empty*' 'done' 2)
    foreach ($e in 'ps', 'native') { if ($nvTm15[$e].Logs['alerts.log'] -notlike "*`toverloaded`t*") { $nvTm15Bad += "$e`: no overloaded alert $($nvTm15[$e].Logs['alerts.log'])" } }
    Check 'the twin run, a 529 with the status page down then up: the outage and its alert, the page''s recovery, the probe, and the job run again - alike under both' (-not $nvTm15Bad) ($nvTm15Bad -join ' || ')

    # an auto-continue that got no reply twice: given up, and its chat's streak stops it
    $nvM16 = New-NvJob 'plugin' 'twin run: gave up' @{ auto = $true }
    $nvGaveCfg = [ordered]@{ toast = $false; handover = $false; maxRetries = 2 }
    $nvGaveAuto = '{"v":1,"since":null,"noticed":false,"told":false,"chats":{},"streak":{"' + $nvM16.sessionId + '":{"n":1,"uuid":null}}}'
    $nvTm16 = Invoke-NvTwin 'twin-run-gave-up' @($nvM16) -Now -Runs -Cfg $nvGaveCfg -Run @{ claude = @("$nvRs\network.jsonl") } -Files @{ 'data\auto-continue.json' = $nvGaveAuto } -During $nvRetryDuring -Secs 900
    $nvTm16Bad = @(& $nvRunGate $nvTm16 '*network: Connection error - retry 1/3 at <hh:mm>*auto-continue stopped for *: 2 in a row failed*#* gave up: 2 tries in a row got no reply (network: *Connection error*' 'failed' 2)
    foreach ($e in 'ps', 'native') { if ($nvTm16[$e].Logs['alerts.log'] -notlike '*auto-continue stopped: 2 tries in a row got no reply - continue it yourself*') { $nvTm16Bad += "$e`: alerts.log $($nvTm16[$e].Logs['alerts.log'])" } }
    Check 'the twin run, no reply twice with maxRetries 2 and the chat''s streak at one: given up, auto-continue stopped, its alert and auto-continue.json alike under both' (-not $nvTm16Bad) ($nvTm16Bad -join ' || ')

    # --- the twin run: the permission run ---
    # A phone paired, permit.on, the fake claude asking about a Bash call through the bridge
    # chatqd starts like the PS watcher does (FAKE_PERMIT). The phone is the harness's:
    # Invoke-NvPhone answers each permission push with a sealed reply the engine polls for.
    # The ids the engines make (a request's, an alert's) are masked; each push is compared by
    # its kind, title, text and the card the phone would open (tool, command, words, chat).
    $nvPmCfg = [ordered]@{ toast = $false; handover = $false; join = $nvLsJoin
        reply = [ordered]@{ on = $true; topic = (Protect-ChatqSecret $nvLsTopic); key = (Protect-ChatqSecret $nvLsKey); phone = 'Test phone' }
        # approvals in your own chats off: on by default with a phone paired, they put the plugin in place first
        permit = [ordered]@{ on = $true; chats = $false }
    }
    $nvPmCall = '[{"tool_name":"Bash","input":{"command":"git push origin main","description":"Push the release"},"id":"toolu_nv1"}]'
    # the hooks' decision is native (native/SPEC.md 5.5.3): the bridge in mcp.json is `chatqd permit`, the
    # release chatqd named by CHATQ_CHATQD - the two engines make the same launch and the same run of it
    $nvPmHook = @{ CHATQ_ENGINE_HOOKS = 'native'; CHATQ_CHATQD = $nvExe }
    $nvPmEnv = @{ FAKE_PERMIT = $nvPmCall; FAKE_PERMIT_WAIT = '90' } + $nvPmHook
    # that environment with some of its names set otherwise
    $nvPmEnvWith = { param([hashtable]$Set) $h = @{} + $nvPmEnv; foreach ($k in $Set.Keys) { $h[$k] = $Set[$k] }; $h }
    # the launch each engine wrote, as the fake claude read it from mcp.json: native names the exe and
    # `permit --root <R> --job <id> --run <run>`; PowerShell the encoded command
    $nvPmLaunch = { param($T, [string]$Want)
        foreach ($e in 'ps', 'native') {
            # a run with no bridge (the requeue of a bridge that did not start) left no launch.txt: not a launch
            $l = @(@($T[$e].Launch) | Where-Object { $_ })
            if ($l.Count -ne 1 -or $l[0] -notlike $Want) { "$e`: the bridge's launch '$($l -join ' // ')' is not $Want" }
        }
    }
    $nvPmNativeLaunch = '*chatqd.exe|permit --root * --job * --run *'
    $nvPmStop = '*listening for phone replies*'
    $nvPmLog = '*listening for phone replies*' 
    # every Join push of a case, in order: its event, title, text and, of a permission's card, what the phone shows
    $nvPmJoins = { param($R)
        (@(Get-ChildItem -LiteralPath (Join-Path $R.Root 'capture') -Filter 'join-*.json' -File | Sort-Object { [int]($_.BaseName -replace '\D', '') } | ForEach-Object {
                    $pu = Get-JoinPush (Read-ChatqJson $_.FullName).url
                    $card = if ($pu.F['e'] -ceq 'permission') { $c = Unprotect-ChatqPermitCard $pu.F['r'] ([byte[]](1..32)); if ($c.Ok) { "card t=$($c.Payload.t) w=$($c.Payload.w) d=$($c.Payload.d) n=$($c.Payload.n) keys=$((@($c.Payload.PSObject.Properties.Name) | Sort-Object) -join ',')" } else { 'card unreadable' } }
                    Get-NvMask ("e=$($pu.F['e']) | $($pu.Q['title']) | $($pu.Q['text']) | prio $($pu.Q['priority']) | nid $($pu.Q['notificationId'] -replace '^(chatq-p)-.*', '$1-<rid>') | $card") 0 $R.Root
                })) -join "`n"
    }
    # the ids a run made, masked: a request's (ten or more letters and digits after "permit"), an alert's
    $nvPmMask = { param($T)
        foreach ($e in 'ps', 'native') {
            foreach ($n in @($T[$e].Logs.Keys)) { $T[$e].Logs[$n] = $T[$e].Logs[$n] -replace '(permit )[0-9a-z]{8,} (#)', '${1}<rid> ${2}' -replace '(alert )[a-z2-7]{10}\b', '${1}<aid>' -replace '(\(run )[a-z0-9]{10}(,)', '${1}<run>${2}' }
            foreach ($n in @($T[$e].Jobs.Keys)) { $T[$e].Jobs[$n] = $T[$e].Jobs[$n] -replace 'runId="[a-z0-9]{10}"', 'runId="<run>"' }
        }
    }
    $nvPmGate = { param($T, [string]$Log, [string]$States, [int]$Runs, [string]$Replies)
        & $nvPmMask $T
        $bad = @(& $nvRunGate $T $Log $States $Runs -Kinds)
        if ((& $nvPmJoins $T.ps) -cne (& $nvPmJoins $T.native)) { $bad += "pushes: ps '$((& $nvPmJoins $T.ps) -replace "`n", ' // ')', native '$((& $nvPmJoins $T.native) -replace "`n", ' // ')'" }
        foreach ($e in 'ps', 'native') { if ($T[$e].Logs['replies.log'] -notlike $Replies) { $bad += "$e`: replies.log $($T[$e].Logs['replies.log'])" } }
        $bad
    }

    $nvM17 = New-NvJob 'plugin' 'twin run: a permission, allowed'
    $nvTm17 = Invoke-NvTwin 'twin-permit-allowed' @($nvM17) -Now -Runs -Cfg $nvPmCfg -Env $nvPmEnv -Phone @{ Act = 'permit' } -StopOn $nvPmStop -Secs 600
    $nvTm17Bad = @(& $nvPmGate $nvTm17 $nvPmLog 'done' 1 "*permit <rid> #$($nvM17.seq) Bash: asked, alert <aid>, until <hh:mm>*permit <rid> #$($nvM17.seq) Bash: allowed*")
    $nvTm17Bad += @(& $nvPmLaunch $nvTm17 $nvPmNativeLaunch)
    foreach ($e in 'ps', 'native') {
        $x = $nvTm17[$e]
        if (@($x.Permit).Count -ne 1 -or $x.Permit[0] -notlike '*"up":true*\"behavior\":\"allow\"*"exited":true*') { $nvTm17Bad += "$e`: the bridge's record $(@($x.Permit) -join ' // ')" }
        if ($x.PermitLeft) { $nvTm17Bad += "$e`: data\permit holds $($x.PermitLeft)" }
    }
    Check 'the twin run, a permission asked and allowed on the phone: the bridge up, the push and its card, the call allowed, the job done, the bridge''s folder gone, alike under both' (-not $nvTm17Bad) ($nvTm17Bad -join ' || ')

    # the same with the hooks' decision PowerShell (CHATQ_ENGINE_HOOKS=ps): the bridge is the encoded PowerShell command, as before
    $nvM17b = New-NvJob 'plugin' 'twin run: a permission, allowed, PowerShell'
    $nvTm17b = Invoke-NvTwin 'twin-permit-allowed-ps' @($nvM17b) -Now -Runs -Cfg $nvPmCfg -Env (& $nvPmEnvWith @{ CHATQ_ENGINE_HOOKS = 'ps' }) -Phone @{ Act = 'permit' } -StopOn $nvPmStop -Secs 600
    $nvTm17bBad = @(& $nvPmGate $nvTm17b $nvPmLog 'done' 1 "*permit <rid> #$($nvM17b.seq) Bash: asked, alert <aid>, until <hh:mm>*permit <rid> #$($nvM17b.seq) Bash: allowed*")
    $nvTm17bBad += @(& $nvPmLaunch $nvTm17b '*powershell.exe|*-EncodedCommand *')
    Check 'the twin run, a permission allowed with the hooks'' decision PowerShell: the bridge launched as the encoded PowerShell command, and the run as before, alike under both' (-not $nvTm17bBad) ($nvTm17bBad -join ' || ')

    # the phone's Deny, with a note: Claude is told, the job done, the alert saying so
    $nvM18 = New-NvJob 'plugin' 'twin run: a permission, refused'
    $nvTm18 = Invoke-NvTwin 'twin-permit-refused' @($nvM18) -Now -Runs -Cfg $nvPmCfg -Env $nvPmEnv -Phone @{ Act = 'refuse'; Note = 'not on main' } -StopOn $nvPmStop -Secs 600
    $nvTm18Bad = @(& $nvPmGate $nvTm18 $nvPmLog 'done' 1 "*Bash: asked, alert <aid>, until <hh:mm>*Bash: refused*")
    foreach ($e in 'ps', 'native') {
        $x = $nvTm18[$e]
        if (@($x.Permit).Count -ne 1 -or $x.Permit[0] -notlike '*Their note: *not on main*') { $nvTm18Bad += "$e`: the bridge's record $(@($x.Permit) -join ' // ')" }
        if ($x.Logs['alerts.log'] -notlike '*you denied Bash(git push origin main)*') { $nvTm18Bad += "$e`: alerts.log $($x.Logs['alerts.log'])" }
    }
    Check 'the twin run, a permission refused on the phone with a note: Claude told with it, the job done and its alert saying you denied the command, alike under both' (-not $nvTm18Bad) ($nvTm18Bad -join ' || ')

    # nobody answers: the bridge's own deadline (permitWait 15 s), the call denied, the job needs input
    $nvM19 = New-NvJob 'plugin' 'twin run: a permission, no answer'
    $nvTm19 = Invoke-NvTwin 'twin-permit-timeout' @($nvM19) -Now -Runs -Cfg $nvPmCfg -Env $nvPmEnv -Phone @{} -Seams @{ permitWait = 15 } -StopOn $nvPmStop -Secs 600
    # the one difference: chatqd tells the phone's page that the request ended, PowerShell's watcher does not
    # (native/SPEC.md 5.5.9). One `down` more, taken out before the two are compared
    $nvTm19Down = @{}
    foreach ($e in 'ps', 'native') { $nvTm19Down[$e] = @($nvTm19[$e].Captures -split ',' | Where-Object { $_ -like 'down-*' }) }
    $nvTm19Told = $nvTm19Down.native.Count -eq $nvTm19Down.ps.Count + 1
    if ($nvTm19Told) { $nvTm19.native.Captures = @($nvTm19.native.Captures -split ',' | Where-Object { $_ -cne $nvTm19Down.native[-1] }) -join ',' }
    $nvTm19Bad = @(& $nvPmGate $nvTm19 '*' 'needs-input' 1 "*Bash: asked, alert <aid>, until <hh:mm>*Bash: timeout*")
    if (-not $nvTm19Told) { $nvTm19Bad += "the page told that it ended: $($nvTm19Down.native.Count) down by chatqd, $($nvTm19Down.ps.Count) by PowerShell" }
    foreach ($e in 'ps', 'native') {
        $x = $nvTm19[$e]
        if (@($x.Permit).Count -ne 1 -or $x.Permit[0] -notlike '*Nobody approved this within*') { $nvTm19Bad += "$e`: the bridge's record $(@($x.Permit) -join ' // ')" }
        if (@($x.Jobs.Values)[0] -cnotlike '*no answer from the phone*') { $nvTm19Bad += "$e`: job $(@($x.Jobs.Values)[0])" }
    }
    Check 'the twin run, a permission nobody answers (permitWait 15): denied at the bridge''s deadline, the job needing input - no answer from the phone, alike under both' (-not $nvTm19Bad) ($nvTm19Bad -join ' || ')

    # requests declined, none sent: the model calling decide itself (no tool call behind it, 10 s on), a request
    # of another run, a request withdrawn. The planted files go in at the bridge's folder once it is made;
    # FAKE_PERMIT_HOLD keeps the run up past the 5 s ticks and the 10 s
    $nvPlantDuring = {
        $c = $script:nvCase
        if ($c.Planted) { return }
        $dir = Join-Path $c.Root "data\permit\$($script:nvPlantJob)"
        if (-not (Test-Path -LiteralPath (Join-Path $dir 'mcp.json'))) { return }
        $until = [DateTimeOffset]::UtcNow.AddMinutes(1).ToString('o')
        [IO.File]::WriteAllText((Join-Path $dir 'nvforge01.req.json'), (([ordered]@{ v = 1; rid = 'nvforge01'; run = 'another-run'; tool = 'Bash'; toolUseId = 'toolu_x'; inputRaw = '{}'; digest = 'd'; until = $until }) | ConvertTo-Json -Compress), $utf8)
        [IO.File]::WriteAllText((Join-Path $dir 'nvforge02.req.json'), (([ordered]@{ v = 1; rid = 'nvforge02'; run = 'another-run'; tool = 'Bash'; toolUseId = 'toolu_y'; inputRaw = '{}'; digest = 'd'; until = $until; withdrawn = $true }) | ConvertTo-Json -Compress), $utf8)
        $c.Planted = $true
    }
    $nvM20 = New-NvJob 'plugin' 'twin run: permissions declined'
    $script:nvPlantJob = $nvM20.id
    $nvTm20 = Invoke-NvTwin 'twin-permit-declined' @($nvM20) -Now -Runs -Cfg $nvPmCfg -Env (@{ FAKE_PERMIT = '[]'; FAKE_PERMIT_SELF = '1'; FAKE_PERMIT_HOLD = '16'; FAKE_PERMIT_WAIT = '90' } + $nvPmHook) -Phone @{ Act = 'permit' } -During { & $nvPlantDuring; Invoke-NvPhone; & $nvStopOn } -StopOn $nvPmStop -Secs 600
    $nvTm20Bad = @(& $nvPmGate $nvTm20 $nvPmLog 'needs-input' 1 "*permit <rid> #$($nvM20.seq) Bash: declined not a request of this run's*Bash: declined not a tool call of this run's*")
    foreach ($e in 'ps', 'native') {
        $x = $nvTm20[$e]
        if ($x.Logs['replies.log'] -like '*asked*' -or $x.Logs['replies.log'] -like '*nvforge02*') { $nvTm20Bad += "$e`: replies.log $($x.Logs['replies.log'])" }
        if (@($x.Permit).Count -ne 1 -or $x.Permit[0] -notlike '*not a tool call of this run*') { $nvTm20Bad += "$e`: the bridge's record $(@($x.Permit) -join ' // ')" }
    }
    Check 'the twin run, requests declined: a request of another run and the model''s own call to decide each declined and none sent, a withdrawn one passed, alike under both' (-not $nvTm20Bad) ($nvTm20Bad -join ' || ')

    # the bridge cannot start (permitExe names nothing): the run ends at its first call, and the job goes back once without it
    $nvM21 = New-NvJob 'plugin' 'twin run: the bridge does not start'
    $nvTm21 = Invoke-NvTwin 'twin-permit-no-bridge' @($nvM21) -Now -Runs -Cfg $nvPmCfg -Env $nvPmEnv -Seams @{ permitExe = '{root}\no-such-bridge.exe' } -Phone @{ Act = 'permit' } -StopOn $nvPmStop -Secs 600
    $nvTm21Bad = @(& $nvPmGate $nvTm21 "*#$($nvM21.seq) the permission bridge did not start - queued once more without it*$($nvPmLog)" 'done' 2 '*')
    Check 'the twin run, a bridge that does not start: the first run ended at its first call, the job queued once more without the phone and done, nothing sent, alike under both' (-not $nvTm21Bad) ($nvTm21Bad -join ' || ')

    # the same with the native launch: the config names a chatqd (a copy of the release one, which passes its
    # preflight) that the fake claude finds gone when it goes to start it
    $nvM21b = New-NvJob 'plugin' 'twin run: the native bridge does not start'
    $nvTm21b = Invoke-NvTwin 'twin-permit-no-bridge-native' @($nvM21b) -Now -Runs -Cfg $nvPmCfg -Env (& $nvPmEnvWith @{ CHATQ_CHATQD = '{root}\gone-chatqd.exe'; FAKE_PERMIT_GONE = '1' }) -Before { param($Root) Copy-Item -LiteralPath $nvExe -Destination (Join-Path $Root 'gone-chatqd.exe') } -Phone @{ Act = 'permit' } -StopOn $nvPmStop -Secs 600
    $nvTm21bBad = @(& $nvPmGate $nvTm21b "*#$($nvM21b.seq) the permission bridge did not start - queued once more without it*$($nvPmLog)" 'done' 2 '*')
    $nvTm21bBad += @(& $nvPmLaunch $nvTm21b '*gone-chatqd.exe|permit --root * --job * --run *')
    Check 'the twin run, a native bridge that does not start (its chatqd gone): the first run ended at its first call, the job queued once more without the phone and done, nothing sent, alike under both' (-not $nvTm21bBad) ($nvTm21bBad -join ' || ')

    # a request seen, then the run fails with the error naming chatqpermit: a failed job, not a requeue
    $nvM22 = New-NvJob 'plugin' 'twin run: a request seen, then a failure'
    $nvTm22 = Invoke-NvTwin 'twin-permit-seen-failed' @($nvM22) -Now -Runs -Cfg $nvPmCfg -Env (@{ FAKE_PERMIT = $nvPmCall; FAKE_PERMIT_FAIL = '1'; FAKE_PERMIT_WAIT = '90' } + $nvPmHook) -Phone @{ Act = 'permit' } -StopOn $nvPmStop -Secs 600
    $nvTm22Bad = @(& $nvPmGate $nvTm22 '*' 'failed' 1 '*Bash: asked, alert <aid>, until <hh:mm>*')
    foreach ($e in 'ps', 'native') { if ($nvTm22[$e].Logs['watcher.log'] -like '*did not start*') { $nvTm22Bad += "$e`: watcher.log $($nvTm22[$e].Logs['watcher.log'])" } }
    Check 'the twin run, a request seen and then the run failing with chatqpermit on stderr: a failed job, not a requeue, alike under both' (-not $nvTm22Bad) ($nvTm22Bad -join ' || ')

    # --- the twin run: ask landing -------------
    # Invoke-ChatqAskReply makes an ask entry only for a reply it takes whole - the hook's request, a chat
    # waiting on that very question, a live hook - so the fixture's stand-in (nv-ask.ps1, put ahead of both
    # engines' own loop) puts five in at the first reply poll, one for each outcome: the transcript has the
    # answers (landed), others (the PC first), none (dropped), no tool_result (not taken), and none while the
    # hook's own request says it timed out (held back). Test-ChatqAskLanded then looks at each 20 s on - the
    # PS loop's own call, chatqd's asklanded::look. The five are looked at in the one call, in the table's
    # order, which the two engines keep differently: the lines are compared sorted.
    $nvAskText = @'
$script:NvAskRoot = $PSScriptRoot
$script:NvPoll = ${function:Invoke-ChatqReplyPoll}
${function:Invoke-ChatqReplyPoll} = {
    $r = & $script:NvPoll @args
    $mark = Join-Path $script:NvAskRoot 'ask-put'
    if (-not (Test-Path -LiteralPath $mark)) {
        [IO.File]::WriteAllText($mark, '')
        $sent = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
        $sent['Which?'] = 'B'
        foreach ($n in 1..4 + 6) {
            $script:ChatqAskSent["nvask$($n)aaaaa"] = @{ Rid = "nvask$($n)aaaaa"; At = (Get-Date); ToolUseId = "toolu_nv$n"; Answers = $sent
                Transcript = (Join-Path $script:NvAskRoot "ask\t$n.jsonl"); SessionId = "s-nv$n"; Title = "Chat $n" }
        }
    }
    $r
}
'@
    $nvAskLine = { param($n, $answers) '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_nv' + $n + '","content":"x"}]}' + $(if ($answers) { ',"toolUseResult":{"answers":{"Which?":"' + $answers + '"}}' }) + '}' + "`n" }
    $nvAskFiles = @{
        'ask\t1.jsonl' = (& $nvAskLine 1 'B'); 'ask\t2.jsonl' = '{"type":"user","message":{"role":"user","content":"hi"}}' + "`n"; 'ask\t3.jsonl' = (& $nvAskLine 3 $null)
        'ask\t4.jsonl' = (& $nvAskLine 4 'A'); 'ask\t6.jsonl' = '{"type":"user","message":{"role":"user","content":"hi"}}' + "`n"
        'data\ask\nvask6aaaaa.req.json' = ([ordered]@{ v = 1; rid = 'nvask6aaaaa'; state = 'timeout'; at = (& $nvLsAt 0); until = (& $nvLsAt 0) } | ConvertTo-Json -Compress)
        'data\replies.json' = ([ordered]@{ openUntil = (& $nvLsAt 0.5); alerts = $nvLsAlerts } | ConvertTo-Json -Compress -Depth 5)
    }
    # ended a moment after the fifth line: the loud alerts follow their lines
    $nvAskDuring = {
        $c = $script:nvCase
        $rl = Join-Path $c.Root 'data\logs\replies.log'
        if ($c.Done -or -not (Test-Path -LiteralPath $rl)) { return }
        if (@((Read-NvShared $rl) -split "`n" | Where-Object { $_ -match ' ask nvask\daaaaa ' }).Count -lt 5) { return }
        if (-not $c.At) { $c.At = Get-Date; return }
        if (((Get-Date) - $c.At).TotalSeconds -lt 3) { return }
        [IO.File]::WriteAllText((Join-Path $c.Root 'data\stop'), '', $utf8)
        $c.Done = $true
    }
    $script:nvAskText = $nvAskText
    # a prompt to an expired alert that names no chat is what makes chatqd run the reply step at all: it has no
    # plan for it, so the step takes it and refuses it, and the stand-in takes the step's poll, as it takes the
    # PS loop's own. Junk, and a status to an expired alert, chatqd refuses itself and runs no step.
    $nvAskFiles['feed.txt'] = (& $nvLsLine 'nvaskexp001' (Protect-ChatqReplyMessage -Key $nvLsKey -Aid 'nvexpiredq' -Act prompt -Text 'one more')) + "`n"
    $nvTm23 = Invoke-NvTwin 'twin-ask-landed' @() -Cfg $nvLsCfg -Files $nvAskFiles -During $nvAskDuring -Phone @{} -Secs 300
    $script:nvAskText = $null
    # (a hashtable of entries is looked at in the order its engine keeps it: lines sorted by their text, the Join texts too)
    $nvSorted = { param($t) (@($t -split "`n" | Where-Object { $_ } | Sort-Object { $_ -replace '^\S+ ', '' }) -join "`n") }
    foreach ($e in 'ps', 'native') { foreach ($n in 'replies.log', 'watcher.log', 'alerts.log') { $nvTm23[$e].Logs[$n] = (& $nvSorted $nvTm23[$e].Logs[$n]) } }
    $nvTm23Bad = @(Compare-NvTwin $nvTm23 -Kinds)
    if ($nvTm23.native.Logs['chatqd.log'] -notlike '* reply exited 0 after *') { $nvTm23Bad += 'native: ran no reply step, so the stand-in never put the asks' }
    foreach ($e in 'ps', 'native') {
        $x = $nvTm23[$e]
        foreach ($nvAskWant in 'nvask1aaaaa Chat 1: landed', 'nvask2aaaaa Chat 2: not taken', 'nvask3aaaaa Chat 3: dropped', 'nvask4aaaaa Chat 4: pc first', 'nvask6aaaaa Chat 6: held back (timeout)') {
            if ($x.Logs['replies.log'] -notlike "*$nvAskWant*") { $nvTm23Bad += "$e`: replies.log lacks '$nvAskWant': $($x.Logs['replies.log'])" }
        }
        $pushes = & $nvGjoins $x
        if ($pushes -notlike '*Chat 2 did not take the answer from the phone*' -or $pushes -notlike '*Chat 3 went on without your answer*' -or $pushes -notlike '*Chat 6 was not answered from the phone (timeout)*') { $nvTm23Bad += "$e`: pushes $pushes" }
    }
    $nvJoinsSorted = { param($x) ((& $nvGjoins $x) -split ' / ' | Sort-Object) -join ' / ' }
    if ((& $nvJoinsSorted $nvTm23.ps) -cne (& $nvJoinsSorted $nvTm23.native)) { $nvTm23Bad += "Join texts: ps '$(& $nvGjoins $nvTm23.ps)', native '$(& $nvGjoins $nvTm23.native)'" }
    if ($nvTm23.native.Logs['chatqd.log'] -like '*handing over*') { $nvTm23Bad += 'native: handed over' }
    Check 'the twin run, answers the phone sent 20 s ago: landed, the PC first, dropped, not taken and held back looked at alike under both - the replies.log lines, the loud pushes, state.json' (-not $nvTm23Bad) ($nvTm23Bad -join ' || ')

    # --- the twin run: the handover ------------
    # A VS Code window holding the job's chat, as far as the two engines can tell: a process of the name
    # Code (a copy of cmd.exe) with a child that stands for the chat's own process, in the fixture's
    # Claude home's registry and in the list `claude agents` gives (the fake's FAKE_AGENTS_FILE); the
    # `alive` seam leaves the child's name and start unjudged. The window's answer is the case's -During:
    # when run-state says handover it writes data\run-ack\<host pid>.json with that id - closing (its tab
    # goes, and with it the child and its registry file), in-use or unsure.
    function Start-NvWindow($Root, $Sid) {
        $exe = Join-Path $Root 'Code.exe'
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\cmd.exe') -Destination $exe -Force
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $exe
        $psi.Arguments = '/c ping -n 900 127.0.0.1 >nul'
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.WorkingDirectory = $Root
        $h = [System.Diagnostics.Process]::Start($psi)
        $child = 0
        foreach ($i in 1..150) {
            $c = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($h.Id)" -EA SilentlyContinue)[0]
            if ($c) { $child = [int]$c.ProcessId; break }
            Start-Sleep -Milliseconds 200
        }
        $began = [DateTimeOffset]::new((Get-Process -Id $child).StartTime).ToUnixTimeMilliseconds()
        $reg = Join-Path $Root 'home\.claude\sessions'
        $null = New-Item -ItemType Directory -Path $reg -Force
        $e = [ordered]@{ pid = $child; sessionId = $Sid; cwd = $Root; startedAt = $began; kind = 'interactive'; entrypoint = 'claude-vscode'; pidDomain = "win32:$([Environment]::MachineName)"; status = 'idle'; updatedAt = $began }
        [IO.File]::WriteAllText((Join-Path $reg "$child.json"), ($e | ConvertTo-Json -Compress), $utf8)
        [IO.File]::WriteAllText((Join-Path $Root 'agents.json'), ('[' + ([ordered]@{ pid = $child; sessionId = $Sid; kind = 'interactive'; status = 'idle'; startedAt = $began; entrypoint = 'claude-vscode' } | ConvertTo-Json -Compress) + ']'), $utf8)
        return [pscustomobject]@{ Host = $h; Child = $child; Root = $Root; Reg = (Join-Path $reg "$child.json") }
    }
    function Stop-NvWindow($W) { if ($W.Host) { Stop-NvTree $W.Host.Id } }
    $nvHoDuring = {
        $c = $script:nvCase
        $w = $c.Ctx
        $rs = Join-Path $c.Root 'data\run-state'
        if (-not $c.Asked -and (Test-Path -LiteralPath $rs)) {
            $s = try { [IO.File]::ReadAllText($rs) | ConvertFrom-Json } catch { $null }
            if ($s -and $s.phase -eq 'handover' -and $s.id) {
                $c.Asked = $true
                $dir = Join-Path $c.Root 'data\run-ack'
                $null = New-Item -ItemType Directory -Path $dir -Force
                foreach ($hp in @($s.hostPids)) { [IO.File]::WriteAllText((Join-Path $dir "$hp.json"), ([ordered]@{ id = $s.id; answer = $script:nvHoSay; at = (Get-Date).ToString('o') } | ConvertTo-Json -Compress), $utf8) }
                if ($script:nvHoSay -eq 'closing') {
                    Stop-Process -Id $w.Child -Force -EA SilentlyContinue
                    Remove-Item -LiteralPath $w.Reg -Force -EA SilentlyContinue
                    [IO.File]::WriteAllText((Join-Path $c.Root 'agents.json'), '[]', $utf8)
                }
            }
        }
        if ($c.StopOn) { & $nvStopOn }
    }
    $nvHoBefore = { param($Root) Start-NvWindow $Root $script:nvHoSid }
    $nvHoCfg = [ordered]@{ toast = $false; handover = $true }
    $nvHoSeams = @{ alive = $true; handoverOff = $false; handoverWait = @{ ackSeconds = 30; pollMs = 100 } }
    $nvHoEnv = @{ FAKE_AGENTS_FILE = '{root}\agents.json' }
    # the host's and the chat's pids differ between the two runs: masked wherever the run wrote them
    $nvHoMask = { param($T)
        foreach ($e in 'ps', 'native') {
            $x = $T[$e]
            # the seconds the tab took to close, the milliseconds a show took
            foreach ($n in @($x.Logs.Keys)) { $x.Logs[$n] = $x.Logs[$n] -replace '(tab closed after )[0-9.]+( s)', '${1}<n>${2}' -replace '( in )\d+( ms \(live )\d+(, judge )\d+(, request )\d+', '${1}<n>${2}<n>${3}<n>${4}<n>' }
            foreach ($pair in @(@($x.Ctx.Host.Id, '<host>'), @($x.Ctx.Child, '<chat>'))) {
                $rx = "\b$($pair[0])\b"
                foreach ($n in @($x.Logs.Keys)) { $x.Logs[$n] = $x.Logs[$n] -replace $rx, $pair[1] }
                $x.RunState = $x.RunState -replace $rx, $pair[1]
                foreach ($n in @($x.Jobs.Keys)) { $x.Jobs[$n] = $x.Jobs[$n] -replace $rx, $pair[1] }
                $x.Board = $x.Board -replace $rx, $pair[1]
            }
        }
    }

    $nvM25 = New-NvJob 'plugin' 'twin run: a window closes its tab' @{ home = $nvHome }
    $script:nvHoSid = $nvM25.sessionId
    $script:nvHoSay = 'closing'
    $nvTm25 = Invoke-NvTwin 'twin-handover-closing' @($nvM25) -Now -Runs -Cfg $nvHoCfg -Seams $nvHoSeams -Env $nvHoEnv -Before $nvHoBefore -After { param($w) Stop-NvWindow $w } -During $nvHoDuring -Secs 600
    & $nvHoMask $nvTm25
    $nvTm25Bad = @(& $nvRunGate $nvTm25 '*handover *: <host> closing*' 'done' 1)
    Check 'the twin run, a window closing its tab at the handover: asked by run-state, answered closing, the chat''s process gone, the run made - alike under both' (-not $nvTm25Bad) ($nvTm25Bad -join ' || ')

    # its tab is in front of someone: nothing closed, and the run waits (the job stays queued, deferred)
    $nvM26 = New-NvJob 'plugin' 'twin run: a window whose tab is in use' @{ home = $nvHome }
    $script:nvHoSid = $nvM26.sessionId
    $script:nvHoSay = 'in-use'
    # (no -Now: it makes the loop pick the deferred job again at once, and which engine meets the stop first is a race)
    $nvTm26 = Invoke-NvTwin 'twin-handover-in-use' @($nvM26) -Runs -Cfg $nvHoCfg -Seams $nvHoSeams -Env $nvHoEnv -Before $nvHoBefore -After { param($w) Stop-NvWindow $w } -During $nvHoDuring -StopOn '*its tab is in use*' -Secs 600
    & $nvHoMask $nvTm26
    # what the loop does after the deferral is its next look, and the two engines meet it at different moments
    foreach ($e in 'ps', 'native') {
        $wl = @($nvTm26[$e].Logs['watcher.log'] -split "`n")
        $at = @(0..($wl.Count - 1) | Where-Object { $wl[$_] -like '*its tab is in use*' })[0]
        if ($null -ne $at) { $nvTm26[$e].Logs['watcher.log'] = ($wl[0..$at] -join "`n") }
    }
    $nvTm26Bad = @(& $nvRunGate $nvTm26 '*its tab is in use - the run waits*' 'queued' 0)
    Check 'the twin run, a window whose tab is in use at the handover: the answer in-use, nothing closed, no run made, the job deferred - alike under both' (-not $nvTm26Bad) ($nvTm26Bad -join ' || ')

    # a window that cannot tell its tab apart: the chat judged again, idle, and the run goes in beside it
    $nvM27 = New-NvJob 'plugin' 'twin run: a window unsure of its tab' @{ home = $nvHome }
    $script:nvHoSid = $nvM27.sessionId
    $script:nvHoSay = 'unsure'
    $nvTm27 = Invoke-NvTwin 'twin-handover-unsure' @($nvM27) -Now -Runs -Cfg $nvHoCfg -Seams $nvHoSeams -Env $nvHoEnv -Before $nvHoBefore -After { param($w) Stop-NvWindow $w } -During $nvHoDuring -Secs 600
    & $nvHoMask $nvTm27
    $nvTm27Bad = @(& $nvRunGate $nvTm27 '*its tab not closed - running beside it*' 'done' 1)
    Check 'the twin run, a window unsure of its tab at the handover: the chat judged again, the run made beside it - alike under both' (-not $nvTm27Bad) ($nvTm27Bad -join ' || ')

    # --- the twin run: the journal -------------
    # chatqd only: the post-run's journal, data\native\run-<id>.post.json, is its own, and the PS watcher
    # has none. A chatqd started with the dieAt seam exits (86, no unwind) at the named call of the
    # post-run - before the call, or with a + after its effect and before its mark - leaving the job
    # running and the journal on disk; it is started again without the seam, and its restart finishes
    # the post-run from the file. What that leaves is compared with the uninterrupted twin's (the plain
    # run's twin, run once under each engine): the job, state.json, queue.md, run-state, the logs, the
    # one CLI call, nothing run or alerted twice. -Between { param($Root, $Left) } is what the case does
    # to the fixture while no engine runs; -Then 'ps' starts the PS watcher in between, as a downgrade
    # would, and chatqd after it.
    function Get-NvJournalFiles([string]$Root) {
        @(Get-ChildItem -LiteralPath (Join-Path $Root 'data\native') -File -EA SilentlyContinue | Where-Object { $_.Name -like 'run-*' } | Sort-Object Name | ForEach-Object { $_.Name })
    }
    # what a restart appended to a log: the whole log after the part that was there
    function Get-NvAppended([string]$Before, [string]$After) {
        $b = @($Before -split "`n" | Where-Object { $_ })
        $a = @($After -split "`n" | Where-Object { $_ })
        if ($a.Count -gt $b.Count) { @($a[$b.Count..($a.Count - 1)]) } else { @() }
    }
    function Invoke-NvDeath([string]$Name, $Jobs, [string]$DieAt, [scriptblock]$Between, [string]$Then, [int]$Secs = 600) {
        $script:nvRuns = $true
        $sm = @{}
        if ($DieAt) { $sm['dieAt'] = $DieAt }
        $r = New-NvFixture $Name $Jobs $nvCfg @{} $sm @{} @{}
        Send-NvNow $r
        $p1 = Start-NvEngine $r 'native'
        $first = Read-NvRun $r (Wait-NvEngine $p1 $r $null $Secs)
        $first | Add-Member -NotePropertyName Code -NotePropertyValue $(if ($p1.HasExited) { $p1.ExitCode } else { $null })
        $first | Add-Member -NotePropertyName Journal -NotePropertyValue (Get-NvJournalFiles $r)
        $jf = @(Get-ChildItem -LiteralPath (Join-Path $r 'data\native') -Filter 'run-*.post.json' -File -EA SilentlyContinue)
        $first | Add-Member -NotePropertyName JournalText -NotePropertyValue $(if ($jf.Count) { Read-NvShared $jf[0].FullName } else { '' })
        if ($Between) { & $Between $r $first }
        # started again with no dieAt
        $sf = Join-Path $r 'seams.json'
        $sj = [IO.File]::ReadAllText($sf, $utf8) | ConvertFrom-Json
        $sj.PSObject.Properties.Remove('dieAt')
        Write-NvJson $sf $sj
        $mid = $null
        if ($Then) {
            # the other engine in between: its watcher.log lines are the case's own to read
            Send-NvNow $r
            $p2 = Start-NvEngine $r $Then
            $mid = Read-NvRun $r (Wait-NvEngine $p2 $r $null $Secs)
            $mid | Add-Member -NotePropertyName Journal -NotePropertyValue (Get-NvJournalFiles $r)
        }
        Send-NvNow $r
        $p3 = Start-NvEngine $r 'native'
        $last = Read-NvRun $r (Wait-NvEngine $p3 $r $null $Secs)
        $last | Add-Member -NotePropertyName Journal -NotePropertyValue (Get-NvJournalFiles $r)
        # the first chatqd's pid, and the PS watcher's, are masked as the last one's is
        foreach ($x in @($first, $mid) | Where-Object { $_ }) {
            $rx = "\b$($x.Pid)\b"
            foreach ($n in @($last.Logs.Keys)) { $last.Logs[$n] = $last.Logs[$n] -replace $rx, '<pid>' }
            foreach ($n in @($last.Jobs.Keys)) { $last.Jobs[$n] = $last.Jobs[$n] -replace $rx, '<pid>' }
            $last.RunState = $last.RunState -replace $rx, '<pid>'
            $last.Board = $last.Board -replace $rx, '<pid>'
        }
        return [pscustomobject]@{ First = $first; Mid = $mid; Last = $last }
    }

    $nvJ0 = New-NvJob 'plugin' 'twin run: the journal'
    $nvTj0 = Invoke-NvTwin 'twin-journal-base' @($nvJ0) -Now -Runs
    $nvTj0Bad = @(& $nvRunGate $nvTj0 '*  queue empty*' 'done' 1)
    Check 'the twin run, the journal''s uninterrupted twin: a Claude job run by chatqd and the PS watcher alike, and no journal left' (-not $nvTj0Bad -and -not @(Get-NvJournalFiles $nvTj0.native.Root).Count) ($nvTj0Bad -join ' || ')



    # the whole run as one engine would have written it: what the death left, then the restart's lines but for
    # its own start (the watcher's start line and the -Now that woke it)
    function Get-NvWhole($D, [string]$Name) {
        $first = @($D.First.Logs[$Name] -split "`n" | Where-Object { $_ })
        $more = @(Get-NvAppended $D.First.Logs[$Name] $D.Last.Logs[$Name] | Where-Object { $_ -notmatch '^<at>  (watcher <pid> started|woken: -Now)' })
        $all = @($first) + @($more)
        if ($all.Count) { ($all -join "`n") + "`n" } else { '' }
    }
    # a post-run finished from its journal against the uninterrupted twin: every log, the job, state.json,
    # queue.md, the CLI's one call, run-state, the files in data\ - and the journal and its spool gone.
    # -AlertLost: the death took the alert step's own call ("the once call at k may be missing"): the done
    # alert is the one line the twin has and this run lacks
    function Compare-NvDeath($Base, $D, [switch]$AlertLost) {
        $ps = $Base.ps.PSObject.Copy()
        $ps.Logs = $ps.Logs.Clone()
        $l = $D.Last.PSObject.Copy()
        $l.Logs = $D.Last.Logs.Clone()
        $bad = @()
        if ($D.First.Code -ne 86) { $bad += "the first chatqd's exit: $($D.First.Code), not 86" }
        if (-not (@($D.First.Journal) -like '*.post.json')) { $bad += "no journal left by the death: $(@($D.First.Journal) -join ',')" }
        foreach ($n in 'watcher.log', 'jobs.log', 'alerts.log', 'replies.log') { if ($n -ne 'alerts.log' -or -not $AlertLost) { $l.Logs[$n] = Get-NvWhole $D $n } }
        if ($AlertLost) {
            $whole = Get-NvWhole $D 'alerts.log'
            if ($whole -like '*' + "`t" + 'done' + "`t" + '*') { $bad += "the alert went twice or not lost: $whole" }
            $ps.Logs['alerts.log'] = (@($ps.Logs['alerts.log'] -split "`n" | Where-Object { $_ -and $_ -notmatch "`tdone`t" }) -join "`n") + $(if (@($ps.Logs['alerts.log'] -split "`n" | Where-Object { $_ -and $_ -notmatch "`tdone`t" }).Count) { "`n" } else { '' })
            $l.Logs['alerts.log'] = $whole
        }
        $bad += @(Compare-NvTwin ([ordered]@{ ps = $ps; native = $l }))
        if (@($D.Last.Journal | Where-Object { $_ }).Count) { $bad += "the journal or its spool is still there: $(@($D.Last.Journal) -join ',')" }
        if ($D.Last.Logs['chatqd.log'] -notlike '*post-run resumed at call*') { $bad += "chatqd.log has no resume line: $($D.Last.Logs['chatqd.log'])" }
        $bad
    }

    # the death before the job write: the job is still the run it was written for, and the post-run
    # is walked again from the journal (the write not done: guarded, so it is made now)
    $nvJd1 = Invoke-NvDeath 'twin-journal-before-write' @($nvJ0) 'write_job'
    $nvJd1Bad = @(Compare-NvDeath $nvTj0 $nvJd1)
    if (@($nvJd1.First.States.Values) -join ',' -cne 'running') { $nvJd1Bad += "the job at the death: $(@($nvJd1.First.States.Values) -join ',')" }
    Check 'the twin run, chatqd dying before the job write: the job still running with its journal, and the restart writes it once - the result, logs and alerts as the uninterrupted twin''s' (-not $nvJd1Bad) ($nvJd1Bad -join ' || ')

    # after the write, before its mark: the job file is done and the journal says doing; the write is not made again
    $nvJd2 = Invoke-NvDeath 'twin-journal-after-write' @($nvJ0) 'write_job+'
    $nvJd2Bad = @(Compare-NvDeath $nvTj0 $nvJd2)
    if (@($nvJd2.First.States.Values) -join ',' -cne 'done') { $nvJd2Bad += "the job at the death: $(@($nvJd2.First.States.Values) -join ',')" }
    Check 'the twin run, chatqd dying after the job write and before its mark: the job done already, the write found landed and not made twice, the rest finished - as the uninterrupted twin''s' (-not $nvJd2Bad) ($nvJd2Bad -join ' || ')

    # between the job write and the alerts: run-state still says running; the restart writes ended, then the alert
    $nvJd3 = Invoke-NvDeath 'twin-journal-between' @($nvJ0) 'write_ended'
    $nvJd3Bad = @(Compare-NvDeath $nvTj0 $nvJd3)
    if (@($nvJd3.First.States.Values) -join ',' -cne 'done') { $nvJd3Bad += "the job at the death: $(@($nvJd3.First.States.Values) -join ',')" }
    Check 'the twin run, chatqd dying between the job write and the alerts: the job done, run-state not yet ended, the restart finishing it and sending the alert once - as the uninterrupted twin''s' (-not $nvJd3Bad) ($nvJd3Bad -join ' || ')

    # inside the alert step, the alert sent and not marked: the restart takes a call found doing for done and sends nothing
    $nvJd4 = Invoke-NvDeath 'twin-journal-alert-sent' @($nvJ0) 'send_alerts+'
    $nvJd4Bad = @(Compare-NvDeath $nvTj0 $nvJd4)
    if ($nvJd4.Last.Logs['chatqd.log'] -notlike '*skipped send_alerts*') { $nvJd4Bad += "the alert step was not skipped: $($nvJd4.Last.Logs['chatqd.log'])" }
    Check 'the twin run, chatqd dying inside the alert step after the alert went: the restart skips the step - the alert once, as the uninterrupted twin''s' (-not $nvJd4Bad) ($nvJd4Bad -join ' || ')

    # inside the alert step before it went: the one call that may be lost - the alert is, and nothing else differs
    $nvJd5 = Invoke-NvDeath 'twin-journal-alert-lost' @($nvJ0) 'send_alerts'
    $nvJd5Bad = @(Compare-NvDeath $nvTj0 $nvJd5 -AlertLost)
    if ($nvJd5.Last.Logs['chatqd.log'] -notlike '*skipped send_alerts*') { $nvJd5Bad += "the alert step was not skipped: $($nvJd5.Last.Logs['chatqd.log'])" }
    Check 'the twin run, chatqd dying inside the alert step before the alert went: the alert is the one thing lost, never sent twice, the job and its logs as the uninterrupted twin''s' (-not $nvJd5Bad) ($nvJd5Bad -join ' || ')

    # a stale journal: the PS watcher is started between (a downgrade), whose repair fails the job as interrupted
    # (it knows no journal); chatqd started again drops the journal and writes nothing of it
    $nvJd6 = Invoke-NvDeath 'twin-journal-stale' @($nvJ0) 'write_job' -Then 'ps'
    $nvJd6Bad = @()
    $nvJm = $nvJd6.Mid
    $nvJl = $nvJd6.Last
    if ($nvJd6.First.Code -ne 86 -or (@($nvJd6.First.States.Values) -join ',') -cne 'running') { $nvJd6Bad += "the death: exit $($nvJd6.First.Code), job $(@($nvJd6.First.States.Values) -join ',')" }
    if ((@($nvJm.States.Values) -join ',') -cne 'failed' -or $nvJm.Jobs[0] -notlike '*interrupted*') { $nvJd6Bad += "the PS watcher's repair: $(@($nvJm.States.Values) -join ',') $($nvJm.Jobs[0])" }
    if (-not (@($nvJm.Journal) -like '*.post.json')) { $nvJd6Bad += 'the journal went with the PS watcher' }
    if ((@($nvJl.States.Values) -join ',') -cne 'failed') { $nvJd6Bad += "the job after chatqd: $(@($nvJl.States.Values) -join ',')" }
    foreach ($n in $nvJm.Jobs.Keys) { if ($nvJm.Jobs[$n] -cne $nvJl.Jobs[$n]) { $nvJd6Bad += "$n changed: PS watcher's $($nvJm.Jobs[$n]) / chatqd's $($nvJl.Jobs[$n])" } }
    foreach ($n in 'jobs.log', 'alerts.log', 'replies.log') { if ($nvJm.Logs[$n] -cne $nvJl.Logs[$n]) { $nvJd6Bad += "$n written by the stale journal: '$($nvJm.Logs[$n])' / '$($nvJl.Logs[$n])'" } }
    if (@($nvJl.Journal | Where-Object { $_ }).Count) { $nvJd6Bad += "the stale journal is still there: $(@($nvJl.Journal) -join ',')" }
    if ($nvJl.Logs['chatqd.log'] -notlike '*post-run journal * dropped*' -and $nvJl.Logs['chatqd.log'] -notlike '*stale*') { $nvJd6Bad += "chatqd.log: $($nvJl.Logs['chatqd.log'])" }
    if (@($nvJl.Runs).Count -ne 1) { $nvJd6Bad += "$(@($nvJl.Runs).Count) run(s) of the CLI" }
    Check 'the twin run, a stale journal (the PS watcher failed the job between): chatqd drops it with a line and writes nothing - the job, jobs.log and alerts.log as the PS watcher''s repair left them' (-not $nvJd6Bad) ($nvJd6Bad -join ' || ')

    # a journal of a v chatqd does not know: left on disk with one line, and the repair fails the job as interrupted -
    # chatqd's, against the PS watcher's repair of the same death in the stale case
    $nvJd7 = Invoke-NvDeath 'twin-journal-unknown-v' @($nvJ0) 'write_job' -Between {
        param($Root, $Left)
        $jp = @(Get-ChildItem -LiteralPath (Join-Path $Root 'data\native') -Filter 'run-*.post.json' -File)[0].FullName
        $txt = [IO.File]::ReadAllText($jp, $utf8)
        [IO.File]::WriteAllText($jp, ([regex]'^\{"v":1,').Replace($txt, '{"v":2,', 1), $utf8)
    }
    $nvJd7Bad = @()
    $nvJk = $nvJd7.Last
    if ($nvJd7.First.Code -ne 86 -or (@($nvJd7.First.States.Values) -join ',') -cne 'running') { $nvJd7Bad += "the death: exit $($nvJd7.First.Code), job $(@($nvJd7.First.States.Values) -join ',')" }
    if ((@($nvJk.States.Values) -join ',') -cne 'failed') { $nvJd7Bad += "the job after chatqd: $(@($nvJk.States.Values) -join ',')" }
    if (-not (@($nvJk.Journal) -like '*.post.json')) { $nvJd7Bad += "the journal was not left on disk: $(@($nvJk.Journal) -join ',')" }
    if ($nvJk.Logs['chatqd.log'] -notlike '*post-run journal run-*.post.json: left on disk*') { $nvJd7Bad += "chatqd.log: $($nvJk.Logs['chatqd.log'])" }
    # what each engine's repair wrote after the death
    foreach ($n in 'watcher.log', 'jobs.log', 'alerts.log') {
        $x = (Get-NvAppended $nvJd6.First.Logs[$n] $nvJm.Logs[$n]) -join "`n"
        $y = (Get-NvAppended $nvJd7.First.Logs[$n] $nvJk.Logs[$n]) -join "`n"
        if ($x -cne $y) { $nvJd7Bad += "$n after the death: PS watcher '$x' / chatqd '$y'" }
    }
    foreach ($n in $nvJm.Jobs.Keys) { if ($nvJm.Jobs[$n] -cne $nvJk.Jobs[$n]) { $nvJd7Bad += "$n`: PS watcher's $($nvJm.Jobs[$n]) / chatqd's $($nvJk.Jobs[$n])" } }
    Check 'the twin run, a journal of a v chatqd does not know: left on disk with a line, the job failed as interrupted - as the PS watcher''s repair of the same death' (-not $nvJd7Bad) ($nvJd7Bad -join ' || ')

    Check 'the twin run toasts, pushes and starts nothing outside its captures' ($script:Toasts.Count -eq $nvToastsAt -and $script:Ntfys.Count -eq $nvNtfysAt) "toasts $nvToastsAt -> $($script:Toasts.Count), ntfy $nvNtfysAt -> $($script:Ntfys.Count)"
}

# --- the panel's stable copy, for the token saver's hook (docs/maintenance-spec.md 4.6) ----------
# native/stage.ps1 -NoBuild puts chatq-overlay.exe in bin/current/ as it does chatqd.exe, the same file
# under both names (native/overlay/src/main.rs). The debug build cargo leaves in native/overlay/target/debug
# stands in for a release's, in a throwaway target folder; with it missing, not of the loader's version,
# or from before the panel was the watcher too (its description then another), the checks are skipped
$nvPnVer = if (Test-Path -LiteralPath (Join-Path $root 'native\Cargo.toml')) { [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'native\Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value }
$nvPnOv = Join-Path $root 'native\overlay\target\debug\chatq-overlay.exe'
$nvPnSaid = if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $nvPnOv)) { (& $nvPnOv --version 2>&1 | Out-String).Trim() }
if (-not $script:ChatqIsWindows -or -not $nvPnVer -or $nvPnSaid -cne "chatq-overlay $nvPnVer" -or (Get-Item -LiteralPath $nvPnOv).VersionInfo.FileDescription -cne 'chatq') {
    Write-Host "  skip  the panel's stable copy: no debug build of chatq-overlay $nvPnVer, watcher and all, beside the sources" -ForegroundColor Yellow
}
else {
    $nvPnBase = Join-Path $sb 'stage-panel'
    $nvPnRoot = Join-Path $nvPnBase 'root'
    $nvPnT = Join-Path $nvPnBase 'target'
    $nvPnOut = [IO.Path]::Combine($nvPnT, 'x86_64-pc-windows-msvc', 'release')
    $null = New-Item -ItemType Directory -Path $nvPnRoot, $nvPnOut -Force
    [IO.File]::WriteAllText((Join-Path $nvPnRoot 'Chat-Session-Agent-Mk5.ps1'), "`$script:ChatVersion = '$nvPnVer'`r`n")
    # what an earlier -NoOverlay build would leave at chatqd's name: cargo's
    # own chatqd, hard linked there
    $nvPnOwn = Join-Path $nvPnOut 'chatqd-cargo.exe'
    [IO.File]::WriteAllText($nvPnOwn, 'stale', $utf8)
    $null = New-Item -ItemType HardLink -Path (Join-Path $nvPnOut 'chatqd.exe') -Value $nvPnOwn
    Copy-Item -LiteralPath $nvPnOv -Destination (Join-Path $nvPnOut 'chatq-overlay.exe')
    [IO.File]::WriteAllText((Join-Path $nvPnOut 'THIRD-PARTY-NOTICES.html'), 'notices')
    $nvPnPs = (Get-Process -Id $PID).Path
    $nvPnStage = Join-Path $root 'native\stage.ps1'
    $nvPnRun = { param([string[]]$More) $ErrorActionPreference = 'Continue'; $o = @(& $nvPnPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $nvPnStage -NoBuild -Root $nvPnRoot -TargetDir $nvPnT @More 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
    $nvPnCur = [IO.Path]::Combine($nvPnRoot, 'bin', 'current', 'x86_64-pc-windows-msvc')
    $nvPnLen = (Get-Item -LiteralPath $nvPnOv).Length
    $nvPn1 = & $nvPnRun @()
    if ($nvPn1.Code -ne 0) { Write-Host "  skip  the panel's stable copy: the debug builds were refused ($($nvPn1.Out))" -ForegroundColor Yellow }
    else {
        $nvPn1Has = (Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')) -and (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length -eq $nvPnLen -and
        (Test-Path -LiteralPath ([IO.Path]::Combine($nvPnRoot, 'bin', $nvPnVer, 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')))
        $nvPnWant = (Get-FileHash -LiteralPath $nvPnOv).Hash
        $nvPnBoth = @(foreach ($d in $nvPnCur, [IO.Path]::Combine($nvPnRoot, 'bin', $nvPnVer, 'x86_64-pc-windows-msvc')) {
                foreach ($n in 'chatqd.exe', 'chatq-overlay.exe') { $x = Join-Path $d $n; if ((Test-Path -LiteralPath $x) -and (Get-FileHash -LiteralPath $x).Hash -eq $nvPnWant) { $x } }
            }).Count
        $nvPn2 = & $nvPnRun @()
        $nvPnNo = & $nvPnRun @('-NoOverlay')
        # a stale panel copy that runs (open, delete shared) is renamed aside and replaced; the next run deletes the aside
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatq-overlay.exe'), 'stale', $utf8)
        $nvPnHold = [IO.File]::Open((Join-Path $nvPnCur 'chatq-overlay.exe'), 'Open', 'Read', 'Read, Delete')
        try {
            $nvPn3 = & $nvPnRun @()
            $nvPn3Old = (Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')) -and (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')).Length -eq 5
        }
        finally { $nvPnHold.Dispose() }
        $nvPn3Len = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length
        $nvPn4 = & $nvPnRun @()
        $nvPn4Old = Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')
        # both stale and the panel's held so it cannot be renamed: refused, chatqd's rename put back, nothing copied
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatqd.exe'), 'stale', $utf8)
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatq-overlay.exe'), 'stale', $utf8)
        $nvPnHold = [IO.File]::Open((Join-Path $nvPnCur 'chatq-overlay.exe'), 'Open', 'Read', 'Read')
        try { $nvPn5 = & $nvPnRun @() }
        finally { $nvPnHold.Dispose() }
        $nvPn5Qd = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatqd.exe')).Length
        $nvPn5QdOld = Test-Path -LiteralPath (Join-Path $nvPnCur 'chatqd.old-1.exe')
        $nvPn5Ov = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length
        $nvPn6 = & $nvPnRun @()
        Check 'native/stage.ps1 stages the panel''s build under both names, chatqd.exe byte for byte chatq-overlay.exe, in bin/<version> and bin/current' ($nvPnBoth -eq 4) "$nvPnBoth of 4: $($nvPn1.Out)"
        Check 'native/stage.ps1 leaves the file chatqd.exe was hard linked to as it was' ((Get-Item -LiteralPath $nvPnOwn).Length -eq 5) "$((Get-Item -LiteralPath $nvPnOwn).Length) bytes"
        Check 'native/stage.ps1 copies chatq-overlay to the stable bin/current/x86_64-pc-windows-msvc/ too, says it is already staged, and -NoOverlay leaves the panel out' ($nvPn1.Out -like '*staged *\bin\current\x86_64-pc-windows-msvc\chatq-overlay.exe*' -and $nvPn1Has -and
            $nvPn2.Code -eq 0 -and $nvPn2.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatq-overlay.exe*' -and $nvPn2.Out -like "*chatq-overlay $nvPnVer was already staged*" -and
            $nvPnNo.Code -eq 0 -and $nvPnNo.Out -notlike '*chatq-overlay*') "first: $($nvPn1.Out); again: $($nvPn2.Out); -NoOverlay: $($nvPnNo.Out)"
        Check 'native/stage.ps1 renames a stale stable panel that runs aside, copies the build, and deletes the old one on the next run' ($nvPn3.Code -eq 0 -and $nvPn3Old -and $nvPn3Len -eq $nvPnLen -and
            $nvPn3.Out -like '*set aside *chatq-overlay.old-1.exe*' -and $nvPn4.Code -eq 0 -and -not $nvPn4Old -and $nvPn4.Out -like '*removed *chatq-overlay.old-1.exe*') "aside: $($nvPn3.Out); next: $($nvPn4.Out)"
        Check 'native/stage.ps1 refuses a stable panel it cannot rename, puts chatqd''s rename back, copies nothing, and the next run mends both' ($nvPn5.Code -ne 0 -and
            $nvPn5.Out -like '*cannot be renamed aside*nothing was copied*' -and $nvPn5Qd -eq 5 -and -not $nvPn5QdOld -and $nvPn5Ov -eq 5 -and $nvPn6.Code -eq 0 -and
            (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length -eq $nvPnLen) "refused: exit $($nvPn5.Code), $($nvPn5.Out); mended: $($nvPn6.Out)"
    }
}

# --- the contract vectors (native/SPEC.md 6.1) ---------------------------------
Section 'native contract vectors'
# Every native/vectors/*.json made again by this PowerShell, from the
# functions it pins, and compared with the file: tests/vectors.ps1, in a
# process of its own, as its clock, zone and culture stand-ins must not
# outlive it. The Rust runners check chatq-core against the same files.
# Four shards at once, -Shard i/4, each in a sandbox of its own: one
# process took 14 minutes under 5.1. Their reports are put back together.
$nvShards = 4
$nvNoIn = Join-Path $sb 'vectors-in.txt'
[IO.File]::WriteAllText($nvNoIn, '')
$nvVecProcs = foreach ($i in 0..($nvShards - 1)) {
    $nvArgs = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{0}" -Shard {1}/{2} -Report "{3}"' -f (Join-Path $here 'vectors.ps1'), $i, $nvShards, (Join-Path $sb "vectors-report-$i.json")
    Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $nvArgs -NoNewWindow -PassThru -RedirectStandardInput $nvNoIn `
        -RedirectStandardOutput (Join-Path $sb "vectors-out-$i.txt") -RedirectStandardError (Join-Path $sb "vectors-err-$i.txt")
}
foreach ($p in $nvVecProcs) { if (-not $p.WaitForExit(1200000)) { $null = & taskkill.exe /PID $p.Id /T /F 2>&1 } }
$nvVecOut = foreach ($i in 0..($nvShards - 1)) { foreach ($k in 'out', 'err') { Read-TestFile (Join-Path $sb "vectors-$k-$i.txt") } }
$nvVecReps = @(foreach ($i in 0..($nvShards - 1)) { Read-ChatqJson (Join-Path $sb "vectors-report-$i.json") })
$nvVecRep = if ($nvVecReps.Count -eq $nvShards -and -not @($nvVecReps | Where-Object { $null -eq $_ }).Count) {
    [pscustomobject]@{ edition = $nvVecReps[0].edition; files = @($nvVecReps | ForEach-Object { @($_.files) }) }
}
if (-not $nvVecRep -or -not @($nvVecRep.files).Count) { Check 'tests/vectors.ps1 makes the vectors and says how they compare' $false (@($nvVecOut) -join ' | ') }
foreach ($nvVf in @($nvVecRep.files)) {
    Check "vector $($nvVf.name).json: its $($nvVf.cases) cases, as $($nvVecRep.edition) PowerShell answers them" ([bool]$nvVf.ok) (@($nvVf.problems) -join '; ')
}
