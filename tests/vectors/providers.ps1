# tests/vectors/providers.ps1: native/vectors/providers.json, the data of
# $script:ChatProviders (src/providers.ps1) that the Rust table holds too
# (native/crates/chatq-core/src/provider.rs). Input {} asks for the keys in
# order; {key} for that provider's gauge letters (Letter), its CLI name
# (Exe), the variables that name the CLI and move its home (ExeEnv, HomeEnv),
# its mode words with the CLI's argument for each (Modes), and its wait on a
# chat held open elsewhere (HeldWhy), each null or empty where the provider
# has none. Read by native/crates/chatq-core/tests/provider_vectors.rs.

function Get-NvProviderData($Key) {
    $p = $script:ChatProviders[$Key]
    $modes = [ordered]@{}
    $m = Get-ChatField $p 'Modes'
    if ($m) { foreach ($w in $m.Keys) { $modes[[string]$w] = [string]$m[$w] } }
    $h = Get-ChatField $p 'HeldWhy'
    return [ordered]@{
        letter  = Get-ChatField $p 'Letter'
        exe     = Get-ChatField $p 'Exe'
        exeEnv  = Get-ChatField $p 'ExeEnv'
        homeEnv = Get-ChatField $p 'HomeEnv'
        modes   = $modes
        held    = if ($h) { [ordered]@{ why = $h.Why; said = $h.Said; gaveUp = $h.GaveUp } } else { $null }
    }
}

Register-NvVector -Name 'providers' -About 'the providers as data ($script:ChatProviders): their keys in order, and for each its CLI name, the variables that name the CLI and move its home, its mode words with the CLI argument for each, and the words of a chat held open elsewhere' -Cases {
    [ordered]@{ name = 'the keys, in order'; input = [ordered]@{} }
    foreach ($k in 'claude', 'copilot', 'codex', 'gemini', 'antigravity', 'copilotcli') {
        [ordered]@{ name = $k; input = [ordered]@{ key = $k } }
    }
} -Expect {
    param($In, $Name)
    if (-not (Get-NvHas $In 'key')) { return , @($script:ChatProviders.Keys | ForEach-Object { [string]$_ }) }
    return Get-NvProviderData ([string]$In.key)
}
