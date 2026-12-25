<#
Headless stand-ins for TESTING.md's by-hand steps that need a real build
toolchain, VS Code's code CLI, a git remote, GitHub, a Marketplace, a signed-in
desktop or a real model: the Try/Package/Publish runs (S67, S68), the one-line
installer (S31), uninstall in one step (S66), the autostart switches (S23.13,
S33), the skin pack zips, the Brain on its mock and the Gemini eval (S61), the
no-staged-exe start (S64) and the release pipeline (S32.7).

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-build.ps1 [-Only try-package-publish.4] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-build.ps1

What runs: every real script of the steps is the repo's own file, run for real,
in a scratch repo (a copy of tools/, extension/ and a stub loader, committed in
git, under data/live/real-build/<scenario>/) or in a sandbox copy of the tool
(New-RealSandbox), and what they call out to is a stand-in found first on PATH
or behind a seam:
  npx.cmd   -> fake vsce: runs the real extension/build.js (the stamp, the
               stage of the exe), zips the package; "show" answers a file
  cargo.cmd -> records, makes the panel-only exe; code.cmd -> a fake VS Code
               CLI that records --install-extension and writes extensions.json
               in the sandbox's home; gh.cmd -> a fake GitHub (releases are
               marker files); git's "origin" and the public repo are local bare
               repos (the public URL is redirected by url.<bare>.insteadOf and
               GIT_ALLOW_PROTOCOL=file, and the resolved URL is checked first)
  exes      -> a stub x64 exe compiled with csc (chatq-overlay --version, the
               chatqd "version" word), so the real stage.ps1 and build.js take
               it as a build
  Read-Host / Start-Process (publish.ps1) are functions of a wrapper script
  that runs the real file, so no browser and no Explorer starts.
  $PROFILE is set to a sandbox path for every run that writes or reads it
  (chatinstall, chatuninstall, the extension's uninstall), so the user's real
  profile is never touched; the user's data/, config and ~/.claude never are.
The extension's uninstall, uninstall hook and autostart commands are the real
extension.js (and uninstall.js) loaded in node under a stubbed vscode, running
the real PowerShell through setup._runPs.

Nothing real is run, -Real included: -Real only changes a HAND line (it names
the real call). No real claude, codex, gh, ntfy, Join, marketplace, push, VS
Code window or sign-in. The exit code is the number of FAIL lines.

Stays by hand (HAND lines, per scenario): a real cargo build and vsce pack,
code --install-extension on the real VS Code and what --force does to a lower
version's folder, the Marketplace login and upload, a real GitHub release and
push, a real VS Code start (uninstall hook, extension host restart, a second
window), the Win32 pickers and balloons, a sign-out and sign-in, a billed
Gemini or Claude call, a real llama-server.
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:BR = Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'live') 'real-build'
$script:BuildPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$script:BuildNode = $null
$script:BuildHostIsCore = ($PSVersionTable.PSVersion.Major -ge 6)
# under pwsh 7 the Windows PowerShell children inherit its PSModulePath and cannot always
# load their own modules (Get-FileHash in native\stage.ps1, Microsoft.PowerShell.Security):
# give every child Windows PowerShell's own default, from here on
if ($script:BuildHostIsCore) {
    [Environment]::SetEnvironmentVariable('PSModulePath', (@((Join-Path $env:USERPROFILE 'Documents\WindowsPowerShell\Modules'), (Join-Path $env:ProgramFiles 'WindowsPowerShell\Modules'), (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\Modules')) -join ';'), 'Process')
}

# --- small helpers ---------------------------------------------------------------

function Get-BuildNode {
    if (-not $script:BuildNode) {
        $c = Get-Command node -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        $script:BuildNode = if ($c) { $c.Source } else { '' }
    }
    return $script:BuildNode
}

function Get-BuildPwsh {
    # PowerShell 7: the repo's data/pwsh/pwsh.exe, else pwsh on PATH, else ''
    $p = Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'pwsh') 'pwsh.exe'
    if (Test-Path -LiteralPath $p) { return $p }
    $c = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { return $c.Source }
    return ''
}

function Write-BuildFile([string]$Path, [string]$Text, [switch]$Bom) {
    $d = Split-Path -Parent $Path
    if ($d -and -not (Test-Path -LiteralPath $d)) { $null = New-Item -ItemType Directory -Path $d -Force }
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding ([bool]$Bom)))
}

function Read-BuildFile([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    return [System.IO.File]::ReadAllText($Path)
}

function Get-BuildShort([string]$s, [int]$n = 160) {
    $s = ($s -replace '\s+', ' ').Trim()
    if ($s.Length -gt $n) { return $s.Substring(0, $n) + '...' }
    return $s
}

function Invoke-BuildGit {
    # git in a repo: stdout lines (Continue: 5.1 turns stderr into an error under Stop); throws on a non-zero exit
    param([string]$Repo, [Parameter(ValueFromRemainingArguments)][string[]]$GitArgs)
    $save = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $o = & git -C $Repo @GitArgs 2>&1
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $save }
    $text = @($o | ForEach-Object { "$_" })
    if ($code) { throw "git $($GitArgs -join ' ') failed ($code): $(Get-BuildShort ($text -join ' '))" }
    return $text
}

function Get-BuildSha([string]$Repo, [string]$Ref = 'HEAD') { return ([string]@(Invoke-BuildGit $Repo rev-parse $Ref)[0]).Trim() }

function Get-VsixText([string]$Vsix, [string]$Entry) {
    # one text entry of a zip, or $null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($Vsix)
    try {
        $e = $z.GetEntry($Entry)
        if (-not $e) { return $null }
        $r = New-Object IO.StreamReader ($e.Open(), (New-Object Text.UTF8Encoding $false))
        try { return $r.ReadToEnd() } finally { $r.Dispose() }
    }
    finally { $z.Dispose() }
}

function Get-VsixNames([string]$Vsix) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($Vsix)
    try { return @($z.Entries | ForEach-Object { $_.FullName }) } finally { $z.Dispose() }
}

function New-StampVsix {
    # a VSIX that holds only a build stamp (and package.json), for the publish refusals
    param([string]$Path, $Stamp, [string]$Version = '7.7.7')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Force }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    $z = [IO.Compression.ZipFile]::Open($Path, 'Create')
    try {
        foreach ($pair in @(@('extension/payload/build.json', ($Stamp | ConvertTo-Json -Compress)), @('extension/package.json', "{`"version`":`"$Version`"}"))) {
            $e = $z.CreateEntry($pair[0])
            $w = New-Object IO.StreamWriter ($e.Open(), (New-Object Text.UTF8Encoding $false))
            try { $w.Write($pair[1]) } finally { $w.Dispose() }
        }
    }
    finally { $z.Dispose() }
}

# --- a stub x64 exe (csc) ------------------------------------------------------------

function Get-StubExe {
    # chatq-overlay.exe / chatqd.exe stand-in for a version: --version says "chatq-overlay <v>", the first word "version" says "chatqd <v> <target>"
    param([Parameter(Mandatory)][string]$Version)
    $dir = Join-Path (Join-Path $script:BR '_exe') $Version
    $exe = Join-Path $dir 'chatq-overlay.exe'
    if (Test-Path -LiteralPath $exe) { return $exe }
    $csc = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    if (-not (Test-Path -LiteralPath $csc)) { throw "csc.exe not found at $csc (the stub exe needs the .NET Framework compiler)" }
    $null = New-Item -ItemType Directory -Path $dir -Force
    $src = Join-Path $dir 'stub.cs'
    $cs = @'
using System;
class P {
    static int Main(string[] a) {
        string v = "@V@";
        if (a.Length > 0 && a[0] == "--version") { Console.WriteLine("chatq-overlay " + v); return 0; }
        if (a.Length > 0 && a[0] == "version") { Console.WriteLine("chatqd " + v + " x86_64-pc-windows-msvc"); return 0; }
        Console.WriteLine("stub " + v);
        return 0;
    }
}
'@
    Write-BuildFile $src ($cs.Replace('@V@', $Version))
    $o = & $csc /nologo /platform:x64 /target:exe "/out:$exe" $src 2>&1
    if (-not (Test-Path -LiteralPath $exe)) { throw "csc failed: $(Get-BuildShort ($o -join ' '))" }
    return $exe
}

# --- the stand-ins on PATH ------------------------------------------------------------

$script:ShimNpx = @'
$ErrorActionPreference = 'Stop'
$a = @($args)
Add-Content -LiteralPath (Join-Path $PSScriptRoot 'npx-calls.txt') -Value ((Get-Location).Path + ' | ' + ($a -join ' '))
if ($a -contains 'package') {
    $out = $null
    for ($k = 0; $k -lt $a.Count - 1; $k++) { if ($a[$k] -eq '--out' -or $a[$k] -eq '-o') { $out = $a[$k + 1] } }
    if (-not $out) { [Console]::Error.WriteLine('fake vsce: no --out'); exit 1 }
    # vscode:prepublish, as vsce runs it
    & node build.js
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $ext = (Get-Location).Path
    if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Force }
    $z = [IO.Compression.ZipFile]::Open($out, 'Create')
    try {
        foreach ($f in @(Get-ChildItem -LiteralPath $ext -Recurse -File -Force)) {
            $rel = $f.FullName.Substring($ext.Length).TrimStart('\') -replace '\\', '/'
            if ($rel -like 'node_modules/*' -or $rel -like '*.vsix') { continue }
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $f.FullName, 'extension/' + $rel)
        }
    }
    finally { $z.Dispose() }
    Write-Host "fake vsce: packed $out"
    exit 0
}
if ($a -contains 'show') {
    if ($env:FAKE_VSCE_SHOW -and (Test-Path -LiteralPath $env:FAKE_VSCE_SHOW)) { [Console]::Out.Write([IO.File]::ReadAllText($env:FAKE_VSCE_SHOW)) }
    if ($env:FAKE_VSCE_SHOW_EXIT) { exit ([int]$env:FAKE_VSCE_SHOW_EXIT) }
    exit 0
}
# publish fails unless a test says it signs in, so the hand path is the default
# (Publish-Marketplace, tools/publish.ps1; see try-package-publish.5 case D)
if ($a -contains 'publish') {
    if ($env:FAKE_VSCE_PUBLISH_EXIT) { exit ([int]$env:FAKE_VSCE_PUBLISH_EXIT) }
    [Console]::Error.WriteLine('fake vsce: not signed in')
    exit 1
}
exit 0
'@

$script:ShimCargo = @'
$ErrorActionPreference = 'Stop'
$a = @($args)
Add-Content -LiteralPath (Join-Path $PSScriptRoot 'cargo-calls.txt') -Value ((Get-Location).Path + ' | ' + ($a -join ' '))
if ($a.Count -and $a[0] -eq 'build') {
    $td = $null
    for ($k = 0; $k -lt $a.Count - 1; $k++) { if ($a[$k] -eq '--target-dir') { $td = $a[$k + 1] } }
    if ($td) {
        $loader = [IO.File]::ReadAllText((Join-Path (Get-Location).Path 'Chat-Session-Agent-Mk5.ps1'))
        $v = [regex]::Match($loader, "ChatVersion = '(\d+\.\d+\.\d+)'").Groups[1].Value
        $to = Join-Path $td 'x86_64-pc-windows-msvc\release'
        $null = New-Item -ItemType Directory -Path $to -Force
        Copy-Item -LiteralPath (Join-Path (Join-Path $env:BUILD_STUB_EXES $v) 'chatq-overlay.exe') -Destination (Join-Path $to 'chatq-overlay.exe') -Force
    }
}
exit 0
'@

$script:ShimCode = @'
$ErrorActionPreference = 'Stop'
$a = @($args)
Add-Content -LiteralPath (Join-Path $PSScriptRoot 'code-calls.txt') -Value ($a -join ' ')
if ($env:FAKE_CODE_FAIL) { [Console]::Error.WriteLine('fake code: failed'); exit 1 }
$i = [array]::IndexOf($a, '--install-extension')
if ($i -ge 0) {
    $vsix = $a[$i + 1]
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead($vsix)
    try {
        $e = $z.GetEntry('extension/package.json')
        $r = New-Object IO.StreamReader ($e.Open(), (New-Object Text.UTF8Encoding $false))
        try { $pkg = $r.ReadToEnd() | ConvertFrom-Json } finally { $r.Dispose() }
    }
    finally { $z.Dispose() }
    $id = "$($pkg.publisher).$($pkg.name)"
    $ver = [string]$pkg.version
    $root = Join-Path $env:USERPROFILE '.vscode\extensions'
    $null = New-Item -ItemType Directory -Path (Join-Path $root "$id-$ver") -Force
    $list = @()
    $jf = Join-Path $root 'extensions.json'
    if (Test-Path -LiteralPath $jf) { $list = @([IO.File]::ReadAllText($jf) | ConvertFrom-Json | Where-Object { $_.identifier.id -ne $id }) }
    $list += [pscustomobject]@{ identifier = [pscustomobject]@{ id = $id }; version = $ver; relativeLocation = "$id-$ver" }
    [IO.File]::WriteAllText($jf, (ConvertTo-Json -InputObject @($list) -Depth 6 -Compress), (New-Object Text.UTF8Encoding $false))
    Write-Host "fake code: installed $id $ver"
}
exit 0
'@

$script:ShimGh = @'
$ErrorActionPreference = 'Stop'
$a = @($args)
$st = $env:FAKE_GH_STATE
$null = New-Item -ItemType Directory -Path $st -Force
Add-Content -LiteralPath (Join-Path $st 'gh-calls.txt') -Value ($a -join ' ')
function Key([string]$repo, [string]$tag) { 'rel-' + ($repo -replace '[^A-Za-z0-9]', '_') + '-' + $tag + '.txt' }
if ($a.Count -ge 2 -and $a[0] -eq 'repo' -and $a[1] -eq 'view') { Write-Output '{"description":"x","homepageUrl":"y"}'; exit 0 }
if ($a.Count -ge 2 -and $a[0] -eq 'repo' -and $a[1] -eq 'edit') { exit 0 }
if ($a.Count -ge 3 -and $a[0] -eq 'release' -and $a[1] -eq 'view') {
    $repo = $a[[array]::IndexOf($a, '-R') + 1]
    if (Test-Path -LiteralPath (Join-Path $st (Key $repo $a[2]))) { Write-Output '{"tagName":"x","name":"x","body":"x"}'; exit 0 }
    exit 1
}
if ($a.Count -ge 3 -and $a[0] -eq 'release' -and $a[1] -eq 'create') {
    $tag = $a[2]
    $repoAt = [array]::IndexOf($a, '-R')
    $repo = if ($repoAt -ge 0) { $a[$repoAt + 1] } else { 'none' }
    $nf = [array]::IndexOf($a, '--notes-file')
    $notes = if ($nf -ge 0 -and (Test-Path -LiteralPath $a[$nf + 1])) { [IO.File]::ReadAllText($a[$nf + 1]) } else { '' }
    $files = @($a | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) -and $_ -ne $a[$nf + 1] } | ForEach-Object { Split-Path -Leaf $_ })
    # sync-public deletes its work folder when it ends: keep what the release would have held
    $ad = Join-Path $st ('assets-' + ($repo -replace '[^A-Za-z0-9]', '_') + '-' + $tag)
    $null = New-Item -ItemType Directory -Path $ad -Force
    foreach ($f in @($a | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) -and $_ -ne $a[$nf + 1] })) { Copy-Item -LiteralPath $f -Destination $ad -Force }
    $rec = [ordered]@{ tag = $tag; repo = $repo; args = $a; files = $files; notes = $notes; assets = $ad }
    [IO.File]::WriteAllText((Join-Path $st (Key $repo $tag)), ($rec | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding $false))
    Add-Content -LiteralPath (Join-Path $st 'releases-created.txt') -Value "$repo $tag"
    exit 0
}
exit 0
'@

function Write-BuildShims {
    # npx.cmd, cargo.cmd, code.cmd, gh.cmd and az.cmd in the sandbox's Bin, each a .cmd calling a PowerShell 5.1 script beside it
    param($Sandbox)
    # az is a do-nothing shim: with one on PATH, Install-AzureCli (tools/publish.ps1) never reaches the real winget
    foreach ($pair in @(@('npx', $script:ShimNpx), @('cargo', $script:ShimCargo), @('code', $script:ShimCode), @('gh', $script:ShimGh), @('az', 'exit 0'))) {
        Write-BuildFile (Join-Path $Sandbox.Bin "fake-$($pair[0]).ps1") $pair[1] -Bom
        $cmd = "@echo off`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0fake-$($pair[0]).ps1`" %*`r`nexit /b %ERRORLEVEL%`r`n"
        [System.IO.File]::WriteAllText((Join-Path $Sandbox.Bin "$($pair[0]).cmd"), $cmd, [System.Text.Encoding]::ASCII)
    }
}

function Get-BuildEnv {
    # child-only variables for a scratch run: the shims first on PATH, pwsh 7 next, the stub exes, no git push to anywhere real
    param($Sandbox, [hashtable]$Extra)
    $dirs = @($Sandbox.Bin)
    $p7 = Get-BuildPwsh
    if ($p7) { $dirs += (Split-Path -Parent $p7) }
    $e = @{
        PATH = (($dirs -join ';') + ';' + $env:PATH)
        BUILD_STUB_EXES = (Join-Path $script:BR '_exe')
        FAKE_GH_STATE = (Join-Path $Sandbox.Out 'gh-state')
        GIT_ALLOW_PROTOCOL = 'file'
        GIT_TERMINAL_PROMPT = '0'
        CHATQ_COMMIT = $null
        CHATQ_OVERLAY_EXE = $null
        CHATQ_REQUIRE_BIN = $null
        GITHUB_SHA = $null
    }
    if ($Extra) { foreach ($k in $Extra.Keys) { $e[$k] = $Extra[$k] } }
    return $e
}

# --- a scratch repo --------------------------------------------------------------------

function New-BuildRepo {
    <#
    A scratch git repo shaped like this one where the build scripts look: the
    repo's own tools/*.ps1, tools/make-chat-manager.js and extension/ (build.js,
    setup.js, extension.js ...), a stub loader (version, 15 empty parts) and a
    stub native\stage.ps1 and tests\check.ps1, committed as "v<V> - feat: <Title>".
    The stub exe for the version is compiled first.
    #>
    param($Sandbox, [string]$Name = 'repo', [string]$Version = '7.7.7', [string]$Title = 'scratch', [switch]$OldMakeChatManager)
    $base = $script:RealRoot
    $r = Join-Path $Sandbox.Root $Name
    $null = New-Item -ItemType Directory -Path $r -Force
    $null = Get-StubExe $Version
    foreach ($f in 'pack.ps1', 'install-local.ps1', 'publish.ps1', 'clean.ps1', 'sync-public.ps1', 'make-chat-manager.js') {
        $null = New-Item -ItemType Directory -Path (Join-Path $r 'tools') -Force
        Copy-Item -LiteralPath (Join-Path (Join-Path $base 'tools') $f) -Destination (Join-Path $r 'tools')
    }
    $null = New-Item -ItemType Directory -Path (Join-Path $r 'extension') -Force
    foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $base 'extension') -File | Where-Object { $_.Name -match '^(.*\.js|package\.json|README\.md|\.vscodeignore|icon\.png)$' })) {
        Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $r 'extension')
    }
    $pj = Join-Path $r 'extension\package.json'
    $t = [System.IO.File]::ReadAllText($pj)
    Write-BuildFile $pj ([regex]::Replace($t, '(?m)^(\s*"version":\s*")[^"]+(")', "`${1}$Version`${2}"))
    Copy-Item -LiteralPath (Join-Path $base '.gitignore') -Destination $r
    Copy-Item -LiteralPath (Join-Path $base 'LICENSE') -Destination $r
    $null = New-Item -ItemType Directory -Path (Join-Path $r 'docs') -Force
    Copy-Item -LiteralPath (Join-Path $base 'docs\install-chat-manager.md') -Destination (Join-Path $r 'docs')
    $parts = 1..12 | ForEach-Object { 'p{0:D2}' -f $_ }
    # the three comment lines are what make-chat-manager.js's folder rules must find to rename
    $folderLines = "# 'Tools', 'Chat-Session-Agent-Mk5'`r`n# Join-Path `$tools 'Chat-Session-Agent-Mk5'`r`n# see Tools\Chat-Session-Agent-Mk5 for it`r`n"
    $loader = "# scratch loader (tests/live/real-build.ps1)`r`n$folderLines`$script:ChatVersion = '$Version'`r`n`$chatParts = " + (($parts | ForEach-Object { "'$_'" }) -join ', ') + "`r`nfunction chatinstall { Write-Host '  scratch chatinstall' }`r`nfunction Test-ChatOverlayAlive { `$true }`r`n"
    Write-BuildFile (Join-Path $r 'Chat-Session-Agent-Mk5.ps1') $loader
    foreach ($p in $parts + @('ask-hook', 'native-step', 'overlay-step', 'phone-setup-ops', 'agy-hub-run', 'codex-sidebar-run')) { Write-BuildFile (Join-Path $r "src\$p.ps1") "# scratch part $p`r`n" }
    Write-BuildFile (Join-Path $r 'CHANGELOG.md') "# Changelog`r`n`r`n## $Version - Scratch title`r`n`r`nNotes for $Version.`r`n`r`n## 7.7.0 - Older`r`n`r`nolder notes`r`n"
    $stage = @'
param([string]$Root, [string]$TargetDir, [switch]$NoBuild, [switch]$NoOverlay, [string]$CargoAbout)
$ErrorActionPreference = 'Stop'
$loader = [IO.File]::ReadAllText((Join-Path $Root 'Chat-Session-Agent-Mk5.ps1'))
$v = [regex]::Match($loader, "ChatVersion = '(\d+\.\d+\.\d+)'").Groups[1].Value
$to = Join-Path $Root "bin\$v\x86_64-pc-windows-msvc"
$null = New-Item -ItemType Directory -Path $to -Force
$exe = Join-Path (Join-Path $env:BUILD_STUB_EXES $v) 'chatq-overlay.exe'
Copy-Item -LiteralPath $exe -Destination (Join-Path $to 'chatq-overlay.exe') -Force
Copy-Item -LiteralPath $exe -Destination (Join-Path $to 'chatqd.exe') -Force
[IO.File]::WriteAllText((Join-Path $to 'THIRD-PARTY-NOTICES.html'), '<html>scratch notices</html>')
Write-Host "stage (scratch): $v at $to"
'@
    Write-BuildFile (Join-Path $r 'native\stage.ps1') $stage
    Write-BuildFile (Join-Path $r 'tests\check.ps1') "param([string]`$Mode)`r`nWrite-Host `"check (scratch): `$Mode`"`r`nexit 0`r`n"
    if ($OldMakeChatManager) { Write-BuildFile (Join-Path $r 'tools\make-chat-manager.js') "// an old make-chat-manager.js: takes no out dir and writes into the worktree's own data/`r`nconsole.log('old make-chat-manager: wrote into data/chat-manager of the checkout');`r`n" }
    $null = Invoke-BuildGit $r init -q -b main
    foreach ($kv in @(@('user.name', 'scratch'), @('user.email', 'scratch@example.invalid'), @('commit.gpgsign', 'false'), @('core.autocrlf', 'false'), @('gc.auto', '0'))) { $null = Invoke-BuildGit $r config $kv[0] $kv[1] }
    # a 5.1 run under a changed USERPROFILE drops its module cache (Microsoft\Windows\PowerShell) in its cwd; it is not part of a build
    Write-BuildFile (Join-Path $r '.git\info\exclude') "Microsoft/`n"
    $null = Invoke-BuildGit $r add -A
    $null = Invoke-BuildGit $r commit -q -m "v$Version - feat: $Title"
    return $r
}

function Set-BuildVersion {
    # the scratch repo's loader, package.json and CHANGELOG moved to another version (not committed)
    param([string]$Repo, [string]$Version)
    $lp = Join-Path $Repo 'Chat-Session-Agent-Mk5.ps1'
    Write-BuildFile $lp ([regex]::Replace([System.IO.File]::ReadAllText($lp), "ChatVersion = '[^']+'", "ChatVersion = '$Version'"))
    $pj = Join-Path $Repo 'extension\package.json'
    Write-BuildFile $pj ([regex]::Replace([System.IO.File]::ReadAllText($pj), '(?m)^(\s*"version":\s*")[^"]+(")', "`${1}$Version`${2}"))
    $cl = Join-Path $Repo 'CHANGELOG.md'
    Write-BuildFile $cl ("# Changelog`r`n`r`n## $Version - Scratch title`r`n`r`nNotes for $Version.`r`n`r`n" + ([System.IO.File]::ReadAllText($cl) -replace '(?s)^# Changelog\s*', ''))
    $null = Get-StubExe $Version
}

function Invoke-BuildScript {
    # powershell 5.1 -File <script> <args> in a scratch repo, with the shims on PATH
    param($Sandbox, [string]$Name, [string]$Script, [string[]]$Arguments = @(), [string]$WorkDir, [int]$TimeoutSec = 240, [hashtable]$Env, [string]$InputText, [switch]$Pwsh)
    $exe = $script:BuildPs51
    if ($Pwsh) { $exe = Get-BuildPwsh; if (-not $exe) { throw 'pwsh not found' } }
    $args2 = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Script) + $Arguments
    return (Invoke-RealCmd -Sandbox $Sandbox -Name $Name -File $exe -Arguments $args2 -TimeoutSec $TimeoutSec -Env (Get-BuildEnv $Sandbox $Env) -WorkDir $WorkDir -InputText $InputText)
}

function Start-BuildHolder {
    <#
    A child PowerShell that holds a lock file open with no sharing, as the
    watcher and the overlay hold theirs, and lets go when -Watch exists (and
    holds -Word, if given) or after -Secs. Returns the process (the caller
    stops it - its own - in a finally) once the lock is held.
    #>
    param($Sandbox, [string]$Lock, [string]$Watch = '', [string]$Word = '', [int]$Secs = 120)
    $f = Join-Path $Sandbox.Out ('holder-' + ([System.IO.Path]::GetFileName($Lock) -replace '[^A-Za-z0-9.]', '_') + '.ps1')
    $text = @'
param([string]$Lock, [string]$Watch, [string]$Word, [int]$Secs)
$null = New-Item -ItemType Directory -Path (Split-Path -Parent $Lock) -Force
$fs = [System.IO.File]::Open($Lock, 'OpenOrCreate', 'ReadWrite', 'None')
$end = (Get-Date).AddSeconds($Secs)
while ((Get-Date) -lt $end) {
    if ($Watch -and [System.IO.File]::Exists($Watch)) {
        $t = ''
        try { $t = [System.IO.File]::ReadAllText($Watch) } catch {}
        if (-not $Word -or $t -match $Word) { break }
    }
    Start-Sleep -Milliseconds 150
}
$fs.Dispose()
'@
    Write-BuildFile $f $text -Bom
    $hargs = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', "`"$f`"", '-Lock', "`"$Lock`"", '-Secs', "$Secs")
    if ($Watch) { $hargs += @('-Watch', "`"$Watch`"") }
    if ($Word) { $hargs += @('-Word', "`"$Word`"") }
    $p = Start-Process -FilePath $script:BuildPs51 -ArgumentList $hargs -PassThru -WindowStyle Hidden
    $until = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $until) {
        if (Test-BuildLockHeld $Lock) { return $p }
        Start-Sleep -Milliseconds 100
    }
    Stop-BuildHolder $p
    throw "the lock holder did not take $Lock"
}

function Test-BuildLockHeld([string]$Path) {
    if (-not [System.IO.File]::Exists($Path)) { return $false }
    try { $fs = [System.IO.File]::Open($Path, 'Open', 'ReadWrite', 'None'); $fs.Dispose(); return $false } catch { return $true }
}

function Stop-BuildHolder($Proc) {
    if (-not $Proc) { return }
    try { if (-not $Proc.HasExited) { & taskkill.exe /T /F /PID $Proc.Id 2>&1 | Out-Null } } catch {}
}

function Get-BuildSandboxProfile {
    # the profile paths of a sandbox's Home: Windows PowerShell's, and PowerShell 7's beside it
    param($Sandbox)
    $docs = Join-Path $Sandbox.Home 'Documents'
    return [pscustomobject]@{
        Ps51 = (Join-Path $docs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1')
        Ps7 = (Join-Path $docs 'PowerShell\Microsoft.PowerShell_profile.ps1')
    }
}

function Initialize-BuildHome {
    # the known folders of the sandbox's home. With USERPROFILE moved, Windows PowerShell's GetFolderPath answers ''
    # for a folder that is not there, so $PROFILE and Documents come out empty; with them made, $PROFILE is the
    # sandbox's own (<home>\Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1), never the user's
    param($Sandbox)
    foreach ($d in 'Documents', 'Documents\WindowsPowerShell', 'Documents\PowerShell', 'AppData\Local', 'AppData\Roaming', 'Desktop') {
        $null = New-Item -ItemType Directory -Path (Join-Path $Sandbox.Home $d) -Force
    }
}

function New-BuildWorld {
    # a sandbox with the stand-ins on its Bin, and a scratch repo at 7.7.7
    param([string]$Name, [string]$Version = '7.7.7', [switch]$OldMakeChatManager)
    $sb = New-RealSandbox $Name -NoTool
    Use-RealStubs $sb
    Initialize-BuildHome $sb
    Write-BuildShims $sb
    $repo = New-BuildRepo $sb -Version $Version -OldMakeChatManager:$OldMakeChatManager
    return [pscustomobject]@{ Sb = $sb; Repo = $repo; Sha = (Get-BuildSha $repo) }
}

function Get-RunText($r) { return "exit $($r.Exit)$(if ($r.TimedOut) { ' TIMEDOUT' }) out: $(Get-BuildShort ($r.Out + ' ' + $r.Err) 140)" }

function Get-TailText($r, [int]$n = 400) {
    # the end of a run's output, for a failure's detail
    $t = ($r.Out + ' ' + $r.Err) -replace '\s+', ' '
    if ($t.Length -gt $n) { $t = '...' + $t.Substring($t.Length - $n) }
    return "exit $($r.Exit) $t"
}

function Add-BuildOrigin {
    # a bare origin (and a seeded bare "public" repo that the public URL is redirected to), main pushed
    param($World)
    $sb = $World.Sb; $repo = $World.Repo
    $origin = Join-Path $sb.Root 'origin.git'
    $pub = Join-Path $sb.Root 'public.git'
    foreach ($b in $origin, $pub) { $null = Invoke-BuildGit $sb.Root init -q --bare -b main $b }
    $null = Invoke-BuildGit $repo remote add origin $origin
    $null = Invoke-BuildGit $repo push -q origin main
    $seed = Join-Path $sb.Root 'public-seed'
    $null = New-Item -ItemType Directory -Path $seed -Force
    $null = Invoke-BuildGit $seed init -q -b main
    foreach ($kv in @(@('user.name', 'scratch'), @('user.email', 'scratch@example.invalid'), @('commit.gpgsign', 'false'))) { $null = Invoke-BuildGit $seed config $kv[0] $kv[1] }
    Write-BuildFile (Join-Path $seed 'README.md') "seed of the public repo`n"
    $null = Invoke-BuildGit $seed add -A
    $null = Invoke-BuildGit $seed commit -q -m 'seed'
    $null = Invoke-BuildGit $seed push -q $pub main
    # the public URL sync-public pushes to is this bare repo: git rewrites it, and nothing leaves the sandbox
    $url = 'https://github.com/phal40lax78/cyberdeck-mk5.git'
    $null = Invoke-BuildGit $repo config "url.$($pub -replace '\\', '/').insteadOf" $url
    return [pscustomobject]@{ Origin = $origin; Public = $pub; PublicUrl = $url }
}

function Get-BuildResolvedPublic([string]$Repo) {
    # what git resolves the public URL to in the scratch repo (it must be a local path, not github.com)
    $o = @(Invoke-BuildGit $Repo ls-remote --get-url 'https://github.com/phal40lax78/cyberdeck-mk5.git')
    return "$($o[0])".Trim()
}

function Write-BuildPublishWrapper {
    # run-publish.ps1: Start-Process and Read-Host as functions (so no Explorer, no browser, no console wait), then the real publish.ps1
    param($Sandbox)
    $w = @'
param([string]$Script, [string]$Log, [string]$Answers)
$global:BuildQs = @(); if (Test-Path -LiteralPath $Answers) { $global:BuildQs = @([IO.File]::ReadAllLines($Answers)) }
function Start-Process { Add-Content -LiteralPath $Log -Value ('Start-Process ' + ($args -join ' ')) }
function Read-Host {
    param([string]$Prompt)
    Add-Content -LiteralPath $Log -Value ('Read-Host ' + $Prompt)
    $global:BuildReads = 1 + [int]$global:BuildReads
    if ($global:BuildReads -gt 25) { throw 'the wrapper: more than 25 prompts - the answers ran out' }
    $a = ''
    if ($global:BuildQs.Count) { $a = [string]$global:BuildQs[0]; $global:BuildQs = @($global:BuildQs | Select-Object -Skip 1) }
    # an Enter on the Marketplace prompt is "I uploaded it": the next listing in the sequence file appears
    if ($a -eq '' -and $env:BUILD_SHOW_SEQ -and (Test-Path -LiteralPath $env:BUILD_SHOW_SEQ)) {
        $lines = @([IO.File]::ReadAllLines($env:BUILD_SHOW_SEQ) | Where-Object { $_ })
        if ($lines.Count) {
            [IO.File]::WriteAllText($env:FAKE_VSCE_SHOW, $lines[0])
            [IO.File]::WriteAllLines($env:BUILD_SHOW_SEQ, @($lines | Select-Object -Skip 1))
        }
    }
    return $a
}
& $Script
exit $LASTEXITCODE
'@
    Write-BuildFile (Join-Path $Sandbox.Out 'run-publish.ps1') $w -Bom
    return (Join-Path $Sandbox.Out 'run-publish.ps1')
}

function Invoke-BuildPublish {
    # the repo's own tools\publish.ps1 under the wrapper; answers in order; returns the run plus the wrapper's log
    param($World, [string]$Name, [string[]]$Answers = @(), [hashtable]$Env)
    $sb = $World.Sb
    $wrap = Write-BuildPublishWrapper $sb
    $log = Join-Path $sb.Out "$Name.calls.txt"
    $ans = Join-Path $sb.Out "$Name.answers.txt"
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }
    [IO.File]::WriteAllLines($ans, [string[]]@($Answers))
    $e = @{ FAKE_VSCE_SHOW = (Join-Path $sb.Out 'vsce-show.json') }
    if ($Env) { foreach ($k in $Env.Keys) { $e[$k] = $Env[$k] } }
    $r = Invoke-BuildScript $sb $Name $wrap @('-Script', (Join-Path $World.Repo 'tools\publish.ps1'), '-Log', $log, '-Answers', $ans) $World.Repo -Env $e -TimeoutSec 300
    $calls = Read-BuildFile $log
    return [pscustomobject]@{ Run = $r; Calls = $calls; Exit = $r.Exit; Out = ($r.Out + "`n" + $r.Err) }
}

$S = [ordered]@{}

$S['build-pack-publish.1'] = @{ What = 'pack.ps1 Tree, Head and -ChatManager in a scratch repo: the VSIX, the stamp, pack.json, chat-manager.vsix; an old make-chat-manager.js refused'; Run = {
        $id = 'build-pack-publish.1'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        $w = New-BuildWorld 'pack'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha; $short = $sha.Substring(0, 7)
        # one uncommitted change, so Tree says "+ 1 changed" and Head says "1 uncommitted files NOT included"
        Add-Content -LiteralPath (Join-Path $repo 'src\p01.ps1') -Value '# uncommitted'
        $pack = Join-Path $repo 'tools\pack.ps1'
        $r = Invoke-BuildScript $sb 'pack-tree' $pack @('-From', 'Tree') $repo
        $vsix = Join-Path $repo 'data\try\Chat-Session-Agent-Mk5-7.7.7.vsix'
        $pj = Join-Path $repo 'data\try\pack.json'
        $p = if (Test-Path -LiteralPath $pj) { (Read-BuildFile $pj) | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $r.Out -match "(?m)^source: WORKING TREE $short \+ 1 changed") "Tree: the first line names the source ($(Get-RunText $r))"
        $st = if (Test-Path -LiteralPath $vsix) { (Get-VsixText $vsix 'extension/payload/build.json') | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($st -and $st.version -eq '7.7.7' -and $st.commit -eq $sha -and $st.dirty -eq $true -and $st.changed -eq 1) "Tree: the VSIX holds build.json with this commit, dirty, 1 changed ($(if ($st) { $st | ConvertTo-Json -Compress } else { 'no VSIX' }))"
        $names = if (Test-Path -LiteralPath $vsix) { Get-VsixNames $vsix } else { @() }
        $null = Assert-RealCheck $id ($names -contains 'extension/payload/bin/7.7.7/x86_64-pc-windows-msvc/chatq-overlay.exe' -and $names -contains 'extension/payload/Chat-Session-Agent-Mk5.ps1' -and @($names | Where-Object { $_ -like 'extension/payload/src/*.ps1' }).Count -ge 10) "Tree: the VSIX carries the staged exe, the loader and the parts ($($names.Count) entries)"
        $null = Assert-RealCheck $id ($p -and $p.from -eq 'Tree' -and $p.version -eq '7.7.7' -and $p.dirty -eq $true -and $p.changed -eq 1 -and $p.commit -eq $sha) "Tree: pack.json says from Tree, dirty, 1 changed ($(if ($p) { $p | ConvertTo-Json -Compress } else { 'none' }))"
        # Head: the committed tree only, in a detached worktree
        $r = Invoke-BuildScript $sb 'pack-head' $pack @('-From', 'Head') $repo
        $hv = Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.7.vsix'
        $hp = Join-Path $repo 'data\package\pack.json'
        $p = if (Test-Path -LiteralPath $hp) { (Read-BuildFile $hp) | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $r.Out -match "(?m)^source: HEAD $short \(1 uncommitted files NOT included\)" -and $r.Out -match 'check: .*data\\package\\tree \(quick\)') "Head: the first line says what is not included, and the checks ran in the worktree ($(Get-RunText $r))"
        $st = if (Test-Path -LiteralPath $hv) { (Get-VsixText $hv 'extension/payload/build.json') | ConvertFrom-Json } else { $null }
        $wt = (Invoke-BuildGit $repo worktree list) -join ' '
        $tree = Join-Path $repo 'data\package\tree'
        $wtP1 = Read-BuildFile (Join-Path $tree 'src\p01.ps1')
        $null = Assert-RealCheck $id ($st -and $st.dirty -eq $false -and $st.changed -eq 0 -and $st.commit -eq $sha -and $p -and $p.from -eq 'Head' -and $p.dirty -eq $false -and $p.vsix -eq $hv -and $wt -match 'package.tree' -and $wtP1 -notmatch 'uncommitted') "Head: dist VSIX stamped clean at HEAD, pack.json from Head, the worktree holds HEAD's file and not the edit"
        # -ChatManager: the panel-only exe (the cargo stand-in) and make-chat-manager.js into data/chat-manager
        $r = Invoke-BuildScript $sb 'pack-cm' $pack @('-From', 'Head', '-ChatManager') $repo
        $cm = Join-Path $repo 'data\chat-manager\chat-manager.vsix'
        $cargo = Read-BuildFile (Join-Path $sb.Bin 'cargo-calls.txt')
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and (Test-Path -LiteralPath $cm) -and $r.Out -match 'pack: Chat Manager 7\.7\.7 from HEAD' -and $cargo -match '--features panel-only' -and $cargo -match 'panel-only') "ChatManager: chat-manager.vsix written after the panel-only cargo build ($(Get-RunText $r))"
        $st = if (Test-Path -LiteralPath $cm) { (Get-VsixText $cm 'extension/payload/build.json') | ConvertFrom-Json } else { $null }
        $pkg = if (Test-Path -LiteralPath $cm) { (Get-VsixText $cm 'extension/package.json') | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($st -and $st.commit -eq $sha -and $st.dirty -eq $false -and $pkg -and $pkg.displayName -eq 'Chat Manager' -and (Test-Path -LiteralPath (Join-Path $repo 'data\chat-manager\HOW-TO-INSTALL.md'))) "ChatManager: the stamp names HEAD (CHATQ_COMMIT, the stage dir has no .git), the listing says Chat Manager, HOW-TO-INSTALL.md beside it"
        $bad = Invoke-BuildScript $sb 'pack-cm-tree' $pack @('-From', 'Tree', '-ChatManager') $repo
        $null = Assert-RealCheck $id ($bad.Exit -eq 1 -and $bad.Err -match '-ChatManager packs HEAD only') "ChatManager with -From Tree is refused ($(Get-RunText $bad))"
        # a HEAD whose own make-chat-manager.js predates the out dir argument writes nothing where pack looks
        $w2 = New-BuildWorld 'pack-old' -OldMakeChatManager
        $r = Invoke-BuildScript $w2.Sb 'pack-cm-old' (Join-Path $w2.Repo 'tools\pack.ps1') @('-From', 'Head', '-ChatManager') $w2.Repo
        $null = Assert-RealCheck $id ($r.Exit -eq 1 -and $r.Err -match 'wrote no .*chat-manager\.vsix' -and $r.Err -match 'commit it first') "an old make-chat-manager.js at HEAD is named, not trusted ($(Get-RunText $r))"
        $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath (Join-Path $w2.Repo 'data\package\pack.json'))) 'a failed run leaves no pack.json'
        if (Assert-RealGate $id 'tools/pack.ps1 -From Head -ChatManager with the real cargo, vsce and cargo-about') { Write-RealHand $id 'a real cargo build and vsce pack are not run by this script' }
    } }

$S['build-pack-publish.2'] = @{ What = 'Publish-Tag against a local bare origin: pushed, already there, and refused for a tag at another commit'; Run = {
        $id = 'build-pack-publish.2'
        $w = New-BuildWorld 'tag'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha
        $o = Add-BuildOrigin $w
        $resolved = Get-BuildResolvedPublic $repo
        $null = Assert-RealCheck $id ($resolved -like '*public.git*' -and $resolved -notlike '*github.com*') "the public URL resolves to the sandbox's bare repo, not GitHub ($resolved)"
        # a second commit, so a tag can be asked for at the wrong commit
        Add-Content -LiteralPath (Join-Path $repo 'src\p02.ps1') -Value '# later'
        $null = Invoke-BuildGit $repo commit -q -a -m 'wip: a later commit'
        $other = Get-BuildSha $repo
        $child = @"
`$ErrorActionPreference = 'Stop'
. '$($repo -replace "'", "''")\tools\publish.ps1'
`$repo = '$($repo -replace "'", "''")'
function Try-Tag(`$ver, `$commit) { try { Publish-Tag `$repo `$ver `$commit *>&1 | ForEach-Object { "`$_" } } catch { 'ERR ' + `$_.Exception.Message } }
'STYLE ' + (Get-TagStyle `$repo)
'A1 ' + ((Try-Tag '7.7.7' '$sha') -join ' | ')
'A2 ' + ((Try-Tag '7.7.7' '$sha') -join ' | ')
'A3 ' + ((Try-Tag '7.7.7' '$other') -join ' | ')
'REMOTE ' + (Get-RemoteTagCommit `$repo 'v7.7.7')
git -C `$repo tag -d v7.7.7 *> `$null
'A4 ' + ((Try-Tag '7.7.7' '$other') -join ' | ')
'REMOTE2 ' + (Get-RemoteTagCommit `$repo 'v7.7.7')
'NONE ' + [string](Get-RemoteTagCommit `$repo 'v9.9.9')
"@
        $f = Join-Path $sb.Out 'tag-child.ps1'
        Write-BuildFile $f $child -Bom
        $r = Invoke-BuildScript $sb 'tag' $f @() $repo
        $lines = @($r.Out -split "`r?`n")
        $get = { param($k) @($lines | Where-Object { $_ -like "$k *" } | Select-Object -First 1)[0] }
        $a1 = & $get 'A1'; $a2 = & $get 'A2'; $a3 = & $get 'A3'; $a4 = & $get 'A4'
        $null = Assert-RealCheck $id ($a1 -match 'tagged v7\.7\.7' -and $a1 -match 'pushed v7\.7\.7') "first run tags and pushes ($a1)"
        $remote = (Invoke-BuildGit $repo ls-remote $o.Origin 'refs/tags/v7.7.7') -join ' '
        $null = Assert-RealCheck $id ($remote -match $sha) "the bare origin holds v7.7.7 at the commit ($remote)"
        $null = Assert-RealCheck $id ($a2 -match 'v7\.7\.7 is already on origin' -and $a2 -notmatch 'pushed') "second run says already on origin and pushes nothing ($a2)"
        $null = Assert-RealCheck $id ($a3 -match "ERR tag v7\.7\.7 is at $sha, not $other - nothing tagged") "a tag at another commit is refused, here ($a3)"
        $null = Assert-RealCheck $id ((& $get 'STYLE') -match 'STYLE lightweight' -and (& $get 'REMOTE') -match $sha) "a first tag follows the lightweight style and origin names its commit ($((& $get 'STYLE')) / $((& $get 'REMOTE')))"
        $null = Assert-RealCheck $id ($a4 -match "ERR tag v7\.7\.7 on origin is at $sha, not $other - nothing tagged") "with the local tag gone, origin's tag at another commit is refused ($a4)"
        $null = Assert-RealCheck $id (((& $get 'REMOTE2') -match $sha) -and ((& $get 'NONE') -eq 'NONE ') -and -not (Invoke-BuildGit $repo tag -l v7.7.7)) 'the refusals changed nothing: origin keeps the tag, no local tag was made'
        $null = Assert-RealCheck $id ($r.Exit -eq 0) "the child ran to its end ($(Get-TailText $r 120))"
        if (Assert-RealGate $id 'tools/publish.ps1 against the real origin and the Marketplace login page') { Write-RealHand $id 'the real origin and the Marketplace prompt are not run by this script' }
    } }

function Invoke-BuildInstall {
    # tools\install-local.ps1 -From <X> -Folder <dir> in the scratch repo, the stand-ins first on PATH
    param($World, [string]$Name, [string]$From, [string]$Folder)
    return (Invoke-BuildScript $World.Sb $Name (Join-Path $World.Repo 'tools\install-local.ps1') @('-From', $From, '-Folder', $Folder) $World.Repo -TimeoutSec 400)
}

function Get-ExtListed([string]$Home_, [string]$ExtId = 'redaechan.chat-session-agent-mk5') {
    # the version extensions.json lists for the extension in a sandbox home, and whether each installed folder is there
    $root = Join-Path $Home_ '.vscode\extensions'
    $jf = Join-Path $root 'extensions.json'
    $v = $null
    if (Test-Path -LiteralPath $jf) {
        foreach ($e in @((Read-BuildFile $jf) | ConvertFrom-Json)) { if ($e.identifier.id -ieq $ExtId) { $v = [string]$e.version } }
    }
    $dirs = @()
    if (Test-Path -LiteralPath $root) { $dirs = @(Get-ChildItem -LiteralPath $root -Directory | ForEach-Object { $_.Name }) }
    return [pscustomobject]@{ Version = $v; Dirs = $dirs }
}

$S['try-package-publish.1'] = @{ What = 'install-local Tree then Head in a scratch repo: source line, VSIX, pack.json, build.json, folder files, extension, header text'; Run = {
        $id = 'try-package-publish.1'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        $w = New-BuildWorld 'install'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha; $short = $sha.Substring(0, 7)
        Add-Content -LiteralPath (Join-Path $repo 'src\p01.ps1') -Value '# uncommitted'
        $folder = Join-Path $sb.Home 'Tools\Chat-Session-Agent-Mk5'
        # the Try task: the working tree, uncommitted change included
        $r = Invoke-BuildInstall $w 'install-tree' 'Tree' $folder
        $t = $r.Out
        $null = Assert-RealCheck $id ($t -match "(?m)^source: WORKING TREE $short \+ 1 changed" -and $t -match "(?m)^install: nothing -> 7\.7\.7 in " -and $t -match 'pack: 7\.7\.7 from Tree') "Try: the source line and 'nothing -> 7.7.7' ($(Get-TailText $r 160))"
        $bj = Read-BuildFile (Join-Path $folder 'data\build.json')
        $b = if ($bj) { $bj | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($b -and $b.commit -eq $sha -and $b.dirty -eq $true -and $b.changed -eq 1 -and $t -match "install: build is working tree $short \+ 1 changed") "Try: the folder's data/build.json is the payload's stamp (working tree + 1 changed) and the run says so"
        $bin = Join-Path $folder 'bin\7.7.7\x86_64-pc-windows-msvc'
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $bin 'chatq-overlay.exe')) -and (Test-Path -LiteralPath (Join-Path $bin 'chatqd.exe')) -and (Test-Path -LiteralPath (Join-Path $folder 'Chat-Session-Agent-Mk5.ps1')) -and @(Get-ChildItem -LiteralPath (Join-Path $folder 'src') -Filter *.ps1).Count -ge 10 -and (Read-BuildFile (Join-Path $folder 'src\p01.ps1')) -match 'uncommitted') 'Try: the folder holds the loader, the parts (with the uncommitted edit), the overlay exe and chatqd.exe from the stage'
        $null = Assert-RealCheck $id ($t -match 'scratch chatinstall') "Try: the folder's own chatinstall ran in a fresh PowerShell, not this checkout's"
        $codeCalls = Read-BuildFile (Join-Path $sb.Bin 'code-calls.txt')
        $ext = Get-ExtListed $sb.Home
        $null = Assert-RealCheck $id ($codeCalls -match '--install-extension .*Chat-Session-Agent-Mk5-7\.7\.7\.vsix --force' -and $ext.Version -eq '7.7.7' -and $t -match 'install: extension 7\.7\.7 installed \(redaechan\.chat-session-agent-mk5-7\.7\.7\)') "Try: code --install-extension <vsix> --force was run, extensions.json lists 7.7.7 with its folder ($($ext.Version) / $($ext.Dirs -join ','))"
        $null = Assert-RealCheck $id ($t -match '(?m)^  (no chatq-overlay\.exe running|chatq-overlay\.exe: )' -and $t -match '(?m)^  profile Windows PowerShell 5\.1 ' -and $t -match "VS Code's windows were NOT reloaded") 'Try: the read-only look names the running overlay (or none) and both PowerShell profiles, and the last line says the windows were not reloaded'
        # the Package task at the same HEAD: the worktree, the target, pack.json from Head, 'commit <sha>'
        $r = Invoke-BuildInstall $w 'install-head' 'Head' $folder
        $t = $r.Out
        $hp = Read-BuildFile (Join-Path $repo 'data\package\pack.json')
        $p = if ($hp) { $hp | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($t -match "(?m)^source: HEAD $short \(1 uncommitted files NOT included\)" -and $t -match "install: build is commit $short" -and $t -match '(?m)^install: 7\.7\.7 -> 7\.7\.7 in ' -and $t -cnotmatch 'DOWNGRADE') "Package: HEAD's source line, '7.7.7 -> 7.7.7' with no DOWNGRADE, 'build is commit <sha>' ($(Get-TailText $r 160))"
        $null = Assert-RealCheck $id ($p -and $p.from -eq 'Head' -and $p.dirty -eq $false -and (Test-Path -LiteralPath (Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.7.vsix')) -and (Test-Path -LiteralPath (Join-Path $repo 'data\package\tree\.git')) -and (Test-Path -LiteralPath (Join-Path $repo 'data\package\unpacked\extension\payload\build.json'))) 'Package: dist VSIX, the worktree data/package/tree, the unpacked payload and pack.json from Head'
        $b2 = (Read-BuildFile (Join-Path $folder 'data\build.json')) | ConvertFrom-Json
        $null = Assert-RealCheck $id ($b2.dirty -eq $false -and $b2.commit -eq $sha -and (Read-BuildFile (Join-Path $folder 'src\p01.ps1')) -notmatch 'uncommitted') 'Package: the folder now holds HEAD exactly (the stamp is clean, the uncommitted edit is not in it)'
        if (Assert-RealGate $id 'the Try and Package tasks on the real tools folder, the real cargo, vsce and VS Code') { Write-RealHand $id 'a real build and the extension host restart in VS Code are not run by this script' }
    } }

$S['try-package-publish.2'] = @{ What = 'Package at the installed version again, then with the loader bumped down in a throwaway commit: DOWNGRADE line, extensions.json, the old bin removed'; Run = {
        $id = 'try-package-publish.2'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        $w = New-BuildWorld 'downgrade'
        $sb = $w.Sb; $repo = $w.Repo
        $folder = Join-Path $sb.Home 'Tools\Chat-Session-Agent-Mk5'
        $r = Invoke-BuildInstall $w 'first' 'Head' $folder
        $null = Assert-RealCheck $id ($r.Out -match '(?m)^install: nothing -> 7\.7\.7 in ' -and (Get-ExtListed $sb.Home).Version -eq '7.7.7') "7.7.7 installed first ($(Get-TailText $r 120))"
        $r = Invoke-BuildInstall $w 'again' 'Head' $folder
        $copied = @($r.Out -split "`r?`n" | Where-Object { $_ -match '^  [A-Za-z]:\\' -and $_ -notmatch 'chatq-overlay\.exe: |chatqd\.exe: ' })
        $null = Assert-RealCheck $id ($r.Out -match '(?m)^install: 7\.7\.7 -> 7\.7\.7 in ' -and $r.Out -cnotmatch 'DOWNGRADE' -and $copied.Count -eq 0) "Package again at the installed version: no DOWNGRADE and no file copied again ($($copied -join ' | '))"
        # a throwaway commit with the loader, package.json and CHANGELOG one patch lower
        Set-BuildVersion $repo '7.7.6'
        $null = Invoke-BuildGit $repo commit -q -a -m 'v7.7.6 - feat: throwaway lower version'
        $r = Invoke-BuildInstall $w 'down' 'Head' $folder
        $t = $r.Out
        $null = Assert-RealCheck $id ($t -match '(?m)^install: 7\.7\.7 -> 7\.7\.6 in ' -and $t -match '(?m)^install: DOWNGRADE - 7\.7\.6 is lower than 7\.7\.7') "the downgrade is said, with the installed version ($(Get-TailText $r 160))"
        $src = Read-BuildFile (Join-Path $repo 'tools\install-local.ps1')
        $null = Assert-RealCheck $id ($src -match 'Write-Host "install: DOWNGRADE - \$v is lower than \$was" -ForegroundColor Yellow') 'the line is written in yellow (a pipe cannot show a colour, so the call is read)'
        $ext = Get-ExtListed $sb.Home
        $codeCalls = Read-BuildFile (Join-Path $sb.Bin 'code-calls.txt')
        $null = Assert-RealCheck $id ($ext.Version -eq '7.7.6' -and $t -match 'install: extension 7\.7\.6 installed' -and ([regex]::Matches($codeCalls, '--force')).Count -eq 3) "extensions.json lists 7.7.6 after the lower one was installed with --force ($($ext.Version); code was called $(([regex]::Matches($codeCalls, '--force')).Count) times)"
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $folder 'bin\7.7.6')) -and -not (Test-Path -LiteralPath (Join-Path $folder 'bin\7.7.7')) -and $t -match 'removed bin\\7\.7\.7') 'the tool folder has bin/7.7.6 and bin/7.7.7 is removed'
        $null = Assert-RealCheck $id ((Read-BuildFile (Join-Path $folder 'Chat-Session-Agent-Mk5.ps1')) -match "ChatVersion = '7\.7\.6'") 'the folder loader is the lower one'
        Write-RealHand $id "whether the real code --install-extension --force replaces the higher version's folder: this script's fake code leaves both folders ($($ext.Dirs -join ', ')); S-D1's open half stays by hand"
    } }

$S['try-package-publish.3'] = @{ What = 'clean.ps1 in a scratch repo: what the run removes and what stays'; Run = {
        $id = 'try-package-publish.3'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        $w = New-BuildWorld 'clean'
        $sb = $w.Sb; $repo = $w.Repo
        # what the builds leave behind: the worktree and the Try folder, the old bins, old VSIXes, user data
        $null = Invoke-BuildScript $sb 'pack-head' (Join-Path $repo 'tools\pack.ps1') @('-From', 'Head') $repo
        $null = Invoke-BuildScript $sb 'pack-tree' (Join-Path $repo 'tools\pack.ps1') @('-From', 'Tree') $repo
        foreach ($v in '7.7.5', '7.7.6', '7.7.8', 'current') { Write-BuildFile (Join-Path $repo "bin\$v\x86_64-pc-windows-msvc\chatqd.exe") 'x' }
        Write-BuildFile (Join-Path $repo 'bin\7.7.5\x86_64-pc-windows-msvc\locked.txt') 'x'
        Write-BuildFile (Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.6.vsix') 'old'
        Write-BuildFile (Join-Path $repo 'extension\stray.vsix') 'stray'
        Write-BuildFile (Join-Path $repo 'data\package\target\x\a.bin') 'x'
        Write-BuildFile (Join-Path $repo 'data\config.json') '{"keep":true}'
        Write-BuildFile (Join-Path $repo 'data\skins\mine\skin.json') '{}'
        # the working tree's version is 7.7.8 (the loader), HEAD's is 7.7.7
        Set-BuildVersion $repo '7.7.8'
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $repo 'data\package\tree\.git')) -and (Test-Path -LiteralPath (Join-Path $repo 'data\try')) -and (Test-Path -LiteralPath (Join-Path $repo 'bin\7.7.7'))) 'before: the worktree, data/try and bin/7.7.7 are there'
        $held = Start-BuildHolder $sb (Join-Path $repo 'bin\7.7.5\x86_64-pc-windows-msvc\locked.txt') -Secs 120
        try { $r = Invoke-BuildScript $sb 'clean' (Join-Path $repo 'tools\clean.ps1') @() $repo }
        finally { Stop-BuildHolder $held }
        $t = $r.Out
        $cargo = Read-BuildFile (Join-Path $sb.Bin 'cargo-calls.txt')
        $cleans = @($cargo -split "`r?`n" | Where-Object { $_ -match '\| clean --manifest-path' })
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $cleans.Count -eq 3 -and $cleans[0] -match 'native\\Cargo\.toml' -and $cleans[1] -match 'native\\overlay\\Cargo\.toml' -and $cleans[2] -match 'native\\brain\\Cargo\.toml') "cargo clean ran on the three manifests ($($cleans.Count); $(Get-TailText $r 100))"
        $wt = (Invoke-BuildGit $repo worktree list) -join ' '
        $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath (Join-Path $repo 'data\package\tree')) -and $wt -notmatch 'package.tree' -and -not (Test-Path -LiteralPath (Join-Path $repo 'data\package\target')) -and -not (Test-Path -LiteralPath (Join-Path $repo 'data\try')) -and $t -match 'removed data\\package\\target' -and $t -match 'removed data\\try') 'the worktree is removed through git, the Head target and data/try go'
        $null = Assert-RealCheck $id ($t -match 'keeping versions: 7\.7\.8, 7\.7\.7' -and (Test-Path -LiteralPath (Join-Path $repo 'bin\7.7.8')) -and (Test-Path -LiteralPath (Join-Path $repo 'bin\7.7.7')) -and (Test-Path -LiteralPath (Join-Path $repo 'bin\current')) -and -not (Test-Path -LiteralPath (Join-Path $repo 'bin\7.7.6')) -and $t -match 'removed bin\\7\.7\.6' -and $t -match 'kept bin\\current') 'bin: the loader'' and HEAD''s versions and bin/current stay, 7.7.6 goes'
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $repo 'bin\7.7.5\x86_64-pc-windows-msvc\locked.txt')) -and $t -match 'kept bin\\7\.7\.5: ') "a bin folder with a file open is kept with the reason ($(@($t -split "`r?`n" | Where-Object { $_ -like 'kept bin\7.7.5*' })[0]))"
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.7.vsix')) -and -not (Test-Path -LiteralPath (Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.6.vsix')) -and -not (Test-Path -LiteralPath (Join-Path $repo 'extension\stray.vsix')) -and $t -match 'removed dist\\Chat-Session-Agent-Mk5-7\.7\.6\.vsix' -and $t -match 'removed extension\\stray\.vsix') "dist keeps only HEAD's VSIX, a VSIX in extension/ goes"
        $null = Assert-RealCheck $id ((Read-BuildFile (Join-Path $repo 'data\config.json')) -match 'keep' -and (Test-Path -LiteralPath (Join-Path $repo 'data\skins\mine\skin.json'))) 'the rest of data/ (config, skins) is untouched'
        if (Assert-RealGate $id 'the Clean task on this checkout (cargo clean on the three real targets)') { Write-RealHand $id 'a real cargo clean on the real target folders is not run by this script' }
    } }

function New-BuildPackedWorld {
    # a world with an origin and the public bare repo, and the real pack.ps1 -From Head run: dist VSIX stamped clean at HEAD
    param([string]$Name)
    $w = New-BuildWorld $Name
    $o = Add-BuildOrigin $w
    $r = Invoke-BuildScript $w.Sb 'pack-head' (Join-Path $w.Repo 'tools\pack.ps1') @('-From', 'Head') $w.Repo
    $vsix = Join-Path $w.Repo 'dist\Chat-Session-Agent-Mk5-7.7.7.vsix'
    if ($r.Exit -ne 0 -or -not (Test-Path -LiteralPath $vsix)) { throw "pack.ps1 -From Head failed in the scratch repo: $(Get-TailText $r 300)" }
    return [pscustomobject]@{ Sb = $w.Sb; Repo = $w.Repo; Sha = $w.Sha; Origin = $o.Origin; Public = $o.Public; Vsix = $vsix }
}

$S['try-package-publish.4'] = @{ What = 'publish.ps1 refusals: a dirty, stale or unstamped VSIX, a HEAD subject without v<v> - , a loader or CHANGELOG version mismatch; each stops before the browser or any prompt'; Run = {
        $id = 'try-package-publish.4'
        $w = New-BuildWorld 'refuse'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha
        $vsix = Join-Path $repo 'dist\Chat-Session-Agent-Mk5-7.7.7.vsix'
        $case = {
            param([string]$Label, $Stamp, [string]$Expect, [switch]$NoVsix, [string]$Version = '7.7.7')
            if ($NoVsix) { if (Test-Path -LiteralPath $vsix) { Remove-Item -LiteralPath $vsix -Force } }
            else { New-StampVsix $vsix $Stamp $Version }
            $p = Invoke-BuildPublish $w ('refuse-' + ($Label -replace '\W', '-'))
            $hit = $p.Out -match [regex]::Escape("publish: $Expect") -or $p.Out -match ("publish: " + $Expect)
            $null = Assert-RealCheck $id ($p.Exit -eq 1 -and $hit -and -not $p.Calls) "$Label : stops with 'publish: $Expect...' and nothing was asked or opened (exit $($p.Exit); calls: $(if ($p.Calls) { Get-BuildShort $p.Calls 80 } else { 'none' }); $(Get-BuildShort $p.Out 140))"
        }
        $good = [ordered]@{ version = '7.7.7'; commit = $sha; dirty = $false; changed = 0; built = '2026-01-01T00:00:00Z' }
        & $case 'no VSIX' $null '.*dist\\Chat-Session-Agent-Mk5-7\.7\.7\.vsix is missing - run Package first' -NoVsix
        & $case 'dirty' ([ordered]@{ version = '7.7.7'; commit = $sha; dirty = $true; changed = 3; built = 'x' }) 'the VSIX was not built from a clean tree'
        & $case 'unknown dirty' ([ordered]@{ version = '7.7.7'; commit = $null; dirty = $null; changed = $null; built = 'x' }) 'the VSIX was not built from a clean tree'
        & $case 'stale' ([ordered]@{ version = '7.7.6'; commit = $sha; dirty = $false; changed = 0; built = 'x' }) "the VSIX's stamp says version 7\.7\.6, not 7\.7\.7"
        & $case 'no commit' ([ordered]@{ version = '7.7.7'; commit = 'abc'; dirty = $false; changed = 0; built = 'x' }) "the VSIX's stamp has no commit"
        & $case 'commit not here' ([ordered]@{ version = '7.7.7'; commit = ('0' * 40); dirty = $false; changed = 0; built = 'x' }) 'commit 0{40} is not in this repo'
        # a stamp that names a real commit, but not the version commit
        Add-Content -LiteralPath (Join-Path $repo 'src\p02.ps1') -Value '# other'
        $null = Invoke-BuildGit $repo commit -q -a -m 'wip: not the version commit'
        $wip = Get-BuildSha $repo
        & $case 'wrong subject' ([ordered]@{ version = '7.7.7'; commit = $wip; dirty = $false; changed = 0; built = 'x' }) "commit $wip is 'wip: not the version commit', not a 'v7\.7\.7 - ' commit"
        # the subject is right, the loader says another version
        $lp = Join-Path $repo 'Chat-Session-Agent-Mk5.ps1'
        Write-BuildFile $lp ((Read-BuildFile $lp) -replace "ChatVersion = '7\.7\.7'", "ChatVersion = '7.7.8'")
        $null = Invoke-BuildGit $repo commit -q -a -m 'v7.7.7 - feat: the loader says 7.7.8'
        $mm = Get-BuildSha $repo
        & $case 'loader mismatch' ([ordered]@{ version = '7.7.7'; commit = $mm; dirty = $false; changed = 0; built = 'x' }) "Chat-Session-Agent-Mk5\.ps1 at $mm says version 7\.7\.8, not 7\.7\.7"
        # the loader is right again, the changelog has no heading for the version
        Write-BuildFile $lp ((Read-BuildFile $lp) -replace "ChatVersion = '7\.7\.8'", "ChatVersion = '7.7.7'")
        $cl = Join-Path $repo 'CHANGELOG.md'
        Write-BuildFile $cl ((Read-BuildFile $cl) -replace '## 7\.7\.7 ', '## 7.7.9 ')
        $null = Invoke-BuildGit $repo commit -q -a -m 'v7.7.7 - feat: the changelog has no heading'
        $cm = Get-BuildSha $repo
        & $case 'changelog mismatch' ([ordered]@{ version = '7.7.7'; commit = $cm; dirty = $false; changed = 0; built = 'x' }) "CHANGELOG\.md at $cm has no '## 7\.7\.7' heading"
        # a VSIX with no stamp at all
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        if (Test-Path -LiteralPath $vsix) { Remove-Item -LiteralPath $vsix -Force }
        $z = [IO.Compression.ZipFile]::Open($vsix, 'Create')
        try { $e = $z.CreateEntry('extension/package.json'); $sw = New-Object IO.StreamWriter ($e.Open()); $sw.Write('{"version":"7.7.7"}'); $sw.Dispose() } finally { $z.Dispose() }
        $p = Invoke-BuildPublish $w 'refuse-nostamp'
        $null = Assert-RealCheck $id ($p.Exit -eq 1 -and $p.Out -match 'publish: the VSIX has no build stamp' -and -not $p.Calls) "no stamp : 'the VSIX has no build stamp', nothing asked or opened ($(Get-BuildShort $p.Out 120))"
        $null = Assert-RealCheck $id (-not (Invoke-BuildGit $repo tag -l 'v*')) 'no tag was made by any refusal'
        if (Assert-RealGate $id 'tools/publish.ps1 on this checkout against a hand-edited dist/ VSIX') { Write-RealHand $id 'the real dist VSIX of this checkout is not touched by this script' }
    } }

$S['try-package-publish.5'] = @{ What = 'the Marketplace step: vsce show text read, the prompt when not listed (Explorer and the manage page as logged calls), then the tag with no y/N'; Run = {
        $id = 'try-package-publish.5'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        if (-not (Get-BuildPwsh)) { Write-RealFail $id 'pwsh 7 is not on PATH or at data/pwsh/pwsh.exe (sync-public.ps1 needs it)'; return }
        $w = New-BuildPackedWorld 'market'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha
        # the reader on captured vsce show text (npx may print before the JSON)
        $child = @"
`$ErrorActionPreference = 'Stop'
. '$($repo -replace "'", "''")\tools\publish.ps1'
'LIST ' + ((Read-MarketplaceVersions ('npm warn exec the package was not found' + [char]10 + '{ "versions": [ { "version": "7.7.6" }, { "version": "7.7.7" } ] }')) -join ',')
'NOJSON ' + [string]([object](Read-MarketplaceVersions 'ERROR not signed in') -eq `$null)
'NOVERS ' + [string]([object](Read-MarketplaceVersions '{ "name": "x" }') -eq `$null)
"@
        $f = Join-Path $sb.Out 'market-child.ps1'
        Write-BuildFile $f $child -Bom
        $r = Invoke-BuildScript $sb 'market-read' $f @() $repo
        $null = Assert-RealCheck $id ($r.Out -match '(?m)^LIST 7\.7\.6,7\.7\.7' -and $r.Out -match '(?m)^NOJSON True' -and $r.Out -match '(?m)^NOVERS True') "Read-MarketplaceVersions reads the captured text and answers null for what is not a listing ($(Get-TailText $r 160))"
        $show = Join-Path $sb.Out 'vsce-show.json'
        $listed = '{"name":"chat-session-agent-mk5","versions":[{"version":"7.7.7"},{"version":"7.7.6"}]}'
        $old = '{"name":"chat-session-agent-mk5","versions":[{"version":"7.7.6"}]}'
        # A: already listed - no browser, nothing asked, straight on to the tag
        Write-BuildFile $show $listed
        $p = Invoke-BuildPublish $w 'market-listed'
        $null = Assert-RealCheck $id ($p.Exit -eq 0 -and $p.Out -match 'Marketplace already lists 7\.7\.7' -and -not $p.Calls -and $p.Out -match '(?m)^pushed v7\.7\.7') "listed: no Explorer, no browser, no prompt, the tag pushed ($(Get-BuildShort $p.Out 160))"
        $null = Assert-RealCheck $id (((Invoke-BuildGit $repo ls-remote $w.Origin 'refs/tags/v7.7.7') -join ' ') -match $sha) 'listed: origin holds v7.7.7 at the stamped commit'
        # B: not listed - Explorer on the VSIX and the manage page, Enter asks again, the second finds it
        Write-BuildFile $show $old
        $seq = Join-Path $sb.Out 'show-seq.txt'
        [IO.File]::WriteAllLines($seq, [string[]]@($old, $listed))
        $p = Invoke-BuildPublish $w 'market-upload' @('', '') @{ BUILD_SHOW_SEQ = $seq }
        $calls = @($p.Calls -split "`r?`n" | Where-Object { $_ })
        $null = Assert-RealCheck $id ($calls[0] -match '^Start-Process explorer\.exe /select,"?.*Chat-Session-Agent-Mk5-7\.7\.7\.vsix' -and $calls[1] -match '^Start-Process https://marketplace\.visualstudio\.com/manage/publishers/redaechan$') "not listed: Explorer selects the VSIX and the manage page is opened (as logged calls: $(Get-BuildShort ($calls[0..1] -join ' / ') 200))"
        $null = Assert-RealCheck $id ($p.Out -match 'Marketplace does not list 7\.7\.7 yet - it may still be verifying' -and $p.Out -match 'Marketplace lists 7\.7\.7' -and $p.Out -match '(?m)^v7\.7\.7 is already on origin' -and $p.Exit -eq 0) "not listed: the first Enter finds it not there yet, the second finds it, then on to the tag ($(Get-BuildShort $p.Out 200))"
        # C: the Marketplace cannot be asked (vsce fails): counted as not listed; q quits
        $p = Invoke-BuildPublish $w 'market-down' @('q') @{ FAKE_VSCE_SHOW_EXIT = '1' }
        $null = Assert-RealCheck $id ($p.Exit -eq 1 -and $p.Out -match 'Marketplace: could not be asked \(no network\?\) - counted as not listed' -and $p.Calls -match 'Start-Process') "vsce failing: said as 'could not be asked', the page still opens, q quits with exit 1 ($(Get-BuildShort $p.Out 160))"
        $null = Assert-RealCheck $id ($p.Out -match 'vsce publish failed') "vsce publish failing (not signed in) is said before the hand upload ($(Get-BuildShort $p.Out 160))"
        # D: vsce publish signs in and publishes: no Explorer, no browser, straight on to the tag.
        # D and the fake vsce's publish branch check Publish-Marketplace (tools/publish.ps1,
        # commit 0c04a76), which went in without this rig: commit them with the rest of it.
        Write-BuildFile $show $old
        $npxLog = Join-Path $sb.Bin 'npx-calls.txt'
        if (Test-Path -LiteralPath $npxLog) { Remove-Item -LiteralPath $npxLog -Force }
        $p = Invoke-BuildPublish $w 'market-publish' @() @{ FAKE_VSCE_PUBLISH_EXIT = '0' }
        $npx = Read-BuildFile $npxLog
        $null = Assert-RealCheck $id ($p.Exit -eq 0 -and $p.Out -match 'Marketplace: published 7\.7\.7' -and -not $p.Calls -and $p.Out -match '(?m)^v7\.7\.7 is already on origin' -and $npx -match 'publish --azure-credential --packagePath \S*Chat-Session-Agent-Mk5-7\.7\.7\.vsix') "vsce publish: the stamped VSIX is published with --azure-credential, no Explorer, no browser, no prompt, then on to the tag ($(Get-BuildShort $p.Out 160))"
        if (Assert-RealGate $id 'publish.ps1 after az login: vsce publish --azure-credential uploads the real VSIX; or, failing, the hand upload on the manage page') { Write-RealHand $id 'the real Marketplace login, upload and verification delay are not run by this script' }
    } }

$S['try-package-publish.6'] = @{ What = 'the skip path to a release: s, tag and push to a bare origin, sync-public -Release to a bare public repo with a fake gh; then again at the same commit'; Run = {
        $id = 'try-package-publish.6'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        if (-not (Get-BuildPwsh)) { Write-RealFail $id 'pwsh 7 is not on PATH or at data/pwsh/pwsh.exe (sync-public.ps1 needs it)'; return }
        $w = New-BuildPackedWorld 'release'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha
        $resolved = Get-BuildResolvedPublic $repo
        $null = Assert-RealCheck $id ($resolved -like '*public.git*' -and $resolved -notlike '*github.com*') "the public URL resolves to the sandbox's bare repo before anything is pushed ($resolved)"
        # the Marketplace upload fails (vsce show says nothing): the page opens, s skips, the run goes on
        $p = Invoke-BuildPublish $w 'release-1' @('s')
        $t = $p.Out
        $null = Assert-RealCheck $id ($p.Calls -match 'Start-Process https://marketplace\.visualstudio\.com/manage/publishers/redaechan' -and $t -match 'Marketplace skipped: only the GitHub release carries 7\.7\.7') "the manage page is opened (logged), s skips: $(Get-BuildShort $t 160)"
        $null = Assert-RealCheck $id ($t -match '(?m)^tagged v7\.7\.7' -and $t -match '(?m)^pushed v7\.7\.7' -and (((Invoke-BuildGit $repo ls-remote $w.Origin 'refs/tags/v7.7.7') -join ' ') -match $sha)) 'the tag is made and pushed, origin holds it at the stamped commit'
        $null = Assert-RealCheck $id ($t -match '(?m)^pushed: v7\.7\.7 - ' -and $t -match 'public repo description and website set' -and $t -match 'released v7\.7\.7 on phal40lax78/cyberdeck-mk5, from the files uploaded by hand' -and $p.Exit -eq 0) "sync-public -Release ran in pwsh 7 and made the release ($(Get-BuildShort $t 220))"
        $pubFiles = @(Invoke-BuildGit $w.Public ls-tree '-r' --name-only main)
        $pubSubject = (@(Invoke-BuildGit $w.Public log -1 --format=%s main))[0]
        $null = Assert-RealCheck $id (($pubFiles -contains 'Chat-Session-Agent-Mk5.ps1') -and ($pubFiles -contains 'CHANGELOG.md') -and (@($pubFiles | Where-Object { $_ -like 'src/*.ps1' }).Count -ge 10) -and ($pubFiles -contains 'tools/sync-public.ps1') -and -not ($pubFiles | Where-Object { $_ -match '(^|/)SPEC\.md$|-spec\.md$|^\.github/workflows/(?!build\.yml$)|^(TESTING|FUTURE_WORK|DEFERRED|CLAUDE)\.md$' }) -and $pubSubject -match '^v7\.7\.7 - ') "the public repo got the public files only (src/*.ps1 and the source mirrored, no spec, planning doc or workflow but build.yml), commit '$pubSubject'"
        $gh = Join-Path $sb.Out 'gh-state'
        $relFile = Join-Path $gh 'rel-phal40lax78_cyberdeck_mk5-v7.7.7.txt'
        $rel = if (Test-Path -LiteralPath $relFile) { (Read-BuildFile $relFile) | ConvertFrom-Json } else { $null }
        $pubMain = ((Invoke-BuildGit $w.Public rev-parse main) -join '').Trim()
        $assets = if ($rel) { @(Get-ChildItem -LiteralPath $rel.assets -File | ForEach-Object { $_.Name }) } else { @() }
        $vsixAsset = if ($rel) { Join-Path $rel.assets 'chat-session-agent-mk5-7.7.7.vsix' } else { '' }
        $st = if ($vsixAsset -and (Test-Path -LiteralPath $vsixAsset)) { (Get-VsixText $vsixAsset 'extension/payload/build.json') | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($rel -and ($rel.args -contains '--target') -and ($rel.args -contains $pubMain) -and $rel.args -contains 'v7.7.7 - Scratch title' -and $assets -contains 'chat-session-agent-mk5-7.7.7.vsix' -and $assets -contains 'chatq-overlay-7.7.7-x86_64-pc-windows-msvc.zip' -and @($assets | Where-Object { $_ -like 'chatqd-*' }).Count -eq 0 -and $assets -contains 'SHA256SUMS') "the release: tag on the public commit, title from the changelog heading, assets $($assets -join ', ')"
        $null = Assert-RealCheck $id ($st -and $st.commit -eq $sha -and $st.dirty -eq $false -and $rel.notes -match 'Notes for 7\.7\.7' -and $rel.notes -notmatch 'older notes') "the release holds the stamped VSIX (clean, at the commit) and the changelog section for 7.7.7 only"
        $sums = if ($rel) { Read-BuildFile (Join-Path $rel.assets 'SHA256SUMS') } else { '' }
        $null = Assert-RealCheck $id ($sums -match 'chat-session-agent-mk5-7\.7\.7\.vsix' -and $sums -match 'chatq-overlay-7\.7\.7-x86_64-pc-windows-msvc\.zip') 'SHA256SUMS lists the VSIX and the exe''s zip'
        $made1 = @((Read-BuildFile (Join-Path $gh 'releases-created.txt')) -split "`r?`n" | Where-Object { $_ })
        # S68.4: again at the same commit
        $p2 = Invoke-BuildPublish $w 'release-2' @('s')
        $t2 = $p2.Out
        $made2 = @((Read-BuildFile (Join-Path $gh 'releases-created.txt')) -split "`r?`n" | Where-Object { $_ })
        $null = Assert-RealCheck $id ($t2 -match '(?m)^v7\.7\.7 is already on origin' -and $t2 -notmatch '(?m)^pushed v7\.7\.7' -and $t2 -notmatch '(?m)^tagged ') "again: the tag is already on origin and is not pushed again ($(Get-BuildShort $t2 160))"
        $null = Assert-RealCheck $id ($t2 -match 'public repo already current' -and $t2 -match 'v7\.7\.7 is already released on phal40lax78/cyberdeck-mk5' -and $made1.Count -eq 1 -and $made2.Count -eq 1 -and $p2.Exit -eq 0) "again: sync-public finds the public repo current and leaves the existing release alone (releases made: $($made1.Count) then $($made2.Count))"
        if (Assert-RealGate $id 'publish.ps1 against the real origin, GitHub and Marketplace') { Write-RealHand $id 'a real public GitHub release and a real failing Marketplace upload are not run by this script' }
    } }

function Get-WorkflowRun {
    # the "run: |" script of the step with this name in a workflow's text, dedented, or $null
    param([string]$Yaml, [string]$StepName)
    $lines = @($Yaml -split "`r?`n")
    $i = -1
    for ($k = 0; $k -lt $lines.Count; $k++) { if ($lines[$k] -match "^\s*- name: $([regex]::Escape($StepName))\s*$") { $i = $k; break } }
    if ($i -lt 0) { return $null }
    $j = -1
    for ($k = $i + 1; $k -lt $lines.Count; $k++) {
        if ($lines[$k] -match '^\s*run: \|\s*$') { $j = $k; break }
        if ($lines[$k] -match '^\s*- ') { return $null }
    }
    if ($j -lt 0) { return $null }
    $runIndent = ([regex]::Match($lines[$j], '^\s*')).Length
    $body = New-Object System.Collections.Generic.List[string]
    for ($k = $j + 1; $k -lt $lines.Count; $k++) {
        $l = $lines[$k]
        if ($l.Trim() -eq '') { $body.Add(''); continue }
        if (([regex]::Match($l, '^\s*')).Length -le $runIndent) { break }
        $body.Add($l)
    }
    $first = @($body | Where-Object { $_ -ne '' })[0]
    $strip = ([regex]::Match($first, '^\s*')).Length
    return (($body | ForEach-Object { if ($_.Length -ge $strip) { $_.Substring($strip) } else { $_ } }) -join "`r`n")
}

$S['release-pipeline.1'] = @{ What = 'the v* tag workflow: its triggers and gates read, its tag/changelog, assets and release steps run for real in pwsh 7 with a fake gh'; Run = {
        $id = 'release-pipeline.1'
        if (-not (Get-BuildNode)) { Write-RealFail $id 'node is not on PATH'; return }
        $p7 = Get-BuildPwsh
        if (-not $p7) { Write-RealFail $id 'pwsh 7 is not on PATH or at data/pwsh/pwsh.exe (the workflow steps run in pwsh)'; return }
        $yml = Read-BuildFile (Join-Path $script:RealRoot '.github\workflows\publish.yml')
        $null = Assert-RealCheck $id ($yml -match "(?ms)^on:\s*\r?\n\s+push:\s*\r?\n\s+tags: \['v\*'\]\s*\r?\n\s+workflow_dispatch:" -and $yml -match '(?m)^  test:\s*\r?\n\s+permissions:' -and $yml -match '(?m)^    needs: test\s*\r?\n\s+runs-on:' -and $yml -match '(?m)^    environment: marketplace') 'a v* tag push and a run by hand both run the tests, then publish, only where they passed, in the marketplace environment'
        foreach ($step in 'Publish', 'GitHub release', 'Tag, version and changelog agree') {
            $m = [regex]::Match($yml, "(?ms)- name: $([regex]::Escape($step))\s*\r?\n\s+if: ([^\r\n]+)")
            $null = Assert-RealCheck $id ($m.Success -and $m.Groups[1].Value -eq "github.event_name == 'push'") "the '$step' step runs only on a tag push (a run by hand publishes nothing)"
        }
        $null = Assert-RealCheck $id ($yml -match "(?m)- uses: actions/upload-artifact@v\d+\s*\r?\n\s+if: github\.event_name != 'push'\s*\r?\n\s+with:\s*\r?\n\s+name: release-assets" -and $yml.IndexOf('name: release-assets') -lt $yml.IndexOf('azure/login@') -and -not (Test-Path -LiteralPath (Join-Path $script:RealRoot '.github\workflows\release.yml'))) 'a run by hand keeps the assets as the artifact release-assets, before the sign-in; there is no second workflow that names them'
        $null = Assert-RealCheck $id ($yml -match 'vsce@3 publish --azure-credential --packagePath' -and $yml -match 'gh release create \$env:TAG' -and $yml -match "(?m)CHATQ_REQUIRE_BIN: '1'\s*$") "the Marketplace publish takes the package built in the run and the release is made from the same files; the package must hold both exes"
        $tagStep = Get-WorkflowRun $yml 'Tag, version and changelog agree'
        $assetStep = Get-WorkflowRun $yml 'Release assets'
        $relStep = Get-WorkflowRun $yml 'GitHub release'
        $null = Assert-RealCheck $id ($tagStep -and $assetStep -and $relStep) 'the three run blocks were found in the workflow text'
        if (-not ($tagStep -and $assetStep -and $relStep)) { return }
        $w = New-BuildWorld 'pipeline'
        $sb = $w.Sb; $repo = $w.Repo; $sha = $w.Sha
        $runner = Join-Path $sb.Root 'runner-temp'
        $null = New-Item -ItemType Directory -Path $runner -Force
        $tagPs = Join-Path $sb.Out 'tag-step.ps1'
        $assetPs = Join-Path $sb.Out 'assets-step.ps1'
        $relPs = Join-Path $sb.Out 'release-step.ps1'
        Write-BuildFile $tagPs $tagStep -Bom
        # the runner puts this line before a pwsh step's own
        Write-BuildFile $assetPs ("`$ErrorActionPreference = 'stop'`r`n" + $assetStep) -Bom
        Write-BuildFile $relPs $relStep -Bom
        $genv = Join-Path $sb.Out 'github-env.txt'
        $envBase = @{ RUNNER_TEMP = $runner; GITHUB_ENV = $genv }
        # the tag matches package.json and the changelog: the notes are the section, the title the heading
        $e = $envBase.Clone(); $e.TAG = 'v7.7.7'
        $r = Invoke-BuildScript $sb 'tag-ok' $tagPs @() $repo -Env $e -Pwsh
        $notes = Read-BuildFile (Join-Path $runner 'notes.md')
        $genvText = Read-BuildFile $genv
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $notes -eq 'Notes for 7.7.7.' -and $genvText -match '(?m)^RELEASE_TITLE=v7\.7\.7 - Scratch title') "tag v7.7.7: notes.md is the version's changelog section only, RELEASE_TITLE = 'v7.7.7 - Scratch title' ($(Get-TailText $r 120))"
        $e.TAG = 'v7.7.8'
        $r = Invoke-BuildScript $sb 'tag-bad' $tagPs @() $repo -Env $e -Pwsh
        $null = Assert-RealCheck $id ($r.Exit -ne 0 -and ($r.Out + $r.Err) -match 'tag v7\.7\.8 is not v7\.7\.7, the version in extension/package.json') "a tag that is not the package.json version stops the run ($(Get-TailText $r 120))"
        $cl = Join-Path $repo 'CHANGELOG.md'
        $keep = Read-BuildFile $cl
        Write-BuildFile $cl ($keep -replace '## 7\.7\.7 ', '## 7.7.9 ')
        $e.TAG = 'v7.7.7'
        $r = Invoke-BuildScript $sb 'tag-nolog' $tagPs @() $repo -Env $e -Pwsh
        $null = Assert-RealCheck $id ($r.Exit -ne 0 -and ($r.Out + $r.Err) -match "CHANGELOG\.md has no '## 7\.7\.7' section") "a version with no changelog section stops the run before anything leaves the runner ($(Get-TailText $r 120))"
        Write-BuildFile $cl $keep
        # the package the run builds (the real pack.ps1, Tree: the committed tree) and the exe as the build job leaves it
        $r = Invoke-BuildScript $sb 'pack' (Join-Path $repo 'tools\pack.ps1') @('-From', 'Tree') $repo
        $vsix = Join-Path $repo 'data\try\Chat-Session-Agent-Mk5-7.7.7.vsix'
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and (Test-Path -LiteralPath $vsix)) "the package for the release step was built ($(Get-TailText $r 100))"
        Copy-Item -LiteralPath $vsix -Destination (Join-Path $repo 'extension\Chat-Session-Agent-Mk5-7.7.7.vsix')
        $ov = Join-Path $runner 'overlay'
        $null = New-Item -ItemType Directory -Path $ov -Force
        Write-BuildFile (Join-Path $ov 'THIRD-PARTY-NOTICES.html') '<html>notices</html>'
        # no exe: the step stops rather than make a release without it
        $out = Join-Path $runner 'out'
        $e = $envBase.Clone(); $e.TAG = 'main'
        $r = Invoke-BuildScript $sb 'assets-none' $assetPs @() $repo -Env $e -Pwsh
        $null = Assert-RealCheck $id ($r.Exit -ne 0 -and -not (Test-Path -LiteralPath (Join-Path $out 'SHA256SUMS'))) "with no chatq-overlay.exe the assets step fails and writes no SHA256SUMS ($(Get-TailText $r 120))"
        if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
        Copy-Item -LiteralPath (Get-StubExe '7.7.7') -Destination (Join-Path $ov 'chatq-overlay.exe')
        # a run by hand: the ref is a branch, and the assets are listed all the same
        $r = Invoke-BuildScript $sb 'assets' $assetPs @() $repo -Env $e -Pwsh
        $ovZip = Join-Path $out 'chatq-overlay-7.7.7-x86_64-pc-windows-msvc.zip'
        $inOv = if (Test-Path -LiteralPath $ovZip) { $z = [IO.Compression.ZipFile]::OpenRead($ovZip); try { @($z.Entries | ForEach-Object { $_.FullName } | Sort-Object) -join ',' } finally { $z.Dispose() } } else { '' }
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and @($r.Out -split "`r?`n" | Where-Object { $_ -match '^[0-9a-f]{64}  \S+$' }).Count -eq 2 -and $inOv -eq 'chatq-overlay.exe,THIRD-PARTY-NOTICES.html') "run by hand on a branch, the assets step lists the VSIX and the zip with their hashes; the zip holds chatq-overlay.exe and the notices ($inOv; $(Get-TailText $r 300))"
        $e = $envBase.Clone(); $e.TAG = 'v7.7.7'; $e.RELEASE_TITLE = 'v7.7.7 - Scratch title'
        $r = Invoke-BuildScript $sb 'release' $relPs @() $repo -Env $e -Pwsh
        $gh = Join-Path $sb.Out 'gh-state'
        $relFile = Join-Path $gh 'rel-none-v7.7.7.txt'
        $rel = if (Test-Path -LiteralPath $relFile) { (Read-BuildFile $relFile) | ConvertFrom-Json } else { $null }
        $assets = if ($rel) { @(Get-ChildItem -LiteralPath $rel.assets -File | ForEach-Object { $_.Name }) } else { @() }
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $rel -and $assets -contains 'Chat-Session-Agent-Mk5-7.7.7.vsix' -and $assets -contains 'chatq-overlay-7.7.7-x86_64-pc-windows-msvc.zip' -and $assets -contains 'SHA256SUMS' -and $assets.Count -eq 3 -and $rel.args -contains 'v7.7.7 - Scratch title') "the release step makes 'gh release create v7.7.7' with the VSIX, the exe's zip and SHA256SUMS, and the title ($($assets -join ', '); $(Get-TailText $r 100))"
        $sums = if ($rel) { Read-BuildFile (Join-Path $rel.assets 'SHA256SUMS') } else { '' }
        $vsixHash = if ($rel) { (Get-FileHash -LiteralPath (Join-Path $rel.assets 'Chat-Session-Agent-Mk5-7.7.7.vsix') -Algorithm SHA256).Hash.ToLowerInvariant() } else { '' }
        $st = if ($rel) { (Get-VsixText (Join-Path $rel.assets 'Chat-Session-Agent-Mk5-7.7.7.vsix') 'extension/payload/build.json') | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck $id ($sums -match "(?m)^$vsixHash  Chat-Session-Agent-Mk5-7\.7\.7\.vsix$" -and $rel.notes -eq 'Notes for 7.7.7.' -and $st -and $st.version -eq '7.7.7' -and $st.commit -eq $sha) "SHA256SUMS holds the VSIX's own hash, the notes are the changelog section, the VSIX's stamp says 7.7.7 at the commit"
        Write-RealHand $id 'the real run after a tag (gh release view on the private repo, vsce show for the Marketplace version, the publisher profile id as a member) needs a real tag push and the Azure sign-in: by hand'
        if (Assert-RealGate $id 'gh release view v<v> -R <repo>; npx @vscode/vsce@3 show redaechan.chat-session-agent-mk5 --json') { Write-RealHand $id 'the real gh and vsce are not called by this script' }
    } }

function New-BuildMainZip {
    # a GitHub-style zip of this checkout's own loader and parts: one top folder, cyberdeck-mk5-main/
    param([string]$Path)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Force }
    $z = [IO.Compression.ZipFile]::Open($Path, 'Create')
    try {
        $root = $script:RealRoot
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, (Join-Path $root 'Chat-Session-Agent-Mk5.ps1'), 'cyberdeck-mk5-main/Chat-Session-Agent-Mk5.ps1')
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter *.ps1 -File)) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $f.FullName, 'cyberdeck-mk5-main/src/' + $f.Name)
        }
    }
    finally { $z.Dispose() }
    return $Path
}

function New-BuildRelease {
    # a GitHub release's files for install.ps1, as publish.yml names them: the one exe zipped with the notices, and SHA256SUMS
    param([string]$Dir, [string]$Version, [string]$Exe)
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $null = New-Item -ItemType Directory -Path $Dir -Force
    $html = Join-Path (Split-Path -Parent $Dir) 'THIRD-PARTY-NOTICES.html'
    Write-BuildFile $html '<html>notices</html>'
    $p = Join-Path $Dir "chatq-overlay-$Version-x86_64-pc-windows-msvc.zip"
    if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    $z = [IO.Compression.ZipFile]::Open($p, 'Create')
    try {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $Exe, 'chatq-overlay.exe')
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $html, 'THIRD-PARTY-NOTICES.html')
    }
    finally { $z.Dispose() }
    Write-BuildFile (Join-Path $Dir 'SHA256SUMS') "$((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant())  $(Split-Path -Leaf $p)`n"
}

function Get-RealProfileStamp([string]$docs) {
    # this user's own profile files: path, length and write time - read only, to show nothing wrote them
    if (-not $docs) { return 'no documents folder' }
    $o = foreach ($ed in 'WindowsPowerShell', 'PowerShell') {
        $p = Join-Path (Join-Path $docs $ed) 'Microsoft.PowerShell_profile.ps1'
        if (Test-Path -LiteralPath $p) { $i = Get-Item -LiteralPath $p; "$p|$($i.Length)|$($i.LastWriteTimeUtc.Ticks)" } else { "$p|absent" }
    }
    return ($o -join ';')
}

$S['installer.1'] = @{ What = 'install.ps1 from a local GitHub-style zip in 5.1 and pwsh 7: downloading line, folder with loader and parts, data/download gone, chat works, a sandbox profile; both exes from a local release, a bad hash, a missing one, no release, an exe in use, old versions pruned'; Run = {
        $id = 'installer.1'
        $zip = New-BuildMainZip (Join-Path (Join-Path $script:BR '_zip') 'main.zip')
        $realDocs = [Environment]::GetFolderPath('MyDocuments'); $realBefore = Get-RealProfileStamp $realDocs
        $loaderText = Read-BuildFile (Join-Path $script:RealRoot 'Chat-Session-Agent-Mk5.ps1')
        $ver = [regex]::Match($loaderText, '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
        $nSrc = @(Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'src') -Filter *.ps1 -File).Count
        $null = Assert-RealCheck $id ($ver -and $nSrc -ge 10 -and (Test-Path -LiteralPath $zip)) "the local zip holds the loader ($ver) and $nSrc parts"
        $exe = Get-StubExe $ver
        $tri = 'x86_64-pc-windows-msvc'
        $editions = New-Object System.Collections.ArrayList
        [void]$editions.Add(@('installer-51', $false, 'Windows PowerShell 5.1'))
        if (Get-BuildPwsh) { [void]$editions.Add(@('installer-7', $true, 'PowerShell 7')) }
        else { Write-RealHand $id 'no pwsh 7 on PATH or at data/pwsh/pwsh.exe: the PowerShell 7 half is not run' }
        foreach ($ed in $editions) {
            $sb = New-RealSandbox $ed[0] -NoTool
            Use-RealStubs $sb
            Initialize-BuildHome $sb
            $dir = Join-Path $sb.Root 'folder'
            $p7 = [bool]$ed[1]
            $prof = Join-Path $sb.Home 'my-profile\Microsoft.PowerShell_profile.ps1'
            $child = @"
`$global:PROFILE = '$($prof -replace "'", "''")'
function Invoke-WebRequest { param([Parameter(Position = 0)][string]`$Uri, [string]`$OutFile, [switch]`$UseBasicParsing); Write-Output "WEB `$Uri"
    if (`$Uri -like '*/archive/*') { Copy-Item -LiteralPath `$env:BUILD_LOCAL_ZIP -Destination `$OutFile -Force; return }
    `$f = Join-Path `$env:BUILD_LOCAL_REL (`$Uri -split '/')[-1]
    if (-not (Test-Path -LiteralPath `$f)) { throw 'The remote server returned an error: (404) Not Found.' }
    Copy-Item -LiteralPath `$f -Destination `$OutFile -Force }
if (`$env:BUILD_CD) { Set-Location -LiteralPath `$env:BUILD_CD }
. '$($script:RealRoot -replace "'", "''")\install.ps1'
'AFTER chatfn=' + [bool](Get-Command chat -CommandType Function -EA SilentlyContinue)
'ENGINE ' + (Get-ChatqWatcherEngine).Engine
'LEFT ' + (@('v', 'sums', 'why', 'put', 'hash', 'target' | Where-Object { Test-Path "variable:`$_" }) -join ',') + ' eap=' + `$ErrorActionPreference
'CHAT ' + ((chat *>&1 | Out-String) -replace '\s+', ' ')
"@
            $f = Join-Path $sb.Out 'install-child.ps1'
            Write-BuildFile $f $child -Bom
            $env1 = @{ CHAT_MANAGER_DIR = $dir; BUILD_LOCAL_ZIP = $zip; BUILD_LOCAL_REL = (Join-Path $sb.Root 'no-release'); CHATQ_NATIVE_SEAMS = $sb.Seams }
            $r = Invoke-BuildScript $sb 'install' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $t = $r.Out
            $null = Assert-RealCheck $id ($t -match 'WEB https://github\.com/phal40lax78/cyberdeck-mk5/archive/refs/heads/main\.zip' -and $t -match [regex]::Escape("downloading Cyberdeck Mk.5 -> $dir")) "$($ed[2]): it says downloading, to the folder named by CHAT_MANAGER_DIR ($(Get-TailText $r 120))"
            $got = @(Get-ChildItem -LiteralPath (Join-Path $dir 'src') -Filter *.ps1 -File -EA SilentlyContinue).Count
            $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $dir 'Chat-Session-Agent-Mk5.ps1')) -and $got -eq $nSrc -and -not (Test-Path -LiteralPath (Join-Path $dir 'data\download'))) "$($ed[2]): the folder holds the loader and all $nSrc parts and data/download is gone ($got parts)"
            $pt = Read-BuildFile $prof
            $null = Assert-RealCheck $id ($t -match '(?m)^\s+installed' -and $pt.IndexOf((Join-Path $dir 'Chat-Session-Agent-Mk5.ps1'), [StringComparison]::OrdinalIgnoreCase) -ge 0 -and $t -match "version $([regex]::Escape($ver))") "$($ed[2]): chatinstall wrote the dot-source line into the sandbox profile, version $ver"
            $null = Assert-RealCheck $id ($t -match 'AFTER chatfn=True' -and $t -match 'CHAT .*find and delete.*chatinstall.*Cyberdeck Mk\.5 ' -and $t -match [regex]::Escape($dir)) "$($ed[2]): chat is defined in the session and prints its cheat sheet with the folder"
            $null = Assert-RealCheck $id ($t -match "no overlay on this PC for $([regex]::Escape($ver))" -and $t -match 'native watcher unavailable - the PowerShell watcher runs' -and $t -match 'overlay unavailable' -and $t -match "no release $([regex]::Escape($ver)) to download from: .*404" -and $t -match 'ENGINE ps' -and -not (Test-Path -LiteralPath (Join-Path $dir 'bin'))) "$($ed[2]): no release of the version yet: both exes said unavailable and why, the scripts installed all the same, the PowerShell watcher picked ($(Get-TailText $r 200))"
            $null = Assert-RealCheck $id ($t -match '(?m)^LEFT  eap=Continue') "$($ed[2]): the installer leaves none of its variables and the session's `$ErrorActionPreference as it was"
            # the same again: an update over an install. The version's folder is there with no exe in it, so the old one's is not pruned
            $null = New-Item -ItemType Directory -Path (Join-Path $dir "bin\$ver\$tri") -Force
            Write-BuildFile (Join-Path $dir "bin\0.0.1\$tri\chatqd.exe") 'old 0.0.1'
            $r2 = Invoke-BuildScript $sb 'install-again' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $null = Assert-RealCheck $id ($r2.Out -match 'already installed' -and $r2.Out -match "version $([regex]::Escape($ver)) - unchanged" -and @((Read-BuildFile $prof) -split "`r?`n" | Where-Object { $_ -match 'Chat-Session-Agent-Mk5' }).Count -eq 1) "$($ed[2]): again over the folder: 'already installed', 'unchanged', one profile line"
            $null = Assert-RealCheck $id (Test-Path -LiteralPath (Join-Path $dir "bin\0.0.1\$tri\chatqd.exe")) "$($ed[2]): with no exe of this version in, an old version's stays"
            # the release is there: old versions in bin/, one with an exe held as a running one is, a build of one's own, and an older stable copy
            $rel = Join-Path $sb.Root 'release'
            New-BuildRelease $rel $ver $exe
            $env1.BUILD_LOCAL_REL = $rel
            $bin = Join-Path $dir 'bin'
            foreach ($o in '0.0.1', '0.0.2', 'mine', 'current') { Write-BuildFile (Join-Path $bin "$o\$tri\chatqd.exe") "old $o" }
            $held = [System.IO.File]::Open((Join-Path $bin "0.0.2\$tri\chatqd.exe"), 'Open', 'Read', 'Read')
            try { $r3 = Invoke-BuildScript $sb 'install-exes' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300 }
            finally { $held.Dispose() }
            $want = (Get-FileHash -LiteralPath $exe).Hash
            $same = @(foreach ($d in $ver, 'current') { foreach ($n in 'chatqd', 'chatq-overlay') { $x = Join-Path $bin "$d\$tri\$n.exe"; if ((Test-Path -LiteralPath $x) -and (Get-FileHash -LiteralPath $x).Hash -eq $want) { "$d/$n" } } })
            $null = Assert-RealCheck $id ($same.Count -eq 4 -and (Test-Path -LiteralPath (Join-Path $bin "$ver\$tri\THIRD-PARTY-NOTICES.html")) -and $r3.Out -match "WEB https://github\.com/phal40lax78/cyberdeck-mk5/releases/download/v$([regex]::Escape($ver))/chatq-overlay-$([regex]::Escape($ver))-$tri\.zip" -and $r3.Out -notmatch 'unavailable|no overlay on this PC|could not') "$($ed[2]): with a release both exes are in bin/$ver with the notices, and in bin/current ($($same -join ', '); $(Get-TailText $r3 200))"
            $null = Assert-RealCheck $id ($r3.Out -match 'ENGINE native') "$($ed[2]): the watcher picked is chatqd"
            $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath (Join-Path $bin '0.0.1')) -and (Test-Path -LiteralPath (Join-Path $bin "0.0.2\$tri\chatqd.exe")) -and $r3.Out -match 'kept bin\\0\.0\.2, in use' -and (Test-Path -LiteralPath (Join-Path $bin 'mine')) -and -not @(Get-ChildItem -LiteralPath $bin -Recurse -File | Where-Object { $_.Name -match '\.old-\d|\.new$' }).Count) "$($ed[2]): an old version's folder goes, one with an exe in use and one not named a version stay, nothing set aside is left"
            # the version's own exe differs and runs: a real process of it, which Windows lets be renamed and not written over
            $run = Join-Path $bin "$ver\$tri\chatqd.exe"
            Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $run -Force
            $pr = Start-Process -FilePath $run -ArgumentList '-n', '300', '127.0.0.1' -PassThru -WindowStyle Hidden
            try {
                $r4 = Invoke-BuildScript $sb 'install-running' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
                $null = Assert-RealCheck $id (-not $pr.HasExited -and (Get-FileHash -LiteralPath $run).Hash -eq $want -and (Test-Path -LiteralPath (Join-Path $bin "$ver\$tri\chatqd.old-1.exe")) -and $r4.Out -notmatch 'unavailable') "$($ed[2]): a chatqd.exe that runs is set aside, not stopped, and the release's put in its place ($(Get-TailText $r4 200))"
            }
            finally { try { if (-not $pr.HasExited) { $pr.Kill() } } catch {} }
            # the download fails over an install that has both exes
            $env1.BUILD_LOCAL_REL = Join-Path $sb.Root 'no-release'
            $r7 = Invoke-BuildScript $sb 'install-kept' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $env1.BUILD_LOCAL_REL = $rel
            $null = Assert-RealCheck $id (@([regex]::Matches($r7.Out, 'not downloaded again - the one already here stays')).Count -eq 2 -and $r7.Out -notmatch 'unavailable' -and $r7.Out -match 'ENGINE native') "$($ed[2]): a failed download over both exes says they stay, and chatqd is still the watcher ($(Get-TailText $r7 200))"
            # the zip is not what SHA256SUMS says: on a fresh folder neither name is put
            $dir2 = Join-Path $sb.Root 'folder-bad'
            $env1.CHAT_MANAGER_DIR = $dir2
            [System.IO.File]::AppendAllText((Join-Path $rel "chatq-overlay-$ver-$tri.zip"), 'x')
            $r5 = Invoke-BuildScript $sb 'install-badhash' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $null = Assert-RealCheck $id ($r5.Out -match 'native watcher unavailable' -and $r5.Out -match 'overlay unavailable' -and $r5.Out -match 'chatq-overlay-\S+\.zip is not what SHA256SUMS says' -and $r5.Out -match 'ENGINE ps' -and (Test-Path -LiteralPath (Join-Path $dir2 'Chat-Session-Agent-Mk5.ps1')) -and -not @(Get-ChildItem -LiteralPath $dir2 -Recurse -File -Filter *.exe).Count) "$($ed[2]): a zip whose hash is wrong is not installed, the scripts are, and the PowerShell watcher is picked ($(Get-TailText $r5 200))"
            # a release that has a chatqd zip too, as one a loader not yet released names: its chatq-overlay is the panel alone
            New-BuildRelease $rel $ver $exe
            [System.IO.File]::AppendAllText((Join-Path $rel 'SHA256SUMS'), "$('0' * 64)  chatqd-$ver-$tri.zip`n")
            $dir4 = Join-Path $sb.Root 'folder-two'
            $env1.CHAT_MANAGER_DIR = $dir4
            $r8 = Invoke-BuildScript $sb 'install-two' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $put = @(Get-ChildItem -LiteralPath $dir4 -Recurse -File -Filter *.exe | ForEach-Object Name | Sort-Object -Unique) -join ','
            $null = Assert-RealCheck $id ($put -eq 'chatq-overlay.exe' -and $r8.Out -match 'native watcher unavailable' -and $r8.Out -match 'the panel alone' -and $r8.Out -notmatch 'overlay unavailable' -and $r8.Out -match 'ENGINE ps') "$($ed[2]): a release with a chatqd zip of its own gives the panel and no chatqd.exe ($put; $(Get-TailText $r8 200))"
            # a release with no such zip. The folder is named from PowerShell's current one, which is not the process's
            $env1.BUILD_CD = Join-Path $sb.Root 'sub'
            $null = New-Item -ItemType Directory -Path $env1.BUILD_CD -Force
            $dir3 = Join-Path $env1.BUILD_CD 'folder-none'
            $env1.CHAT_MANAGER_DIR = 'folder-none'
            Write-BuildFile (Join-Path $rel 'SHA256SUMS') "$('0' * 64)  Chat-Session-Agent-Mk5-$ver.vsix`n"
            $r6 = Invoke-BuildScript $sb 'install-noasset' $f @() $sb.Root -Env $env1 -Pwsh:$p7 -TimeoutSec 300
            $null = Assert-RealCheck $id ($r6.Out -match "release $([regex]::Escape($ver)) has no chatq-overlay-" -and $r6.Out -match 'ENGINE ps' -and (Test-Path -LiteralPath (Join-Path $dir3 'Chat-Session-Agent-Mk5.ps1')) -and -not @(Get-ChildItem -LiteralPath $dir3 -Recurse -File -Filter *.exe).Count) "$($ed[2]): a release with no chatq-overlay zip gives the scripts and the PowerShell watcher, in a folder CHAT_MANAGER_DIR names relatively ($(Get-TailText $r6 200))"
        }
        $null = Assert-RealCheck $id ((Get-RealProfileStamp $realDocs) -eq $realBefore) "this user's own PowerShell profiles were not written ($realBefore)"
        Write-RealHand $id "whether GitHub's main.zip and raw.githubusercontent.com's install.ps1 serve the new version after a push, and the release's files download: no network call is made by this script"
        if (Assert-RealGate $id 'iex (irm https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/install.ps1) with CHAT_MANAGER_DIR on an empty folder') { Write-RealHand $id 'the real download is not run by this script' }
    } }

# --- the overlay's start by itself (S23.13) and the panel exe's absence (S64) -------------

function Get-AutoPrelude {
    # child text after the tool loads: Write-Host logged with its colour (and still said), the overlay's launch and
    # the sign-in time standing in, and W <tag>: what Start-ChatOverlayAuto says
    param($Sandbox, [switch]$Spawn)
    $t = @'
$global:PROFILE = '@PROFILE@'
function Write-Host {
    param([Parameter(ValueFromRemainingArguments = $true)]$Object, $ForegroundColor, [switch]$NoNewline)
    Add-Content -LiteralPath '@HOSTLOG@' -Value ('[' + $ForegroundColor + '] ' + ($Object -join ' '))
    Microsoft.PowerShell.Utility\Write-Host @PSBoundParameters
}
$global:SI = 1700000000000
$script:ChatqSignInSeam = { [int64]$global:SI }
function W([string]$Tag) { 'W|' + $Tag + '|' + ((Start-ChatOverlayAuto) -join ',') }
'@
    if ($Spawn) { $t += "`r`n" + '$script:ChatOverlaySpawn = { param($Open, $exe, $kind) Add-Content -LiteralPath ''@SPAWNLOG@'' -Value (''spawn '' + $kind + '' '' + $exe); $true }' }
    $prof = (Get-BuildSandboxProfile $Sandbox).Ps51
    return $t.Replace('@PROFILE@', $prof.Replace("'", "''")).Replace('@HOSTLOG@', (Join-Path $Sandbox.Capture 'host.txt').Replace("'", "''")).Replace('@SPAWNLOG@', (Join-Path $Sandbox.Capture 'spawn.txt').Replace("'", "''"))
}

function Get-AutoWords($r) {
    # "W|tag|word" lines of a child as an ordered table
    $o = [ordered]@{}
    foreach ($l in ($r.Out -split "`r?`n")) { if ($l -match '^W\|([^|]+)\|(.*)$') { $o[$Matches[1]] = $Matches[2].Trim() } }
    return $o
}

$S['overlay-autostart.1'] = @{ What = 'chatoverlay -AutoStart on|off|vscode and -Stop with Start-ChatOverlayAuto: its four words, the close kept against this sign-in only, a start by name clearing it, a running overlay told to stop'; Run = {
        $id = 'overlay-autostart.1'
        $sb = New-RealSandbox 'autostart'
        Use-RealStubs $sb
        Initialize-BuildHome $sb
        $spawnLog = Join-Path $sb.Capture 'spawn.txt'
        $hostLog = Join-Path $sb.Capture 'host.txt'
        $cmdA = @'
W 'default'
chatoverlay -AutoStart off | Out-Null
W 'off'
chatoverlay -AutoStart on | Out-Null
W 'on'
chatoverlay -Stop | Out-Null
'STATE|closed|' + ((Get-Content -LiteralPath $script:ChatOverlayStatePath -Raw) -replace '\s+', ' ')
W 'closed'
$global:SI += 60000
W 'next-signin'
chatoverlay -Stop | Out-Null
W 'closed-again'
chatoverlay -AutoStart on | Out-Null
'STATE|cleared|' + ((Get-Content -LiteralPath $script:ChatOverlayStatePath -Raw) -replace '\s+', ' ')
W 'on-again'
chatoverlay -AutoStart vscode | Out-Null
W 'vscode'
'CFG|' + ((Get-Content -LiteralPath $script:ChatqConfigPath -Raw) -replace '\s+', ' ')
'@
        $r = Invoke-RealPs -Sandbox $sb -Name 'auto-a' -Command ((Get-AutoPrelude $sb -Spawn) + "`r`n" + $cmdA) -TimeoutSec 240
        $w = Get-AutoWords $r
        $null = Assert-RealCheck $id ($r.Exit -eq 0 -and $w.Count -ge 8) "the child ran to its end and said $($w.Count) words (exit $($r.Exit) $(Get-TailText $r 200))"
        $null = Assert-RealCheck $id ($w['default'] -eq 'started') "no config.json, on Windows: Start-ChatOverlayAuto says started ($($w['default']))"
        $null = Assert-RealCheck $id ($w['off'] -eq 'off' -and $w['on'] -eq 'started') "-AutoStart off says off, -AutoStart on says started ($($w['off']) / $($w['on']))"
        $spawns = @(if (Test-Path -LiteralPath $spawnLog) { Get-Content -LiteralPath $spawnLog })
        $stateClosed = [regex]::Match($r.Out, 'STATE\|closed\|(.*)').Groups[1].Value
        $null = Assert-RealCheck $id ($stateClosed -match '"closedSignIn":\s*1700000000000') "chatoverlay -Stop with no overlay running keeps the close against this sign-in: overlay-state.json $(Get-BuildShort $stateClosed 100)"
        $null = Assert-RealCheck $id ($w['closed'] -eq 'off') "closed by hand this sign-in: the auto start says off and starts nothing ($($w['closed']))"
        $null = Assert-RealCheck $id ($w['next-signin'] -eq 'started') "a sign-in 60 s later: the close holds nothing and it starts again ($($w['next-signin']))"
        $stateClear = [regex]::Match($r.Out, 'STATE\|cleared\|(.*)').Groups[1].Value
        $null = Assert-RealCheck $id ($w['closed-again'] -eq 'off' -and $stateClear -notmatch '"closedSignIn":\s*\d' -and $w['on-again'] -eq 'started') "closed again, then -AutoStart on by name: the mark is cleared and the overlay starts ($($w['closed-again']) / $($w['on-again']); state $(Get-BuildShort $stateClear 80))"
        $cfg = [regex]::Match($r.Out, 'CFG\|(.*)').Groups[1].Value
        $null = Assert-RealCheck $id ($w['vscode'] -eq 'started' -and $cfg -match '"autoStart":\s*"vscode"') "-AutoStart vscode is kept as that word in config.json and still starts in a VS Code window ($($w['vscode']); $(Get-BuildShort $cfg 100))"
        $null = Assert-RealCheck $id ($spawns.Count -eq 5) "the launch was asked for exactly 5 times (default, on, next-signin, on-again, vscode) and nothing real was started ($($spawns.Count))"
        $said = @(if (Test-Path -LiteralPath $hostLog) { Get-Content -LiteralPath $hostLog })
        $null = Assert-RealCheck $id (@($said | Where-Object { $_ -match 'it stays closed until you next sign in, or chatoverlay starts it' }).Count -ge 2 -and @($said | Where-Object { $_ -match 'start with every shell and VS Code window: on' }).Count -ge 2) "the words the owner reads: 'it stays closed until you next sign in, or chatoverlay starts it' and 'start with every shell and VS Code window: on'"

        # a running overlay (a lock held by a process of this script): running, and -Stop asks it to close
        $holder = $null
        try {
            $lock = Join-Path $sb.Data 'overlay.lock'
            $cmdFile = Join-Path $sb.Data 'overlay-cmd'
            $holder = Start-BuildHolder $sb $lock -Watch $cmdFile -Word 'stop' -Secs 90
            $cmdB = @'
W 'alive'
chatoverlay -Stop | Out-Null
'ALIVE|' + (Test-ChatOverlayAlive)
'@
            $r2 = Invoke-RealPs -Sandbox $sb -Name 'auto-b' -Command ((Get-AutoPrelude $sb -Spawn) + "`r`n" + $cmdB) -TimeoutSec 120
            $w2 = Get-AutoWords $r2
            $spawns2 = @(Get-Content -LiteralPath $spawnLog).Count
            $null = Assert-RealCheck $id ($w2['alive'] -eq 'running' -and $spawns2 -eq 5) "the overlay lock held by another process: it says running and starts no second one ($($w2['alive']); launches $spawns2)"
            $said2 = @(Get-Content -LiteralPath $hostLog)
            $null = Assert-RealCheck $id ((Read-BuildFile $cmdFile) -match '(?m)^\S+ stop\s*$' -and $r2.Out -match 'ALIVE\|False' -and @($said2 | Where-Object { $_ -match 'overlay closed' }).Count -ge 1) "chatoverlay -Stop writes 'stop' to data/overlay-cmd, the holder lets go, and it says 'overlay closed' ($(Get-TailText $r2 160))"
        }
        finally { Stop-BuildHolder $holder }
        $null = Assert-RealCheck $id (-not (Test-BuildLockHeld (Join-Path $sb.Data 'overlay.lock'))) 'the holder this scenario started is gone'
        Write-RealHand $id 'a real sign-out and sign-in: the sihost start time (Get-ChatqSignInAt) is stood in for here, so that a new sign-in is a new time is shown, not that Windows gives one'
        if (Assert-RealGate $id 'sign out and in, open a shell: the panel is back after -AutoStart on, also after a close by X or -Stop, and stays closed until then') { Write-RealHand $id 'a real sign-out is not driven by this script' }
    } }

$S['stage-no-exe.1'] = @{ What = 'a checkout with no staged panel exe: the real native\stage.ps1 -NoBuild with stand-in exes, the once-a-version overlay.log line and the yellow console line before, the exe found after'; Run = {
        $id = 'stage-no-exe.1'
        $sb = New-RealSandbox 'stage-no-exe'
        Use-RealStubs $sb
        Initialize-BuildHome $sb
        $loaderText = Read-BuildFile (Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')
        $ver = [regex]::Match($loaderText, '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
        $exe = Get-StubExe $ver
        $tdir = Join-Path $sb.Root 'target\x86_64-pc-windows-msvc\release'
        $null = New-Item -ItemType Directory -Path $tdir -Force
        Copy-Item -LiteralPath $exe -Destination (Join-Path $tdir 'chatq-overlay.exe')
        Write-BuildFile (Join-Path $tdir 'THIRD-PARTY-NOTICES.html') '<html>stand-in notices</html>'
        $older = Join-Path $sb.Tool 'bin\0.0.1\x86_64-pc-windows-msvc'
        $null = New-Item -ItemType Directory -Path $older -Force
        Copy-Item -LiteralPath $exe -Destination (Join-Path $older 'chatq-overlay.exe')
        $stage = Join-Path $script:RealRoot 'native\stage.ps1'
        $null = Assert-RealCheck $id ((Test-Path -LiteralPath $stage) -and $ver) "native\stage.ps1 is there and the sandbox tool says version $ver"
        $before = @'
W 'unstaged'
W 'unstaged-again'
$p = Start-ChatOverlayProcess
'PROC|' + $p
'LOG|' + ((Get-Content -LiteralPath (Join-Path $script:ChatqLogDir 'overlay.log') -Raw) -replace '\s+', ' ')
'@
        $r = Invoke-RealPs -Sandbox $sb -Name 'before' -Command ((Get-AutoPrelude $sb) + "`r`n" + $before) -TimeoutSec 120
        $w = Get-AutoWords $r
        $log = [regex]::Match($r.Out, 'LOG\|(.*)').Groups[1].Value
        $nSaid = [regex]::Matches($log, [regex]::Escape("no overlay for $ver - ")).Count
        $null = Assert-RealCheck $id ($w['unstaged'] -eq 'off' -and $w['unstaged-again'] -eq 'off' -and $r.Out -match 'PROC\|False') "no exe staged: Start-ChatOverlayAuto says off both times and the launch itself answers false, nothing started ($(Get-TailText $r 160))"
        $null = Assert-RealCheck $id ($nSaid -eq 1 -and $log -match [regex]::Escape("no overlay for $ver - ") -and $log -match 'bin has 0\.0\.1' -and $log -match 'native\\stage\.ps1|install the VS Code extension') "overlay.log says 'no overlay for $ver' once for three starts, names the other version in bin and what to do ($nSaid time(s))"
        $hl = @(Get-Content -LiteralPath (Join-Path $sb.Capture 'host.txt'))
        $null = Assert-RealCheck $id (@($hl | Where-Object { $_ -match '^\[Yellow\]\s+cannot start the overlay: no chatq-overlay\.exe for ' + [regex]::Escape($ver) }).Count -ge 1) "the console line is yellow: $(Get-BuildShort (($hl | Where-Object { $_ -match 'cannot start' } | Select-Object -First 1)) 140)"
        $null = Assert-RealCheck $id (Test-Path -LiteralPath (Join-Path $sb.Data 'native\panel-missing.json')) 'data/native/panel-missing.json keeps the version said'
        # stage it, with the real stage.ps1, against the stand-in build
        $rs = Invoke-RealCmd -Sandbox $sb -Name 'stage' -File $script:BuildPs51 -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $stage, '-Root', $sb.Tool, '-TargetDir', (Join-Path $sb.Root 'target'), '-NoBuild') -TimeoutSec 120 -WorkDir $sb.Root
        $staged = Join-Path $sb.Tool "bin\$ver\x86_64-pc-windows-msvc\chatq-overlay.exe"
        $null = Assert-RealCheck $id ($rs.Exit -eq 0 -and (Test-Path -LiteralPath $staged) -and (Test-Path -LiteralPath (Join-Path $sb.Tool "bin\$ver\x86_64-pc-windows-msvc\chatqd.exe")) -and (Test-Path -LiteralPath (Join-Path $sb.Tool "bin\$ver\x86_64-pc-windows-msvc\THIRD-PARTY-NOTICES.html")) -and $rs.Out -match 'staged ') "stage.ps1 -NoBuild staged the exe under both names and its notices under bin\$ver ($(Get-RunText $rs))"
        $rs2 = Invoke-RealCmd -Sandbox $sb -Name 'stage-again' -File $script:BuildPs51 -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $stage, '-Root', $sb.Tool, '-TargetDir', (Join-Path $sb.Root 'target'), '-NoBuild') -TimeoutSec 120 -WorkDir $sb.Root
        $null = Assert-RealCheck $id ($rs2.Exit -eq 0 -and $rs2.Out -match 'already staged') "the same again says already staged ($(Get-RunText $rs2))"
        $after = @'
W 'staged'
'@
        $r3 = Invoke-RealPs -Sandbox $sb -Name 'after' -Command ((Get-AutoPrelude $sb -Spawn) + "`r`n" + $after) -TimeoutSec 120
        $w3 = Get-AutoWords $r3
        $sp = @(if (Test-Path -LiteralPath (Join-Path $sb.Capture 'spawn.txt')) { Get-Content -LiteralPath (Join-Path $sb.Capture 'spawn.txt') })
        $null = Assert-RealCheck $id ($w3['staged'] -eq 'started' -and $sp.Count -eq 1 -and $sp[0] -match [regex]::Escape($staged)) "staged: the overlay starts again, and the launch is given the staged exe $(Get-BuildShort ($sp -join ' ') 120)"
        $null = Assert-RealCheck $id (-not (Get-Process -Name chatq-overlay -EA SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($sb.Root, [StringComparison]::OrdinalIgnoreCase) })) 'no stand-in exe of this scenario is left running'
        Write-RealHand $id 'Ctrl+Alt+Shift+D through RegisterHotKey, and the real overlay window: not driven (a real desktop key chord)'
        if (Assert-RealGate $id 'native\stage.ps1 on the checkout, then chatoverlay -Stop / chatoverlay, overlay.log path and Ctrl+Alt+Shift+D') { Write-RealHand $id 'a real cargo build and the real panel are not started by this script' }
    } }

# --- the real extension.js in node, under a stubbed vscode, running the real PowerShell --------

$script:BuildExtJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const repo = process.argv[2];
const mode = process.argv[3];
const arg = JSON.parse(fs.readFileSync(process.argv[4], 'utf8').replace(/^\uFEFF/, '') || '{}');
const cfg = { 'chatManager.folder': arg.tool };
const logged = [], warns = [], infos = [], asked = [], cmds = [];
const selfManifest = require(path.join(repo, 'extension', 'package.json'));
const selfId = selfManifest.publisher + '.' + selfManifest.name;
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: path.resolve('/work/projA') } }]
    },
    window: {
        createOutputChannel: () => ({ appendLine: (l) => logged.push(l.replace(/^\S+\s+/, '')), show() { } }),
        state: { focused: true },
        showWarningMessage: async (m, ...rest) => {
            warns.push(String(m));
            const o = rest[0] && typeof rest[0] === 'object' ? rest[0] : null;
            const items = rest.filter(x => typeof x === 'string');
            if (o && o.modal) asked.push({ text: String(m), detail: o.detail || '', items });
            return arg.cancel ? undefined : items[0];
        },
        showInformationMessage: async (m) => { infos.push(String(m)); return undefined; },
        showQuickPick: async (items) => items.find(i => i.value === arg.pick),
        setStatusBarMessage: () => ({ dispose() { } })
    },
    commands: { executeCommand: async (c, a) => { cmds.push(String(c) + ' ' + String(a)); } },
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: (id) => (String(id).toLowerCase() === selfId.toLowerCase() ? { id: selfId } : undefined) },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(repo, 'extension', 'extension.js'));
const setup = require(path.join(repo, 'extension', 'setup.js'));
// only Windows PowerShell runs here: pwsh 7 would resolve its profile from the real Documents folder
if (arg.ps51Only) setup._hosts = () => [setup.windowsPowerShell()];
if (arg.noGit) setup._inGitCheckout = () => false;
if (arg.prefix) {
    const real = setup._runPs;
    setup._runPs = (exe, loader, command, ms, lg) => real(exe, loader, arg.prefix + command, ms, lg);
}
const out = { mode };
(async () => {
    if (mode === 'uninstall') {
        const ctx = { subscriptions: [], extension: { id: selfId }, extensionPath: arg.extPath || '', workspaceState: { get: () => undefined, update: async () => { } } };
        out.outcome = await ext._uninstallAll(ctx);
    } else if (mode === 'start') {
        const ctx = {};
        out.outcome = await ext._startOverlay(ctx);
        out.again = await ext._startOverlay(ctx);
    } else if (mode === 'pick') {
        out.outcome = await ext._overlayAutoStart();
    } else if (mode === 'tabs') {
        out.written = ext._writeTabs([]);
    } else if (mode === 'hook') {
        const hook = require(path.join(repo, 'extension', 'uninstall.js'));
        const spawned = [];
        const realSpawn = hook._spawn;
        const waits = [];
        // the options the hook asks for are recorded; the child is run attached and waited for, since a detached
        // PowerShell with its output sent nowhere did not run here under the agent's shell (see the notes)
        hook._spawn = (exe, args, o) => {
            spawned.push({ exe, cwd: o && o.cwd, detached: !!(o && o.detached), stdio: String(o && o.stdio) });
            const p = realSpawn(exe, args, { cwd: o && o.cwd, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
            p.stdout.resume(); p.stderr.resume();
            waits.push(new Promise(res => { p.on('exit', c => res(c)); p.on('error', () => res(-1)); setTimeout(() => res('timeout'), 90000); }));
            return p;
        };
        out.said = hook._main(arg.dir);
        out.spawned = spawned;
        out.exits = await Promise.all(waits);
    }
    out.logged = logged; out.warns = warns; out.infos = infos; out.asked = asked; out.cmds = cmds; out.selfId = selfId;
    console.log('RESULT ' + JSON.stringify(out));
    process.exit(0);
})().catch(e => { console.log('ERROR ' + ((e && e.stack) || e)); process.exit(2); });
'@

function Invoke-BuildExt {
    # the harness above in node: the answer as an object, or Failed with why
    param($Sandbox, [string]$Mode, [hashtable]$Arg = @{}, [int]$TimeoutSec = 240)
    $node = Get-BuildNode
    if (-not $node) { return [pscustomobject]@{ Failed = $true; Why = 'node is not on PATH' } }
    if (-not $Arg.ContainsKey('tool')) { $Arg.tool = $Sandbox.Tool }
    $js = Join-Path $Sandbox.Out 'build-ext.js'
    Write-BuildFile $js $script:BuildExtJs
    $af = Join-Path $Sandbox.Out "x-$Mode.arg.json"
    Write-BuildFile $af ($Arg | ConvertTo-Json -Compress -Depth 5)
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name "x-$Mode" -File $node -Arguments @($js, $script:RealRoot, $Mode, $af) -TimeoutSec $TimeoutSec
    $m = [regex]::Match($r.Out, '(?m)^RESULT (\{.*\})\s*$')
    if (-not $m.Success) { return [pscustomobject]@{ Failed = $true; Why = "harness $Mode : exit $($r.Exit) out: $(Get-BuildShort ($r.Out + ' ' + $r.Err) 300)" } }
    $o = $m.Groups[1].Value | ConvertFrom-Json
    $o | Add-Member -NotePropertyName Failed -NotePropertyValue $false
    return $o
}

function Test-BuildProfileSafe {
    # Windows PowerShell's $PROFILE under the moved home: must be the sandbox's own before anything that edits a profile runs
    param($Sandbox)
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name 'profile-gate' -File $script:BuildPs51 -Arguments @('-NoProfile', '-NonInteractive', '-Command', '$PROFILE') -TimeoutSec 60
    $p = ([string]$r.Out).Trim()
    return [pscustomobject]@{ Path = $p; Safe = [bool]($p -and $p.StartsWith($Sandbox.Home, [StringComparison]::OrdinalIgnoreCase)) }
}

function Get-BuildHostLines([string]$Sandbox_Capture) {
    $f = Join-Path $Sandbox_Capture 'host.txt'
    if (Test-Path -LiteralPath $f) { return @(Get-Content -LiteralPath $f) }
    return @()
}

function New-BuildUninstallWorld {
    # a sandbox with a tool copy, a sandbox profile that carries the real chatinstall line and one of its own, PowerShell 7's profile beside it
    param([string]$Name)
    $sb = New-RealSandbox $Name
    Use-RealStubs $sb
    Initialize-BuildHome $sb
    $gate = Test-BuildProfileSafe $sb
    return [pscustomobject]@{ Sb = $sb; Gate = $gate; Prof = (Get-BuildSandboxProfile $sb) }
}

function Add-BuildProfileLines {
    param($World)
    $line = ". '" + (Join-Path $World.Sb.Tool 'Chat-Session-Agent-Mk5.ps1') + "'"
    Write-BuildFile $World.Prof.Ps51 ("Write-Host keep-me-51`r`n$line`r`n") -Bom
    Write-BuildFile $World.Prof.Ps7 ("Write-Host keep-me-7`r`n$line`r`n") -Bom
    return $line
}

$S['uninstall.1'] = @{ What = 'Uninstall everything: the real extension.js command under a stubbed vscode runs the real chatuninstall -All in Windows PowerShell on a sandbox tool folder: the modal names the folder, the watcher and overlay stop, both profiles lose the line, the folder goes, the extension is told to uninstall itself; cancel and a git checkout change nothing'; Run = {
        $id = 'uninstall.1'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the extension command is not run'; return }
        $w = New-BuildUninstallWorld 'uninst-all'
        $sb = $w.Sb
        $null = Assert-RealCheck $id $w.Gate.Safe "Windows PowerShell's `$PROFILE under the moved home is the sandbox's own ($($w.Gate.Path)); nothing below runs where it is not"
        if (-not $w.Gate.Safe) { return }
        $line = Add-BuildProfileLines $w
        # the real chatinstall in the sandbox adds its own line to a profile of the same kind
        $ri = Invoke-RealPs -Sandbox $sb -Name 'chatinstall' -Command ((Get-AutoPrelude $sb) + "`r`nchatinstall") -TimeoutSec 120
        $pt = Read-BuildFile $w.Prof.Ps51
        $null = Assert-RealCheck $id ($ri.Exit -eq 0 -and $pt -match 'keep-me-51' -and ([regex]::Matches($pt, 'Chat-Session-Agent-Mk5\.ps1')).Count -ge 1) "chatinstall in the sandbox: the profile carries the dot-source line and the line already there ($(Get-RunText $ri))"
        $hw = $null; $ho = $null
        try {
            $hw = Start-BuildHolder $sb (Join-Path $sb.Data 'watcher.lock') -Watch (Join-Path $sb.Data 'stop') -Word 'stop' -Secs 170
            $ho = Start-BuildHolder $sb (Join-Path $sb.Data 'overlay.lock') -Watch (Join-Path $sb.Data 'overlay-cmd') -Word 'stop' -Secs 170
            # Cancel: the modal says no
            $c = Invoke-BuildExt $sb 'uninstall' @{ ps51Only = $true; noGit = $true; cancel = $true }
            $null = Assert-RealCheck $id (-not $c.Failed -and $c.outcome -eq 'cancelled' -and (Test-Path -LiteralPath $sb.Tool) -and (Read-BuildFile $w.Prof.Ps51) -match 'keep-me-51' -and @($c.cmds).Count -eq 0 -and (Test-BuildLockHeld (Join-Path $sb.Data 'watcher.lock')) -and (Test-BuildLockHeld (Join-Path $sb.Data 'overlay.lock'))) "cancelled at the modal: nothing changed, the folder, the profile line and both locks are as they were ($(if ($c.Failed) { $c.Why } else { $c.outcome }))"
            # a git checkout is never deleted: the real check, the sandbox sits inside this repo's tree
            $g = Invoke-BuildExt $sb 'uninstall' @{ ps51Only = $true }
            $null = Assert-RealCheck $id (-not $g.Failed -and $g.outcome -eq 'git checkout' -and @($g.asked).Count -eq 0 -and (Test-Path -LiteralPath $sb.Tool)) "a folder inside a git checkout: refused without asking ($(if ($g.Failed) { $g.Why } else { $g.outcome + ': ' + (Get-BuildShort (@($g.warns)[0]) 100) }))"
            # the real thing
            $u = Invoke-BuildExt $sb 'uninstall' @{ ps51Only = $true; noGit = $true } -TimeoutSec 300
            if ($u.Failed) { Write-RealFail $id "the uninstall harness failed: $($u.Why)" }
            else {
                $a = @($u.asked)
                $null = Assert-RealCheck $id ($u.outcome -eq 'removed' -and $a.Count -eq 1 -and $a[0].text.Contains($sb.Tool) -and @($a[0].items) -contains 'Uninstall everything') "the modal names the folder $($sb.Tool) and offers 'Uninstall everything'; the outcome is '$($u.outcome)'"
                $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath $sb.Tool)) 'the tool folder, data/ and all, is gone'
                $null = Assert-RealCheck $id (@($u.cmds) -contains "workbench.extensions.uninstallExtension $($u.selfId)") "the extension is then told to uninstall itself ($(@($u.cmds) -join ' | '))"
                $p51 = Read-BuildFile $w.Prof.Ps51; $p7 = Read-BuildFile $w.Prof.Ps7
                $null = Assert-RealCheck $id ($p51 -notmatch 'Chat-Session-Agent-Mk5\.ps1' -and $p7 -notmatch 'Chat-Session-Agent-Mk5\.ps1' -and $p51 -match 'keep-me-51' -and $p7 -match 'keep-me-7') 'the profile line is out of Windows PowerShell and of PowerShell 7 profiles (the sandbox ones), the other lines kept'
                $null = Assert-RealCheck $id ((Test-Path -LiteralPath "$($w.Prof.Ps51).bak") -and (Test-Path -LiteralPath "$($w.Prof.Ps7).bak")) 'each profile has its .bak'
                $null = Assert-RealCheck $id ($hw.WaitForExit(15000) -and $ho.WaitForExit(15000)) 'the watcher lock and the overlay lock holders were asked to stop (data/stop, data/overlay-cmd) and let go before the folder was deleted'
                $said = (@($u.logged) -join "`n")
                $null = Assert-RealCheck $id ($said -match 'stopped the watcher' -and $said -match 'stopped the overlay' -and $said -match 'preflight ok' -and $said -match 'deleted' -and $said -match 'uninstall everything: removed') "the log has what chatuninstall said: preflight ok, stopped the watcher, stopped the overlay, deleted, then 'uninstall everything: removed'"
                $null = Assert-RealCheck $id ([bool](@($u.infos) -match 'Reload this window to finish')) "the done message says to reload this window ($(Get-BuildShort (@($u.infos) -join ' / ') 100))"
            }
        }
        finally { Stop-BuildHolder $hw; Stop-BuildHolder $ho }
        Write-RealHand $id 'the real VS Code modal button, the extension removed by VS Code itself, and what a reload with no folder does: the command is run here under a stubbed vscode'
        if (Assert-RealGate $id 'Chat Manager: Uninstall everything... in a real VS Code window on a throwaway tool folder') { Write-RealHand $id 'a real VS Code window is not driven by this script' }
    } }

$S['uninstall.2'] = @{ What = 'Uninstall with an archived chat in data/archive: chatuninstall -All stops with its yellow words, the extension command shows them and does not uninstall itself; -Force goes through'; Run = {
        $id = 'uninstall.2'
        $w = New-BuildUninstallWorld 'uninst-archive'
        $sb = $w.Sb
        $null = Assert-RealCheck $id $w.Gate.Safe "Windows PowerShell's `$PROFILE under the moved home is the sandbox's own ($($w.Gate.Path))"
        if (-not $w.Gate.Safe) { return }
        $line = Add-BuildProfileLines $w
        $arch = Join-Path $sb.Data 'archive\claude\11111111-2222-3333-4444-555555555555'
        $null = New-Item -ItemType Directory -Path $arch -Force
        Write-BuildFile (Join-Path $arch 'manifest.json') '{"v":1,"provider":"claude","id":"11111111-2222-3333-4444-555555555555","title":"Archived one","archivedAt":"2026-01-02T03:04:05.000Z","items":[]}'
        $hostLog = Join-Path $sb.Capture 'host.txt'
        $r = Invoke-RealPs -Sandbox $sb -Name 'guard' -Command ((Get-AutoPrelude $sb) + "`r`nchatuninstall -All") -TimeoutSec 120
        $hl = @(Get-BuildHostLines $sb.Capture)
        $null = Assert-RealCheck $id (@($hl | Where-Object { $_ -match '^\[Yellow\]\s+1 archived chat is in data/archive/ - the only copy there is' }).Count -eq 1 -and (Test-Path -LiteralPath $sb.Tool) -and (Read-BuildFile $w.Prof.Ps51) -match 'Chat-Session-Agent-Mk5\.ps1') "chatuninstall -All: the yellow '1 archived chat is in data/archive/', and nothing is touched - folder and profile line stay ($(Get-RunText $r))"
        $null = Assert-RealCheck $id (@($hl | Where-Object { $_ -match 'chatuninstall -All -Force deletes them with the rest' }).Count -eq 1) 'and it names chatrestore and -Force'
        if (Get-BuildNode) {
            $u = Invoke-BuildExt $sb 'uninstall' @{ ps51Only = $true; noGit = $true } -TimeoutSec 300
            if ($u.Failed) { Write-RealFail $id "the uninstall harness failed: $($u.Why)" }
            else {
                $a = @($u.asked)
                $null = Assert-RealCheck $id ($u.outcome -like 'stopped - *' -and $a.Count -eq 2 -and $a[1].detail -match '1 archived chat is in data/archive/' -and @($u.cmds).Count -eq 0 -and (Test-Path -LiteralPath $sb.Tool)) "the extension command: the folder is still there, so it shows chatuninstall's words in a modal and does not uninstall itself ($($u.outcome); detail: $(Get-BuildShort $a[1].detail 90))"
            }
        }
        else { Write-RealHand $id 'node is not on PATH: the extension command half is not run' }
        Remove-Item -LiteralPath $hostLog -Force -EA SilentlyContinue
        $r2 = Invoke-RealPs -Sandbox $sb -Name 'forced' -Command ((Get-AutoPrelude $sb) + "`r`nchatuninstall -All -Force") -TimeoutSec 120
        $hl2 = @(Get-BuildHostLines $sb.Capture)
        $null = Assert-RealCheck $id (@($hl2 | Where-Object { $_ -match '^\[Green\]\s+deleted ' }).Count -eq 1 -and -not (Test-Path -LiteralPath $sb.Tool) -and (Read-BuildFile $w.Prof.Ps51) -notmatch 'Chat-Session-Agent-Mk5\.ps1') "-All -Force deletes the archive with the rest and takes the profile line out ($(Get-RunText $r2))"
        if (Assert-RealGate $id 'uninstall everything in VS Code with a real archived chat') { Write-RealHand $id 'a real chat is not archived by this script' }
    } }

$S['uninstall.3'] = @{ What = 'Uninstall with a file under data/ held open (a second window): COULD NOT DELETE, the extension command stops and says so, and a second window writing its open-tabs note afterwards brings data/open-tabs back'; Run = {
        $id = 'uninstall.3'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the extension command is not run'; return }
        $w = New-BuildUninstallWorld 'uninst-held'
        $sb = $w.Sb
        $null = Assert-RealCheck $id $w.Gate.Safe "Windows PowerShell's `$PROFILE under the moved home is the sandbox's own ($($w.Gate.Path))"
        if (-not $w.Gate.Safe) { return }
        $null = Add-BuildProfileLines $w
        $held = Join-Path $sb.Data 'open-tabs\second-window.json'
        $hh = $null
        try {
            $hh = Start-BuildHolder $sb $held -Secs 150
            $u = Invoke-BuildExt $sb 'uninstall' @{ ps51Only = $true; noGit = $true } -TimeoutSec 300
            if ($u.Failed) { Write-RealFail $id "the uninstall harness failed: $($u.Why)" }
            else {
                $a = @($u.asked)
                $null = Assert-RealCheck $id ($u.outcome -like 'stopped - *is still there' -and $a.Count -eq 2 -and $a[1].detail -match 'COULD NOT DELETE' -and $a[1].detail -match 'something in it is open elsewhere' -and @($u.cmds).Count -eq 0) "the held file keeps the folder: chatuninstall says COULD NOT DELETE, the extension command shows it in the modal and does not uninstall itself ($(Get-BuildShort $a[1].detail 110))"
                $null = Assert-RealCheck $id ((Test-Path -LiteralPath $held) -and (Test-BuildLockHeld $held)) 'the held file is still there, held'
                $null = Assert-RealCheck $id ((Read-BuildFile $w.Prof.Ps51) -notmatch 'Chat-Session-Agent-Mk5\.ps1') 'the profile line was taken out before the delete failed (as the message says: the profile is done, the folder is not)'
            }
        }
        finally { Stop-BuildHolder $hh }
        if ($hh) { $null = $hh.WaitForExit(10000) }
        # the second window lets go; the first one's folder is cleared by hand here, then the second window's tab note is written
        if (Test-Path -LiteralPath $sb.Tool) { Remove-Item -LiteralPath $sb.Tool -Recurse -Force -EA SilentlyContinue }
        $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath $sb.Tool)) 'with the file let go, the folder goes (cleared by this script)'
        $t = Invoke-BuildExt $sb 'tabs' @{}
        $back = Join-Path $sb.Tool 'data\open-tabs'
        $files = @(Get-ChildItem -LiteralPath $back -File -EA SilentlyContinue | ForEach-Object { $_.Name })
        if ($t.Failed) { Write-RealFail $id "the tabs harness failed: $($t.Why)" }
        else {
            $null = Assert-RealCheck $id ($t.written -eq 'written' -and (Test-Path -LiteralPath $back) -and $files.Count -eq 1) "a second window's open-tabs note, written after the folder is deleted, brings data\open-tabs back with its file ($($t.written); $($files -join ','))"
        }
        if (Test-Path -LiteralPath $sb.Tool) { Remove-Item -LiteralPath $sb.Tool -Recurse -Force -EA SilentlyContinue }
        Write-RealHand $id 'a real second VS Code window: its folder watches and the timing of its note against the delete (the first window stops its own: stopTabs and the watches are closed before chatuninstall runs, a second one is not told)'
        if (Assert-RealGate $id 'uninstall everything with a second VS Code window open on the tool folder') { Write-RealHand $id 'a real second window is not opened by this script' }
    } }

$S['uninstall.4'] = @{ What = 'the extension uninstall hook (extension/uninstall.js, the vscode:uninstall script) run in node against a sandbox tool folder: a plain chatuninstall in Windows PowerShell, the profile line out and the folder kept, the profile question asked again; no folder, no loader'; Run = {
        $id = 'uninstall.4'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the hook is not run'; return }
        $w = New-BuildUninstallWorld 'uninst-hook'
        $sb = $w.Sb
        $null = Assert-RealCheck $id $w.Gate.Safe "Windows PowerShell's `$PROFILE under the moved home is the sandbox's own ($($w.Gate.Path))"
        if (-not $w.Gate.Safe) { return }
        $null = Add-BuildProfileLines $w
        $pkg = Read-BuildFile (Join-Path $script:RealRoot 'extension\package.json')
        $null = Assert-RealCheck $id ($pkg -match '"vscode:uninstall"\s*:\s*"node uninstall\.js"') 'extension/package.json names the hook: "vscode:uninstall": "node uninstall.js" (VS Code runs it once the last version of the ID is gone, never on an update)'
        $extDir = Join-Path $sb.Root 'ext-folder'
        $null = New-Item -ItemType Directory -Path (Join-Path $extDir 'data') -Force
        # the note the extension's activation leaves (noteForUninstall)
        Write-BuildFile (Join-Path $extDir 'data\uninstall.json') ('{"folder":' + ($sb.Tool | ConvertTo-Json -Compress) + '}')
        Write-BuildFile (Join-Path $sb.Data 'extension.json') '{"profile":"yes","version":"1.0.0"}'
        $before = Get-ChildItem -LiteralPath $sb.Tool -Recurse -File | Measure-Object | ForEach-Object { $_.Count }
        $h = Invoke-BuildExt $sb 'hook' @{ ps51Only = $true; dir = $extDir } -TimeoutSec 120
        if ($h.Failed) { Write-RealFail $id "the hook harness failed: $($h.Why)" }
        else {
            $sp = @($h.spawned)
            $null = Assert-RealCheck $id ($h.said -eq 'started in 1' -and $sp.Count -eq 1 -and $sp[0].detached -and $sp[0].stdio -eq 'ignore' -and $sp[0].cwd -eq (Split-Path -Parent $sb.Tool)) "the hook says 'started in 1', asks for a detached child with its output ignored, with its cwd beside the tool folder, not in it ($($h.said); cwd $($sp[0].cwd))"
            $gone = ((Read-BuildFile $w.Prof.Ps51) -notmatch 'Chat-Session-Agent-Mk5\.ps1' -and (Read-BuildFile $w.Prof.Ps7) -notmatch 'Chat-Session-Agent-Mk5\.ps1')
            $null = Assert-RealCheck $id ($gone -and @($h.exits) -contains 0 -and (Read-BuildFile $w.Prof.Ps51) -match 'keep-me-51' -and (Read-BuildFile $w.Prof.Ps7) -match 'keep-me-7') "the hook's chatuninstall (run attached here, exit 0) took the line out of both sandbox profiles and kept the others"
            $after = Get-ChildItem -LiteralPath $sb.Tool -Recurse -File | Measure-Object | ForEach-Object { $_.Count }
            $null = Assert-RealCheck $id ((Test-Path -LiteralPath (Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')) -and $after -ge $before) "the folder and its data/ are kept ($before files before, $after after)"
            $st = Read-BuildFile (Join-Path $sb.Data 'extension.json')
            $null = Assert-RealCheck $id ($st -notmatch '"profile"') "the 'profile: yes' answer is dropped from the setup state, so a later install of the same version asks again ($(Get-BuildShort $st 80))"
        }
        $e1 = Join-Path $sb.Root 'ext-empty'
        $null = New-Item -ItemType Directory -Path $e1 -Force
        $n1 = Invoke-BuildExt $sb 'hook' @{ ps51Only = $true; dir = $e1 } -TimeoutSec 60
        Write-BuildFile (Join-Path $e1 'data\uninstall.json') ('{"folder":"' + ((Join-Path $sb.Root 'not-there') -replace '\\', '\\') + '"}')
        $n2 = Invoke-BuildExt $sb 'hook' @{ ps51Only = $true; dir = $e1 } -TimeoutSec 60
        $null = Assert-RealCheck $id (-not $n1.Failed -and $n1.said -eq 'no folder' -and -not $n2.Failed -and $n2.said -like 'no loader in *') "no note, and a note naming a folder with no loader (Uninstall everything already ran): 'no folder' / '$($n2.said)', nothing started"
        Write-RealHand $id "the hook's real start by VS Code at its next launch ('chatuninstall: started in N' in the shared process log), and that an extension update does not run it"
        if (Assert-RealGate $id 'code --uninstall-extension / --install-extension in a scratch --user-data-dir, restart, read the sharedprocess log') { Write-RealHand $id 'a real VS Code start is not driven by this script' }
    } }

$S['uninstall.5'] = @{ What = 'chatuninstall run in a terminal while the extension is installed (yellow lines, keyed to the extensions folder, extensions.json and .obsolete), none once it is uninstalled before the restart, none for -ByExtension'; Run = {
        $id = 'uninstall.5'
        $w = New-BuildUninstallWorld 'uninst-warn'
        $sb = $w.Sb
        $null = Assert-RealCheck $id $w.Gate.Safe "Windows PowerShell's `$PROFILE under the moved home is the sandbox's own ($($w.Gate.Path))"
        if (-not $w.Gate.Safe) { return }
        $null = Add-BuildProfileLines $w
        $extRoot = Join-Path $sb.Home '.vscode\extensions'
        $name = 'redaechan.chat-session-agent-mk5-9.9.9'
        $null = New-Item -ItemType Directory -Path (Join-Path $extRoot $name) -Force
        Write-BuildFile (Join-Path $extRoot 'extensions.json') ('[{"identifier":{"id":"redaechan.chat-session-agent-mk5"},"version":"9.9.9","location":{"path":"/c:/x/' + $name + '"}}]')
        $hostLog = Join-Path $sb.Capture 'host.txt'
        $cmd = "`$script:ChatqExtHomeSeam = '$($sb.Home.Replace("'", "''"))'`r`n"
        $r1 = Invoke-RealPs -Sandbox $sb -Name 'with-ext' -Command ((Get-AutoPrelude $sb) + "`r`n" + $cmd + 'chatuninstall') -TimeoutSec 120
        $h1 = @(Get-BuildHostLines $sb.Capture)
        $null = Assert-RealCheck $id (@($h1 | Where-Object { $_ -match '^\[Yellow\]\s+the VS Code extension is still installed - its next window starts the overlay again' }).Count -eq 1 -and @($h1 | Where-Object { $_ -match 'Chat Manager: Uninstall everything\.\.\. instead, or uninstall the extension first' }).Count -eq 1 -and @($h1 | Where-Object { $_ -match [regex]::Escape($name) }).Count -ge 1) "with the extension folder installed: the two yellow lines and the folder named ($(Get-RunText $r1))"
        $null = Assert-RealCheck $id ((Read-BuildFile $w.Prof.Ps51) -notmatch 'Chat-Session-Agent-Mk5\.ps1') 'and the profile line is out all the same (the warning is about the next window, not a refusal)'
        # uninstalled in the Extensions view: the folder stays until VS Code's next start, named in .obsolete
        Write-BuildFile (Join-Path $extRoot '.obsolete') ('{"' + $name + '":true}')
        $null = Add-BuildProfileLines $w
        Remove-Item -LiteralPath $hostLog -Force -EA SilentlyContinue
        $r2 = Invoke-RealPs -Sandbox $sb -Name 'obsolete' -Command ((Get-AutoPrelude $sb) + "`r`n" + $cmd + 'chatuninstall') -TimeoutSec 120
        $h2 = @(Get-BuildHostLines $sb.Capture)
        $null = Assert-RealCheck $id (@($h2 | Where-Object { $_ -match 'the VS Code extension is still installed' }).Count -eq 0 -and @($h2 | Where-Object { $_ -match 'removed 1 line from the profile' }).Count -ge 1) ".obsolete names the folder: no warning, the profile line still taken out ($(Get-RunText $r2))"
        # -ByExtension: no word that it is still installed, whatever the folders say
        Write-BuildFile (Join-Path $extRoot '.obsolete') '{}'
        $null = Add-BuildProfileLines $w
        Remove-Item -LiteralPath $hostLog -Force -EA SilentlyContinue
        $r3 = Invoke-RealPs -Sandbox $sb -Name 'by-ext' -Command ((Get-AutoPrelude $sb) + "`r`n" + $cmd + 'chatuninstall -ByExtension') -TimeoutSec 120
        $h3 = @(Get-BuildHostLines $sb.Capture)
        $null = Assert-RealCheck $id (@($h3 | Where-Object { $_ -match 'the VS Code extension is still installed' }).Count -eq 0) "-ByExtension with the folder installed: none ($(Get-RunText $r3))"
        # the same in PowerShell 7, with its own profile path set
        if (Get-BuildPwsh) {
            $null = Add-BuildProfileLines $w
            Remove-Item -LiteralPath $hostLog -Force -EA SilentlyContinue
            $pre7 = (Get-AutoPrelude $sb).Replace("`$global:PROFILE = '$($w.Prof.Ps51.Replace("'", "''"))'", "`$global:PROFILE = '$($w.Prof.Ps7.Replace("'", "''"))'")
            $r4 = Invoke-RealPs -Sandbox $sb -Name 'pwsh7' -Pwsh -Command ($pre7 + "`r`n" + $cmd + 'chatuninstall') -TimeoutSec 120
            $h4 = @(Get-BuildHostLines $sb.Capture)
            $null = Assert-RealCheck $id (@($h4 | Where-Object { $_ -match 'removed 1 line from the profile' }).Count -eq 2 -and (Read-BuildFile $w.Prof.Ps51) -notmatch 'Chat-Session-Agent-Mk5\.ps1' -and (Read-BuildFile $w.Prof.Ps7) -notmatch 'Chat-Session-Agent-Mk5\.ps1' -and @($h4 | Where-Object { $_ -match '^\[Yellow\]\s+the VS Code extension is still installed' }).Count -eq 1) "PowerShell 7 with its sandbox profile: both editions' profiles lose the line, and with .obsolete empty again the yellow warning is back ($(Get-RunText $r4))"
        }
        else { Write-RealHand $id 'no pwsh 7 on PATH or at data/pwsh/pwsh.exe: the PowerShell 7 half is not run' }
        if (Assert-RealGate $id 'chatuninstall in a terminal with the real extension installed, then uninstalled in the Extensions view') { Write-RealHand $id 'the real extensions folder is not read by this script' }
    } }

# --- the extension's start of the overlay and its Overlay: start by itself... switch (S33) -----

function New-BuildAutoWorld {
    param([string]$Name)
    $sb = New-RealSandbox $Name
    Use-RealStubs $sb
    Initialize-BuildHome $sb
    $spawn = Join-Path $sb.Capture 'spawn.txt'
    $prefix = '$script:ChatOverlaySpawn = { param($Open, $exe, $kind) Add-Content -LiteralPath ''' + $spawn.Replace("'", "''") + ''' -Value (''spawn '' + $kind); $true }; '
    return [pscustomobject]@{ Sb = $sb; Spawn = $spawn; Prefix = $prefix }
}

function Get-BuildAutoCfg($Sandbox) {
    $t = Read-BuildFile (Join-Path $Sandbox.Data 'config.json')
    if (-not $t) { return $null }
    try { return ($t | ConvertFrom-Json) } catch { return $null }
}

function Get-BuildLogged($x) { return (@($x.logged) -join "`n") }

$S['autostart-config.1'] = @{ What = "Item 5 of S33: chatoverlay -Stop, -AutoStart on, then a new VS Code window (the real extension.js startOverlay, real PowerShell, the launch stood in for): 'overlay: started', and 'overlay: running' for a second window"; Run = {
        $id = 'autostart-config.1'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the extension is not run'; return }
        $w = New-BuildAutoWorld 'autocfg-on'
        $sb = $w.Sb
        $ri = Invoke-RealPs -Sandbox $sb -Name 'set' -Command ((Get-AutoPrelude $sb) + "`r`nchatoverlay -Stop`r`nchatoverlay -AutoStart on") -TimeoutSec 120
        $cfg = Get-BuildAutoCfg $sb
        $null = Assert-RealCheck $id ($ri.Exit -eq 0 -and $cfg -and $cfg.overlay.autoStart -eq $true) "chatoverlay -Stop then -AutoStart on: config.json overlay.autoStart is true ($(Get-RunText $ri))"
        $a = Invoke-BuildExt $sb 'start' @{ ps51Only = $true; prefix = $w.Prefix } -TimeoutSec 120
        if ($a.Failed) { Write-RealFail $id "the start harness failed: $($a.Why)" }
        else {
            $sp = @(if (Test-Path -LiteralPath $w.Spawn) { Get-Content -LiteralPath $w.Spawn })
            $null = Assert-RealCheck $id ($a.outcome -eq 'started' -and (Get-BuildLogged $a) -match '(?m)^overlay: started$' -and $sp.Count -eq 1 -and $a.again -eq 'already') "a new window: the log says 'overlay: started', the launch was asked for once, and the same window asks no second time ($($a.outcome) / $($a.again); $(Get-BuildShort (Get-BuildLogged $a) 80))"
        }
        $hold = $null
        try {
            $hold = Start-BuildHolder $sb (Join-Path $sb.Data 'overlay.lock') -Secs 90
            $b = Invoke-BuildExt $sb 'start' @{ ps51Only = $true; prefix = $w.Prefix } -TimeoutSec 120
            if ($b.Failed) { Write-RealFail $id "the second start harness failed: $($b.Why)" }
            else {
                $sp2 = @(Get-Content -LiteralPath $w.Spawn)
                $null = Assert-RealCheck $id ($b.outcome -eq 'running' -and (Get-BuildLogged $b) -match '(?m)^overlay: running$' -and $sp2.Count -eq 1 -and (Get-BuildLogged $b) -notmatch 'Start-ChatOverlayAuto') "a second window, the overlay up: the log says 'overlay: running', no PowerShell is asked and no second launch ($($b.outcome); launches $($sp2.Count))"
            }
        }
        finally { Stop-BuildHolder $hold }
        # the same as a shell's new start says it, for the words the extension takes
        $rs = Invoke-RealPs -Sandbox $sb -Name 'shell' -Command ((Get-AutoPrelude $sb -Spawn) + "`r`nW 'shell'") -TimeoutSec 120
        $null = Assert-RealCheck $id ((Get-AutoWords $rs)['shell'] -eq 'started') "a new shell's own start says the same word the extension takes ($((Get-AutoWords $rs)['shell']))"
        Write-RealHand $id 'a real new VS Code window with the panel up within seconds: the launch of chatq-overlay.exe is stood in for here, the panel itself is not started'
        if (Assert-RealGate $id 'chatoverlay -Stop, chatoverlay -AutoStart on, open a new VS Code window, then a second') { Write-RealHand $id 'a real VS Code window and the real panel are not started by this script' }
    } }

$S['autostart-config.2'] = @{ What = "Item 6 of S33: -AutoStart off, stop, a new window and a new shell: no launch, the log says 'overlay: autoStart is off'"; Run = {
        $id = 'autostart-config.2'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the extension is not run'; return }
        $w = New-BuildAutoWorld 'autocfg-off'
        $sb = $w.Sb
        $ri = Invoke-RealPs -Sandbox $sb -Name 'set' -Command ((Get-AutoPrelude $sb) + "`r`nchatoverlay -AutoStart off`r`nchatoverlay -Stop") -TimeoutSec 120
        $cfg = Get-BuildAutoCfg $sb
        $null = Assert-RealCheck $id ($ri.Exit -eq 0 -and $cfg -and $cfg.overlay.autoStart -eq $false) "chatoverlay -AutoStart off, then -Stop: config.json overlay.autoStart is false ($(Get-RunText $ri))"
        $a = Invoke-BuildExt $sb 'start' @{ ps51Only = $true; prefix = $w.Prefix } -TimeoutSec 120
        if ($a.Failed) { Write-RealFail $id "the start harness failed: $($a.Why)" }
        else {
            $null = Assert-RealCheck $id ($a.outcome -eq 'off' -and (Get-BuildLogged $a) -match '(?m)^overlay: autoStart is off$' -and -not (Test-Path -LiteralPath $w.Spawn) -and (Get-BuildLogged $a) -notmatch 'Start-ChatOverlayAuto') "a new window: 'overlay: autoStart is off', no PowerShell asked, no launch ($($a.outcome); $(Get-BuildShort (Get-BuildLogged $a) 80))"
        }
        $rs = Invoke-RealPs -Sandbox $sb -Name 'shell' -Command ((Get-AutoPrelude $sb -Spawn) + "`r`nW 'shell'") -TimeoutSec 120
        $null = Assert-RealCheck $id ((Get-AutoWords $rs)['shell'] -eq 'off' -and -not (Test-Path -LiteralPath $w.Spawn)) "a new shell: Start-ChatOverlayAuto says off and nothing is launched ($((Get-AutoWords $rs)['shell']))"
        # a config.json that does not read counts as off, said so
        Write-BuildFile (Join-Path $sb.Data 'config.json') '{ not json'
        $c = Invoke-BuildExt $sb 'start' @{ ps51Only = $true; prefix = $w.Prefix } -TimeoutSec 60
        $null = Assert-RealCheck $id (-not $c.Failed -and $c.outcome -eq 'off' -and (Get-BuildLogged $c) -match 'does not parse, so taken as off') "a config.json that does not parse is taken as off, and the log says so ($(if ($c.Failed) { $c.Why } else { $c.outcome }))"
        Write-RealHand $id 'a real new window and a real new shell with no panel appearing'
        if (Assert-RealGate $id 'chatoverlay -AutoStart off, -Stop, then a new VS Code window and a new shell') { Write-RealHand $id 'a real VS Code window and shell are not opened by this script' }
    } }

$S['autostart-config.3'] = @{ What = "Item 27 of S33: the palette command Overlay: start by itself... (the real overlayAutoStart in node, real chatoverlay in PowerShell): Off closes a running panel and sets overlay.autoStart false, On and VS Code only set it, nothing picked changes nothing"; Run = {
        $id = 'autostart-config.3'
        if (-not (Get-BuildNode)) { Write-RealHand $id 'node is not on PATH: the extension is not run'; return }
        $w = New-BuildAutoWorld 'autocfg-pick'
        $sb = $w.Sb
        $hold = $null
        try {
            $hold = Start-BuildHolder $sb (Join-Path $sb.Data 'overlay.lock') -Watch (Join-Path $sb.Data 'overlay-cmd') -Word 'stop' -Secs 150
            $o = Invoke-BuildExt $sb 'pick' @{ ps51Only = $true; pick = 'off' } -TimeoutSec 180
            if ($o.Failed) { Write-RealFail $id "the pick harness failed: $($o.Why)" }
            else {
                $cfg = Get-BuildAutoCfg $sb
                $null = Assert-RealCheck $id ($o.outcome -eq 'off, the overlay closed' -and $cfg.overlay.autoStart -eq $false -and $hold.WaitForExit(15000)) "Off: config.json overlay.autoStart is false, the running panel is asked to stop and does ('$($o.outcome)')"
                $null = Assert-RealCheck $id ((Get-BuildLogged $o) -match 'overlay autoStart: off, the overlay closed' -and [bool](@($o.infos) -match 'closed')) "the log says 'overlay autoStart: off, the overlay closed' and a message tells the owner ($(Get-BuildShort (@($o.infos) -join ' / ') 100))"
            }
        }
        finally { Stop-BuildHolder $hold }
        $on = Invoke-BuildExt $sb 'pick' @{ ps51Only = $true; pick = 'on' } -TimeoutSec 120
        $cfgOn = Get-BuildAutoCfg $sb
        $null = Assert-RealCheck $id (-not $on.Failed -and $on.outcome -eq 'on' -and $cfgOn.overlay.autoStart -eq $true -and (Get-BuildLogged $on) -match 'overlay autoStart: on') "On: config.json overlay.autoStart is true, the log says 'overlay autoStart: on' ($(if ($on.Failed) { $on.Why } else { $on.outcome }))"
        $vs = Invoke-BuildExt $sb 'pick' @{ ps51Only = $true; pick = 'vscode' } -TimeoutSec 120
        $cfgVs = Get-BuildAutoCfg $sb
        $null = Assert-RealCheck $id (-not $vs.Failed -and $vs.outcome -eq 'vscode' -and $cfgVs.overlay.autoStart -eq 'vscode') "VS Code only: overlay.autoStart is the word vscode ($(if ($vs.Failed) { $vs.Why } else { $vs.outcome }))"
        $none = Invoke-BuildExt $sb 'pick' @{ ps51Only = $true } -TimeoutSec 60
        $cfgNone = Get-BuildAutoCfg $sb
        $null = Assert-RealCheck $id (-not $none.Failed -and $none.outcome -eq 'nothing picked' -and $cfgNone.overlay.autoStart -eq 'vscode') "nothing picked: nothing changes ($(if ($none.Failed) { $none.Why } else { $none.outcome }))"
        if (Assert-RealGate $id 'the palette command Overlay: start by itself... Off then On, with the real panel up') { Write-RealHand $id 'the real palette and the real panel closing are not driven by this script' }
    } }

# --- the Brain on its mock and the Gemini eval (S61) ----------------------------------

function Get-BuildPython {
    # a real python (the Microsoft Store alias is not one), or ''
    $c = Get-Command python -CommandType Application -EA SilentlyContinue | Where-Object { $_.Source -notmatch 'WindowsApps' } | Select-Object -First 1
    if ($c) { return $c.Source }
    return ''
}

function Get-BuildBrainStamp {
    # the real data/brain folder as names, sizes and times, to show a run left it alone
    $d = Join-Path (Join-Path $script:RealRoot 'data') 'brain'
    if (-not (Test-Path -LiteralPath $d)) { return 'none' }
    return ((Get-ChildItem -LiteralPath $d -Force | Sort-Object Name | ForEach-Object { "$($_.Name)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" }) -join ';')
}

function Start-BuildBrain {
    <#
    The release chatq-brain.exe, copied into -Dir and run there as --mock --data -Dir
    --port 0 (no network, any free port), hidden, until the port and token files
    appear. Returns @{ Proc; Port; Token; Dir; Url } or $null with no exe; the caller
    stops Proc - its own - in a finally. Never given a key; data/brain is not its data.
    #>
    param([string]$Dir)
    $src = Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'brain') 'chatq-brain.exe'
    if (-not (Test-Path -LiteralPath $src)) { return $null }
    $null = New-Item -ItemType Directory -Path $Dir -Force
    $exe = Join-Path $Dir 'chatq-brain.exe'
    Copy-Item -LiteralPath $src -Destination $exe -Force
    $p = Start-Process -FilePath $exe -ArgumentList @('--mock', '--data', "`"$Dir`"", '--port', '0') -PassThru -WindowStyle Hidden
    $until = (Get-Date).AddSeconds(25)
    while ((Get-Date) -lt $until) {
        $pf = Join-Path $Dir 'port'; $tf = Join-Path $Dir 'token'
        if ((Test-Path -LiteralPath $pf) -and (Test-Path -LiteralPath $tf)) {
            $port = (Read-BuildFile $pf).Trim(); $tok = (Read-BuildFile $tf).Trim()
            if ($port -match '^\d+$' -and $tok) { return [pscustomobject]@{ Proc = $p; Port = [int]$port; Token = $tok; Dir = $Dir; Url = "http://127.0.0.1:$port" } }
        }
        if ($p.HasExited) { break }
        Start-Sleep -Milliseconds 150
    }
    Stop-BuildHolder $p
    throw "the mock brain did not write its port and token in $Dir"
}

function Invoke-BuildHttp {
    # one request to the brain: @{ Status; Json; Text; Ms }; a refused or timed-out call is Status 0
    param($Brain, [string]$Method, [string]$Path, [string]$Json, [string]$Token = '__brain__')
    if ($Token -eq '__brain__') { $Token = $Brain.Token }
    $req = [System.Net.HttpWebRequest]::Create($Brain.Url + $Path)
    $req.Method = $Method
    $req.Timeout = 10000
    $req.Proxy = $null
    if ($Token) { $req.Headers['Authorization'] = 'Bearer ' + $Token }
    if ($Json) {
        $b = [System.Text.Encoding]::UTF8.GetBytes($Json)
        $req.ContentType = 'application/json'
        $req.ContentLength = $b.Length
        $st = $req.GetRequestStream(); $st.Write($b, 0, $b.Length); $st.Close()
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $status = 0; $text = ''
    try { $r = $req.GetResponse() }
    catch [System.Net.WebException] { $r = $_.Exception.Response; if (-not $r) { $text = $_.Exception.Message } }
    if ($r) {
        $status = [int]$r.StatusCode
        $rd = New-Object System.IO.StreamReader ($r.GetResponseStream(), [System.Text.Encoding]::UTF8)
        try { $text = $rd.ReadToEnd() } finally { $rd.Dispose(); $r.Close() }
    }
    $sw.Stop()
    $js = $null
    if ($text) { try { $js = $text | ConvertFrom-Json } catch {} }
    return [pscustomobject]@{ Status = $status; Json = $js; Text = $text; Ms = [int]$sw.ElapsedMilliseconds }
}

$S['real-brain-backends.1'] = @{ What = 'the Brain contract on its mock (chatq-brain.exe --mock, a copy, no key, no network): port and token files, /health, the Bearer token, a model task and a regex task, the refusals; the local and Claude backends stay Tier 0 or by hand'; Run = {
        $id = 'real-brain-backends.1'
        $sb = New-RealSandbox 'brain-mock' -NoTool
        $before = Get-BuildBrainStamp
        $brain = $null
        try {
            $brain = Start-BuildBrain (Join-Path $sb.Root 'brain')
            if (-not $brain) { Write-RealHand $id 'data\brain\chatq-brain.exe is not built here: the mock brain is not run'; return }
            $null = Assert-RealCheck $id ($brain.Token -match '^[0-9a-f]{64}$' -and $brain.Port -gt 0) "the brain wrote its port ($($brain.Port)) and a 32-byte hex token into --data"
            $h = Invoke-BuildHttp $brain 'GET' '/health'
            $null = Assert-RealCheck $id ($h.Status -eq 200 -and $h.Json.backend -eq 'mock' -and $null -eq $h.Json.model) "/health with the token: 200, backend mock, model null ($($h.Status) $(Get-BuildShort $h.Text 120))"
            $n0 = Invoke-BuildHttp $brain 'GET' '/health' -Token ''
            $n1 = Invoke-BuildHttp $brain 'GET' '/health' -Token ('x' * 64)
            $null = Assert-RealCheck $id ($n0.Status -eq 401 -and $n1.Status -eq 401) "no token and a wrong token are both 401 ($($n0.Status), $($n1.Status))"
            $pq = Invoke-BuildHttp $brain 'POST' '/classify' '{"task":"prompt_quality","schema_id":"prompt_quality@1","transcript_tail":{"turns":[{"role":"user","text":"fix it"}],"tool_out":""}}'
            $null = Assert-RealCheck $id ($pq.Status -eq 200 -and $pq.Json.labels.score -eq 1 -and $pq.Json.tier -eq 'model' -and $pq.Json.why -eq 'mock:prompt_quality@1') "a model task answers its canned labels: score 1, tier model, why mock:prompt_quality@1 ($($pq.Status) $(Get-BuildShort $pq.Text 140))"
            $fk = Invoke-BuildHttp $brain 'POST' '/classify' '{"task":"fail_kind","schema_id":"fail_kind@1","transcript_tail":{"turns":[],"tool_out":"pytest: 3 failed, 12 passed in 1.2s"}}'
            $null = Assert-RealCheck $id ($fk.Status -eq 200 -and $fk.Json.labels.kind -eq 'tests' -and $fk.Json.labels.n -eq 3 -and $fk.Json.labels.tool -eq 'pytest') "a regex task runs the real regex layer: tests, n 3, pytest ($($fk.Status) $(Get-BuildShort $fk.Text 140))"
            $us = Invoke-BuildHttp $brain 'GET' '/usage'
            $null = Assert-RealCheck $id ($us.Status -eq 200 -and $us.Json) "/usage answers ($($us.Status))"
            $uk = Invoke-BuildHttp $brain 'POST' '/classify' '{"task":"no_such_task","schema_id":"x@1","transcript_tail":{"turns":[],"tool_out":""}}'
            $bad = Invoke-BuildHttp $brain 'POST' '/classify' '{ not json'
            $mth = Invoke-BuildHttp $brain 'POST' '/health' '{}'
            $nf = Invoke-BuildHttp $brain 'GET' '/nothing'
            $loc = Invoke-BuildHttp $brain 'POST' '/install' '{"model":"x"}'
            $null = Assert-RealCheck $id ($uk.Status -eq 409 -and $bad.Status -eq 400 -and $mth.Status -eq 405 -and $nf.Status -eq 404) "an unknown task is 409, bad JSON 400, a wrong method 405, an unknown path 404 ($($uk.Status), $($bad.Status), $($mth.Status), $($nf.Status))"
            $null = Assert-RealCheck $id ($loc.Status -eq 404) "the mock has no local backend: /install is 404, so nothing is downloaded ($($loc.Status))"
            $log = Read-BuildFile (Join-Path $brain.Dir 'brain.log')
            $null = Assert-RealCheck $id ($log -cnotmatch [regex]::Escape($brain.Token)) 'the token is not in brain.log'
            $null = Assert-RealCheck $id (-not (Test-Path -LiteralPath (Join-Path $brain.Dir 'gemini-key'))) 'no gemini-key was written or needed'
        }
        finally { if ($brain) { Stop-BuildHolder $brain.Proc } }
        $null = Assert-RealCheck $id ((Get-BuildBrainStamp) -eq $before) "the real data\brain folder is as it was (no port, token, log or usage line added)"
        Write-RealHand $id 'covered by Tier 0, not run here: cargo test --manifest-path native/brain/Cargo.toml (tests/contract.rs, backends.rs, local.rs against a fake llama-server, anthropic.rs against a mock Anthropic, rules_vectors.rs)'
        if (Assert-RealGate $id 'a real llama-server install and model download for the local backend, and one billed Claude call with a key') { Write-RealHand $id 'a real llama-server, a model download and a billed Claude call are not made by this script' }
    } }

$S['real-gemini-eval.1'] = @{ What = 'data/brain-eval/eval_gemini.py run and score (python -I) against the mock brain with a small synthetic tails.json: every row 200 and well-formed, under 2500 ms, the results and summary written, no tail text kept; the real key and the live run stay by hand'; Run = {
        $id = 'real-gemini-eval.1'
        $py = Get-BuildPython
        if (-not $py) { Write-RealHand $id 'python is not on PATH: the eval is not run'; return }
        $evalSrc = Join-Path (Join-Path $script:RealRoot 'data') 'brain-eval'
        if (-not ((Test-Path -LiteralPath (Join-Path $evalSrc 'eval_gemini.py')) -and (Test-Path -LiteralPath (Join-Path $evalSrc 'eval_3b.py')))) { Write-RealHand $id 'data\brain-eval\eval_gemini.py is not here: the eval is not run'; return }
        $sb = New-RealSandbox 'gemini-eval' -NoTool
        $ev = Join-Path $sb.Root 'brain-eval'
        $null = New-Item -ItemType Directory -Path $ev -Force
        Copy-Item -LiteralPath (Join-Path $evalSrc 'eval_gemini.py') -Destination $ev
        Copy-Item -LiteralPath (Join-Path $evalSrc 'eval_3b.py') -Destination $ev
        $keyFile = Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'brain') 'gemini-key'
        $keyTime = if (Test-Path -LiteralPath $keyFile) { (Get-Item -LiteralPath $keyFile).LastWriteTimeUtc.Ticks } else { 0 }
        $before = Get-BuildBrainStamp
        # eight made-up cases, two per task, in tails.json's shape; the marker must never reach the results
        $mk = 'ZQXMARKERZQX'
        $cases = New-Object System.Collections.ArrayList
        $tails = @{
            scope_drift    = @{ key = 'drifted'; golds = @(@{ drifted = $true; asked = 1; done = 2; extra = @('lib/z.rs') }, @{ drifted = $false; asked = 1; done = 1; extra = @() }) }
            contradiction  = @{ key = 'contradicts'; golds = @(@{ contradicts = $true; earlier = 'a'; later = 'b' }, @{ contradicts = $false; earlier = ''; later = '' }) }
            unread_reply   = @{ key = 'answered'; golds = @(@{ asked = $true; answered = $false; question = 'q' }, @{ asked = $true; answered = $true; question = 'q' }) }
            prompt_quality = @{ key = 'score'; golds = @(@{ score = 1; issues = @('vague') }, @{ score = 3; issues = @() }) }
        }
        foreach ($t in 'scope_drift', 'contradiction', 'unread_reply', 'prompt_quality') {
            $k = 0
            foreach ($g in $tails[$t].golds) {
                $k++
                $null = $cases.Add([ordered]@{
                        id = "$t-0$k"; task = $t; schema_id = "$t@1"; key_field = $tails[$t].key; gold = $g
                        transcript_tail = [ordered]@{ chat = 'made up'; turns = @([ordered]@{ role = 'user'; text = "do the thing $mk $k" }, [ordered]@{ role = 'assistant'; text = "done $mk" }); tool_out = '' }
                    })
            }
        }
        $tj = ([ordered]@{ about = 'made up for real-build.ps1'; cases = @($cases) } | ConvertTo-Json -Depth 10)
        Write-BuildFile (Join-Path $ev 'tails.json') $tj
        $null = Assert-RealCheck $id ((@(($tj | ConvertFrom-Json).cases)).Count -eq 8) 'the made-up tails.json holds eight cases, two per task'
        $brain = $null
        try {
            $brain = Start-BuildBrain (Join-Path $sb.Root 'brain')
            if (-not $brain) { Write-RealHand $id 'data\brain\chatq-brain.exe is not built here: the eval is not run'; return }
            $run = Invoke-RealCmd -Sandbox $sb -Name 'eval-run' -File $py -Arguments @('-I', (Join-Path $ev 'eval_gemini.py'), 'run') -WorkDir $ev -TimeoutSec 120
            $res = Join-Path $ev 'results-gemini.json'
            $null = Assert-RealCheck $id ($run.Exit -eq 0 -and (Test-Path -LiteralPath $res) -and $run.Out -match '(?m)^health .*"backend": ?"mock"') "python -I eval_gemini.py run: exit 0, health says the mock, results-gemini.json written ($(Get-RunText $run))"
            $data = $null
            if (Test-Path -LiteralPath $res) { $data = (Read-BuildFile $res) | ConvertFrom-Json }
            if ($data) {
                $rows = @($data.rows)
                $okRows = @($rows | Where-Object { $_.status -eq 200 -and $_.answer.labels })
                $null = Assert-RealCheck $id ($rows.Count -eq 8 -and $okRows.Count -eq 8) "every one of the 8 rows is a 200 with labels ($($okRows.Count) of $($rows.Count))"
                $slow = @($rows | Where-Object { $_.ms -gt 2500 })
                $null = Assert-RealCheck $id ($slow.Count -eq 0 -and (@($rows | Where-Object { $_.retries -ne 0 })).Count -eq 0) "none over the overlay's 2500 ms and no 429 retry (slowest $((@($rows | ForEach-Object { $_.ms }) | Measure-Object -Maximum).Maximum) ms)"
                # each answer carries the key field of its schema, of the right kind
                $shape = $true
                foreach ($r in $rows) {
                    $l = $r.answer.labels; $kf = $r.key_field
                    $v = $l.$kf
                    if ($kf -eq 'score') { if ($v -isnot [int] -and $v -isnot [long] -and $v -isnot [double]) { $shape = $false } }
                    elseif ($v -isnot [bool]) { $shape = $false }
                }
                $null = Assert-RealCheck $id $shape 'each answer has its key field (drifted, contradicts, answered: a boolean; score: a number)'
                $null = Assert-RealCheck $id ((Read-BuildFile $res) -cnotmatch $mk) 'the results keep labels, never the tail text'
                $sum = $data.summary
                $null = Assert-RealCheck $id ($sum -and $sum.scope_drift.n -eq 2 -and $sum.prompt_quality.n -eq 2 -and $sum.total.over_2500 -eq 0 -and $null -ne $sum.prompt_quality.score_mae) "the summary has the four tasks (n 2 each), total.over_2500 0 and a prompt_quality score_mae ($(if ($sum) { Get-BuildShort ($sum.total | ConvertTo-Json -Compress) 100 } else { 'no summary' }))"
            }
            else { Write-RealFail $id 'results-gemini.json was not written, so no row could be checked' }
            $sc = Invoke-RealCmd -Sandbox $sb -Name 'eval-score' -File $py -Arguments @('-I', (Join-Path $ev 'eval_gemini.py'), 'score') -WorkDir $ev -TimeoutSec 60
            $null = Assert-RealCheck $id ($sc.Exit -eq 0 -and $sc.Out -match '(?m)^scope_drift ' -and $sc.Out -match '(?m)^prompt_quality ' -and $sc.Out -match '(?m)^total ') "score reprints the per-task lines and the total ($(Get-RunText $sc))"
            $r2 = Invoke-RealCmd -Sandbox $sb -Name 'eval-run-31' -File $py -Arguments @('-I', (Join-Path $ev 'eval_gemini.py'), 'run', '3.1') -WorkDir $ev -TimeoutSec 120
            $null = Assert-RealCheck $id ($r2.Exit -eq 0 -and (Test-Path -LiteralPath (Join-Path $ev 'results-gemini-3.1.json'))) "run 3.1 writes results-gemini-3.1.json beside the first ($(Get-RunText $r2))"
        }
        finally { if ($brain) { Stop-BuildHolder $brain.Proc } }
        $keyAfter = if (Test-Path -LiteralPath $keyFile) { (Get-Item -LiteralPath $keyFile).LastWriteTimeUtc.Ticks } else { 0 }
        $null = Assert-RealCheck $id ($keyAfter -eq $keyTime -and (Get-BuildBrainStamp) -eq $before) 'the real data\brain folder, its gemini-key included, is as it was (the key is never opened)'
        Write-RealHand $id 'the mock answers canned labels, so accuracy (key_correct, verdict_correct, precision, recall) and real latency are not measured here'
        if (Assert-RealGate $id 'python -I data\brain-eval\eval_gemini.py run against the release brain with the real Gemini key (about 40 billed calls, about 0.5 s apart)') { Write-RealHand $id 'the live Gemini run is not made by this script' }
    } }

# --- skin pack zips (S63) -------------------------------------------------------------

function Invoke-BuildPack {
    # the exe's pack CLI: @{ Exit; Json (the last JSON line); Out }
    param($Sandbox, [string]$Name, [string]$Exe, [string[]]$Arguments)
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name $Name -File $Exe -Arguments $Arguments -TimeoutSec 60
    $j = $null
    $line = @(($r.Out -split "`r?`n") | Where-Object { $_.Trim().StartsWith('{') } | Select-Object -Last 1)
    if ($line.Count -and $line[0]) { try { $j = $line[0] | ConvertFrom-Json } catch {} }
    return [pscustomobject]@{ Exit = $r.Exit; Json = $j; Out = $r.Out; TimedOut = $r.TimedOut }
}

$S['skin-zip-import-export.1'] = @{ What = 'the overlay exe pack CLI on real zips: export the starter, import it (a fresh data dir, then exists and --replace), zips made by Compress-Archive and tar.exe, and every refusal (not a zip, no skin.json, missing, usage, unknown id, a ../ entry); the pickers stay by hand'; Run = {
        $id = 'skin-zip-import-export.1'
        $exe = Join-Path $script:RealRoot 'native\overlay\target\release\chatq-overlay.exe'
        if (-not (Test-Path -LiteralPath $exe)) { Write-RealHand $id 'native\overlay\target\release\chatq-overlay.exe is not built here: the pack CLI is not run'; return }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $sb = New-RealSandbox 'skin-zip' -NoTool
        $d1 = Join-Path $sb.Root 'd1'
        $null = New-Item -ItemType Directory -Path $d1 -Force
        $zips = Join-Path $sb.Root 'zips'
        $null = New-Item -ItemType Directory -Path $zips -Force
        $l0 = Invoke-BuildPack $sb 'list0' $exe @('--skin-list', $d1)
        $starter = @($l0.Json.packs | Where-Object { $_.starter -eq $true })
        $null = Assert-RealCheck $id ($l0.Exit -eq 0 -and $l0.Json.outcome -eq 'listed' -and $starter.Count -eq 1 -and $starter[0].id -eq 'default') "--skin-list on an empty data dir: exit 0 and the starter Default pack ($($l0.Exit) $(Get-BuildShort $l0.Out 120))"
        # export the starter
        $zip = Join-Path $zips 'starter.zip'
        $x = Invoke-BuildPack $sb 'export-default' $exe @('--skin-export', $d1, 'default', $zip)
        $names = @(if (Test-Path -LiteralPath $zip) { Get-VsixNames $zip | ForEach-Object { $_.Replace('\', '/') } })
        $null = Assert-RealCheck $id ($x.Exit -eq 0 -and $x.Json.outcome -eq 'exported' -and $x.Json.starter -eq $true -and $x.Json.files -gt 0 -and (Test-Path -LiteralPath $zip)) "--skin-export default: exit 0, exported, starter true, $($x.Json.files) files, the zip written ($($x.Exit) $(Get-BuildShort $x.Out 120))"
        $null = Assert-RealCheck $id ([bool](@($names | Where-Object { $_ -match '(^|/)skin\.json$' })) -and [bool](@($names | Where-Object { $_ -match '(^|/)moods/idle\.png$' })) -and [bool](@($names | Where-Object { $_ -match '(^|/)moods/ready\.json$' }))) "the zip holds skin.json and moods\ with idle and ready ($($names.Count) entries)"
        $pid1 = [string]$x.Json.id
        # import it into a fresh data dir
        $d2 = Join-Path $sb.Root 'd2'
        $null = New-Item -ItemType Directory -Path $d2 -Force
        $i1 = Invoke-BuildPack $sb 'import1' $exe @('--skin-import', $d2, $zip)
        $skinDir = Join-Path (Join-Path $d2 'skins') $pid1
        $null = Assert-RealCheck $id ($i1.Exit -eq 0 -and $i1.Json.outcome -eq 'imported' -and $i1.Json.id -eq $pid1 -and (Test-Path -LiteralPath (Join-Path $skinDir 'skin.json')) -and (Test-Path -LiteralPath (Join-Path $skinDir 'moods\idle.png'))) "--skin-import into a fresh data dir: exit 0, imported as $pid1, skins\$pid1 has skin.json and moods\idle.png ($($i1.Exit) $(Get-BuildShort $i1.Out 120))"
        $lst = Invoke-BuildPack $sb 'list1' $exe @('--skin-list', $d2)
        $null = Assert-RealCheck $id ([bool](@($lst.Json.packs | Where-Object { $_.id -eq $pid1 -and $_.broken -eq '' -and $_.starter -eq $false }))) "--skin-list now shows the imported pack, not broken and not the starter"
        # the same again: exists (3), then --replace (0) keeping the old one aside
        $i2 = Invoke-BuildPack $sb 'import2' $exe @('--skin-import', $d2, $zip)
        $null = Assert-RealCheck $id ($i2.Exit -eq 3 -and $i2.Json.outcome -eq 'exists' -and $i2.Json.ok -eq $false) "the same zip again without --replace: exit 3, exists ($($i2.Exit) $($i2.Json.outcome))"
        $i3 = Invoke-BuildPack $sb 'import3' $exe @('--skin-import', $d2, $zip, '--replace')
        $kept = @(if (Test-Path -LiteralPath (Join-Path (Join-Path $d2 'skins') '.replaced')) { Get-ChildItem -LiteralPath (Join-Path (Join-Path $d2 'skins') '.replaced') -Directory })
        $null = Assert-RealCheck $id ($i3.Exit -eq 0 -and $i3.Json.outcome -eq 'imported' -and [string]$i3.Json.replaced -ne '' -and $kept.Count -eq 1) "--replace: exit 0, imported, the old one kept in skins\.replaced ($($i3.Exit) $(Get-BuildShort $i3.Out 140))"
        # export the imported pack by its id and compare with the first
        $zip2 = Join-Path $zips 'again.zip'
        $x2 = Invoke-BuildPack $sb 'export-id' $exe @('--skin-export', $d2, $pid1, $zip2)
        $null = Assert-RealCheck $id ($x2.Exit -eq 0 -and $x2.Json.starter -eq $false -and $x2.Json.files -eq $x.Json.files) "export by id round-trips: exit 0, $($x2.Json.files) files like the first ($($x2.Exit))"
        # zips made by other tools, laid flat (skin.json at the top)
        $src = Join-Path $sb.Root 'src'
        [System.IO.Compression.ZipFile]::ExtractToDirectory($zip, $src)
        $flat = @(Get-ChildItem -LiteralPath $src -Directory | Select-Object -First 1)
        $flatDir = if ($flat.Count -and (Test-Path -LiteralPath (Join-Path $flat[0].FullName 'skin.json'))) { $flat[0].FullName } else { $src }
        $zca = Join-Path $zips 'flat-compress-archive.zip'
        Compress-Archive -Path (Join-Path $flatDir '*') -DestinationPath $zca
        $zta = Join-Path $zips 'flat-tar.zip'
        $tar = Join-Path $env:SystemRoot 'System32\tar.exe'
        $tops = @(Get-ChildItem -LiteralPath $flatDir -Force | ForEach-Object { $_.Name })
        $rt = if (Test-Path -LiteralPath $tar) { Invoke-RealCmd -Sandbox $sb -Name 'tar' -File $tar -Arguments (@('-a', '-cf', $zta, '-C', $flatDir) + $tops) -TimeoutSec 60 } else { $null }
        foreach ($z in @(@('Compress-Archive', $zca), @('tar.exe', $zta))) {
            if (-not (Test-Path -LiteralPath $z[1])) { Write-RealHand $id "$($z[0]) did not make a zip here: that import is not run"; continue }
            $dz = Join-Path $sb.Root ('d-' + ($z[0] -replace '[^A-Za-z]', ''))
            $null = New-Item -ItemType Directory -Path $dz -Force
            $iz = Invoke-BuildPack $sb ('import-' + ($z[0] -replace '[^A-Za-z]', '')) $exe @('--skin-import', $dz, $z[1])
            $null = Assert-RealCheck $id ($iz.Exit -eq 0 -and $iz.Json.outcome -eq 'imported' -and (Test-Path -LiteralPath (Join-Path (Join-Path (Join-Path $dz 'skins') $iz.Json.id) 'moods\ready.png'))) "a flat zip from $($z[0]) imports: exit 0, imported as $($iz.Json.id), moods\ready.png there ($($iz.Exit) $(Get-BuildShort $iz.Out 100))"
        }
        # tar -C <dir> . names every entry ./x: what the importer does with a leading ./ is recorded, not assumed
        $zdot = Join-Path $zips 'tar-dot.zip'
        if (Test-Path -LiteralPath $tar) {
            $null = Invoke-RealCmd -Sandbox $sb -Name 'tar-dot' -File $tar -Arguments @('-a', '-cf', $zdot, '-C', $flatDir, '.') -TimeoutSec 60
            $dd = Join-Path $sb.Root 'd-dot'
            $null = New-Item -ItemType Directory -Path $dd -Force
            $idot = Invoke-BuildPack $sb 'import-dot' $exe @('--skin-import', $dd, $zdot)
            if ($idot.Exit -eq 0 -and $idot.Json.outcome -eq 'imported') { Write-RealPass $id "a zip whose entries start with ./ (tar -C dir .) imports ($($idot.Exit))" }
            elseif ($idot.Exit -eq 1 -and $idot.Json.error -match 'No skin\.json') { Write-RealHand $id "FINDING: a zip whose entries start with ./ (tar -a -cf x.zip -C dir .) is refused with 'No skin.json in this .zip'; the same files named without ./ import; Explorer and 7-Zip do not write ./, so by hand only matters for tar users" }
            else { Write-RealFail $id "a zip whose entries start with ./ gave an unexpected answer: exit $($idot.Exit) $(Get-BuildShort $idot.Out 140)" }
        }
        # refusals
        $nos = Join-Path $sb.Root 'nos'
        Write-BuildFile (Join-Path $nos 'a.txt') 'x'
        $zno = Join-Path $zips 'no-skin-json.zip'
        Compress-Archive -Path (Join-Path $nos '*') -DestinationPath $zno
        $junk = Join-Path $zips 'junk.zip'
        Write-BuildFile $junk 'this is not a zip file at all'
        $d3 = Join-Path $sb.Root 'd3'
        $null = New-Item -ItemType Directory -Path $d3 -Force
        $r1 = Invoke-BuildPack $sb 'ref-noskin' $exe @('--skin-import', $d3, $zno)
        $r2 = Invoke-BuildPack $sb 'ref-junk' $exe @('--skin-import', $d3, $junk)
        $r3 = Invoke-BuildPack $sb 'ref-missing' $exe @('--skin-import', $d3, (Join-Path $zips 'not-there.zip'))
        $null = Assert-RealCheck $id ($r1.Exit -eq 1 -and $r1.Json.outcome -eq 'refused' -and $r1.Json.error -match 'No skin\.json') "a zip with no skin.json: exit 1, refused, 'No skin.json in this .zip' ($($r1.Exit))"
        $null = Assert-RealCheck $id ($r2.Exit -eq 1 -and $r2.Json.outcome -eq 'refused' -and $r2.Json.error -match 'not a \.zip, or it is damaged') "a file that is not a zip: exit 1, 'not a .zip, or it is damaged' ($($r2.Exit))"
        $null = Assert-RealCheck $id ($r3.Exit -eq 1 -and $r3.Json.outcome -eq 'refused' -and $r3.Json.error -match 'Could not read') "a zip that is not there: exit 1, 'Could not read ...' ($($r3.Exit))"
        $u1 = Invoke-BuildPack $sb 'usage1' $exe @('--skin-import', $d3)
        $u2 = Invoke-BuildPack $sb 'usage2' $exe @('--skin-export', $d3, 'x')
        $null = Assert-RealCheck $id ($u1.Exit -eq 2 -and $u2.Exit -eq 2 -and $u1.Json.outcome -eq 'usage' -and $u1.Json.error -match '^usage: chatq-overlay --skin-import') "missing words: exit 2 and the usage line ($($u1.Exit), $($u2.Exit))"
        $e1 = Invoke-BuildPack $sb 'export-unknown' $exe @('--skin-export', $d3, 'no-such-pack', (Join-Path $zips 'x.zip'))
        $null = Assert-RealCheck $id ($e1.Exit -eq 1 -and $e1.Json.outcome -eq 'refused' -and $e1.Json.error -match 'There is no skin pack no-such-pack' -and -not (Test-Path -LiteralPath (Join-Path $zips 'x.zip'))) "export of an id that is not there: exit 1, 'There is no skin pack ...', no zip written ($($e1.Exit))"
        # a zip with a ../ entry: the pack comes in, the stray file does not land outside skins\<id>
        $zslip = Join-Path $zips 'slip.zip'
        $zf = [System.IO.Compression.ZipFile]::Open($zslip, 'Create')
        try {
            foreach ($f in Get-ChildItem -LiteralPath $flatDir -Recurse -File) {
                $rel = $f.FullName.Substring($flatDir.TrimEnd('\').Length + 1).Replace('\', '/')
                $null = [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zf, $f.FullName, $rel)
            }
            $null = [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zf, (Join-Path $nos 'a.txt'), '../evil.txt')
        }
        finally { $zf.Dispose() }
        $d4 = Join-Path $sb.Root 'd4'
        $null = New-Item -ItemType Directory -Path $d4 -Force
        $sl = Invoke-BuildPack $sb 'import-slip' $exe @('--skin-import', $d4, $zslip)
        $stray = @(Get-ChildItem -LiteralPath $sb.Root -Recurse -Force -Filter 'evil.txt' -EA SilentlyContinue)
        $null = Assert-RealCheck $id ($stray.Count -eq 0) "a ../evil.txt entry wrote no file anywhere under the sandbox (import: exit $($sl.Exit) $($sl.Json.outcome))"
        $null = Assert-RealCheck $id ($sl.Exit -eq 0 -or $sl.Exit -eq 1) "that zip is imported or refused, never a crash ($($sl.Exit))"
        Write-RealHand $id 'zips made in Explorer (Send to > Compressed folder) and with 7-Zip, the Open and Save windows (--pick), the message boxes and the panel buttons: Win32 windows are not driven by this script'
        if (Assert-RealGate $id 'the panel Skin menu: Import skin pack... and Export skin pack... with the Explorer pickers, a zip from Explorer and one from 7-Zip') { Write-RealHand $id 'the pickers, the boxes and the real panel are not driven by this script' }
    } }

#@@SCENARIOS@@

exit (Invoke-RealScenarios -Name 'real-build' -Scenarios $S -Only $Only -List:$List -Real:$Real)
