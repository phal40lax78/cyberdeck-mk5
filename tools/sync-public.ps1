# Copies the public files of a commit (HEAD unless -Ref) to
# phal40lax78/cyberdeck-mk5:
# the installer and what it downloads (the loader and src/), the phone's
# reply page (with its service worker, manifest and icons), the README's pictures, the guides the README's large sections
# live in (docs/guide-*.md) and the skin-pack format, which the app
# and the README send people to, in
# docs/ (GitHub Pages serves that repo's docs/, so this is what updates the
# phone page), the READMEs, changelog and licence. Also:
#   - SECURITY.md, CONTRIBUTING.md and .github/ISSUE_TEMPLATE/: what a
#     stranger on the public repo looks for (how to report a vulnerability
#     or a bug, and that a pull request there is not merged as it is);
#   - .github/workflows/build.yml, which builds the exes there, for signing;
#   - the source, whole folders ($roots below): native/, extension/, device/,
#     skins/, tests/ and tools/, so that anyone can build the exe and
#     the extension from it.
# The planning and working docs stay here: FUTURE_WORK.md, DEFERRED.md,
# TESTING.md, CLAUDE.md, docs/testing-by-hand.md, every spec
# (docs/*-spec.md, SPEC.md in any folder), the tests' own notes
# (tests/**/*.md) and the full changelog. So do the other files of
# .github/workflows/: publish.yml releases from this repo, and a tag there
# would start it.
#
#     pwsh -NoProfile -File tools/sync-public.ps1 [-Release] [-Ref <commit>] [-Vsix <path>] [-Url <repo>]
#     pwsh -NoProfile -File tools/sync-public.ps1 -Candidate [-Ref <commit>]
#     pwsh -NoProfile -File tools/sync-public.ps1 -NativeTree [-Ref <commit>]
#
# -Candidate pushes the same public files to the main of the public throwaway
# repo cyberdeck-mk5-mac-test (or -Url, never the public repo), where
# build.yml builds the Mac's exe (the artifact mac-exe), and makes no
# release. -NativeTree pushes and fetches nothing: it prints the tree hash
# native/ has among the public files, which is what the artifact's build.json
# names (the private files under native/ are not in it).
#
# The commit's files, never the working tree's: what is public is what was
# committed. Pushes with this PC's own git credentials, so no token is
# stored anywhere. No clone and no checkout: the public repo's main is
# fetched into refs/public/main here, the new tree is built in a scratch
# index from objects this repo already has, and the commit is pushed
# straight from here. The public repo keeps its own .gitignore. src/ and
# docs/ are mirrored whole, as the source folders are, so a file removed
# here, or made private, is removed there; the files at the root only gain
# and update.
#
# The changelog goes there cut short, as the Marketplace gets it: the newest
# version and the milestones, each its heading and the paragraph right under
# it, without the bullets or "Unreleased" (publicChangelog and MILESTONES in
# extension/build.js, so this needs node). The full one stays here. So
# -Version releases an older version only while it is a milestone.
#
# A link in a public .md file to a file that stays private is made plain
# text there, so the public README has no dead link. A file that looks like
# it holds a key stops the run before anything is pushed; the made-up keys the
# tests are written with are listed by hash ($fakeKeys below).
#
# -Release then makes the commit's version's GitHub release on the public
# repo, its tag on the public commit of that version, and sets the public
# repo's description to extension/package.json's and its website to the
# Marketplace page. gh signs in as you. The release is the private repo's,
# its files copied, where publish.yml made one (the VSIX, the exe's zip and
# SHA256SUMS); else it is made here the same way from the VSIX the Package
# task built (-Vsix, else dist/Chat-Session-Agent-Mk5-<v>.vsix), the exe
# and its notices taken from inside it, and the Mac's with its build.json. Its notes are always the version's
# section of the short changelog, never the private release's. Where publish.yml made a release, the release carries CI's
# build, not -Vsix, though -Vsix is still checked (a tag push starts CI, so
# that is the case once Actions run again). That VSIX must carry a build
# stamp (extension/payload/build.json) that says it was built clean from
# -Ref's commit, else the run
# stops - before anything is pushed. With no release and no VSIX it stops,
# saying so, before anything is pushed. So does a release without the Mac's
# zip, or with one built from another native/ than the one being released, or
# of another version (Test-MacAsset in tools/publish.ps1): only a commit from
# before the package had a Mac part is released without one. A release already
# there is left alone. -Version <x.y.z> releases an older version instead,
# one the public log has a "v<x.y.z> - " commit for; give that version's
# commit as -Ref too, for its files, notes and VSIX. The Publish task
# (tools/publish.ps1) is what runs this, after its own checks and the tag.
#
# -Url syncs into another repo (tests/sections/public-split.ps1 gives it a
# bare repo of the sandbox's own), through a ref of its own that is
# deleted after.

#Requires -Version 7
# PowerShell 7 only, by hand as by the Publish task, so both run the
# same: 5.1 passes native arguments differently (see the message file below)
param(
    [switch]$Release,
    [switch]$Candidate,
    [switch]$NativeTree,
    [string]$Version,
    [string]$Ref = 'HEAD',
    [string]$Vsix,
    [string]$Url = 'https://github.com/phal40lax78/cyberdeck-mk5.git'
)
$ErrorActionPreference = 'Stop'
$dev = Split-Path -Parent $PSScriptRoot
$privateRepo = 'phal40lax78/cyberdeck-mk5-dev'
$publicRepo = 'phal40lax78/cyberdeck-mk5'
if ($NativeTree -and ($Release -or $Candidate)) { throw '-NativeTree pushes nothing: it takes -Ref alone' }
if ($Candidate) {
    if ($Release) { throw '-Candidate makes no release' }
    $testUrl = 'https://github.com/phal40lax78/cyberdeck-mk5-mac-test.git'
    if (-not $PSBoundParameters.ContainsKey('Url')) { $Url = $testUrl }
    # the test repo, or a bare repo on this disk by its full path (the tests'):
    # no other address, and no remote's name, which may be any repo
    if ($Url -cne $testUrl -and -not ([IO.Path]::IsPathRooted($Url) -and (Test-Path -LiteralPath (Join-Path $Url 'HEAD') -PathType Leaf))) { throw "-Candidate goes to the test repo, never to $Url" }
}
$isPublic = $Url -match "[/:]$([regex]::Escape($publicRepo))(\.git)?$"
if ($Release -and -not $isPublic) { throw "-Release is for $publicRepo, not $Url" }
if ($Version -and -not $Release) { throw '-Version takes -Release' }
if ($Vsix -and -not $Release) { throw '-Vsix takes -Release' }
# PowerShell names are not case-sensitive: $Ref is the commit asked for, so
# the public repo's ref here is $pubRef
$pubRef = if ($isPublic) { 'refs/public/main' } else { "refs/sync-public/$PID" }
# what a key looks like: GitHub, AWS, Google, Anthropic, Slack, a PEM (its
# header with a body after it: the header alone is every key's, and no key)
$keyPattern = 'ghp_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|sk-ant-[A-Za-z0-9_-]{20,}|xox[abp]-[A-Za-z0-9-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----(\s|\\[rn])*(Proc-Type|[A-Za-z0-9+/=]{20,})'
$utf8 = New-Object System.Text.UTF8Encoding $false
# the made-up keys in the tests, each as the start of its SHA-256: a new one
# stops the sync until it has been looked at and added here
$fakeKeys = @(
    '878d57ef7b79270e', '03aafb028d538b06', '457643f44d19aed8', 'ee161209ca60bdaf',
    '6675cd0c365d2c7d', '3d282aa02642dc88', '53a407767c9f9b13', 'dc983026fd00bc2e')
function Get-KeyHash([string]$Text) {
    $h = [Security.Cryptography.SHA256]::HashData($utf8.GetBytes($Text))
    [Convert]::ToHexString($h).Substring(0, 16).ToLowerInvariant()
}

function Invoke-Git { $o = git -C $dev @args; if ($LASTEXITCODE) { throw "git $args failed ($LASTEXITCODE)" }; $o }
function Invoke-Gh { $o = gh @args; if ($LASTEXITCODE) { throw "gh $args failed ($LASTEXITCODE)" }; $o }

Add-Type -AssemblyName System.IO.Compression.FileSystem

# a text entry of a VSIX (a zip), or $null when it has none
function Read-VsixEntry([string]$Path, [string]$Name) {
    $z = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        $e = $z.GetEntry($Name)
        if (-not $e) { return $null }
        $r = New-Object IO.StreamReader ($e.Open(), $utf8)
        try { $r.ReadToEnd() } finally { $r.Dispose() }
    } finally { $z.Dispose() }
}

# the VSIX is only the one built clean from this commit when its own build
# stamp (extension/payload/build.json, written by extension/build.js) says
# so: a stale or hand-edited dist/ file is refused before it is released
function Assert-VsixStamp([string]$Path, [string]$Sha) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "$Path does not exist - the Package task makes it" }
    $text = Read-VsixEntry $Path 'extension/payload/build.json'
    $stamp = if ($text) { try { $text.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null } } else { $null }
    if (-not $stamp) { throw "$Path has no build stamp (extension/payload/build.json) - build it again with the Package task" }
    if ($stamp.dirty -isnot [bool] -or $stamp.dirty) { throw "$Path was not built from a clean tree (its stamp says dirty: $($stamp.dirty))" }
    if ($stamp.commit -ne $Sha) { throw "$Path was built from commit $($stamp.commit), not $Sha" }
}

# files of bin/ as the VSIX carries them (the bytes that were tested and
# installed, not a copy of bin/ that may differ), into $Dir; how many of
# $Names were found
function Export-VsixBin([string]$Path, [string]$Ver, [string]$Dir, [string[]]$Names) {
    $got = 0
    $z = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        foreach ($name in $Names) {
            $e = $z.GetEntry("extension/payload/bin/$Ver/x86_64-pc-windows-msvc/$name")
            if (-not $e) { continue }
            $null = New-Item -ItemType Directory -Path $Dir -Force
            [IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $Dir $name), $true)
            $got++
        }
    } finally { $z.Dispose() }
    $got
}

$refSha = Invoke-Git rev-parse --verify "$Ref^{commit}"
# a VSIX named on the command line is checked before anything is pushed
if ($Vsix) { Assert-VsixStamp $Vsix $refSha }

# a link's target, from the .md file it is in, as a path from the repo's
# root; $null for one that leaves the repo
function Resolve-PublicLink([string]$From, [string]$Target) {
    $parts = New-Object System.Collections.Generic.List[string]
    foreach ($p in (($From -replace '[^/]*$', '') + $Target) -split '/') {
        if ($p -eq '..') { if (-not $parts.Count) { return $null }; $parts.RemoveAt($parts.Count - 1) }
        elseif ($p -ne '.' -and $p -ne '') { $parts.Add($p) }
    }
    $parts -join '/'
}

$work = Join-Path $dev "data/sync-public/$PID"
try {
    # --no-prune: with fetch.prune set, git (2.56) prunes the refspec's own
    # destination when fetching from a URL, and when that ref was already
    # current it is left deleted, "up to date", exit 0
    if (-not $NativeTree) { Invoke-Git fetch -q --no-prune $Url "+main:$pubRef" | Out-Null }
    $paths = @('.gitattributes', 'CHANGELOG.md', 'Chat-Session-Agent-Mk5.ps1', 'LICENSE', 'README.md', 'install.ps1',
        'SECURITY.md', 'CONTRIBUTING.md', '.github/ISSUE_TEMPLATE/*', '.github/workflows/build.yml',
        'docs/.nojekyll', 'docs/reply.html', 'docs/sw.js', 'docs/app.webmanifest', 'docs/hero.png', 'docs/icon-*.png', 'docs/demo-*',
        'docs/skin-pack.md', 'docs/overlay-demo.md', 'docs/guide-*.md', 'src/*.ps1')
    # the source: every file under these, at any depth, but the specs and
    # the tests' notes
    $roots = 'native', 'extension', 'device', 'skins', 'tests', 'tools'
    $private = '(^|/)SPEC\.md$|-spec\.md$|^tests/.*\.md$'
    # "<mode> blob <sha>`t<path>" for each of the commit's files those name;
    # ls-tree takes no wildcards, so the whole tree is matched here. -like's *
    # also matches "/", so a path counts for a pattern only when both have
    # the same number of "/"-separated parts: 'src/*.ps1' takes no src/a/b.ps1
    $blobs = [ordered]@{}
    foreach ($line in @(Invoke-Git ls-tree -r $refSha)) {
        if ($line -notmatch '^(\d+) blob ([0-9a-f]+)\t(.+)$') { continue }
        $m = $Matches
        $p = $m[3]
        $depth = @($p -split '/').Count
        if ($p -match $private) { continue }
        if ($roots -contains ($p -split '/')[0]) { $blobs[$p] = @($m[1], $m[2]); continue }
        if (@($paths | Where-Object { $p -like $_ -and @($_ -split '/').Count -eq $depth }).Count) { $blobs[$p] = @($m[1], $m[2]) }
    }
    $files = @($blobs.Keys)
    $src = @($files | Where-Object { $_ -like 'src/*' }).Count
    # an empty src/ would break every new install: this once went out
    if ($src -lt 3) { throw "only $src src/*.ps1 found in $Ref - nothing pushed" }

    # the files themselves, through a zip in data/: read from disk, not
    # git's output, which the console's code page decodes. The whole commit:
    # the public files' names alone are longer than a command line may be
    $null = New-Item -ItemType Directory -Path $work -Force
    $zip = Join-Path $work 'public.zip'
    Invoke-Git archive --format=zip -o $zip $refSha | Out-Null
    $ProgressPreference = 'SilentlyContinue'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, (Join-Path $work 'tree'))
    # the short changelog in the full one's place, before any file is read
    if ($files -contains 'CHANGELOG.md' -and -not $NativeTree) {
        $logPath = Join-Path $work 'tree/CHANGELOG.md'
        node (Join-Path $dev 'extension/build.js') --public-changelog $logPath $logPath
        if ($LASTEXITCODE) { throw "the public changelog was not made ($LASTEXITCODE) - nothing pushed" }
    }
    $linkRx = New-Object regex '(?<!!)\[((?:!\[[^\]]*\]\([^)]*\)|[^\[\]])*)\]\(([^)\s#]*)(#[^)\s]*)?\)'
    $public = New-Object 'System.Collections.Generic.HashSet[string]' (,[string[]]$files)
    foreach ($f in $files) {
        if ($f -match '\.(png|jpg|ico|ttf)$') { continue }
        # -NativeTree: the links still resolve against every public file
        if ($NativeTree -and $f -notlike 'native/*') { continue }
        $path = Join-Path $work "tree/$f"
        $text = [IO.File]::ReadAllText($path, $utf8)
        foreach ($k in [regex]::Matches($text, $keyPattern)) {
            $h = Get-KeyHash $k.Value
            if ($fakeKeys -notcontains $h) { throw "$f holds what looks like a key (hash $h) - nothing pushed" }
        }
        if ($f -notlike '*.md') { continue }
        $plain = $linkRx.Replace($text, {
                param($l)
                $target = $l.Groups[2].Value
                if (-not $target -or $target -match '^[A-Za-z][A-Za-z0-9+.-]*:') { return $l.Value }
                if ($public.Contains([string](Resolve-PublicLink $f $target))) { return $l.Value }
                $l.Groups[1].Value
            })
        if ($plain -cne $text -or $f -eq 'CHANGELOG.md') {
            [IO.File]::WriteAllText($path, $plain, $utf8)
            $blobs[$f] = @($blobs[$f][0], (Invoke-Git hash-object -w "--path=$f" -- $path))
        }
    }

    # native/ is wholly the commit's public files, so its tree is the same
    # over an empty index as over the public repo's main
    $put = if ($NativeTree) { @($files | Where-Object { $_ -like 'native/*' }) } else { $files }
    $index = Join-Path (Invoke-Git rev-parse --absolute-git-dir) "public-sync-$PID.index"
    $env:GIT_INDEX_FILE = $index
    try {
        if ($NativeTree) { Invoke-Git read-tree --empty | Out-Null }
        else {
            Invoke-Git read-tree $pubRef | Out-Null
            # -f: the scratch index holds the public tree, which differs from HEAD
            # and the working tree whenever a sync is due, and rm refuses that
            Invoke-Git rm -r -q -f --cached --ignore-unmatch docs 'src/*.ps1' @roots | Out-Null
        }
        # a hundred to a call: one git for each file took minutes
        for ($i = 0; $i -lt $put.Count; $i += 100) {
            $a = @(foreach ($f in $put[$i..([Math]::Min($i + 99, $put.Count - 1))]) { '--cacheinfo'; "$($blobs[$f][0]),$($blobs[$f][1]),$f" })
            Invoke-Git update-index --add @a | Out-Null
        }
        $tree = Invoke-Git write-tree
    } finally {
        Remove-Item Env:GIT_INDEX_FILE
        Remove-Item -LiteralPath $index -Force -EA SilentlyContinue
    }
    if ($NativeTree) {
        Invoke-Git rev-parse --verify "${tree}:native"
        return
    }

    # the public log's shape: "vX.Y.Z - Title", then where it came from
    $subject = Invoke-Git log -1 --format=%s $refSha
    $sha = Invoke-Git rev-parse --short $refSha
    $ver = if ($subject -match '^v(\d+\.\d+\.\d+)') { $Matches[1] } else { $null }
    # The release's files are gathered and checked before anything is pushed:
    # pushed first, a release refused would leave install.ps1's users on a
    # version with nothing to download
    if ($Release) {
        . (Join-Path $PSScriptRoot 'publish.ps1')
        $relVer = if ($Version) { $Version } else { $ver }
        $there = $false
        if ($relVer) {
            $tag = "v$relVer"
            $ErrorActionPreference = 'Continue'
            $null = gh release view $tag -R $publicRepo --json tagName 2>$null
            $there = -not $LASTEXITCODE
            $null = gh release view $tag -R $privateRepo --json tagName 2>$null
            $up = -not $LASTEXITCODE
            $ErrorActionPreference = 'Stop'
        }
        if ($relVer -and -not $there) {
            $needsMac = Test-NeedsMac $dev $refSha
            $dl = Join-Path $work $tag
            $notes = Join-Path $work 'notes.md'
            $log = [IO.File]::ReadAllText((Join-Path $work 'tree/CHANGELOG.md'), $utf8)
            $m = [regex]::Match($log, "(?ms)^## $([regex]::Escape($relVer)) \S+ ([^\r\n]+)\r?\n(.*?)(?=^## |\z)")
            if (-not $m.Success) { throw "CHANGELOG.md has no '## $relVer' section" }
            $relTitle = "$tag - $($m.Groups[1].Value.Trim())"
            [IO.File]::WriteAllText($notes, $m.Groups[2].Value.Trim(), $utf8)
            if ($up) {
                Invoke-Gh release download $tag -R $privateRepo -D $dl | Out-Null
            } else {
                # no CI release (publish.yml never ran, or failed): the
                # files uploaded by hand, packed as publish.yml packs them
                $vsixPath = if ($Vsix) { $Vsix } else { Join-Path $dev "dist/Chat-Session-Agent-Mk5-$relVer.vsix" }
                if (-not (Test-Path -LiteralPath $vsixPath)) { throw "no release $tag in $privateRepo, and no $vsixPath (the Package task makes it) - no release made" }
                if (-not $Vsix) { Assert-VsixStamp $vsixPath $refSha }
                $inVer = (Read-VsixEntry $vsixPath 'extension/package.json' | ConvertFrom-Json).version
                if ($inVer -ne $relVer) { throw "$vsixPath holds version $inVer, not $relVer" }
                $null = New-Item -ItemType Directory -Path $dl
                Copy-Item -LiteralPath $vsixPath -Destination (Join-Path $dl "chat-session-agent-mk5-$relVer.vsix")
                $bin = Join-Path $work 'bin'
                $names = 'chatq-overlay.exe', 'THIRD-PARTY-NOTICES.html'
                if ((Export-VsixBin $vsixPath $relVer $bin $names) -eq $names.Count) {
                    Compress-Archive -LiteralPath @($names | ForEach-Object { Join-Path $bin $_ }) -DestinationPath (Join-Path $dl "chatq-overlay-$relVer-x86_64-pc-windows-msvc.zip")
                } else { "no chatq-overlay.exe with its notices in $vsixPath - the release has no zip of it" }
                if ($needsMac) {
                    $macBin = Join-Path $work 'macbin'
                    $why = Export-VsixMac $vsixPath $macBin
                    if ($why) { throw "$why - no release made, nothing pushed" }
                    Compress-Archive -LiteralPath @(@($script:PubMacFiles) + 'build.json' | ForEach-Object { Join-Path $macBin $_ }) -DestinationPath (Join-Path $dl "chatq-overlay-$relVer-$($script:PubMacTarget).zip")
                }
                $sums = Get-ChildItem -LiteralPath $dl -File | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)" }
                [IO.File]::WriteAllText((Join-Path $dl 'SHA256SUMS'), ($sums -join "`n") + "`n", $utf8)
            }
            if ($needsMac) {
                $why = Test-MacAsset $dl $relVer (Invoke-Git rev-parse --verify "${tree}:native") (Join-Path $work 'mac')
                if ($why) { throw "$why - no release made, nothing pushed" }
            }
        }
    }
    if ($tree -eq (Invoke-Git rev-parse "$pubRef^{tree}")) {
        'public repo already current'
    } else {
        Invoke-Git diff --stat $pubRef $tree
        $title = $subject -replace '^(v\d+\.\d+\.\d+ - )(feat|fix|chore|docs|refactor|perf|test)(\([^)]*\))?: ', '$1'
        if ($title -match '^(v\d+\.\d+\.\d+ - )(.)(.*)$') { $title = $Matches[1] + $Matches[2].ToUpper() + $Matches[3] }
        # the message from a file, not -m: Windows PowerShell 5.1 passes a native
        # argument's inner double quotes unescaped, so a title with "quotes" split
        # into two arguments there (pwsh 7 escapes them)
        $msgPath = Join-Path $work 'message.txt'
        [IO.File]::WriteAllText($msgPath, "$title`n`nThe public files of $(if ($ver) { $ver } else { $sha }), from $sha in the private repo.`nWhat changed is in CHANGELOG.md.`n", $utf8)
        $commit = Invoke-Git commit-tree $tree -p $pubRef -F $msgPath
        Invoke-Git push -q $Url "${commit}:refs/heads/main" | Out-Null
        Invoke-Git update-ref $pubRef $commit | Out-Null
        "pushed: $title"
    }
    $publicMain = Invoke-Git rev-parse $pubRef
    if ($Candidate) { "candidate on $Url, native/ $(Invoke-Git rev-parse "${tree}:native"): no release" }

    if ($Release) {
        # the About box: package.json's description, the Marketplace as the
        # website (the Pages site has no page at its root, only reply.html)
        Invoke-Git archive --format=zip -o (Join-Path $work 'pkg.zip') $refSha extension/package.json | Out-Null
        Expand-Archive -LiteralPath (Join-Path $work 'pkg.zip') -DestinationPath (Join-Path $work 'pkg')
        $pkg = [IO.File]::ReadAllText((Join-Path $work 'pkg/extension/package.json'), $utf8) | ConvertFrom-Json
        $site = "https://marketplace.visualstudio.com/items?itemName=$($pkg.publisher).$($pkg.name)"
        $about = Invoke-Gh repo view $publicRepo --json 'description,homepageUrl' | ConvertFrom-Json
        if ($about.description -cne $pkg.description -or $about.homepageUrl -ne $site) {
            Invoke-Gh repo edit $publicRepo --description $pkg.description --homepage $site | Out-Null
            'public repo description and website set'
        }
        $target = if (-not $Version) { $publicMain } else {
            Invoke-Git log $pubRef -1 --format=%H --grep "^v$([regex]::Escape($Version)) - "
        }
        if (-not $relVer) { "$Ref ($sha) is not a version commit - no release made" }
        elseif (-not $target) { throw "the public log has no 'v$Version - ' commit to tag" }
        elseif ($there) { "$tag is already released on $publicRepo" }
        else {
            Invoke-Gh release create $tag -R $publicRepo --target $target --title $relTitle --notes-file $notes @((Get-ChildItem -LiteralPath $dl -File).FullName) | Out-Null
            "released $tag on $publicRepo$(if (-not $up) { ', from the files uploaded by hand' })"
        }
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -EA SilentlyContinue
    if (-not $isPublic) { git -C $dev update-ref -d $pubRef 2>$null }
}
