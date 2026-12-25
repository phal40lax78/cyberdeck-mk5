# Cyberdeck Mk.5, src/providers.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region provider: claude ------------------------------------------------------

function Read-ClaudePrompt {
    param([string]$Line)
    if ($Line -like '*"tool_result"*' -or $Line -like '*"isMeta":true*' -or $Line -like '*system-reminder*') { return $null }
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ($o.type -ne 'user') { return $null }
    $c = $o.message.content
    if ($c -isnot [string]) { $c = ($c | Where-Object { $_.type -eq 'text' } | ForEach-Object { $_.text }) -join ' ' }
    if (-not $c) { return $null }
    $c = $c.Trim()
    if (Test-ChatNoise $c) { return $null }
    return ($c -replace '\s+', ' ')
}

function Read-ClaudeSlashCommand {
    # A slash command typed into a chat - "/compact", "/model opus" - as the
    # transcript keeps it: a user record Claude Code writes once the command
    # has run. A skill the model loads has no slash, and is not this.
    param([string]$Line)
    if ($Line -notlike '*<command-name>/*' -or $Line -like '*"isMeta":true*') { return $null }
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ($o.type -ne 'user' -or $o.message.content -isnot [string]) { return $null }
    $c = [string]$o.message.content
    if ($c -notmatch '<command-name>\s*(/[^<\s]+)\s*</command-name>') { return $null }
    $name = $Matches[1]
    $rest = if ($c -match '<command-args>([\s\S]*?)</command-args>') { ($Matches[1] -replace '\s+', ' ').Trim() } else { '' }
    if ($rest) { return "$name $rest" }
    return $name
}

function Get-ClaudeLeftovers {
    # Everything on disk that belongs to one chat and nothing else, after
    # claude-chats-delete's inventory (docs/deletion-behavior.md there). Most
    # are named by the session id; the rest are found by it. Project and user
    # memory are never on this list - they are not one chat's.
    param($File)
    $id = $File.BaseName
    $h = $script:ChatClaudeHome
    $out = [System.Collections.Generic.List[string]]::new()
    foreach ($p in @(
            (Join-Path $File.DirectoryName $id)                              # subagents/, tool-results/
            (Join-Path (Join-Path $h 'file-history') $id)
            (Join-Path (Join-Path $h 'session-env') $id)
            (Join-Path (Join-Path $h 'tasks') $id)
            (Join-Path (Join-Path $h 'debug') "$id.txt")
            (Join-Path (Join-Path $h 'security') "security_warnings_state_$id.json")
            (Join-Path (Join-Path $h 'security') "security_warnings_state_$id.lock")
            (Join-Path $h "security_warnings_state_$id.json")               # older layout
        )) { $out.Add($p) }
    foreach ($d in @(@{ Dir = 'telemetry'; Like = "*$id*.json" }, @{ Dir = 'todos'; Like = "$id*.json" })) {
        $dir = Join-Path $h $d.Dir
        if (Test-Path -LiteralPath $dir) {
            foreach ($f in @(Get-ChildItem -LiteralPath $dir -File -EA SilentlyContinue | Where-Object { $_.Name -like $d.Like })) { $out.Add($f.FullName) }
        }
    }
    # a background job's folder is named by an 8-character prefix, so its own
    # state.json says whose it is
    $jobs = Join-Path $h 'jobs'
    if (Test-Path -LiteralPath $jobs) {
        foreach ($d in @(Get-ChildItem -LiteralPath $jobs -Directory -EA SilentlyContinue)) {
            $st = Join-Path $d.FullName 'state.json'
            if (-not (Test-Path -LiteralPath $st)) { continue }
            $sid = try { (Get-Content -LiteralPath $st -Raw -Encoding UTF8 | ConvertFrom-Json).sessionId } catch { $null }
            if ($sid -eq $id) { $out.Add($d.FullName) }
        }
    }
    # A plan file is named by the chat's slug, and a resumed or forked chat can
    # share that slug with another - two here did. Only when no other chat in
    # the same project folder mentions it does the plan go with this one.
    $plans = Join-Path $h 'plans'
    if (Test-Path -LiteralPath $plans) {
        $c = Read-ChatChunk $File.FullName
        $slug = if ($c) { Get-ChatJsonString "$($c.Head)`n$($c.Tail)" 'slug' } else { $null }
        if ($slug -and $slug -match '^[A-Za-z0-9-]+$') {
            # The plan first: most slugs have none. Then each other chat's
            # head and tail, as this one's slug was read: Claude Code stamps
            # the slug on a session's every record, so a chat that shares it
            # has it at either end. Reading them whole was a gigabyte here,
            # which ran an overlay delete past its step's 30 s, killed before
            # the transcript went or its tab was asked to close.
            $planFiles = @(Get-ChildItem -LiteralPath $plans -File -EA SilentlyContinue |
                Where-Object { $_.Name -eq "$slug.md" -or $_.Name -like "$slug-agent-*.md" })
            if ($planFiles.Count) {
                $needle = "`"slug`":`"$slug`""
                $shared = $false
                foreach ($o in @(Get-ChildItem -LiteralPath $File.DirectoryName -Filter *.jsonl -File -EA SilentlyContinue)) {
                    if ($o.FullName -eq $File.FullName) { continue }
                    $oc = Read-ChatChunk $o.FullName
                    if ($oc -and ($oc.Head.IndexOf($needle, [StringComparison]::Ordinal) -ge 0 -or
                            $oc.Tail.IndexOf($needle, [StringComparison]::Ordinal) -ge 0)) { $shared = $true; break }
                }
                if (-not $shared) { foreach ($f in $planFiles) { $out.Add($f.FullName) } }
            }
        }
    }
    return $out.ToArray()
}

#endregion

#region provider: copilot -----------------------------------------------------

# Deferred: DEFERRED.md "Copilot chats scoped by the folder's leaf name"
function Get-CopilotWorkspaceName {
    # workspaceStorage/<hash>/workspace.json points at the folder the chats belong to
    param([string]$StorageDir)
    if ($script:ChatWorkspaceNames.ContainsKey($StorageDir)) { return $script:ChatWorkspaceNames[$StorageDir] }
    $name = Split-Path $StorageDir -Leaf
    $meta = Join-Path $StorageDir 'workspace.json'
    if (Test-Path -LiteralPath $meta) {
        try {
            $uri = (Get-Content -LiteralPath $meta -Raw | ConvertFrom-Json).folder
            if ($uri) { $name = Split-Path ([Uri]::UnescapeDataString($uri)) -Leaf }
        }
        catch {}
    }
    $script:ChatWorkspaceNames[$StorageDir] = $name
    return $name
}

#endregion

#region provider: codex -------------------------------------------------------

function Get-CodexThreadNames {
    # Codex names a thread itself and keeps that name in session_index.jsonl,
    # never in the rollout. The panel lists the name, so the title has to come
    # from here - the first prompt was 'test' where the panel said 'Test task'.
    # Cached against the index mtime: a chat named after dot-source still lands.
    $path = Join-Path $script:ChatCodexHome 'session_index.jsonl'
    $f = Get-Item -LiteralPath $path -EA SilentlyContinue
    $stamp = if ($f) { $f.LastWriteTimeUtc.Ticks } else { 0 }
    if ($script:ChatCodexNames -and $script:ChatCodexNamesAt -eq $stamp) { return $script:ChatCodexNames }
    $map = @{}
    if ($f) {
        # UTF8 said outright: 5.1 reads a BOM-less file in the ANSI code page,
        # which turns a Hangul thread name into mojibake
        foreach ($line in (Get-Content -LiteralPath $path -Encoding UTF8 -EA SilentlyContinue)) {
            $o = try { $line | ConvertFrom-Json } catch { $null }
            if ($o.id -and $o.thread_name) { $map[[string]$o.id] = [string]$o.thread_name }
        }
    }
    $script:ChatCodexNames = $map
    $script:ChatCodexNamesAt = $stamp
    return $map
}

function Read-CodexPrompt {
    param([string]$Line)
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ($o.payload.role -ne 'user') { return $null }
    $t = ($o.payload.content | Where-Object { $_.type -eq 'input_text' } | ForEach-Object { $_.text }) -join ' '
    if (-not $t) { return $null }
    $t = $t.Trim()
    # the IDE wraps the real prompt in a context block
    $i = $t.IndexOf('## My request for Codex:')
    if ($i -ge 0) { $t = $t.Substring($i + 24).Trim() }
    # AGENTS.md preambles and environment blocks are not prompts
    if ($t.StartsWith('# AGENTS.md') -or $t.StartsWith('<') -or $t.StartsWith('# Context from my IDE')) { return $null }
    if (Test-ChatNoise $t) { return $null }
    return ($t -replace '\s+', ' ')
}

#endregion

#region provider: gemini -----------------------------------------------------

function Get-GeminiProjectRoots {
    # <home>\projects.json is {"projects": {"<folder>": "<slug>"}}, and the slug
    # is the name of the project's folder under tmp. Turned around here, and
    # cached against the file's mtime as Get-CodexThreadNames caches its index.
    $path = Join-Path $script:ChatGeminiHome 'projects.json'
    $f = Get-Item -LiteralPath $path -EA SilentlyContinue
    $stamp = if ($f) { $f.LastWriteTimeUtc.Ticks } else { 0 }
    if ($script:ChatGeminiRoots -and $script:ChatGeminiRootsAt -eq $stamp) { return $script:ChatGeminiRoots }
    $map = @{}
    if ($f) {
        $o = Read-ChatqJson $path
        $projects = Get-ChatField $o 'projects'
        if ($projects) {
            foreach ($p in $projects.PSObject.Properties) { if ($p.Value) { $map[[string]$p.Value] = [string]$p.Name } }
        }
    }
    $script:ChatGeminiRoots = $map
    $script:ChatGeminiRootsAt = $stamp
    return $map
}

function Read-GeminiPrompt {
    # A message line Gemini CLI wrote for something the user typed. displayContent
    # is what the chat showed, content what the model got: a string, or parts.
    param([string]$Line)
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ((Get-ChatField $o 'type') -ne 'user') { return $null }
    $c = Get-ChatField $o 'displayContent'
    if (-not $c) { $c = Get-ChatField $o 'content' }
    if ($c -isnot [string]) {
        $c = (@($c) | ForEach-Object { if ($_ -is [string]) { $_ } else { Get-ChatField $_ 'text' } } | Where-Object { $_ }) -join ' '
    }
    if (-not $c) { return $null }
    $c = $c.Trim()
    if (-not $c -or (Test-ChatNoise $c)) { return $null }
    return ($c -replace '\s+', ' ')
}

function Get-GeminiSummary {
    # The summary Gemini CLI wrote last, as a {"$set":{"summary":...}} line, else
    # the one on line 1. Read from those lines only: a tool call's args can hold
    # a key of the same name. Only the head and tail chunks are read, as for the
    # prompts: in a file longer than both, a summary in the middle is not seen,
    # and an older one in the head may stand for it.
    param($Prompts)
    foreach ($t in @($Prompts.Tail, $Prompts.Head)) {
        $lines = Get-ChatJsonLines $t @('"summary"') 200 -FromEnd -Skip @()
        for ($i = $lines.Count - 1; $i -ge 0; $i--) {
            if (-not $lines[$i].StartsWith('{"$set":')) { continue }
            try { $o = $lines[$i] | ConvertFrom-Json } catch { continue }
            $s = Get-ChatField (Get-ChatField $o '$set') 'summary'
            if ($s -is [string] -and $s.Trim()) { return $s }
        }
    }
    return $null
}

#endregion

#region provider: antigravity ------------------------------------------------

# Deferred: DEFERRED.md "OpenCode chats: no SQLite reader"
function Get-AgySummaries {
    # id -> @{Title; Cwd; Killed; Modified} from <agy home>\conversation_summaries.db,
    # the one table agy keeps a chat's title and folders in. The db is SQLite in
    # WAL mode and agy has it open, so it is never opened where it lies: it and
    # its -wal are copied into a scratch folder under data\ and read there, through
    # winsqlite3.dll (System32) - the one SQLite chatq reads, compiled here only
    # when agy's store exists. A chat's folder is the first workspace_uris entry,
    # else the one cache\last_conversations.json maps to it (that file names the
    # latest chat of each folder only). Any failure - no dll, a locked copy, an
    # unexpected schema - leaves the map empty and a chat with no folder, and is
    # not cached, so the next look reads again.
    # Cached per home against the db's, the -wal's and last_conversations.json's
    # time and size. -AgyHome is the CLI's store, or the sidebar's.
    param([string]$AgyHome = $script:ChatAgyHome)
    $db = Join-Path $AgyHome 'conversation_summaries.db'
    $last = Join-Path (Join-Path $AgyHome 'cache') 'last_conversations.json'
    $stamp = (@($db, "$db-wal", $last) | ForEach-Object {
            $f = Get-Item -LiteralPath $_ -EA SilentlyContinue
            if ($f) { "$($f.LastWriteTimeUtc.Ticks)/$($f.Length)" } else { '-' }
        }) -join ':'
    # a carry an older chatq kept holds one map and one stamp, not one per home
    if ($script:ChatAgySums -isnot [hashtable] -or $script:ChatAgySumsAt -isnot [hashtable]) { $script:ChatAgySums = @{}; $script:ChatAgySumsAt = @{} }
    if ($script:ChatAgySums.ContainsKey($AgyHome) -and $script:ChatAgySumsAt[$AgyHome] -eq $stamp) { return $script:ChatAgySums[$AgyHome] }
    $map = @{}
    $failed = $false
    if (Test-Path -LiteralPath $db) {
        $tmp = Join-Path (Join-Path $script:ChatRoot 'data') ('agy-' + [guid]::NewGuid().ToString('N'))
        try {
            $null = New-Item -ItemType Directory -Path $tmp -Force
            foreach ($f in $db, "$db-wal") {
                if (-not (Test-Path -LiteralPath $f)) { continue }
                $in = Open-ChatRead $f
                try {
                    $out = [System.IO.File]::Create((Join-Path $tmp (Split-Path $f -Leaf)))
                    try { $in.CopyTo($out) } finally { $out.Dispose() }
                }
                finally { $in.Dispose() }
            }
            if (-not ('ChatAgySqlite' -as [type])) {
                Invoke-ChatCompile { Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class ChatAgySqlite
{
    const string Dll = "winsqlite3.dll";
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] file, out IntPtr db, int flags, IntPtr vfs);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int n, out IntPtr stmt, IntPtr tail);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_step(IntPtr stmt);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern IntPtr sqlite3_column_text(IntPtr stmt, int col);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_column_bytes(IntPtr stmt, int col);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_finalize(IntPtr stmt);
    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr db);
    static byte[] Z(string s) { return Encoding.UTF8.GetBytes(s + "\0"); }
    // every row of one SELECT as text, the database opened read-only
    public static List<string[]> Query(string path, string sql, int cols)
    {
        List<string[]> rows = new List<string[]>();
        IntPtr db = IntPtr.Zero, st = IntPtr.Zero;
        try
        {
            if (sqlite3_open_v2(Z(path), out db, 1, IntPtr.Zero) != 0) throw new InvalidOperationException("sqlite open");
            if (sqlite3_prepare_v2(db, Z(sql), -1, out st, IntPtr.Zero) != 0) throw new InvalidOperationException("sqlite prepare");
            while (true)
            {
                int rc = sqlite3_step(st);
                if (rc == 101) break;
                if (rc != 100) throw new InvalidOperationException("sqlite step " + rc);
                string[] row = new string[cols];
                for (int i = 0; i < cols; i++)
                {
                    IntPtr p = sqlite3_column_text(st, i);
                    int n = sqlite3_column_bytes(st, i);
                    if (p == IntPtr.Zero || n <= 0) { row[i] = ""; continue; }
                    byte[] b = new byte[n];
                    Marshal.Copy(p, b, 0, n);
                    row[i] = Encoding.UTF8.GetString(b);
                }
                rows.Add(row);
            }
        }
        finally
        {
            if (st != IntPtr.Zero) sqlite3_finalize(st);
            if (db != IntPtr.Zero) sqlite3_close(db);
        }
        return rows;
    }
}
'@ }
            }
            $rows = [ChatAgySqlite]::Query((Join-Path $tmp 'conversation_summaries.db'),
                'SELECT conversation_id, title, last_modified_time, workspace_uris, killed FROM conversation_summaries', 5)
            foreach ($r in $rows) {
                $at = [DateTimeOffset]::MinValue
                $mod = if ([DateTimeOffset]::TryParse($r[2], [cultureinfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::AssumeUniversal, [ref]$at)) { $at.LocalDateTime } else { $null }
                $cwd = if ($r[3] -match '"(file:(?:[^"\\]|\\.)*)"') { ConvertFrom-AgyFileUri (Convert-ChatJsonEscaped $Matches[1]) } else { $null }
                $title = ($r[1].Trim() -replace '^/plan(\s+|$)', '').Trim()
                $map[$r[0]] = [pscustomobject]@{ Title = $title; Cwd = $cwd; Killed = ($r[4] -match '^[1-9]'); Modified = $mod }
            }
        }
        catch { $map = @{}; $failed = $true }
        finally { Remove-Item -LiteralPath $tmp -Recurse -Force -EA SilentlyContinue }
    }
    # a chat the db gave no folder: the one last_conversations.json says it was last
    # in. Read as text, not ConvertFrom-Json: agy writes one folder under two
    # drive-letter cases (C:\x and c:\x), which both PowerShells refuse as a
    # duplicate key.
    if (Test-Path -LiteralPath $last) {
        $text = try { Read-ChatAllText $last } catch { '' }
        foreach ($m in [regex]::Matches($text, '"((?:[^"\\]|\\.)*)"\s*:\s*"([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})"')) {
            $id = $m.Groups[2].Value
            if (-not $map.ContainsKey($id)) { $map[$id] = [pscustomobject]@{ Title = ''; Cwd = $null; Killed = $false; Modified = $null } }
            if (-not $map[$id].Cwd) { $map[$id].Cwd = Convert-ChatJsonEscaped $m.Groups[1].Value }
        }
    }
    if (-not $failed) {
        $script:ChatAgySums[$AgyHome] = $map
        $script:ChatAgySumsAt[$AgyHome] = $stamp
    }
    return $map
}

function ConvertFrom-AgyFileUri {
    # file:///c:/dir/my%20x/ -> c:\dir\my x; file:///c:/ -> c:\ (a bare c: is
    # the drive's current folder); file://host/share -> \\host\share
    param([string]$Uri)
    $r = [Uri]::UnescapeDataString(($Uri -replace '^file://', ''))
    $r = if ($r -match '^/[A-Za-z]:') { $r.Substring(1) } elseif ($r.StartsWith('/')) { $r } else { '//' + $r }
    $r = $r.Replace('/', '\').TrimEnd('\')
    if ($r -match '^[A-Za-z]:$') { $r += '\' }
    return $r
}

function Read-AgyPrompt {
    # A transcript line Antigravity wrote for something the user typed: a
    # USER_INPUT step whose content is "<USER_REQUEST>\n<prompt>\n</USER_REQUEST>"
    # and then <ADDITIONAL_METADATA>, which is dropped. --mode plan stores the
    # prompt as "/plan <prompt>"; the prompt is what is shown.
    param([string]$Line)
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ((Get-ChatField $o 'type') -ne 'USER_INPUT') { return $null }
    $c = Get-ChatField $o 'content'
    if ($c -isnot [string]) { return $null }
    $m = [regex]::Match($c, '(?s)<USER_REQUEST>(.*)</USER_REQUEST>')
    if ($m.Success) { $c = $m.Groups[1].Value }
    else { $i = $c.IndexOf('<ADDITIONAL_METADATA>'); if ($i -ge 0) { $c = $c.Substring(0, $i) } }
    $c = ($c.Trim() -replace '^/plan(\s+|$)', '').Trim()
    if (-not $c -or (Test-ChatNoise $c)) { return $null }
    return ($c -replace '\s+', ' ')
}

function Read-CopilotCliPrompt {
    # A line of Copilot CLI's events.jsonl for something the user typed:
    # user.message's data.content. transformedContent has the CLI's own date
    # line in front, so it is never read.
    param([string]$Line)
    try { $o = $Line | ConvertFrom-Json } catch { return $null }
    if ((Get-ChatField $o 'type') -ne 'user.message') { return $null }
    $c = Get-ChatField (Get-ChatField $o 'data') 'content'
    if ($c -isnot [string]) { return $null }
    $c = $c.Trim()
    if (-not $c -or (Test-ChatNoise $c)) { return $null }
    return ($c -replace '\s+', ' ')
}

function Read-CopilotCliWorkspace {
    # The workspace.yaml beside a Copilot CLI chat's events.jsonl, as a map:
    # flat "key: value" lines, a value sometimes quoted. Read by line, since no
    # YAML reader ships with PowerShell.
    param([string]$EventsPath)
    $map = @{}
    if (-not $EventsPath) { return $map }
    try { $lines = [System.IO.File]::ReadAllLines((Join-Path (Split-Path $EventsPath -Parent) 'workspace.yaml')) } catch { return $map }
    foreach ($l in $lines) {
        if ($l -cnotmatch '^([A-Za-z_]+):\s*(.*?)\s*$') { continue }
        $k = $Matches[1]; $v = $Matches[2]
        if ($v.Length -ge 2 -and $v.StartsWith('"') -and $v.EndsWith('"')) {
            try { $v = [string]($v | ConvertFrom-Json) } catch { $v = $v.Substring(1, $v.Length - 2) }
        }
        elseif ($v.Length -ge 2 -and $v.StartsWith("'") -and $v.EndsWith("'")) { $v = $v.Substring(1, $v.Length - 2).Replace("''", "'") }
        $map[$k] = $v
    }
    return $map
}

#endregion

#region provider registry -----------------------------------------------------

$script:ChatProviders = [ordered]@{

    claude  = [pscustomobject]@{
        Letter   = 'Cl'
        Exe      = 'claude'
        ExeEnv   = 'CHATQ_CLAUDE'
        HomeEnv  = 'CLAUDE_CONFIG_DIR'
        Root     = (Join-Path $script:ChatClaudeHome 'projects')
        Discover = {
            # only projects/<slug>/<uuid>.jsonl - a recursive sweep also drags in
            # workflow journals and agent transcripts, which are not chats
            $root = Join-Path $script:ChatClaudeHome 'projects'
            if (Test-Path -LiteralPath $root) {
                Get-ChildItem -LiteralPath $root -Directory | ForEach-Object {
                    Get-ChildItem -LiteralPath $_.FullName -Filter *.jsonl -File |
                        Where-Object { $_.BaseName -match '^[0-9a-fA-F-]{36}$' }
                }
            }
        }
        Describe = {
            param($File)
            $p = Get-ChatHeadTailPrompts $File.FullName '"type":"user"' ${function:Read-ClaudePrompt}
            if (-not $p) { return $null }
            # subagent transcripts are flagged on line 1; the GUI hides them too
            $nl = $p.Head.IndexOf("`n")
            $firstLine = if ($nl -ge 0) { $p.Head.Substring(0, $nl) } else { $p.Head }
            $hidden = $firstLine -like '*"isSidechain":true*'
            $title = $null; $source = 'first message'
            foreach ($k in @(@('customTitle', 'renamed'), @('aiTitle', 'auto'))) {
                foreach ($t in @($p.Tail, $p.Head)) {
                    if (-not $title) { $title = Get-ChatJsonString $t $k[0]; if ($title) { $source = $k[1] } }
                }
            }
            # the raw JSON text: a title holding a quote came through as \"
            if ($title) { $title = Convert-ChatJsonEscaped $title }
            if (-not $title) {
                $sidecar = Join-Path (Join-Path $File.DirectoryName $File.BaseName) 'custom-title.json'
                if (Test-Path -LiteralPath $sidecar) {
                    try { $title = (Get-Content -LiteralPath $sidecar -Raw | ConvertFrom-Json).customTitle; if ($title) { $source = 'renamed' } } catch {}
                }
            }
            if (-not $title) { $title = @($p.First)[0] }
            [pscustomobject]@{
                Id          = $File.BaseName
                Title       = Format-ChatTitle $title
                TitleSource = $source
                Group       = $File.Directory.Name
                Hidden      = $hidden
                When        = Get-ChatTimestampFromText $p $File
                First       = $p.First
                Last        = $p.Last
            }
        }
        IsEmpty  = {
            # a ghost holds only state lines - ai-title / mode / atis-latch - and
            # is written when the GUI opens a chat whose transcript is gone
            param($File)
            if ($File.Length -gt 65536) { return $false }
            $t = Read-ChatAllText $File.FullName
            (-not ($t -like '*"type":"user"*')) -and (-not ($t -like '*"type":"assistant"*'))
        }
        Extras   = {
            param($File, $Record)
            Get-ClaudeLeftovers $File
        }
    }

    copilot = [pscustomobject]@{
        Letter   = 'Cp'
        Root     = (Join-Path $script:ChatCodeUser 'workspaceStorage')
        Discover = {
            $root = Join-Path $script:ChatCodeUser 'workspaceStorage'
            if (Test-Path -LiteralPath $root) {
                Get-ChildItem -LiteralPath $root -Directory | ForEach-Object {
                    $dir = Join-Path $_.FullName 'chatSessions'
                    if (Test-Path -LiteralPath $dir) { Get-ChildItem -LiteralPath $dir -Filter *.json -File }
                }
            }
        }
        Describe = {
            param($File)
            # regex over head+tail, not ConvertFrom-Json: these files reach 700 KB
            # each and the metadata sits after requests[], so the tail carries it
            $chunk = Read-ChatChunk $File.FullName
            if (-not $chunk) { return $null }
            $meta = if ($chunk.Split) { $chunk.Tail } else { $chunk.Head }
            $rx = [regex]'"message":\s*\{\s*"text":\s*"((?:[^"\\]|\\.)*)"'
            $grab = {
                param($text)
                Select-ChatDistinctRun @($rx.Matches($text) | ForEach-Object {
                        $t = (Convert-ChatJsonEscaped $_.Groups[1].Value) -replace '\s+', ' '
                        $t = $t.Trim()
                        if ($t -and -not (Test-ChatNoise $t)) { $t }
                    })
            }
            $first = @(& $grab $chunk.Head | Select-Object -First $script:ChatPreview)
            $last = @(& $grab $meta | Select-Object -Last $script:ChatPreview)
            if (-not $first -and $chunk.Split) {
                $whole = Read-ChatAllText $File.FullName
                $first = @(& $grab $whole | Select-Object -First $script:ChatPreview)
                $last = @(& $grab $whole | Select-Object -Last $script:ChatPreview)
            }
            $texts = $first
            $title = Get-ChatJsonString $meta 'customTitle'
            if ($title) { $title = Convert-ChatJsonEscaped $title }
            $source = if ($title) { 'renamed' } else { 'first message' }
            if (-not $title) { $title = @($texts)[0] }
            $ms = if ($meta -match '"lastMessageDate":\s*(\d+)') { $Matches[1] }
            elseif ($meta -match '"creationDate":\s*(\d+)') { $Matches[1] }
            $when = if ($ms) { [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime } else { $File.LastWriteTime }
            [pscustomobject]@{
                Id          = $File.BaseName
                Title       = Format-ChatTitle $title
                TitleSource = $source
                Group       = Get-CopilotWorkspaceName (Split-Path $File.DirectoryName -Parent)
                Hidden      = $false
                When        = $when
                First       = $first
                Last        = $last
            }
        }
        IsEmpty  = {
            param($File)
            if ($File.Length -gt 65536) { return $false }
            $t = Read-ChatAllText $File.FullName
            [bool]($t -match '"requests":\s*\[\s*\]')   # panel opened, never used
        }
        Extras   = {
            param($File, $Record)
            @(Join-Path (Join-Path (Split-Path $File.DirectoryName -Parent) 'chatEditingSessions') $File.BaseName)
        }
    }

    codex   = [pscustomobject]@{
        Letter   = 'Cx'
        Exe      = 'codex'
        ExeEnv   = 'CHATQ_CODEX'
        HomeEnv  = 'CODEX_HOME'
        # the only words codex's sandbox_mode takes, each as its CLI argument
        Modes    = [ordered]@{ 'read-only' = 'read-only'; 'workspace-write' = 'workspace-write'; 'danger-full-access' = 'danger-full-access' }
        HeldWhy  = [pscustomobject]@{ Why = 'codex-held'; Said = "held by VS Code's Codex extension - reload its window"; GaveUp = "VS Code's Codex extension held it for 24 h" }
        Root     = (Join-Path $script:ChatCodexHome 'sessions')
        # Deferred: DEFERRED.md "Codex threads found from its database"
        Discover = {
            $root = Join-Path $script:ChatCodexHome 'sessions'
            if (Test-Path -LiteralPath $root) { Get-ChildItem -LiteralPath $root -Filter *.jsonl -Recurse -File }
        }
        Describe = {
            param($File)
            $p = Get-ChatHeadTailPrompts $File.FullName @('"role":"user"', '"role": "user"') ${function:Read-CodexPrompt}
            if (-not $p) { return $null }
            # rollout-<iso>-<uuid>.jsonl - the id is everything after the timestamp
            $id = if ($File.BaseName -match '([0-9a-fA-F-]{36})$') { $Matches[1] } else { $File.BaseName }
            # the whole folder goes on the row, not only its leaf: two sibling
            # repos named alike (D:\a\app, D:\b\app) are told apart by it
            $cwd = Get-ChatCwds $p.Head | Select-Object -Last 1
            $group = if ($cwd) { Split-Path $cwd -Leaf } else { 'codex' }
            $named = (Get-CodexThreadNames)[$id]
            $title = if ($named) { $named } else { @($p.First)[0] }
            [pscustomobject]@{
                Id          = $id
                Title       = Format-ChatTitle $title
                TitleSource = if ($named) { 'thread name' } else { 'first message' }
                Group       = $group
                Cwd         = $cwd
                Hidden      = $false
                When        = Get-ChatTimestampFromText $p $File
                First       = $p.First
                Last        = $p.Last
            }
        }
        IsEmpty  = {
            param($File)
            if ($File.Length -gt 65536) { return $false }
            $t = Read-ChatAllText $File.FullName
            -not ($t -match '"role":\s*"user"')
        }
        Extras   = { param($File, $Record) @() }
    }

    # Read-only: found, listed, searched and deleted, never archived or queued.
    # Deferred: DEFERRED.md "Gemini CLI: legacy .json sessions and hash folders"
    # Deferred: DEFERRED.md "OpenCode chats: no SQLite reader"
    gemini  = [pscustomobject]@{
        Root     = (Join-Path $script:ChatGeminiHome 'tmp')
        Discover = {
            # only tmp/<project>/chats/session-*.jsonl: a subagent's file sits in a
            # folder of its own below chats, an interrupted write is .jsonl.tmp-<pid>
            # or .jsonl.unreadable-<stamp>, and a .json is the format before v0.39
            $root = Join-Path $script:ChatGeminiHome 'tmp'
            if (Test-Path -LiteralPath $root) {
                Get-ChildItem -LiteralPath $root -Directory | ForEach-Object {
                    $dir = Join-Path $_.FullName 'chats'
                    if (Test-Path -LiteralPath $dir) { Get-ChildItem -LiteralPath $dir -Filter 'session-*.jsonl' -File }
                }
            }
        }
        Describe = {
            param($File)
            $p = Get-ChatHeadTailPrompts $File.FullName '"type":"user"' ${function:Read-GeminiPrompt}
            if (-not $p) { return $null }
            $nl = $p.Head.IndexOf("`n")
            $line1 = if ($nl -ge 0) { $p.Head.Substring(0, $nl) } else { $p.Head }
            $meta = try { $line1 | ConvertFrom-Json } catch { $null }
            # the file name carries the first 8 characters of the id only; it is
            # all there is for a file that lost its first line
            $id = [string](Get-ChatField $meta 'sessionId')
            if (-not $id) { $id = if ($File.BaseName -match '([0-9a-fA-F]{8})$') { $Matches[1] } else { $File.BaseName } }
            $summary = Get-GeminiSummary $p
            $source = 'auto'
            if (-not $summary) { $summary = [string](Get-ChatField $meta 'summary') }
            if (-not $summary) { $summary = @($p.First)[0]; $source = 'first message' }
            # the folder is not in the file: projects.json names it for a slug, else
            # the .project_root the CLI leaves in the project's folder
            $proj = $File.Directory.Parent
            $cwd = (Get-GeminiProjectRoots)[$proj.Name]
            if (-not $cwd) {
                $marker = Join-Path $proj.FullName '.project_root'
                if (Test-Path -LiteralPath $marker) { $cwd = ([string](Get-Content -LiteralPath $marker -Raw -Encoding UTF8 -EA SilentlyContinue)).Trim() }
            }
            [pscustomobject]@{
                Id          = $id
                Title       = Format-ChatTitle $summary
                TitleSource = $source
                Group       = $(if ($cwd) { Split-Path $cwd.TrimEnd('\', '/') -Leaf } else { 'gemini' })
                Cwd         = $cwd
                Hidden      = $false
                When        = Get-ChatTimestampFromText $p $File
                First       = $p.First
                Last        = $p.Last
            }
        }
        # no IsEmpty: no chat of Gemini's is a ghost chatclean may delete.
        # Extras stay too - logs.json, checkpoints and shell_history belong to
        # the whole project, not to one chat.
        Extras   = { param($File, $Record) @() }
    }

    # Found, listed, searched, since 1.6.2 queued into (an agy -p run,
    # New-ChatqRunLaunch) and, since 1.6.8, deleted by chatrm through agy
    # (Remove-ChatAgySession: agy conversations clean --yes <id>, then the
    # brain folder agy leaves); never archived. Its files are agy's.
    # Both stores, $script:ChatAgyStores: the CLI's antigravity-cli\brain and the
    # VS Code sidebar's, ~/.gemini/antigravity\brain. Root is the CLI's alone.
    # Deferred: DEFERRED.md "OpenCode chats: no SQLite reader"
    antigravity = [pscustomobject]@{
        Letter   = 'Ag'
        Exe      = 'agy'
        ExeEnv   = 'CHATQ_ANTIGRAVITY'
        # agy's own --mode word for each of a job's three, none for default
        Modes    = [ordered]@{ default = ''; plan = 'plan'; acceptEdits = 'accept-edits' }
        HeldWhy  = [pscustomobject]@{ Why = 'antigravity-held'; Said = 'open in another Antigravity session - close it there'; GaveUp = 'an open Antigravity session held it for 24 h' }
        Root     = (Join-Path $script:ChatAgyHome 'brain')
        Discover = {
            # only brain/<guid>/.system_generated/logs/transcript.jsonl: the
            # chunks and transcript_full.jsonl beside it are not another chat
            foreach ($agyHome in $script:ChatAgyStores.Values) {
                $root = Join-Path $agyHome 'brain'
                if (Test-Path -LiteralPath $root) {
                    Get-ChildItem -LiteralPath $root -Directory | Where-Object { $_.Name -match '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' } | ForEach-Object {
                        $f = Join-Path $_.FullName '.system_generated/logs/transcript.jsonl'
                        if (Test-Path -LiteralPath $f) { Get-Item -LiteralPath $f }
                    }
                }
            }
        }
        Describe = {
            param($File)
            $p = Get-ChatHeadTailPrompts $File.FullName '"type":"USER_INPUT"' ${function:Read-AgyPrompt}
            if (-not $p) { return $null }
            # logs <- .system_generated <- <guid>
            $id = $File.Directory.Parent.Parent.Name
            # the summaries of the store the chat is in
            $sum = (Get-AgySummaries -AgyHome (Get-ChatAgyStore $File.FullName).Home)[$id]
            if ($sum -and $sum.Killed) { return $null }
            $title = if ($sum) { $sum.Title } else { '' }
            $source = 'auto'
            if (-not $title) { $title = @($p.First)[0]; $source = 'first message' }
            $cwd = if ($sum) { $sum.Cwd } else { $null }
            [pscustomobject]@{
                Id          = $id
                Title       = Format-ChatTitle $title
                TitleSource = $source
                Group       = $(if ($cwd) { Split-Path $cwd.TrimEnd('\', '/') -Leaf } else { 'antigravity' })
                Cwd         = $cwd
                Hidden      = $false
                When        = $(if ($sum -and $sum.Modified) { $sum.Modified } else { Get-ChatTimestampFromText $p $File })
                First       = $p.First
                Last        = $p.Last
            }
        }
        # no IsEmpty: no chat of agy's is a ghost chatclean may delete.
        # No Extras: nothing of chatq's is deleted.
        Extras   = { param($File, $Record) @() }
    }

    copilotcli = [pscustomobject]@{
        Letter   = 'Co'
        Exe      = 'copilot'
        ExeEnv   = 'CHATQ_COPILOTCLI'
        HomeEnv  = 'COPILOT_HOME'
        # the flag for each of a job's three words, none for default
        Modes    = [ordered]@{ default = ''; plan = '--plan'; bypassPermissions = '--allow-all-tools' }
        HeldWhy  = [pscustomobject]@{ Why = 'copilotcli-held'; Said = 'the chat is open in Copilot CLI'; GaveUp = 'an open Copilot CLI held it for 24 h' }
        Root     = (Join-Path $script:ChatCopilotCliHome 'session-state')
        Discover = {
            # <uuid>/events.jsonl; a name starting with . is the CLI's own
            # bookkeeping, and a folder without the file is no chat yet
            $root = Join-Path $script:ChatCopilotCliHome 'session-state'
            if (Test-Path -LiteralPath $root) {
                Get-ChildItem -LiteralPath $root -Directory | Where-Object { -not $_.Name.StartsWith('.') } | ForEach-Object {
                    $f = Join-Path $_.FullName 'events.jsonl'
                    if (Test-Path -LiteralPath $f) { Get-Item -LiteralPath $f }
                }
            }
        }
        Describe = {
            param($File)
            $p = Get-ChatHeadTailPrompts $File.FullName '"type":"user.message"' ${function:Read-CopilotCliPrompt}
            if (-not $p) { return $null }
            $w = Read-CopilotCliWorkspace $File.FullName
            # name is absent until the first prompt
            $title = $w['name']
            $source = if ($w['user_named'] -eq 'true') { 'renamed' } else { 'auto' }
            if (-not $title) { $title = @($p.First)[0]; $source = 'first message' }
            $cwd = $w['cwd']
            [pscustomobject]@{
                Id          = $File.Directory.Name
                Title       = Format-ChatTitle $title
                TitleSource = $source
                Group       = $(if ($cwd) { Split-Path $cwd.TrimEnd('\', '/') -Leaf } else { 'copilotcli' })
                Cwd         = $cwd
                Hidden      = $false
                When        = Get-ChatTimestampFromText $p $File
                First       = $p.First
                Last        = $p.Last
            }
        }
        # no IsEmpty and nothing in Extras: chatq deletes nothing of Copilot's
        Extras   = { param($File, $Record) @() }
    }
}

function Get-ChatProviderHeld {
    # The HeldWhy row (Why, Said, GaveUp) of the provider whose wait on a chat
    # held open elsewhere a job's deferWhy names - 'codex-held' - or $null.
    param([string]$Why)
    foreach ($p in $script:ChatProviders.Values) {
        $h = Get-ChatField $p 'HeldWhy'
        if ($h -and $h.Why -eq $Why) { return $h }
    }
    return $null
}

function chatclean {
    <#
    .SYNOPSIS
    Delete ghost chats - transcripts that hold no messages at all - and list
    again the Claude chats Claude Code left out of its lists.
    .DESCRIPTION
    Clicking a chat in the VS Code list after its transcript was deleted makes
    the extension write the session back as a stub: a title line, a mode line,
    nothing else. Those stubs then show up as ghost rows, and clicking them
    again makes more. This finds and removes them.

    A file counts as empty only if it is under 64 KB AND contains no user or
    assistant message at all, so a real chat can never match.

    First, every Claude chat a claude -p run hid from Claude Code's lists by
    its tail is listed again, with the one line a run into it adds as it ends
    - for chats hidden before 0.8.1, or by a watcher that died mid-run. A chat
    in use is left, and said; run chatclean again once it is idle.
    .PARAMETER Force
    Delete every ghost found without asking.
    .EXAMPLE
    chatclean
    #>
    param([string[]]$Provider, [switch]$Force)
    Set-StrictMode -Off

    $rows = @(Sync-ChatIndex -Provider $Provider)
    if (-not $Provider -or $Provider -contains 'claude') {
        $m = Repair-ChatListedAll -Rows $rows -Live @(Get-ChatqLiveSessions $script:ChatClaudeHome -RegistryOnly)
        foreach ($r in $m.Relisted) { Write-Host "  listed again in Claude Code: $($r.Title)" -ForegroundColor Green }
        if ($m.Held.Count) {
            Write-Host "  $($m.Held.Count) more left out of Claude Code's lists, in use now - chatclean again once idle: $(@($m.Held | ForEach-Object { $_.Title }) -join ', ')" -ForegroundColor DarkGray
        }
    }
    $candidates = @($rows | Where-Object { -not $_.First })
    $ghosts = foreach ($row in $candidates) {
        $p = $script:ChatProviders[$row.Provider]
        if (-not $p.IsEmpty) { continue }
        $file = try { Get-Item -LiteralPath $row.Path -EA Stop } catch { continue }
        if (-not (& $p.IsEmpty $file)) { continue }
        [pscustomobject]@{
            Provider = $row.Provider
            File     = $file
            Record   = [pscustomobject]@{
                Id = $row.Id; Title = $row.Title; TitleSource = $row.Titled
                Group = $row.Group; Hidden = $row.Hidden
                When = [datetime]::Parse($row.When, [System.Globalization.CultureInfo]::InvariantCulture,
                    [System.Globalization.DateTimeStyles]::RoundtripKind)
                First = @(); Last = @()
            }
        }
    }
    $ghosts = @($ghosts)
    if (-not $ghosts) { Write-Host 'no ghost chats found'; return }

    $chosen = if ($Force) { $ghosts } else { Select-ChatItems $ghosts "$($ghosts.Count) ghost chats (no messages at all)" }
    if (-not $chosen) { Write-Host 'nothing deleted'; return }
    # a ghost's tab is closed as chatrm's is: read before it goes
    $tabs = [System.Collections.Generic.List[object]]::new()
    foreach ($g in $chosen) {
        $t = @(Get-ChatCloseTabs $g)
        $left = if (-not $t.Count) { @(Request-ChatTabClose $g) } else { @() }
        if (Remove-ChatSession $g) {
            foreach ($e in $t) { $tabs.Add($e) }
            if ($left.Count) {
                Write-Host "           its tab in $($left -join ' and ') may still be open (its label is shared with another chat) - close it there" -ForegroundColor Yellow
            }
        }
    }
    Write-Host ''
    Write-ChatGhostAdvice -CloseTabs $tabs.ToArray()
}

function chatproviders {
    <#
    .SYNOPSIS
    Show which chat tools were found on this machine, and where they store chats.
    .DESCRIPTION
    For Claude Code, Codex, Antigravity and Copilot CLI, also the CLI chatq
    runs their queued prompts with: its path, version, and where it was found -
    on PATH, the VS Code extension's copy, agy's own install, or CHATQ_CLAUDE /
    CHATQ_CODEX / CHATQ_ANTIGRAVITY / CHATQ_COPILOTCLI. Warning says when the
    one on PATH is older than the extension's, which chatq would then not use.
    #>
    Set-StrictMode -Off
    $script:ChatProviders.GetEnumerator() | ForEach-Object {
        $files = @(& $_.Value.Discover)
        # VS Code's Copilot Chat has no CLI chatq can resume a chat with
        $cli = if ($_.Key -in 'claude', 'codex', 'antigravity', 'copilotcli') { Get-ChatqCliReport $_.Key } else { $null }
        [pscustomobject]@{
            Provider   = $_.Key
            Present    = Test-Path -LiteralPath $_.Value.Root
            Chats      = $files.Count
            MB         = [math]::Round((($files | Measure-Object Length -Sum).Sum) / 1MB, 1)
            Root       = $_.Value.Root
            Cli        = $cli.Path
            CliVersion = $cli.Version
            CliFrom    = $cli.Where
            Warning    = $cli.Warn
        }
    }
}

#endregion
