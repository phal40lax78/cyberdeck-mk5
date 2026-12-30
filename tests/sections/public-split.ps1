# tests/sections/public-split.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'public split'
# tools/sync-public.ps1, which the Publish task runs, into a bare repo
# of the sandbox's own (-Url), never pushed anywhere else: the public repo
# gets HEAD's public files, keeps its own, and has no link to a private
# one. It runs under pwsh 7, as the task runs it. Only its output is
# caught: 2>&1 would make git's stderr inside it an error under 5.1.
$psBare = Join-Path $sb 'public.git'
$psSeed = Join-Path $sb 'public-seed'
$psPub = Join-Path $sb 'public'
& git -c init.defaultBranch=main init -q --bare $psBare
& git -c init.defaultBranch=main init -q $psSeed
[System.IO.File]::WriteAllText((Join-Path $psSeed '.gitignore'), "data/`n", $utf8)
# what older syncs left there and this one takes away
$null = New-Item -ItemType Directory -Path (Join-Path $psSeed 'docs') -Force
[System.IO.File]::WriteAllText((Join-Path $psSeed 'docs\testing-by-hand.md'), "old`n", $utf8)
& git -C $psSeed add .gitignore docs/testing-by-hand.md
& git -C $psSeed -c user.email=sync@example.invalid -c user.name=sync -c commit.gpgsign=false commit -q -m 'seed'
& git -C $psSeed push -q $psBare HEAD:main
# the sync's commit-tree runs in this repo: an identity, and no signing a
# developer's global config would ask a key for
$psEnv = @{ GIT_AUTHOR_NAME = 'sync'; GIT_AUTHOR_EMAIL = 'sync@example.invalid'; GIT_COMMITTER_NAME = 'sync'; GIT_COMMITTER_EMAIL = 'sync@example.invalid'; GIT_CONFIG_COUNT = '1'; GIT_CONFIG_KEY_0 = 'commit.gpgsign'; GIT_CONFIG_VALUE_0 = 'false' }
foreach ($psK in $psEnv.Keys) { Set-Item "Env:$psK" $psEnv[$psK] }
$psPwsh = if ($PSVersionTable.PSEdition -eq 'Core') { (Get-Process -Id $PID).Path } else { 'pwsh' }
$psSync = Join-Path (Join-Path $root 'tools') 'sync-public.ps1'
# each run says its process id first: the ref it works on is named by it,
# and another suite run in this tree has one of its own at the same time
# (no double quotes in it: Windows PowerShell drops them from an argument)
$psRun = "'pid ' + `$PID; & '$($psSync -replace "'", "''")' -Url '$($psBare -replace "'", "''")'"
try {
    try { $psSaid = @(& $psPwsh -NoProfile -Command $psRun | ForEach-Object { "$_" }) } catch { $psSaid = @("threw: $_") }
    try { $psAgain = @(& $psPwsh -NoProfile -Command $psRun | ForEach-Object { "$_" }) } catch { $psAgain = @("threw: $_") }
} finally { foreach ($psK in $psEnv.Keys) { Remove-Item "Env:$psK" -EA SilentlyContinue } }
& git clone -q $psBare $psPub
$psHead = @(& git -C $root ls-tree -r --name-only HEAD)
$psGot = @(& git -C $psPub ls-files)
$psWant = @($psHead | Where-Object { $_ -in 'install.ps1', 'Chat-Session-Agent-Mk5.ps1', 'README.md', 'CHANGELOG.md', 'LICENSE', 'docs/reply.html', 'docs/sw.js', 'docs/app.webmanifest', 'docs/hero.png', 'docs/skin-pack.md', 'docs/overlay-demo.md', 'SECURITY.md', 'CONTRIBUTING.md', '.github/workflows/build.yml' -or $_ -like 'src/*.ps1' -or $_ -like 'docs/demo-*' -or $_ -like 'docs/icon-*.png' -or $_ -like 'docs/guide-*.md' -or $_ -like '.github/ISSUE_TEMPLATE/*' -or ($_ -match '^(native|extension|device|skins|tests|tools)/' -and $_ -notmatch '(^|/)SPEC\.md$|-spec\.md$|^tests/.*\.md$') })
$psMissing = @($psWant | Where-Object { $_ -notin $psGot })
$psPrivate = @($psGot | Where-Object { $_ -match '(^|/)SPEC\.md$|-spec\.md$|^tests/.*\.md$' -or ($_ -like '.github/*' -and $_ -notlike '.github/ISSUE_TEMPLATE/*' -and $_ -ne '.github/workflows/build.yml') -or $_ -like '.vscode/*' -or $_ -in 'DEFERRED.md', 'FUTURE_WORK.md', 'TESTING.md', 'CLAUDE.md', 'docs/testing-by-hand.md' })
Check 'the public repo gets the installer, the loader, every src/ file, the reply page and its app files, the pictures, the guides, the skin-pack format, the demo manual, the READMEs, the community files and the whole source, keeps its .gitignore, and gets no by-hand steps (the ones it had go), test notes, spec, planning doc or workflow but build.yml' (
    -not $psMissing.Count -and $psWant.Count -gt 500 -and -not $psPrivate.Count -and $psGot -contains '.gitignore') "missing $($psMissing -join ', ') / private $($psPrivate -join ', ') / said $($psSaid -join ' / ')"
# the full changelog stays private: the public one is headings and first
# paragraphs, HEAD's newest version and the milestones build.js names, no
# bullet and no "Unreleased"
$psLogFull = (@(& git -C $root show HEAD:CHANGELOG.md) -join "`n")
$psLogPub = [System.IO.File]::ReadAllText((Join-Path $psPub 'CHANGELOG.md'), $utf8)
$psVerRx = '(?m)^## (\d+\.\d+\.\d+)'
$psVersFull = @([regex]::Matches($psLogFull, $psVerRx) | ForEach-Object { $_.Groups[1].Value })
$psVersPub = @([regex]::Matches($psLogPub, $psVerRx) | ForEach-Object { $_.Groups[1].Value })
$psMiles = @((& node -p "require(process.argv[1])._milestones.join()" (Join-Path $root 'extension/build.js')) -split ',')
$psVersWant = @($psVersFull | Where-Object { $_ -eq $psVersFull[0] -or $_ -in $psMiles })
Check 'the public changelog has the newest version''s heading and each milestone''s, and no bullet and nothing unreleased' (
    $psVersFull.Count -gt 100 -and $psMiles.Count -gt 5 -and ($psVersPub -join ',') -eq ($psVersWant -join ',') -and $psLogPub -notmatch '(?m)^\s*- ' -and $psLogPub -notmatch '(?m)^## Unreleased') "versions $($psVersPub.Count) of $($psVersFull.Count), $($psLogPub.Length) chars"
# every relative link left in a public .md names a public file
$psDead = @(foreach ($psMd in @($psGot | Where-Object { $_ -like '*.md' })) {
        $psDir = $psMd -replace '[^/]*$', ''
        $psText = [System.IO.File]::ReadAllText((Join-Path $psPub $psMd), $utf8)
        foreach ($psL in [regex]::Matches($psText, '\]\(([^)\s#]+)(#[^)\s]*)?\)')) {
            $psT = $psL.Groups[1].Value
            if ($psT -match '^[A-Za-z][A-Za-z0-9+.-]*:') { continue }
            $psParts = New-Object System.Collections.Generic.List[string]
            foreach ($psP in ($psDir + $psT) -split '/') {
                if ($psP -eq '..') { if ($psParts.Count) { $psParts.RemoveAt($psParts.Count - 1) } }
                elseif ($psP -ne '.' -and $psP -ne '') { $psParts.Add($psP) }
            }
            if (($psParts -join '/') -notin $psGot) { "${psMd}: $psT" }
        }
    })
Check 'no link in the public repo''s .md files names a file that stayed private' (-not $psDead.Count -and $psGot -contains 'README.md') "dead $($psDead -join ', ')"
$psSubject = @(& git -C $psPub log --format=%s)
$psPids = @(@($psSaid) + @($psAgain) | ForEach-Object { if ($_ -match '^pid (\d+)$') { $Matches[1] } })
$psLeft = @(foreach ($psId in $psPids) { & git -C $root for-each-ref --format='%(refname)' "refs/sync-public/$psId" })
Check 'one commit on the seed, a second run pushes nothing, and its ref is gone' (
    $psSubject.Count -eq 2 -and $psSubject[1] -eq 'seed' -and ($psAgain -join ' ') -match 'already current' -and $psPids.Count -eq 2 -and -not $psLeft.Count) "subjects $($psSubject -join ' | ') / again $($psAgain -join ' / ') / left $($psLeft -join ', ')"

# -Candidate: the same public files to the test repo's main (here a bare repo
# of the sandbox's own), no release; -NativeTree says the tree hash native/
# has there, which the Mac part's build.json must name. The refusals are tried
# with local paths only, so a broken guard could reach no real remote.
$pcBare = Join-Path $sb 'mac-test.git'
& git -c init.defaultBranch=main init -q --bare $pcBare
& git -C $psSeed push -q $pcBare HEAD:main
$prWas = $ErrorActionPreference
foreach ($psK in $psEnv.Keys) { Set-Item "Env:$psK" $psEnv[$psK] }
try {
    try { $pcSaid = @(& $psPwsh -NoProfile -File $psSync -Candidate -Url $pcBare | ForEach-Object { "$_" }) } catch { $pcSaid = @("threw: $_") }
    try { $pcTree = @(& $psPwsh -NoProfile -File $psSync -NativeTree -Url $pcBare | ForEach-Object { "$_" }) } catch { $pcTree = @("threw: $_") }
    $ErrorActionPreference = 'Continue'
    $pcNo = @(foreach ($pcArgs in @('-Candidate', '-Url', (Join-Path $sb 'no-such\cyberdeck-mk5.git')), @('-Candidate', '-Url', (Join-Path $sb 'no-such\Cyberdeck-MK5\')),
            @('-Candidate', '-Release', '-Url', (Join-Path $sb 'no-such\x.git')), @('-NativeTree', '-Candidate', '-Url', (Join-Path $sb 'no-such\x.git'))) {
            $pcErr = @(& $psPwsh -NoProfile -File $psSync @pcArgs 2>&1 | ForEach-Object { "$_" }) -join ' '
            "$LASTEXITCODE $pcErr"
        })
    $ErrorActionPreference = $prWas
} finally { $ErrorActionPreference = $prWas; foreach ($psK in $psEnv.Keys) { Remove-Item "Env:$psK" -EA SilentlyContinue } }
$pcNative = (@(& git -C $pcBare rev-parse main:native) -join '').Trim()
$pcOwn = (@(& git -C $root rev-parse HEAD:native) -join '').Trim()
Check '-Candidate pushes the public files to the given repo''s main, one commit, and says there is no release' (
    ($pcSaid -join ' ') -match "candidate on .*native/ $pcNative`: no release" -and (@(& git -C $pcBare log --format=%s main)).Count -eq 2 -and
    (@(& git -C $pcBare rev-parse 'main^{tree}') -join '') -eq (@(& git -C $psPub rev-parse 'HEAD^{tree}') -join '')) "said $($pcSaid -join ' / ')"
Check '-NativeTree prints the tree native/ has among the public files, not the private repo''s, and pushes nothing' (
    $pcTree.Count -eq 1 -and $pcTree[0] -eq $pcNative -and $pcNative -match '^[0-9a-f]{40}$' -and $pcNative -ne $pcOwn) "said $($pcTree -join ' / '), pushed $pcNative, own $pcOwn"
Check '-Candidate never takes the public repo, under any spelling, nor -Release; -NativeTree takes no other switch' (
    $pcNo.Count -eq 4 -and $pcNo[0] -match '^1 .*never to' -and $pcNo[1] -match '^1 .*never to' -and $pcNo[2] -match '^1 .*makes no release' -and $pcNo[3] -match '^1 .*pushes nothing') ($pcNo -join ' // ')

# -Ref: an older commit's files and title go public, not HEAD's. The script
# finds its repo from its own place, so a fixture repo of its own gets a copy
# of it: five commits, "v1.0.0 - first" to "v1.0.3 - fourth", then one that
# is no version. Three of them are wrong on purpose for the publish checks
# below: v1.0.2's loader still says 1.0.1, v1.0.3's CHANGELOG has no heading
# for it.
$prFix = Join-Path $sb 'ref-fixture'
$prGit = @('-c', 'user.email=sync@example.invalid', '-c', 'user.name=sync', '-c', 'commit.gpgsign=false')
function Set-PrTree([string]$Ver, [string]$Readme, [string]$LoaderVer = $Ver, [string]$Heading = "## $Ver - Title") {
    foreach ($d in 'src', 'extension') { $null = New-Item -ItemType Directory -Path (Join-Path $prFix $d) -Force }
    1..10 | ForEach-Object { [System.IO.File]::WriteAllText((Join-Path $prFix "src\s$_.ps1"), "# s$_`n", $utf8) }
    [System.IO.File]::WriteAllText((Join-Path $prFix 'Chat-Session-Agent-Mk5.ps1'), (('$script:ChatVersion = ''{0}''' + "`n") -f $LoaderVer), $utf8)
    [System.IO.File]::WriteAllText((Join-Path $prFix 'extension\package.json'), ('{"name":"fix","publisher":"x","version":"' + $Ver + '","description":"d"}' + "`n"), $utf8)
    [System.IO.File]::WriteAllText((Join-Path $prFix 'CHANGELOG.md'), "# Changelog`n`n$Heading`n`n- x`n", $utf8)
    [System.IO.File]::WriteAllText((Join-Path $prFix 'README.md'), "$Readme`n", $utf8)
}
function Save-PrCommit([string]$Msg) {
    & git -C $prFix add -A
    & git -C $prFix @prGit commit -q -m $Msg
    (& git -C $prFix rev-parse HEAD) | Select-Object -First 1
}
& git -c init.defaultBranch=main init -q $prFix
& git -C $prFix config core.autocrlf false
Set-PrTree '1.0.0' 'one'
$prC1 = Save-PrCommit 'v1.0.0 - first'
Set-PrTree '1.0.1' 'two'
$prC2 = Save-PrCommit 'v1.0.1 - second'
Set-PrTree '1.0.2' 'three' -LoaderVer '1.0.1'
$prC3 = Save-PrCommit 'v1.0.2 - third'
Set-PrTree '1.0.3' 'four' -Heading '## 1.0.2 - Old'
$prC4 = Save-PrCommit 'v1.0.3 - fourth'
Set-PrTree '1.0.3' 'five'
$prC5 = Save-PrCommit 'docs: later'
$null = New-Item -ItemType Directory -Path (Join-Path $prFix 'tools') -Force
Copy-Item -LiteralPath $psSync -Destination (Join-Path $prFix 'tools\sync-public.ps1')
# what the sync cuts the changelog with
foreach ($prJs in 'build.js', 'setup.js') { Copy-Item -LiteralPath (Join-Path $root "extension\$prJs") -Destination (Join-Path $prFix 'extension') }
$prSync = Join-Path $prFix 'tools\sync-public.ps1'
$prBare = Join-Path $sb 'ref-public.git'
& git -c init.defaultBranch=main init -q --bare $prBare
& git -C $psSeed push -q $prBare HEAD:main
$prWas = $ErrorActionPreference
foreach ($psK in $psEnv.Keys) { Set-Item "Env:$psK" $psEnv[$psK] }
try {
    try { $prRun1 = @(& $psPwsh -NoProfile -File $prSync -Url $prBare -Ref $prC1 | ForEach-Object { "$_" }) } catch { $prRun1 = @("threw: $_") }
    & git clone -q $prBare (Join-Path $sb 'ref-public-1')
    try { $prRun2 = @(& $psPwsh -NoProfile -File $prSync -Url $prBare -Ref $prC2 | ForEach-Object { "$_" }) } catch { $prRun2 = @("threw: $_") }
    & git clone -q $prBare (Join-Path $sb 'ref-public-2')
    # a ref that is no commit: it stops, pushing nothing (Continue, for the
    # stderr it is sent: 5.1 would take that for an error)
    $ErrorActionPreference = 'Continue'
    $null = @(& $psPwsh -NoProfile -File $prSync -Url $prBare -Ref nosuchref 2>$null)
    $prBadCode = $LASTEXITCODE
    $ErrorActionPreference = $prWas
} finally { $ErrorActionPreference = $prWas; foreach ($psK in $psEnv.Keys) { Remove-Item "Env:$psK" -EA SilentlyContinue } }
$prRead1 = [System.IO.File]::ReadAllText((Join-Path $sb 'ref-public-1\README.md'), $utf8).Trim()
$prRead2 = [System.IO.File]::ReadAllText((Join-Path $sb 'ref-public-2\README.md'), $utf8).Trim()
$prSubjects = @(& git -C (Join-Path $sb 'ref-public-2') log --format=%s)
$prBody = (@(& git -C (Join-Path $sb 'ref-public-1') log -1 --format=%b) -join ' ')
$prNow = @(& git -C $prBare log --format=%s main)
Check '-Ref exports that commit''s files, not HEAD''s: v1.0.0''s README, then v1.0.1''s, each with its own title and the short sha it came from' (
    $prRead1 -eq 'one' -and $prRead2 -eq 'two' -and $prSubjects.Count -eq 3 -and $prSubjects[0] -eq 'v1.0.1 - Second' -and $prSubjects[1] -eq 'v1.0.0 - First' -and
    $prBody -match ('from ' + $prC1.Substring(0, 7))) "run1 $($prRun1 -join ' / ') / run2 $($prRun2 -join ' / ') / read $prRead1 $prRead2 / subjects $($prSubjects -join ' | ') / body $prBody"
Check '-Ref that is no commit stops with an error and pushes nothing' ($prBadCode -ne 0 -and $prNow.Count -eq 3) "exit $prBadCode / log $($prNow -join ' | ')"

# -Vsix and its build stamp: the checks sync-public.ps1 runs on a VSIX before
# it releases it, and the panel it takes from inside it. Its functions are
# read out of the script, which cannot be dot-sourced, and dot-sourced each
# as a script block: when they were run as text, an antivirus deleted this
# file as Package's worktree checked it out, so the build's stamp read dirty.
# A copy written under data/ shows within seconds whether a new form of the
# file is kept.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$prAst = [System.Management.Automation.Language.Parser]::ParseFile($psSync, [ref]$null, [ref]$null)
foreach ($prF in @($prAst.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -in 'Read-VsixEntry', 'Assert-VsixStamp', 'Export-VsixBin' }, $true))) { . ([scriptblock]::Create($prF.Extent.Text)) }
function New-PrVsix([string]$Path, [string]$StampJson, [string]$Ver, [string]$ExeText) {
    Remove-Item -LiteralPath $Path -Force -EA SilentlyContinue
    $zf = [System.IO.Compression.ZipFile]::Open($Path, 'Create')
    try {
        $put = { param($n, $t) $en = $zf.CreateEntry($n); $w = New-Object System.IO.StreamWriter ($en.Open(), $utf8); $w.Write($t); $w.Dispose() }
        & $put 'extension/package.json' ('{"version":"' + $Ver + '"}')
        if ($StampJson) { & $put 'extension/payload/build.json' $StampJson }
        & $put "extension/payload/bin/$Ver/x86_64-pc-windows-msvc/chatq-overlay.exe" $ExeText
        & $put "extension/payload/bin/$Ver/x86_64-pc-windows-msvc/THIRD-PARTY-NOTICES.html" '<html>notices</html>'
    } finally { $zf.Dispose() }
}
function Get-PrThrow([scriptblock]$Block) { try { & $Block; $null } catch { $_.Exception.Message } }
function Get-PrStamp([string]$Ver, [string]$Commit, [string]$Dirty = 'false') { '{"version":"' + $Ver + '","commit":' + $(if ($Commit) { '"' + $Commit + '"' } else { 'null' }) + ',"dirty":' + $Dirty + ',"changed":0,"built":"2026-01-01T00:00:00Z"}' }
$prV = Join-Path $sb 'vsix'
$null = New-Item -ItemType Directory -Path $prV -Force
New-PrVsix (Join-Path $prV 'good.vsix') (Get-PrStamp '1.0.1' $prC2) '1.0.1' 'exe from the vsix'
New-PrVsix (Join-Path $prV 'dirty.vsix') (Get-PrStamp '1.0.1' $prC2 'true') '1.0.1' 'x'
New-PrVsix (Join-Path $prV 'nulldirty.vsix') (Get-PrStamp '1.0.1' $prC2 'null') '1.0.1' 'x'
New-PrVsix (Join-Path $prV 'nostamp.vsix') $null '1.0.1' 'x'
New-PrVsix (Join-Path $prV 'other.vsix') (Get-PrStamp '1.0.1' $prC1) '1.0.1' 'x'
$prOk = Get-PrThrow { Assert-VsixStamp (Join-Path $prV 'good.vsix') $prC2 }
$prNo = @{}
foreach ($prN in 'dirty', 'nulldirty', 'nostamp', 'other') { $prNo[$prN] = Get-PrThrow { Assert-VsixStamp (Join-Path $prV "$prN.vsix") $prC2 } }
Check 'a VSIX stamped clean and from -Ref''s commit is taken; a dirty or undated one, one with no stamp and one from another commit are refused' (
    -not $prOk -and $prNo['dirty'] -match 'clean tree' -and $prNo['nulldirty'] -match 'clean tree' -and $prNo['nostamp'] -match 'no build stamp' -and $prNo['other'] -match 'built from commit') "ok $prOk / $($prNo.Keys | ForEach-Object { "$_ : $($prNo[$_])" })"
$prPanel = Join-Path $prV 'panel'
$prPanelFiles = 'chatq-overlay.exe', 'THIRD-PARTY-NOTICES.html'
$prGot = Export-VsixBin (Join-Path $prV 'good.vsix') '1.0.1' $prPanel $prPanelFiles
$prNone = Export-VsixBin (Join-Path $prV 'good.vsix') '9.9.9' (Join-Path $prV 'panel-none') $prPanelFiles
Check 'the exe and notices come out of the VSIX itself, and none of another version''s' (
    $prGot -eq 2 -and [System.IO.File]::ReadAllText((Join-Path $prPanel 'chatq-overlay.exe'), $utf8) -eq 'exe from the vsix' -and (Test-Path -LiteralPath (Join-Path $prPanel 'THIRD-PARTY-NOTICES.html')) -and $prNone -eq 0) "got $prGot / none $prNone"

# The Mac part of a release (tools/publish.ps1): out of the VSIX with its
# build.json, and the zip a release carries checked before anything is pushed
$pmTree = 'b' * 40
$pmExe = New-Object byte[] 256
foreach ($pmW in @(@(0, 3405691582), @(4, 2), @(8, 16777223), @(16, 128), @(20, 32), @(28, 16777228), @(36, 160), @(40, 32))) {
    foreach ($pmI in 0..3) { $pmExe[$pmW[0] + $pmI] = [byte](([long]$pmW[1] -shr (24 - 8 * $pmI)) -band 255) }
}
$pmSha = ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($pmExe)) -replace '-').ToLowerInvariant()
function New-PmVsix([string]$Path, $Mac, [byte[]]$Exe) {
    Remove-Item -LiteralPath $Path -Force -EA SilentlyContinue
    $zf = [System.IO.Compression.ZipFile]::Open($Path, 'Create')
    try {
        $put = { param($n, [byte[]]$b) $s = $zf.CreateEntry($n).Open(); $s.Write($b, 0, $b.Length); $s.Dispose() }
        $stamp = [ordered]@{ version = '1.0.1'; commit = $prC2; dirty = $false }
        if ($Mac) { $stamp.mac = $Mac }
        & $put 'extension/payload/build.json' $utf8.GetBytes(($stamp | ConvertTo-Json))
        if ($Exe) {
            & $put 'extension/payload/bin/1.0.1/universal-apple-darwin/chatq-overlay' $Exe
            & $put 'extension/payload/bin/1.0.1/universal-apple-darwin/chatq-cli' $Exe
            & $put 'extension/payload/bin/1.0.1/universal-apple-darwin/THIRD-PARTY-NOTICES.html' $utf8.GetBytes('n')
        }
    } finally { $zf.Dispose() }
}
$pmMac = [ordered]@{ version = '1.0.1'; tree = $pmTree; sha256 = $pmSha; cliSha256 = $pmSha }
New-PmVsix (Join-Path $prV 'mac.vsix') $pmMac $pmExe
New-PmVsix (Join-Path $prV 'nomac.vsix') $null $null
New-PmVsix (Join-Path $prV 'noexe.vsix') $pmMac $null
$pm = & {
    . (Join-Path (Join-Path $root 'tools') 'publish.ps1')
    $r = @{}
    $dir = Join-Path $prV 'macout'
    $r.export = Export-VsixMac (Join-Path $prV 'mac.vsix') $dir
    $r.noMac = Export-VsixMac (Join-Path $prV 'nomac.vsix') (Join-Path $prV 'macout-none')
    $r.noExe = Export-VsixMac (Join-Path $prV 'noexe.vsix') (Join-Path $prV 'macout-noexe')
    $r.part = Test-MacPart $dir '1.0.1' $pmTree
    $r.ver = Test-MacPart $dir '1.0.2' $pmTree
    $r.tree = Test-MacPart $dir '1.0.1' ('c' * 40)
    $r.noTree = Test-MacPart $dir '1.0.1' $null
    $dl = Join-Path $prV 'dl'
    $null = New-Item -ItemType Directory -Path $dl -Force
    $zip = Join-Path $dl 'chatq-overlay-1.0.1-universal-apple-darwin.zip'
    $r.noZip = Test-MacAsset $dl '1.0.1' $pmTree (Join-Path $prV 'un')
    Compress-Archive -Path (Join-Path $dir '*') -DestinationPath $zip
    $r.noSum = Test-MacAsset $dl '1.0.1' $pmTree (Join-Path $prV 'un')
    [IO.File]::WriteAllText((Join-Path $dl 'SHA256SUMS'), "$((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant())  chatq-overlay-1.0.1-universal-apple-darwin.zip`n")
    $r.asset = Test-MacAsset $dl '1.0.1' $pmTree (Join-Path $prV 'un')
    $r.assetTree = Test-MacAsset $dl '1.0.1' ('c' * 40) (Join-Path $prV 'un')
    # a changed exe under its old build.json, then one slice alone
    $pmOne = [byte[]]$pmExe.Clone(); $pmOne[7] = 1
    [IO.File]::WriteAllBytes((Join-Path $dir 'chatq-overlay'), $pmOne)
    $r.sha = Test-MacPart $dir '1.0.1' $pmTree
    [IO.File]::WriteAllText((Join-Path $dir 'build.json'), ('{"version":"1.0.1","tree":"' + $pmTree + '","sha256":"' + (Get-FileHash -LiteralPath (Join-Path $dir 'chatq-overlay') -Algorithm SHA256).Hash.ToLowerInvariant() + '","cliSha256":"' + $pmSha + '"}'))
    $r.slice = Test-MacPart $dir '1.0.1' $pmTree
    # the console program changed under its own hash
    [IO.File]::WriteAllBytes((Join-Path $dir 'chatq-overlay'), $pmExe)
    [IO.File]::WriteAllText((Join-Path $dir 'build.json'), ('{"version":"1.0.1","tree":"' + $pmTree + '","sha256":"' + $pmSha + '","cliSha256":"' + $pmSha + '"}'))
    [IO.File]::WriteAllBytes((Join-Path $dir 'chatq-cli'), $pmOne)
    $r.cli = Test-MacPart $dir '1.0.1' $pmTree
    $r.needsNew = Test-NeedsMac $root 'HEAD'
    $r.needsOld = Test-NeedsMac $prFix $prC1
    $r.native = Get-NativeTree $root 'HEAD'
    $r
}
Check 'the Mac part comes out of the VSIX with its build.json; a VSIX with none, or a stamp naming one it does not hold, gives none' (
    -not $pm.export -and -not $pm.part -and $pm.noMac -match 'no Mac part' -and $pm.noExe -match 'holds no chatq-overlay') "export '$($pm.export)' part '$($pm.part)' / '$($pm.noMac)' / '$($pm.noExe)'"
Check 'a Mac part of another version, another native/ (or none to compare), a changed exe or one slice alone is refused' (
    $pm.cli -match "chatq-cli's sha256" -and $pm.ver -match 'version 1.0.1, not 1.0.2' -and $pm.tree -match 'was built from native/' -and $pm.noTree -match 'was built from native/' -and $pm.sha -match 'sha256' -and $pm.slice -match 'not universal') "$($pm.ver) / $($pm.tree) / $($pm.noTree) / $($pm.sha) / $($pm.slice)"
Check 'a release''s files are taken only with the Mac zip, listed in SHA256SUMS, built from the native/ released' (
    $pm.noZip -match 'has no chatq-overlay-1.0.1-universal' -and $pm.noSum -match 'SHA256SUMS' -and -not $pm.asset -and $pm.assetTree -match 'was built from native/') "$($pm.noZip) / $($pm.noSum) / '$($pm.asset)' / $($pm.assetTree)"
Check 'a commit whose build.js knows the Mac needs the Mac part, an older one does not; Get-NativeTree says the public tree' (
    $pm.needsNew -eq $true -and $pm.needsOld -eq $false -and $pm.native -eq $pcNative) "new $($pm.needsNew) old $($pm.needsOld) tree $($pm.native)"

# tools/publish.ps1's checks, dot-sourced (it then does nothing): what it
# refuses before anything is tagged or pushed. No network: the Marketplace is
# only read from text a test gives it.
$prPub = Join-Path (Join-Path $root 'tools') 'publish.ps1'
& git -C $prFix @prGit tag v1.0.0 $prC1
& git -C $prFix @prGit tag -a v1.0.1 -m v1.0.1 $prC2
$prR = & {
    . $prPub
    $r = @{}
    $r.stampGood = Read-VsixStamp (Join-Path $prV 'good.vsix')
    $r.stampNone = Read-VsixStamp (Join-Path $prV 'nostamp.vsix')
    $r.okStamp = Test-PublishStamp $r.stampGood '1.0.1'
    $r.noStamp = Test-PublishStamp $null '1.0.1'
    $r.dirty = Test-PublishStamp (Read-VsixStamp (Join-Path $prV 'dirty.vsix')) '1.0.1'
    $r.nullDirty = Test-PublishStamp (Read-VsixStamp (Join-Path $prV 'nulldirty.vsix')) '1.0.1'
    $r.wrongVer = Test-PublishStamp $r.stampGood '1.0.2'
    $r.noCommit = Test-PublishStamp ('{"version":"1.0.1","commit":null,"dirty":false}' | ConvertFrom-Json) '1.0.1'
    $r.okCommit = Test-VersionCommit $prFix $prC2 '1.0.1'
    $r.okOlder = Test-VersionCommit $prFix $prC1 '1.0.0'
    $r.badSubject = Test-VersionCommit $prFix $prC1 '1.0.1'
    $r.notVersion = Test-VersionCommit $prFix $prC5 '1.0.3'
    $r.badLoader = Test-VersionCommit $prFix $prC3 '1.0.2'
    $r.badChangelog = Test-VersionCommit $prFix $prC4 '1.0.3'
    $r.noCommitHere = Test-VersionCommit $prFix ('0' * 40) '1.0.1'
    $r.mk = Read-MarketplaceVersions "npm warn exec The following package was not found`n{`"versions`":[{`"version`":`"1.3.6`"},{`"version`":`"1.3.8`"}]}"
    $r.mkEmpty = Read-MarketplaceVersions '{"versions":[]}'
    $r.mkBad = Read-MarketplaceVersions 'ERROR: not found'
    $r.mkNoList = Read-MarketplaceVersions '{"name":"x"}'
    $r.styleA = Get-TagStyle $prFix
    & git -C $prFix @prGit tag v1.0.2 $prC3
    $r.styleL = Get-TagStyle $prFix
    $r.loader = Get-LoaderVersionText "x`n`$script:ChatVersion = '3.4.5'`n"
    $r.loaderIndented = Get-LoaderVersionText "  `$script:ChatVersion = '3.4.5'"
    $r
}
Check 'publish: a stamp that is missing, dirty, undated (dirty null), of another version or with no commit is refused; a clean one of the version is taken' (
    $prR.stampGood.commit -eq $prC2 -and $null -eq $prR.stampNone -and -not $prR.okStamp -and $prR.noStamp -match 'no build stamp' -and $prR.dirty -match 'clean tree' -and
    $prR.nullDirty -match 'clean tree' -and $prR.wrongVer -match 'version 1.0.1, not 1.0.2' -and $prR.noCommit -match 'no commit') "ok '$($prR.okStamp)' / none '$($prR.noStamp)' / dirty '$($prR.dirty)' / null '$($prR.nullDirty)' / ver '$($prR.wrongVer)' / commit '$($prR.noCommit)'"
Check 'publish: a commit is the version''s only if its subject starts "v<v> - " and its loader, package.json and CHANGELOG heading all say <v>' (
    -not $prR.okCommit -and -not $prR.okOlder -and $prR.badSubject -match 'not a ''v1.0.1 - '' commit' -and $prR.notVersion -match 'not a ''v1.0.3 - '' commit' -and
    $prR.badLoader -match 'Chat-Session-Agent-Mk5.ps1 .* says version 1.0.1, not 1.0.2' -and $prR.badChangelog -match 'no ''## 1.0.3'' heading' -and $prR.noCommitHere -match 'not in this repo') "ok '$($prR.okCommit)' '$($prR.okOlder)' / subject '$($prR.badSubject)' / later '$($prR.notVersion)' / loader '$($prR.badLoader)' / changelog '$($prR.badChangelog)' / none '$($prR.noCommitHere)'"
Check 'publish: the Marketplace''s versions are read from vsce''s JSON past npx''s noise; text that is no list reads as none' (
    (@($prR.mk) -join ',') -eq '1.3.6,1.3.8' -and $null -ne $prR.mkEmpty -and @($prR.mkEmpty).Count -eq 0 -and $null -eq $prR.mkBad -and $null -eq $prR.mkNoList) "mk $(@($prR.mk) -join ',') / empty '$($prR.mkEmpty)' / bad '$($prR.mkBad)' / nolist '$($prR.mkNoList)'"
Check 'publish: a tag is made as the newest one is (annotated, then lightweight), and the loader''s version is read as install-local.ps1 reads it' (
    $prR.styleA -eq 'annotated' -and $prR.styleL -eq 'lightweight' -and $prR.loader -eq '3.4.5' -and $null -eq $prR.loaderIndented) "$($prR.styleA) / $($prR.styleL) / $($prR.loader) / $($prR.loaderIndented)"
