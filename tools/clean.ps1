# The Clean task: gives back the disk the builds fill.
#
#     powershell -NoProfile -ExecutionPolicy Bypass -File tools/clean.ps1
#
# 1. cargo clean on native/, native/overlay/ and native/brain/ (each its own
#    workspace): the target/ folders keep every past build and grow to tens
#    of GB.
# 2. data/package/tree, the detached worktree Package builds HEAD in, is
#    removed through git (then worktree prune); data/package/target, the
#    Head cargo target, and data/try, the Try build's VSIX and payload, go,
#    as does data/live/real-watch-a-build, the chatqd and overlay cargo
#    targets tests/live/real-watch-a.ps1 builds once per version.
# 3. bin/<x.y.z> keeps two versions, the working tree's (the loader's) and
#    HEAD's (extension/package.json there), plus bin/current; any other is
#    deleted, and a folder in use is kept with its reason.
# 4. dist/ keeps only HEAD's VSIX, the Marketplace upload; a .vsix left in
#    extension/ goes.
#
# The next build starts from scratch. Nothing else under data/ is touched: it
# holds config and skins. This file is ASCII, for the reason
# tests/run-tests.ps1 gives.
$ErrorActionPreference = 'Continue'   # a native command's stderr must not throw (5.1); each exit code is read
$repo = Split-Path -Parent $PSScriptRoot
$name = 'Chat-Session-Agent-Mk5'

function Remove-Folder([string]$Path, [string]$Label) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    try {
        Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop
        "removed $Label"
    } catch {
        "kept ${Label}: $($_.Exception.Message)"
    }
}

# 1. the three cargo workspaces
foreach ($m in 'native\Cargo.toml', 'native\overlay\Cargo.toml', 'native\brain\Cargo.toml') {
    cargo clean --manifest-path (Join-Path $repo $m)
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

# 2. the Package build's worktree and target, and the Try build's folder
$tree = Join-Path $repo 'data\package\tree'
if (Test-Path -LiteralPath $tree) {
    git -C $repo worktree remove --force 'data/package/tree'
    if ($LASTEXITCODE) { "kept data\package\tree: git worktree remove failed ($LASTEXITCODE)" }
}
git -C $repo worktree prune
Remove-Folder (Join-Path $repo 'data\package\target') 'data\package\target'
Remove-Folder (Join-Path $repo 'data\try') 'data\try'
Remove-Folder (Join-Path $repo 'data\live\real-watch-a-build') 'data\live\real-watch-a-build'

# 3. bin/: the working tree's version and HEAD's stay
$keep = @()
$loader = Join-Path $repo "$name.ps1"
$text = [IO.File]::ReadAllText($loader, [Text.Encoding]::GetEncoding(28591))   # as install-local.ps1's Get-LoaderVersion reads it
$m = [regex]::Match($text, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
if ($m.Success) { $keep += $m.Groups[1].Value }
$headJson = git -C $repo show 'HEAD:extension/package.json'
$headV = $null
if (-not $LASTEXITCODE) { $headV = ($headJson -join "`n" | ConvertFrom-Json).version }
if ($headV) { $keep += $headV }
if (-not $keep.Count) { "no version found (loader, HEAD) - bin\ and dist\ left alone"; exit 1 }
"keeping versions: $($keep -join ', ') (working tree, HEAD)"

Get-ChildItem (Join-Path $repo 'bin') -Directory -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.Name -eq 'current') { "kept bin\current: the version-stable chatqd.exe copy, one path for the firewall rule"; return }
    if ($_.Name -notmatch '^\d+\.\d+\.\d+$' -or $keep -contains $_.Name) { return }
    Remove-Folder $_.FullName "bin\$($_.Name)"
}

# 4. dist/ keeps HEAD's VSIX only; extension/ keeps none
if ($headV) {
    Get-ChildItem (Join-Path $repo 'dist') -Filter *.vsix -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne "$name-$headV.vsix" } | ForEach-Object {
        Remove-Item -LiteralPath $_.FullName -Force
        "removed dist\$($_.Name)"
    }
}
Get-ChildItem (Join-Path $repo 'extension') -Filter *.vsix -ErrorAction SilentlyContinue | ForEach-Object {
    Remove-Item -LiteralPath $_.FullName -Force
    "removed extension\$($_.Name)"
}
exit 0
