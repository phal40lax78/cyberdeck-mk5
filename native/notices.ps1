<#
Writes THIRD-PARTY-NOTICES.html, the licence notices that ship beside
chatq-overlay.exe, with cargo-about (pinned at 0.9.2, so the notices change
only when we change them). The one Windows exe is the panel and the watcher,
so the overlay's graph holds both: overlay/about.toml and about.hbs.
native/stage.ps1 and .github/workflows/test.yml run it.

    powershell -NoProfile -File native\notices.ps1 -Out <file> [-CargoAbout <exe>]

This file is ASCII, for the reason tests/run-tests.ps1 gives.
#>
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$CargoAbout = 'cargo-about'
)
$ErrorActionPreference = 'Stop'
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$f = 'overlay/Cargo.toml', 'overlay/about.toml', 'overlay/about.hbs' | ForEach-Object { Join-Path $PSScriptRoot $_ }
# a part first: a run that fails leaves no new file that looks whole
$part = "$Out.part"
Write-Host "$CargoAbout generate (overlay/Cargo.toml)"
& $CargoAbout generate --locked --manifest-path $f[0] -c $f[1] $f[2] -o $part
if ($LASTEXITCODE -ne 0) { throw "cargo-about generate failed for native/overlay/Cargo.toml (exit $LASTEXITCODE)" }
Move-Item -LiteralPath $part -Destination $Out -Force
