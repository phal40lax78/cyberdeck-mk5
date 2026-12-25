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
#    and CHANGELOG.md all say <v>. HEAD may be later than that commit.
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
# checks are what tests/sections/public-split.ps1 calls. This file is ASCII,
# for the reason tests/run-tests.ps1 gives.

$script:PubName = 'Chat-Session-Agent-Mk5'
$script:PubExtId = 'redaechan.chat-session-agent-mk5'
$script:PubManageUrl = 'https://marketplace.visualstudio.com/manage/publishers/redaechan'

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
Write-Host "publish: $version, $vsix, built from $short"

# 2. the Marketplace
$market = Confirm-Marketplace $version $vsix
if ($market -eq 'quit') { exit 1 }

# 3. the tag
Publish-Tag $repo $version $commit

# 4. the public repo and its release
$pwsh = Join-Path $repo 'data\pwsh\pwsh.exe'
if (-not (Test-Path -LiteralPath $pwsh)) { $pwsh = 'pwsh' }
if (-not (Get-Command $pwsh -ErrorAction SilentlyContinue)) { throw 'PowerShell 7 (pwsh) is not installed - tag pushed, public release not made' }
& $pwsh -NoProfile -File (Join-Path $repo 'tools\sync-public.ps1') -Release -Ref $commit -Vsix $vsix
exit $LASTEXITCODE
