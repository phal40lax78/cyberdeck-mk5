# tests/vectors/pair-qr.ps1: native/vectors/pair-qr.json, the pairing link as
# a QR code: Get-ChatqQrVersion at each version's edge and New-ChatqQrCode
# with the mask it picks itself (src/phone.ps1). chatq_core::qr is the native
# side, run by native/crates/chatq-core/tests/pair_vectors.rs. The forced
# masks are pinned against a known encoder by tests/fixtures/qr-vector.json.

function Get-NvPairQrText {
    # an input's text: as given, or $In.length characters of a fixed cycle
    param($In)
    if ($In.PSObject.Properties['text']) { return [string]$In.text }
    $abc = 'abcdefghijklmnopqrstuvwxyz0123456789-_.&=#?/:'
    $n = [int]$In.length
    return ($abc * ([int][math]::Floor($n / $abc.Length) + 1)).Substring(0, $n)
}

Register-NvVector -Name 'pair-qr' -About 'The pairing link as a QR code (src/phone.ps1): kind versions is Get-ChatqQrVersion of each length; kind code is New-ChatqQrCode of the text (given, or that many characters of a fixed cycle) with the mask it picks - version, mask and the rows as 0 and 1, or its refusal; kind plan is Get-ChatqPairQrPlan of a config.json''s reply block, the link''s h= being PC whatever this computer is called.' -Cases {
    # the last length each version holds, and the first it does not
    $lengths = @(0, 1)
    foreach ($cap in 17, 32, 53, 78, 106, 134, 154, 192, 230, 271, 321, 367, 425, 458, 520, 586, 644, 718, 792, 858) { $lengths += $cap, ($cap + 1) }
    [ordered]@{ name = 'the versions at their edges'; input = [ordered]@{ kind = 'versions'; lengths = @($lengths) } }
    foreach ($c in @(@(1, 17), @(6, 134), @(7, 154), @(9, 230), @(10, 231), @(14, 458), @(20, 858))) {
        [ordered]@{ name = "version $($c[0]), $($c[1]) bytes"; input = [ordered]@{ kind = 'code'; length = $c[1] } }
    }
    [ordered]@{ name = 'no bytes at all'; input = [ordered]@{ kind = 'code'; text = '' } }
    [ordered]@{ name = 'more bytes than characters'; input = [ordered]@{ kind = 'code'; text = (U 'caf\u00E9 \uD55C\uAE00 \uD83D\uDE00') } }
    $pv = Get-Content -LiteralPath (Join-Path $root 'tests\fixtures\pair-vector.json') -Raw | ConvertFrom-Json
    $link = 'https://phal40lax78.github.io/cyberdeck-mk5/reply.html#k=v%3D2%26m%3Dpair%26s%3Dhttps%253A%252F%252Fntfy.sh%26t%3Dchatq-aaaaaaaaaaaaaaaaaaaaaaaa%26a%3D' +
        $pv.pid + '%26n%3D' + $pv.modulus + '%26x%3D' + $pv.exponent + '%26h%3DPC'
    [ordered]@{ name = 'a pairing link'; input = [ordered]@{ kind = 'code'; text = $link } }
    [ordered]@{ name = 'a byte too long'; input = [ordered]@{ kind = 'code'; length = 859 } }
    # what a code would take: the defaults, a server, page and relay of its
    # own, and a page too long for any version
    $plans = [ordered]@{
        'the defaults' = [ordered]@{}
        'its own server, page and relay' = [ordered]@{ server = 'https://ntfy.example.org/'; page = 'https://example.org/r.html'; relay = 'https://relay.example.org/x/' }
        'a page no version holds' = [ordered]@{ page = 'https://example.org/' + ('p' * 900) + '.html' }
    }
    foreach ($k in $plans.Keys) {
        [ordered]@{ name = "a plan: $k"; input = [ordered]@{ kind = 'plan'; config = [ordered]@{ reply = $plans[$k] } } }
    }
} -Expect {
    param($In, $Name)
    if ([string]$In.kind -eq 'versions') {
        return [ordered]@{ versions = @(foreach ($n in $In.lengths) { Get-ChatqQrVersion ([int]$n) }) }
    }
    if ([string]$In.kind -eq 'plan') {
        # the plan reads the link's length: one with a fixed h=, so the vector
        # is the same on every computer
        $real = ${function:Get-ChatqPairLink}
        function Get-ChatqPairLink {
            param($Rc, [string]$PairId, [byte[]]$Modulus, [byte[]]$Exponent)
            (& $real $Rc $PairId $Modulus $Exponent) -replace '&h=[^&]*', '&h=PC'
        }
        $p = Get-ChatqPairQrPlan $In.config
        return [ordered]@{ length = [int]$p.Length; version = [int]$p.Version; cols = [int]$p.Cols; rows = [int]$p.Rows }
    }
    try { $c = New-ChatqQrCode (Get-NvPairQrText $In) }
    catch { return [ordered]@{ error = [string]$_.Exception.Message } }
    $all = -join @(foreach ($m in $c.Modules) { [string]$m })
    return [ordered]@{ version = [int]$c.Version; mask = [int]$c.Mask; rows = @(for ($y = 0; $y -lt $c.Size; $y++) { $all.Substring($y * $c.Size, $c.Size) }) }
}
