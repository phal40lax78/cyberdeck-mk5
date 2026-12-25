<#
The scrub of tests/live/probe-capture.ps1 (dot-sourced, never run on its own):
what a real claude or codex probe printed, with everything that names this
machine or this account put away before the text is kept in
tests/fixtures/probe/.

Replaced by fixed stand-ins, each kind alike wherever it appears:
  session, thread, account, user, organisation, request and device ids
                      00000000-0000-4000-8000-000000000001, 2, ... for a uuid
                      (one stand-in per distinct uuid, so a session named in
                      two lines is still one session), req_00000000000000000001
                      for a prefixed id, standin-account-1 for a keyed one
  e-mail addresses    user@example.com
  tokens              JWTs, sk-ant- and sk- keys, Bearer values, and the value
                      of access_token, refresh_token, id_token, api_key ...
  paths               the profile, temp, cwd and config folders this run
                      knew, as C:/standin/home, /temp, /work, /config; any
                      other absolute path as C:/standin/path or /standin/path
                      (forward slashes: a JSON line stays JSON)
  the user and machine names, as user and host
  cf-ray values       cf-ray: 0000000000000000-XXX (the id of one request, and
                      the data centre nearest this PC)
  the setup of the user's own Claude, in the stream-json init line: the
                      arrays slash_commands, terminal_slash_commands, skills,
                      agents, plugins and mcp_servers (names, sources and
                      versions of what this user installed) become [];
                      output_style becomes "default"; messaging_socket_path
                      (a pipe named with a random id) becomes
                      \\.\pipe\LOCAL\cc-msg-standin; credential_expires_at
                      (when this login runs out) becomes 2030-01-01T00:00:00.000Z

What is left alone: URLs, model names, versions, times, limit words, status
codes - what the probe's classifier reads. Get-ProbeLeaks looks again at the
result and names anything that still looks like one of the above; the capture
writes nothing while it finds some. Pure ASCII; runs under Windows PowerShell
5.1 and pwsh 7.
#>

$script:PsUuidRx = '(?i)(?<![0-9a-z])[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}(?![0-9a-z])'
$script:PsUuidStandInRx = '^00000000-0000-4000-8000-(?!0{12}$)0{9}\d{3}$'
$script:PsEmailRx = '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+'
$script:PsJwtRx = 'eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*'
$script:PsSkRx = '(?<![A-Za-z0-9_-])sk-(?:ant-)?[A-Za-z0-9_-]{16,}'
$script:PsBearerRx = '(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}'
# a token's key and its string value, plain ("k":"v") or inside a JSON text
# that is itself a string (\"k\":\"v\")
$script:PsSecretKeys = 'access_?token|refresh_?token|id_?token|api_?key|authorization|password|client_?secret'
$script:PsSecretRx = '(?i)(?<q>\\?")(?<k>' + $script:PsSecretKeys + ')\k<q>(?<s>\s*:\s*)\k<q>(?<v>[^"\\]*)\k<q>'
$script:PsIdKeys = '(?:chatgpt_)?account_?id|account_?uuid|(?:chatgpt_)?user_?id|org(?:anization)?_?(?:id|uuid)|session_?id|thread_?id|request_?id|device_?id|installation_?id|conversation_?id'
$script:PsIdKeyRx = '(?i)(?<q>\\?")(?<k>' + $script:PsIdKeys + ')\k<q>(?<s>\s*:\s*)\k<q>(?<v>[^"\\]+)\k<q>'
$script:PsPrefixRx = '(?<![A-Za-z0-9])(?<p>(?:req|msg|toolu|resp|org|acct|user|sess|thread|call|item|run|rs|ws|chatcmpl|conv)_|(?:org|user|acct)-)(?<id>(?=[A-Za-z0-9]*\d)[A-Za-z0-9]{10,})(?![A-Za-z0-9_])'
$script:PsPrefixStandInRx = '^0{12}\d+$'
# the init line's setup of this user's Claude (see the header): an array of
# strings or of flat objects emptied, a string value put to a stand-in; plain
# or inside a JSON text that is itself a string, like the secrets above
$script:PsSetupStrArrKeys = 'slash_commands|terminal_slash_commands|skills|agents'
$script:PsSetupObjArrKeys = 'plugins|mcp_servers'
$script:PsSetupStrArrRx = '(?<q>\\?")(?<k>' + $script:PsSetupStrArrKeys + ')\k<q>(?<s>\s*:\s*)\[(?:\s*\k<q>[^"\\]*\k<q>\s*,?)*\s*\]'
$script:PsSetupObjArrRx = '(?<q>\\?")(?<k>' + $script:PsSetupObjArrKeys + ')\k<q>(?<s>\s*:\s*)\[(?:\s*\{[^{}]*\}\s*,?)*\s*\]'
$script:PsSetupFullArrRx = '(?<q>\\?")(?<k>' + $script:PsSetupStrArrKeys + '|' + $script:PsSetupObjArrKeys + ')\k<q>\s*:\s*\[\s*[^\s\]]'
$script:PsOutputStyleRx = '(?<q>\\?")output_style\k<q>(?<s>\s*:\s*)\k<q>(?<v>[^"\\]*)\k<q>'
# the value is .*? to the closing quote: its own backslashes are JSON's, doubled again in a JSON text
$script:PsSocketRx = '(?<q>\\?")messaging_socket_path\k<q>(?<s>\s*:\s*)\k<q>(?<v>.*?)\k<q>'
$script:PsSocketStandIn = '\\\\.\\pipe\\LOCAL\\cc-msg-standin'
$script:PsExpiryRx = '(?<q>\\?")credential_expires_at\k<q>(?<s>\s*:\s*)\k<q>(?<v>[^"\\]*)\k<q>'
$script:PsExpiryStandIn = '2030-01-01T00:00:00.000Z'
$script:PsCfRayRx = '(?i)(?<=\bcf-ray:\s?)[0-9a-f]{16}-[A-Za-z]{3}\b'
$script:PsCfRayStandIn = '0000000000000000-XXX'
# an absolute path: a drive or a unix root, to the first character that cannot
# be in one. A backslash joins only where a path character follows, so the
# \" that closes a string inside a JSON text is never taken for the path's.
$script:PsPathChar = '(?:[^\s"''<>|*?,;)\]}\\]|\\{1,2}(?=[^\s"''\\]))*'
$script:PsWinPathRx = '(?<![A-Za-z0-9])[A-Za-z]:[\\/]' + $script:PsPathChar
$script:PsUnixPathRx = '(?<![A-Za-z0-9_.:/\\~-])/(?:home|Users|root|tmp|var|private|opt|mnt|etc|usr)/' + $script:PsPathChar

function New-ProbeScrubState {
    # the stand-ins handed out so far, so one id is one stand-in for the whole
    # capture: its lines and its stderr
    return [pscustomobject]@{ Map = @{}; Count = @{} }
}

function Get-ProbeStandIn {
    param($State, [string]$Kind, [string]$Value)
    $key = $Kind + '|' + $Value.ToLowerInvariant()
    if (-not $State.Map.ContainsKey($key)) {
        $n = 1 + [int]$State.Count[$Kind]
        $State.Count[$Kind] = $n
        $State.Map[$key] = if ($Kind -eq 'uuid') { '00000000-0000-4000-8000-{0:d12}' -f $n }
        elseif ($Kind.StartsWith('p:')) { $Kind.Substring(2) + ('{0:d20}' -f $n) }
        else { "standin-$Kind-$n" }
    }
    return $State.Map[$key]
}

function Get-ProbeKnown {
    <#
    The values this machine knows itself by, each with its stand-in: the
    profile, temp and app-data folders, the user and machine names, and what
    -Paths adds (a hashtable of path -> stand-in: the cwd, the config home).
    @{ Value; StandIn; Word } each; Word marks a name, matched only whole.
    #>
    param([hashtable]$Paths)
    $list = New-Object System.Collections.Generic.List[object]
    $add = {
        param([string]$Value, [string]$StandIn, [bool]$Word)
        if ($Value -and $Value.Length -ge 3) { $list.Add(@{ Value = $Value.TrimEnd('\', '/'); StandIn = $StandIn; Word = $Word }) }
    }
    foreach ($p in $Paths.Keys) { & $add $p $Paths[$p] $false }
    & $add $env:TEMP 'C:/standin/temp' $false
    & $add $env:TMP 'C:/standin/temp' $false
    & $add $env:LOCALAPPDATA 'C:/standin/localappdata' $false
    & $add $env:APPDATA 'C:/standin/appdata' $false
    & $add $env:USERPROFILE 'C:/standin/home' $false
    & $add $HOME 'C:/standin/home' $false
    & $add $env:USERNAME 'user' $true
    & $add $env:COMPUTERNAME 'host' $true
    # the longest first: a folder under the profile is its own before it is the profile's
    return @($list | Sort-Object { $_.Value.Length } -Descending)
}

function Get-ProbeSocketStandIn([string]$Quote) {
    # the stand-in as the text holds it: JSON's escapes, and in a JSON text inside a string those again
    if ($Quote.Length -gt 1) { return $script:PsSocketStandIn.Replace('\', '\\') }
    return $script:PsSocketStandIn
}

function ConvertTo-ProbeScrubbed {
    <#
    $Text with every kind in this file's header replaced. $State is shared by
    every text of one capture (New-ProbeScrubState); $Known is Get-ProbeKnown's
    list. The same text through it twice comes out as it did the first time.
    #>
    param([string]$Text, $State, [object[]]$Known = @())
    if (-not $Text) { return $Text }
    $t = $Text
    $opt = [System.Text.RegularExpressions.RegexOptions]::IgnoreCase
    foreach ($k in $Known) {
        $v = [string]$k.Value
        $forms = @($v, $v.Replace('\', '\\'), $v.Replace('\', '/')) | Select-Object -Unique
        foreach ($f in $forms) {
            $rx = [regex]::Escape($f)
            if ($k.Word) { $rx = '(?<![A-Za-z0-9_])' + $rx + '(?![A-Za-z0-9_])' }
            $t = [regex]::Replace($t, $rx, ([string]$k.StandIn).Replace('$', '$$'), $opt)
        }
    }
    $t = [regex]::Replace($t, $script:PsJwtRx, 'eyJstandin.standin.standin')
    $t = [regex]::Replace($t, $script:PsSkRx, 'sk-standin-0000000000000000')
    $t = [regex]::Replace($t, $script:PsBearerRx, 'Bearer standin00000000')
    $t = [regex]::Replace($t, $script:PsSecretRx, '${q}${k}${q}${s}${q}standin${q}')
    $t = [regex]::Replace($t, $script:PsEmailRx, 'user@example.com')
    $t = [regex]::Replace($t, $script:PsSetupStrArrRx, '${q}${k}${q}${s}[]')
    $t = [regex]::Replace($t, $script:PsSetupObjArrRx, '${q}${k}${q}${s}[]')
    $t = [regex]::Replace($t, $script:PsOutputStyleRx, '${q}output_style${q}${s}${q}default${q}')
    $t = [regex]::Replace($t, $script:PsSocketRx, {
            param($m)
            $q = $m.Groups['q'].Value
            return $q + 'messaging_socket_path' + $q + $m.Groups['s'].Value + $q + (Get-ProbeSocketStandIn $q) + $q
        })
    $t = [regex]::Replace($t, $script:PsExpiryRx, '${q}credential_expires_at${q}${s}${q}' + $script:PsExpiryStandIn + '${q}')
    $t = [regex]::Replace($t, $script:PsCfRayRx, $script:PsCfRayStandIn)
    $t = [regex]::Replace($t, $script:PsIdKeyRx, {
            param($m)
            $v = $m.Groups['v'].Value
            if ($v -match '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$') { return $m.Value }
            if ($v.StartsWith('standin-')) { return $m.Value }
            $kind = switch -Regex ($m.Groups['k'].Value.ToLowerInvariant()) {
                'account' { 'account'; break }
                'user' { 'user'; break }
                'org' { 'org'; break }
                'session' { 'session'; break }
                'thread|conversation' { 'thread'; break }
                'request' { 'request'; break }
                default { 'device' }
            }
            $q = $m.Groups['q'].Value
            return $q + $m.Groups['k'].Value + $q + $m.Groups['s'].Value + $q + (Get-ProbeStandIn $State $kind $v) + $q
        })
    $t = [regex]::Replace($t, $script:PsUuidRx, {
            param($m)
            if ($m.Value -match $script:PsUuidStandInRx) { return $m.Value }
            return (Get-ProbeStandIn $State 'uuid' $m.Value)
        })
    $t = [regex]::Replace($t, $script:PsPrefixRx, {
            param($m)
            if ($m.Groups['id'].Value -match $script:PsPrefixStandInRx) { return $m.Value }
            return (Get-ProbeStandIn $State ('p:' + $m.Groups['p'].Value) ($m.Groups['p'].Value + $m.Groups['id'].Value))
        })
    # a path under a stand-in keeps the stand-in and loses the rest
    $t = [regex]::Replace($t, $script:PsWinPathRx, {
            param($m)
            if ($m.Value -match '^C:/standin/([a-z]+)') { return 'C:/standin/' + $Matches[1] }
            return 'C:/standin/path'
        })
    $t = [regex]::Replace($t, $script:PsUnixPathRx, '/standin/path')
    return $t
}

function Get-ProbeLeaks {
    <#
    What of $Text still looks like an id, an address, a token, a path or a
    value of this machine: strings to say so, none when it is clean. The
    stand-ins themselves are not leaks.
    #>
    param([string]$Text, [object[]]$Known = @())
    $leaks = New-Object System.Collections.Generic.List[string]
    if (-not $Text) { return @() }
    foreach ($m in [regex]::Matches($Text, $script:PsEmailRx)) { if ($m.Value -ne 'user@example.com') { $leaks.Add("e-mail $($m.Value)") } }
    foreach ($m in [regex]::Matches($Text, $script:PsUuidRx)) { if ($m.Value -notmatch $script:PsUuidStandInRx) { $leaks.Add("uuid $($m.Value)") } }
    foreach ($m in [regex]::Matches($Text, $script:PsJwtRx)) { if ($m.Value -ne 'eyJstandin.standin.standin') { $leaks.Add('a JWT') } }
    foreach ($m in [regex]::Matches($Text, $script:PsSkRx)) { if ($m.Value -ne 'sk-standin-0000000000000000') { $leaks.Add('an sk- key') } }
    foreach ($m in [regex]::Matches($Text, $script:PsBearerRx)) { if ($m.Value -ne 'Bearer standin00000000') { $leaks.Add('a Bearer value') } }
    foreach ($m in [regex]::Matches($Text, $script:PsSecretRx)) { if ($m.Groups['v'].Value -ne 'standin') { $leaks.Add("the value of $($m.Groups['k'].Value)") } }
    foreach ($m in [regex]::Matches($Text, $script:PsSetupFullArrRx)) { $leaks.Add("a non-empty $($m.Groups['k'].Value) of this user's Claude") }
    foreach ($m in [regex]::Matches($Text, $script:PsOutputStyleRx)) { if ($m.Groups['v'].Value -cne 'default') { $leaks.Add('this user''s output_style') } }
    foreach ($m in [regex]::Matches($Text, $script:PsSocketRx)) { if ($m.Groups['v'].Value -cne (Get-ProbeSocketStandIn $m.Groups['q'].Value)) { $leaks.Add('a messaging_socket_path') } }
    foreach ($m in [regex]::Matches($Text, $script:PsExpiryRx)) { if ($m.Groups['v'].Value -cne $script:PsExpiryStandIn) { $leaks.Add('a credential_expires_at') } }
    foreach ($m in [regex]::Matches($Text, $script:PsCfRayRx)) { if ($m.Value -cne $script:PsCfRayStandIn) { $leaks.Add('a cf-ray') } }
    foreach ($m in [regex]::Matches($Text, $script:PsIdKeyRx)) {
        $v = $m.Groups['v'].Value
        if ($v -notmatch $script:PsUuidStandInRx -and -not $v.StartsWith('standin-')) { $leaks.Add("the value of $($m.Groups['k'].Value)") }
    }
    foreach ($m in [regex]::Matches($Text, $script:PsPrefixRx)) { if ($m.Groups['id'].Value -notmatch $script:PsPrefixStandInRx) { $leaks.Add("id $($m.Value)") } }
    foreach ($m in [regex]::Matches($Text, $script:PsWinPathRx)) { if ($m.Value -notmatch '^C:/standin/[a-z]+$') { $leaks.Add("path $($m.Value)") } }
    foreach ($m in [regex]::Matches($Text, $script:PsUnixPathRx)) { if ($m.Value -ne '/standin/path') { $leaks.Add("path $($m.Value)") } }
    foreach ($k in $Known) {
        $v = [string]$k.Value
        foreach ($f in @($v, $v.Replace('\', '\\'), $v.Replace('\', '/')) | Select-Object -Unique) {
            $rx = [regex]::Escape($f)
            if ($k.Word) { $rx = '(?<![A-Za-z0-9_])' + $rx + '(?![A-Za-z0-9_])' }
            if ([regex]::IsMatch($Text, $rx, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) { $leaks.Add("a value of this machine: $v") }
        }
    }
    return @($leaks | Select-Object -Unique)
}

function ConvertTo-ProbeJson {
    # compact JSON with the same bytes under 5.1 and pwsh: 5.1 writes ' < > & as
    # \u0027 \u003c \u003e \u0026, pwsh as they are
    param($Value, [int]$Depth = 20)
    $j = ConvertTo-Json -InputObject $Value -Depth $Depth -Compress
    foreach ($e in @(@('0027', "'"), @('003c', '<'), @('003e', '>'), @('0026', '&'))) {
        $j = [regex]::Replace($j, '(?<!\\)((?:\\\\)*)\\u' + $e[0], { param($m) $m.Groups[1].Value + $e[1] }.GetNewClosure(), 'IgnoreCase')
    }
    return $j
}

function Format-ProbeFixture {
    <#
    The file text of a capture: {provider, lines, stderr, exitCode}, with
    stopped and made after them where they apply. One line of the CLI's per
    row, LF endings, a final newline.
    #>
    param($Doc)
    $rows = @($Doc.lines | ForEach-Object { '    ' + (ConvertTo-ProbeJson ([string]$_)) })
    $o = New-Object System.Collections.Generic.List[string]
    $o.Add('{')
    $o.Add('  "provider": ' + (ConvertTo-ProbeJson ([string]$Doc.provider)) + ',')
    if ($rows.Count) { $o.Add('  "lines": ['); $o.Add(($rows -join ",`n")); $o.Add('  ],') } else { $o.Add('  "lines": [],') }
    $o.Add('  "stderr": ' + (ConvertTo-ProbeJson ([string]$Doc.stderr)) + ',')
    $tail = New-Object System.Collections.Generic.List[string]
    $tail.Add('  "exitCode": ' + [int]$Doc.exitCode)
    if ($Doc.stopped) { $tail.Add('  "stopped": ' + (ConvertTo-ProbeJson ([string]$Doc.stopped))) }
    if ($Doc.made) { $tail.Add('  "made": true') }
    $o.Add(($tail -join ",`n"))
    $o.Add('}')
    return (($o -join "`n") + "`n")
}
