# tests/vectors/pair-crypto.ps1: native/vectors/pair-crypto.json, what opening
# a pairing answer gives: Unprotect-ChatqPairMessage (src/phone.ps1) with the
# private key of tests/fixtures/pair-vector.json, over the messages Node's own
# crypto sealed in tests/fixtures/pair-open.json (make-pair-vector.js), and
# Get-ChatqPairCode of the key in an answer that opens. chatq_core::pairing
# and chatq_core::rsa are the native side, run by
# native/crates/chatq-core/tests/pair_vectors.rs.
#
# What follows "could not be read: " is .NET's text or the native one, so it
# is masked. The keys and messages are made up for the fixtures.

function Get-NvPairCryptoFixture {
    param([string]$Name)
    return Get-Content -LiteralPath (Join-Path $root "tests\fixtures\$Name") -Raw | ConvertFrom-Json
}

Register-NvVector -Name 'pair-crypto' -About 'A pairing answer opened: Unprotect-ChatqPairMessage (src/phone.ps1) with the private key of tests/fixtures/pair-vector.json, the message sealed by Node''s crypto (tests/fixtures/pair-open.json), for the pairing id in pid - ok, the refusal (what follows could not be read: as *), and for an answer that opens its label, ts, d and the code Get-ChatqPairCode gives.' -Cases {
    $fx = Get-NvPairCryptoFixture 'pair-open.json'
    foreach ($c in @($fx.cases)) {
        [ordered]@{ name = [string]$c.name; input = [ordered]@{ pid = [string]$fx.pid; message = [string]$c.message } }
    }
    $good = [string]@($fx.cases)[0].message
    [ordered]@{ name = 'another pairing''s id'; input = [ordered]@{ pid = 'zzzzzzzzzz'; message = $good } }
    [ordered]@{ name = 'no pairing in progress'; input = [ordered]@{ pid = ''; message = $good } }
    [ordered]@{ name = 'white space around'; input = [ordered]@{ pid = [string]$fx.pid; message = " $good`n" } }
} -Expect {
    param($In, $Name)
    $key = (Get-NvPairCryptoFixture 'pair-vector.json').private | ConvertTo-Json -Compress
    $u = Unprotect-ChatqPairMessage -Message ([string]$In.message) -KeyJson $key -PairId ([string]$In.pid)
    if (-not $u.Ok) {
        return [ordered]@{ ok = $false; error = ([string]$u.Error -replace '(?s)^(could not be read: ).*$', '$1*') }
    }
    $d = ConvertFrom-ChatqB64Url ([string]$u.Payload.d)
    return [ordered]@{ ok = $true; d = [string]$u.Payload.d; label = [string]$u.Payload.label; ts = [string]$u.Payload.ts; code = (Get-ChatqPairCode $d) }
}
