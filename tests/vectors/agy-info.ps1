# tests/vectors/agy-info.ps1: native/vectors/agy-info.json, what agy's own
# files say of a chat, over a real SQLite db: Get-ChatqJobInfo and
# Get-ChatqRowById (src/commands.ps1) of an Antigravity chat, over
# Get-AgySummaries (src/providers.ps1). Input {id, in, db, wal, last,
# transcript, step}: the chat asked for; the folder name its transcript lies
# under (null: no transcript); the SQL that makes conversation_summaries.db,
# and the SQL that is in its -wal only (null: no db, or no -wal);
# cache\last_conversations.json's text (null for none); the transcript's text.
# Answer {info: {error, cwd, mode, model}, row: {id, title, titled, group,
# whenMs} or null}. `step` names the answers Rust leaves to PowerShell, and a
# row so named is answered 'step'. Read by
# native/crates/chatq-core/tests/agy_info_vectors.rs.

$script:NvAgyTable = 'CREATE TABLE conversation_summaries (conversation_id text, title text NOT NULL DEFAULT "", last_modified_time datetime NOT NULL, workspace_uris text NOT NULL, killed numeric NOT NULL DEFAULT false, PRIMARY KEY (conversation_id));'
$script:NvAgyId = '0a0a1234-0a0a-40a0-80a0-0a0a0a0a0001'

function New-NvAgyRow([string]$Uris, [string]$Title = 'Fix the build', [string]$Id = $script:NvAgyId, [string]$At = '2026-10-19 09:00:00.1234567+00:00', $Killed = 0) {
    $q = { param($t) "'" + ([string]$t).Replace("'", "''") + "'" }
    "INSERT INTO conversation_summaries (conversation_id, title, last_modified_time, workspace_uris, killed) VALUES ($(& $q $Id), $(& $q $Title), $(& $q $At), $(& $q $Uris), $Killed);"
}

function New-NvAgyCase([string]$Name, $Db, $Wal = $null, $Last = $null, [string]$Transcript = '', [string]$Id = $script:NvAgyId, $In = $script:NvAgyId, [string[]]$Step = @()) {
    [ordered]@{ name = $Name; input = [ordered]@{
            id = $Id; in = $In; db = $(if ($null -eq $Db) { $null } else { , @($script:NvAgyTable; $Db) })
            wal = $(if ($null -eq $Wal) { $null } else { , @($Wal) }); last = $Last; transcript = $Transcript; step = @($Step)
        }
    }
}

Register-NvVector -Name 'agy-info' -About 'What agy''s own files say of an Antigravity chat: Get-ChatqJobInfo and Get-ChatqRowById (src/commands.ps1) over Get-AgySummaries (src/providers.ps1): {id, in, db, wal, last, transcript, step} -> {info: {error, cwd, mode, model}, row: {id, title, titled, group, whenMs} or null}; `step` names the answers Rust leaves to PowerShell' -Cases {
    $uri = '["file:///c:/work/app"]'
    $other = '0b0b1234-0b0b-40b0-80b0-0b0b0b0b0002'
    $ko = -join [char[]](0xD55C, 0xAE00)
    $user = '{"type":"USER_INPUT","content":"<USER_REQUEST>\nhello there\n</USER_REQUEST>"}'
    $model = { param($m) '{"type":"PLANNER_RESPONSE","model":"' + $m + '"}' }
    $last = { param($folder, $id = $script:NvAgyId) '{"' + $folder.Replace('\', '\\') + '":"' + $id + '"}' }

    New-NvAgyCase 'a folder and a title' (New-NvAgyRow $uri)
    New-NvAgyCase 'the id in another case' (New-NvAgyRow $uri) -Id $script:NvAgyId.ToUpperInvariant()
    New-NvAgyCase 'only in the -wal' @() (New-NvAgyRow $uri)
    New-NvAgyCase 'the -wal has a newer title' (New-NvAgyRow $uri) "UPDATE conversation_summaries SET title = 'A newer one';"
    New-NvAgyCase 'one of two chats' @((New-NvAgyRow '["file:///c:/elsewhere"]' 'Other' $other), (New-NvAgyRow $uri))

    # the folder's address
    New-NvAgyCase 'folder: the first of two' (New-NvAgyRow '["file:///c:/one","file:///c:/two"]')
    New-NvAgyCase 'folder: a space and a per cent sign' (New-NvAgyRow '["file:///c:/my%20app/100%25"]')
    New-NvAgyCase 'folder: Korean, escaped' (New-NvAgyRow ('["file:///d:/' + [Uri]::EscapeDataString($ko) + '"]'))
    New-NvAgyCase 'folder: Korean, as it is' (New-NvAgyRow ('["file:///d:/' + $ko + '"]'))
    New-NvAgyCase 'folder: a slash at its end' (New-NvAgyRow '["file:///c:/work/app/"]')
    New-NvAgyCase 'folder: escaped slashes in the JSON' (New-NvAgyRow '["file:\/\/\/c:\/work\/app"]')
    New-NvAgyCase 'folder: a \u escape in the JSON' (New-NvAgyRow '["file:///c:/a\u0026b"]')
    New-NvAgyCase 'folder: a share' (New-NvAgyRow '["file://host/share/app"]')
    New-NvAgyCase 'folder: a drive''s root' (New-NvAgyRow '["file:///c:/"]') -Step 'row'
    New-NvAgyCase 'folder: an address in capitals' (New-NvAgyRow '["FILE:///C:/Work"]')
    New-NvAgyCase 'folder: a per cent sign that escapes nothing' (New-NvAgyRow '["file:///c:/5%zz"]')
    New-NvAgyCase 'folder: an address of another kind' (New-NvAgyRow '["vscode-remote://ssh/home/app"]')
    New-NvAgyCase 'folder: none' (New-NvAgyRow '[]')
    New-NvAgyCase 'folder: null' (New-NvAgyRow 'null')

    # last_conversations.json
    New-NvAgyCase 'last: the folder the db does not give' (New-NvAgyRow '[]') -Last (& $last 'C:\work\last')
    New-NvAgyCase 'last: the db''s own folder comes first' (New-NvAgyRow $uri) -Last (& $last 'C:\work\last')
    New-NvAgyCase 'last: one folder under two cases' (New-NvAgyRow '[]') -Last ('{"C:\\work":"' + $script:NvAgyId + '","c:\\work":"' + $script:NvAgyId + '"}')
    New-NvAgyCase 'last: another chat''s' (New-NvAgyRow '[]') -Last (& $last 'C:\work\last' $other)
    New-NvAgyCase 'last: the id in another case' (New-NvAgyRow '[]') -Last (& $last 'C:\work\last' $script:NvAgyId.ToUpperInvariant())
    New-NvAgyCase 'last: no db at all' $null -Last (& $last 'C:\work\last') -Transcript $user -Step 'row'
    New-NvAgyCase 'last: a chat the db does not hold' (New-NvAgyRow $uri 'Other' $other) -Last (& $last 'C:\work\last') -Transcript $user -Step 'row'
    New-NvAgyCase 'last: no JSON' (New-NvAgyRow '[]') -Last 'not json'

    # the title and the row
    New-NvAgyCase 'title: a plan run''s' (New-NvAgyRow $uri '/plan  Fix it ')
    New-NvAgyCase 'title: /plan in capitals' (New-NvAgyRow $uri '/PLAN Fix it')
    New-NvAgyCase 'title: /planning is a word of its own' (New-NvAgyRow $uri '/planning ahead')
    New-NvAgyCase 'title: Korean' (New-NvAgyRow $uri $ko)
    New-NvAgyCase 'title: white space inside' (New-NvAgyRow $uri "Fix`n the   build")
    New-NvAgyCase 'title: longer than a row''s' (New-NvAgyRow $uri ('long name ' * 9))
    New-NvAgyCase 'title: none, so the first prompt' (New-NvAgyRow $uri '') -Transcript $user -Step 'row'
    New-NvAgyCase 'title: /plan alone is none' (New-NvAgyRow $uri '/plan') -Transcript $user -Step 'row'
    New-NvAgyCase 'row: a chat agy killed' (New-NvAgyRow $uri -Killed 1)
    New-NvAgyCase 'row: a time with an offset' (New-NvAgyRow $uri -At '2026-10-19 18:00:00+09:00')
    New-NvAgyCase 'row: a time with no zone' (New-NvAgyRow $uri -At '2026-10-19 09:00:00')
    New-NvAgyCase 'row: the transcript of another chat' (New-NvAgyRow $uri) -In $other
    New-NvAgyCase 'row: no transcript' (New-NvAgyRow $uri) -In $null

    # the model
    New-NvAgyCase 'model: the last one named' (New-NvAgyRow $uri) -Transcript ((& $model 'gemini-3-pro') + "`n" + (& $model 'gemini-3-flash') + "`n" + $user)
    New-NvAgyCase 'model: spaces round the colon' (New-NvAgyRow $uri) -Transcript '{"model" : "gemini-3-pro"}'
    New-NvAgyCase 'model: an empty one is none' (New-NvAgyRow $uri) -Transcript ((& $model 'gemini-3-pro') + "`n" + (& $model ''))
} -Expect {
    param($In, $Name)
    if (-not ('NvAgySqlite' -as [type])) {
        Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class NvAgySqlite
{
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] file, out IntPtr db, int flags, IntPtr vfs);
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_exec(IntPtr db, byte[] sql, IntPtr cb, IntPtr arg, IntPtr err);
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr db);
    static byte[] Z(string s) { return Encoding.UTF8.GetBytes(s + "\0"); }
    public static IntPtr Open(string path)
    {
        IntPtr db;
        int rc = sqlite3_open_v2(Z(path), out db, 6, IntPtr.Zero);   // read-write, create
        if (rc != 0) throw new InvalidOperationException("sqlite open " + rc);
        return db;
    }
    public static void Exec(IntPtr db, string sql)
    {
        int rc = sqlite3_exec(db, Z(sql), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (rc != 0) throw new InvalidOperationException("sqlite exec " + rc + ": " + sql);
    }
    public static void Close(IntPtr db) { sqlite3_close(db); }
}
'@
    }
    $data = Enter-NvData $Name
    $agyHome = Join-Path $data 'antigravity-cli'
    $null = New-Item -ItemType Directory -Path (Join-Path $agyHome 'cache') -Force
    $db = Join-Path $agyHome 'conversation_summaries.db'
    if ($null -ne $In.db) {
        # a -wal is there only while a connection is: built aside and copied
        # out while it is open, as agy leaves it
        $made = Join-Path $data 'build'
        $null = New-Item -ItemType Directory -Path $made -Force
        $file = Join-Path $made 'conversation_summaries.db'
        $h = [NvAgySqlite]::Open($file)
        try {
            [NvAgySqlite]::Exec($h, 'PRAGMA journal_mode=WAL;')
            foreach ($s in @($In.db)) { [NvAgySqlite]::Exec($h, [string]$s) }
        }
        finally { [NvAgySqlite]::Close($h) }
        $h = [NvAgySqlite]::Open($file)
        try {
            if ($null -ne $In.wal) { foreach ($s in @($In.wal)) { [NvAgySqlite]::Exec($h, [string]$s) } }
            foreach ($f in $file, "$file-wal") { if (Test-Path -LiteralPath $f) { Copy-Item -LiteralPath $f -Destination $agyHome } }
        }
        finally { [NvAgySqlite]::Close($h) }
    }
    if ($null -ne $In.last) { [IO.File]::WriteAllText((Join-Path $agyHome 'cache\last_conversations.json'), [string]$In.last, $script:NvUtf8) }
    $dir = if ($null -ne $In.in) { [string]$In.in } else { [string]$In.id }
    $path = Join-Path $agyHome "brain\$dir\.system_generated\logs\transcript.jsonl"
    if ($null -ne $In.in) {
        $null = New-Item -ItemType Directory -Path (Split-Path $path) -Force
        [IO.File]::WriteAllText($path, [string]$In.transcript, $script:NvUtf8)
    }
    $i = Get-ChatqJobInfo ([pscustomobject]@{ Provider = 'antigravity'; Id = [string]$In.id; Path = $path; Group = '' })
    $r = Get-ChatqRowById ([string]$In.id) 'antigravity' $path ''
    [ordered]@{
        info = [ordered]@{ error = $i.Error; cwd = $i.Cwd; mode = [string]$i.Mode; model = $(if ($i.Model) { [string]$i.Model } else { $null }) }
        # a row Rust leaves has a time or a folder of this run's own
        row  = $(if ('row' -in @($In.step)) { 'step' } elseif ($null -eq $r) { $null } else {
                [ordered]@{ id = [string]$r.Id; title = [string]$r.Title; titled = [string]$r.Titled; group = [string]$r.Group
                    whenMs = [DateTimeOffset]::Parse([string]$r.When, [cultureinfo]::InvariantCulture).ToUnixTimeMilliseconds() }
            })
    }
}
