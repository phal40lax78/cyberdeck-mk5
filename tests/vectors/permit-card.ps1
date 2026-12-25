# tests/vectors/permit-card.ps1: native/vectors/permit-card.json, a permission
# request as it goes to the phone (src/permit.ps1): the card's plaintext
# (New-ChatqPermitCardJson) and the push's words (Get-ChatqPermitPushText).
# Read by native/crates/chatq-core/tests/permit_card_vectors.rs, which holds
# chatq_core::permitcard to them.
#
# A case is {tool, what, detail, hidden, title, cwd, seq, until}: what, detail
# and hidden are Get-ChatqPermitExcerpt's, whose own vector is permit-excerpt.
# The digest is one text for all of them.
#
# Not here: a drive's root, where Split-Path answers with the folder
# PowerShell itself stands in, and a share's root, which is '' under 5.1 and
# its name under 7. permitcard answers 'C:' and the share's name.

function New-NvCardCase([string]$Name, $Over) {
    $in = [ordered]@{
        tool = 'Bash'; what = 'npm test'; detail = 'run the unit tests'; hidden = $false
        title = 'Fix the login page'; cwd = 'C:\work\web'; seq = 7; until = '2026-10-15T09:10:00.0000000Z'
    }
    foreach ($k in @($Over.Keys | Sort-Object)) { $in[$k] = $Over[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'permit-card' -About 'New-ChatqPermitCardJson and Get-ChatqPermitPushText (src/permit.ps1) of a request: input.tool, the excerpt {what, detail, hidden}, the job {title, cwd, seq}, input.until, the digest ''0123456789abcdefghijkl'' -> {card (its text), push (in a zone of UTC+9, en-US)}. Rust: permitcard' -Cases {
    $c = { param($n, $over = @{}) New-NvCardCase $n $over }
    $ga = [string][char]0xAC00
    $pair = [string][char]0xD83D + [char]0xDE00
    $dots = [string][char]0x2026

    & $c 'a command'
    foreach ($t in 'bash', 'PowerShell', 'Edit', 'MULTIEDIT', 'Write', 'WebFetch', 'NotebookEdit', 'mcp__github__create_issue') { & $c "the tool $t" @{ tool = $t } }
    & $c 'redacted' @{ hidden = $true }
    & $c 'quotes and signs' @{ what = "echo 'a' ""b"" <c> & d\e"; detail = "it's" }
    & $c 'no description' @{ detail = '' }
    & $c 'no folder' @{ cwd = $null }
    & $c 'an empty folder' @{ cwd = '' }
    & $c 'a folder with a slash at its end' @{ cwd = 'C:\work\web\' }
    & $c 'a folder of slashes' @{ cwd = '/home/me/app' }
    & $c 'a folder of 40' @{ cwd = 'C:\' + ('f' * 40) }
    & $c 'a folder of 41' @{ cwd = 'C:\' + ('f' * 41) }
    & $c 'no title' @{ title = $null }
    & $c 'a title of 60' @{ title = 't' * 60 }
    & $c 'a title of 61' @{ title = 't' * 61 }
    & $c 'a title with a pair at its cut' @{ title = ('t' * 58) + $pair + 'tail' }
    & $c 'a deadline with a part of a second' @{ until = '2026-10-15T14:59:59.1239999Z' }
    & $c 'a deadline past midnight there' @{ until = '2026-10-15T15:00:00.0000000Z' }

    & $c 'a long command' @{ what = 'a ' * 200 }
    & $c 'a long command, cut above' @{ what = ('a' * 400) + $dots; hidden = $true }
    & $c 'a command that just does not fit' @{ what = 'x' * 402 }
    & $c 'a command of quotes' @{ what = '"' * 390 }
    & $c 'a command of apostrophes' @{ what = "'" * 390 }
    & $c 'a Hangul command' @{ what = $ga * 390; detail = $ga * 80; title = $ga * 60 }
    & $c 'a Hangul command of 121' @{ what = $ga * 121; detail = $ga * 80; title = $ga * 60 }
    & $c 'a command of pairs' @{ what = $pair * 195; detail = $pair * 40; title = $pair * 30 }
    & $c 'a long description alone' @{ what = 'ls'; detail = "'" * 80 }
    & $c 'everything long' @{ what = "'" * 400; detail = "'" * 80; title = "'" * 60; cwd = 'C:\' + ("'" * 60) }
    & $c 'dots at the end of the command' @{ what = ('a' * 380) + ($dots * 20) }
    & $c 'a tool name that fills the card' @{ tool = 'mcp__' + ('n' * 600); what = "'" * 300; detail = 'abcdefghijklmnopqrst' }
} -Expect {
    param($In, $Name)
    $job = [pscustomobject]@{ title = $In.title; cwd = $In.cwd; seq = $In.seq }
    $ex = [pscustomobject]@{ What = [string]$In.what; Detail = [string]$In.detail; Hidden = [bool]$In.hidden }
    return Use-NvTimeZone 'Tokyo Standard Time' {
        $until = ConvertTo-ChatqDate $In.until
        [ordered]@{
            card = New-ChatqPermitCardJson ([string]$In.tool) $ex $job '0123456789abcdefghijkl' $until
            push = Get-ChatqPermitPushText ([string]$In.tool) $job $until
        }
    }
}
