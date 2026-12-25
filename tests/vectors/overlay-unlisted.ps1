# tests/vectors/overlay-unlisted.ps1: the head check of the chip's native open,
# as the Rust overlay does it itself (native/overlay/collect/src/unlisted.rs).
# The generator for native/vectors/overlay-unlisted.json; the runner is
# native/overlay/collect/tests/unlisted.rs.
#
# Kinds of input:
# - jsonAt: Read-ChatJsonStringAt of text from an index; the value, or null
# - entrypoint: Get-ChatEntrypointIn of text, with -Last or not
# - why: Get-ChatUnlistedWhy of a head and a tail
# - headTail: Read-ChatHeadTail of a file made of parts (a repeat count of
#   'x', text, or hex bytes); null for a file that is not there. The answer
#   is the lengths and the ends of what it read, not its text. Where a
#   multi-byte char is cut at a 64 KB mark (whyOnly), 5.1's decoder and
#   Rust's may count the U+FFFD they make differently: only the length and
#   Get-ChatUnlistedWhy of what was read are compared.
#
# Windows PowerShell 5.1 is what the Rust replays (spec D3); a case the two
# editions answer alike is checked for both.

function New-NvOverlayUnlistedCase([string]$Name, [string]$Kind, $Fields) {
    $i = [ordered]@{ kind = $Kind }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

# a file's bytes from its parts, under the case's data/
function Set-NvOverlayUnlistedFile($In, [string]$Dir) {
    $p = Join-Path $Dir 'chat.jsonl'
    if ((Get-NvHas $In 'missing') -and $In.missing) { return $p }
    $fs = [IO.File]::Create($p)
    try {
        foreach ($x in @(if (Get-NvHas $In 'parts') { $In.parts })) {
            if (Get-NvHas $x 'fill') { $b = $script:NvUtf8.GetBytes(('x' * [int]$x.fill)) }
            elseif (Get-NvHas $x 'hex') { $b = ConvertFrom-NvHex ([string]$x.hex) }
            else { $b = $script:NvUtf8.GetBytes([string]$x.text) }
            $fs.Write($b, 0, $b.Length)
        }
    }
    finally { $fs.Dispose() }
    return $p
}

function Get-NvOverlayUnlistedEnds([string]$Text) {
    # the first and the last 16 chars, whole when it is shorter
    $n = [Math]::Min(16, $Text.Length)
    [ordered]@{ first = $Text.Substring(0, $n); last = $Text.Substring($Text.Length - $n) }
}

Register-NvVector -Name 'overlay-unlisted' -About 'The head check of the chip''s native open, as the Rust overlay does it itself: Read-ChatJsonStringAt, Get-ChatEntrypointIn, Get-ChatUnlistedWhy and Read-ChatHeadTail' -Cases {
    $mc = { param($n, $k, $f) New-NvOverlayUnlistedCase $n $k $f }
    $ep = { param($v) '{"type":"user","entrypoint":"' + $v + '","n":1}' }
    $eps = { param($v) '{"type":"user","entrypoint": "' + $v + '","n":1}' }

    # --- jsonAt ------------------------------------------------------------------
    foreach ($d in @(
            ,@('plain', 'abc"rest', 0)
            ,@('an escaped quote inside', 'a\"b"x', 0)
            ,@('a unicode escape', ('caf' + [char]92 + 'u00e9"'), 0)
            ,@('a unicode escape of ASCII', ('A' + [char]92 + 'u0042"'), 0)
            ,@('a \n escape', 'a\nb"', 0)
            ,@('an escaped backslash before the quote', 'a\\"z', 0)
            ,@('an escape PowerShell may not read', 'a\qb"', 0)
            ,@('the empty string', '"', 0)
            ,@('from the middle', 'xx"yy"', 3)
            ,@('cut off', 'abc', 0)
            ,@('cut off after a backslash', 'abc\', 0)
            ,@('cut off after an escaped quote', 'a\"', 0)
            ,@('nothing from the end', 'abc', 3)
        )) {
        & $mc ('jsonAt: ' + $d[0]) 'jsonAt' ([ordered]@{ text = $d[1]; from = $d[2] })
    }

    # --- entrypoint --------------------------------------------------------------
    $both1 = (& $eps 'spaced') + "`n" + (& $ep 'tight')
    $both2 = (& $ep 'tight') + "`n" + (& $eps 'spaced')
    foreach ($d in @(
            ,@('none', '{"type":"user"}')
            ,@('a key in capitals is no key', '{"Entrypoint":"sdk-cli"}')
            ,@('the tight form', (& $ep 'claude-vscode'))
            ,@('the spaced form only', (& $eps 'sdk-ts'))
            ,@('an empty value', (& $ep ''))
            ,@('an escaped value', ('{"entrypoint":"sdk' + [char]92 + 'u002dcli"}'))
            ,@('a value cut off', '{"entrypoint":"sdk')
            ,@('two tight ones', (& $ep 'first') + "`n" + (& $ep 'second'))
            ,@('the spaced one first, then the tight', $both1)
            ,@('the tight one first, then the spaced', $both2)
            ,@('a second one cut off', (& $ep 'first') + "`n" + '{"entrypoint":"sd')
            ,@('the spaced one cut off, the tight whole', '{"entrypoint": "sd' + "`n" + (& $ep 'ok'))
        )) {
        foreach ($last in $false, $true) {
            & $mc ("entrypoint: $($d[0]), last $last") 'entrypoint' ([ordered]@{ text = $d[1]; last = $last })
        }
    }

    # --- why ---------------------------------------------------------------------
    foreach ($d in @(
            ,@('head sdk-cli', (& $ep 'sdk-cli'), '')
            ,@('head sdk-ts', (& $ep 'sdk-ts'), '')
            ,@('head sdk-py', (& $ep 'sdk-py'), '')
            ,@('head sdk-ts in capitals', (& $ep 'SDK-TS'), '')
            ,@('head sdk-ts in capitals over an sdk tail', (& $ep 'SDK-TS'), (& $ep 'sdk-cli'))
            ,@('head spaced sdk-cli', (& $eps 'sdk-cli'), '')
            ,@('head claude-vscode, tail sdk-cli: the tail is not consulted', (& $ep 'claude-vscode'), (& $ep 'sdk-cli'))
            ,@('head empty entrypoint, tail sdk-cli', (& $ep ''), (& $ep 'sdk-cli'))
            ,@('no head entrypoint, tail sdk-cli', '{"type":"user"}', (& $ep 'sdk-cli'))
            ,@('no head entrypoint, tail sdk-ts in capitals', '{"type":"user"}', (& $ep 'Sdk-Ts'))
            ,@('no head entrypoint, tail not sdk', '{"type":"user"}', (& $ep 'claude-vscode'))
            ,@('tail whose last is sdk', '{"type":"user"}', (& $ep 'claude-vscode') + "`n" + (& $ep 'sdk-cli'))
            ,@('tail whose first is sdk, last not', '{"type":"user"}', (& $ep 'sdk-cli') + "`n" + (& $ep 'claude-vscode'))
            ,@('tail whose last is the spaced form', '{"type":"user"}', (& $ep 'claude-vscode') + "`n" + (& $eps 'sdk-py'))
            ,@('no entrypoint anywhere', '{"type":"user"}', '{"type":"assistant"}')
            ,@('nothing at all', '', '')
        )) {
        & $mc ('why: ' + $d[0]) 'why' ([ordered]@{ head = $d[1]; tail = $d[2] })
    }

    # --- headTail ----------------------------------------------------------------
    $sdk = '{"entrypoint":"sdk-cli"}'
    & $mc 'headTail: a file that is not there' 'headTail' ([ordered]@{ missing = $true })
    & $mc 'headTail: a 0-byte file' 'headTail' ([ordered]@{ parts = @() })
    & $mc 'headTail: a short file' 'headTail' ([ordered]@{ parts = @([ordered]@{ text = 'hello' }) })
    & $mc 'headTail: 65536 bytes' 'headTail' ([ordered]@{ parts = @([ordered]@{ fill = 65535 }, [ordered]@{ text = 'z' }) })
    & $mc 'headTail: 65537 bytes' 'headTail' ([ordered]@{ parts = @([ordered]@{ text = 'a' }, [ordered]@{ fill = 65535 }, [ordered]@{ text = 'z' }) })
    & $mc 'headTail: an entrypoint only in the tail of a long file' 'headTail' ([ordered]@{ parts = @([ordered]@{ fill = 70000 }, [ordered]@{ text = $sdk }) })
    & $mc 'headTail: a UTF-8 char whole inside the head' 'headTail' ([ordered]@{ parts = @([ordered]@{ text = 'caf' }, [ordered]@{ hex = 'c3a9' }, [ordered]@{ text = '!' }) })
    & $mc 'headTail: a UTF-8 char cut at the end of the head' 'headTail' ([ordered]@{ whyOnly = $true; parts = @([ordered]@{ fill = 65535 }, [ordered]@{ hex = 'c3a9' }, [ordered]@{ text = $sdk }) })
    & $mc 'headTail: a UTF-8 char cut at the start of the tail' 'headTail' ([ordered]@{ whyOnly = $true; parts = @([ordered]@{ text = '{"entrypoint":"claude-vscode"}' }, [ordered]@{ fill = 40000 }, [ordered]@{ hex = 'c3a9' }, [ordered]@{ fill = 65535 }) })
    & $mc 'headTail: a 3-byte char cut at both marks' 'headTail' ([ordered]@{ whyOnly = $true; parts = @([ordered]@{ fill = 65535 }, [ordered]@{ hex = 'e282ac' }, [ordered]@{ fill = 65534 }, [ordered]@{ hex = 'e282ac' }, [ordered]@{ text = $sdk }) })
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    switch ($kind) {
        'jsonAt' {
            $r = Read-ChatJsonStringAt ([string]$In.text) ([int]$In.from)
            if ($null -eq $r) { return $null }
            return [string]$r.Value
        }
        'entrypoint' {
            $r = if ([bool]$In.last) { Get-ChatEntrypointIn ([string]$In.text) -Last } else { Get-ChatEntrypointIn ([string]$In.text) }
            if ($null -eq $r) { return $null }
            return [string]$r
        }
        'why' { return [string](Get-ChatUnlistedWhy ([string]$In.head) ([string]$In.tail)) }
        'headTail' {
            $dir = Enter-NvData $Name
            $p = Set-NvOverlayUnlistedFile $In $dir
            $r = Read-ChatHeadTail $p
            if ($null -eq $r) { return $null }
            if ((Get-NvHas $In 'whyOnly') -and $In.whyOnly) {
                return [ordered]@{ length = [int64]$r.Length; why = [string](Get-ChatUnlistedWhy $r.Head $r.Tail) }
            }
            $h = Get-NvOverlayUnlistedEnds ([string]$r.Head)
            $t = Get-NvOverlayUnlistedEnds ([string]$r.Tail)
            return [ordered]@{ length = [int64]$r.Length; headLen = $r.Head.Length; tailLen = $r.Tail.Length; headFirst = $h.first; tailLast = $t.last }
        }
        default { throw "overlay-unlisted: a kind '$kind'" }
    }
}
