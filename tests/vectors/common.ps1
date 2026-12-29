# tests/vectors/common.ps1: the contract vectors' engine (native/SPEC.md 6.1).
# Dot-sourced by tests/vectors.ps1 after the tool, then every generator in
# this folder: each registers its vector with Register-NvVector, and
# Invoke-NvVectors makes them all and compares them with native/vectors/,
# or with -Write writes them there.
#
# A vector file is {about, cases}. A case is {name, [by], input, expect}, or,
# where Windows PowerShell 5.1 and pwsh 7 answer differently, {name, [by],
# input, expectByEdition: {Desktop, Core}}. The Rust runners read the same
# files (native/crates/chatq-core/tests/common/mod.rs); nobody edits one.
#
# What a generator keeps to:
# - Its Cases block outputs one [ordered]@{ name; input; [by] } per case and
#   nothing else, in a fixed order. An input is plain data - strings,
#   numbers, booleans, lists, [ordered] dictionaries - small, and the same on
#   both PowerShells. A list in it is @(...) with no comma in front, which
#   would nest it in another; (ConvertTo-NvUnits $s) is already one. A big
#   input (a 1 MB line) is a recipe both sides expand, never the bytes;
#   bytes are hex (ConvertTo-NvHex).
# - The file is ASCII, as tests/vectors.ps1 says: other text is
#   U '\uXXXX', or built from [char]0xXXXX.
# - by = $PSVersionTable.PSEdition marks an input only this PowerShell can
#   make (bytes its own ConvertTo-Json wrote). The other PowerShell answers
#   it from the file. A generator never makes a case by the other one.
# - Its Expect block is param($In, $Name) - never $Input, PowerShell's own -
#   and outputs exactly one value: a list as ,@(...), and no stray output
#   ([void] every .Add). $In is the input as read back from JSON, a
#   [pscustomobject] whichever way it was made; cast its numbers ([int]),
#   which 5.1 reads as Int32 and pwsh 7 as Int64.
# - An answer holds no DateTime: a time is a string ('o', or as the function
#   under test renders it). A string holds no lone surrogate - serde_json
#   refuses one - so such text goes as UTF-16 code units (ConvertTo-NvUnits).
# - Nothing reads this PC's clock, zone or culture: Use-NvTimeZone,
#   Use-NvClock (inside it; Set-NvClock moves it on) and Use-NvCulture set
#   them per case, and Enter-NvData gives a case an empty data/ of its own
#   (the engine leaves it after each case). Anything else a generator
#   changes - a function, a $script: seam - it puts back in a finally.
# - Tool code that reads [DateTime]::Now or [DateTimeOffset]::UtcNow itself
#   cannot be given a clock: such an input is an age the Expect block turns
#   into a time, far from every threshold, and no time goes in the answer.
# - Its own helpers are named *-Nv<Vector>*, and no variable of its own
#   starts with nv: these helpers run its blocks with their nv* locals in
#   scope, and PowerShell's dynamic scoping would let them shadow it.

$script:NvVectors = [ordered]@{}
$script:NvDir = Join-Path (Join-Path $root 'native') 'vectors'
$script:NvScratch = Join-Path $sb 'nv'
$script:NvUtf8 = New-Object System.Text.UTF8Encoding $false
$script:NvEdition = [string]$PSVersionTable.PSEdition
$script:NvOther = if ($script:NvEdition -eq 'Core') { 'Desktop' } else { 'Core' }
# pwsh 7.7 runs on .NET 11, which answers these otherwise than the .NET of pwsh
# 7.6 and before, whose answers the files hold and the Rust keeps to: base64
# with its unused bits set is refused, hour 24 is read, and [math]::Round to a
# place rounds the double itself. Under it the file's answer stands.
$script:NvNet11 = if ($script:NvEdition -eq 'Core' -and [Environment]::Version.Major -ge 11) {
    @{
        'overlay-memory' = @('memory: GB to one place, half to even, a fourth program left out')
        'reply-triage'   = @('triage paired: chatq1, the MAC''s unused bits set: the same MAC', 'triage pairing: the ciphertext''s unused bits set')
        'stamps'         = @('date space form hour 24')
        'wire'           = @('unb64 4', 'unb64 5', 'unb64 8', 'unb64 12') + @(foreach ($t in 'chatq1', 'chatq3c') {
                "open ${t}: the MAC's last character one on, its unused bits set: the same MAC"
                "open ${t}: the iv's last character one on: the same iv, but the MAC covers the text"
            })
    }
} else { @{} }
# the tool's own data/, which Enter-NvData moves every path away from
$script:NvDataHome = Join-Path $sb 'tool\data'
$script:NvSaved = $null
$script:NvClock = $null
$script:NvZone = $null
# native/vectors/ files no generator makes: the engine decision's table,
# written by hand and read by both launchers (tests/sections/native.ps1),
# and the skin loader's and mood switch's, written by hand since no
# PowerShell loads a skin (native/overlay/src/skin.rs and mood.rs run them),
# the line events' (rows checked in tests/sections/overlay.ps1, events in
# events.rs), the line picker's (pick.rs), and the host's events and verbs,
# frozen when the PowerShell overlay host went (hostevents.rs, verbs.rs),
# the setup export's, made by tests/setup/make-export-vector.py from the oracle
# script, and the import's, written by hand (tests/setup/check-reference.py
# checks both; the Rust side is src/maint/setup/export.rs and import.rs),
# and the token saver's wait hook's, made by tests/setup/make-hook-vector.py
# (the Rust side is src/maint/hook/wait.rs)
# and the Mac permission path rule's, written by hand since GetFullPath is
# the machine's own (chatq-core's permit_mac_vectors.rs)
$script:NvHandMade = @('launch', 'device-talk', 'skin-manifest', 'skin-moodfor', 'overlay-events', 'skin-pick', 'overlay-hostevents', 'overlay-verbs', 'skin-zip', 'setup-export', 'setup-import', 'hook-wait', 'hook-source', 'permit-path-mac')
$script:NvInv = [System.Globalization.CultureInfo]::InvariantCulture

function Register-NvVector {
    # native/vectors/<Name>.json: what it pins ($About), its cases, and the
    # answer this PowerShell gives for each. $Frozen names input.kinds no
    # PowerShell answers any more (their functions went with the WPF panel):
    # the file's cases of those kinds stay as they are, in their places, for
    # the Rust tests that still read them - no case here makes them. $Needs
    # is a check that what the vector runs for real is there (git): where it
    # says no, the vector is skipped with a note and its file is left as it is.
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$About,
        [Parameter(Mandatory)][scriptblock]$Cases, [Parameter(Mandatory)][scriptblock]$Expect, [string[]]$Frozen = @(), [scriptblock]$Needs)
    if ($script:NvVectors.Contains($Name)) { throw "two generators register the vector '$Name'" }
    $script:NvVectors[$Name] = @{ About = $About; Cases = $Cases; Expect = $Expect; Frozen = @($Frozen); Needs = $Needs }
}

function Test-NvFrozen($V, $Case) {
    # is a case read from the file one of the vector's frozen kinds?
    if ($V.Frozen.Count -eq 0 -or -not (Get-NvHas $Case 'input') -or -not (Get-NvHas $Case.input 'kind')) { return $false }
    return $V.Frozen -ccontains [string]$Case.input.kind
}

# --- canonical JSON ----------------------------------------------------------
function ConvertTo-NvJson {
    # The one JSON text both PowerShells write for a value: object keys in
    # their order ([ordered], [pscustomobject]) or sorted ordinally (any other
    # dictionary, whose order .NET does not fix), numbers in invariant form,
    # every character outside printable ASCII as \uXXXX. -Compress writes no
    # white space, which is how values are compared; else two-space indents,
    # a list or object that fits in 100 columns kept on one line.
    # NvJsonWriter below writes it: the same rules in PowerShell took 14 of
    # the suite's minutes under 5.1. Its throws come back with their own
    # message.
    param($Value, [switch]$Compress)
    try { return [NvJsonWriter]::Write($Value, $(if ($Compress) { -1 } else { 0 })) }
    catch [System.Management.Automation.MethodInvocationException] { throw $_.Exception.InnerException.Message }
}

# In C#: Core takes pwsh 7's number form. A PSObject is looked through to
# what it wraps, as -is does, but for a [pscustomobject], which is the
# object itself. A dictionary's keys are its Keys, even with a 'keys' entry
# - PowerShell's $d.Keys answers that entry, which wrote one such input as
# {"s:1": null, "s:2": null} until 0.11.22.
$script:NvJsonCode = @'
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.Management.Automation;
using System.Text;
using System.Text.RegularExpressions;

public static class NvJsonWriter {
    public static bool Core;
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    static readonly Regex Plain = new Regex("^[\\x20\\x21\\x23-\\x5B\\x5D-\\x7E]*\\z", RegexOptions.CultureInvariant);

    public static string Write(object v, int indent) { return Json(v, indent); }

    static string Json(object v, int indent) {
        PSObject pso = v as PSObject;
        if (pso != null && !(pso.BaseObject is PSCustomObject)) { v = pso.BaseObject; pso = null; }
        if (v == null) return "null";
        if (v is string) return Str((string)v);
        if (v is char) return Str(v.ToString());
        if (v is bool) return (bool)v ? "true" : "false";
        if (v is Enum) throw new Exception("a " + v.GetType().Name + " in a vector: write its name as a string");
        if (v is int || v is long || v is byte || v is sbyte || v is short || v is ushort || v is uint || v is ulong ||
            v.GetType().FullName == "System.Numerics.BigInteger") return ((IFormattable)v).ToString(null, Inv);
        if (v is double || v is float || v is decimal) return Num(v);
        if (v is DateTime || v is DateTimeOffset || v is TimeSpan) throw new Exception("a " + v.GetType().Name + " in a vector: write it as a string");
        List<string> keys = new List<string>();
        List<object> vals = new List<object>();
        IDictionary d = v as IDictionary;
        if (d != null) {
            List<string> ks = new List<string>();
            foreach (object k in d.Keys) {
                object kb = k is PSObject ? ((PSObject)k).BaseObject : k;
                if (!(kb is string)) throw new Exception("a dictionary key of type " + kb.GetType().Name + " in a vector: keys are strings");
                ks.Add((string)kb);
            }
            string[] karr = ks.ToArray();
            if (!(d is OrderedDictionary)) Array.Sort(karr, StringComparer.Ordinal);
            foreach (string k in karr) { keys.Add(k); vals.Add(d[k]); }
            return Obj(keys, vals, indent);
        }
        if (pso != null) {
            foreach (PSPropertyInfo p in pso.Properties) { keys.Add(p.Name); vals.Add(p.Value); }
            return Obj(keys, vals, indent);
        }
        IEnumerable e = v as IEnumerable;
        if (e != null) {
            foreach (object x in e) vals.Add(x);
            return Arr(vals, indent);
        }
        throw new Exception("a " + v.GetType().FullName + " in a vector: only strings, numbers, booleans, lists and dictionaries");
    }

    static string Num(object v) {
        double d = Convert.ToDouble(v, Inv);
        if (double.IsNaN(d) || double.IsInfinity(d)) throw new Exception("NaN or infinity in a vector");
        if (Math.Floor(d) == d && Math.Abs(d) < 9007199254740992) return ((long)d).ToString(Inv);
        if (Core) return d.ToString("R", Inv);
        double r;
        foreach (string p in new string[] { "G15", "G16" }) {
            string s = d.ToString(p, Inv);
            if (double.TryParse(s, NumberStyles.Float, Inv, out r) && r == d) return s;
        }
        return d.ToString("G17", Inv);
    }

    static string Str(string s) {
        if (Plain.IsMatch(s)) return "\"" + s + "\"";
        StringBuilder b = new StringBuilder(s.Length + 16);
        b.Append('"');
        for (int i = 0; i < s.Length; i++) {
            int c = s[i];
            if (c == 0x22) b.Append("\\\"");
            else if (c == 0x5C) b.Append("\\\\");
            else if (c == 0x0A) b.Append("\\n");
            else if (c == 0x0D) b.Append("\\r");
            else if (c == 0x09) b.Append("\\t");
            else if (c >= 0x20 && c < 0x7F) b.Append(s[i]);
            else {
                if (c >= 0xD800 && c <= 0xDBFF) {
                    if (i + 1 >= s.Length || s[i + 1] < 0xDC00 || s[i + 1] > 0xDFFF) throw new Exception("a lone surrogate in a vector string: give that text as UTF-16 code units (ConvertTo-NvUnits)");
                }
                else if (c >= 0xDC00 && c <= 0xDFFF) {
                    if (i == 0 || s[i - 1] < 0xD800 || s[i - 1] > 0xDBFF) throw new Exception("a lone surrogate in a vector string: give that text as UTF-16 code units (ConvertTo-NvUnits)");
                }
                b.Append("\\u").Append(c.ToString("x4"));
            }
        }
        b.Append('"');
        return b.ToString();
    }

    static string Obj(List<string> keys, List<object> vals, int indent) {
        if (keys.Count == 0) return "{}";
        HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (string k in keys) {
            if (k.Length == 0) throw new Exception("an empty key in a vector");
            if (!seen.Add(k)) throw new Exception("two keys '" + k + "' differing only by case in a vector");
        }
        string[] parts = new string[keys.Count];
        if (indent == -1) {
            for (int i = 0; i < keys.Count; i++) parts[i] = Str(keys[i]) + ":" + Json(vals[i], -1);
            return "{" + string.Join(",", parts) + "}";
        }
        for (int i = 0; i < keys.Count; i++) parts[i] = Str(keys[i]) + ": " + Json(vals[i], -2);
        string one = "{" + string.Join(", ", parts) + "}";
        if (indent == -2 || indent + one.Length <= 100) return one;
        string pad = new string(' ', indent + 2);
        for (int i = 0; i < keys.Count; i++) parts[i] = pad + Str(keys[i]) + ": " + Json(vals[i], indent + 2);
        return "{\n" + string.Join(",\n", parts) + "\n" + new string(' ', indent) + "}";
    }

    static string Arr(List<object> vals, int indent) {
        if (vals.Count == 0) return "[]";
        string[] parts = new string[vals.Count];
        if (indent == -1) {
            for (int i = 0; i < vals.Count; i++) parts[i] = Json(vals[i], -1);
            return "[" + string.Join(",", parts) + "]";
        }
        if (indent == -2 || vals.Count <= 64) {
            for (int i = 0; i < vals.Count; i++) parts[i] = Json(vals[i], -2);
            string one = "[" + string.Join(", ", parts) + "]";
            if (indent == -2 || indent + one.Length <= 100) return one;
        }
        string pad = new string(' ', indent + 2);
        for (int i = 0; i < vals.Count; i++) parts[i] = pad + Json(vals[i], indent + 2);
        return "[\n" + string.Join(",\n", parts) + "\n" + new string(' ', indent) + "]";
    }
}
'@
if (-not ('NvJsonWriter' -as [type])) { Add-Type -TypeDefinition $script:NvJsonCode }
[NvJsonWriter]::Core = $script:NvEdition -eq 'Core'

function Read-NvJson([string]$Text) {
    # JSON as [pscustomobject]s and arrays on both PowerShells. pwsh 7's
    # ConvertFrom-Json would turn ISO strings into dates, so it reads with
    # System.Text.Json; 5.1's turns only "\/Date(..)\/" into one, which
    # ConvertTo-NvJson never writes ("/" is not escaped).
    if ($script:NvEdition -eq 'Core') {
        $o = New-Object System.Text.Json.JsonDocumentOptions
        $o.MaxDepth = 256
        $d = [System.Text.Json.JsonDocument]::Parse($Text, $o)
        try { return , (ConvertFrom-NvElement $d.RootElement) } finally { $d.Dispose() }
    }
    return , ($Text | ConvertFrom-Json)
}

function ConvertFrom-NvElement($E) {
    switch ([string]$E.ValueKind) {
        'Object' {
            $o = [ordered]@{}
            foreach ($p in $E.EnumerateObject()) {
                if ($o.Contains($p.Name)) { throw "two keys '$($p.Name)' differing only by case" }
                $o[$p.Name] = ConvertFrom-NvElement $p.Value
            }
            return [pscustomobject]$o
        }
        'Array' {
            $a = New-Object System.Collections.Generic.List[object]
            foreach ($x in $E.EnumerateArray()) { $a.Add((ConvertFrom-NvElement $x)) }
            return , $a.ToArray()
        }
        'String' { return $E.GetString() }
        'Number' {
            $l = 0L
            if ($E.TryGetInt64([ref]$l)) { return $l }
            return $E.GetDouble()
        }
        'True' { return $true }
        'False' { return $false }
        default { return $null }
    }
}

# --- bytes and code units ----------------------------------------------------
function ConvertTo-NvHex([byte[]]$Bytes) {
    # lowercase hex, as the Rust runners' common::hex reads it. Not -not
    # $Bytes: that reads a one-byte array as its byte, so 0x00 would be ''
    if ($null -eq $Bytes -or $Bytes.Length -eq 0) { return '' }
    return (-join @($Bytes | ForEach-Object { $_.ToString('x2') }))
}

function ConvertFrom-NvHex([string]$Hex) {
    $n = $Hex.Length / 2
    $b = New-Object byte[] $n
    for ($i = 0; $i -lt $n; $i++) { $b[$i] = [Convert]::ToByte($Hex.Substring($i * 2, 2), 16) }
    return , $b
}

function ConvertTo-NvUnits([string]$S) {
    # a .NET string as its UTF-16 code units, lone surrogates and all
    return , @(foreach ($c in $S.ToCharArray()) { [int]$c })
}

function ConvertFrom-NvUnits($Units) {
    return (-join @(foreach ($u in @($Units)) { [char][int]$u }))
}

# --- culture, zone, clock, data/ ---------------------------------------------
function Use-NvCulture([string]$nvCultureName, [scriptblock]$nvBlock) {
    # $nvBlock with $nvCultureName the thread's culture, without this PC's
    # overrides, as a watcher started in that culture formats; tool code's
    # Get-Culture follows it (tests/vectors.ps1)
    $nvThread = [System.Threading.Thread]::CurrentThread
    $nvWasCulture = $nvThread.CurrentCulture
    $nvThread.CurrentCulture = New-Object System.Globalization.CultureInfo($nvCultureName, $false)
    try { & $nvBlock } finally { $nvThread.CurrentCulture = $nvWasCulture }
}

function Use-NvTimeZone([string]$nvZoneId, [scriptblock]$nvBlock) {
    # $nvBlock with this process's local zone $nvZoneId (a Windows id): every
    # ToLocalTime, ToUniversalTime, Parse and 'o' in it, and Get-Date's now.
    # Only TimeZoneInfo's cache is pointed at it, never tzutil: this PC's own
    # zone is left alone. DateTime.Now itself still asks Windows, so tool code
    # that calls [DateTime]::Now is not a vector's to pin.
    if ($script:NvZone) { throw 'Use-NvTimeZone does not nest' }
    $nvTz = [System.TimeZoneInfo]::FindSystemTimeZoneById($nvZoneId)
    # pwsh 7 answers 'UTC' with TimeZoneInfo.Utc itself, and a local zone
    # that is that object keeps ToUniversalTime's Kind Local, so 'o' ends
    # +00:00. A real UTC PC's local zone is a zone of its own, as this copy is
    if ([object]::ReferenceEquals($nvTz, [System.TimeZoneInfo]::Utc)) {
        $nvTz = [System.TimeZoneInfo]::CreateCustomTimeZone($nvTz.Id, $nvTz.BaseUtcOffset, $nvTz.DisplayName, $nvTz.StandardName)
    }
    Set-NvLocalZone $nvTz
    $script:NvZone = $nvTz
    try { & $nvBlock }
    finally {
        $script:NvZone = $null
        [System.TimeZoneInfo]::ClearCachedData()
    }
}

function Set-NvLocalZone($Tz) {
    # .NET Framework names the field m_localTimeZone, .NET _localTimeZone
    [System.TimeZoneInfo]::ClearCachedData()
    $bf = [System.Reflection.BindingFlags]'NonPublic, Static'
    $f = [System.TimeZoneInfo].GetField('s_cachedData', $bf)
    $cd = if ($f) { $f.GetValue($null) } else { $null }
    $lf = $null
    if ($cd) {
        foreach ($n in '_localTimeZone', 'm_localTimeZone') {
            if (-not $lf) { $lf = $cd.GetType().GetField($n, [System.Reflection.BindingFlags]'NonPublic, Instance') }
        }
    }
    if (-not $lf) { throw 'this .NET keeps its local zone where Use-NvTimeZone cannot reach it' }
    $lf.SetValue($cd, $Tz)
    if ([System.TimeZoneInfo]::Local.Id -ne $Tz.Id) { throw "the local zone is still $([System.TimeZoneInfo]::Local.Id), not $($Tz.Id)" }
}

function Use-NvClock([string]$nvAt, [scriptblock]$nvBlock) {
    # $nvBlock with tool code's Get-Date (tests/vectors.ps1) answering the
    # instant $nvAt - a stamp with Z or an offset - as local time: inside
    # Use-NvTimeZone, that zone's
    if ($nvAt -notmatch '(Z|[+-]\d\d:\d\d)$') { throw "Use-NvClock takes a stamp with Z or an offset, not '$nvAt'" }
    $nvWasClock = $script:NvClock
    $script:NvClock = [datetime]::Parse($nvAt, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
    try { & $nvBlock } finally { $script:NvClock = $nvWasClock }
}

function Set-NvClock([string]$At) {
    # inside Use-NvClock: Get-Date answers $At from here on, until that block
    # ends - a scripted pass sequence moves the clock this way
    if ($null -eq $script:NvClock) { throw 'Set-NvClock works inside Use-NvClock' }
    if ($At -notmatch '(Z|[+-]\d\d:\d\d)$') { throw "Set-NvClock takes a stamp with Z or an offset, not '$At'" }
    $script:NvClock = [datetime]::Parse($At, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function Enter-NvData([string]$nvCase) {
    # an empty data/ for one case: every $script: path under the tool's
    # data/ points into it until Exit-NvData, which the engine calls after
    # each case. Returns its path.
    if ($null -ne $script:NvSaved) { throw 'Enter-NvData does not nest' }
    $nvNew = Join-Path $script:NvScratch ($nvCase -replace '[^A-Za-z0-9._-]', '_')
    if (Test-Path -LiteralPath $nvNew) { Remove-Item -LiteralPath $nvNew -Recurse -Force }
    $null = New-Item -ItemType Directory -Path $nvNew -Force
    $nvOld = $script:NvDataHome
    $nvSep = [IO.Path]::DirectorySeparatorChar
    $script:NvSaved = @{}
    foreach ($nvVar in @(Get-Variable -Scope Script)) {
        $nvS = $nvVar.Value
        if ($nvVar.Name -like 'Nv*' -or $nvS -isnot [string]) { continue }
        if ($nvS -eq $nvOld -or $nvS.StartsWith($nvOld + $nvSep, [StringComparison]::OrdinalIgnoreCase)) {
            $script:NvSaved[$nvVar.Name] = $nvS
            Set-Variable -Scope Script -Name $nvVar.Name -Value ($nvNew + $nvS.Substring($nvOld.Length))
        }
    }
    return $nvNew
}

function Exit-NvData {
    if ($null -eq $script:NvSaved) { return }
    foreach ($k in @($script:NvSaved.Keys)) { Set-Variable -Scope Script -Name $k -Value $script:NvSaved[$k] }
    $script:NvSaved = $null
}

# --- the engine --------------------------------------------------------------
function Get-NvError($E) {
    $at = $E.InvocationInfo
    $where = if ($at -and $at.ScriptName) { " ($(Split-Path $at.ScriptName -Leaf):$($at.ScriptLineNumber))" } else { '' }
    return "$($E.Exception.Message)$where"
}

function Get-NvShort([string]$S) {
    if ($S.Length -le 240) { return $S }
    return $S.Substring(0, 240) + "... ($($S.Length) chars)"
}

function Get-NvCases($nvCasesBlock) {
    # the generator's cases, checked, each input as read back from JSON
    $nvList = New-Object System.Collections.Generic.List[object]
    $nvSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($nvC in @(& $nvCasesBlock)) {
        if ($nvC -isnot [System.Collections.IDictionary] -or -not $nvC.Contains('name') -or -not $nvC.Contains('input')) {
            throw "its Cases output $(if ($null -eq $nvC) { 'null' } else { "a $($nvC.GetType().Name)" }) where a case goes: each is [ordered]@{ name; input; [by] }, and nothing else is output"
        }
        $nvN = [string]$nvC['name']
        if (-not $nvN) { throw 'a case with no name' }
        if (-not $nvSeen.Add($nvN)) { throw "two cases named '$nvN'" }
        $nvBy = if ($nvC.Contains('by') -and $nvC['by']) { [string]$nvC['by'] } else { $null }
        if ($nvBy -and $nvBy -cne $script:NvEdition) { throw "case '$nvN' is by $nvBy, made under $($script:NvEdition): a generator makes only its own PowerShell's inputs" }
        $nvT = ConvertTo-NvJson $nvC['input'] -Compress
        $nvIn = (Read-NvJson ('{"v":' + $nvT + '}')).v
        if ((ConvertTo-NvJson $nvIn -Compress) -cne $nvT) { throw "case '$nvN': its input reads back from JSON as something else" }
        $nvList.Add([pscustomobject]@{ Name = $nvN; By = $nvBy; InText = $nvT; In = $nvIn })
    }
    if ($nvList.Count -eq 0) { throw 'its Cases made no case' }
    return , $nvList
}

function Get-NvAnswer($nvExpect, $nvIn, [string]$nvName) {
    $nvOut = @(& $nvExpect $nvIn $nvName)
    if ($nvOut.Count -gt 1) { throw "its answer is $($nvOut.Count) values, not one: a list goes as ,@(...), and stray output is [void]ed" }
    if ($nvOut.Count -eq 0) { return $null }
    return , $nvOut[0]
}

function Get-NvHas($Obj, [string]$Key) {
    # does a case read from the file carry $Key (whose value may be null)?
    return ($null -ne $Obj -and $null -ne $Obj.PSObject.Properties[$Key])
}

function Get-NvEditionAnswer($Case, [string]$Edition) {
    # @{ Has; Value }: a case's answer for one PowerShell, from the file
    if (Get-NvHas $Case 'expect') { return @{ Has = $true; Value = $Case.expect } }
    if ((Get-NvHas $Case 'expectByEdition') -and (Get-NvHas $Case.expectByEdition $Edition)) { return @{ Has = $true; Value = $Case.expectByEdition.$Edition } }
    return @{ Has = $false; Value = $null }
}

function Merge-NvCase([string]$Name, $By, $In, $Answer, $Prev, [bool]$Kept) {
    # a case as -Write writes it: this PowerShell's answer, with the other's
    # from the file where the input is unchanged ($Kept), one expect where
    # the two agree
    $c = [ordered]@{ name = $Name }
    if ($By) { $c['by'] = $By }
    $c['input'] = $In
    $o = if ($Kept) { Get-NvEditionAnswer $Prev $script:NvOther } else { @{ Has = $false } }
    if ($o.Has -and (ConvertTo-NvJson $o.Value -Compress) -ceq (ConvertTo-NvJson $Answer -Compress)) { $c['expect'] = $Answer }
    else {
        $by = [ordered]@{}
        foreach ($ed in 'Desktop', 'Core') {
            if ($ed -eq $script:NvEdition) { $by[$ed] = $Answer }
            elseif ($o.Has) { $by[$ed] = $o.Value }
        }
        $c['expectByEdition'] = $by
    }
    return $c
}

function Compare-NvCases($Old, $All, $Frozen = @()) {
    # why the file is not what -Write would write, case by case; $Frozen is
    # the names of cases no case makes on purpose
    $out = New-Object System.Collections.Generic.List[string]
    $ed = $script:NvEdition
    $names = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($m in $All) {
        $n = $m['name']
        [void]$names.Add($n)
        if (-not $Old.Contains($n)) { $out.Add("'$n': not in the file"); continue }
        $p = $Old[$n]
        if ((ConvertTo-NvJson $p.input -Compress) -cne (ConvertTo-NvJson $m['input'] -Compress)) { $out.Add("'$n': its input changed"); continue }
        # , keeps a list of one a list: an if's output is unrolled
        $mine = if ($m.Contains('expect')) { , $m['expect'] } else { , $m['expectByEdition'][$ed] }
        $theirs = Get-NvEditionAnswer $p $ed
        $mt = ConvertTo-NvJson $mine -Compress
        if (-not $theirs.Has) { $out.Add("'$n': the file has no $ed answer"); continue }
        $tt = ConvertTo-NvJson $theirs.Value -Compress
        if ($mt -cne $tt) { $out.Add("'$n': $ed answers $(Get-NvShort $mt), the file says $(Get-NvShort $tt)"); continue }
        if ((ConvertTo-NvJson $p -Compress) -cne (ConvertTo-NvJson $m -Compress)) { $out.Add("'$n': not merged as -Write merges it") }
    }
    foreach ($n in @($Old.Keys)) { if (-not $names.Contains($n) -and $Frozen -cnotcontains $n) { $out.Add("'$n': in the file, but no case makes it any more") } }
    return , $out
}

function Invoke-NvVector([string]$Name, [switch]$Write) {
    # one file: made, then compared or written. Its result for the report.
    $v = $script:NvVectors[$Name]
    $path = Join-Path $script:NvDir "$Name.json"
    if ($v.Needs -and -not (& $v.Needs)) {
        return [ordered]@{ name = $Name; ok = $true; cases = 0; problems = @(); notes = @('skipped: what it runs for real is not on this PC (git)') }
    }
    $problems = New-Object System.Collections.Generic.List[string]
    $notes = New-Object System.Collections.Generic.List[string]
    $all = New-Object System.Collections.Generic.List[object]
    $ed = $script:NvEdition
    $other = $script:NvOther
    $oldText = $null
    $old = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
    try {
        if (Test-Path -LiteralPath $path) {
            $oldText = ([IO.File]::ReadAllText($path, $script:NvUtf8)) -replace "`r`n", "`n"
            foreach ($c in @((Read-NvJson $oldText).cases)) {
                $n = [string]$c.name
                if ($old.Contains($n)) { $problems.Add("the file has two cases named '$n'") } else { $old.Add($n, $c) }
            }
        }
        $fresh = Get-NvCases $v.Cases
        $shared = New-Object System.Collections.Generic.List[object]
        $own = New-Object System.Collections.Generic.List[object]
        $theirs = New-Object System.Collections.Generic.List[object]
        $stood = 0
        foreach ($c in $fresh) {
            try {
                $prev = if ($old.Contains($c.Name)) { $old[$c.Name] } else { $null }
                if ($prev -and [string]$prev.by -cne [string]$c.By) { $prev = $null }
                $kept = $null -ne $prev -and (ConvertTo-NvJson $prev.input -Compress) -ceq $c.InText
                if ($kept -and $script:NvNet11[$Name] -ccontains $c.Name) { $ans = (Get-NvEditionAnswer $prev $ed).Value; $stood++ }
                else { $ans = Get-NvAnswer $v.Expect $c.In $c.Name }
                $m = Merge-NvCase $c.Name $c.By $c.In $ans $prev $kept
                if ($c.By) { $own.Add($m) } else { $shared.Add($m) }
            }
            catch { $problems.Add("'$($c.Name)': $(Get-NvError $_)") }
            finally { Exit-NvData }
        }
        if ($stood) { $notes.Add("$stood cases not made: .NET 11 answers them otherwise, the file's answer stands") }
        # the other PowerShell's own inputs, answered here from the file
        foreach ($n in @($old.Keys)) {
            $prev = $old[$n]
            if ([string]$prev.by -cne $other -or (Test-NvFrozen $v $prev)) { continue }
            try {
                $ans = Get-NvAnswer $v.Expect $prev.input $n
                $theirs.Add((Merge-NvCase $n $other $prev.input $ans $prev $true))
            }
            catch { $problems.Add("'$n': $(Get-NvError $_)") }
            finally { Exit-NvData }
        }
        # shared cases, then 5.1's own inputs, then pwsh 7's: the same order
        # whichever PowerShell writes
        foreach ($m in $shared) { $all.Add($m) }
        $desk, $core = if ($ed -eq 'Desktop') { $own, $theirs } else { $theirs, $own }
        foreach ($m in $desk) { $all.Add($m) }
        foreach ($m in $core) { $all.Add($m) }
        $missing = @($all | Where-Object { $_.Contains('expectByEdition') -and -not $_['expectByEdition'].Contains($other) }).Count
        if ($missing) {
            $say = "$missing of $($all.Count) cases have no $other answer yet: run tests/vectors.ps1 -Write$(if ($Name) { " -Only $Name" }) under $(if ($other -eq 'Core') { 'pwsh 7' } else { 'Windows PowerShell 5.1' })"
            if ($Write) { $notes.Add($say) } else { $problems.Add($say) }
        }
        # the frozen cases back in the places the file has them, the rest in
        # theirs in order; cases the file has not yet follow
        $frozen = @($old.Keys | Where-Object { Test-NvFrozen $v $old[$_] })
        $final = $all
        if ($frozen.Count) {
            $final = New-Object System.Collections.Generic.List[object]
            $k = 0
            foreach ($n in @($old.Keys)) {
                if ($frozen -ccontains $n) { $final.Add($old[$n]) }
                elseif ($k -lt $all.Count) { $final.Add($all[$k]); $k++ }
            }
            while ($k -lt $all.Count) { $final.Add($all[$k]); $k++ }
        }
        $newText = (ConvertTo-NvJson ([ordered]@{ about = $v.About; cases = $final.ToArray() })) + "`n"
        if ($Write) {
            if (-not $problems.Count -and $newText -cne $oldText) {
                $null = New-Item -ItemType Directory -Path $script:NvDir -Force
                [IO.File]::WriteAllText($path, $newText, $script:NvUtf8)
                $notes.Add('written')
            }
        }
        elseif ($null -eq $oldText) { $problems.Add("no native/vectors/$Name.json: run tests/vectors.ps1 -Write -Only $Name under both PowerShells") }
        elseif ($newText -cne $oldText) {
            $why = Compare-NvCases $old $all $frozen
            foreach ($w in @($why | Select-Object -First 20)) { $problems.Add($w) }
            if ($why.Count -gt 20) { $problems.Add("and $($why.Count - 20) more") }
            if (-not $why.Count -and -not $missing) { $problems.Add('the file is not laid out as -Write writes it (order, about or format)') }
        }
    }
    catch { $problems.Add((Get-NvError $_)) }
    finally { Exit-NvData }
    return [ordered]@{ name = $Name; ok = ($problems.Count -eq 0); cases = $all.Count; problems = $problems.ToArray(); notes = $notes.ToArray() }
}

function Invoke-NvVectors {
    # every registered vector, or the -Only ones: made, then compared with
    # its file, or with -Write written. Returns how many failed.
    # -Shard i/n makes every n-th one from the i-th (0-based), so n processes
    # share the work; shard 0 alone looks for files no generator makes
    param([switch]$Write, [string[]]$Only, [string]$Report, [string]$Shard)
    $files = New-Object System.Collections.Generic.List[object]
    $names = @($script:NvVectors.Keys)
    # the slow three first, so each lands in a shard of its own: in
    # registration order probe, show-fresh and worktree all fell in shard 0,
    # whose 18 minutes under pwsh passed run-tests.ps1's 20 under 5.1
    $slow = @('probe', 'show-fresh', 'worktree')
    $names = @($slow | Where-Object { $names -contains $_ }) + @($names | Where-Object { $slow -notcontains $_ })
    $si, $sn = 0, 1
    if ($Shard) { $si, $sn = [int[]]($Shard -split '/') }
    foreach ($o in @($Only)) { if ($o -and $names -notcontains $o) { $files.Add([ordered]@{ name = $o; ok = $false; cases = 0; problems = @("no generator registers '$o'"); notes = @() }) } }
    for ($k = 0; $k -lt $names.Count; $k++) {
        $name = $names[$k]
        if ($Only -and $Only -notcontains $name) { continue }
        if ($k % $sn -ne $si) { continue }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $r = Invoke-NvVector $name -Write:$Write
        $r['seconds'] = [math]::Round($clock.Elapsed.TotalSeconds, 1)
        $files.Add($r)
        $what = if ($Write) { if ($r.notes -contains 'written') { 'wrote' } else { 'same ' } } else { 'ok   ' }
        if ($r.ok) { Write-Host "  $what $name ($($r.cases) cases, $($r.seconds) s)" -ForegroundColor Green }
        else { Write-Host "  FAIL  $name  $($r.problems -join '; ')" -ForegroundColor Red }
        foreach ($nt in @($r.notes | Where-Object { $_ -ne 'written' })) { Write-Host "  note  $name  $nt" -ForegroundColor Yellow }
    }
    if (-not $Only -and $si -eq 0) {
        foreach ($f in @(Get-ChildItem -LiteralPath $script:NvDir -Filter '*.json' -EA SilentlyContinue)) {
            $n = [IO.Path]::GetFileNameWithoutExtension($f.Name)
            # a frozen file's oracle is gone: cargo replays it as it stands
            if ($names -notcontains $n -and $script:NvHandMade -notcontains $n -and [IO.File]::ReadAllText($f.FullName) -cnotmatch '\A\uFEFF?\{\s*"frozen": "') {
                $files.Add([ordered]@{ name = $n; ok = $false; cases = 0; problems = @("no generator makes native/vectors/$($f.Name)"); notes = @() })
                Write-Host "  FAIL  $n  no generator makes it" -ForegroundColor Red
            }
        }
    }
    if ($Report) {
        $rep = [ordered]@{ edition = $script:NvEdition; write = [bool]$Write; files = $files.ToArray() }
        [IO.File]::WriteAllText($Report, (ConvertTo-NvJson $rep), $script:NvUtf8)
    }
    return @($files | Where-Object { -not $_.ok }).Count
}
