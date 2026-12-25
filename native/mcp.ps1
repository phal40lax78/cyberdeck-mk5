<#
Packs chatq-mcp, chatq's tools for Claude Desktop (five read-only tools), as a
Desktop Extension: R/bin/<version>/chatq.mcpb, a zip of
    manifest.json         native/overlay/mcp/manifest.json, version filled in
    icon.png              extension/icon.png
    server/chatq-mcp.exe

    powershell -NoProfile -File native\mcp.ps1 [-Version <v>] [-Exe <path>] [-Root <R>] [-TargetDir <dir>]

- The version is -Version, else the crate's own, native/overlay/mcp/Cargo.toml:
  the exe says that one, and the loader's is another until the crate is bumped
  with the overlay (FUTURE_WORK.md, "An MCP server of chatq's own tools"). The
  manifest holds 0.0.0 for it.
- Unless -Exe is given, chatq-mcp is built from the checkout this script sits
  in (not R) as stage.ps1 builds the others: release, --locked,
  native/.cargo/config.toml's crt-static, the msvc target, -j 4, into
  -TargetDir (stage.ps1's default: pass one outside the repo, so VS Code's
  file watcher never sees target/).
- The exe is asked its version before anything is written, through a process
  of its own: it must say chatq-mcp <version>, or the script stops. An exe
  of another version never goes into a pack of this one.
- The manifest is checked with `npx @anthropic-ai/mcpb validate` when npx is
  found, on the filled manifest with the icon beside it, as validate looks
  for it; the script says so when npx is not found, and stops when validate
  refuses. The two files are staged in -TargetDir\mcpb\<version>.
- An earlier chatq.mcpb of the version is replaced, once the new one is
  whole: it is written beside and renamed over.

This file is ASCII, for the reason tests/run-tests.ps1 gives. Windows
PowerShell 5.1 runs it: the zip is made with System.IO.Compression, whose
entries are named with a forward slash as written here.
#>
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$Version,
    [string]$Exe,
    [string]$TargetDir = (Join-Path $PSScriptRoot 'target')
)
$ErrorActionPreference = 'Stop'
# a refusal is one plain line on stderr and exit 1, not an error record
# wrapped at the console's width
trap { [Console]::Error.WriteLine("mcp: $($_.Exception.Message)"); exit 1 }
$target = 'x86_64-pc-windows-msvc'
$placeholder = '0.0.0'

if ([Environment]::OSVersion.Platform -ne 'Win32NT') { throw 'Windows only: the manifest says win32' }
# absolute, as cargo runs from the checkout and not from here
$here = (Get-Location).ProviderPath
$Root = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $Root))
$TargetDir = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $TargetDir))
if ($Exe) { $Exe = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $Exe)) }
$repo = Split-Path -Parent $PSScriptRoot

if ($Version) { $v = $Version }
else {
    $crate = Join-Path $repo 'native\overlay\mcp\Cargo.toml'
    if (-not (Test-Path -LiteralPath $crate -PathType Leaf)) { throw "no $crate" }
    $m = [regex]::Match([IO.File]::ReadAllText($crate), '(?m)^version = "(\d+\.\d+\.\d+)"')
    if (-not $m.Success) { throw "no version in $crate" }
    $v = $m.Groups[1].Value
}
if ($v -notmatch '^\d+\.\d+\.\d+$') { throw "'$v' is not a version like 1.3.23" }

$manifestSrc = Join-Path $repo 'native\overlay\mcp\manifest.json'
$iconSrc = Join-Path $repo 'extension\icon.png'
foreach ($f in $manifestSrc, $iconSrc) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw "no $f" }
}

if (-not $Exe) {
    $built = Join-Path (Join-Path (Join-Path $TargetDir $target) 'release') 'chatq-mcp.exe'
    Push-Location $repo
    try {
        # a workspace of its own until it joins the overlay's; then
        # native/overlay/Cargo.toml with -p chatq-mcp (FUTURE_WORK.md, as above)
        $argList = @('build', '--release', '--locked', '--manifest-path', 'native/overlay/mcp/Cargo.toml', '--config', 'native/.cargo/config.toml', '--target', $target, '-j', '4', '--target-dir', $TargetDir)
        Write-Host "cargo $($argList -join ' ')"
        & cargo @argList
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
    }
    finally { Pop-Location }
    $Exe = $built
}
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "no build at $Exe" }

function Get-McpAnswer([string]$ExePath, [string[]]$ArgList) {
    # what the exe says on stdout, waited for before it is read: one line,
    # which fits in the pipe
    $si = New-Object System.Diagnostics.ProcessStartInfo
    $si.FileName = $ExePath
    # backslashes before the closing quote are doubled, or C:\ would end in \"
    $si.Arguments = ($ArgList | ForEach-Object { '"' + ($_ -replace '(\\+)$', '$1$1') + '"' }) -join ' '
    $si.UseShellExecute = $false
    $si.CreateNoWindow = $true
    $si.RedirectStandardInput = $true
    $si.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($si)
    try {
        $p.StandardInput.Close()
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {}; throw "$ExePath gave no answer within 10 s" }
        return [pscustomobject]@{ Code = $p.ExitCode; Said = $p.StandardOutput.ReadToEnd().TrimEnd([char[]]"`r`n") }
    }
    finally { $p.Dispose() }
}
$a = Get-McpAnswer $Exe @('--version')
if ($a.Code -ne 0 -or $a.Said -cne "chatq-mcp $v") { throw "$Exe is not chatq-mcp $v (exit $($a.Code), said '$($a.Said)') - build it again" }

# the manifest with its version filled in: by text, as ConvertTo-Json in 5.1
# would rewrite every line of it
$utf8 = New-Object System.Text.UTF8Encoding $false
$manifest = [IO.File]::ReadAllText($manifestSrc, $utf8)
$re = '"version"\s*:\s*"' + [regex]::Escape($placeholder) + '"'
if (-not [regex]::IsMatch($manifest, $re)) { throw "no `"version`": `"$placeholder`" in $manifestSrc" }
$manifest = ([regex]$re).Replace($manifest, ('"version": "{0}"' -f $v), 1)
if (($manifest | ConvertFrom-Json).version -cne $v) { throw "the manifest's version is not $v after it was filled in" }

$stage = Join-Path (Join-Path $TargetDir 'mcpb') $v
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
$null = New-Item -ItemType Directory -Path $stage -Force
$manifestFile = Join-Path $stage 'manifest.json'
$iconFile = Join-Path $stage 'icon.png'
[IO.File]::WriteAllText($manifestFile, $manifest, $utf8)
Copy-Item -LiteralPath $iconSrc -Destination $iconFile

$npx = Get-Command npx -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($npx) {
    Write-Host "npx -y @anthropic-ai/mcpb validate $manifestFile"
    & $npx.Source -y '@anthropic-ai/mcpb' validate $manifestFile
    if ($LASTEXITCODE -ne 0) { throw "mcpb validate refused the manifest (exit $LASTEXITCODE)" }
}
else { Write-Host 'npx was not found: the manifest was not validated' }

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$to = [IO.Path]::Combine($Root, 'bin', $v)
$null = New-Item -ItemType Directory -Path $to -Force
$pack = Join-Path $to 'chatq.mcpb'
$part = "$pack.part"
Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
$zip = [IO.Compression.ZipFile]::Open($part, [IO.Compression.ZipArchiveMode]::Create)
try {
    $entries = @(
        @{ Name = 'manifest.json'; Path = $manifestFile },
        @{ Name = 'icon.png'; Path = $iconFile },
        @{ Name = 'server/chatq-mcp.exe'; Path = $Exe }
    )
    foreach ($e in $entries) {
        $ze = $zip.CreateEntry($e.Name, [IO.Compression.CompressionLevel]::Optimal)
        $dst = $ze.Open()
        try {
            $src = [IO.File]::OpenRead($e.Path)
            try { $src.CopyTo($dst) } finally { $src.Dispose() }
        }
        finally { $dst.Dispose() }
    }
}
catch {
    $zip.Dispose()
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    throw
}
$zip.Dispose()
if (Test-Path -LiteralPath $pack) { Remove-Item -LiteralPath $pack -Force }
[IO.File]::Move($part, $pack)
Write-Host "packed $pack ($((Get-Item -LiteralPath $pack).Length) bytes): chatq-mcp $v"
