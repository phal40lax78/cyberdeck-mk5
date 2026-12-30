<#
Headless stand-ins for TESTING.md's by-hand steps that need a real VS Code
window with the real Claude Code extension in it: S33 (tabs, the chip, Open
chat..., the status bar queue, a deleted chat's tab), S38 (hidden chats),
S40 (the tab header), S42 item 2 (Show it's wording), S48 items 6-8, S49 item
3 and S50 (Ultracode and a level carried into a reopen).

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-ext.ps1 [-Only extension-host-stub.1] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-ext.ps1

What runs: extension/extension.js is loaded the way tests/extension-check.js
loads it - the vscode module stubbed (tabs, tab groups, commands, quick picks,
messages, a fake child_process) - and the whole of that Tier 0 file is run once
per script run (node tests/extension-check.js, output under
data/live/real-ext/extension-check/out). Each scenario then names the
covering checks of the steps it stands for and asserts every one of them is
there and ok (a renamed or dropped check is a FAIL here, not silence), and
that the log lines and texts the step's person reads in Chat Manager: Show
log are still in the extension's source (silent unless gone: a FAIL, never a
PASS). Those covered only by the Tier 0 suite print TIER0 lines, not PASS. Where the step crosses a language
boundary, a small node harness (written into the scenario's sandbox) drives
the real exports against what the PowerShell side really wrote:
  .12  chatq -At 16:05 in a sandbox queues a real job file and Write-ChatqBoard
       writes the board; the extension's status bar item reads that file
       (_updateQueueItem, _showQueue): the clock and "1", the time, "watcher
       stopped" with the lock down, the click's Markdown preview, hidden once
       nothing is queued.
  .13/.14  chatrm runs in a sandbox with an open-tabs file for the child's own pid, labelled as the
       extension labels it (_claudeTabLabel); the request they write has
       closeTabs the extension's closeTabsOf takes for that host, and the
       chat's project folder holds nothing of it a moment later.
  .21  noteHostStart told restart from reload; the 30 s hold.
  .22/.23/.30 the 600 s, 30 min and 60 s timers: only the Tier 0 fake-timer
       checks of tests/extension-check.js cover them (TIER0 lines).
  .8   isClaudeTab on a Cline viewType, a Claude one and a text tab.

Nothing real is run, -Real included: no real VS Code window, Claude Code,
claude, network or the user's data/. The sandboxes are under
data/live/real-ext/. The exit code is the number of FAIL lines.

Stays by hand (HAND lines, per scenario): the real tab groups, tab labels and
locks Claude Code and VS Code give; a real second window; Claude Code's own
launch, effort chip and input box; a real terminal, WSL or SSH window; the
write-back of a real Claude Code into a deleted chat's folder (the stand-in
only proves chatrm leaves nothing behind).
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:ExtRun = $null
$script:ExtSrc = $null
$script:ExtNode = $null
$script:ExtRunShown = $false

function Get-ExtNode {
    if (-not $script:ExtNode) {
        $c = Get-Command node -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        $script:ExtNode = if ($c) { $c.Source } else { '' }
    }
    return $script:ExtNode
}

function Get-ExtEnv($Sandbox) {
    return @{ USERPROFILE = $Sandbox.Home; HOME = $Sandbox.Home; CLAUDE_CONFIG_DIR = $Sandbox.ClaudeHome; CODEX_HOME = $Sandbox.CodexHome; GEMINI_CLI_HOME = (Join-Path $Sandbox.Home 'gemini-cli') }
}

function Get-ExtRun {
    # tests/extension-check.js once per script run: every "ok"/"FAIL" line by its check name
    if ($script:ExtRun) { return $script:ExtRun }
    $sb = New-RealSandbox 'extension-check' -NoTool
    $node = Get-ExtNode
    $lines = New-Object System.Collections.ArrayList
    $exit = -1
    $summary = ''
    $text = ''
    if ($node) {
        $r = Invoke-RealCmd -Sandbox $sb -Name 'extension-check' -File $node -Arguments @((Join-Path (Join-Path $script:RealRoot 'tests') 'extension-check.js')) -TimeoutSec 500 -Env (Get-ExtEnv $sb)
        $exit = $r.Exit
        $text = $r.Out
        foreach ($l in ($r.Out -split "`r?`n")) {
            if ($l -match '^\s{2}(ok|FAIL)\s+(.*)$') { [void]$lines.Add([pscustomobject]@{ Ok = ($Matches[1] -eq 'ok'); Name = $Matches[2] }) }
            elseif ($l -match '(\d+) passed, (\d+) failed') { $summary = $l.Trim() }
        }
    }
    $script:ExtRun = [pscustomobject]@{ Node = $node; Exit = $exit; Lines = @($lines); Summary = $summary; Out = $text }
    return $script:ExtRun
}

function Get-ExtSource {
    # extension/*.js, one text: the log lines and words the steps read
    if ($null -eq $script:ExtSrc) {
        $sbd = New-Object System.Text.StringBuilder
        foreach ($f in (Get-ChildItem -LiteralPath (Join-Path $script:RealRoot 'extension') -Filter '*.js' -File)) {
            [void]$sbd.AppendLine([System.IO.File]::ReadAllText($f.FullName))
        }
        $script:ExtSrc = $sbd.ToString()
    }
    return $script:ExtSrc
}

function Get-ExtShort([string]$s, [int]$n = 90) { if ($s.Length -gt $n) { return $s.Substring(0, $n) + '...' } else { return $s } }

# --- a node harness that loads the real extension.js under a stubbed vscode ----

$script:ExtHarnessJs = @'
'use strict';
const Module = require('module');
const path = require('path');
const fs = require('fs');
const repo = process.argv[2];
const mode = process.argv[3];
const arg = JSON.parse(fs.readFileSync(process.argv[4], 'utf8').replace(/^\uFEFF/, '') || '{}');
const cfg = {};
const logged = [];
class TabInputWebview { constructor(v) { this.viewType = v; } }
class TabInputText { constructor(u) { this.uri = u; } }
const selfManifest = require(path.join(repo, 'extension', 'package.json'));
const selfId = selfManifest.publisher + '.' + selfManifest.name;
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfg ? cfg[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfg ? { key: k, globalValue: cfg[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: [{ uri: { fsPath: path.resolve('/work/projA') } }]
    },
    window: { createOutputChannel: () => ({ appendLine: (l) => logged.push(l.replace(/^\S+\s+/, '')), show() { } }), state: { focused: true } },
    commands: {},
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: (id) => (String(id).toLowerCase() === selfId.toLowerCase() ? { id: selfId } : undefined) },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) { if (req === 'vscode') return stub; return load.apply(this, arguments); };
const ext = require(path.join(repo, 'extension', 'extension.js'));
ext._procIo = { platform: () => 'test', run: async () => '' };
const out = { mode };
const settle = () => new Promise(r => setTimeout(r, 20));
(async () => {
    if (mode === 'queue') {
        cfg['chatManager.folder'] = arg.tool;
        const items = [];
        stub.window.createStatusBarItem = (al, pr) => { const it = { text: '', shown: false, al, pr, show() { this.shown = true; }, hide() { this.shown = false; }, dispose() { } }; items.push(it); return it; };
        stub.StatusBarAlignment = { Left: 1, Right: 2 };
        let lock = true;
        Object.assign(ext._overlayIo, { platform: () => 'win32', lockHeld: () => lock });
        const now = Date.now();
        out.up = ext._updateQueueItem(now);
        const it = ext._queueItem();
        out.shown = !!(it && it.shown);
        out.command = it ? it.command : null;
        out.tooltip = it ? String(it.tooltip) : '';
        lock = false;
        out.down = ext._updateQueueItem(now);
        const cmds = [];
        stub.commands.executeCommand = async (c, a) => { cmds.push(c + (a && a.fsPath ? ':' + a.fsPath : '')); };
        const asked = [];
        stub.window.showInformationMessage = async (m) => { asked.push(m); };
        out.click = await ext._showQueue();
        out.cmds = cmds;
        out.asked = asked;
        out.board = path.join(arg.tool, 'data', 'queue.md');
        // nothing queued any more: the jobs done, the item goes
        const qd = path.join(arg.tool, 'data', 'queue');
        for (const n of fs.readdirSync(qd)) {
            if (!/\.json$/i.test(n)) continue;
            const f = path.join(qd, n);
            const j = JSON.parse(fs.readFileSync(f, 'utf8').replace(/^\uFEFF/, ''));
            j.state = 'done';
            fs.writeFileSync(f, JSON.stringify(j));
        }
        out.after = ext._updateQueueItem(now + 1);
        out.afterShown = !!(it && it.shown);
    } else if (mode === 'label') {
        out.label = ext._claudeTabLabel(arg.title);
        out.len = out.label.length;
        out.last = out.label.charCodeAt(out.label.length - 1);
        out.empty = ext._claudeTabLabel('');
        out.short = ext._claudeTabLabel('x'.repeat(25));
    } else if (mode === 'closetabs') {
        const req = JSON.parse(fs.readFileSync(arg.request, 'utf8').replace(/^\uFEFF/, ''));
        Object.defineProperty(process, 'pid', { value: arg.hostPid });
        out.kind = req.kind;
        out.all = Array.isArray(req.closeTabs) ? req.closeTabs.length : -1;
        const mine = ext._closeTabsOf(req);
        out.mine = mine.length;
        out.entry = mine[0] || null;
        out.hasSession = Object.prototype.hasOwnProperty.call(req, 'sessionId');
        out.wantLabel = ext._claudeTabLabel(arg.title);
    } else if (mode === 'tabs') {
        const cline = { input: new TabInputWebview('mainThreadWebview-claude-dev.TabPanelProvider'), label: 'Cline task' };
        const claude = { input: new TabInputWebview('mainThreadWebview-claudeVSCodePanel'), label: 'Some chat' };
        const text = { input: new TabInputText({ fsPath: '/work/projA/a.md' }), label: 'a.md' };
        out.cline = ext._isClaudeTab(cline);
        out.claude = ext._isClaudeTab(claude);
        out.text = ext._isClaudeTab(text);
        out.logged = logged.slice();
    } else if (mode === 'overlaystart') {
        cfg['chatManager.folder'] = arg.tool;
        out.said = await ext._startOverlay({});
        out.logged = logged.filter(l => /^overlay/.test(l));
    } else if (mode === 'hoststart') {
        const ws = {};
        const ctx = { workspaceState: { get: (k) => ws[k], update: async (k, v) => { ws[k] = v; } } };
        const seq = [];
        stub.env = { sessionId: 'win-1' };
        seq.push(ext._noteHostStart(ctx));
        await settle();
        seq.push(ext._noteHostStart(ctx));
        await settle();
        stub.env = { sessionId: 'win-2' };
        seq.push(ext._noteHostStart(ctx));
        await settle();
        out.seq = seq;
        out.logged = logged.filter(l => /^this extension host: /.test(l));
        const T = 1000000;
        ext._runClock.activatedAt = T;
        ext._runClock.hostStart = 'restart';
        out.heldRestart = ext._restartHeld(T + 29999);
        out.heldRestartLate = ext._restartHeld(T + 30000);
        ext._runClock.hostStart = 'reload';
        out.heldReload = ext._restartHeld(T + 1);
    } else if (mode === 'timing') {
        const t = ext._timing;
        out.tabHold = t.tabHold; out.carryWait = t.carryWait; out.putBackWait = t.putBackWait; out.restartHold = t.restartHold;
    }
    console.log('RESULT ' + JSON.stringify(out));
    process.exit(0);
})().catch(e => { console.log('ERROR ' + ((e && e.stack) || e)); process.exit(2); });
'@

function Invoke-ExtHarness($Sandbox, [string]$Mode, $Arg = @{}) {
    # the harness above in node, the answer as an object (null with $Err set on a failure)
    $node = Get-ExtNode
    $null = New-Item -ItemType Directory -Path $Sandbox.Out -Force
    $js = Join-Path $Sandbox.Out 'ext-harness.js'
    [System.IO.File]::WriteAllText($js, $script:ExtHarnessJs, $script:RealUtf8)
    $af = Join-Path $Sandbox.Out "h-$Mode.arg.json"
    [System.IO.File]::WriteAllText($af, ($Arg | ConvertTo-Json -Compress -Depth 5), $script:RealUtf8)
    $r = Invoke-RealCmd -Sandbox $Sandbox -Name "h-$Mode" -File $node -Arguments @($js, $script:RealRoot, $Mode, $af) -TimeoutSec 90 -Env (Get-ExtEnv $Sandbox)
    $m = [regex]::Match($r.Out, '(?m)^RESULT (\{.*\})\s*$')
    if (-not $m.Success) { return [pscustomobject]@{ Failed = $true; Why = "harness $Mode : exit $($r.Exit) out: $(Get-ExtShort (($r.Out + ' ' + $r.Err) -replace '\s+', ' ') 300)" } }
    $o = $m.Groups[1].Value | ConvertFrom-Json
    $o | Add-Member -NotePropertyName Failed -NotePropertyValue $false
    return $o
}

# --- the covering-check assertions ------------------------------------------------

function Write-ExtTier0([string]$Id, [string]$Text) { Write-Host "TIER0 $Id : $Text" }

function Assert-ExtChecks([string]$Id, [string]$Steps, $Patterns) {
    $run = Get-ExtRun
    foreach ($p in $Patterns) {
        $hit = @($run.Lines | Where-Object { $_.Name -match $p })
        if (-not $hit.Count) { Write-RealFail $Id "[step $Steps] no check of tests/extension-check.js is named like /$p/ - the covering check is gone or renamed"; continue }
        $bad = @($hit | Where-Object { -not $_.Ok })
        if ($bad.Count) { Write-RealFail $Id "[step $Steps] $($bad.Count) of $($hit.Count) check(s) /$p/ failed: $(Get-ExtShort $bad[0].Name 160)"; continue }
        Write-ExtTier0 $Id "[step $Steps] covered by tests/extension-check.js (fake vscode, run whole above): $($hit.Count) check(s) ok, e.g. '$(Get-ExtShort $hit[0].Name)'"
    }
}

function Assert-ExtSource([string]$Id, [string]$Steps, $Literals) {
    $src = Get-ExtSource
    foreach ($s in $Literals) {
        # a drift guard only: silent when the text the step reads is still there, a FAIL when it is gone (never a PASS)
        if ($src.IndexOf($s, [StringComparison]::Ordinal) -lt 0) { Write-RealFail $Id "[step $Steps] the text the step reads is gone from extension/*.js: $s" }
    }
}

function Invoke-ExtCover([string]$Id) {
    $spec = $script:ExtSpecs[$Id]
    $run = Get-ExtRun
    if (-not $script:ExtRunShown) {
        $script:ExtRunShown = $true
        $ok = $run.Node -and $run.Exit -eq 0 -and $run.Lines.Count -gt 0 -and $run.Summary -match ' 0 failed'
        if ($ok) { Write-ExtTier0 $Id "node tests/extension-check.js ran whole: exit $($run.Exit), $($run.Lines.Count) checks, '$($run.Summary)'" }
        else { Write-RealFail $Id "node tests/extension-check.js did not pass: exit $($run.Exit), $($run.Lines.Count) checks, '$($run.Summary)'" }
    }
    if (-not $run.Node) { Write-RealFail $Id 'node is not on PATH'; return }
    Assert-ExtChecks $Id $spec.Steps $spec.Checks
    if ($spec.Src) { Assert-ExtSource $Id $spec.Steps $spec.Src }
    if ($spec.Extra) { & $spec.Extra $Id $spec }
    if ($spec.Hand) { Write-RealHand $Id $spec.Hand }
}

# --- the scenarios' specs -----------------------------------------------------------

$script:ExtSpecs = [ordered]@{}
$G = 'extension-host-stub'

$script:ExtSpecs["$G.1"] = @{ Steps = '281'; What = 'chip on a chat idle in a tab brings its tab forward: reveal by session, no new process, second-group focus message'
    Checks = @('an open the chat has a tab for: that tab brought forward, nothing closed', 'a revealed tab in front of a group not the one in use: that group focused, and logged', 'a revealed tab behind another in its own group: left',
        'the focus moving nothing, or refused', 'pick: open, and its one tab here - brought forward, nothing asked', 'Reload Webviews and the side bar.s focus are gone')
    Src = @('revealed, but in front: ', 'revealed: its tab in front (', 'group, column ')
    Hand = 'the real tab group taking focus, Claude Code''s own reveal, and the claude.exe pid (and its sessions/ file) staying the same: the stand-in only proves a reveal calls no launch' }

$script:ExtSpecs["$G.2"] = @{ Steps = '282'; What = 'chip on a chat with no process opens a new tab from disk, logs new, says nothing about two places'
    Checks = @('a tab: none open - one open, loaded from disk, nothing closed', 'pick: closed - opened from disk, and logged', 'but not when a tab here showed it, when no process held it, nor when another window.s held it')
    Src = @("tabGrew(before) ? 'new' : 'revealed'", "' -> ' + outcome")
    Hand = 'a real tab appearing' }

$script:ExtSpecs["$G.3"] = @{ Steps = '284'; What = 'Show it on a stale tab with a title over 25 characters: matched by the 24-character label, no other tab closed'
    Checks = @('a stale tab whose label the Claude extension shortened - closed and opened again', 'tab label: 25 characters stay whole, 26 are cut to 24 and an ellipsis',
        'two chats of one shortened label, the other one.s tab in front: never closed, and says so', 'an editor that is no Claude tab is never closed, whatever its title')
    Src = @('not closed: active tab ')
    Extra = {
        param($Id, $Spec)
        $sb = New-RealSandbox 'label-long' -NoTool
        $o = Invoke-ExtHarness $sb 'label' @{ title = 'A chat title that is well over twenty-five characters' }
        if ($o.Failed) { Write-RealFail $Id $o.Why; return }
        $null = Assert-RealCheck $Id ($o.len -eq 25 -and $o.last -eq 8230 -and $o.short.Length -eq 25 -and $o.empty -eq 'Claude Code') "the real _claudeTabLabel: a long title is 24 characters and an ellipsis ($($o.len) long), 25 stays whole, none is 'Claude Code'"
    }
    Hand = 'the real label truncation by Claude Code' }

$script:ExtSpecs["$G.4"] = @{ Steps = '290'; What = 'lockEditorGroups: a Claude-only group is unlocked, a file tab''s group and a user setting of true are left locked, with the log line'
    Checks = @('group: unlocked only when it holds Claude tabs alone', 'group: claudeCode\.lockEditorGroups set true is the user.s choice, and left locked', 'a tab in a group holding other editors: the group left as it is',
        'group: the one holding the chat.s tab, and only while it is the active group', 'an unlock that fails is logged, never thrown')
    Src = @('group left locked: claudeCode.lockEditorGroups is set true', 'workbench.action.unlockEditorGroup')
    Hand = 'the real lock state of Claude Code''s group' }

$script:ExtSpecs["$G.5"] = @{ Steps = '291'; What = 'a chat working in the side bar: no tab, the window says so, the log says not opened'
    Checks = @('an open working in a process of this window, and no tab here of its title: not opened', 'says: working outside the tabs - not opened', 'an open held working here, with two tabs of its label, or of no title')
    Src = @('not opened - working here outside the tabs')
    Hand = 'a real long turn in a side-bar chat (and sessions/ keeping one file for it)' }

$script:ExtSpecs["$G.6"] = @{ Steps = '294'; What = 'Chat Manager: Open chat... lists the chats at once, newest first, by title, with age, state words and the folder in a multi-root window'
    Checks = @('pick: every folder.s <GUID>\.jsonl, newest first', 'pick: the chats listed, newest first, each by its title, the side and empty ones left out', 'pick: a rename first, the newest; then the newest ai-title',
        'pick: a side transcript, and a small one holding no message, are left out', 'pick: the age, as Get-ChatAge gives it', 'pick: the age and what runs it beside it, nothing for closed; and the folder, in a multi-root window',
        'pick: a codicon for what runs it', 'pick: titles slow to read - listed at once by id')
    Src = @() }

$script:ExtSpecs["$G.7"] = @{ Steps = '295'; What = 'Open chat... on each kind of chat: closed, in a tab, idle in the side bar (Cancel / Open here too), working, in a terminal, a queued run going in'
    Checks = @('pick: closed - opened from disk, and logged', 'pick: open, and its one tab here - brought forward, nothing asked', 'pick: open idle elsewhere in VS Code, no tab here - asked, with Open here too and Cancel; Cancel opens nothing',
        'pick: Open here too - opened', 'pick: working - refused and told to open it once it finishes', 'pick: in a terminal - refused, and said', 'pick: a queued prompt going into it \(a print-mode run\) - refused as running, not as a terminal')
    Src = @("' -> ' + outcome")
    Hand = 'sessions/ never getting a second file for a working chat (needs a real process)' }

$script:ExtSpecs["$G.8"] = @{ Steps = '302'; What = 'a Cline tab is never closed or taken for a chat; its viewType never reaches the log'
    Checks = @('a Claude tab: the Claude extension.s panel only - never Cline.s', 'an editor that is no Claude tab is never closed', 'group: unlocked only when it holds Claude tabs alone - never a mixed one', 'a tab in a group holding other editors: the group left as it is')
    Src = @('claude-dev.TabPanelProvider', 'a Claude tab: viewType ')
    Extra = {
        param($Id, $Spec)
        $sb = New-RealSandbox 'tabs-cline' -NoTool
        $o = Invoke-ExtHarness $sb 'tabs'
        if ($o.Failed) { Write-RealFail $Id $o.Why; return }
        $lg = @($o.logged)
        $null = Assert-RealCheck $Id ((-not $o.cline) -and $o.claude -and (-not $o.text) -and $lg.Count -eq 1 -and $lg[0] -match 'viewType mainThreadWebview-claudeVSCodePanel' -and -not ($lg -join ' ' -match 'claude-dev')) "the real isClaudeTab: Cline's claude-dev.TabPanelProvider is no Claude tab, a claudeVSCodePanel is, a text tab is not; the log names only the Claude viewType ($($lg -join ' | '))"
    }
    Hand = 'a real Cline install and its tab in the group' }

$script:ExtSpecs["$G.9"] = @{ Steps = '303'; What = 'two chats of one 24-character label: chip and picker refuse a working one, Open here too only reveals, Show it leaves the tab and says to close it'
    Checks = @('label: shared where another chat of the folder has the same title, or the same first 24 characters', 'label shared: a stale tab of that label is never closed - stale, and says so; a label of its own is closed and opened again',
        'label shared: a revealed tab of that label is not brought forward, and logged', 'label shared: an open held working here', 'label shared: a pick working, or open')
    Src = @('another chat of its folder has that label', "' -> ' + outcome", 'not opened - working here outside the tabs')
    Hand = 'the real tab labels Claude Code gives two renamed chats' }

$script:ExtSpecs["$G.10"] = @{ Steps = '305'; What = 'the picker re-reads after its question: a turn started elsewhere meanwhile reads working -> refused'
    Checks = @('pick: read again after the question, and again right before the open')
    Src = @("' -> ' + outcome") }

$script:ExtSpecs["$G.11"] = @{ Steps = '315'; What = 'Open chat... across two windows: open in another window, Show it there hands over, a working chat handed, own side bar, tab closed mid-question'
    Checks = @('hand: working in another window, no tab here - handed to that window through data/open-request', 'hand: open idle in another window - asked, Show it there handing it over', 'hand: held in this window outside its tabs',
        'hand: Show it there, the chat since in this window.s side bar', 'hand: Show it there, the chat closed since - opened here from disk', 'hand: data/open-request that cannot be written',
        'proc: the picker says where - in this window, in another window', 'proc: the program.s answer by pid', 'proc: a chat.s place - every panel here')
    Src = @("'handed to ' + hosts", 'in another window')
    Hand = 'two real VS Code windows on one folder (B really bringing its tab forward; A''s log reading handed to <B pid>, B''s revealed)' }

$script:ExtSpecs["$G.12"] = @{ Steps = '317'; What = 'the queue in the status bar: a real chatq -At 16:05 job read by the extension, watcher stopped, the click, an empty queue'
    Checks = @('queue: the item from data/ - none before anything is queued', 'queue: the item.s words, the board.s - next, after #seq, a time today, a weekday before one later', 'queue: a wait of no time in the board.s words', 'queue: a click opens data/queue\.md in the Markdown preview')
    Src = @('watcher stopped', 'chatManager.showQueue')
    Extra = {
        param($Id, $Spec)
        $sb = New-RealSandbox 'queue-status'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Queued for later'
        $cmd = @"
`$d = Join-Path `$script:ChatRoot 'data'
`$null = New-Item -ItemType Directory -Path `$d -Force
`$lk = [System.IO.File]::Open((Join-Path `$d 'watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '$($chat.Id)' -Prompt 'run this later' -At 16:05 *> `$null } finally { `$lk.Dispose() }
`$jobs = @(Get-ChildItem -LiteralPath (Join-Path `$d 'queue') -Filter '*.json' -File | ForEach-Object { [IO.File]::ReadAllText(`$_.FullName) | ConvertFrom-Json })
'RESULT ' + (@{ jobs = `$jobs.Count; state = [string]`$jobs[0].state; notBefore = [string]`$jobs[0].notBefore; data = [string]`$d; board = (Test-Path -LiteralPath (Join-Path `$d 'queue.md')) } | ConvertTo-Json -Compress)
"@
        $r = Invoke-RealPs $sb 'queue-at' $cmd -TimeoutSec 180
        $m = [regex]::Match($r.Out, 'RESULT (\{.*\})')
        if (-not $m.Success) { Write-RealFail $Id "chatq -At produced no RESULT: exit $($r.Exit) err: $(Get-ExtShort (($r.Err + ' ' + $r.Out) -replace '\s+', ' ') 300)"; return }
        $q = $m.Groups[1].Value | ConvertFrom-Json
        $null = Assert-RealCheck $Id ($q.jobs -eq 1 -and $q.state -eq 'queued' -and $q.notBefore -and $q.board) "chatq -At 16:05 queued one job with a notBefore ($($q.notBefore)) and data/queue.md was written"
        $h = Invoke-ExtHarness $sb 'queue' @{ tool = $sb.Tool }
        if ($h.Failed) { Write-RealFail $Id $h.Why; return }
        $null = Assert-RealCheck $Id ($h.up -match '^\$\(clock\) 1 \S+ ((Sun|Mon|Tue|Wed|Thu|Fri|Sat) )?16:05$' -and $h.shown -and $h.command -eq 'chatManager.showQueue') "the status bar item reads the real job file: '$($h.up -replace '[^ -~]', '.')', shown, a click runs chatManager.showQueue"
        $null = Assert-RealCheck $Id ($h.tooltip -match 'the next one sends at') "its tooltip promises the send time ($(Get-ExtShort $h.tooltip 80))"
        $null = Assert-RealCheck $Id ($h.down -match '1 \S+ watcher stopped$') "the watcher's lock reported down (the harness sets lockHeld false, as chatqrun -Stop leaves it): '$($h.down -replace '[^ -~]', '.')'"
        $bd = Join-Path $sb.Data 'queue.md'
        $null = Assert-RealCheck $Id ($h.click -eq 'shown' -and @($h.cmds).Count -eq 1 -and @($h.cmds)[0] -eq "markdown.showPreview:$bd") "the click opens the real board data/queue.md in the Markdown preview ($(@($h.cmds) -join ','))"
        $null = Assert-RealCheck $Id ($h.after -eq 'hidden' -and -not $h.afterShown) "the queue empty, the item goes ('$($h.after)')"
    }
    Hand = 'every real VS Code window showing the item within 5 s, a click on the real status bar, a real chatqrun -Stop and its "after #n, waits for you to leave its tab" wording on the item' }

$script:ExtSpecs["$G.13"] = @{ Steps = '319'; What = 'a deleted chat''s tab: chatrm writes a closeTabs the window takes as its own; nothing is left behind in the project folder'
    Checks = @('deleted chat.s tab: its one Claude tab here closed, in front too, and then the reload ask, saying so', 'deleted chat.s tab: a twin label here - left, said in one notice', 'deleted chat.s tab: several deleted at once',
        'deleted chat.s tab: another window.s entry does nothing here', 'deleted chat.s tab: the chat working - left, and said')
    Src = @("its tab ' + JSON.stringify(label)", 'closeTabs')
    Extra = {
        param($Id, $Spec)
        Invoke-ExtCloseTabs $Id '319' 'real-ext-throwaway' 'Throwaway chat in a titled tab' $false
    }
    Hand = 'the overlay''s delete (native) asking the same; the tab closing in about 4 s and a real Claude Code writing the deleted chat back from it (watch the real project folder for 20 s); the overlay row itself and its done line dim; the window asking Reload; two real windows each closing their own' }

$script:ExtSpecs["$G.14"] = @{ Steps = '320'; What = 'a chat with a title over 25 characters deleted: its entry carries the 24-character label, another open chat is left (no fork relationship is modelled)'
    Checks = @('close request: twin labels - the fork.s own panel revealed and closed, the original.s tab left, answered closed', 'close request: the fork.s tab already in front - stepped off, revealed, closed; the original.s left',
        'close request: no panel here - the open makes a new tab, closed again; unsure, said, answered', 'an archived chat.s tab: closed as a deleted one.s, logged')
    Src = @("its tab ' + JSON.stringify(req.label)")
    Extra = {
        param($Id, $Spec)
        Invoke-ExtCloseTabs $Id '320' 'real-ext-fork' 'A forked chat whose title is far over twenty-five characters' $true
    }
    Hand = 'a real fork and its original (here only a second, unrelated chat stays), real tabs; the done line dim on the overlay row; a tab flashing and the unsure warning when the fork''s tab was closed first' }

$script:ExtSpecs["$G.15"] = @{ Steps = '323'; What = 'a chat hidden by its head: no tab, Open in a terminal offered, claude --resume run in its folder, Not now, no terminal once a queued run is in'
    Checks = @('the open chip on a chat hidden by its head: no blank tab', 'and .Not now.: no terminal', 'the terminal offer: taken minutes later', 'Show it on a chat hidden by its head')
    Src = @("'Open in a terminal'", "'Not now'")
    Hand = 'a real terminal running the real claude --resume' }

$script:ExtSpecs["$G.16"] = @{ Steps = '324'; What = 'after + New chat''s first run the window names the chat and offers no reload'
    Checks = @('a new chat says so, and that no reload shows it', 'a new chat a run started, in a window open on its folder: said, with no reload offered', 'and the new chat a run started too - no reload would list it anyway')
    Src = @('was started in this folder') }

$script:ExtSpecs["$G.17"] = @{ Steps = '327'; What = 'the tab opens by claude-vscode.editor.open, pinned to a tab, in a Claude group or the active one, preferredLocation never rewritten'
    Checks = @('the open: editor.open with the chat id, no prompt, a column, no group, fullEditor false, pinned to a tab', 'the column, as primaryEditor.open picks it', 'a tab: none open - one open, loaded from disk', 'a Claude extension before 2.1.281, or of no version', 'tab: claudeCode\.preferredLocation unset - asked')
    Src = @('claude-vscode.editor.open', "programmatic: 'pin-to-panel'")
    Hand = 'the header (title, Session history, New session) Claude Code draws on the tab' }

$script:ExtSpecs["$G.18"] = @{ Steps = '330'; What = 'Show it on a stale tab closes it and opens it again with the chat''s title'
    Checks = @('a stale tab brought forward, with the chat.s title - closed and opened again', 'and the column worked out again for the second open', 'a stale tab whose label the Claude extension shortened - closed and opened again')
    Src = @('its tab closed')
    Hand = 'the real header on the reopened tab' }

$script:ExtSpecs["$G.19"] = @{ Steps = '342'; What = 'Show it after an auto-continue run is worded: chatq continued ... after the usage limit reset'
    Checks = @('message\(\): a run auto-continue made is worded as one - Show it, or Reload where it cannot be shown', 'says: Show it, for a run it can show fresh')
    Src = @("'chatq continued ' + name(req) + ' after the usage limit reset")
    Hand = 'a real usage limit' }

$script:ExtSpecs["$G.20"] = @{ Steps = '353'; What = 'keepSessionSettings off: the new tab holds /effort ultracode, the notice names /effort max and the Ctrl+Enter wording; no pre-fill after a manual open'
    Checks = @('effort: the pre-fill - /effort ultracode where Ultracode was on', 'effort: the word - naming the chat and what the reopen lost; pre-filled', 'effort: the key the word names - Ctrl\+Enter', 'effort: the chat put back, asked, and Open chat clicked late',
        'effort: the live view.s Open chat - no process of the chat: the pre-fill given', 'effort: Show it.s close and reopen - the reopen alone given the pre-fill')
    Src = @('/effort ultracode')
    Hand = 'the real input box holding the text, and a real Ctrl+Enter' }

$script:ExtSpecs["$G.21"] = @{ Steps = '354'; What = 'Show it right after Restart Extension Host vs Reload Window: restart / reload told, judged only, nothing ended vs the usual'
    Checks = @('an extension-host restart told from a reload', 'each activation keeps its session id in workspaceState', 'held for restartHold \(30 s\) after a restart', 'Show it within 30 s of an extension-host restart, a new tab come up: the second check only judges',
        'and after a reload, or past the 30 s', 'the restart.s word: in a new tab, nothing ended')
    Src = @('this extension host: ', 'judged only, nothing ended')
    Extra = {
        param($Id, $Spec)
        $sb = New-RealSandbox 'host-start' -NoTool
        $o = Invoke-ExtHarness $sb 'hoststart'
        if ($o.Failed) { Write-RealFail $Id $o.Why; return }
        $s = @($o.seq)
        $lg = @($o.logged)
        $null = Assert-RealCheck $Id ($s.Count -eq 3 -and $s[0] -eq 'unknown' -and $s[1] -eq 'restart' -and $s[2] -eq 'reload' -and $lg[1] -eq 'this extension host: restart' -and $lg[2] -eq 'this extension host: reload') "the real noteHostStart: first start unknown, the same window session id a restart, a new one a reload; the log says so ($($lg -join ' | '))"
        $null = Assert-RealCheck $Id ($o.heldRestart -and -not $o.heldRestartLate -and -not $o.heldReload) 'a new tab is held for 30 s after a restart (judged only), never after a reload or past the 30 s'
    }
    Hand = 'the real Developer: Restart Extension Host and Reload Window commands' }

$script:ExtSpecs["$G.22"] = @{ Steps = '355'; What = 'a handover''s watch tab never brought back: 600 s after the run the chat is put back without it and Open chat is asked'
    Checks = @('a watch tab kept but never brought back: the chat waits for it tabHold from the run.s end', 'and that tab shown after it: its panel back', 'a watch tab brought back before tabHold', 'a watch tab closed before tabHold', 'tabHold counts from the first look past restoreHold')
    Src = @('its watch tab not brought back in ')
    Hand = 'the 600 s wait itself (the fake-timer run is in the Tier 0 checks above; a constant compare is no proof of it firing) and the real log line' }

$script:ExtSpecs["$G.23"] = @{ Steps = '358'; What = 'the spawn hook carries Ultracode into a chat picked by hand within 30 minutes of a queued run'
    Checks = @('carry: a launch of the armed chat - --resume=<id>', 'carry: the chat put back by no open of chatq.s - asked, or its live view left up - armed as the run ends', 'carry: every launch of a chat noted')
    Src = @("' ended, the chat not opened again: '", "'carried ' + carriedText(got)")
    Hand = 'the 30 min carry itself (its firing is the Tier 0 checks above, not a constant compare); Claude Code''s real launch from another tab''s Session history, and the effort chip showing Ultracode' }

$script:ExtSpecs["$G.24"] = @{ Steps = '359'; What = 'Show it after /effort ultracode and max: the reopen launch takes both through the spawn hook, empty input, no notice, log spawn: carried'
    Checks = @('carry: Show it.s reopen, its new tab beside the side bar.s copy', 'carry: planned - the setting on and the hook in: both lost, nothing to pre-fill', 'effort: Show it.s close and reopen', 'carry: a launch of the armed chat')
    Src = @("'carried ' + carriedText(got)", "carriedText(lost) + ' carried'")
    Hand = 'a real launch through the hook, the effort chip, and the ultra_effort_enter record of the first turn' }

$script:ExtSpecs["$G.25"] = @{ Steps = '360'; What = 'a chat put back after a handover, and the live view''s Open chat: the same carry'
    Checks = @('carry: the chat put back, its launch not come yet', 'effort: the chat put back after a handover - the pre-fill given, and said', 'carry: Show it.s reopen, its new tab beside the side bar.s copy', 'effort: the live view.s Open chat')
    Src = @("carriedText(lost) + ' carried'")
    Hand = 'a real launch' }

$script:ExtSpecs["$G.26"] = @{ Steps = '361'; What = 'the carry is one chat''s: another chat''s launch right after goes through as it came, with no spawn line'
    Checks = @('carry: another chat.s launch, one of no chat, --resume with no id', 'carry: every launch of a chat noted', 'effort: the chip.s open and the picker.s, Ultracode and max in the transcript - no prompt, nothing said')
    Src = @("'nothing carried'")
    Hand = 'Claude Code''s own chat list' }

$script:ExtSpecs["$G.27"] = @{ Steps = '363'; What = 'chatManager.keepSessionSettings false: the input holds /effort ultracode and the notice names /effort max'
    Checks = @('effort: the word - naming the chat and what the reopen lost; pre-filled', 'carry: planned - the setting on and the hook in: both lost, nothing to pre-fill; off, or no hook to be had: the pre-fill as before', 'carry: deactivate puts spawn back and drops every arm; chatManager\.keepSessionSettings declared')
    Src = @('keepSessionSettings')
    Hand = 'the real input box holding /effort ultracode (the declaration in package.json is only checked by the Tier 0 deactivate check above)' }

$script:ExtSpecs["$G.28"] = @{ Steps = '364'; What = 'a WSL or SSH window: nothing carried, the pre-fill as before, no spawn lines'
    Checks = @('carry: a remote window - not planned: the pre-fill as before')
    Src = @('vscode.env.remoteName')
    Hand = 'a real WSL or SSH window' }

$script:ExtSpecs["$G.29"] = @{ Steps = '365'; What = 'the spawn hook goes in at activation, right after the activated line, before Claude Code brings its tabs back'
    Checks = @('carry: the spawn hook - in once, as the module.s spawn', 'carry: deactivate puts spawn back')
    Src = @('spawn hook in: Ultracode and a session-only level go into a chat chatq opens again')
    Hand = 'a real window reload: the log reading spawn hook in right after activated (activate() itself is not run here, the order in the source is no proof)' }

$script:ExtSpecs["$G.30"] = @{ Steps = '366'; What = 'a tab only revealed: carried if Claude Code launches, else after 60 s "no launch of it within 60 s" and both commands named'
    Checks = @('carry: no launch within timing\.carryWait - the arm gone, nothing carried, logged', 'carry: no launch of the reopened chat - nothing said until the arm goes, then both named to type', 'carry: the chat put back by no open of chatq.s, and no launch of it within timing\.putBackWait')
    Src = @(': no launch of it within ')
    Hand = 'the 60 s no-launch line firing in a real window (Tier 0 checks above cover it with fake timers); whether the real Claude Code starts its process when a kept tab is revealed' }

$script:ExtSpecs["$G.31"] = @{ Steps = '367'; What = 'stale Ultracode is not carried: only the level is, the log says carried effort max'
    Checks = @('effort: bounded by the launch of the chat.s process', 'effort: the chat.s own session-only settings', 'Ultracode, no prompt typed since', 'effort: Show it.s close and reopen')
    Src = @("'effort ' + got.effort")
    Hand = 'the real effort chip showing Max alone' }

# --- chatrm against the extension's closeTabsOf ----------------------------------------

function Invoke-ExtCloseTabs([string]$Id, [string]$Steps, [string]$BoxName, [string]$Title, [bool]$Fork) {
    $sb = New-RealSandbox $BoxName
    Use-RealStubs $sb
    $null = Set-RealSeams $sb
    $lab = Invoke-ExtHarness $sb 'label' @{ title = $Title }
    if ($lab.Failed) { Write-RealFail $Id $lab.Why; return }
    if ($Fork) { $null = Assert-RealCheck $Id ($lab.len -eq 25 -and $lab.last -eq 8230) "[step $Steps] the label the extension gives a title over 25 characters is 24 of them and an ellipsis" }
    $chat = New-RealChat $sb -Title $Title -Prompts @('first', 'second')
    $other = New-RealChat $sb -Title 'The original that stays open' -Prompts @('keep me')
    $cwd = $chat.Cwd.Replace("'", "''")
    $out = $sb.Out.Replace("'", "''")
    $cmd = @"
`$dir = Join-Path `$script:ChatRoot 'data\open-tabs'
`$reload = Join-Path `$script:ChatRoot 'data\reload-request'
`$null = New-Item -ItemType Directory -Path `$dir -Force
`$start = [DateTimeOffset]::new((Get-Process -Id `$PID).StartTime).ToUnixTimeMilliseconds()
`$tabs = @(
    [ordered]@{ sessionId = '$($chat.Id)'; cwd = '$cwd'; label = '$($lab.label)' },
    [ordered]@{ sessionId = '$($other.Id)'; cwd = '$cwd'; label = 'The original that stays open' })
`$o = [ordered]@{ v = 1; pid = `$PID; started = `$start; window = 'winSandbox'; tabs = `$tabs }
[System.IO.File]::WriteAllText((Join-Path `$dir "`$PID.json"), (`$o | ConvertTo-Json -Compress -Depth 5), (New-Object System.Text.UTF8Encoding `$false))
`$cnt = { param(`$id) @(Get-ChildItem -LiteralPath (Join-Path `$env:CLAUDE_CONFIG_DIR 'projects') -Recurse -Force -EA SilentlyContinue | Where-Object { `$_.Name -like "*`$id*" }).Count }
`$before1 = & `$cnt '$($chat.Id)'
chatrm '$($chat.Id)' -Force -NoWait *> `$null
Copy-Item -LiteralPath `$reload -Destination '$out\req-chatrm.json' -Force
Remove-Item -LiteralPath `$reload -Force
`$dl = (Get-Date).AddSeconds(30)
do { `$left = & `$cnt '$($chat.Id)'; if (`$left -eq 0) { break }; Start-Sleep -Milliseconds 300 } while ((Get-Date) -lt `$dl)
Start-Sleep -Seconds 2
`$left = & `$cnt '$($chat.Id)'
`$keep = Test-Path -LiteralPath '$($other.Path.Replace("'", "''"))'
'RESULT ' + (@{ hostPid = `$PID; before1 = `$before1; left = `$left; keep = `$keep } | ConvertTo-Json -Compress)
"@
    $r = Invoke-RealPs $sb 'chatrm-tabs' $cmd -TimeoutSec 240
    $m = [regex]::Match($r.Out, 'RESULT (\{.*\})')
    if (-not $m.Success) { Write-RealFail $Id "[step $Steps] chatrm in the sandbox produced no RESULT: exit $($r.Exit) err: $(Get-ExtShort (($r.Err + ' ' + $r.Out) -replace '\s+', ' ') 400)"; return }
    $q = $m.Groups[1].Value | ConvertFrom-Json
    $null = Assert-RealCheck $Id ($q.before1 -ge 1 -and $q.left -eq 0 -and $q.keep) "[step $Steps] chatrm removed the chat: it had files before ($($q.before1)), none is left once they settle (no real Claude Code writes back here), the original is untouched"
    $a = Invoke-ExtHarness $sb 'closetabs' @{ request = (Join-Path $sb.Out 'req-chatrm.json'); hostPid = $q.hostPid; title = $Title }
    if ($a.Failed) { Write-RealFail $Id $a.Why; return }
    $null = Assert-RealCheck $Id ($a.kind -eq 'deleted' -and $a.all -eq 1 -and $a.mine -eq 1 -and $a.entry.sessionId -eq $chat.Id -and $a.entry.label -eq $a.wantLabel -and $a.entry.title -eq $Title -and -not $a.hasSession) "[step $Steps] chatrm's request: one closeTabs entry for the window that held the chat as a tab, its label the extension's own ($($a.wantLabel.Length) chars), taken by the extension's closeTabsOf for that host; the original's tab is not in it"
}

# --- the scenarios ---------------------------------------------------------------

$S = [ordered]@{}
foreach ($k in $script:ExtSpecs.Keys) {
    $S[$k] = @{ What = "[step $($script:ExtSpecs[$k].Steps)] $($script:ExtSpecs[$k].What)"; Run = [scriptblock]::Create("Invoke-ExtCover '$k'") }
}

# --- the extension's own start of the overlay, the real exes ------------------------

function Invoke-ExtAutoStart([string]$Id, [bool]$AutoStart) {
    # startOverlay as at activation: the real chatq-cli and chatq-overlay.exe on
    # a sandbox tool folder, the panel cloaked, no tray icon, nothing in front
    . (Join-Path $script:RealKitDir 'rig-exe.ps1')
    $from = Get-RigExeFolder -Repo $script:RealRoot
    $overlay = if ($from) { Join-Path $from 'chatq-overlay.exe' }
    if (-not $overlay -or -not (Test-Path -LiteralPath $overlay)) { Write-RealHand $Id 'no chatq-overlay.exe beside the built exes (CHATQ_RIG_BIN, native\target\release)'; return }
    $sb = New-RealSandbox $Id
    Use-RealStubs $sb
    $ver = [regex]::Match([System.IO.File]::ReadAllText((Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''([^'']+)''').Groups[1].Value
    $dir = Join-Path $sb.Tool "bin\$ver\x86_64-pc-windows-msvc"
    $null = New-Item -ItemType Directory -Path $dir -Force
    Copy-Item -LiteralPath $overlay -Destination $dir
    $cfg = [ordered]@{ overlay = [ordered]@{ autoStart = $AutoStart; hotkey = 'none'; liveUsage = $false; copilotUsage = $false; codexUsage = $false; antigravityUsage = $false; serviceStatus = $false; leakGB = 0 } }
    [System.IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), ($cfg | ConvertTo-Json -Depth 5), $script:RealUtf8)
    $vars = Get-ExtEnv $sb
    $vars['APPDATA'] = Join-Path $sb.Home 'AppData\Roaming'
    $vars['LOCALAPPDATA'] = Join-Path $sb.Home 'AppData\Local'
    $vars['CHATQ_CLI_TEST_ROOT'] = $null
    $lock = Join-Path $sb.Data 'overlay.lock'
    $held = {
        if (-not (Test-Path -LiteralPath $lock)) { return $false }
        try { $fs = [System.IO.File]::Open($lock, 'Open', 'ReadWrite', 'None'); $fs.Dispose(); return $false } catch { return $true }
    }
    $pidFile = Join-Path $sb.Data 'overlay.pid'
    try {
        $js = Join-Path $sb.Out 'ext-harness.js'
        [System.IO.File]::WriteAllText($js, $script:ExtHarnessJs, $script:RealUtf8)
        $af = Join-Path $sb.Out 'h-overlaystart.arg.json'
        [System.IO.File]::WriteAllText($af, (@{ tool = $sb.Tool } | ConvertTo-Json -Compress), $script:RealUtf8)
        $r = Invoke-RealCmd -Sandbox $sb -Name 'h-overlaystart' -File (Get-ExtNode) -Arguments @($js, $script:RealRoot, 'overlaystart', $af) -TimeoutSec 90 -Env $vars
        $m = [regex]::Match($r.Out, '(?m)^RESULT (\{.*\})\s*$')
        if (-not $m.Success) { Write-RealFail $Id "harness: exit $($r.Exit) $(Get-ExtShort (($r.Out + ' ' + $r.Err) -replace '\s+', ' ') 300)"; return }
        $o = $m.Groups[1].Value | ConvertFrom-Json
        $said = "$($o.said) ($(@($o.logged) -join ' | '))"
        $end = [DateTime]::UtcNow.AddSeconds($(if ($AutoStart) { 30 } else { 5 }))
        while ([DateTime]::UtcNow -lt $end -and -not (& $held)) { Start-Sleep -Milliseconds 200 }
        if ($AutoStart) {
            $null = Assert-RealCheck $Id ($o.said -eq 'started' -and (& $held)) "auto-start on: startOverlay says started and the sandbox's overlay holds its lock - $said"
        }
        else {
            $null = Assert-RealCheck $Id ($o.said -eq 'off' -and -not (& $held) -and -not (Test-Path -LiteralPath $pidFile)) "auto-start off: startOverlay says off and no overlay starts - $said"
        }
    }
    finally {
        if (& $held) {
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'overlay-cmd'), [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffffffZ', [Globalization.CultureInfo]::InvariantCulture) + " stop`n")
            $end = [DateTime]::UtcNow.AddSeconds(20)
            while ([DateTime]::UtcNow -lt $end -and (& $held)) { Start-Sleep -Milliseconds 200 }
            if (& $held) {
                # only the pid its own file names, and only if its exe is this sandbox's
                $p = Get-Process -Id ([int][System.IO.File]::ReadAllText($pidFile).Trim()) -EA SilentlyContinue
                if ($p -and $p.Path -and $p.Path.StartsWith($sb.Root, [StringComparison]::OrdinalIgnoreCase)) { Stop-Process -Id $p.Id -Force }
                Write-RealFail $Id 'the overlay did not stop when asked'
            }
        }
    }
}

$S['overlay-autostart.1'] = @{ What = 'the extension starts the overlay, auto-start on: the real exes, cloaked'; Run = { Invoke-ExtAutoStart 'overlay-autostart.1' $true } }
$S['overlay-autostart.2'] = @{ What = 'the extension starts nothing with auto-start off'; Run = { Invoke-ExtAutoStart 'overlay-autostart.2' $false } }

exit (Invoke-RealScenarios -Name 'real-ext' -Scenarios $S -Only $Only -List:$List -Real:$Real)
