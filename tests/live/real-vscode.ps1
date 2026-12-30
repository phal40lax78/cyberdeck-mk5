<#
Headless stand-ins for TESTING.md's by-hand steps that need a real VS Code
(its extension host, its windows, its install, its Marketplace package) or the
real overlay exe: S22 (the reload guard), S30 items 4 12 13 14 20, S32
items 1-4, S38 item 1, S45 (a restart cutting a chat off), S60.1-4 (the
overlay exe in the package) and S67.4 (the pruned bin folder), plus the
open-latency watch.

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-vscode.ps1 [-Only reload-guard.1] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-vscode.ps1

What runs, everything in a sandbox under data/live/real-vscode/<scenario>:
  - tests/extension-check.js, the whole Tier 0 file, once per script run
    (data/live/real-vscode/extension-check/out). A scenario names the covering
    checks of the step it stands for; each is printed as TIER0 <id> (not a
    PASS of this script) and a renamed, dropped or red check is a FAIL here.
    The words a person reads are searched for in extension/*.js silently (a
    FAIL when they moved; a source search is never a PASS). Steps with no
    behavioural drive here (ext.1, ext.5, ext.7, ext.8) are TIER0 plus HAND.
  - A node harness (written into the sandbox) is the extension host: it loads
    the real extension/*.js under a stubbed vscode, spawns real node child
    processes as the stand-in claude (parented to it, with sessions/<pid>.json
    and transcripts chatq-cli host-work reads), and calls the real
    _hostWork and _guardReload. Then it exits - the host is really dead.
    The look runs the tool folder's chatq-cli.
  - setup.js's _copyPayload and _pruneBin on a payload with a stand-in x64 exe
    (built once with the Framework64 csc.exe into data/live/real-vscode/_shared)
    that is really running and so really locked; the overlay's missing-exe
    handling by its own functions; the packaged VSIX by a real vsce (offline,
    about 90 s) holding that stand-in exe.
  - Hidden chats: the extension's own ensureListed on a transcript.
Nothing real is run, -Real included: no real VS Code, Claude Code, claude,
code CLI, network, Marketplace or the user's data/. The real call of a step
sits behind Assert-RealGate and prints HAND <id> : run with -Real (<cmd>)
without it; with -Real it is still only named (this wave wires none).
The exit code is the number of FAIL lines.

Stays by hand (HAND lines, per scenario): a real VS Code window and the real
Claude Code extension (tabs, groups, the tab labels it gives, a reload that
really restarts the host, a real out-of-memory crash), a real
Marketplace install and update, three real windows, the real Rust overlay
exe's own window and a real cargo build.
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:VsRun = $null
$script:VsSrc = @{}
$script:VsNode = $null

# --- small helpers -------------------------------------------------------------------

function Get-VsNode {
    if (-not $script:VsNode) {
        $c = Get-Command node -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        $script:VsNode = if ($c) { $c.Source } else { '' }
    }
    return $script:VsNode
}

function Get-VsText([string]$Rel) {
    # a repo file's text, cached; '*' in the name reads every match, joined
    if (-not $script:VsSrc.ContainsKey($Rel)) {
        $full = Join-Path $script:RealRoot $Rel
        $files = @(Get-ChildItem -Path $full -File -EA SilentlyContinue)
        $sbd = New-Object System.Text.StringBuilder
        foreach ($f in $files) { [void]$sbd.AppendLine([System.IO.File]::ReadAllText($f.FullName)) }
        $script:VsSrc[$Rel] = $sbd.ToString()
    }
    return $script:VsSrc[$Rel]
}

function Assert-VsText {
    # every literal is in the named repo files' text
    param([string]$Id, [string]$Label, [string]$Rel, [string[]]$Literals)
    $t = Get-VsText $Rel
    $miss = @($Literals | Where-Object { -not $t.Contains($_) })
    $ok = ($t.Length -gt 0) -and ($miss.Count -eq 0)
    # a source-text search proves nothing about behaviour: silent when found, a FAIL (the words a person reads moved) when not
    if (-not $ok) { Write-RealFail $Id "$Label - missing from ${Rel}: " + ($miss -join ' | ') }
    return $ok
}

function Get-VsExtRun {
    # tests/extension-check.js once per script run: each "ok"/"FAIL" line by its check name
    if ($script:VsRun) { return $script:VsRun }
    $sb = New-RealSandbox 'extension-check' -NoTool
    $node = Get-VsNode
    $lines = New-Object System.Collections.ArrayList
    $exit = -1
    if ($node) {
        $env1 = @{ USERPROFILE = $sb.Home; HOME = $sb.Home; CLAUDE_CONFIG_DIR = $sb.ClaudeHome; CODEX_HOME = $sb.CodexHome; GEMINI_CLI_HOME = (Join-Path $sb.Home 'gemini-cli') }
        $r = Invoke-RealCmd -Sandbox $sb -Name 'extension-check' -File $node -Arguments @((Join-Path (Join-Path $script:RealRoot 'tests') 'extension-check.js')) -TimeoutSec 500 -Env $env1
        $exit = $r.Exit
        foreach ($l in ($r.Out -split "`r?`n")) {
            if ($l -match '^\s{2}(ok|FAIL)\s+(.*)$') { [void]$lines.Add([pscustomobject]@{ Ok = ($Matches[1] -eq 'ok'); Name = $Matches[2] }) }
        }
    }
    $script:VsRun = [pscustomobject]@{ Node = $node; Exit = $exit; Lines = @($lines) }
    return $script:VsRun
}

function Assert-VsChecks {
    # each regex names a Tier 0 check of extension-check.js: at least one line
    # matches it, and every line that does is ok
    param([string]$Id, [string]$Label, [string[]]$Patterns)
    $run = Get-VsExtRun
    if (-not $run.Node) { return (Assert-RealCheck $Id $false 'node is not on PATH') }
    $bad = New-Object System.Collections.ArrayList
    foreach ($p in $Patterns) {
        $m = @($run.Lines | Where-Object { $_.Name -match $p })
        if ($m.Count -eq 0) { [void]$bad.Add("none: $p") }
        elseif (@($m | Where-Object { -not $_.Ok }).Count) { [void]$bad.Add("FAIL: $p") }
    }
    $ok = ($bad.Count -eq 0) -and ($run.Lines.Count -gt 100)
    # covered by Tier 0: printed as TIER0 (not a PASS of this script), a FAIL when a named check is gone or red
    if ($ok) { Write-Host "TIER0 $Id : $Label - $($Patterns.Count) checks of tests/extension-check.js ok (of $($run.Lines.Count))" }
    else { Write-RealFail $Id ("$Label - " + ($bad -join ' ; ') + " (extension-check exit $($run.Exit), $($run.Lines.Count) lines)") }
    return $ok
}

function Get-VsResult($Run) {
    # the RESULT {json} line a child printed
    foreach ($l in ($Run.Out -split "`r?`n")) {
        if ($l.StartsWith('RESULT ')) { return ($l.Substring(7) | ConvertFrom-Json) }
    }
    return $null
}

function New-VsSandbox([string]$Name) {
    $sb = New-RealSandbox $Name
    Use-RealStubs $sb
    return $sb
}

function Out-VsHand([string]$Id, [string]$Text) { Write-RealHand $Id $Text }

function Skip-VsReal([string]$Id, [string]$Cmd, [string]$Why) {
    # the real call of a step: gated, and never made by this wave
    if (Assert-RealGate $Id $Cmd) { Write-RealHand $Id "the real call ($Cmd) is not wired in this wave - $Why" }
}

function Get-VsSayFile([string]$Path) { if (Test-Path -LiteralPath $Path) { return [System.IO.File]::ReadAllText($Path) } else { return '' } }

# --- the extension host: a node harness that is the host --------------------------------------
# It loads the real extension/*.js under a stubbed vscode, spawns real node
# children as the stand-in claude (its children, so the parent chain the
# PowerShell side walks is real), writes the registry and transcripts the way
# Claude Code does, and calls the real _hostWork (a real PowerShell through the
# tool folder's loader) and _guardReload. 'cut' mode then kills its children
# and exits: the host is really dead.

$script:VsHostJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const cp = require('child_process');
const crypto = require('crypto');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const cfg = { 'chatManager.folder': arg.tool };
const logged = [];
const warns = [];
let answer = null;
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const selfManifest = require(path.join(arg.repo, 'extension', 'package.json'));
const selfId = selfManifest.publisher + '.' + selfManifest.name;
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: arg.cwd } }]
    },
    window: {
        createOutputChannel: () => ({ appendLine: (l) => logged.push(String(l).replace(/^\S+\s+/, '')), show() { } }),
        state: { focused: true },
        showWarningMessage: (m, ...b) => { warns.push({ m, b }); return answer === null ? new Promise(() => { }) : Promise.resolve(answer); },
        showInformationMessage: () => new Promise(() => { })
    },
    commands: {},
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: (id) => (String(id).toLowerCase() === selfId.toLowerCase() ? { id: selfId } : undefined) },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(arg.repo, 'extension', 'extension.js'));
const safe = require(path.join(arg.repo, 'extension', 'safe-restart.js'));
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const sessions = path.join(arg.claudeHome, 'sessions');
fs.mkdirSync(sessions, { recursive: true });
const kids = [];
const rec = (c, type, message, extra) => JSON.stringify(Object.assign({
    parentUuid: null, isSidechain: false, type, uuid: crypto.randomUUID(), timestamp: new Date().toISOString(),
    cwd: c.cwd, sessionId: c.id, entrypoint: 'claude-vscode', message
}, extra || {})) + '\n';
function start(c) {
    const ch = cp.spawn(process.execPath, ['-e', 'setTimeout(function(){},600000)'], { stdio: 'ignore', windowsHide: true });
    kids.push(ch);
    c.pid = ch.pid;
    fs.writeFileSync(path.join(sessions, c.pid + '.json'), JSON.stringify({
        pid: c.pid, sessionId: c.id, cwd: c.cwd, status: c.status, kind: 'interactive', entrypoint: 'claude-vscode', startedAt: Date.now(), updatedAt: Date.now()
    }));
}
function work(c) {
    if (c.kind === 'tooluse') {
        fs.appendFileSync(c.file, rec(c, 'assistant', { role: 'assistant', content: [{ type: 'tool_use', id: 'toolu_x', name: 'Bash', input: { command: 'make' } }], stop_reason: 'tool_use' }));
    }
    if (c.kind === 'workflow') {
        fs.appendFileSync(c.file, rec(c, 'user', { role: 'user', content: [{ type: 'tool_result', tool_use_id: 'toolu_wf', content: 'launched' }] },
            { toolUseResult: { status: 'async_launched', taskId: 'wvs0001', taskType: 'local_workflow', workflowName: 'nightly-review' } }) +
            rec(c, 'assistant', { role: 'assistant', content: [{ type: 'text', text: 'started it' }], stop_reason: 'end_turn' }));
    }
}
function parentOf(pid) {
    const o = cp.execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
        "(Get-CimInstance Win32_Process -Filter 'ProcessId=" + pid + "').ParentProcessId"], { encoding: 'utf8' });
    return parseInt(String(o).trim(), 10);
}
const killAll = () => { for (const k of kids) { try { k.kill(); } catch (e) { } } };
(async () => {
    const out = { mode: arg.mode, pid: process.pid, reloads: 0 };
    try {
        safe.timing.look = 90000;
        ext._reloadWindow = async () => { out.reloads++; };
        out.hostStart = safe._hostStart();
        const chats = arg.chats;
        for (const c of chats) start(c);
        await sleep(600);
        for (const c of chats) work(c);
        await sleep(300);
        const look = await safe._hostWork(process.pid);
        out.look = look;
        out.pids = chats.map(c => c.pid);
        if (arg.mode === 'host') out.parents = chats.map(c => parentOf(c.pid));
        if (arg.mode === 'guard') {
            out.r1 = await safe._guardReload(false, null, null, true);
            out.warn1 = warns.length ? { m: warns[0].m, b: warns[0].b } : null;
            out.reloadsAfterAsk = out.reloads;
            answer = 'Reload anyway';
            warns.length = 0;
            out.r2 = await safe._guardReload(true, null, null, true);
            await sleep(100);
            out.reloadsAfterGo = out.reloads;
            out.warn2 = warns.length ? { m: warns[0].m, b: warns[0].b } : null;
            killAll();
            await sleep(700);
            warns.length = 0;
            out.r3 = await safe._guardReload(false, null, null, true);
            out.reloadsAtEnd = out.reloads;
            out.warnsAtEnd = warns.length;
        }
        if (arg.mode === 'cut') { killAll(); await sleep(500); }
        out.log = logged.slice(-12);
    } catch (e) { out.error = String(e && e.stack || e); }
    finally { killAll(); }
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function Invoke-VsHost {
    # the node harness above for a sandbox: -Chats is a list of @{ Chat (New-RealChat's);
    # Status (idle|busy|waiting); Kind (none|tooluse|workflow) }. Returns the harness's
    # RESULT (and .Run, what Invoke-RealCmd gave)
    param($Sandbox, [string]$Mode, [object[]]$Chats)
    $node = Get-VsNode
    if (-not $node) { throw 'node is not on PATH' }
    $js = Join-Path $Sandbox.Out 'host.js'
    [System.IO.File]::WriteAllText($js, $script:VsHostJs, $script:RealUtf8)
    $a = [ordered]@{
        repo = $script:RealRoot; mode = $Mode; tool = $Sandbox.Tool; claudeHome = $Sandbox.ClaudeHome; cwd = (Join-Path $Sandbox.Work 'projA')
        chats = @(foreach ($c in $Chats) { [ordered]@{ id = $c.Chat.Id; cwd = $c.Chat.Cwd; file = $c.Chat.Path; status = $c.Status; kind = $c.Kind } })
    }
    $af = Join-Path $Sandbox.Out 'host-arg.json'
    [System.IO.File]::WriteAllText($af, ($a | ConvertTo-Json -Depth 5), $script:RealUtf8)
    $env1 = @{ USERPROFILE = $Sandbox.Home; HOME = $Sandbox.Home; CLAUDE_CONFIG_DIR = $Sandbox.ClaudeHome; CODEX_HOME = $Sandbox.CodexHome; GEMINI_CLI_HOME = (Join-Path $Sandbox.Home 'gemini-cli') }
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name 'host' -File $node -Arguments @($js, $af) -TimeoutSec 240 -Env $env1
    $res = Get-VsResult $r
    if ($res) { Add-Member -InputObject $res -NotePropertyName Run -NotePropertyValue $r -Force }
    return $res
}

# --- a stand-in for chatq-overlay.exe, and setup.js's copy and prune on it ------------------------
# The exe is a real x64 program (built once with the Framework64 csc.exe): it
# says its version, or - with --hold - stays running, so Windows really locks it.

function Get-VsLoaderVersion {
    $t = Get-VsText 'Chat-Session-Agent-Mk5.ps1'
    if ($t -match "(?m)^\`$script:ChatVersion = '(\d+\.\d+\.\d+)'") { return $Matches[1] }
    return '0.0.0'
}

function Get-VsStandin([string]$Version) {
    # the stand-in exe for a version, compiled on first use into _shared (not wiped by a sandbox)
    $dir = Join-Path (Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'live') 'real-vscode') '_shared'
    $null = New-Item -ItemType Directory -Path $dir -Force
    $exe = Join-Path $dir "standin-$Version.exe"
    if (Test-Path -LiteralPath $exe) { return $exe }
    $csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    if (-not (Test-Path -LiteralPath $csc)) { return $null }
    $src = @"
using System;
using System.Threading;
public class P {
    public static int Main(string[] a) {
        if (a.Length > 0 && a[0] == "--version") { Console.WriteLine("chatq-overlay $Version"); return 0; }
        if (a.Length > 0 && a[0] == "--hold") { Thread.Sleep(600000); return 0; }
        return 3;
    }
}
"@
    $cs = Join-Path $dir "standin-$Version.cs"
    [System.IO.File]::WriteAllText($cs, $src, [System.Text.Encoding]::ASCII)
    $null = & $csc /nologo /platform:x64 /target:exe "/out:$exe" $cs 2>&1
    if (Test-Path -LiteralPath $exe) { return $exe }
    return $null
}

function New-VsPayload {
    # what build.js stages in the VSIX's extension/payload: bin/<v>/<triple>/ (the exe and the
    # notices), src/*.ps1 and the loader at <v>
    param([string]$Root, [string]$Version, [string]$Exe)
    $triple = Join-Path (Join-Path (Join-Path $Root 'bin') $Version) 'x86_64-pc-windows-msvc'
    $null = New-Item -ItemType Directory -Path $triple -Force
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $triple 'chatq-overlay.exe')
    [System.IO.File]::WriteAllText((Join-Path $triple 'THIRD-PARTY-NOTICES.html'), '<html>notices</html>')
    $null = New-Item -ItemType Directory -Path (Join-Path $Root 'src') -Force
    foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'src') -Filter *.ps1 -File)) { Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $Root 'src') }
    $loader = [System.IO.File]::ReadAllText((Join-Path $script:RealRoot 'Chat-Session-Agent-Mk5.ps1'))
    $loader = $loader -replace "(?m)^\`$script:ChatVersion = '\d+\.\d+\.\d+'", ('$script:ChatVersion = ''' + $Version + '''')
    [System.IO.File]::WriteAllText((Join-Path $Root 'Chat-Session-Agent-Mk5.ps1'), $loader)
}

$script:VsSetupJs = @'
'use strict';
const path = require('path');
const fs = require('fs');
const cp = require('child_process');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const setup = require(path.join(arg.repo, 'extension', 'setup.js'));
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const T = 'x86_64-pc-windows-msvc';
const exists = (p) => fs.existsSync(p);
function put(folder, ver) {
    const d = path.join(folder, 'bin', ver, T);
    fs.mkdirSync(d, { recursive: true });
    fs.copyFileSync(arg.oldExe, path.join(d, 'chatq-overlay.exe'));
    fs.writeFileSync(path.join(d, 'THIRD-PARTY-NOTICES.html'), '<html>old</html>');
}
function trace(folder, logs) {
    const order = [];
    // every file lands through put(): written beside its target as <name>.new, then renamed over it
    const real = fs.copyFileSync;
    fs.copyFileSync = (from, to, ...rest) => {
        if (String(to).startsWith(folder) && String(to).endsWith('.new')) order.push(path.relative(folder, String(to).slice(0, -4)).replace(/\\/g, '/'));
        return real.call(fs, from, to, ...rest);
    };
    return { order, done: () => { fs.copyFileSync = real; } };
}
(async () => {
    const out = { error: null };
    let holder = null;
    try {
        // a clean folder: what is written, in what order
        const fresh = path.join(arg.root, 'fresh');
        fs.mkdirSync(fresh, { recursive: true });
        const flog = [];
        const ft = trace(fresh, flog);
        setup._copyPayload(arg.payload, fresh, (l) => flog.push(l), 'win32');
        ft.done();
        // bin/current/, the copy a shortcut names, follows the loader: it goes by the loader's version
        const main = ft.order.filter(p => !p.startsWith('bin/current/'));
        const bins = main.filter(p => p.startsWith('bin/'));
        const srcs = ft.order.filter(p => p.startsWith('src/'));
        const iBinLast = ft.order.lastIndexOf(bins[bins.length - 1]);
        const iSrcFirst = ft.order.indexOf(srcs[0]);
        const iSrcLast = ft.order.lastIndexOf(srcs[srcs.length - 1]);
        const iLoader = ft.order.indexOf('Chat-Session-Agent-Mk5.ps1');
        out.fresh = { n: ft.order.length, bins, srcCount: srcs.length, binBeforeSrc: iBinLast < iSrcFirst, srcBeforeLoader: iSrcLast < iLoader, loaderLast: iLoader === main.length - 1,
            exe: exists(path.join(fresh, 'bin', arg.newVer, T, 'chatq-overlay.exe')), notices: exists(path.join(fresh, 'bin', arg.newVer, T, 'THIRD-PARTY-NOTICES.html')),
            loaderVer: setup._readVersion(fs.readFileSync(path.join(fresh, 'Chat-Session-Agent-Mk5.ps1'), 'latin1')), log: flog };
        // an update over a running panel: bin/<old> has its exe running
        const upd = path.join(arg.root, 'update');
        fs.mkdirSync(upd, { recursive: true });
        put(upd, arg.oldVer);
        put(upd, '0.9.9');
        fs.mkdirSync(path.join(upd, 'bin', 'mybuild'), { recursive: true });
        fs.writeFileSync(path.join(upd, 'bin', 'mybuild', 'note.txt'), 'mine');
        holder = cp.spawn(path.join(upd, 'bin', arg.oldVer, T, 'chatq-overlay.exe'), ['--hold'], { stdio: 'ignore', windowsHide: true });
        await sleep(600);
        const ulog = [];
        setup._copyPayload(arg.payload, upd, (l) => ulog.push(l), 'win32');
        out.update = { log: ulog, oldKept: exists(path.join(upd, 'bin', arg.oldVer, T, 'chatq-overlay.exe')), oldPrune: exists(path.join(upd, 'bin', arg.oldVer + '.prune')),
            idleGone: !exists(path.join(upd, 'bin', '0.9.9')), mine: exists(path.join(upd, 'bin', 'mybuild', 'note.txt')),
            newExe: exists(path.join(upd, 'bin', arg.newVer, T, 'chatq-overlay.exe')), loaderVer: setup._readVersion(fs.readFileSync(path.join(upd, 'Chat-Session-Agent-Mk5.ps1'), 'latin1')) };
        // the overlay has moved on: the next update takes it
        holder.kill();
        await new Promise(r => holder.on('exit', r));
        holder = null;
        await sleep(300);
        const nlog = [];
        setup._copyPayload(arg.payload, upd, (l) => nlog.push(l), 'win32');
        out.next = { log: nlog, oldGone: !exists(path.join(upd, 'bin', arg.oldVer)), newExe: exists(path.join(upd, 'bin', arg.newVer, T, 'chatq-overlay.exe')) };
        // off Windows: no exe copied, nothing pruned
        const mac = path.join(arg.root, 'mac');
        fs.mkdirSync(mac, { recursive: true });
        put(mac, arg.oldVer);
        const mlog = [];
        setup._copyPayload(arg.payload, mac, (l) => mlog.push(l), 'darwin');
        out.mac = { noNew: !exists(path.join(mac, 'bin', arg.newVer)), oldKept: exists(path.join(mac, 'bin', arg.oldVer)), loader: exists(path.join(mac, 'Chat-Session-Agent-Mk5.ps1')), log: mlog };
    } catch (e) { out.error = String(e && e.stack || e); }
    finally { if (holder) { try { holder.kill(); } catch (e) { } } }
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function Invoke-VsSetup {
    # setup.js's _copyPayload on a payload with the stand-in exe, in a sandbox; returns the RESULT
    param($Sandbox)
    $node = Get-VsNode
    if (-not $node) { throw 'node is not on PATH' }
    $new = Get-VsLoaderVersion
    $exe = Get-VsStandin $new
    if (-not $exe) { throw 'no csc.exe to build the stand-in exe' }
    $parts = $new -split '\.'
    $old = "$($parts[0]).$($parts[1]).$([Math]::Max(0, [int]$parts[2] - 1))"
    if ($old -eq $new) { $old = '0.0.1' }
    $oldExe = Get-VsStandin $old
    $payload = Join-Path $Sandbox.Root 'payload'
    New-VsPayload $payload $new $exe
    $js = Join-Path $Sandbox.Out 'setup-run.js'
    [System.IO.File]::WriteAllText($js, $script:VsSetupJs, $script:RealUtf8)
    $a = [ordered]@{ repo = $script:RealRoot; root = (Join-Path $Sandbox.Root 'folders'); payload = $payload; oldVer = $old; newVer = $new; oldExe = $oldExe }
    $af = Join-Path $Sandbox.Out 'setup-arg.json'
    [System.IO.File]::WriteAllText($af, ($a | ConvertTo-Json), $script:RealUtf8)
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name 'setup-run' -File $node -Arguments @($js, $af) -TimeoutSec 120
    $res = Get-VsResult $r
    if ($res) { Add-Member -InputObject $res -NotePropertyName Versions -NotePropertyValue @($old, $new) -Force }
    return $res
}

$S = [ordered]@{}

# --- S30.4  a stale editor tab ----------------------------------------------------------

$S['ext.1'] = @{ What = 'S30.4: Show it closes a stale tab and opens it again, and no other tab'; Run = {
        $id = 'ext.1'
        [void](Assert-VsChecks $id 'a stale tab is closed and opened again, with the chat''s title or its shortened label' @(
                '^a stale tab brought forward, with the chat''s title - closed and opened again',
                '^a stale tab whose label the Claude extension shortened - closed and opened again',
                '^group: a stale tab closed and opened again',
                '^label shared: a stale tab of that label is never closed'))
        [void](Assert-VsText $id 'the viewType/label the log reads' 'extension\extension.js' @('claude-vscode.editor.open', 'isClaudeTab'))
        Out-VsHand $id 'a real stale tab of a real Claude Code, and the viewType and label the output channel logs for it'
    } }

# --- S30.12  the host pid -------------------------------------------------------------------

# (written below with the host harness)

# --- S30.13  later versions of Claude Code ------------------------------------------------

$S['ext.5'] = @{ What = 'S30.13: editor.open pinned to a tab, primaryEditor.open for old or refused, a failed command logged'; Run = {
        $id = 'ext.5'
        [void](Assert-VsChecks $id 'the open command by the Claude extension''s version, and a refusal' @(
                '^editor\.open refused: primaryEditor\.open with the chat id alone',
                '^a Claude extension before 2\.1\.281, or of no version: primaryEditor\.open',
                '^the column, as primaryEditor\.open picks it',
                '^an open: a new tab, by editor\.open pinned to a tab'))
        [void](Assert-VsText $id 'the two command names and the log line of the fallback' 'extension\extension.js' @(
                "const OPEN = 'claude-vscode.editor.open'", "const OPEN_FULL = 'claude-vscode.primaryEditor.open'", 'that tab has no header'))
        Out-VsHand $id 'a real Claude Code 2.1.282 or later: that primaryEditor.open still exists and takes a session id'
    } }

# --- S30.20  the chip after a Show it not taken ----------------------------------------------

$S['ext.7'] = @{ What = 'S30.20: the chip after a Show it not taken - closed and opened again, said in the log'; Run = {
        $id = 'ext.7'
        [void](Assert-VsChecks $id 'a Show it not taken, then the chip' @(
                '^Show it offered and not taken, then the chip: its tab closed',
                '^then the next open only brings the tab forward',
                '^a Show it not taken: the chip finding no process, or one working, opens as ever',
                '^a Show it not taken, the chip''s check then finding the chat working, or failing'))
        [void](Assert-VsText $id 'the line the person reads in Show log' 'extension\extension.js' @('its run\''s Show it was not taken here - shown its way'))
        Out-VsHand $id 'the real tab closing and opening again with the run''s turn in it, and a real chatrm within 2 s of a run''s end offering both'
    } }

# --- S32  the Marketplace extension ----------------------------------------------------

$S['ext.8'] = @{ What = 'S32.1: a clean install - the scripts copied, the profile question, the policy question'; Run = {
        $id = 'ext.8'
        [void](Assert-VsChecks $id 'a clean folder gets the scripts, then the profile step' @(
                '^setUp: an empty folder gets the scripts, then the profile step',
                '^setup: the policies a profile line cannot run under',
                '^setup: asked only where a PowerShell lacks the line'))
        Out-VsHand $id 'a real Marketplace install in Windows Sandbox or a spare user: ~/Tools/Chat-Session-Agent-Mk5, the profile question, and chat in a new terminal'
    } }

# --- S22  the reload guard, with a chat of this window really working --------------------------

$S['reload-guard.1'] = @{ What = 'S22: a chat of this window working (background only) - a reload says which and waits; Reload anyway reloads'; Run = {
        $id = 'reload-guard.1'
        $sb = New-VsSandbox 'reload-guard'
        $b = New-RealChat $sb -Id '11111111-1111-4111-8111-111111111111' -Title 'Workflow chat'
        $res = Invoke-VsHost $sb 'guard' @(@{ Chat = $b; Status = 'idle'; Kind = 'workflow' })
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the host harness gave no result: $(if ($res) { $res.error })"); return }
        $w = @($res.look.chats)
        [void](Assert-RealCheck $id ($w.Count -eq 1 -and $w[0].why -eq 'background' -and $res.look.known -eq $true -and $res.look.hostPid -eq $res.pid -and @($w[0].pids) -contains $res.pids[0]) "the real _hostWork through the tool folder's loader names the idle chat with a workflow out as background, for this host: $($w | ConvertTo-Json -Compress)")
        $noteFile = Join-Path (Join-Path $sb.Data 'host-work') "$($res.pid).json"
        [void](Assert-RealCheck $id (-not (Test-Path -LiteralPath $noteFile)) "the last look found nothing working, which removes the host's note (data/host-work/<host pid>.json); the look before it left one - host-restart.1 reads it")
        [void](Assert-RealCheck $id ($res.r1 -eq 'asked' -and $res.reloadsAfterAsk -eq 0 -and $res.warn1 -and $res.warn1.m -match 'would stop the chat working here' -and $res.warn1.m -match 'background work running' -and (@($res.warn1.b) -join ',') -eq 'Reload anyway,Not now') "a plain Reload while it works is asked again, not reloaded, naming the chat's work: $(if ($res.warn1) { $res.warn1.m })")
        [void](Assert-RealCheck $id ($res.r2 -eq 'asked' -and $res.reloadsAfterGo -eq 1) "by itself (auto) it asks too, and Reload anyway then reloads once (reloads $($res.reloadsAfterGo))")
        [void](Assert-RealCheck $id ($res.r3 -eq 'reloaded' -and $res.reloadsAtEnd -eq 2 -and $res.warnsAtEnd -eq 0) "its process gone, nothing works here: reloaded at once, no question ($($res.r3))")
        [void](Assert-VsChecks $id 'the reload guard of Tier 0' @(
                '^reload guard: by itself, a chat of this window working - background only',
                '^reload guard: Reload anyway within a minute of its warning reloads',
                '^reload guard: autoReload after a delete, a chat of this window running a workflow',
                '^reload guard: a plain Reload clicked while a chat here works - asked again'))
        Out-VsHand $id 'a real window reloading under a real Claude Code chat working in it (what its status bar and the notification bell show)'
    } }

# --- S30.12  the host pid -----------------------------------------------------------------

$S['ext.4'] = @{ What = 'S30.12: the extension host pid equals the parent pid of the chat''s process, which is what hostPids names'; Run = {
        $id = 'ext.4'
        $sb = New-VsSandbox 'ext4'
        $a = New-RealChat $sb -Id '22222222-2222-4222-8222-222222222222' -Title 'Host pid chat'
        $res = Invoke-VsHost $sb 'host' @(@{ Chat = $a; Status = 'busy'; Kind = 'tooluse' })
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the host harness gave no result: $(if ($res) { $res.error })"); return }
        $w = @($res.look.chats)
        [void](Assert-RealCheck $id (@($res.parents)[0] -eq $res.pid) "the stand-in claude's parent pid, asked of Windows (CIM), is this host's process.pid: $(@($res.parents)[0]) / $($res.pid)")
        [void](Assert-RealCheck $id ($w.Count -eq 1 -and $res.look.hostPid -eq $res.pid -and @($w[0].pids) -contains $res.pids[0] -and $w[0].why -eq 'turn') "chatq-cli host-work, walking the real parent chain, finds the chat under that host pid: $($w | ConvertTo-Json -Compress)")
        [void](Assert-VsText $id 'the log line the person compares, and the pid the look is asked for' 'extension\extension.js' @("log('activated in extension host ' + process.pid)"))
        [void](Assert-VsText $id 'the look is asked for this process' 'extension\safe-restart.js' @('_hostWork(process.pid)'))
        [void](Assert-VsChecks $id 'the window whose host held the chat, wherever its folder' @(
                '^target: the window whose extension host held the chat, wherever its folder',
                '^proc: a panel''s window by its parent - this extension host is here'))
        Out-VsHand $id 'the real "activated in extension host <pid>" in Chat Manager: Show log against a real claude.exe''s parent in Task Manager'
    } }

# --- S45.1-5  a reload stops the chats - the note it leaves ---------------------------------

$S['host-restart.1'] = @{ What = 'S45: a window that goes down under working chats - the look before it finds both at work and leaves its note'; Run = {
        $id = 'host-restart.1'
        $sb = New-VsSandbox 'host-restart'
        $a = New-RealChat $sb -Id '33333333-3333-4333-8333-333333333333' -Title 'Cut off mid-turn'
        $b = New-RealChat $sb -Id '44444444-4444-4444-8444-444444444444' -Title 'Workflow out'
        $res = Invoke-VsHost $sb 'cut' @(@{ Chat = $a; Status = 'busy'; Kind = 'tooluse' }, @{ Chat = $b; Status = 'idle'; Kind = 'workflow' })
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the host harness gave no result: $(if ($res) { $res.error })"); return }
        $whys = (@($res.look.chats) | Sort-Object sessionId | ForEach-Object { $_.why }) -join ','
        [void](Assert-RealCheck $id ($whys -eq 'turn,background') "the look before the window went found both at work: $whys")
        $alive = Get-Process -Id $res.pid -EA SilentlyContinue
        [void](Assert-RealCheck $id (-not $alive) "the host process ($($res.pid)) is really gone, and its stand-in claudes with it")
        [void](Assert-RealCheck $id (Test-Path -LiteralPath (Join-Path (Join-Path $sb.Data 'host-work') "$($res.pid).json")) 'the note of what worked there is left (data/host-work/<host pid>.json), for the overlay to offer')
        Skip-VsReal $id 'Developer: Reload Window in a VS Code of its own under a real working chat' 'a real window'
        Out-VsHand $id 'the overlay''s cut-off ask and Continue after a real reload, and after a real out-of-memory (the tray''s VS Code restarts - Continue, the memory warning, the ask''s first words)'
    } }

# --- S60.1-4, S67.4  the VSIX with the native panel ----------------------------------

$S['vsix.1'] = @{ What = 'S60.1: vsce packs the exe, its notices, the loader and the scripts into the VSIX (a stand-in exe, offline)'; Run = {
        $id = 'vsix.1'
        $sb = New-VsSandbox 'vsix-pack'
        $ver = Get-VsLoaderVersion
        $exe = Get-VsStandin $ver
        $vsce = @('vsce.cmd', 'vsce') | ForEach-Object { Get-Command $_ -CommandType Application -EA SilentlyContinue } | Select-Object -First 1
        if (-not $exe -or -not $vsce) { Write-RealHand $id "no csc.exe ($([bool]$exe)) or no vsce on PATH ($([bool]$vsce)) - the package is not built here"; return }
        $st = Join-Path $sb.Root 'stage'
        $null = New-Item -ItemType Directory -Path $st -Force
        foreach ($f in 'Chat-Session-Agent-Mk5.ps1', 'LICENSE', 'CHANGELOG.md') { Copy-Item -LiteralPath (Join-Path $script:RealRoot $f) -Destination $st }
        Copy-Item -LiteralPath (Join-Path $script:RealRoot 'src') -Destination $st -Recurse
        $null = New-Item -ItemType Directory -Path (Join-Path $st 'extension') -Force
        foreach ($i in @(Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'extension') -Force | Where-Object { $_.Name -notin 'payload', 'node_modules' -and $_.Extension -ne '.vsix' })) {
            Copy-Item -LiteralPath $i.FullName -Destination (Join-Path $st 'extension') -Recurse
        }
        $x = Join-Path $sb.Root 'exe'
        $null = New-Item -ItemType Directory -Path $x -Force
        Copy-Item -LiteralPath $exe -Destination (Join-Path $x 'chatq-overlay.exe')
        [System.IO.File]::WriteAllText((Join-Path $x 'THIRD-PARTY-NOTICES.html'), '<html>notices</html>')
        $vsix = Join-Path $sb.Root 'out.vsix'
        $cmdf = Join-Path $sb.Out 'pack.cmd'
        [System.IO.File]::WriteAllText($cmdf, "@echo off`r`ncd /d `"$st\extension`"`r`ncall `"$($vsce.Source)`" package --out `"$vsix`"`r`n", [System.Text.Encoding]::ASCII)
        $r = Invoke-RealCmd -Sandbox $sb -Name 'pack' -File (Join-Path $env:SystemRoot 'System32\cmd.exe') -Arguments @('/d', '/c', $cmdf) -TimeoutSec 420 -Env @{ CHATQ_OVERLAY_EXE = (Join-Path $x 'chatq-overlay.exe'); CHATQ_REQUIRE_BIN = '1'; CHATQ_NO_CHATQD = '1' }
        [void](Assert-RealCheck $id ($r.Exit -eq 0 -and (Test-Path -LiteralPath $vsix)) "vsce package ran offline in $([int]($r.Ms / 1000)) s, exit $($r.Exit)$(if ($r.Exit -ne 0) { ': ' + (($r.Out + $r.Err) -replace '\s+', ' ') })")
        if (-not (Test-Path -LiteralPath $vsix)) { return }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $z = [System.IO.Compression.ZipFile]::OpenRead($vsix)
        try {
            $names = @($z.Entries | ForEach-Object { $_.FullName })
            $want = @("extension/payload/bin/$ver/x86_64-pc-windows-msvc/chatq-overlay.exe", "extension/payload/bin/$ver/x86_64-pc-windows-msvc/THIRD-PARTY-NOTICES.html", 'extension/payload/Chat-Session-Agent-Mk5.ps1', 'extension/package.json')
            $miss = @($want | Where-Object { $_ -notin $names })
            [void](Assert-RealCheck $id ($miss.Count -eq 0) "the VSIX holds the exe, its notices, the loader and the manifest$(if ($miss.Count) { ' - missing: ' + ($miss -join ', ') })")
            $srcN = @($names | Where-Object { $_ -like 'extension/payload/src/*.ps1' }).Count
            $srcWant = @(Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'src') -Filter *.ps1 -File).Count
            [void](Assert-RealCheck $id ($srcN -eq $srcWant) "every script of src/ is in payload/src ($srcN of $srcWant)")
            [void](Assert-RealCheck $id (@($names | Where-Object { $_ -match '(^|/)data/' }).Count -eq 0) 'no data/ folder is packed')
            $ex = Join-Path $sb.Root 'unzipped'
            $null = New-Item -ItemType Directory -Path $ex -Force
            $e = $z.GetEntry($want[0])
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $ex 'chatq-overlay.exe'), $true)
            $ver2 = Invoke-RealCmd -Sandbox $sb -Name 'exe-version' -File (Join-Path $ex 'chatq-overlay.exe') -Arguments @('--version') -TimeoutSec 20
            [void](Assert-RealCheck $id ($ver2.Out.Trim() -eq "chatq-overlay $ver") "the packed exe --version says the loader's version: $($ver2.Out.Trim())")
        }
        finally { $z.Dispose() }
        Skip-VsReal $id 'cargo build --release --locked ... ; cargo about generate ... ; npx @vscode/vsce@3 package' 'a real compile; cargo about is not installed here'
        Out-VsHand $id 'the real Rust overlay exe from cargo, its real cargo-about notices, and chatq-overlay.exe --version from it'
    } }

$S['vsix.2'] = @{ What = 'S60.2: a first install writes the exe and its notices before src/ and the loader, then the loader last'; Run = {
        $id = 'vsix.2'
        $sb = New-VsSandbox 'vsix-first'
        $res = Invoke-VsSetup $sb
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the setup harness gave no result: $(if ($res) { $res.error })"); return }
        $f = $res.fresh
        $new = $res.Versions[1]
        $srcWant = @(Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'src') -Filter *.ps1 -File).Count
        [void](Assert-RealCheck $id ($f.exe -eq $true -and $f.notices -eq $true -and (@($f.bins) -contains "bin/$new/x86_64-pc-windows-msvc/chatq-overlay.exe") -and $f.loaderVer -eq $new) "bin/${new} holds the exe and the notices, the loader says $($f.loaderVer)")
        [void](Assert-RealCheck $id ($f.binBeforeSrc -eq $true -and $f.srcBeforeLoader -eq $true -and $f.loaderLast -eq $true -and $f.srcCount -eq $srcWant) "the writes' call trace (every fs.copyFileSync): bin first, then src/ ($($f.srcCount)), the loader last of $($f.n)")
        [void](Assert-VsChecks $id 'the order and landing places of Tier 0' @('^bin: the exe and its notices are put before src/ and the loader, and land where the tool looks', '^setUp: an empty folder gets the scripts, then the profile step'))
        Skip-VsReal $id 'code --user-data-dir S/ud --extensions-dir S/ext --install-extension <vsix>' 'a real VS Code'
        Out-VsHand $id 'the real VS Code install of the VSIX into a scratch profile, the overlay starting native on the exe (overlay.log) and nothing said about the switch'
    } }

$S['vsix.3'] = @{ What = 'S60.3: an update over a running panel copies the new bin first and keeps the running exe''s folder, never renamed'; Run = {
        $id = 'vsix.3'
        $sb = New-VsSandbox 'vsix-update'
        $res = Invoke-VsSetup $sb
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the setup harness gave no result: $(if ($res) { $res.error })"); return }
        $u = $res.update
        $old = $res.Versions[0]
        $new = $res.Versions[1]
        $log = @($u.log) -join ' | '
        [void](Assert-RealCheck $id ($u.newExe -eq $true -and $u.loaderVer -eq $new) "the new bin/${new} landed and the loader moved to it")
        [void](Assert-RealCheck $id ($u.oldKept -eq $true -and $u.oldPrune -eq $false -and ($log -match [regex]::Escape("setup: kept bin\$old, in use: ") + '.*chatq-overlay\.exe')) "bin/${old}, whose exe really runs (the stand-in, held open), is untouched under its own name, no .prune, and said: $log")
        [void](Assert-RealCheck $id ($u.idleGone -eq $true -and $log -match [regex]::Escape('setup: removed bin\0.9.9') -and $u.mine -eq $true) 'a version folder with nothing running is removed; a build of one''s own (bin/mybuild) stays')
        $m = $res.mac
        [void](Assert-RealCheck $id ($m.noNew -eq $true -and $m.oldKept -eq $true -and $m.loader -eq $true) 'off Windows no exe is copied and nothing in bin/ is pruned; the scripts still land')
        [void](Assert-VsChecks $id 'the prune of Tier 0' @('^bin: other versions'' folders pruned; one whose exe runs kept whole and never renamed, and said', '^bin: an exe that cannot be written is logged and left', '^bin: a package with no Mac part copies no exe'))
        Out-VsHand $id 'the real Rust panel running from bin/<v>, restarted onto bin/<v2> by the overlay after a real reload'
    } }

$S['vsix.5'] = @{ What = 'S67.4: a running exe''s bin folder is kept and said; the next deploy removes it once the exe has moved on'; Run = {
        $id = 'vsix.5'
        $sb = New-VsSandbox 'vsix-prune'
        $res = Invoke-VsSetup $sb
        if (-not $res -or $res.error) { [void](Assert-RealCheck $id $false "the setup harness gave no result: $(if ($res) { $res.error })"); return }
        $old = $res.Versions[0]
        $n = $res.next
        [void](Assert-RealCheck $id ([bool](@($res.update.log) -match [regex]::Escape("setup: kept bin\${old}, in use: "))) 'with the exe running: kept, and said')
        [void](Assert-RealCheck $id ($n.oldGone -eq $true -and (@($n.log) -match [regex]::Escape("setup: removed bin\$old")) -and $n.newExe -eq $true) "the exe stopped, the next copy removes bin/${old}: $(@($n.log) -join ' | ')")
        [void](Assert-VsChecks $id 'a folder whose exe runs, kept under its own name' @('^bin: a folder whose exe really runs is kept under its own name, not renamed aside'))
        Skip-VsReal $id 'tools Try / Package / Clean tasks against the real overlay' 'they stop and start the real overlay and watcher'
        Out-VsHand $id 'a real deploy (Try, Package, Clean) with the real overlay running from bin/<old> and its real tasks'
    } }

# --- background node, and the setUp / old-extension harnesses -----------------------------------------

function Start-VsNodeBg {
    # a node child (or -Exe, a copy of it) that runs on while this script goes on; its output in <Out>\<Name>.stdout
    param($Sandbox, [string]$Name, [string[]]$Arguments, [string]$Exe)
    $o = Join-Path $Sandbox.Out "$Name.stdout"
    $e = Join-Path $Sandbox.Out "$Name.stderr"
    $null = New-Item -ItemType Directory -Path $Sandbox.Out -Force
    $p = Start-Process -FilePath $(if ($Exe) { $Exe } else { Get-VsNode }) -ArgumentList (ConvertTo-RealArgLine $Arguments) -RedirectStandardOutput $o -RedirectStandardError $e -WindowStyle Hidden -PassThru
    return [pscustomobject]@{ Proc = $p; Out = $o; Err = $e }
}

function Wait-VsNodeBg {
    # waits for it (killing it at the timeout), and returns what Get-VsResult reads: Exit, Out, Err
    param($Bg, [int]$TimeoutSec = 60)
    $done = $Bg.Proc.WaitForExit($TimeoutSec * 1000)
    if (-not $done) { try { $Bg.Proc.Kill() } catch { } ; [void]$Bg.Proc.WaitForExit(5000) }
    return [pscustomobject]@{ Exit = $(if ($done) { $Bg.Proc.ExitCode } else { -1 }); Out = (Get-VsSayFile $Bg.Out); Err = (Get-VsSayFile $Bg.Err); TimedOut = (-not $done) }
}

function Wait-VsFile([string]$Path, [int]$TimeoutSec = 30) {
    $t0 = Get-Date
    while (-not (Test-Path -LiteralPath $Path)) {
        if (((Get-Date) - $t0).TotalSeconds -ge $TimeoutSec) { return $false }
        Start-Sleep -Milliseconds 20
    }
    return $true
}

function Invoke-VsJs {
    # a node script written into the sandbox, with its argument as JSON; returns Invoke-RealCmd's result
    param($Sandbox, [string]$Name, [string]$Js, $Arg, [int]$TimeoutSec = 120)
    $f = Join-Path $Sandbox.Out "$Name.js"
    $af = Join-Path $Sandbox.Out "$Name-arg.json"
    [System.IO.File]::WriteAllText($f, $Js, $script:RealUtf8)
    [System.IO.File]::WriteAllText($af, ($Arg | ConvertTo-Json -Depth 6), $script:RealUtf8)
    $env1 = @{ USERPROFILE = $Sandbox.Home; HOME = $Sandbox.Home; CLAUDE_CONFIG_DIR = $Sandbox.ClaudeHome; CODEX_HOME = $Sandbox.CodexHome; GEMINI_CLI_HOME = (Join-Path $Sandbox.Home 'gemini-cli') }
    return (Invoke-RealCmd -Sandbox $Sandbox -Name $Name -File (Get-VsNode) -Arguments @($f, $af) -TimeoutSec $TimeoutSec -Env $env1)
}

# one window's setUp (extension/setup.js) under a stubbed vscode, the profile step stood in for
$script:VsWinJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const infos = [];
const warns = [];
const stub = { window: {
    showInformationMessage: (m) => { infos.push(String(m)); return Promise.resolve(undefined); },
    showWarningMessage: (m) => { warns.push(String(m)); return Promise.resolve(undefined); } } };
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const setup = require(path.join(arg.repo, 'extension', 'setup.js'));
const log = [];
let probes = 0;
let readies = 0;
setup._profileStep = async () => { probes++; return false; };
const realGit = setup._inGitCheckout;
setup._inGitCheckout = (f) => realGit(f, arg.ceiling || undefined);
(async () => {
    const out = { pid: process.pid, error: null };
    try {
        if (arg.ready) {
            fs.writeFileSync(arg.ready, String(process.pid));
            const t0 = Date.now();
            while (!fs.existsSync(arg.go) && Date.now() - t0 < 30000) await new Promise(r => setTimeout(r, 2));
        }
        out.action = await setup.setUp({ extensionPath: arg.extPath, folder: arg.folder, log: (l) => log.push(l), force: false,
            onReady: () => { readies++; }, defaultFolder: arg.folder, fromSetting: false });
    } catch (e) { out.error = String(e && e.stack || e); }
    out.infos = infos; out.warns = warns; out.log = log; out.probes = probes; out.readies = readies;
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function Get-VsVersions {
    $new = Get-VsLoaderVersion
    $parts = $new -split '\.'
    $old = "$($parts[0]).$($parts[1]).$([Math]::Max(0, [int]$parts[2] - 1))"
    if ($old -eq $new) { $old = '0.0.1' }
    return [pscustomobject]@{ New = $new; Old = $old }
}

function New-VsExtPayload {
    # <root>\ext\payload as build.js stages it, and an old tool folder (the loader and src of the older
    # version, as an earlier install left them) per name; returns @{ ExtPath; Old = <old payload root> }
    param($Sandbox, $V)
    $exe = Get-VsStandin $V.New
    if (-not $exe) { throw 'no csc.exe to build the stand-in exe' }
    $ext = Join-Path $Sandbox.Root 'ext'
    New-VsPayload (Join-Path $ext 'payload') $V.New $exe
    $old = Join-Path $Sandbox.Root 'old-payload'
    New-VsPayload $old $V.Old $exe
    return [pscustomobject]@{ ExtPath = $ext; Old = $old }
}

function New-VsToolFolder {
    # a folder holding the old version's loader and src (what a first install left)
    param($Sandbox, $P, [string]$Name)
    $folder = Join-Path $Sandbox.Root $Name
    $null = New-Item -ItemType Directory -Path $folder -Force
    Copy-Item -LiteralPath (Join-Path $P.Old 'src') -Destination $folder -Recurse
    Copy-Item -LiteralPath (Join-Path $P.Old 'Chat-Session-Agent-Mk5.ps1') -Destination $folder
    return $folder
}

function Get-VsTreeSig([string]$Folder) {
    # every file but data\ : its path, size and write time - what "nothing was written" compares
    $root = (Resolve-Path -LiteralPath $Folder).Path.TrimEnd('\')
    $rows = foreach ($f in @(Get-ChildItem -LiteralPath $Folder -Recurse -File -Force | Sort-Object FullName)) {
        $rel = $f.FullName.Substring($root.Length + 1)
        if ($rel -like 'data\*') { continue }
        "$rel|$($f.Length)|$($f.LastWriteTimeUtc.Ticks)"
    }
    return ($rows -join "`n")
}

function Invoke-VsWin {
    # one window's setUp, run to its end; returns the harness's RESULT
    param($Sandbox, [string]$Name, $P, [string]$Folder, [string]$Ceiling)
    $a = [ordered]@{ repo = $script:RealRoot; extPath = $P.ExtPath; folder = $Folder; ceiling = $Ceiling }
    $r = Invoke-VsJs $Sandbox $Name $script:VsWinJs $a -TimeoutSec 60
    $res = Get-VsResult $r
    if (-not $res) { throw "no result from window $Name (exit $($r.Exit)): $($r.Err)" }
    if ($res.error) { throw "window ${Name}: $($res.error)" }
    return $res
}

# --- S32.2  an update with three windows open ------------------------------------------------

$S['ext.9'] = @{ What = 'S32.2: an update with three windows open - one copies, the others leave it, one note; a held lock holds back, a stale one is taken over'; Run = {
        $id = 'ext.9'
        $sb = New-VsSandbox 'ext9'
        $v = Get-VsVersions
        $p = New-VsExtPayload $sb $v
        $folder = New-VsToolFolder $sb $p 'race'
        $go = Join-Path $sb.Out 'go.flag'
        $bgs = @()
        try {
            foreach ($n in 1..3) {
                $a = [ordered]@{ repo = $script:RealRoot; extPath = $p.ExtPath; folder = $folder; ceiling = $sb.Root; ready = (Join-Path $sb.Out "ready-$n.flag"); go = $go }
                $js = Join-Path $sb.Out "win$n.js"
                $af = Join-Path $sb.Out "win$n-arg.json"
                [System.IO.File]::WriteAllText($js, $script:VsWinJs, $script:RealUtf8)
                [System.IO.File]::WriteAllText($af, ($a | ConvertTo-Json), $script:RealUtf8)
                $bgs += , (Start-VsNodeBg $sb "win$n" @($js, $af))
            }
            $up = $true
            foreach ($n in 1..3) { if (-not (Wait-VsFile (Join-Path $sb.Out "ready-$n.flag") 30)) { $up = $false } }
            [System.IO.File]::WriteAllText($go, 'go')
            $res = @(foreach ($b in $bgs) { Get-VsResult (Wait-VsNodeBg $b 90) })
        }
        finally { foreach ($b in $bgs) { if ($b.Proc -and -not $b.Proc.HasExited) { try { $b.Proc.Kill() } catch { } } } }
        [void](Assert-RealCheck $id ($up -and @($res | Where-Object { $_ }).Count -eq 3 -and @($res | Where-Object { $_.error }).Count -eq 0) "three node processes, each a window's setUp, released together and finished without an error: $(@($res | ForEach-Object { if ($_) { "$($_.pid)=$($_.action)" } }) -join ' ')")
        $acts = @($res | ForEach-Object { $_.action })
        $copied = @($res | Where-Object { @($_.log | Where-Object { $_ -like 'setup: copied *' }).Count })
        $note = "Chat Manager's PowerShell commands are now $($v.New). Terminals already open keep the old ones until reopened."
        $notes = @($res | ForEach-Object { @($_.infos | Where-Object { $_ -eq $note }) })
        [void](Assert-RealCheck $id ($copied.Count -eq 1 -and @($acts | Where-Object { $_ -eq 'update' }).Count -eq 1 -and @($acts | Where-Object { $_ -notin 'update', 'elsewhere', 'none' }).Count -eq 0) "exactly one window copied; the others left it ($($acts -join ', '))")
        [void](Assert-RealCheck $id ($notes.Count -eq 1) "the update note was said once in all, by the window that copied: $($notes.Count) x '$note'")
        $loader = [System.IO.File]::ReadAllText((Join-Path $folder 'Chat-Session-Agent-Mk5.ps1'))
        $ver = if ($loader -match "(?m)^\`$script:ChatVersion = '(\d+\.\d+\.\d+)'") { $Matches[1] } else { '' }
        $srcSame = (@(Get-ChildItem -LiteralPath (Join-Path $folder 'src') -Filter *.ps1).Count -eq @(Get-ChildItem -LiteralPath (Join-Path $p.ExtPath 'payload\src') -Filter *.ps1).Count)
        [void](Assert-RealCheck $id ($ver -eq $v.New -and $srcSame -and -not (Test-Path -LiteralPath (Join-Path $folder 'data\install.lock')) -and -not (Test-Path -LiteralPath (Join-Path $folder 'data\ask.lock'))) "the files were replaced whole (loader $ver, every src part), and neither lock is left behind")
        # another window holds the lock: nothing is copied, and it is said in the log
        $fh = New-VsToolFolder $sb $p 'held'
        $null = New-Item -ItemType Directory -Path (Join-Path $fh 'data') -Force
        $lock = Join-Path $fh 'data\install.lock'
        [System.IO.File]::WriteAllText($lock, '99999')
        $sigBefore = Get-VsTreeSig $fh
        $h = Invoke-VsWin $sb 'win-held' $p $fh $sb.Root
        [void](Assert-RealCheck $id ($h.action -eq 'elsewhere' -and (Get-VsTreeSig $fh) -eq $sigBefore -and @($h.log | Where-Object { $_ -eq 'setup: another window is installing' }).Count -eq 1 -and @($h.infos).Count -eq 0 -and (Test-Path -LiteralPath $lock)) "a fresh lock (another window copying): nothing copied, its lock left alone, no note: $($h.action) / $(@($h.log) -join ' | ')")
        # that window died: its lock is older than 2 minutes and is taken over
        (Get-Item -LiteralPath $lock).LastWriteTime = (Get-Date).AddMinutes(-3)
        $s = Invoke-VsWin $sb 'win-stale' $p $fh $sb.Root
        $sv = [System.IO.File]::ReadAllText((Join-Path $fh 'Chat-Session-Agent-Mk5.ps1'))
        [void](Assert-RealCheck $id ($s.action -eq 'update' -and $sv -match [regex]::Escape("'$($v.New)'") -and -not (Test-Path -LiteralPath $lock) -and @($s.infos | Where-Object { $_ -eq $note }).Count -eq 1) "a lock 3 minutes old (a window that died) is taken over: copied, the lock removed, the note said: $($s.action)")
        [void](Assert-VsText $id 'the note and the lock the person meets' 'extension\setup.js' @('Terminals already open keep the old ones until reopened.', 'another window is installing', 'COPY_STALE_MS'))
        [void](Assert-VsChecks $id 'setUp''s update and its lock between windows' @(
                '^setUp: a newer package updates the copy, and says so',
                '^setUp: while another window holds the lock, nothing is copied'))
        Out-VsHand $id 'three real VS Code windows on a real Marketplace update (auto-update, the Restart Extensions wait), the watcher handing over after its job and the overlay restarting on the new exe'
    } }

# --- S32.3  a git checkout is never written -------------------------------------------------------

$S['ext.10'] = @{ What = 'S32.3: the tool folder is a git checkout - nothing is written, a different version is said once, the log line reads (in a git checkout)'; Run = {
        $id = 'ext.10'
        $sb = New-VsSandbox 'ext10'
        $v = Get-VsVersions
        $p = New-VsExtPayload $sb $v
        $skewNote = { param($f, $disk, $mine) "The scripts in $f are $disk and this extension is $mine. It never writes into a git checkout - pull to match." }
        # a checkout (.git a folder) at an older version
        $fa = New-VsToolFolder $sb $p 'checkout'
        $null = New-Item -ItemType Directory -Path (Join-Path $fa '.git') -Force
        $sa = Get-VsTreeSig $fa
        $a1 = Invoke-VsWin $sb 'win-a1' $p $fa $sb.Root
        $a2 = Invoke-VsWin $sb 'win-a2' $p $fa $sb.Root
        $want = & $skewNote $fa $v.Old $v.New
        [void](Assert-RealCheck $id ($a1.action -eq 'skew' -and $a2.action -eq 'skew' -and (Get-VsTreeSig $fa) -eq $sa -and -not (Test-Path -LiteralPath (Join-Path $fa 'bin')) -and -not (Test-Path -LiteralPath (Join-Path $fa 'data\install.lock'))) "a checkout at $($v.Old), the extension at $($v.New): skew both times, no file written (its tree is as it was), no bin\, no install lock")
        [void](Assert-RealCheck $id (@($a1.infos | Where-Object { $_ -eq $want }).Count -eq 1 -and @($a2.infos).Count -eq 0) "the difference is said once, on the first start, and not on the second: $(@($a1.infos) -join ' | ') / $(@($a2.infos).Count) message(s)")
        [void](Assert-RealCheck $id (@($a1.log | Where-Object { $_ -eq "setup: skew - carries $($v.New), $fa has $($v.Old) (in a git checkout)" }).Count -eq 1) "the log: setup: skew - carries $($v.New), <folder> has $($v.Old) (in a git checkout)")
        # a work tree: its .git is a file
        $fw = New-VsToolFolder $sb $p 'worktree'
        [System.IO.File]::WriteAllText((Join-Path $fw '.git'), 'gitdir: C:/elsewhere/.git/worktrees/w')
        $sw = Get-VsTreeSig $fw
        $w1 = Invoke-VsWin $sb 'win-w' $p $fw $sb.Root
        [void](Assert-RealCheck $id ($w1.action -eq 'skew' -and (Get-VsTreeSig $fw) -eq $sw) "a work tree (.git is a file) is a checkout too: $($w1.action), nothing written")
        # the same version: nothing to say, and the log line the step names
        $fs = New-VsToolFolder $sb $p 'same'
        Copy-Item -LiteralPath (Join-Path $sb.Root 'ext\payload\Chat-Session-Agent-Mk5.ps1') -Destination $fs -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $fs '.git') -Force
        $ss = Get-VsTreeSig $fs
        $s1 = Invoke-VsWin $sb 'win-s' $p $fs $sb.Root
        [void](Assert-RealCheck $id ($s1.action -eq 'none' -and @($s1.infos).Count -eq 0 -and (Get-VsTreeSig $fs) -eq $ss -and @($s1.log | Where-Object { $_ -eq "setup: none - carries $($v.New), $fs has $($v.New) (in a git checkout)" }).Count -eq 1) "a checkout at the extension's own version: none, no note, and the log reads 'setup: none - carries $($v.New), <folder> has $($v.New) (in a git checkout)'")
        # the control: the same old folder without a .git is updated, so the .git is what held it back
        $fc = New-VsToolFolder $sb $p 'control'
        $c1 = Invoke-VsWin $sb 'win-c' $p $fc $sb.Root
        [void](Assert-RealCheck $id ($c1.action -eq 'update' -and (Get-VsTreeSig $fc) -ne (Get-VsTreeSig (New-VsToolFolder $sb $p 'control-old'))) "the control, the same old folder with no .git above it: updated ($($c1.action))")
        [void](Assert-VsChecks $id 'a git checkout is never written' @(
                '^setup: a git checkout is never written - another version there is only said',
                '^setUp: a git checkout is never written, and the difference is said once'))
        Out-VsHand $id 'a real git checkout as the tool folder of a real VS Code window: the note, the log line in Chat Manager: Show log'
    } }

# --- S32.4  the old extension ------------------------------------------------------------------------

$script:VsOldJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const cfg = { 'chatManager.folder': arg.tool };
const logged = [];
const infos = [];
const warns = [];
const executed = [];
let warnAnswer;
let infoAnswer;
let throwOn = false;
const selfManifest = require(path.join(arg.repo, 'extension', 'package.json'));
const selfId = selfManifest.publisher + '.' + selfManifest.name;
const setup = require(path.join(arg.repo, 'extension', 'setup.js'));
const installed = new Set([selfId, setup.OLD_ID, setup.RENAMED_FROM].map(s => s.toLowerCase()));
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: arg.cwd } }]
    },
    window: {
        createOutputChannel: () => ({ appendLine: (l) => logged.push(String(l).replace(/^\S+\s+/, '')), show() { } }),
        state: { focused: true },
        showWarningMessage: (m, ...b) => { warns.push({ m, b }); return Promise.resolve(b.length ? warnAnswer : undefined); },
        showInformationMessage: (m, ...b) => { infos.push({ m, b }); return Promise.resolve(b.length ? infoAnswer : undefined); }
    },
    commands: {
        executeCommand: async (c, ...a) => {
            executed.push([c].concat(a));
            if (throwOn) throw new Error('the uninstall was refused');
            if (c === 'workbench.extensions.uninstallExtension') installed.delete(String(a[0]).toLowerCase());
        }
    },
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: (id) => (installed.has(String(id).toLowerCase()) ? { id } : undefined) },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(arg.repo, 'extension', 'extension.js'));
const safe = require(path.join(arg.repo, 'extension', 'safe-restart.js'));
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const lockOf = (n) => fs.existsSync(path.join(arg.tool, 'data', n));
(async () => {
    const out = { pid: process.pid, steps: [], error: null, oldId: setup.OLD_ID, renamedId: setup.RENAMED_FROM };
    let reloads = 0;
    try {
        safe.timing.look = 90000;
        ext._reloadWindow = async () => { reloads++; };
        for (const s of arg.steps) {
            if (s.dropLocks) for (const n of ['old-extension.lock', 'old-id.lock']) { try { fs.unlinkSync(path.join(arg.tool, 'data', n)); } catch (e) { } }
            warnAnswer = s.warn; infoAnswer = s.info; throwOn = !!s.throwUninstall;
            const w0 = warns.length, i0 = infos.length, e0 = executed.length, r0 = reloads;
            const r = await ext._askToRemoveOld(!!s.renamed);
            await sleep(60);
            out.steps.push({ result: r, executed: executed.slice(e0), warns: warns.slice(w0), infos: infos.slice(i0), reloads: reloads - r0,
                oldLock: lockOf('old-extension.lock'), idLock: lockOf('old-id.lock'), oldThere: ext._oldExtension(), renamedThere: ext._oldExtension(setup.RENAMED_FROM) });
        }
        out.log = logged.slice(-20);
    } catch (e) { out.error = String(e && e.stack || e); }
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function Invoke-VsOld {
    param($Sandbox, [string]$Name, [object[]]$Steps)
    $a = [ordered]@{ repo = $script:RealRoot; tool = $Sandbox.Tool; cwd = (Join-Path $Sandbox.Work 'projA'); steps = @($Steps) }
    $r = Invoke-VsJs $Sandbox $Name $script:VsOldJs $a -TimeoutSec 150
    $res = Get-VsResult $r
    if (-not $res) { throw "no result from $Name (exit $($r.Exit)): $($r.Err)" }
    if ($res.error) { throw "${Name}: $($res.error)" }
    return $res
}

$S['ext.11'] = @{ What = 'S32.4: the old extension - one window offers to uninstall it, the lock shows who asked, the uninstall command and the reload'; Run = {
        $id = 'ext.11'
        $sb = New-VsSandbox 'ext11'
        $null = New-Item -ItemType Directory -Path (Join-Path $sb.Work 'projA') -Force
        $w1 = Invoke-VsOld $sb 'old-1' @(@{ warn = 'Uninstall it'; info = 'Reload' }, @{ warn = 'Uninstall it' })
        $a = $w1.steps[0]
        $b = $w1.steps[1]
        $oldThere = 'The old "VS Code chat manager - reload" extension is still installed. Both would act on the same requests, so this one waits until the old one is gone.'
        [void](Assert-RealCheck $id ($a.result -eq 'removed' -and @($a.warns).Count -eq 1 -and $a.warns[0].m -eq $oldThere -and (@($a.warns[0].b) -join ',') -eq 'Uninstall it,Not now') "the first window asks, with the offer's words and its two buttons: $($a.result)")
        [void](Assert-RealCheck $id (@($a.executed).Count -eq 1 -and $a.executed[0][0] -eq 'workbench.extensions.uninstallExtension' -and $a.executed[0][1] -eq $w1.oldId -and $w1.oldId -eq 'phal40lax78.chat-manager-reload') "Uninstall it runs workbench.extensions.uninstallExtension on $($w1.oldId): $(@($a.executed | ForEach-Object { @($_) -join ' ' }) -join ' | ')")
        [void](Assert-RealCheck $id (@($a.infos).Count -eq 1 -and $a.infos[0].m -eq 'The old extension is uninstalled. Reload the window to finish.' -and (@($a.infos[0].b) -join ',') -eq 'Reload' -and $a.reloads -eq 1 -and $a.oldThere -eq $false) "then Reload finishes it (the real guard looked, no chat here works: one reload), and the new extension no longer finds the old one: reloads $($a.reloads)")
        [void](Assert-RealCheck $id ($a.oldLock -eq $true -and (Test-Path -LiteralPath (Join-Path $sb.Data 'old-extension.lock'))) 'data/old-extension.lock is left in place - it shows that one window asked')
        [void](Assert-RealCheck $id ($b.result -eq 'elsewhere' -and @($b.warns).Count -eq 0 -and @($b.executed).Count -eq 0) "the next ask within 10 minutes (another window's) finds the lock and does not ask again: $($b.result)")
        # another window, a new process, within the 10 minutes
        $w2 = Invoke-VsOld $sb 'old-2' @(@{ warn = 'Uninstall it' })
        [void](Assert-RealCheck $id ($w2.steps[0].result -eq 'elsewhere' -and @($w2.steps[0].warns).Count -eq 0) "a second window (a second node process) within 10 minutes: elsewhere, nothing shown")
        # Not now, a refused uninstall, and the renamed ID's own lock
        $w3 = Invoke-VsOld $sb 'old-3' @(@{ dropLocks = $true; warn = 'Not now' }, @{ renamed = $true; warn = 'Uninstall it'; throwUninstall = $true }, @{ renamed = $true; warn = 'Uninstall it' })
        $c = $w3.steps
        [void](Assert-RealCheck $id ($c[0].result -eq 'kept' -and @($c[0].executed).Count -eq 0 -and $c[0].oldLock -eq $true) "Not now: kept, nothing uninstalled, the lock stays so the others do not ask for 10 minutes: $($c[0].result)")
        [void](Assert-RealCheck $id ($c[1].result -eq 'failed' -and $c[1].executed[0][1] -eq $w3.renamedId -and @($c[1].warns).Count -eq 2 -and $c[1].warns[1].m -like '*redaechan.charlie-and-the-chat-factory*' -and $c[1].idLock -eq $true) "the old ID's question holds back only itself (asked though the first lock is held), its uninstall refused: failed, and the Extensions view is named: $($c[1].result)")
        [void](Assert-RealCheck $id ($c[2].result -eq 'elsewhere' -and @($c[2].warns).Count -eq 0) "and its own lock then keeps the other windows from asking it again: $($c[2].result)")
        [void](Assert-VsText $id 'the log line and the lock the step names' 'extension\extension.js' @('is installed and watches', ': every request is left to it', 'old-extension.lock', 'workbench.extensions.uninstallExtension'))
        [void](Assert-VsChecks $id 'the old extension beside this one' @(
                '^the old ID installed beside it: nothing of this one runs',
                '^the old ID uninstalled, Reload - a chat working here',
                '^the old ID: another window within 10 minutes does not ask again',
                '^the old ID, Not now',
                '^the old ID, its uninstall refused',
                '^the old ID''s lock holds back only its own question'))
        Skip-VsReal $id 'workbench.extensions.uninstallExtension on a copied-in unpublished extension in a real VS Code' 'a real VS Code'
        Out-VsHand $id 'a real VS Code uninstalling a real copied-in old extension (its own log: "Successfully uninstalled extension from the profile"), the offer sliding into the notification bell, and the old 2.0.0 ignoring the overlay chip meanwhile'
    } }

# --- the open chip, and how soon the window answers ---------------------------------------
# The extension's own wiring in activate: the poll every 2 s, and the watch on the folder. The harness
# starts that same pair over the real checkOpen, with no Claude Code extension in the stubbed window,
# so a request that reaches it is said as "not in this window" - something to time.
$script:VsLatJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const cfg = { 'chatManager.folder': arg.tool };
const logged = [];
const infos = [];
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: arg.cwd } }]
    },
    window: {
        createOutputChannel: () => ({ appendLine: (l) => logged.push(String(l).replace(/^\S+\s+/, '')), show() { } }),
        state: { focused: true },
        showWarningMessage: () => Promise.resolve(undefined),
        showInformationMessage: (m) => { infos.push({ m, t: Date.now() }); return Promise.resolve(undefined); }
    },
    commands: { executeCommand: async () => { } },
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: () => undefined },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(arg.repo, 'extension', 'extension.js'));
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const file = path.join(arg.tool, 'data', 'open-request');
const ctx = { subscriptions: [], globalState: { get: () => undefined, update: async () => { } } };
const hit = () => { ext._checkOpen(ctx, file, false).catch(e => logged.push('ERROR ' + e)); };
fs.mkdirSync(path.dirname(file), { recursive: true });
// as activate wires it: the poll, and (watch mode) the watch on data/
fs.watchFile(file, { interval: 2000 }, hit);
if (arg.mode === 'watch') {
    const w = fs.watch(path.dirname(file), (ev, name) => { if (!name || name === path.basename(file)) hit(); });
    w.on('error', e => logged.push('watch error ' + e.message));
}
fs.writeFileSync(arg.ready, String(process.pid));
(async () => {
    const t0 = Date.now();
    while (!infos.length && Date.now() - t0 < 80000) await sleep(10);
    let mtime = 0;
    try { mtime = fs.statSync(file).mtimeMs; } catch (e) { }
    await sleep(arg.settleMs);
    const out = { mode: arg.mode, count: infos.length, latency: infos.length ? infos[0].t - mtime : -1, msg: infos.length ? infos[0].m : '', log: logged };
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function Write-VsOpenRequest([string]$Path, $Chat, [string]$Title = $Chat.Title) {
    # the overlay's open request, in the fields the window reads (write_open,
    # native/overlay/collect/src/request.rs)
    $req = [ordered]@{ id = [guid]::NewGuid().ToString(); kind = 'open'; sessionId = $Chat.Id; cwd = $Chat.Cwd; title = $Title
        file = $Chat.Path; at = [DateTimeOffset]::Now.ToString('o') }
    [System.IO.File]::WriteAllText($Path, ($req | ConvertTo-Json -Compress), $script:RealUtf8)
}

function Invoke-VsLatency {
    # one run of the harness in a mode, a request written while it waits
    param($Sandbox, [string]$Mode)
    $null = New-Item -ItemType Directory -Path $Sandbox.Data -Force
    Remove-Item -LiteralPath (Join-Path $Sandbox.Data 'open-request') -Force -EA SilentlyContinue
    $chat = New-RealChat $Sandbox -Title "Latency probe $Mode"
    $ready = Join-Path $Sandbox.Out "lat-$Mode.ready"
    Remove-Item -LiteralPath $ready -Force -EA SilentlyContinue
    $a = [ordered]@{ repo = $script:RealRoot; tool = $Sandbox.Tool; cwd = $chat.Cwd; mode = $Mode; ready = $ready; settleMs = $(if ($Mode -eq 'watch') { 2600 } else { 300 }) }
    $js = Join-Path $Sandbox.Out "lat-$Mode.js"
    $af = Join-Path $Sandbox.Out "lat-$Mode-arg.json"
    [System.IO.File]::WriteAllText($js, $script:VsLatJs, $script:RealUtf8)
    [System.IO.File]::WriteAllText($af, ($a | ConvertTo-Json -Depth 4), $script:RealUtf8)
    $bg = Start-VsNodeBg $Sandbox "lat-$Mode" @($js, $af)
    try {
        if (-not (Wait-VsFile $ready 30)) { throw "the $Mode harness never came up: $(Get-VsSayFile $bg.Err)" }
        Start-Sleep -Milliseconds 400
        Write-VsOpenRequest (Join-Path $Sandbox.Data 'open-request') $chat
        $r = Wait-VsNodeBg $bg 100
    }
    finally { if (-not $bg.Proc.HasExited) { try { $bg.Proc.Kill() } catch { } } }
    $res = Get-VsResult $r
    if (-not $res) { throw "no result from the $Mode harness (exit $($r.Exit)): $($r.Err)" }
    return $res
}

$S['open-latency.1'] = @{ What = 'chip latency: the open chip - a request in the overlay''s shape is answered within a second by the folder watch, within the 2 s poll without it, once'; Run = {
        $id = 'open-latency.1'
        $sb = New-VsSandbox 'openlat'
        $w = Invoke-VsLatency $sb 'watch'
        $p = Invoke-VsLatency $sb 'poll'
        $said = 'The Claude Code extension is not in this window, so "Latency probe watch" cannot be opened here.'
        [void](Assert-RealCheck $id ($w.count -eq 1 -and $w.msg -eq $said) "the request reached the window's open check and was said once, in the words of the not-here notice (watch mode, $($w.count) said): $($w.msg)")
        [void](Assert-RealCheck $id ($w.latency -ge -50 -and $w.latency -lt 1000) "with the watch on data/: the window answered $([int]$w.latency) ms after the file was written (under 1000 ms)")
        [void](Assert-RealCheck $id ($p.count -eq 1 -and $p.latency -ge -50 -and $p.latency -lt 4500) "with the poll alone, the old way: $([int]$p.latency) ms, inside the poll's 2 s (plus a start), once")
        [void](Assert-RealCheck $id (-not (@($w.log) -match 'ERROR|watch error')) "no error in the harness's log: $(@($w.log) -join ' | ')")
        [void](Assert-VsText $id 'activate wires the poll and the folder watch to the same check' 'extension\extension.js' @(
                'fs.watchFile(file, { interval: 2000 }, () => checkOpen(context, file, false));',
                'const w = fs.watch(path.dirname(file), (ev, name) => {',
                'if (!name || name === path.basename(file)) checkOpen(context, file, false);',
                'checkOpenOne marks a request seen'))
        [void](Assert-VsChecks $id 'the open chip in the extension' @(
                '^the chip''s open: a new tab come late, or its own tab brought forward, ends the look at once',
                '^the open requests: data/open-request beside the reload one'))
        Skip-VsReal $id 'a real window on a real chat, the overlay''s open chip clicked' 'a real VS Code window and the real overlay'
        Out-VsHand $id 'the real chip clicked in the real overlay and the real tab coming up under a second (the Output channel line "open <id>: new" at once, no 2 s wait); the harness here is the extension''s own wiring and check, not a window'
    } }

# --- S38.1: a chat Claude Code leaves out of its lists, listed again by the window -----
# The extension's ensureListed adds one line as it opens a chat.

$script:VsListJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const arg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const logged = [];
const cfg = { 'chatManager.folder': arg.tool };
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: arg.cwd } }]
    },
    window: {
        createOutputChannel: () => ({ appendLine: (l) => logged.push(String(l).replace(/^\S+\s+/, '')), show() { } }),
        state: { focused: true },
        showWarningMessage: () => Promise.resolve(undefined),
        showInformationMessage: () => Promise.resolve(undefined)
    },
    commands: { executeCommand: async () => { } },
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: () => undefined },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(arg.repo, 'extension', 'extension.js'));
const lastLine = (f) => fs.readFileSync(f, 'utf8').split('\n').filter(Boolean).pop();
const whyOf = async (f) => { const ht = await ext._headAndTail(f); return ext._unlistedWhy(ht.head, ht.tail); };
(async () => {
    const out = { error: null };
    try {
        // the open request, read as the window reads it
        const req = JSON.parse(fs.readFileSync(arg.request, 'utf8').replace(/^\uFEFF/, ''));
        out.reqFile = req.file;
        out.reqKind = req.kind;
        out.whyA0 = await whyOf(arg.a);
        const m0 = fs.statSync(arg.a).mtimeMs;
        out.elA1 = await ext._ensureListed(req);
        out.whyA1 = await whyOf(arg.a);
        out.lastA = lastLine(arg.a);
        out.lineA = ext._listedLine(req.sessionId);
        out.mtimeMoved = Math.abs(fs.statSync(arg.a).mtimeMs - m0);
        out.elA2 = await ext._ensureListed(req);
        out.linesA = fs.readFileSync(arg.a, 'utf8').split('\n').filter(Boolean).length;
        // a chat its head leaves out: not mended, not touched; one that is listed: left as it is
        out.elC = await ext._ensureListed(Object.assign({}, req, { sessionId: arg.cId, file: arg.c }));
        out.elD = await ext._ensureListed(Object.assign({}, req, { sessionId: arg.dId, file: arg.d }));
        out.log = logged.slice(-12);
    } catch (e) { out.error = String(e && e.stack || e); }
    process.stdout.write('RESULT ' + JSON.stringify(out) + '\n', () => process.exit(0));
})();
'@

function New-VsHiddenText {
    # a transcript Claude Code leaves out: a first prompt of 70 KB with no entrypoint (a pasted screenshot),
    # then a window's records and last a claude -p run's; -Head: an SDK's first
    param([switch]$Head)
    $big = '{"type":"user","message":{"role":"user","content":[{"type":"image","source":{"type":"base64","data":"' + ('A' * 70000) + '"}},{"type":"text","text":"look"}]}}' + "`n"
    $ep = { param($e) '{"type":"user","entrypoint":"' + $e + '","message":{"role":"user","content":"x"}}' + "`n" }
    $asst = '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"x"}]}}' + "`n"
    $title = '{"type":"ai-title","aiTitle":"hidden by its tail"}' + "`n"
    if ($Head) { return ((& $ep 'sdk-cli') + $asst + (& $ep 'sdk-cli')) }
    return ($big + (& $ep 'claude-vscode') + $asst + (& $ep 'sdk-cli') + $title)
}

function Set-VsChatText($Chat, [string]$Text, [double]$HoursAgo = 3) {
    [System.IO.File]::WriteAllText($Chat.Path, $Text, $script:RealUtf8)
    (Get-Item -LiteralPath $Chat.Path).LastWriteTimeUtc = [datetime]::UtcNow.AddHours(-$HoursAgo)
}

function Get-VsListedLine([string]$Sid) { return '{"type":"chatq-listed","entrypoint":"claude-vscode","sessionId":"' + $Sid + '"}' }

$S['hidden.1'] = @{ What = 'S38.1: a chat hidden by its tail - listed again by the window as it opens it, one line, the write time kept'; Run = {
        $id = 'hidden.1'
        $node = Get-VsNode
        if (-not $node) { [void](Assert-RealCheck $id $false 'node is not on PATH'); return }
        $sb = New-VsSandbox 'hidden1'
        $hidden = New-VsHiddenText
        $chatA = New-RealChat $sb -Title 'hidden by its tail' -Prompts @('a')
        $chatC = New-RealChat $sb -Title 'hidden by its head' -Prompts @('c')
        $chatD = New-RealChat $sb -Title 'listed' -Prompts @('d')
        Set-VsChatText $chatA $hidden
        $headText = New-VsHiddenText -Head
        Set-VsChatText $chatC $headText
        $fine = (New-VsHiddenText).Replace('"entrypoint":"sdk-cli"', '"entrypoint":"cli"')
        Set-VsChatText $chatD $fine
        $when = [datetime]::UtcNow.AddHours(-3)
        $request = Join-Path $sb.Out 'open-a.json'
        Write-VsOpenRequest $request $chatA
        $arg = [ordered]@{ repo = $script:RealRoot; tool = $sb.Tool; cwd = $chatA.Cwd; request = $request; a = $chatA.Path; c = $chatC.Path; cId = $chatC.Id; d = $chatD.Path; dId = $chatD.Id }
        $rj = Invoke-VsJs $sb 'hid-window' $script:VsListJs $arg
        $w = Get-VsResult $rj
        if (-not $w) { throw "no result from the window harness (exit $($rj.Exit)): $($rj.Err)" }
        if ($w.error) { throw "hid-window: $($w.error)" }
        $lineA = (Get-VsListedLine $chatA.Id)
        $textA = [System.IO.File]::ReadAllText($chatA.Path)
        [void](Assert-RealCheck $id ($w.reqKind -eq 'open' -and $w.reqFile -eq $chatA.Path) "the request names the transcript for the window to mend: $($w.reqFile)")
        [void](Assert-RealCheck $id ($w.whyA0 -eq 'tail' -and $w.elA1 -eq 'relisted' -and $w.whyA1 -eq '' -and $w.elA2 -eq 'listed') "the window: hidden by its tail ($($w.whyA0)), mended as it opens the chat ($($w.elA1)), listed after ($($w.whyA1)), a second look adds none ($($w.elA2))")
        [void](Assert-RealCheck $id ($textA -ceq ($hidden + $lineA + "`n") -and $w.lastA -ceq $lineA -and $w.lineA -ceq ($lineA + "`n")) 'its one line, as the window writes it, at the end, the chat''s own id in it, no timestamp')
        [void](Assert-RealCheck $id ($w.mtimeMoved -lt 2 -and [Math]::Abs(((Get-Item -LiteralPath $chatA.Path).LastWriteTimeUtc - $when).TotalSeconds) -lt 2) "its write time kept ($([int]$w.mtimeMoved) ms moved)")
        [void](Assert-RealCheck $id ($w.elC -eq 'unlistable' -and $w.elD -eq 'listed' -and [System.IO.File]::ReadAllText($chatC.Path) -ceq $headText) "hidden by its head: $($w.elC), not opened and untouched; listed: $($w.elD)")
        [void](Assert-RealCheck $id (@($w.log) -contains "open $($chatA.Id.Substring(0, 8)): listed again - Claude Code had left it out, an SDK run's record last in it") 'the window''s Output channel says so')
        [void](Assert-VsChecks $id 'the chip and the picker on a chat hidden by its tail' @(
                '^hidden by its tail: one line of chatq''s own added at the end',
                '^the open chip on a chat hidden by its tail: listed again before the open is asked for'))
        Skip-VsReal $id 'the real Claude Code extension restoring A into a tab, and its history list' 'a real VS Code window and the real Claude Code'
        Out-VsHand $id 'the real Claude Code history list showing the mended chat and its tab opening with the chat in it, not blank; here only the transcript''s first and last 64 KB are judged'
    } }

exit (Invoke-RealScenarios -Name 'real-vscode' -Scenarios $S -Only $Only -List:$List -Real:$Real)
