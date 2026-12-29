# Publishes the version HEAD's extension/package.json names: the VSIX the
# Package task built (dist/Chat-Session-Agent-Mk5-<v>.vsix), checked against
# the commit it was built from, goes to the Marketplace, then the
# commit is tagged v<v> and pushed, and the public repo's GitHub release is
# made (tools/sync-public.ps1 -Release).
#
#     powershell -NoProfile -ExecutionPolicy Bypass -File tools/publish.ps1
#
# 1. The VSIX's build stamp (extension/payload/build.json, written by
#    extension/build.js) must say the version, a clean tree, and a commit
#    whose subject starts "v<v> - " and whose loader, extension/package.json
#    and CHANGELOG.md all say <v>. HEAD may be later than that commit. And
#    the VSIX must carry the Mac's exe, built from that commit's public
#    native/ (the stamp's mac, Export-VsixMac, Test-MacPart): without it
#    nothing is published.
# 2. The Marketplace is asked (vsce show) whether it lists <v>. If not,
#    vsce publish --azure-credential uploads it, signed in as the account
#    az login last signed in.
#    If that fails, the VSIX is shown in Explorer and the manage
#    page opened for the upload by hand (no token), and Enter asks again.
#    "s" skips the Marketplace: the GitHub release then carries the only
#    copy of <v>, and the run goes on.
# 3. Tag v<v> at the stamp's commit, made as the newest existing tag was
#    (lightweight or annotated), pushed to origin. A tag already there must
#    point at that commit. publish.yml runs on the push where Actions run.
#    No y/N before it: the Marketplace upload above is the step that cannot
#    be taken back, and a "no" here only left GitHub a version behind.
# 4. tools/sync-public.ps1 -Release -Ref <commit> -Vsix <vsix> in PowerShell
#    7 (data/pwsh/pwsh.exe, else pwsh), its exit code this script's. Where
#    publish.yml already made the private repo's release, that release is
#    copied and the stamped VSIX is not used: the stamp check in 1. then
#    guards the Marketplace upload only.
#
# Run with the file's functions only (dot-sourced), it does nothing: the
# checks are what tests/sections/public-split.ps1 calls, and the Mac's
# functions are what tools/pack.ps1, tools/sync-public.ps1 and
# .github/workflows/publish.yml take from here. This file is ASCII, for the
# reason tests/run-tests.ps1 gives.

$script:PubName = 'Chat-Session-Agent-Mk5'
$script:PubExtId = 'redaechan.chat-session-agent-mk5'
$script:PubManageUrl = 'https://marketplace.visualstudio.com/manage/publishers/redaechan'
# where the Mac's exe is built (.github/workflows/build.yml, artifact mac-exe):
# the public throwaway repo tools/sync-public.ps1 -Candidate pushes to
$script:PubMacRepo = 'phal40lax78/cyberdeck-mk5-mac-test'
$script:PubMacTarget = 'universal-apple-darwin'
$script:PubMacFiles = 'chatq-overlay', 'chatq-cli', 'THIRD-PARTY-NOTICES.html'

# git's stdout as one string, or $null when it fails. Continue: Windows
# PowerShell 5.1 turns a native command's redirected stderr into an error
# under Stop, even for a warning.
function Invoke-GitText([string]$Repo, [string[]]$GitArgs) {
    $ErrorActionPreference = 'Continue'
    $out = & git -C $Repo @GitArgs 2>&1
    if ($LASTEXITCODE) { return $null }
    (@($out | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] }) -join "`n")
}

# as install-local.ps1's Get-LoaderVersion reads it
function Get-LoaderVersionText([string]$Text) {
    $m = [regex]::Match($Text, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
    if ($m.Success) { $m.Groups[1].Value } else { $null }
}

function Get-PackageVersionText([string]$Json) {
    try { ($Json | ConvertFrom-Json).version } catch { $null }
}

# the VSIX's build stamp, $null when it has none or it does not read
function Read-VsixStamp([string]$Vsix) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($Vsix)
    try {
        $e = $z.GetEntry('extension/payload/build.json')
        if (-not $e) { return $null }
        $r = New-Object IO.StreamReader ($e.Open(), (New-Object Text.UTF8Encoding $false))
        try { $text = $r.ReadToEnd() } finally { $r.Dispose() }
    } finally { $z.Dispose() }
    try { $text.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null }
}

# $null when the stamp says a clean build of $Version from a commit, else why not
function Test-PublishStamp($Stamp, [string]$Version) {
    if (-not $Stamp) { return 'the VSIX has no build stamp (extension/payload/build.json) - run Package again' }
    if ($Stamp.dirty -isnot [bool] -or $Stamp.dirty) { return "the VSIX was not built from a clean tree (its stamp says dirty: $($Stamp.dirty)) - commit, then run Package again" }
    if ($Stamp.version -ne $Version) { return "the VSIX's stamp says version $($Stamp.version), not $Version" }
    if ("$($Stamp.commit)" -notmatch '^[0-9a-f]{40}$') { return "the VSIX's stamp has no commit ($($Stamp.commit))" }
    $null
}

# $null when $Commit is the commit that made $Version: its subject starts
# "v<v> - " and its loader, extension/package.json and CHANGELOG.md say <v>
function Test-VersionCommit([string]$Repo, [string]$Commit, [string]$Version) {
    $subject = Invoke-GitText $Repo @('log', '-1', '--format=%s', $Commit)
    if ($null -eq $subject) { return "commit $Commit is not in this repo" }
    if (-not $subject.StartsWith("v$Version - ", [StringComparison]::Ordinal)) { return "commit $Commit is '$subject', not a 'v$Version - ' commit" }
    $loader = Invoke-GitText $Repo @('show', "${Commit}:$($script:PubName).ps1")
    $inLoader = Get-LoaderVersionText "$loader"
    if ($inLoader -ne $Version) { return "$($script:PubName).ps1 at $Commit says version $inLoader, not $Version" }
    $inPackage = Get-PackageVersionText (Invoke-GitText $Repo @('show', "${Commit}:extension/package.json"))
    if ($inPackage -ne $Version) { return "extension/package.json at $Commit says version $inPackage, not $Version" }
    # "## 1.3.8 - Title", with the changelog's own dash
    $log = Invoke-GitText $Repo @('show', "${Commit}:CHANGELOG.md")
    if ("$log" -notmatch "(?m)^## $([regex]::Escape($Version))\s") { return "CHANGELOG.md at $Commit has no '## $Version' heading" }
    $null
}

# the versions vsce show lists, from its JSON (npx may print before it);
# $null when it is not JSON with a versions list
function Read-MarketplaceVersions([string]$Text) {
    $i = $Text.IndexOf('{')
    if ($i -lt 0) { return $null }
    try { $o = $Text.Substring($i) | ConvertFrom-Json } catch { return $null }
    if (-not $o.PSObject.Properties['versions']) { return $null }
    , @($o.versions | ForEach-Object { $_.version })
}

# @{ Failed = $true } when the Marketplace could not be asked, else its versions
function Get-MarketplaceVersions {
    $ErrorActionPreference = 'Continue'
    $out = & npx.cmd --yes '@vscode/vsce@3' show $script:PubExtId --json 2>&1
    $code = $LASTEXITCODE
    $text = (@($out | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] }) -join "`n")
    $list = if ($code) { $null } else { Read-MarketplaceVersions $text }
    if ($null -eq $list) { return @{ Failed = $true; Versions = @() } }
    @{ Failed = $false; Versions = @($list) }
}

# az on this run's PATH: vsce --azure-credential asks the Azure CLI for the
# token. A PC with none gets it from winget; a terminal opened before an
# install has no az on PATH, so its install folder is added here. A new
# install is signed out, so that run still ends in the hand upload
function Install-AzureCli {
    if (Get-Command az -ErrorAction SilentlyContinue) { return }
    $bin = Join-Path $env:ProgramFiles 'Microsoft SDKs\Azure\CLI2\wbin'
    if (-not (Test-Path -LiteralPath (Join-Path $bin 'az.cmd')) -and (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host 'Marketplace: the Azure CLI (az) is not installed - installing it with winget'
        & winget install -e --id Microsoft.AzureCLI --accept-source-agreements --accept-package-agreements --disable-interactivity | Out-Host
    }
    if (Test-Path -LiteralPath (Join-Path $bin 'az.cmd')) { $env:PATH = "$bin;$env:PATH" }
}

# $true when vsce published $Vsix. --azure-credential takes az login's
# token: the account that owns the publisher, so no PAT and no member to add
function Publish-Marketplace([string]$Vsix) {
    $ErrorActionPreference = 'Continue'
    Install-AzureCli
    & npx.cmd --yes '@vscode/vsce@3' publish --azure-credential --packagePath $Vsix | Out-Host
    -not $LASTEXITCODE
}

# 'published' when vsce published $Version, 'listed' when the Marketplace
# has it, 'skipped' when asked to go on without it, 'quit'
function Confirm-Marketplace([string]$Version, [string]$Vsix) {
    $m = Get-MarketplaceVersions
    if (-not $m.Failed -and $m.Versions -contains $Version) {
        Write-Host "Marketplace already lists $Version"
        return 'listed'
    }
    if ($m.Failed) { Write-Host 'Marketplace: could not be asked (no network?) - counted as not listed' -ForegroundColor Yellow }
    Write-Host "Marketplace: publishing $Version (vsce publish --azure-credential)"
    if (Publish-Marketplace $Vsix) {
        Write-Host "Marketplace: published $Version"
        return 'published'
    }
    Write-Host "Marketplace: vsce publish failed - sign in with 'az login --tenant <the Default Directory's ID> --allow-no-subscriptions' for next time; upload by hand now" -ForegroundColor Yellow
    Start-Process explorer.exe "/select,`"$Vsix`""
    Start-Process $script:PubManageUrl
    while ($true) {
        $a = (Read-Host 'Upload it on the manage page, then Enter. s = skip the Marketplace, q = quit').Trim()
        if ($a -ieq 'q') { return 'quit' }
        if ($a -ieq 's') {
            Write-Host "Marketplace skipped: only the GitHub release carries $Version" -ForegroundColor Yellow
            return 'skipped'
        }
        $m = Get-MarketplaceVersions
        if ($m.Failed) { Write-Host 'Marketplace: could not be asked (no network?) - counted as not listed' -ForegroundColor Yellow }
        elseif ($m.Versions -contains $Version) { Write-Host "Marketplace lists $Version"; return 'listed' }
        else { Write-Host "Marketplace does not list $Version yet - it may still be verifying" }
    }
}

# 'annotated' when the newest existing v* tag is an annotated one, else 'lightweight'
function Get-TagStyle([string]$Repo) {
    $names = Invoke-GitText $Repo @('tag', '-l', 'v*', '--sort=-v:refname')
    if (-not $names) { return 'lightweight' }
    $newest = @($names -split "`n")[0].Trim()
    if ((Invoke-GitText $Repo @('cat-file', '-t', $newest)) -eq 'tag') { 'annotated' } else { 'lightweight' }
}

# the commit a tag on origin points at, $null when origin has none
function Get-RemoteTagCommit([string]$Repo, [string]$Tag) {
    $out = Invoke-GitText $Repo @('ls-remote', 'origin', "refs/tags/$Tag", "refs/tags/$Tag^{}")
    if ($null -eq $out) { throw 'origin cannot be reached - nothing tagged' }
    $plain = $null
    $peeled = $null
    foreach ($line in @($out -split "`n")) {
        if ($line -match '^([0-9a-f]{40})\s+refs/tags/\S+\^\{\}$') { $peeled = $Matches[1] }
        elseif ($line -match '^([0-9a-f]{40})\s+refs/tags/') { $plain = $Matches[1] }
    }
    if ($peeled) { $peeled } else { $plain }
}

# tag $Version at $Commit here and on origin; one already there must be at $Commit
function Publish-Tag([string]$Repo, [string]$Version, [string]$Commit) {
    $tag = "v$Version"
    $here = Invoke-GitText $Repo @('rev-parse', '-q', '--verify', "refs/tags/$tag^{commit}")
    if ($here -and $here.Trim() -ne $Commit) { throw "tag $tag is at $($here.Trim()), not $Commit - nothing tagged" }
    $there = Get-RemoteTagCommit $Repo $tag
    if ($there -and $there -ne $Commit) { throw "tag $tag on origin is at $there, not $Commit - nothing tagged" }
    if (-not $here) {
        $tagArgs = @('tag')
        if ((Get-TagStyle $Repo) -eq 'annotated') { $tagArgs += @('-a', '-m', $tag) }
        $made = Invoke-GitText $Repo ($tagArgs + @($tag, $Commit))
        if ($null -eq $made) { throw "git tag $tag failed" }
        Write-Host "tagged $tag"
    }
    if ($there) { Write-Host "$tag is already on origin"; return }
    $pushed = Invoke-GitText $Repo @('push', 'origin', $tag)
    if ($null -eq $pushed) { throw "git push origin $tag failed" }
    Write-Host "pushed $tag"
}

# ---- the Mac's part --------------------------------------------------------

# A universal Mach-O with an arm64 and an x86_64 slice, each inside the file
# (extension/build.js isUniversalMac): big-endian cafebabe, the count, then
# 20 bytes a slice, its cpu type first
function Test-UniversalMac([byte[]]$Bytes) {
    $at = { param($i) [long]$Bytes[$i] * 16777216 + [long]$Bytes[$i + 1] * 65536 + [long]$Bytes[$i + 2] * 256 + $Bytes[$i + 3] }
    if ($Bytes.Length -lt 48 -or (& $at 0) -ne 3405691582) { return $false }
    $n = & $at 4
    if ($n -lt 2 -or $n -gt 8 -or $Bytes.Length -lt 8 + 20 * $n) { return $false }
    $cpus = @()
    for ($i = 0; $i -lt $n; $i++) {
        if ((& $at (16 + 20 * $i)) + (& $at (20 + 20 * $i)) -gt $Bytes.Length) { return $false }
        $cpus += & $at (8 + 20 * $i)
    }
    [bool]($cpus -contains 16777228 -and $cpus -contains 16777223)
}

# $null when $Dir holds the artifact mac-exe of $Version built from the
# native/ whose tree hash is $Tree, else why not
function Test-MacPart([string]$Dir, [string]$Version, [string]$Tree) {
    foreach ($f in @($script:PubMacFiles) + 'build.json') {
        if (-not (Test-Path -LiteralPath (Join-Path $Dir $f) -PathType Leaf)) { return "the Mac part has no $f" }
    }
    try { $said = [IO.File]::ReadAllText((Join-Path $Dir 'build.json')).TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { return "the Mac part's build.json does not read: $($_.Exception.Message)" }
    if ($said.version -ne $Version) { return "the Mac exe is version $($said.version), not $Version" }
    if (-not $Tree -or $said.tree -cne $Tree) { return "the Mac exe was built from native/ $($said.tree), not $Tree" }
    # each of the two programs by its own hash in build.json
    foreach ($p in @{ File = 'chatq-overlay'; Key = 'sha256'; What = 'the Mac exe' }, @{ File = 'chatq-cli'; Key = 'cliSha256'; What = "the Mac's chatq-cli" }) {
        $bytes = [IO.File]::ReadAllBytes((Join-Path $Dir $p.File))
        $sha = ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($bytes)) -replace '-').ToLowerInvariant()
        if ($said.($p.Key) -cne $sha) { return "$($p.What)'s sha256 is $sha, not the $($said.($p.Key)) its build.json says" }
        if (-not (Test-UniversalMac $bytes)) { return "$($p.What) is not universal: it needs an arm64 and an x86_64 slice" }
    }
    $null
}

# The Mac part out of the VSIX itself into $Dir, its build.json written from
# the stamp's mac (extension/build.js stageMac): $null, or why there is none
function Export-VsixMac([string]$Vsix, [string]$Dir) {
    $stamp = Read-VsixStamp $Vsix
    if (-not $stamp -or -not $stamp.mac) { return "$Vsix holds no Mac part" }
    $null = New-Item -ItemType Directory -Path $Dir -Force
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($Vsix)
    try {
        foreach ($name in $script:PubMacFiles) {
            $e = $z.GetEntry("extension/payload/bin/$($stamp.mac.version)/$($script:PubMacTarget)/$name")
            if (-not $e) { return "$Vsix's stamp names a Mac exe, but it holds no $name" }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $Dir $name), $true)
        }
    } finally { $z.Dispose() }
    [IO.File]::WriteAllText((Join-Path $Dir 'build.json'), (($stamp.mac | ConvertTo-Json -Compress) + "`n"))
    $null
}

# $null when $Dl, a release's files, has the Mac's zip, listed in SHA256SUMS
# with its own hash, holding $Version built from $Tree; else why not. $Work: a
# folder to unpack it in
function Test-MacAsset([string]$Dl, [string]$Version, [string]$Tree, [string]$Work) {
    $zip = "chatq-overlay-$Version-$($script:PubMacTarget).zip"
    $at = Join-Path $Dl $zip
    if (-not (Test-Path -LiteralPath $at)) { return "the release has no $zip" }
    $sums = Join-Path $Dl 'SHA256SUMS'
    $hash = (Get-FileHash -LiteralPath $at -Algorithm SHA256).Hash
    if (-not (Test-Path -LiteralPath $sums) -or [IO.File]::ReadAllText($sums) -notmatch "(?im)^$hash [ *]$([regex]::Escape($zip))\r?$") { return "SHA256SUMS does not list $zip as it is" }
    if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
    Expand-Archive -LiteralPath $at -DestinationPath $Work
    Test-MacPart $Work $Version $Tree
}

# whether $Commit is from after the package got a Mac part, so that its
# release must have one
function Test-NeedsMac([string]$Repo, [string]$Commit) {
    "$(Invoke-GitText $Repo @('show', "${Commit}:extension/build.js"))".Contains($script:PubMacTarget)
}

# PowerShell 7 as sync-public.ps1 needs it: the checkout's own, else pwsh
function Get-PubPwsh([string]$Repo) {
    $own = Join-Path $Repo 'data\pwsh\pwsh.exe'
    if (Test-Path -LiteralPath $own) { return $own }
    if (Get-Command pwsh -ErrorAction SilentlyContinue) { return 'pwsh' }
    $null
}

# the tree hash native/ has among $Ref's public files, which is what the
# runner builds from: the private files under it are not there. $null when it
# cannot be said
function Get-NativeTree([string]$Repo, [string]$Ref) {
    $ErrorActionPreference = 'Continue'
    $pwsh = Get-PubPwsh $Repo
    if (-not $pwsh) { return $null }
    $out = @(& $pwsh -NoProfile -File (Join-Path $Repo 'tools\sync-public.ps1') -NativeTree -Ref $Ref)
    if ($LASTEXITCODE) { return $null }
    $last = "$($out | Select-Object -Last 1)".Trim()
    if ($last -cmatch '^[0-9a-f]{40}$') { $last } else { $null }
}

# The artifact mac-exe of the newest green build.yml run in the test repo
# whose native/ is $Tree, downloaded into a new folder of its own under $Dir
# and checked (Test-MacPart): @{ Exe = <path> } or @{ Why = <why none> }.
# Nothing is downloaded from a run of another native/.
function Get-MacPart([string]$Version, [string]$Tree, [string]$Dir) {
    $ErrorActionPreference = 'Continue'
    $repo = $script:PubMacRepo
    if (-not $Tree) { return @{ Why = 'the public native/ tree of this commit could not be said (PowerShell 7 and node are needed)' } }
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { return @{ Why = 'gh is not installed' } }
    # what was pushed to its main alone: anyone may open a pull request there,
    # whose run uses the workflow file, and so the artifact, of its author
    $json = @(& gh run list -R $repo --workflow build.yml --status success --event push --branch main --limit 10 --json 'databaseId,headSha,event,headBranch') -join "`n"
    if ($LASTEXITCODE) { return @{ Why = "gh cannot list the runs of $repo" } }
    try { $runs = @($json | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object { $_.event -ceq 'push' -and $_.headBranch -ceq 'main' }) } catch { return @{ Why = "gh's list of $repo's runs does not read" } }
    $why = "no green run of $repo built native/ $Tree - tools/sync-public.ps1 -Candidate, then wait for it"
    foreach ($run in $runs) {
        # read here, not by --jq: 5.1 and pwsh 7 pass its quotes differently
        $top = @(& gh api "repos/$repo/git/trees/$($run.headSha)") -join "`n"
        if ($LASTEXITCODE) { continue }
        try { $built = "$((($top | ConvertFrom-Json).tree | Where-Object { $_.path -ceq 'native' }).sha)" } catch { continue }
        if ($built -cne $Tree) { continue }
        $to = Join-Path $Dir "$($run.databaseId)"
        if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
        $null = New-Item -ItemType Directory -Path $to -Force
        & gh run download "$($run.databaseId)" -R $repo -n mac-exe -D $to | Out-Null
        if ($LASTEXITCODE) { $why = "run $($run.databaseId) of $repo has no artifact mac-exe to download"; continue }
        $bad = Test-MacPart $to $Version $Tree
        if (-not $bad) { return @{ Exe = (Join-Path $to 'chatq-overlay') } }
        $why = "run $($run.databaseId) of ${repo}: $bad"
    }
    @{ Why = $why }
}

# dot-sourced: the functions only
if ($MyInvocation.InvocationName -eq '.') { return }

$ErrorActionPreference = 'Stop'
trap { [Console]::Error.WriteLine("publish: $($_.Exception.Message)"); exit 1 }

$repo = Split-Path -Parent $PSScriptRoot

# 1. what is to be published, and that the VSIX is it
$version = Get-PackageVersionText (Invoke-GitText $repo @('show', 'HEAD:extension/package.json'))
if (-not $version) { throw 'no version in HEAD:extension/package.json' }
$vsix = Join-Path $repo "dist\$($script:PubName)-$version.vsix"
if (-not (Test-Path -LiteralPath $vsix)) { throw "$vsix is missing - run Package first" }
$stamp = Read-VsixStamp $vsix
$why = Test-PublishStamp $stamp $version
if (-not $why) { $why = Test-VersionCommit $repo $stamp.commit $version }
if ($why) { throw $why }
$commit = $stamp.commit
$short = (Invoke-GitText $repo @('rev-parse', '--short', $commit)).Trim()
# the Mac's part, before the Marketplace upload, which cannot be taken back
if (Test-NeedsMac $repo $commit) {
    $macDir = Join-Path $repo "data\publish\mac-$PID"
    try {
        $why = Export-VsixMac $vsix $macDir
        if (-not $why) { $why = Test-MacPart $macDir $version (Get-NativeTree $repo $commit) }
    } finally { Remove-Item -LiteralPath $macDir -Recurse -Force -EA SilentlyContinue }
    if ($why) { throw "$why - nothing published. Sync a candidate (tools/sync-public.ps1 -Candidate), wait for its run, then run Package again" }
}
Write-Host "publish: $version, $vsix, built from $short"

# 2. the Marketplace
$market = Confirm-Marketplace $version $vsix
if ($market -eq 'quit') { exit 1 }

# 3. the tag
Publish-Tag $repo $version $commit

# 4. the public repo and its release
$pwsh = Get-PubPwsh $repo
if (-not $pwsh) { throw 'PowerShell 7 (pwsh) is not installed - tag pushed, public release not made' }
& $pwsh -NoProfile -File (Join-Path $repo 'tools\sync-public.ps1') -Release -Ref $commit -Vsix $vsix
exit $LASTEXITCODE
