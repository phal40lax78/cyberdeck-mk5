// Checks extension/extension.js's parts with the vscode module stubbed out:
// which window a request is for, what it says, when it acts without asking,
// how it shows a chat fresh - the plan, and the commands each way runs - how
// the overlay's open chip opens one, which files it watches, and when it
// starts the overlay. Each decides whether - or how - a chat is shown, and
// each fails silently when wrong.
//
//     node tests/extension-check.js
// or, with no node on the machine, VS Code's own Electron:
//     $env:ELECTRON_RUN_AS_NODE = 1; & "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe" tests/extension-check.js
//
// The exit code is the number of failed checks.
const Module = require('module');
const path = require('path');
const folders = [{ uri: { fsPath: path.resolve('/work/projA') } }];
// the settings, by 'section.key': '' for anything unset, as VS Code's get
// hands back a default, and inspect saying where a value was set
const cfgVals = {};
let claudeHere = false;
// the Claude extension's version, as its package.json says it
let claudeVer = '2.1.283';
let oldHere = false;
// this extension under its ID before 0.11.20, installed beside it
let renamedHere = false;
// this extension's own ID, the manifest's publisher.name: always installed,
// as VS Code's getExtension finds the asking extension - so a guard for
// another ID that matched this one would leave every activation here empty.
// No packageJSON: the safe-restart checks read a version from the list on
// disk alone, as an API that knew none
const selfManifest = require(path.join(__dirname, '..', 'extension', 'package.json'));
const selfId = selfManifest.publisher + '.' + selfManifest.name;
class TabInputWebview { constructor(viewType) { this.viewType = viewType; } }
class TabInputText { constructor(uri) { this.uri = uri; } }
// what the extension writes to its output channel, without the time
const logged = [];
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec + '.' + k in cfgVals ? cfgVals[sec + '.' + k] : ''),
            inspect: (k) => (sec + '.' + k in cfgVals ? { key: k, globalValue: cfgVals[sec + '.' + k] } : { key: k })
        }),
        workspaceFolders: folders
    },
    // state.focused: the window has the keyboard, as a handover asks
    window: { createOutputChannel: () => ({ appendLine: (l) => logged.push(l.replace(/^\S+\s+/, '')), show() { } }), state: { focused: true } },
    commands: {},
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: {
        getExtension: (id) => (claudeHere && id === 'anthropic.claude-code' ? { id, packageJSON: { version: claudeVer } } :
            oldHere && id === 'phal40lax78.chat-manager-reload' ? { id } :
            renamedHere && id === 'redaechan.charlie-and-the-chat-factory' ? { id } :
            String(id).toLowerCase() === selfId.toLowerCase() ? { id: selfId } : undefined)
    },
    TabInputWebview, TabInputText
};
const load = Module._load;
Module._load = function (req) {
    if (req === 'vscode') return stub;
    return load.apply(this, arguments);
};
const ext = require(path.join(__dirname, '..', 'extension', 'extension.js'));
// The spawn hook that carries Ultracode and a level into a reopen goes into
// a stand-in for child_process: a test never hooks the real one. spawned:
// every launch's arguments, as the stand-in's own spawn got them
const fakeCp = { spawned: [], spawn(...a) { fakeCp.spawned.push(a); return { args: a }; } };
ext._carryIo.mod = fakeCp;
// The transcripts written here are dated 2026, before this test began: the
// extension host started at the epoch, and a launch is noted there too, so
// every record is of the chat's current process unless a check says when
// that one began
ext._carryIo.hostStart = 0;
ext._carryIo.now = () => 0;
// Every reload asked about is listed for the overlay (askReload): in the
// sandbox, never the real tool folder's data/, which the real overlay reads
const reloadData = path.join(__dirname, '.sandbox', 'ext-reload-data');
ext._reloadIo.dir = reloadData;
// Before any reload, and for a new install, the extension asks the script
// which chats of its window work (safe-restart.js). A test never runs that
// PowerShell - it would load the real tool folder's scripts - so the answer
// is nothing working here, unless a check says otherwise.
const safe = require(path.join(__dirname, '..', 'extension', 'safe-restart.js'));
const noWork = async () => ({ hostPid: process.pid, known: true, chats: [] });
const realHostWork = safe._hostWork;
// What a -EncodedCommand's last argument says.
const dec = (args) => Buffer.from(args[args.length - 1], 'base64').toString('utf16le');
safe._hostWork = noWork;
// Nor the chatq-cli that reads a registry entry's process (procFacts): a
// platform of no such look knows nothing of any process, unless a check
// hands it one. procRuns: the pids of every ask
const procRuns = [];
ext._procIo = { platform: () => 'test', run: async (pids) => { procRuns.push(pids); return null; } };
let failed = 0, total = 0;
// A run that ends before its summary fails: an await on what never comes,
// with nothing else holding the event loop, lets node exit 0 there, the
// checks after it never run. The summary alone sets the code.
let summed = false;
process.exitCode = 1;
process.on('exit', () => { if (!summed) console.log('  FAIL  the run ended before its summary, after ' + total + ' checks: an await nothing settled'); });
const check = (name, ok, detail) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (ok || detail === undefined ? '' : '  ' + detail));
};
check('a queued run asks to reload to show it', /queued prompt ran in "T"/.test(ext._message({ kind: 'ran', title: 'T' })));
check('an archive says archived', ext._message({ kind: 'archived', title: 'T' }).startsWith('Archived "T"'));
check('a request without a kind is a delete, as the old ones were', ext._message({ title: 'T' }).startsWith('Deleted "T"'));
const busyMsg = ext._message({ kind: 'deleted', title: 'T', busy: true });
check('a delete while a chat works says so, and does not ask to reload now',
    busyMsg.startsWith('Deleted "T".') && /still working/.test(busyMsg) && !/Reload to refresh/.test(busyMsg));
check('busy: null, as when it could not be judged, asks as before',
    ext._message({ kind: 'archived', title: 'T', busy: null }) === 'Archived "T". Reload to refresh the chat list?');
check('autoReload reloads after a quiet delete', ext._reloadsItself({ kind: 'deleted', busy: false }, true));
check('but never while a chat works', !ext._reloadsItself({ kind: 'deleted', busy: true }, true));
check('autoReload alone never reloads after a queued run', !ext._reloadsItself({ kind: 'ran' }, true, true, true));
check('a new chat says so, and that no reload shows it - Claude Code lists no chat claude -p started - but the chip\'s terminal does',
    /new chat, "T", was started in this folder/.test(ext._message({ kind: 'new', title: 'T' })) && /no reload shows it/.test(ext._message({ kind: 'new', title: 'T' })) &&
    !/Reload to pick it up/.test(ext._message({ kind: 'new', title: 'T' })));
check('and never reloads by itself for one - not with autoReload, nor on an away verdict',
    !ext._reloadsItself({ kind: 'new' }, true, true, true) && !ext._reloadsItself({ kind: 'new', away: true, busy: false }, false, true, true));
const ran = (x) => Object.assign({ kind: 'ran', away: true, busy: false }, x);
check('a queued run reloads itself when nobody is at the PC and nothing else works', ext._reloadsItself(ran({}), false, true, true));
check('which is the default, the setting unset', ext._reloadsItself(ran({}), false, undefined, true));
check('never with someone at the PC', !ext._reloadsItself(ran({ away: false }), false, true, true));
check('never while another chat works', !ext._reloadsItself(ran({ busy: true }), false, true, true));
check('never on what was not judged', !ext._reloadsItself(ran({ away: null }), false, true, true) &&
    !ext._reloadsItself(ran({ busy: null }), false, true, true) && !ext._reloadsItself({ kind: 'ran', busy: false }, false, true, true));
check('never with autoReloadAfterRun off', !ext._reloadsItself(ran({}), true, false, true));
check('and never in a window that is not exactly the judged folder', !ext._reloadsItself(ran({}), false, true, false));
check('exactly the folder: its one folder is the job\'s', ext._isExactlyMine({ cwd: path.resolve('/work/projA') }));
check('a folder inside it is not', !ext._isExactlyMine({ cwd: path.resolve('/work/projA/src') }));
folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
check('nor is a multi-root window, though the request is its', !ext._isExactlyMine({ cwd: path.resolve('/work/projA') }) &&
    ext._isMine({ cwd: path.resolve('/work/projA') }));
folders.pop();
check('the window whose folder it is', ext._isMine({ cwd: path.resolve('/work/projA') }));
check('a folder inside it', ext._isMine({ cwd: path.resolve('/work/projA/src') }));
check('not the sibling -Mobile folder', !ext._isMine({ cwd: path.resolve('/work/projA-Mobile') }));
const files = ext._signalFiles();
check('by default only this tool\'s own folder', files.length === 1 &&
    files[0] === path.join(ext._defaultFolder(require('os').homedir()), 'data', 'reload-request'), files.join());

// --- showing a chat fresh: the pure parts -------------------------------------
const SID = '11111111-1111-4111-8111-111111111111';
const plan = (req, v, c) => ext._plan(Object.assign({ kind: 'ran', sessionId: SID }, req), v,
    Object.assign({ fresh: true, claude: true }, c));
check('plan: a terminal holds it - nothing', plan({}, { oldProcess: 'other', busy: false }) === 'none');
check('plan: held working - reload later', plan({}, { oldProcess: 'held', busy: true }) === 'reload');
check('plan: a process left running or not checked - reload', plan({}, { oldProcess: 'live', busy: false }) === 'reload' &&
    plan({}, { oldProcess: 'kept', busy: false }) === 'reload');
check('plan: the old process ended, or none - a tab of its own, whatever else works, never Reload Webviews',
    ['ended', 'none'].every(o => [false, true, null].every(b => plan({}, { oldProcess: o, busy: b }) === 'tab')) &&
    plan({}, null) === 'tab');
check('plan: an old writer, showFresh off, or no Claude extension - reload', plan({ sessionId: undefined }, { oldProcess: 'ended', busy: false }) === 'reload' &&
    plan({}, { oldProcess: 'ended', busy: false }, { fresh: false }) === 'reload' && plan({}, { oldProcess: 'ended', busy: false }, { claude: false }) === 'reload');
const aliveSet = new Set();
ext._alive = (p) => aliveSet.has(p);
aliveSet.add(process.pid);
aliveSet.add(999991);
check('target: the window whose extension host held the chat, wherever its folder', ext._isTarget({ kind: 'ran', cwd: path.resolve('/elsewhere'), hostPids: [process.pid] }));
check('target: not a window when another live one held it', !ext._isTarget({ kind: 'ran', cwd: path.resolve('/work/projA'), hostPids: [999991] }));
check('target: every holder gone - the folder decides, exactly for an open',
    ext._isTarget({ kind: 'ran', cwd: path.resolve('/work/projA/src'), hostPids: [999992] }) &&
    ext._isTarget({ kind: 'open', cwd: path.resolve('/work/projA'), hostPids: [999992] }) &&
    !ext._isTarget({ kind: 'open', cwd: path.resolve('/work/projA/src'), hostPids: [999992] }));
aliveSet.clear();
check('auto: never on a held chat, never on a judgement over 20 s old', !ext._reloadsItself(ran({ busy: true, oldProcess: 'held' }), false, true, true, 1000) &&
    !ext._reloadsItself(ran({}), false, true, true, 30000) && ext._reloadsItself(ran({}), false, true, true, 5000));
claudeHere = true;
const fr = (x) => Object.assign({ kind: 'ran', title: 'T', sessionId: SID, oldProcess: 'ended' }, x);
check('says: Show it, for a run it can show fresh', ext._message(fr({})) === 'A queued prompt ran in "T", which this window still has open. Show it?');
check('says: reload once it finishes, for a chat held working',
    ext._message(fr({ oldProcess: 'held' })) === 'A queued prompt ran in "T" while that chat was working in this window. Reload once it finishes to show the run.');
check('says: use the terminal, for a chat a terminal holds',
    ext._message(fr({ oldProcess: 'other' })) === '"T" is also open in a terminal, so it was not shown here. Type there, or close it first.');
check('says: reload, as 0.5.0 did, for an old writer', ext._message({ kind: 'ran', title: 'T' }) === 'A queued prompt ran in "T", which this window still has open. Reload to show it?');
check('says: after Show it, what went wrong',
    ext._texts.couldNotEnd({ title: 'T' }) === 'chatq could not end the old process of "T", so only a reload shows the run.');
check('says: for an open, no Claude extension, not opened, or open in two places',
    ext._texts.noClaude({ title: 'T' }) === 'The Claude Code extension is not in this window, so "T" cannot be opened here.' &&
    ext._texts.notOpened({ title: 'T' }) === '"T" could not be opened. Chat Manager: Show log has the details.' &&
    /^"T" was also open in this window outside its tabs .* now runs in two places\. Type in the tab, and close the other\.$/.test(ext._texts.twoPlaces({ title: 'T' })));
check('says: open in two places, the other copy idle - close the side bar\'s',
    /^"T" was also open in this window outside its tabs .* now runs in two places\. Type in the tab, and close the side bar's copy, which is idle\.$/.test(ext._texts.twoPlaces({ title: 'T', oldProcess: 'live' })),
    ext._texts.twoPlaces({ title: 'T', oldProcess: 'live' }));
check('says: working outside the tabs - not opened, and to click open again once it finishes, since nothing opens it then by itself; after a run, the side bar\'s copy stale',
    /^"T" is working outside the tabs here .* so it was not opened as a tab.* Click open again once it finishes\.$/.test(ext._texts.working({ title: 'T' })) &&
    !/opens as a tab once/.test(ext._texts.working({ title: 'T' })) &&
    /^"T" was also open in this window outside its tabs .* That copy is stale now and can be closed/.test(ext._texts.sideBarStale({ title: 'T' })));
claudeHere = false;
const ELL = '\u2026';
check('tab label: no title is "Claude Code"', ext._claudeTabLabel('') === 'Claude Code' && ext._claudeTabLabel(undefined) === 'Claude Code');
check('tab label: 25 characters stay whole, 26 are cut to 24 and an ellipsis',
    ext._claudeTabLabel('a'.repeat(25)) === 'a'.repeat(25) && ext._claudeTabLabel('a'.repeat(26)) === 'a'.repeat(24) + ELL);
check('tab label: as the Claude extension showed a real one', ext._claudeTabLabel('Extension icon IMG_8588.jpg') === 'Extension icon IMG_8588.' + ELL,
    ext._claudeTabLabel('Extension icon IMG_8588.jpg'));
check('tab label: the chat\'s, whole or shortened; an untitled chat is no tab\'s',
    ext._labelIsChat('T', 'T') && ext._labelIsChat('Extension icon IMG_8588.jpg', 'Extension icon IMG_8588.' + ELL) &&
    !ext._labelIsChat('T', 'U') && !ext._labelIsChat('', 'Claude Code') && !ext._labelIsChat(undefined, 'Claude Code'));
const cTab = { label: 'c', input: new TabInputWebview('claudeVSCodePanel') };
const fTab = { label: 'f', input: new TabInputText('x') };
check('group: unlocked only when it holds Claude tabs alone - never a mixed one, nor an empty one',
    ext._claudeOnly([cTab]) && ext._claudeOnly([cTab, cTab]) && !ext._claudeOnly([cTab, fTab]) && !ext._claudeOnly([fTab]) &&
    !ext._claudeOnly([]) && !ext._claudeOnly(undefined));
const wTab = { label: '▶ #15 T', input: new TabInputWebview('mainThreadWebview-chatManager.watch') };
check('group: a watch panel standing in for a chat keeps a group Claude\'s; it is never a Claude tab - never closed by a label, nor taken for a chat',
    ext._claudeOnly([cTab, wTab]) && ext._claudeOnly([wTab]) && !ext._claudeOnly([wTab, fTab]) && !ext._isClaudeTab(wTab) && ext._isWatchTab(wTab) && !ext._isWatchTab(cTab));
check('a Claude tab: the Claude extension\'s panel only - never Cline\'s, whose name holds "claude" too, nor a markdown preview',
    ext._isClaudeTab({ label: 'T', input: new TabInputWebview('mainThreadWebview-claudeVSCodePanel') }) &&
    !ext._isClaudeTab({ label: 'T', input: new TabInputWebview('mainThreadWebview-claude-dev.TabPanelProvider') }) &&
    !ext._isClaudeTab({ label: 'T', input: new TabInputWebview('claude-dev.TabPanelProvider') }) &&
    !ext._isClaudeTab({ label: 'Preview claude.md', input: new TabInputWebview('mainThreadWebview-markdown.preview') }) &&
    !ext._isClaudeTab({ label: 'T', input: new TabInputText('claudeVSCodePanel') }));
check('one tab of the chat: exactly one reading as it - twins, or a chat of no title, are none',
    ext._oneTabOf('T', [cTab, { label: 'T' }]).label === 'T' && ext._oneTabOf('T', [{ label: 'T' }, { label: 'T' }]) === undefined &&
    ext._oneTabOf('', [{ label: 'Claude Code' }]) === undefined && ext._oneTabOf('T', []) === undefined);
// --- the watch panel's pure half: extension/watch.js --------------------------
// A queued run's stream as rows, each row's HTML, the header and the page.
const wv = require(path.join(__dirname, '..', 'extension', 'watch.js'));
const fx = (name) => require('fs').readFileSync(path.join(__dirname, 'fixtures', 'stream', name), 'utf8').split('\n');
const longOut = 'z'.repeat(400);
const wLines = fx('watch-claude.jsonl').map(l => l.replace('{{LONG}}', longOut));
const T0 = 1e12;
const wItems = wv.watchItems(wLines, T0);
const kinds = wItems.map(i => i.kind).join();
const wTool = (id) => wItems.find(i => i.kind === 'tool' && i.id === id) || {};
const wRes = (id) => wItems.find(i => i.kind === 'toolResult' && i.id === id) || {};
check('watch: the rows a run makes - init, its text, tools, their results, a denial, the limit, the end; the prompt, thinking and an allowed rate event left out',
    kinds === 'init,text,tool,toolResult,tool,toolResult,tool,toolResult,tool,tool,toolResult,toolResult,tool,toolResult,tool,denied,toolResult,tool,limit,result' &&
    !wItems.some(i => i.kind === 'text' && /the model's own|run the tests and fix/.test(i.text)), kinds);
check('watch: init names the model, the mode and Claude Code\'s version; a tool its argument - a command\'s first line, the file, the pattern, the description',
    wItems[0].model === 'claude-fake-1' && wItems[0].mode === 'acceptEdits' && wItems[0].version === '2.1.283' &&
    wTool('toolu_bash').arg === 'npm test' && wTool('toolu_read').arg === 'C:\\work\\parser.js' && wTool('toolu_grep').arg === 'parseLine\\(' &&
    wTool('toolu_agent').arg === 'Look for callers', JSON.stringify(wItems.filter(i => i.kind === 'tool').map(i => i.arg)));
check('watch: a subagent\'s rows indented under its Agent; the heartbeat on its tool\'s row, its clock set back by it',
    wTool('toolu_grep').depth === 1 && wRes('toolu_grep').depth === 1 && wTool('toolu_agent').depth === 0 &&
    wTool('toolu_bash').progress === 90 && wTool('toolu_bash').since === T0 - 90000, JSON.stringify([wTool('toolu_grep'), wTool('toolu_bash')]));
check('watch: a result\'s first 3 lines and "+N lines", at most 300 characters; an error\'s row and its tool marked',
    wRes('toolu_bash').text === 'line 1\nline 2\nline 3' && wRes('toolu_bash').more === 2 && wRes('toolu_bash').error && wTool('toolu_bash').error &&
    wRes('toolu_read').text === 'z'.repeat(300) + '...' && wRes('toolu_read').more === 0 && !wTool('toolu_read').error,
    JSON.stringify([wRes('toolu_bash'), wRes('toolu_read').text.length]));
check('watch: an edit\'s size - Edit +2 -1, Write +3 - and the denial, the limit\'s reset, the end\'s turns and time',
    JSON.stringify(wTool('toolu_edit').edit) === '{"plus":2,"minus":1}' && JSON.stringify(wTool('toolu_write').edit) === '{"plus":3,"minus":0}' &&
    wItems.some(i => i.kind === 'denied' && i.tool === 'Write') && wItems.some(i => i.kind === 'limit' && i.resetsAt === 1790000000) &&
    wItems.some(i => i.kind === 'result' && i.subtype === 'success' && i.turns === 7 && i.durationMs === 754000),
    JSON.stringify([wTool('toolu_edit').edit, wTool('toolu_write').edit]));
const wNoon = new Date(new Date().setHours(12, 0, 0, 0)).getTime() / 1000;
const wLimit = (s) => wv.itemHtml({ kind: 'limit', i: 0, resetsAt: s });
check('watch: the limit\'s reset is a time today, with the weekday on another day',
    / - resets at 12:00</.test(wLimit(wNoon)) && / - resets at (Sun|Mon|Tue|Wed|Thu|Fri|Sat) 12:00</.test(wLimit(new Date(new Date(wNoon * 1000).setDate(new Date().getDate() + 3)).getTime() / 1000)),
    wLimit(wNoon));
check('watch: the latest TodoWrite pinned - what is being done, and how far along the list; none, nothing pinned',
    wv.pinnedTodo(wItems) === 'Now: Fixing the parser (3/4)' && wv.pinnedTodo([]) === '' &&
    wv.pinnedTodo(wv.watchItems([JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 'x', name: 'TodoWrite', input: { todos: [{ content: 'a', status: 'completed' }] } }] } })])) === 'Todo: 1/1 done',
    wv.pinnedTodo(wItems));
const openRows = wv.watchItems(wLines.slice(0, wLines.findIndex(l => /"type":"result"/.test(l))), T0);
const closedRows = wItems;
check('watch: a tool still running carries its own clock (data-since) until its result - or the run\'s end - comes',
    /data-since="1000000000000"/.test(wv.itemHtml(openRows.find(i => i.id === 'toolu_open'))) && closedRows.find(i => i.id === 'toolu_open').done === true &&
    !/data-since/.test(wv.itemHtml(closedRows.find(i => i.id === 'toolu_open'))) && !/data-since/.test(wv.itemHtml(wTool('toolu_bash'))),
    wv.itemHtml(openRows.find(i => i.id === 'toolu_open')));
const bigLine = JSON.stringify({ type: 'user', message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 'toolu_big', content: 'q'.repeat(300 * 1024) }] } });
const bigRows = wv.watchItems([JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 'toolu_big', name: 'Read', input: { file_path: 'x' } }] } }), bigLine]);
check('watch: a line over 256 KB is never parsed - "(large result)", its tool closed, found by the id near its end',
    bigLine.length > wv.LARGE && bigRows[1].kind === 'toolResult' && bigRows[1].text === '(large result)' && bigRows[1].large && bigRows[0].done,
    JSON.stringify(bigRows.map(r => [r.kind, r.text, r.done])));
const cItems = wv.watchItems(fx('watch-codex.jsonl'), T0);
check('watch: a Codex run as Get-ChatqLogEntries reads it - its commands (a failed one marked), its message, a failed turn and an error',
    cItems.map(i => i.kind).join() === 'tool,tool,text,error,error' && cItems[0].name === 'shell' && cItems[0].arg === 'git status' && cItems[0].done && !cItems[0].error &&
    cItems[1].error && cItems[2].text === 'The build fails.' && cItems[3].text === 'stream disconnected',
    JSON.stringify(cItems));
const escRow = wv.itemHtml(wItems.find(i => i.kind === 'text'));
check('watch: every text escaped - a reply\'s <tags> and & read as typed, never as the page\'s own',
    escRow.includes('Running the &lt;suite&gt; &amp; fixing it.') && !escRow.includes('<suite>') &&
    wv.itemHtml({ i: 0, kind: 'tool', name: '<b>', arg: '"x"', done: true }).includes('&lt;b&gt;') && wv.esc('\'"') === '&#39;&quot;', escRow);
const tl = { rest: null };
const tl1 = wv.takeLines(tl, Buffer.from('{"a":1}\n{"b":'));
const tl2 = wv.takeLines(tl, Buffer.from('2}\r\n\xc3', 'latin1'));
const tl3 = wv.takeLines(tl, Buffer.from([0xa9, 0x0a]));
check('watch: the log read in pieces - a line taken only once its newline has come, a character split between two reads kept whole',
    tl1.join('|') === '{"a":1}' && tl2.join('|') === '{"b":2}' && tl3.join('|') === '\u00e9', [tl1, tl2, tl3].map(x => x.join('|')).join(' / '));
const jobRun = { id: 'j', seq: 15, title: 'Parser <fix>', state: 'running', startedAt: '2026-09-28T10:00:00Z', provider: 'claude', sessionId: 'x',
    permitWaiting: { tool: 'Bash', until: '2026-09-28T10:05:00Z' } };
const hRun = wv.headerHtml(jobRun, { prompt: 'fix the parser', lastAt: 5 });
const hDone = wv.headerHtml(Object.assign({}, jobRun, { state: 'done', permitWaiting: null }), {});
const hCodex = wv.headerHtml(Object.assign({}, jobRun, { state: 'failed', provider: 'codex', result: { reason: 'boom' } }), {});
const hLimit = wv.stateText({ state: 'queued', startedAt: 'x', history: [{ state: 'queued', why: 'limited mid-run, continues at 14:05' }] });
check('watch: the header - #15, the title escaped, running with its clock and the time since the last output, the phone\'s question in the warning colour, the prompt; Cancel and Log while it runs',
    hRun.includes('#15 \u00b7 Parser &lt;fix&gt; \u00b7') && /class="tick" data-since="\d+"/.test(hRun) && hRun.includes('class="ago" data-at="5"') &&
    hRun.includes('<div class="permit">waits for your answer on the phone: Bash, until ' + wv.hhmm('2026-09-28T10:05:00Z') + '</div>') &&
    hRun.includes('fix the parser') && hRun.includes('data-act="cancel"') && hRun.includes('data-act="log"') && !hRun.includes('data-act="open"'), hRun);
check('watch: once it ended - no Cancel, Open chat - never for a Codex chat, whose reason is said; a job back in the queue at the limit says when it goes on',
    !hDone.includes('data-act="cancel"') && hDone.includes('data-act="open"') && !hDone.includes('permit') &&
    !hCodex.includes('data-act="open"') && hCodex.includes('failed - boom') && hLimit === 'stopped at the limit - back in the queue, continues at 14:05',
    hDone + ' | ' + hCodex + ' | ' + hLimit);
const hAgy = wv.headerHtml(Object.assign({}, jobRun, { state: 'done', provider: 'antigravity', permitWaiting: null }), {});
check('watch: no Open chat for an Antigravity chat either - no Claude tab shows it', !hAgy.includes('data-act="open"') && hAgy.includes('data-act="log"'), hAgy);
// Antigravity's agy -p stream-json, as a real run writes it: nested under
// 'event', the reply in fragments (the DONE line only the last), step_index
// kept across a chat's prompts
const aSu = (step_index, state, step_type, more) => JSON.stringify({ event: 'step_update', step_update: Object.assign({ conversation_id: 'c1', step_index, state, step_type }, more) });
const aLines = [
    JSON.stringify({ event: 'init', conversation_id: 'c1', init: { cwd: 'C:\\work\\<repo>', tools: ['run_command'] } }),
    aSu(16, 'DONE', 'user_input'),
    aSu(17, 'DONE', 'agent_response'),
    aSu(18, 'ACTIVE', 'tool', { tool_name: 'run_command', tool_info: { name: 'run_command', parameters: { CommandLine: 'npm test\nsecond line' } } }),
    aSu(18, 'DONE', 'tool', { tool_name: 'run_command', tool_info: { name: 'run_command', parameters: { CommandLine: 'npm test\nsecond line' }, output: 'ok' } }),
    aSu(19, 'ACTIVE', 'tool', { tool_name: 'view_file', tool_info: { name: 'view_file', parameters: { Path: 'C:\\nope.txt' } } }),
    aSu(19, 'ERROR', 'tool', { tool_name: 'view_file', tool_info: { name: 'view_file', parameters: { Path: 'C:\\nope.txt' }, error: { type: 'TOOL_ERROR', message: 'file does not exist' } } }),
    aSu(20, 'ACTIVE', 'agent_response', { text_delta: 'Wrote' }),
    aSu(20, 'ACTIVE', 'agent_response', { text_delta: ' `ok` to <a>' }),
    aSu(20, 'DONE', 'agent_response', { text_delta: '\n' }),
    JSON.stringify({ event: 'result', result: { conversation_id: 'c1', status: 'SUCCESS', response: 'Wrote `ok` to <a>\n', duration_seconds: 48618.77, num_turns: 7 } })
];
const aP = wv.newParser();
aP.push(aLines[0], T0); aP.push(aLines[1], T0); aP.push(aLines[2], T0);
aP.push(aLines[7], T0); aP.dirty(); aP.push(aLines[8], T0);
const aGrow = aP.dirty().map(i => i.text);
for (const l of aLines.slice(3, 7).concat(aLines.slice(9))) aP.push(l, T0);
const aI = aP.items;
check('watch: an Antigravity run - init with its cwd, the prompt and a textless step skipped, each tool one row (its first line, a failed one marked with its message), the reply the fragments joined, the result without a duration',
    aI.map(i => i.kind).join() === 'init,text,tool,tool,toolResult,result' && !aI.some(i => i.durationMs) &&
    wv.itemHtml(aI[0]) === '<div class="row init" data-i="0">Antigravity \u00b7 C:\\work\\&lt;repo&gt;</div>' &&
    aI[2].name === 'run_command' && aI[2].arg === 'npm test' && aI[2].done && !aI[2].error &&
    aI[3].name === 'view_file' && aI[3].arg === 'C:\\nope.txt' && aI[3].done && aI[3].error && aI[4].text === 'file does not exist' && aI[4].error &&
    aI[1].text === 'Wrote `ok` to <a>\n' && aGrow.length === 1 && aGrow[0] === 'Wrote `ok` to <a>' &&
    aI[5].subtype === 'success' && aI[5].turns === 7 && !aI[5].error && wv.itemHtml(aI[5]).includes('7 turns') && !wv.itemHtml(aI[5]).includes('48'), JSON.stringify(aI));
const aR = (r) => wv.watchItems([JSON.stringify({ event: 'result', result: r })], T0)[0];
const aDen = aR({ status: 'SUCCESS', num_turns: 2, denied_actions: [{ action: 'write_file', display_name: 'Edit' }] });
check('watch: an Antigravity result, as Get-ChatqAgyOutcome - a SUCCESS (any case) is done, or needs input with a denied action (one object counts as a list of one), whatever finished_reason says; only a non-success is failed, "timed out" for print_timeout',
    aDen.subtype === 'needs input - denied Edit' && !aDen.error && aR({ status: 'ERROR', num_turns: 1 }).error &&
    !aR({ status: 'SUCCESS', finished_reason: 'print_timeout' }).error && aR({ status: 'SUCCESS', finished_reason: 'print_timeout' }).subtype === 'success' &&
    aR({ status: 'SUCCESS', finished_reason: 'print_timeout', denied_actions: [{ action: 'Edit' }] }).subtype === 'needs input - denied Edit' &&
    aR({ status: 'ERROR', finished_reason: 'print_timeout' }).error && aR({ status: 'ERROR', finished_reason: 'print_timeout' }).subtype === 'timed out' &&
    aR({ finished_reason: 'print_timeout' }).subtype === 'timed out' && aR({ finished_reason: 'print_timeout' }).error &&
    !aR({ status: 'success' }).error && aR({ status: 'Success', denied_actions: [{ action: 'Edit' }] }).subtype === 'needs input - denied Edit' &&
    aR({ status: 'SUCCESS', denied_actions: { display_name: 'Edit' } }).subtype === 'needs input - denied Edit' && !aR({ status: 'SUCCESS' }).error, JSON.stringify(aDen));
const aRetry = wv.newParser();
for (const l of [aLines[0], aLines[3]]) aRetry.push(l, T0);
aRetry.push(aLines[0], T0);
aRetry.push(aSu(18, 'ACTIVE', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'again' } } }), T0);
check('watch: an Antigravity retry - a second init closes the open tool, and the same step_index is a new row',
    aRetry.items.map(i => i.kind).join() === 'init,tool,init,tool' && aRetry.items[1].done && !aRetry.items[3].done && aRetry.items[3].arg === 'again', JSON.stringify(aRetry.items));
const aBig = wv.newParser();
aBig.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'x'.repeat(9000) }), T0);
aBig.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'tail' }), T0);
check('watch: an Antigravity reply stops growing past a bound, so a long one is not sent whole once per fragment', aBig.items[0].text.length === 8003 && aBig.items[0].text.endsWith('...'), String(aBig.items[0].text.length));
const aEdge = wv.newParser();
aEdge.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'y'.repeat(8000) }), T0);
const aEdgeAt = aEdge.items[0].text;
aEdge.push(aSu(1, 'DONE', 'agent_response', { text_delta: '\n' }), T0);
aEdge.push(aSu(2, 'ACTIVE', 'agent_response', { text_delta: 'z'.repeat(8000) }), T0);
aEdge.push(aSu(2, 'DONE', 'agent_response', {}), T0);
const aEdgeBlank = aEdge.items[0].text;
aEdge.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'more' }), T0);
check('watch: an Antigravity reply that ends exactly at the bound is whole, and blank space past it is not marked; the first non-blank fragment past it drops, marked "..."',
    aEdgeAt.length === 8000 && !aEdgeAt.endsWith('...') && aEdgeBlank === 'y'.repeat(8000) && aEdge.items[0].text === 'y'.repeat(8000) + '...' &&
    aEdge.items[1].text === 'z'.repeat(8000) && !aEdge.items[1].text.endsWith('...'), aEdge.items.map(i => i.text.length).join());
const aBlank = wv.newParser();
aBlank.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: ' \n' }), T0);
const aBlankNone = aBlank.items.length;
aBlank.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'hi' }), T0);
aBlank.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: '\n' }), T0);
check('watch: an Antigravity whitespace-only fragment starts no text row, but is appended to an existing one',
    aBlankNone === 0 && aBlank.items.length === 1 && aBlank.items[0].text === 'hi\n', JSON.stringify(aBlank.items));
const aPair = wv.newParser();
aPair.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: 'a'.repeat(7999) }), T0);
aPair.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: '\ud83d\ude00 more' }), T0);
check('watch: an Antigravity reply cut at the bound never splits a surrogate pair', aPair.items[0].text === 'a'.repeat(7999) + '...', JSON.stringify(aPair.items[0].text.slice(-6)));
const aMax = wv.newParser({ maxRows: 3 });
for (let n = 1; n <= 5; n++) aMax.push(aSu(n, 'ACTIVE', 'agent_response', { text_delta: 'step' + n }), T0);
aMax.dirty();
aMax.push(aSu(1, 'ACTIVE', 'agent_response', { text_delta: ' late' }), T0);
check('watch: a late Antigravity delta for a step whose row was dropped changes no visible row',
    aMax.items.length === 3 && aMax.dropped === 2 && aMax.dirty().length === 0 && aMax.items.every(i => !i.text.includes('late')), JSON.stringify(aMax.items));
const aTool = wv.newParser();
aTool.push(aSu(3, 'ACTIVE', 'tool', { tool_name: 'view_file', tool_info: { parameters: { Path: 'a' } } }), T0);
const bad = { tool_name: 'view_file', tool_info: { parameters: { Path: 'a' }, error: { type: 'TOOL_ERROR', message: 'gone' } } };
aTool.push(aSu(3, 'ERROR', 'tool', bad), T0);
aTool.push(aSu(3, 'ERROR', 'tool', bad), T0);
aTool.push(aSu(4, 'DONE', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'ls' } } }), T0);
aTool.push(aSu(5, 'ERROR', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'ls' } } }), T0);
aTool.push(aSu(6, 'ACTIVE', 'tool', { tool_name: 'run_command' }), T0);
aTool.push(aSu(6, 'DONE', 'tool', { tool_name: 'run_command' }), T0);
aTool.push(aSu(6, 'DONE', 'tool', { tool_name: 'run_command' }), T0);
aTool.push(JSON.stringify({ event: 'step_update', step_update: 'oops' }), T0);
aTool.push(JSON.stringify({ event: 'step_update' }), T0);
aTool.push(JSON.stringify({ event: 'step_update', step_update: { state: 'DONE', step_type: 'tool' } }), T0);
const aTi = aTool.items;
check('watch: an Antigravity tool - a repeated ERROR shows its message once; a DONE or ERROR with no ACTIVE before it is a closed row; an ERROR without a message adds no result row; a step_update that is no object or has no step_index adds nothing',
    aTi.map(i => i.kind).join() === 'tool,toolResult,tool,tool,tool' && aTi[0].done && aTi[0].error && aTi[1].text === 'gone' &&
    aTi[2].arg === 'ls' && aTi[2].done && !aTi[2].error && aTi[3].done && aTi[3].error && aTi[4].done && !aTi[4].error, JSON.stringify(aTi));
const aReuse = wv.newParser();
aReuse.push(aLines[0], T0);
aReuse.push(aSu(5, 'ACTIVE', 'agent_response', { text_delta: 'first' }), T0);
aReuse.push(aLines[0], T0);
aReuse.push(aSu(5, 'ACTIVE', 'agent_response', { text_delta: 'second' }), T0);
check('watch: an Antigravity text step_index reused after a second init is a new row, not more of the old one',
    aReuse.items.map(i => i.kind + (i.text || '')).join() === 'init,textfirst,init,textsecond', JSON.stringify(aReuse.items));
const aRes = (r) => wv.watchItems([JSON.stringify({ event: 'result', result: r })], T0);
const aMany = aRes({ status: 'SUCCESS', denied_actions: [{ action: 'a1', display_name: 'Edit' }, { action: 'Write' }, { display_name: 'Edit' }, {}, null, { action: 'Run' }, { action: 'Extra' }] })[0];
const aErr = aRes({ status: 'ERROR', error: { message: 'quota' } });
const aErrStr = aRes({ status: 'ERROR', error: 'boom' });
check('watch: an Antigravity result - denied names each once, the first three, empty ones skipped; result.error its own row; a missing or empty status is failed',
    aMany.subtype === 'needs input - denied Edit, Write, Run' && !aMany.error &&
    aErr.map(i => i.kind).join() === 'result,error' && aErr[1].text === 'quota' && aErrStr[1].text === 'boom' &&
    aRes({})[0].error === true && aRes({ status: '' })[0].error === true && aRes({})[0].subtype === 'failed' && aRes({ status: 'SUCCESS' })[0].error === false,
    JSON.stringify([aMany, aErr]));
// a line over LARGE: parsed under the bound, sniffed over it, never a note
const aLarge = wv.newParser();
const aOpen = (n) => aLarge.push(aSu(n, 'ACTIVE', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'cat big' } } }), T0);
aOpen(30); aOpen(31); aOpen(32);
const bigDone = aSu(30, 'DONE', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'cat big' }, output: 'q'.repeat(300 * 1024) } });
const bigErr = aSu(31, 'ERROR', 'tool', { tool_name: 'run_command', tool_info: { parameters: { CommandLine: 'cat big' }, output: 'q'.repeat(5 * 1024 * 1024) } });
const bigRes = JSON.stringify({ event: 'result', result: { conversation_id: 'c1', status: 'SUCCESS', response: 'r'.repeat(300 * 1024), num_turns: 4 } });
const bigResHuge = JSON.stringify({ event: 'result', result: { status: 'ERROR', num_turns: 2, response: 'r'.repeat(5 * 1024 * 1024) } });
aLarge.push(bigDone, T0); aLarge.push(bigErr, T0);
const aLn = aLarge.items.map(i => i.kind).join();
aLarge.push(bigRes, T0); aLarge.push(bigResHuge, T0);
const aLi = aLarge.items;
check('watch: an Antigravity line over 256 KB still closes its tool (parsed, or over 1 MB read off its start) and still ends the run - no "too large" note, and the tool 32 left open closes at the result',
    bigDone.length > wv.LARGE && bigDone.length < 1024 * 1024 && bigErr.length > 1024 * 1024 && aLn === 'tool,tool,tool' && aLi[0].done && !aLi[0].error && aLi[1].done && aLi[1].error && aLi[2].done &&
    aLi.map(i => i.kind).join() === 'tool,tool,tool,result,result' && aLi[3].subtype === 'success' && aLi[3].turns === 4 && !aLi[3].error &&
    aLi[4].subtype === 'error' && aLi[4].turns === 2 && aLi[4].error, JSON.stringify(aLi.map(i => [i.kind, i.done, i.error, i.subtype])));
// sniffed, over 1 MB (not JSON the parse could read): what the two ends hold
const pad = (n) => 'q'.repeat(n);
const sniffRun = (lines) => { const p = wv.newParser(); for (const l of lines) p.push(l, T0); return p.items; };
const bigStatusTail = '{"event":"result","result":{"response":"' + pad(1100 * 1024) + '","status":"SUCCESS","num_turns":3}}';
const bigStatusTailBad = '{"event":"result","result":{"response":"' + pad(1100 * 1024) + '","status":"ERROR","finished_reason":"print_timeout","num_turns":2}}';
const sTail = sniffRun([bigStatusTail]), sTimeout = sniffRun([bigStatusTailBad]);
const sNoIdx = sniffRun(['{"event":"step_update","step_update":{"state":"DONE","step_type":"tool","tool_name":"run_command","tool_info":{"output":"' + pad(1100 * 1024) + '"}}}']);
// between 256 KB and 1 MB but not JSON (cut off): the sniff still reads it
const cutOff = aSu(40, 'ACTIVE', 'tool', { tool_name: 'run_command', tool_info: { output: pad(400 * 1024) } }).slice(0, -3);
const sCut = sniffRun([cutOff]);
check('watch: a sniffed Antigravity result reads its status from the tail and print_timeout as timed out; a sniffed step_update with no step_index adds nothing; invalid JSON between 256 KB and 1 MB falls to the sniff',
    bigStatusTail.length > 1024 * 1024 && sTail.length === 1 && sTail[0].subtype === 'success' && !sTail[0].error && sTail[0].turns === 3 &&
    sTimeout.length === 1 && sTimeout[0].subtype === 'timed out' && sTimeout[0].error && sTimeout[0].turns === 2 &&
    sNoIdx.length === 0 && cutOff.length > wv.LARGE && cutOff.length < 1024 * 1024 && sCut.length === 1 && sCut[0].kind === 'tool' && sCut[0].name === 'run_command' && !sCut[0].done,
    JSON.stringify([sTail, sTimeout, sNoIdx, sCut.map(i => i.kind)]));
const cMix = wv.watchItems(fx('watch-codex.jsonl'), T0);
const cMixed = wv.watchItems([aLines[0]].concat(fx('watch-codex.jsonl'), [aLines[10]]), T0);
const cMiddle = cMixed.slice(1, -1).map(i => Object.assign({}, i, { i: i.i - 1 }));
check('watch: a Codex run beside Antigravity lines reads the same as alone - one init row before, one result row after, nothing between shifted or added',
    cMixed.length === cMix.length + 2 && cMixed[0].kind === 'init' && cMixed[0].provider === 'Antigravity' && cMixed[cMixed.length - 1].kind === 'result' && cMixed[cMixed.length - 1].subtype === 'success' &&
    JSON.stringify(cMiddle) === JSON.stringify(cMix), JSON.stringify(cMixed));
const cStream = wv.watchItems([JSON.stringify({ type: 'stream_event', event: { type: 'content_block_delta' } }), JSON.stringify({ type: 'result', subtype: 'success', num_turns: 3, duration_ms: 5000, is_error: false })], T0);
check('watch: Claude\'s stream_event (an object event) is not Antigravity\'s, and its result stays its own', cStream.length === 1 && cStream[0].kind === 'result' && cStream[0].subtype === 'success' && cStream[0].durationMs === 5000, JSON.stringify(cStream));
// Copilot CLI's --output-format json, its lines as a real run wrote them
// (ids and fields the reader never looks at cut)
const cpE = (type, data) => JSON.stringify({ type, data, timestamp: '2026-12-24T15:32:25.152Z' });
const cpLines = [
    cpE('session.start', { sessionId: 'a6171c72', selectedModel: 'gpt-4.1', context: { cwd: 'C:\\work' } }),
    cpE('assistant.message', { model: 'gpt-4.1', content: '' }),
    cpE('tool.execution_start', { toolCallId: 'call_9195faf7', toolName: 'powershell', arguments: { command: 'New-Item -ItemType File made-by-tool.txt\nsecond', description: 'make a file' } }),
    cpE('tool.execution_complete', { toolCallId: 'call_9195faf7', success: false, error: { message: 'Permission denied', code: 'denied' } }),
    cpE('tool.execution_start', { toolCallId: 'call_493c5e7c', toolName: 'create', arguments: { path: 'C:\\work\\written.txt', file_text: 'hello' } }),
    cpE('tool.execution_complete', { toolCallId: 'call_493c5e7c', success: false, error: { message: 'no such folder', code: 'failure' } }),
    cpE('assistant.message', { model: 'gpt-4.1', content: 'stub says PLAIN' }),
    cpE('session.error', { errorType: 'rate_limit', statusCode: 429, message: '429 You have reached your limit (stub)' }),
    JSON.stringify({ type: 'result', sessionId: 'a6171c72', exitCode: 1, usage: { premiumRequests: 0, sessionDurationMs: 3120 } })
];
const cp = wv.watchItems(cpLines, T0);
check('watch: a Copilot CLI run - init with its model and cwd, each tool one row (path or command), a denied one marked denied and another by its message, the empty reply skipped, session.error, and a failed exit code an error',
    cp.map(i => i.kind).join() === 'init,tool,denied,tool,error,text,error,result' &&
    wv.itemHtml(cp[0]) === '<div class="row init" data-i="0">Copilot CLI \u00b7 gpt-4.1 \u00b7 C:\\work</div>' &&
    cp[1].name === 'powershell' && cp[1].arg === 'New-Item -ItemType File made-by-tool.txt' && cp[1].done && cp[1].error && cp[2].tool === 'powershell' &&
    cp[3].arg === 'C:\\work\\written.txt' && cp[4].text === 'no such folder' && cp[5].text === 'stub says PLAIN' && /^429 /.test(cp[6].text) &&
    cp[7].subtype === 'exit 1' && cp[7].error && cp[7].durationMs === 3120, JSON.stringify(cp));
const cpOk = wv.watchItems([cpE('session.resume', { selectedModel: 'gpt-4.1' }), JSON.stringify({ type: 'result', exitCode: 0, usage: { sessionDurationMs: 1630 } })], T0);
check('watch: a Copilot CLI resume is an init row, and exit 0 no error', cpOk.map(i => i.kind).join() === 'init,result' && cpOk[1].subtype === 'exit 0' && !cpOk[1].error, JSON.stringify(cpOk));
const cpBig = (size) => wv.watchItems([cpLines[2], cpE('tool.execution_complete', { toolCallId: 'call_9195faf7', success: true, result: { content: 'x'.repeat(size) } })], T0);
check('watch: a Copilot CLI tool line over 256 KB still closes its row (parsed, or over 1 MB read off its start) - no "too large" note',
    [cpBig(400 * 1024), cpBig(1100 * 1024)].every(r => r.length === 1 && r[0].done && !r[0].error));
const page = wv.pageHtml('N0nce', 'job</script>');
check('watch: the page - a policy that loads nothing and runs only its own nonce\'d script and style, VS Code\'s theme colours, the job id kept in its state, a bad one never closing the script',
    page.includes('content="default-src \'none\'; style-src \'nonce-N0nce\'; script-src \'nonce-N0nce\';"') && page.includes('<script nonce="N0nce">') &&
    page.includes('<style nonce="N0nce">') && !/unsafe-inline|https?:/.test(page) && /var\(--vscode-editor-background\)/.test(page) &&
    page.includes('api.setState({jobId:"job\\u003c/script>"})') && (page.match(/<\/script>/g) || []).length === 1 &&
    page.includes('api.postMessage({type:"ready"})'), page.slice(0, 300));
check('watch: times as the panel says them', wv.fmtDur(45000) === '45 s' && wv.fmtDur(372000) === '6m 12s' && wv.fmtDur(3840000) === '1h 04m' && wv.hhmm('') === '');
// a retry appends to the same log (the watcher opens it to append),
// and an attempt cut off - cancelled, its watcher gone - wrote no result
const wTu = (id) => JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id, name: 'Bash', input: { command: 'npm test' } }] } });
const wInit = JSON.stringify({ type: 'system', subtype: 'init', model: 'm' });
const wRetry = wv.watchItems([wInit, wTu('toolu_cut'), wInit, wTu('toolu_new')], T0);
const wCx = (o) => JSON.stringify(o);
const wCodexRetry = wv.watchItems([wCx({ type: 'thread.started', thread_id: 't1' }), wCx({ type: 'turn.started' }),
    wCx({ type: 'item.started', item: { id: 'c1', type: 'command_execution', command: 'npm test' } }),
    wCx({ type: 'thread.started', thread_id: 't2' }), wCx({ type: 'turn.started' }), wCx({ type: 'item.started', item: { id: 'c2', type: 'command_execution', command: 'ls' } })], T0);
const wById = (items, id) => items.find(i => i.id === id) || {};
check('watch: a retry\'s init - Codex\'s thread.started or turn.started - closes every tool the cut-off attempt left open, which would read as running beside the new ones',
    wById(wRetry, 'toolu_cut').done === true && wById(wRetry, 'toolu_new').done === false && !/data-since/.test(wv.itemHtml(wById(wRetry, 'toolu_cut'))) &&
    wRetry.map(i => i.kind).join() === 'init,tool,init,tool' &&
    wById(wCodexRetry, 'c1').done === true && wById(wCodexRetry, 'c2').done === false && wCodexRetry.map(i => i.kind).join() === 'tool,tool',
    JSON.stringify([wRetry, wCodexRetry]));
// the rows kept: a run of hours makes tens of thousands
const wText = (t) => JSON.stringify({ type: 'assistant', message: { content: [{ type: 'text', text: t }] } });
const wCap = wv.newParser({ maxRows: 5 });
wCap.push(wTu('toolu_old'), T0);
for (let i = 0; i < 7; i++) wCap.push(wText('row ' + i), T0);
wCap.push(JSON.stringify({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'toolu_old', content: 'late' }] } }), T0);
const wCapD = wCap.dirty();
const wBig = wv.newParser();
for (let i = 0; i < wv.MAX_ROWS + 3; i++) wBig.push(wText('r' + i), T0);
check('watch: only the last rows kept - 5000 - each still by its place in the whole run, how many went before said; a row changed after it went, and its tool, forgotten',
    wCap.items.length === 5 && wCap.dropped === 4 && wCap.items[0].i === 4 && wCap.items[4].kind === 'toolResult' && wCap.items[4].i === 8 &&
    wCapD.length === 5 && wCapD.every(Boolean) && wCapD[0].i === 4 &&
    wv.MAX_ROWS === 5000 && wBig.items.length === 5000 && wBig.dropped === 3 && wBig.items[0].text === 'r3',
    JSON.stringify([wCap.items.map(i => i.i), wCap.dropped, wCapD.map(i => i && i.i), wBig.items.length, wBig.dropped]));
// the pinned todo outlives its row: a TodoWrite, then more rows than are
// kept - still pinned, from the parser's own last list, and a later one
// takes its place
const wTodo = (todos) => JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 'td' + todos.length, name: 'TodoWrite', input: { todos } }] } });
const wPin = wv.newParser({ maxRows: 5 });
wPin.push(wTodo([{ content: 'a', status: 'completed' }, { content: 'b', activeForm: 'Doing b', status: 'in_progress' }]), T0);
for (let i = 0; i < 8; i++) wPin.push(wText('row ' + i), T0);
const wPinOld = wv.pinnedTodo(wPin), wPinRows = wv.pinnedTodo(wPin.items), wPinGone = !wPin.items.some(i => i.todos);
wPin.push(wTodo([{ content: 'a', status: 'completed' }, { content: 'b', status: 'completed' }, { content: 'c', status: 'pending' }]), T0);
check('watch: the pinned todo kept apart from the rows - a TodoWrite dropped past the kept rows still pinned, and the next one replaces it',
    wPinGone && wPinRows === '' && wPinOld === 'Now: Doing b (2/2)' && wv.pinnedTodo(wPin) === 'Todo: 2/3 done' &&
    wv.pinnedTodo(wv.newParser()) === '' && wv.pinnedTodo(null) === '',
    JSON.stringify([wPinOld, wPinRows, wv.pinnedTodo(wPin)]));
// back in the queue after a try - the limit mid-run: Open chat, the tab the
// handover closed put back by nothing else until the next run
const hBack = wv.headerHtml({ seq: 15, title: 'T', state: 'queued', startedAt: '2026-09-28T10:00:00Z', provider: 'claude', sessionId: 'x',
    history: [{ state: 'queued', why: 'limited mid-run, continues at 14:05' }], result: { kind: 'limited' } }, {});
const hNever = wv.headerHtml({ seq: 15, title: 'T', state: 'queued', provider: 'claude', sessionId: 'x' }, {});
check('watch: a job back in the queue after a try offers Open chat; one never tried does not',
    hBack.includes('data-act="open"') && !hBack.includes('data-act="cancel"') && !hNever.includes('data-act="open"') &&
    wv.headerHtml({ seq: 15, state: 'queued', attempts: 1, provider: 'claude', sessionId: 'x' }, {}).includes('data-act="open"'), hBack + ' | ' + hNever);
// the page's own script, run against a DOM of just what it touches: how
// often it looks through the page, and how many times it puts rows in
const pageRun = () => {
    const stats = { lookups: 0, rowsAppends: 0 };
    let rowsEl = null;
    class El {
        constructor(tag) { this.tag = tag; this.kids = []; this.parent = null; this.attrs = {}; this.text = ''; this.html = ''; }
        get firstElementChild() { return this.kids[0] || null; }
        appendChild(c) {
            if (this === rowsEl) stats.rowsAppends++;
            for (const k of c.frag ? c.kids.splice(0) : [c]) { if (k.parent) k.remove(); k.parent = this; this.kids.push(k); }
            return c;
        }
        replaceWith(n) { const p = this.parent; p.kids[p.kids.indexOf(this)] = n; n.parent = p; this.parent = null; }
        remove() { if (this.parent) { this.parent.kids.splice(this.parent.kids.indexOf(this), 1); this.parent = null; } }
        getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
        querySelector(sel) { stats.lookups++; const m = /data-i=\\?"(\d+)/.exec(sel); return (m && this.kids.find(k => k.attrs['data-i'] === m[1])) || null; }
        set textContent(v) { for (const k of this.kids) k.parent = null; this.kids = []; this.text = v; }
        get textContent() { return this.text; }
        set innerHTML(h) { this.html = h; }
    }
    const make = (tag) => {
        const e = new El(tag);
        if (tag === 'template') Object.defineProperty(e, 'innerHTML', { set(h) { const m = /data-i="(\d+)"/.exec(h); const el = new El('div'); if (m) el.attrs['data-i'] = m[1]; el.html = h; e.content = { firstElementChild: el }; } });
        return e;
    };
    const els = { head: new El('header'), pin: new El('div'), earlier: new El('div'), rows: new El('main') };
    rowsEl = els.rows;
    let onMsg = null;
    const doc = { getElementById: (id) => els[id], createElement: make, createDocumentFragment: () => { const f = new El('#fragment'); f.frag = true; return f; },
        querySelectorAll: () => { stats.lookups++; return []; }, addEventListener() { }, body: { scrollHeight: 0 } };
    const win = { addEventListener: (t, cb) => { if (t === 'message') onMsg = cb; }, innerHeight: 0, scrollY: 0, scrollTo() { } };
    const src = /<script nonce="[^"]*">([\s\S]*)<\/script>/.exec(wv.pageHtml('n', 'j'))[1];
    require('vm').runInNewContext(src, { document: doc, window: win, acquireVsCodeApi: () => ({ setState() { }, postMessage() { } }), setInterval: () => 0 });
    return { els, stats, send: (m) => { stats.lookups = 0; stats.rowsAppends = 0; onMsg({ data: m }); }, ids: () => els.rows.kids.map(k => Number(k.attrs['data-i'])) };
};
const pRows = (from, n, word) => Array.from({ length: n }, (_, k) => ({ i: from + k, html: '<div class="row text" data-i="' + (from + k) + '">' + (word || 'r') + '</div>' }));
const pg = pageRun();
pg.send({ reset: true, rows: pRows(0, 3000) });
// tick's own looks for the clocks: two a message, whatever the rows
const pg1 = [pg.stats.lookups, pg.stats.rowsAppends, pg.els.rows.kids.length];
pg.send({ rows: pRows(5, 1, 'changed') });
const pg2 = [pg.stats.lookups, pg.els.rows.kids.length, pg.els.rows.kids[5].html.includes('changed')];
pg.send({ rows: pRows(3000, 2010) });
const pg3 = [pg.els.rows.kids.length, pg.ids()[0], pg.ids()[4999]];
pg.send({ rows: pRows(3, 1, 'late'), earlier: '10 earlier rows are not kept here - Log has them' });
const pg4 = [pg.els.rows.kids.length, pg.ids().includes(3), pg.els.earlier.text];
pg.send({ reset: true, rows: pRows(20, 2) });
check('watch page: a full batch - the page loaded again - built apart and put in at once, with no look through the page per row; a row changed found by its place; only the last 5000 kept, one changed after it went left out; the earlier ones said',
    pg1[0] === 2 && pg1[1] === 1 && pg1[2] === 3000 && pg2[0] === 2 && pg2[1] === 3000 && pg2[2] &&
    pg3[0] === 5000 && pg3[1] === 10 && pg3[2] === 5009 && pg4[0] === 5000 && pg4[1] === false && /^10 earlier rows/.test(pg4[2]) &&
    pg.ids().join() === '20,21' && pg.stats.rowsAppends === 1,
    JSON.stringify([pg1, pg2, pg3, pg4, pg.ids().slice(0, 5)]));

const good = '{"busy":false,"oldProcess":"ended","outcome":"ok","hostPids":[1234]}';
check('the verdict: the last JSON line, noise before it ignored', (ext._parseVerdict('loading\r\nWARNING: x\r\n' + good + '\r\n') || {}).oldProcess === 'ended');
check('bad JSON, or a field of the wrong type, is no verdict', ext._parseVerdict('{"busy":fals') === null &&
    ext._parseVerdict('{"busy":"no","oldProcess":"ended","outcome":"ok","hostPids":[]}') === null &&
    ext._parseVerdict('{"busy":false,"oldProcess":"gone","outcome":"ok","hostPids":[]}') === null &&
    ext._parseVerdict('{"busy":false,"oldProcess":"ended","outcome":"ok","hostPids":["1"]}') === null && ext._parseVerdict('') === null);
const of = ext._openFiles();
check('the open requests: data/open-request beside the reload one', of.length === 1 && of[0] === path.join(ext._defaultFolder(require('os').homedir()), 'data', 'open-request'));
cfgVals['chatManager.folder'] = path.resolve('/t/tool');
check('both follow chatManager.folder', ext._signalFiles()[0] === path.resolve('/t/tool/data/reload-request') &&
    ext._openFiles()[0] === path.resolve('/t/tool/data/open-request'));
cfgVals['chatManager.folder'] = '~/elsewhere';
check('and a folder under ~ is under the home folder', ext._toolFolder() === path.join(require('os').homedir(), 'elsewhere'), ext._toolFolder());
delete cfgVals['chatManager.folder'];
cfgVals['chatManagerReload.signalFile'] = path.resolve('/x/data/reload-request');
check('unset, the old extension\'s signalFile still places them', ext._openFiles()[0] === path.resolve('/x/data/open-request'));
cfgVals['chatManager.folder'] = path.resolve('/t/tool');
check('but chatManager.folder wins over it', ext._toolFolder() === path.resolve('/t/tool'));
delete cfgVals['chatManager.folder'];
delete cfgVals['chatManagerReload.signalFile'];
cfgVals['chatManagerReload.showFresh'] = false;
const oldOff = ext._showFresh();
cfgVals['chatManager.showFresh'] = true;
const newOn = ext._showFresh();
delete cfgVals['chatManagerReload.showFresh'];
delete cfgVals['chatManager.showFresh'];
check('an old chatManagerReload setting is read where the new one is unset, and the new one wins', oldOff === false && newOn === true && ext._showFresh() === true);

// the whole path, request file to reload, with what the window would do recorded
(async () => {
    const fs = require('fs');
    const realGet = ext._getVerdict;
    // Show it's check: chatq-overlay.exe --show-it alone, no PowerShell
    {
        const cpMod = require('child_process'), skinsMod = require('../extension/skins'), su = require('../extension/setup');
        const execWas = cpMod.execFile, exeWas = skinsMod._exeFor, natWas = su._nativeOf, platWas = Object.getOwnPropertyDescriptor(process, 'platform');
        const warnWas = stub.window.showWarningMessage;
        const setPlat = (p) => Object.defineProperty(process, 'platform', { value: p, configurable: true });
        const vline = '{"busy":false,"oldProcess":"ended","outcome":"ok","hostPids":[7]}';
        const runs = [], warned = [];
        // what the next exe answers: [err, stdout]
        let nat = [null, vline], exeAt = 'C:\\t\\bin\\chatq-overlay.exe', macAt = '/t/bin/chatq-overlay';
        cpMod.execFile = (exe, args, opt, cb) => { runs.push({ exe, args, opt }); const r = nat; setImmediate(() => cb(r[0], r[1])); };
        skinsMod._exeFor = () => exeAt;
        su._nativeOf = () => ({ exe: macAt, expected: '/t/bin/chatq-overlay' });
        stub.window.showWarningMessage = async (m) => { warned.push(m); };
        const file = 'C:\\t\\data\\x';
        const req = { sessionId: SID, cwd: 'D:\\w', home: 'D:\\h' };
        const go = async (o, r2) => { runs.length = 0; logged.length = 0; const v = await realGet(r2 || req, file, o); return { v, n: runs.length, log: logged.join('\n') }; };
        const err = (code, extra) => Object.assign(new Error('x'), { code }, extra);
        const GRACE = { grace: 8, hostPid: 4321, startedBefore: '2026-12-04T01:02:03.456Z' };
        try {
            setPlat('win32');
            ext._setExtensionPath('C:\\ext');
            let r = await go({ judgeOnly: true });
            check('Show it check: the exe run once, its verdict taken, one line "native"',
                r.v && r.v.oldProcess === 'ended' && r.n === 1 && r.log === 'Show it check: native', JSON.stringify(r));
            check('its argv: --show-it first, then the root, sid, cwd, home and the flags it was given; a timeout and windowsHide',
                runs[0].exe === exeAt && runs[0].args.join('|') === ['--show-it', '--root', ext._toolFolder(), '--sid', SID, '--cwd', 'D:\\w', '--home', 'D:\\h', '--judge-only'].join('|') &&
                runs[0].opt.windowsHide === true && runs[0].opt.timeout === 20000, JSON.stringify(runs[0]));
            const ga = ext._showItArgs({ sessionId: SID, cwd: 'D:\\w' }, GRACE);
            check('a grace call: --grace, --host-pid and --started-before in the ISO text, no --home or --judge-only',
                ga.slice(3).join('|') === ['--sid', SID, '--cwd', 'D:\\w', '--grace', '8', '--host-pid', '4321', '--started-before', GRACE.startedBefore].join('|'), ga.join(' '));
            await go(GRACE);
            check('and a grace call gets its grace on top of its time', runs[0].opt.timeout === 8000 + 20000, runs[0].opt.timeout);
            nat = [null, 'noise\r\nWARNING: x\r\n' + vline + '\r\n'];
            check('the verdict is the last JSON line, whatever is before it', (await go({ judgeOnly: true })).v.hostPids[0] === 7);
            nat = [null, 'nothing'];
            check('exit 0 with no verdict is null', (await go({ judgeOnly: true })).v === null);
            for (const [name, e] of [['killed by its timeout', err(null, { killed: true, signal: 'SIGTERM' })], ['exit 1', err(1)], ['exit 2', err(2)], ['exit 3', err(3)]]) {
                nat = [e, '']; r = await go(GRACE);
                check('a failed check, ' + name + ': null, the exe run once, said in the log and in no message', r.v === null && r.n === 1 && /^Show it check failed: /.test(r.log) && !warned.length, JSON.stringify([r, warned]));
            }
            nat = [err('EPERM'), ''];
            su._forgetSaid();
            r = await go({ judgeOnly: true });
            const r2 = await go({ judgeOnly: true });
            check('a blocked exe: null, and said in one message a window, not one a click',
                r.v === null && r2.v === null && warned.length === 1 && /Windows blocked it/.test(warned[0]) && /^chatq-overlay\.exe /.test(warned[0]), JSON.stringify(warned));
            exeAt = null; nat = [null, vline]; r = await go({ judgeOnly: true });
            check('no exe: null and nothing started', r.v === null && r.n === 0 && /^Show it check failed: no program/.test(r.log), JSON.stringify(r));
            exeAt = 'C:\\t\\bin\\chatq-overlay.exe';
            setPlat('darwin'); r = await go({ judgeOnly: true });
            check('a Mac runs the tool folder\'s program, never the payload\'s', r.v && r.n === 1 && runs[0].exe === macAt, JSON.stringify(runs));
            setPlat('linux'); r = await go({ judgeOnly: true });
            check('Linux: nothing started, Windows and Mac only for now', r.v === null && r.n === 0 && /Windows and Mac only for now/.test(r.log), JSON.stringify(r));
            setPlat('win32');
            r = await go({ judgeOnly: true }, { sessionId: "x'; y", cwd: 'C:\\' });
            check('a session id that is no GUID runs nothing, and logs only "not a session id"', r.v === null && r.n === 0 && /^not a session id: /.test(r.log), r.log);
        } finally {
            cpMod.execFile = execWas; skinsMod._exeFor = exeWas; su._nativeOf = natWas; stub.window.showWarningMessage = warnWas;
            Object.defineProperty(process, 'platform', platWas);
            ext._setExtensionPath('');
        }
    }
    const calls = [];
    stub.commands.executeCommand = (c) => { calls.push(c); };
    stub.window.showInformationMessage = async (m) => { calls.push('ask'); };
    stub.window.showWarningMessage = async (m) => { calls.push('warn'); };
    const state = {};
    // VS Code's Memento, over a plain object
    const memo = (o) => ({ get: (k) => o[k], update: async (k, v) => { o[k] = v; } });
    const context = { globalState: memo(state) };
    const dir = path.join(__dirname, '.sandbox');
    fs.mkdirSync(dir, { recursive: true });
    // a Claude home holding no chats: a label is looked up in the folder's
    // chats, and a test never reads the real ~/.claude
    const noHome = path.join(dir, 'ext-nohome');
    process.env.CLAUDE_CONFIG_DIR = noHome;
    const file = path.join(dir, 'extension-check-request.json');
    const put = (id) => fs.writeFileSync(file, JSON.stringify(ran({ id, cwd: path.resolve('/work/projA'), at: new Date().toISOString() })));
    const tick = () => new Promise(r => setTimeout(r, 20));
    put('r1');
    ext._check(context, file, true);
    await tick();
    check('a window just opened takes a recent queued run as seen, and neither asks nor reloads',
        calls.length === 0 && state['chatManagerReload.lastSeenId'] === 'r1');
    fs.writeFileSync(file, JSON.stringify({ id: 'n1', kind: 'new', title: 'T', cwd: path.resolve('/work/projA'), at: new Date().toISOString() }));
    ext._check(context, file, true);
    await tick();
    check('and the new chat a run started too - no reload would list it anyway',
        calls.length === 0 && state['chatManagerReload.lastSeenId'] === 'n1');
    put('r2');
    ext._check(context, file, false);
    await tick();
    check('one that was open reloads by itself', calls.join() === 'workbench.action.reloadWindow' && state['chatManagerReload.lastSeenId'] === 'r2');
    calls.length = 0;
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    put('r3');
    ext._check(context, file, false);
    await tick();
    folders.pop();
    check('a multi-root one asks instead', calls.join() === 'ask');
    calls.length = 0;
    const newButtons = [];
    const plainInfo = stub.window.showInformationMessage;
    stub.window.showInformationMessage = async (m, ...b) => { calls.push('ask'); newButtons.push(b.length); };
    fs.writeFileSync(file, JSON.stringify({ id: 'n2', kind: 'new', title: 'T', cwd: path.resolve('/work/projA'), at: new Date().toISOString() }));
    ext._check(context, file, false);
    await tick();
    stub.window.showInformationMessage = plainInfo;
    check('a new chat a run started, in a window open on its folder: said, with no reload offered - it would cut off what works here and list nothing',
        calls.join() === 'ask' && newButtons.join() === '0', calls.join() + ' ' + newButtons.join());

    // two requests inside one poll: the newest is the file, the one before it
    // under earlier - each taken once, oldest first
    const del = (id, title, x) => Object.assign({ id, kind: 'deleted', title, busy: false, cwd: path.resolve('/work/projA'), at: new Date().toISOString() }, x);
    const saidDel = [];
    stub.window.showInformationMessage = async (m) => { calls.push('ask'); saidDel.push(m); };
    calls.length = 0;
    fs.writeFileSync(file, JSON.stringify(Object.assign(del('d2', 'B'), { earlier: [del('d1', 'A'), { kind: 'deleted', title: 'no id' }] })));
    const rq2 = ext._requestsOf(file);
    ext._check(context, file, false);
    await tick();
    const d2Calls = calls.join(), d2Said = saidDel.slice();
    ext._check(context, file, false);
    await tick();
    const d2Again = calls.join();
    const d2Last = state['chatManagerReload.lastSeenId'], d2Seen = state['chatManager.seenIds'].slice(-2).join();
    // the script's next write: the newest on top, the last one carried
    fs.writeFileSync(file, JSON.stringify(Object.assign(del('d3', 'C'), { earlier: [del('d2', 'B')] })));
    calls.length = 0;
    saidDel.length = 0;
    ext._check(context, file, false);
    await tick();
    stub.window.showInformationMessage = plainInfo;
    check('a file of two requests: each asked once, the earlier first - one with no id passed by - and taken as seen, the newest in the one key an older extension reads',
        rq2.map(r => r.id || '-').join() === 'd1,d2' && rq2[1].earlier === undefined &&
        d2Calls === 'ask,ask' && /^Deleted "A"\./.test(d2Said[0]) && /^Deleted "B"\./.test(d2Said[1]) && d2Again === d2Calls &&
        d2Last === 'd2' && d2Seen === 'd1,d2', d2Calls + ' | ' + d2Said.join(' | ') + ' | ' + d2Last + ' ' + d2Seen);
    check('the next write carries the last: only the new one asked', calls.join() === 'ask' && /^Deleted "C"\./.test(saidDel[0]) &&
        state['chatManagerReload.lastSeenId'] === 'd3', calls.join() + ' | ' + saidDel.join(' | '));
    // what another window's write of the list dropped: this window's own
    // memory still has it
    state['chatManager.seenIds'] = [];
    delete state['chatManagerReload.lastSeenId'];
    calls.length = 0;
    ext._check(context, file, false);
    await tick();
    const lostList = calls.join();
    const state2 = {};
    const many = { globalState: memo(state2) };
    for (let i = 0; i < 204; i++) {
        fs.writeFileSync(file, JSON.stringify(del('m' + i, 'M', { kind: 'new' })));
        ext._check(many, file, true);
    }
    await tick();
    check('seen ids: this window\'s own kept beside globalState; globalState keeps the last 200, more than a file carries',
        lostList === '' && state2['chatManager.seenIds'].length === 200 && state2['chatManager.seenIds'][199] === 'm203' && state2['chatManager.seenIds'][0] === 'm4',
        lostList + ' ' + JSON.stringify(state2['chatManager.seenIds']));
    check('an older script\'s file, or one no object, is one request or none', ext._requestsOf(file).length === 1 &&
        (fs.writeFileSync(file, '[{"id":"x"}]'), ext._requestsOf(file).length === 0) && (fs.writeFileSync(file, 'nope'), ext._requestsOf(file).length === 0));
    // the first look after an update from an extension that kept one id: no
    // list yet, and every request up to that id was the old extension's -
    // taken as seen, never asked again; an id the file no longer holds is
    // older than all it does, and none is
    const upTry = (legacy) => {
        const st = { 'chatManagerReload.lastSeenId': legacy };
        const ctx = { globalState: memo(st) };
        fs.writeFileSync(file, JSON.stringify(Object.assign(del('g3', 'C'), { earlier: [del('g1', 'A'), del('g2', 'B')] })));
        saidDel.length = 0;
        ext._check(ctx, file, true);
        return st;
    };
    stub.window.showInformationMessage = async (m) => { saidDel.push(m); };
    const upSt = upTry('g2');
    await tick();
    const upSaid = saidDel.map(m => m.slice(0, 11)).join('|');
    const goneSt = upTry('gone');
    await tick();
    const goneSaid = saidDel.map(m => m.slice(0, 11)).join('|');
    stub.window.showInformationMessage = plainInfo;
    check('after an update from an extension that kept one id: what the file carries up to it taken as seen, only the newer asked; an id it no longer holds - all asked',
        upSaid === 'Deleted "C"' && upSt['chatManager.seenIds'].join() === 'g1,g2,g3' &&
        goneSaid === 'Deleted "A"|Deleted "B"|Deleted "C"' && goneSt['chatManager.seenIds'].join() === 'g1,g2,g3', upSaid + ' / ' + goneSaid);

    // --- the commands each way runs -------------------------------------------
    // every wait to nothing; the ages a request may have stay what they are.
    // labelBudget 0 is no limit: a slow machine never answers shared for it
    for (const k of ['retry', 'tabSettle', 'tabRecount', 'startupOpen', 'commandTimeout', 'labelBudget']) ext._timing[k] = 0;
    claudeHere = true;
    // the Claude extension as S29 saw it: editor.open (pinned to a tab) and
    // primaryEditor.open each reveal a panel the chat has, or make one, loaded
    // from disk
    // two groups, side by side; the second one empty and never shown until
    // a test puts it there
    const tabs = [], tabs2 = [];
    const active = { tab: undefined }, active2 = { tab: undefined };
    // peek: called each time the first group's front tab is read, for a tab
    // that turns up between two looks
    let peek = null;
    // isActive as VS Code's own TabGroup has it, the same answer activeTabGroup gives
    const group = { viewColumn: 1, get tabs() { return tabs; }, get activeTab() { if (peek) peek(); return active.tab; }, get isActive() { return activeGroup === group; } };
    const group2 = { viewColumn: 2, get tabs() { return tabs2; }, get activeTab() { return active2.tab; }, get isActive() { return activeGroup === group2; } };
    const slot = (g) => (g === group2 ? { list: tabs2, act: active2 } : { list: tabs, act: active });
    let groupsNow = [group], activeGroup = group, makeIn = group;
    // [undefined]: the label of a tab opened with no chat id - a new chat's
    const titles = { [SID]: 'T', [undefined]: 'Claude Code' };
    let fail = {};
    let makeLater = 0;
    // onMake: called with the chat's id as an open makes its new tab - where
    // the Claude extension would start the tab's claude process
    let onMake = null;
    let revealMode = 'normal';
    // never: the command given never settles
    let never = '';
    // focusStuck: a group focus command that moves nothing
    let focusStuck = false;
    // isActive: in front of its own group, as VS Code's Tab has it
    const claudeTab = (sid, label, g) => ({ label, sid, input: new TabInputWebview('claudeVSCodePanel'), group: g || group, get isActive() { return slot(this.group).act.tab === this; } });
    // the chat's tab put in the first group, and the first tab of it in front
    const frontTab = () => { tabs.push(claudeTab(SID, 'T')); active.tab = tabs[0]; };
    stub.window.tabGroups = {
        get all() { return groupsNow; }, get activeTabGroup() { return activeGroup; },
        close: async (t) => {
            calls.push('close:' + t.label);
            const s = slot(t.group);
            s.list.splice(s.list.indexOf(t), 1);
            if (s.act.tab === t) s.act.tab = s.list[0];
            return true;
        }
    };
    const bars = [];
    stub.window.setStatusBarMessage = (m, ms) => { bars.push(m); return { dispose() { } }; };
    // every open's arguments after the command, as the Claude extension got
    // them, refused or not; onFail: called as a command is refused
    const openArgs = [];
    let onFail = null;
    stub.commands.executeCommand = async (c, sid, ...rest) => {
        calls.push(c);
        const isOpen = c === 'claude-vscode.editor.open' || c === 'claude-vscode.primaryEditor.open';
        if (isOpen) openArgs.push([sid, ...rest]);
        if (never === c) return new Promise(() => { });
        if (fail[c]) { fail[c]--; if (onFail) onFail(c); throw new Error('boom'); }
        // a group focused by its place, as VS Code's own commands do
        const fg = /^workbench\.action\.focus(First|Second)EditorGroup$/.exec(c);
        if (fg) { if (!focusStuck) activeGroup = fg[1] === 'First' ? group : group2; return; }
        if (isOpen) {
            const have = tabs.concat(tabs2).find(t => t.sid === sid);
            if (revealMode === 'nothing') return;
            if (have) { slot(have.group).act.tab = have; return; }
            const make = () => { const t = claudeTab(sid, titles[sid], makeIn); const s = slot(makeIn); s.list.push(t); s.act.tab = t; if (onMake) onMake(sid); };
            if (makeLater) setTimeout(make, makeLater); else make();
        }
    };
    let answer, warnAnswer;
    const asked = [];
    stub.window.showInformationMessage = async (m, ...b) => { calls.push('ask'); asked.push(m); return b.includes(answer) ? answer : undefined; };
    stub.window.showWarningMessage = async (m, ...b) => { calls.push('warn'); asked.push(m); return b.includes(warnAnswer) ? warnAnswer : undefined; };
    const reqT = { kind: 'ran', sessionId: SID, title: 'T' };
    // the chip's open of the chat, nothing holding it unless x says so
    const openT = (x) => ext._openTab(Object.assign({ kind: 'open', sessionId: SID, title: 'T', oldProcess: 'none', hostPids: [] }, x));
    const reset = () => {
        calls.length = 0; asked.length = 0; tabs.length = 0; tabs2.length = 0; active.tab = undefined; active2.tab = undefined; fail = {}; makeLater = 0;
        revealMode = 'normal'; peek = null; groupsNow = [group]; activeGroup = group; makeIn = group; never = ''; warnAnswer = undefined; focusStuck = false;
        openArgs.length = 0; claudeVer = '2.1.283'; onFail = null;
    };
    // the chat's tab up, and its group - Claude tabs alone - unlocked
    const OPEN = 'claude-vscode.editor.open';
    const OPEN_FULL = 'claude-vscode.primaryEditor.open';
    const UNLOCK = 'workbench.action.unlockEditorGroup';
    const OPENED = OPEN + ',' + UNLOCK;

    check('Reload Webviews and the side bar\'s focus are gone', ext._showWebviews === undefined && ext._focus === undefined);

    reset();
    const r1 = await ext._showTab(reqT);
    check('a tab: none open - one open, loaded from disk, nothing closed, and its group of Claude tabs unlocked', r1 === 'new' && calls.join() === OPENED, calls.join());
    // an ordinary tab, never a full editor: primaryEditor.open's has no header
    // - no title, no Session history, no New session
    const pin = (col) => JSON.stringify([SID, null, col, null, false, { programmatic: 'pin-to-panel' }]);
    check('the open: editor.open with the chat id, no prompt, a column, no group, fullEditor false, pinned to a tab',
        openArgs.length === 1 && JSON.stringify(openArgs[0]) === pin(-1) && openArgs[0].length === 6 &&
        openArgs[0][1] === undefined && openArgs[0][3] === undefined, JSON.stringify(openArgs));
    const note = (g) => ({ label: 'notes.md', input: new TabInputText('x'), group: g || group });
    const SID2x = '33333333-3333-4333-8333-333333333333';
    const col = (setup) => { reset(); setup(); return ext._claudeColumn(); };
    const cols = [
        col(() => { tabs.push(claudeTab(SID2x, 'A')); }),
        col(() => { groupsNow = [group, group2]; tabs.push(claudeTab(SID2x, 'A'), note()); tabs2.push(claudeTab(SID2x, 'B', group2)); }),
        col(() => { tabs.push(claudeTab(SID2x, 'A'), note()); }),
        col(() => { tabs.push(note()); }),
        col(() => { groupsNow = [group, group2]; activeGroup = group2; tabs.push(claudeTab(SID2x, 'A')); tabs2.push(claudeTab(SID2x, 'B', group2)); }),
        col(() => { groupsNow = [group, group2]; activeGroup = group2; tabs.push(claudeTab(SID2x, 'A')); tabs2.push(note(group2)); }),
        col(() => { activeGroup = undefined; tabs.push(note()); }),
        // a group holding a Claude tab among others counts only while active
        col(() => { groupsNow = [group, group2]; activeGroup = group2; tabs.push(claudeTab(SID2x, 'A'), note()); tabs2.push(note(group2)); }),
        // an empty group is no group of Claude tabs alone
        col(() => { groupsNow = [group, group2]; activeGroup = group2; tabs2.push(note(group2)); })
    ];
    check('the column, as primaryEditor.open picks it: a group of Claude tabs alone, the active one first; else the active group when it holds one; else the active group',
        cols.join() === '1,2,1,-1,2,1,-1,-1,-1', cols.join());
    // editor.open refused, not timed out: primaryEditor.open once, as before
    // 0.8.1 - a tab without its header beats none
    reset();
    logged.length = 0;
    fail[OPEN] = 1;
    const fb1 = await openT();
    const fb1Calls = calls.join(), fb1Logged = logged.slice();
    reset();
    fail[OPEN] = 1;
    const fb2 = await ext._showTab(reqT);
    check('editor.open refused: primaryEditor.open with the chat id alone, the tab opens, and the log says it has no header - for the chip and Show it alike',
        fb1 === 'new' && fb1Calls === OPEN + ',' + OPEN_FULL + ',' + UNLOCK && fb1Logged.some(l => /^claude-vscode\.editor\.open failed: boom/.test(l)) &&
        fb1Logged.includes('opened with ' + OPEN_FULL + ' instead - that tab has no header') &&
        fb2 === 'new' && calls.join() === OPEN + ',' + OPEN_FULL + ',' + UNLOCK && JSON.stringify(openArgs[1]) === JSON.stringify([SID]),
        fb1 + ' ' + fb1Calls + ' / ' + fb2 + ' ' + calls.join() + ' | ' + fb1Logged.join(' | '));
    // both refused, and the groups change before the retry: the column is
    // worked out again
    reset();
    fail[OPEN] = 1;
    fail[OPEN_FULL] = 1;
    onFail = (c) => { if (c === OPEN) { groupsNow = [group, group2]; tabs2.push(claudeTab(SID2x, 'B', group2)); } };
    const rt = await openT();
    check('both refused once: tried again, the column worked out again for the retry',
        rt !== 'failed' && calls.slice(0, 3).join() === OPEN + ',' + OPEN_FULL + ',' + OPEN && openArgs[0][2] === -1 && openArgs[2][2] === 2,
        rt + ' ' + calls.join() + ' ' + JSON.stringify(openArgs));
    reset();
    claudeVer = '2.1.280';
    const oldCall = JSON.stringify(ext._openCall(SID));
    claudeVer = '';
    const noVer = JSON.stringify(ext._openCall(SID));
    claudeVer = '2.1.281';
    const atMin = ext._openCall(SID)[0];
    claudeVer = '2.1.200';
    const oldOpen = await openT();
    check('a Claude extension before 2.1.281, or of no version: primaryEditor.open with the chat id alone, and the tab opens; from 2.1.281 editor.open',
        oldCall === JSON.stringify([OPEN_FULL, SID]) && noVer === oldCall && atMin === OPEN && oldOpen === 'new' && calls.join() === OPEN_FULL + ',' + UNLOCK,
        oldCall + ' ' + noVer + ' ' + atMin + ' ' + oldOpen + ' ' + calls.join());
    check('versions: major, minor and patch as numbers, a suffix left aside; no version is none',
        ext._versionAtLeast('2.1.281', '2.1.281') && ext._versionAtLeast('2.1.290', '2.1.281') && ext._versionAtLeast('2.2.0', '2.1.281') &&
        ext._versionAtLeast('10.0.0', '2.1.281') && ext._versionAtLeast('2.1.283-beta.1', '2.1.281') && !ext._versionAtLeast('2.1.280', '2.1.281') &&
        !ext._versionAtLeast('2.0.999', '2.1.281') && !ext._versionAtLeast('', '2.1.281') && !ext._versionAtLeast(undefined, '2.1.281') && !ext._versionAtLeast('2.1', '2.1.281'));
    reset();
    const other = { label: 'notes.md', input: new TabInputText('x'), group };
    tabs.push(claudeTab(SID, 'T'), other);
    active.tab = other;
    const r2 = await ext._showTab(reqT);
    check('a stale tab brought forward, with the chat\'s title - closed and opened again',
        r2 === 'reopened' && calls.join() === OPEN + ',close:T,' + OPEN && tabs.length === 2, calls.join());
    check('and the column worked out again for the second open: the stale tab\'s group, then - that tab closed - the active group',
        openArgs.map(a => a[2]).join() === '1,-1', openArgs.map(a => a[2]).join());
    reset();
    tabs.push(claudeTab(SID, 'Some other title'), other);
    active.tab = other;
    const r3 = await ext._showTab(reqT);
    check('a title that does not match: nothing closed, and says so', r3 === 'stale' && !calls.some(c => c.startsWith('close:')) &&
        asked[0] === '"T" is already open in a tab that could not be refreshed. Close that tab and open the chat again.', calls.join());
    reset();
    // the chat of 27 characters whose tab read "Extension icon IMG_8588." and an ellipsis
    const longT = 'Extension icon IMG_8588.jpg';
    const shortT = ext._claudeTabLabel(longT);
    tabs.push(claudeTab(SID, shortT), other);
    active.tab = other;
    const r3b = await ext._showTab(Object.assign({}, reqT, { title: longT }));
    check('a stale tab whose label the Claude extension shortened - closed and opened again',
        r3b === 'reopened' && calls.join() === OPEN + ',close:' + shortT + ',' + OPEN, calls.join());
    reset();
    tabs.push(claudeTab(SID, 'Claude Code'), other);
    active.tab = other;
    const r3c = await ext._showTab(Object.assign({}, reqT, { title: '' }));
    check('a chat of no title: an untitled Claude tab is never taken for it', r3c === 'stale' && !calls.some(c => c.startsWith('close:')), calls.join());
    reset();
    const textT = { label: 'T', input: new TabInputText('x'), group };
    tabs.push(textT);
    active.tab = textT;
    revealMode = 'nothing';
    const r4 = await ext._showTab(reqT);
    check('an editor that is no Claude tab is never closed, whatever its title', r4 === 'stale' && !calls.some(c => c.startsWith('close:')), calls.join());
    reset();
    ext._timing.tabRecount = 40;
    makeLater = 10;
    const r5 = await ext._showTab(reqT);
    ext._timing.tabRecount = 0;
    check('a slow new tab, caught by the second look: nothing closed', r5 === 'new' && !calls.some(c => c.startsWith('close:')) && tabs.length === 1, calls.join());
    reset();
    // two chats whose titles share their first 24 characters: one label for
    // both, the other chat's tab in front, and the open doing nothing
    const SID2 = '22222222-2222-4222-8222-222222222222';
    const twinA = claudeTab(SID, shortT), twinB = claudeTab(SID2, shortT);
    tabs.push(twinA, twinB);
    active.tab = twinB;
    revealMode = 'nothing';
    const r6 = await ext._showTab(Object.assign({}, reqT, { title: longT }));
    check('two chats of one shortened label, the other one\'s tab in front: never closed, and says so',
        r6 === 'stale' && !calls.some(c => c.startsWith('close:')) && tabs.length === 2 && asked[0] === ext._texts.staleTab({ title: longT }), r6 + ' ' + calls.join());
    reset();
    frontTab();
    ext._timing.tabRecount = 100;
    revealMode = 'nothing';
    // the chat's new tab comes only after both looks the first one takes
    setTimeout(() => { const t = claudeTab(SID2, 'T2'); tabs.push(t); active.tab = t; }, 150);
    const r7 = await ext._showTab(reqT);
    ext._timing.tabRecount = 0;
    check('the front tab unchanged: one more look before closing it, and a new tab found then is left', r7 === 'new' && !calls.some(c => c.startsWith('close:')), r7 + ' ' + calls.join());
    reset();
    // the chip's open stops looking once it knows: a new tab come late, or
    // the chat's own tab brought to the front - not the whole 1.9 s. The
    // first wait is the long one, so a loaded PC has room below it
    ext._timing.tabSettle = 1500; ext._timing.tabRecount = 400;
    makeLater = 30;
    let qkAt = Date.now();
    const qk1 = await openT();
    const qk1Ms = Date.now() - qkAt;
    reset();
    tabs.push(claudeTab(SID, 'T'), other);
    active.tab = other;
    qkAt = Date.now();
    const qk2 = await openT();
    const qk2Ms = Date.now() - qkAt;
    reset();
    tabs.push(claudeTab(SID, 'T'));
    active.tab = tabs[0];
    qkAt = Date.now();
    const qk3 = await openT();
    const qk3Ms = Date.now() - qkAt;
    ext._timing.tabSettle = 0; ext._timing.tabRecount = 0;
    check('the chip\'s open: a new tab come late, or its own tab brought forward, ends the look at once; its tab in front already is looked at the whole 1.9 s, a new one may yet come',
        qk1 === 'new' && qk1Ms < 1500 && qk2 === 'revealed' && qk2Ms < 1500 && qk3 === 'revealed' && qk3Ms >= 1800,
        [qk1, qk1Ms, qk2, qk2Ms, qk3, qk3Ms].join(' '));
    reset();
    const other2 = { label: 'notes.md', input: new TabInputText('x'), group };
    tabs.push(other2);
    active.tab = other2;
    const r8 = await openT();
    check('a tab in a group holding other editors: the group left as it is', r8 === 'new' && calls.join() === OPEN, calls.join());
    reset();
    fail[UNLOCK] = 1;
    logged.length = 0;
    let r9, unlockThrew = false;
    try { r9 = await openT(); } catch (e) { unlockThrew = true; }
    check('an unlock that fails is logged, never thrown, and the tab stands', r9 === 'new' && !unlockThrew && logged.some(l => /^unlocking the group failed/.test(l)),
        r9 + ' ' + logged.join(' | '));
    // the chat's tab made in a second group, while the first stays active:
    // the command would unlock the first
    reset();
    logged.length = 0;
    groupsNow = [group, group2];
    makeIn = group2;
    tabs.push(claudeTab(SID2, 'T2'));
    active.tab = tabs[0];
    const gr1 = await openT();
    const gr1Calls = calls.join();
    reset();
    groupsNow = [group, group2];
    makeIn = group2;
    activeGroup = group2;
    tabs.push(claudeTab(SID2, 'T2'));
    const gr2 = await openT();
    check('group: the one holding the chat\'s tab, and only while it is the active group - the command acts on that one',
        gr1 === 'new' && gr1Calls === OPEN && logged.some(l => l === 'group left as it is: the chat\'s tab is not in the active group') &&
        gr2 === 'new' && calls.join() === OPENED, gr1Calls + ' / ' + calls.join() + ' | ' + logged.join(' | '));
    reset();
    logged.length = 0;
    activeGroup = undefined;
    const gr3 = await openT();
    check('group: no active group - nothing unlocked, and logged as that', gr3 === 'new' && calls.join() === OPEN &&
        logged.includes('group left as it is: no active group'), calls.join() + ' | ' + logged.join(' | '));
    reset();
    logged.length = 0;
    cfgVals['claudeCode.lockEditorGroups'] = true;
    const gr4 = await openT();
    const gr4Calls = calls.join();
    reset();
    cfgVals['claudeCode.lockEditorGroups'] = false;
    const gr5 = await openT();
    delete cfgVals['claudeCode.lockEditorGroups'];
    check('group: claudeCode.lockEditorGroups set true is the user\'s choice, and left locked; set false, or unset, it is unlocked',
        gr4 === 'new' && gr4Calls === OPEN && logged.some(l => /lockEditorGroups is set true/.test(l)) && gr5 === 'new' && calls.join() === OPENED,
        gr4Calls + ' / ' + calls.join());
    {
        // preferredLocation: unset is set to panel in the user settings; set
        // to anything, sidebar too, is left alone
        const plain = stub.workspace.getConfiguration;
        const wrote = [];
        stub.workspace.getConfiguration = (sec) => Object.assign(plain(sec), { update: async (k, v, t) => { wrote.push(sec + '.' + k + '=' + v + '@' + t); } });
        const ask = stub.window.showInformationMessage;
        let answer, asked = 0;
        stub.window.showInformationMessage = async () => { asked++; return answer; };
        const mem = {};
        const ctx = { globalState: { get: (k) => mem[k], update: async (k, v) => { mem[k] = v; } } };
        answer = 'Not now';
        const p0 = await ext._preferTab(ctx);
        const w0 = wrote.length;
        answer = 'Open chats in tabs';
        const p1 = await ext._preferTab(ctx);
        cfgVals['claudeCode.preferredLocation'] = 'sidebar';
        const a1 = asked;
        const p2 = await ext._preferTab(ctx);
        delete cfgVals['claudeCode.preferredLocation'];
        answer = "Don't ask again";
        const p3 = await ext._preferTab(ctx);
        const p4 = await ext._preferTab(ctx);
        stub.workspace.getConfiguration = plain;
        stub.window.showInformationMessage = ask;
        check('tab: claudeCode.preferredLocation unset - asked; Not now writes nothing, yes sets panel in the user settings; set sidebar, left alone and not asked; Don\'t ask again is kept',
            p0 === 'later' && w0 === 0 && p1 === 'set' && p2 === 'chosen' && asked === a1 + 1 && p3 === 'declined' && p4 === 'declined'
            && wrote.join() === 'claudeCode.preferredLocation=panel@true', [p0, p1, p2, p3, p4, asked, wrote.join()].join(' '));
    }
    reset();
    frontTab();
    const gr6 = await ext._showTab(reqT);
    check('group: a stale tab closed and opened again - the new one\'s group of Claude tabs unlocked too',
        gr6 === 'reopened' && calls.join() === OPEN + ',close:T,' + OPENED && tabs.length === 1 && tabs[0].sid === SID, gr6 + ' ' + calls.join());
    // a new tab that turns up after the looks and before the close: the one
    // in front is not closed
    reset();
    tabs.push(claudeTab(SID, 'T'), other);
    active.tab = other;
    let looks = 0;
    peek = () => { if (++looks === 2) tabs.push(claudeTab(SID2, 'T2')); };
    const late = await ext._showTab(reqT);
    peek = null;
    check('a tab: one that came late, just before the close - taken as the chat\'s new tab, and nothing closed',
        late === 'new' && !calls.some(c => c.startsWith('close:')) && tabs.length === 3, late + ' ' + calls.join());
    // held working: a tab here is the chat's only when exactly one reads as it
    const heldHere = (x) => openT(Object.assign({ oldProcess: 'held', hostPids: [process.pid] }, x));
    reset();
    tabs.push(claudeTab(SID, 'T'), claudeTab(SID2, 'T'));
    const w1 = await heldHere({});
    const w1Calls = calls.join();
    reset();
    tabs.push(claudeTab(SID, 'Claude Code'));
    const w2 = await heldHere({ title: '' });
    check('an open held working here, with two tabs of its label, or of no title: counted as in no tab, and not opened',
        w1 === 'working' && w1Calls === 'ask' && w2 === 'working' && calls.join() === 'ask', w1 + ' ' + w1Calls + ' / ' + w2 + ' ' + calls.join());
    // on a Mac the window cannot be told: hostPids is empty
    reset();
    const w3 = await heldHere({ hostPids: [] });
    const w3Calls = calls.join();
    reset();
    tabs.push(claudeTab(SID, 'T'));
    const w4 = await heldHere({ hostPids: [] });
    check('an open held working where no window can be told (a Mac): refused as held here - unless exactly one tab reads as it',
        w3 === 'working' && w3Calls === 'ask' && asked.length === 0 && w4 === 'revealed' && calls.join() === OPENED, w3 + ' ' + w3Calls + ' / ' + w4 + ' ' + calls.join());
    // a command that never settles: the show queue moves on
    reset();
    logged.length = 0;
    ext._timing.commandTimeout = 30;
    never = OPEN;
    const nv1 = await ext._enqueue(() => openT());
    const nv2 = await ext._enqueue(() => ext._showTab(reqT));
    never = '';
    const nv3 = await ext._enqueue(async () => 'next');
    ext._timing.commandTimeout = 0;
    check('a command that never settles: timed out, logged, taken as failed and not asked again - and the queue goes on',
        nv1 === 'failed' && nv2 === undefined && nv3 === 'next' && calls.filter(c => c === OPEN).length === 2 &&
        logged.filter(l => l === OPEN + ' timed out after 30 ms').length === 2 && asked[0] === ext._texts.notOpened({ title: 'T' }) &&
        logged.some(l => /^show failed: .*timed out/.test(l)), nv1 + ' ' + nv2 + ' ' + nv3 + ' ' + calls.join() + ' | ' + logged.join(' | '));

    reset();
    const order = [];
    const slow = (n) => async () => { order.push(n + '1'); await new Promise(r => setTimeout(r, 15)); order.push(n + '2'); };
    const q1 = ext._enqueue(slow('a'));
    const q2 = ext._enqueue(slow('b'));
    await Promise.all([q1, q2]);
    check('two shows queued together never interleave', order.join() === 'a1,a2,b1,b2', order.join());

    // --- a deleted chat's tab, closed (closeTabs) ------------------------------
    // the script names each window holding the chat by its extension host's
    // pid: this window closes its own, only where sure, before the reload ask
    {
        const DSID = '44444444-4444-4444-8444-444444444444';
        const entry = (x) => Object.assign({ sessionId: DSID, label: 'Gone chat', title: 'Gone chat', hostPid: process.pid, cwd: path.resolve('/work/projA'), home: null }, x);
        let ctN = 0;
        const delReq = (x) => Object.assign({ id: 'ct' + (++ctN), kind: 'deleted', title: 'Gone chat', busy: false, cwd: path.resolve('/work/projA'),
            at: new Date().toISOString(), closeTabs: [entry()] }, x);
        const run = async (req, onlyRecent, ctx) => {
            fs.writeFileSync(file, JSON.stringify(req));
            await ext._check(ctx || context, file, !!onlyRecent);
            await ext._enqueue(async () => { });
            return { calls: calls.join(), asked: asked.slice() };
        };
        const reloadAsk = 'Deleted "Gone chat". Reload to refresh the chat list?';
        const closedAsk = 'Deleted "Gone chat" and closed its tab. Reload to refresh the chat list?';
        const leftSay = ext._texts.tabLeft(['"Gone chat"']);
        const gone = () => claudeTab(DSID, 'Gone chat');
        reset();
        logged.length = 0;
        tabs.push(claudeTab(SID2, 'Other'), gone(), note());
        active.tab = tabs[1];
        const c1 = await run(delReq());
        check('deleted chat\'s tab: its one Claude tab here closed, in front too, and then the reload ask, saying so',
            c1.calls === 'close:Gone chat,ask' && c1.asked.length === 1 && c1.asked[0] === closedAsk && tabs.length === 2 &&
            logged.includes('deleted 44444444: its tab "Gone chat" closed'), c1.calls + ' | ' + c1.asked.join(' | '));
        reset();
        tabs.push(gone(), claudeTab(SID2, 'Gone chat'));
        const c2 = await run(delReq());
        check('deleted chat\'s tab: a twin label here - left, said in one notice, and the reload ask as before',
            c2.calls === 'ask,ask' && c2.asked[0] === leftSay && c2.asked[1] === reloadAsk && tabs.length === 2, c2.calls + ' | ' + c2.asked.join(' | '));
        reset();
        tabs.push(claudeTab(DSID, 'Claude Code'));
        const c3 = await run(delReq({ closeTabs: [entry({ label: 'Claude Code' })] }));
        reset();
        tabs.push(claudeTab(DSID, ''));
        const c3b = await run(delReq({ closeTabs: [entry({ label: '' })] }));
        check('deleted chat\'s tab: an untitled one - "Claude Code", or no label - is never closed',
            c3.calls === 'ask,ask' && c3.asked[0] === leftSay && c3b.calls === 'ask,ask' && tabs.length === 1, c3.calls + ' / ' + c3b.calls);
        reset();
        tabs.push({ label: 'Gone chat', input: new TabInputWebview('chatManager.watch'), group }, { label: 'Gone chat', input: new TabInputText('x'), group });
        const c4 = await run(delReq());
        check('deleted chat\'s tab: a watch panel, or another editor, of that label is never closed - no Claude tab of it here, nothing to say',
            c4.calls === 'ask' && c4.asked[0] === reloadAsk && tabs.length === 2, c4.calls);
        reset();
        tabs.push(gone());
        const c5 = await run(delReq({ closeTabs: [entry({ hostPid: 999777 })] }));
        check('deleted chat\'s tab: another window\'s entry does nothing here', c5.calls === 'ask' && c5.asked[0] === reloadAsk && tabs.length === 1, c5.calls);
        // working: its registry entry busy, in the Claude home it lives under
        const wHome = path.join(dir, 'ext-closetabs-home');
        fs.rmSync(wHome, { recursive: true, force: true });
        fs.mkdirSync(path.join(wHome, 'sessions'), { recursive: true });
        fs.writeFileSync(path.join(wHome, 'sessions', '999301.json'), JSON.stringify({ pid: 999301, sessionId: DSID, cwd: path.resolve('/work/projA'),
            startedAt: Date.now(), status: 'busy', entrypoint: 'claude-vscode' }));
        aliveSet.add(999301);
        reset();
        logged.length = 0;
        tabs.push(gone());
        const c6 = await run(delReq({ closeTabs: [entry({ home: wHome })] }));
        aliveSet.delete(999301);
        fs.rmSync(wHome, { recursive: true, force: true });
        check('deleted chat\'s tab: the chat working - left, and said',
            c6.calls === 'ask,ask' && c6.asked[0] === leftSay && tabs.length === 1 && logged.includes('deleted 44444444: its tab "Gone chat" not closed - the chat is working'),
            c6.calls + ' | ' + logged.join(' | '));
        // at startup, or old: only marked
        reset();
        tabs.push(gone());
        const sReq = delReq();
        const c7 = await run(sReq, true);
        const c7b = await run(sReq);
        reset();
        tabs.push(gone());
        const c8 = await run(delReq({ at: new Date(Date.now() - 3 * 60000).toISOString() }));
        check('deleted chat\'s tab: a window just started, or a request past openMaxAge - nothing closed, and not later either',
            c7.calls === 'ask' && c7b.calls === 'ask' && c8.calls === 'ask' && c8.asked[0] === reloadAsk && tabs.length === 1, c7.calls + ' / ' + c7b.calls + ' / ' + c8.calls);
        // seen per window: another window took the reload ask and closed its
        // own tab - this one, holding the chat too, still closes its tab; once
        const st = {};
        const pReq = delReq({ closeTabs: [entry({ hostPid: 999777 }), entry()] });
        Object.assign(st, { 'chatManagerReload.lastSeenId': pReq.id, 'chatManager.seenIds': [pReq.id], [ext._closeSeenKey]: [pReq.id + '@999777'] });
        reset();
        tabs.push(gone());
        const c9 = await run(pReq, false, { globalState: memo(st) });
        tabs.push(gone());
        calls.length = 0;
        const c9b = await run(pReq, false, { globalState: memo(st) });
        check('deleted chat\'s tab: seen per window - another window\'s mark stops nothing here, this window\'s own stops a second close',
            c9.calls === 'close:Gone chat' && c9b.calls === '' && tabs.length === 1 &&
            st[ext._closeSeenKey].join() === pReq.id + '@999777,' + pReq.id + '@' + process.pid, c9.calls + ' / ' + c9b.calls + ' ' + JSON.stringify(st[ext._closeSeenKey]));
        reset();
        tabs.push(gone());
        const c10 = await run(delReq({ closeTabs: undefined }));
        check('deleted chat\'s tab: a request with no closeTabs - the reload ask as ever, nothing closed',
            c10.calls === 'ask' && c10.asked[0] === reloadAsk && tabs.length === 1, c10.calls);
        reset();
        tabs.push(gone(), claudeTab(SID2, 'Second gone'));
        const c11 = await run(delReq({ title: '2 chats', closeTabs: [entry(), entry({ sessionId: SID2, label: 'Second gone', title: 'Second gone' })] }));
        check('deleted chat\'s tab: several deleted at once - each closed, and said once',
            c11.calls === 'close:Gone chat,close:Second gone,ask' && c11.asked[0] === 'Deleted "2 chats" and closed their 2 tabs. Reload to refresh the chat list?' &&
            tabs.length === 0, c11.calls + ' | ' + c11.asked.join(' | '));
        // a newer request in the same file waits for an older one's close:
        // its reload, by itself, would bring the tab back under a new pid
        reset();
        tabs.push(gone());
        const older = delReq();
        const c12 = await run(Object.assign(delReq({ title: 'Later', closeTabs: undefined }), { earlier: [older] }));
        check('deleted chat\'s tab: a newer request\'s reload ask waits for an older one\'s close - oldest first',
            c12.calls === 'close:Gone chat,ask,ask' && c12.asked[0] === closedAsk && c12.asked[1] === 'Deleted "Later". Reload to refresh the chat list?' &&
            tabs.length === 0, c12.calls + ' | ' + c12.asked.join(' | '));
    }

    // end to end, the run's request, fresh
    const fresh = (id, x) => fs.writeFileSync(file, JSON.stringify(Object.assign({ id, kind: 'ran', title: 'T', sessionId: SID, cwd: path.resolve('/work/projA'),
        away: true, busy: false, oldProcess: 'ended', hostPids: [], at: new Date().toISOString() }, x)));
    const settle = async () => { await tick(); await tick(); };
    // a show's tab work runs on the show queue, after any check: waited for,
    // or a tab closed and opened again leaks into the next check's calls
    // - three rounds, since a question and a check come before the queue
    const drain = async () => { for (let i = 0; i < 3; i++) { await settle(); await ext._enqueue(async () => { }); } };
    reset();
    fresh('f1');
    ext._check(context, file, false);
    await drain();
    check('a run into a quiet exact window: a tab of its own, by itself, and says on what',
        calls.join() === OPENED && logged.some(l => l === 'ran 11111111 by itself: busy false, oldProcess ended') && asked.length === 0, calls.join());
    reset();
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    answer = 'Show it';
    ext._getVerdict = async () => ({ busy: false, oldProcess: 'ended', outcome: 'ok', hostPids: [] });
    fresh('f2');
    ext._check(context, file, false);
    await drain();
    folders.pop();
    answer = undefined;
    check('a multi-root window asks Show it, checks again, and shows it in a tab of its own',
        calls.join() === 'ask,' + OPENED && asked[0].endsWith('Show it?') && bars[0] === ext._texts.checking &&
        bars.length === 1 && logged.includes('Show it 11111111: busy false, oldProcess ended, outcome ok'), calls.join());
    // the chat's old view here was outside the tabs: its process ended, and a
    // new tab made, that view is dead
    aliveSet.add(process.pid);
    reset();
    fresh('f2b', { hostPids: [process.pid] });
    ext._check(context, file, false);
    await drain();
    const f2b = calls.join(), f2bAsked = asked.slice();
    reset();
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    answer = 'Show it';
    ext._getVerdict = async () => ({ busy: false, oldProcess: 'ended', outcome: 'ok', hostPids: [process.pid] });
    fresh('f2c', { hostPids: [] });
    ext._check(context, file, false);
    await drain();
    folders.pop();
    answer = undefined;
    const f2c = calls.join(), f2cAsked = asked.slice();
    reset();
    frontTab();
    fresh('f2d', { hostPids: [process.pid] });
    ext._check(context, file, false);
    await drain();
    aliveSet.clear();
    check('a run\'s new tab where this window held the chat - by the request, or by Show it\'s check: the side bar\'s copy said stale, once',
        f2b === OPENED + ',ask' && f2bAsked.length === 1 && f2bAsked[0] === ext._texts.sideBarStale({ title: 'T' }) &&
        f2c === 'ask,' + OPENED + ',ask' && f2cAsked.length === 2 && f2cAsked[1] === ext._texts.sideBarStale({ title: 'T' }), f2b + ' / ' + f2c);
    check('but not when the tab here showed it, and was opened again', !asked.includes(ext._texts.sideBarStale({ title: 'T' })) &&
        calls.some(c => c.startsWith('close:')), calls.join());
    reset();
    fresh('f3', { at: new Date(Date.now() - 60000).toISOString() });
    ext._check(context, file, false);
    await settle();
    check('a verdict a minute old: it asks, it does not act', calls.join() === 'ask', calls.join());
    // a run into a chat this window shows on an idle process: Show it by
    // itself, at the PC and with another chat busy - its tab closed and
    // opened again, so the next message goes on from the run, not from the
    // tab's own memory
    aliveSet.add(process.pid);
    const liveHere = (id, x) => fresh(id, Object.assign({ away: false, busy: true, oldProcess: 'live', hostPids: [process.pid] }, x));
    // Show it's two checks, each recorded among the calls: the first judges
    // only, and the second - the tab closed - ends a process that outlived
    // the close. What each was asked is kept.
    const vAsked = [];
    const twoChecks = (v1, v2) => async (r, f, o) => {
        const x = o || {};
        vAsked.push(x);
        calls.push(x.judgeOnly ? 'check:judge' : 'check:end');
        return x.judgeOnly ? v1 : v2;
    };
    const liveV = (x) => Object.assign({ busy: true, oldProcess: 'live', outcome: 'ok', hostPids: [process.pid], judged: 'only' }, x);
    const endedV = (x) => Object.assign({ busy: true, oldProcess: 'ended', outcome: 'ok', hostPids: [process.pid] }, x);
    reset();
    logged.length = 0;
    vAsked.length = 0;
    frontTab();
    ext._getVerdict = twoChecks(liveV(), endedV());
    const sBefore = Date.now();
    liveHere('s1');
    ext._check(context, file, false);
    await drain();
    check('a run into a chat open here on an idle process: Show it by itself, at the PC and with another chat busy - judged only, its tab closed, THEN its process ended if it outlived the close, then the tab opened again, nothing asked',
        calls.join() === 'check:judge,' + OPEN + ',close:T,check:end,' + OPENED && asked.length === 0 &&
        logged.includes('ran 11111111 by itself: Show it, its idle process here (away false, busy true)') &&
        logged.includes('Show it 11111111: busy true, oldProcess live, outcome ok, judged only') &&
        logged.includes('Show it 11111111: its tab closed') && logged.includes('Show it 11111111: then oldProcess ended, outcome ok') &&
        logged.includes('Show it 11111111: opened again'), calls.join() + ' | ' + asked.join(' | ') + ' | ' + logged.join(' | '));
    check('and the second check: an 8 s grace, this window\'s host alone, only processes started before the tab was looked at',
        vAsked.length === 2 && vAsked[0].judgeOnly === true && vAsked[1].grace === 8 && vAsked[1].hostPid === process.pid &&
        Date.parse(vAsked[1].startedBefore) >= sBefore - 1000 && Date.parse(vAsked[1].startedBefore) <= Date.now() && !vAsked[1].judgeOnly,
        JSON.stringify(vAsked));
    reset();
    ext._getVerdict = twoChecks(liveV({ busy: true, oldProcess: 'held', outcome: 'held' }), endedV());
    liveHere('s1b');
    ext._check(context, file, false);
    await drain();
    check('and the first check finding it working by then: nothing closed, ended or opened, the held wording - no second check',
        calls.join() === 'check:judge,warn' && asked[0] === ext._message(fr({ oldProcess: 'held' }), true) && !calls.includes(OPEN), calls.join() + ' | ' + asked.join(' | '));
    // the chat had no panel here - its process in the side bar: the open
    // made a new tab, loaded from disk, which is never closed; the second
    // check ends the side bar's process alone, and the stale copy is said
    reset();
    logged.length = 0;
    ext._getVerdict = twoChecks(liveV(), endedV());
    const sn = await ext._showLive(reqT, file);
    const snCalls = calls.join(), snAsked = asked.slice();
    // twins: the front tab one of two of the chat's label, and the open
    // bringing nothing forward - never closed
    reset();
    tabs.push(claudeTab(SID, 'T'), claudeTab(SID2x, 'T'));
    active.tab = tabs[1];
    revealMode = 'nothing';
    ext._getVerdict = twoChecks(liveV(), endedV());
    const su1 = await ext._showLive(reqT, file);
    const su1Calls = calls.join(), su1Asked = asked.slice();
    // a remembered tab revealed by its label: the front tab changed, but its
    // label is another chat's - never closed
    reset();
    tabs.push(claudeTab(SID, 'T'), claudeTab(SID2x, 'Other chat'));
    active.tab = tabs[0];
    revealMode = 'nothing';
    peek = () => { active.tab = tabs[1]; };
    ext._getVerdict = twoChecks(liveV(), endedV());
    const su2 = await ext._showLive(reqT, file);
    peek = null;
    const su2Calls = calls.join();
    // left open, the tab keeps its process: the second check, which ends
    // one that outlives the grace, is never run under it - that was the dead
    // tab, "Claude Code process exited with code 1"
    check('Show it: a new tab - the chat had no panel here - left, the side bar\'s copy said stale; a front tab that is not surely the chat\'s - a twin, another\'s label - never closed, never ended under the tab left open, and said',
        sn === 'new' && snCalls === OPEN + ',check:end,' + UNLOCK + ',ask' && snAsked.length === 1 && snAsked[0] === ext._texts.sideBarStale(reqT) &&
        su1 === 'stale' && !su1Calls.includes('close:') && su1Calls === OPEN + ',ask' && su1Asked[0] === ext._texts.staleTab(reqT) &&
        su2 === 'stale' && !su2Calls.includes('close:') && !su2Calls.includes('check:end'),
        [sn, snCalls, su1, su1Calls, su2, su2Calls].join(' | '));
    // An extension-host restart, told from a reload as Claude Code tells
    // it: vscode.env.sessionId the same as the last activation's. Claude
    // Code reopens the tabs it lost after one - most within restartHold -
    // and such a tab looks like the new one an open makes - over a process
    // of this window started before the open, which the second check would
    // end
    check('an extension-host restart told from a reload: the window\'s session id the same as the last activation\'s; none kept - unknown; VS Code\'s placeholder, or none - untracked',
        ext._hostStartOf('s-1', 's-1') === 'restart' && ext._hostStartOf('s-1', 's-2') === 'reload' && ext._hostStartOf(undefined, 's-2') === 'unknown' &&
        ext._hostStartOf('', 's-2') === 'unknown' && ext._hostStartOf('s-1', 'someValue.sessionId') === 'untracked' && ext._hostStartOf('s-1', undefined) === 'untracked');
    {
        const hws = {};
        const hctx = { workspaceState: memo(hws) };
        stub.env = { sessionId: 'win-1' };
        const hs1 = ext._noteHostStart(hctx);
        await settle();
        const hs2 = ext._noteHostStart(hctx);
        stub.env = { sessionId: 'win-2' };
        const hs3 = ext._noteHostStart(hctx);
        await settle();
        stub.env = { sessionId: 'someValue.sessionId' };
        const hs4 = ext._noteHostStart(hctx);
        await settle();
        const hsKept = hws[ext._hostKey];
        delete stub.env;
        const hs5 = ext._noteHostStart({});
        check('each activation keeps its session id in workspaceState for the next: the first unknown, the same id a restart, a new one a reload; a placeholder kept nowhere; no workspaceState - nothing written, nothing thrown',
            hs1 === 'unknown' && hs2 === 'restart' && hs3 === 'reload' && hs4 === 'untracked' && hsKept === 'win-2' && hs5 === 'untracked' &&
            ext._hostKey === 'chatManager.lastActivationSessionId', JSON.stringify([hs1, hs2, hs3, hs4, hsKept, hs5]));
        const T = 1000000;
        ext._runClock.activatedAt = T;
        const held = (start, at) => { ext._runClock.hostStart = start; return ext._restartHeld(at); };
        check('held for restartHold (30 s) after a restart - or an unknown start, as Claude Code counts it - never after a reload or an untracked one',
            ext._timing.restartHold === 30000 && held('restart', T + 29999) && held('unknown', T + 1) && !held('restart', T + 30000) &&
            !held('reload', T + 1) && !held('untracked', T + 1) && !held(null, T + 1));
        ext._runClock.activatedAt = 0;
        ext._runClock.hostStart = null;
    }
    const restarted = async (start, at, withTab) => {
        reset();
        logged.length = 0;
        vAsked.length = 0;
        if (withTab) { tabs.push(claudeTab(SID, 'T')); active.tab = tabs[0]; }
        ext._runClock.activatedAt = at;
        ext._runClock.hostStart = start;
        ext._getVerdict = twoChecks(liveV(), endedV());
        try {
            const r = await ext._showLive(reqT, file);
            return { r, calls: calls.join(), asked: asked.slice(), v: vAsked.slice(), logged: logged.slice() };
        } finally { ext._runClock.activatedAt = 0; ext._runClock.hostStart = null; }
    };
    const sr1 = await restarted('restart', Date.now(), false);
    const sr2 = await restarted('unknown', Date.now(), false);
    const sr3 = await restarted('reload', Date.now(), false);
    const sr4 = await restarted('restart', Date.now() - 31000, false);
    const sr5 = await restarted('restart', Date.now(), true);
    check('Show it within 30 s of an extension-host restart, a new tab come up: the second check only judges - nothing ended, the tab maybe one Claude Code reopened by itself - and said so, not the side bar\'s copy as stale; an unknown start the same',
        sr1.r === 'new' && sr1.calls === OPEN + ',check:judge,' + UNLOCK + ',ask' && sr1.v.length === 1 && sr1.v[0].judgeOnly === true && !sr1.v[0].grace &&
        sr1.asked[0] === ext._texts.restartNew(reqT) && sr1.logged.some(l => /a new tab within 30 s of an extension-host restart \(restart\) - maybe one Claude Code reopened: judged only, nothing ended/.test(l)) &&
        sr2.r === 'new' && sr2.calls === sr1.calls && sr2.asked[0] === ext._texts.restartNew(reqT),
        JSON.stringify([sr1, sr2]));
    check('and after a reload, or past the 30 s, a new tab\'s second check ends the side bar\'s process as ever; the chat\'s own tab closed within the 30 s - ended as ever too',
        sr3.calls === OPEN + ',check:end,' + UNLOCK + ',ask' && sr3.asked[0] === ext._texts.sideBarStale(reqT) && sr3.v[0].grace === 8 &&
        sr4.calls === sr3.calls && sr4.asked[0] === ext._texts.sideBarStale(reqT) &&
        sr5.r === 'reopened' && sr5.calls.includes('close:T,check:end'),
        JSON.stringify([sr3, sr4, sr5]));
    check('the restart\'s word: in a new tab, nothing ended, the side bar\'s copy stale if there is one',
        /^"T" is in a new tab\. VS Code restarted its extensions a moment ago, and Claude Code reopens the tabs it lost then, so nothing of the chat was ended\. .*side bar.* stale and can be closed\.$/.test(ext._texts.restartNew({ title: 'T' })));
    // the second check finding a process still there, or failing: the tab
    // stays closed, nothing opened beside the process, and said
    reset();
    frontTab();
    ext._getVerdict = twoChecks(liveV(), { busy: true, oldProcess: 'held', outcome: 'held', hostPids: [process.pid] });
    const sh = await ext._showLive(reqT, file);
    const shCalls = calls.join(), shAsked = asked.slice();
    reset();
    frontTab();
    ext._getVerdict = twoChecks(liveV(), null);
    const sh2 = await ext._showLive(reqT, file);
    check('Show it: the second check finding the process held working, or failing - its tab closed, not opened again beside it, and said',
        sh === 'working' && shCalls === OPEN + ',close:T,check:end,ask' && shAsked[0] === ext._texts.working(reqT) &&
        sh2 === 'working' && calls.join() === OPEN + ',close:T,check:end,ask', sh + ' ' + shCalls + ' / ' + sh2 + ' ' + calls.join());
    // scripts older than the extension: the first check ended the process
    // already (no "judged":"only") - the tab shown as before, one check only
    reset();
    frontTab();
    ext._getVerdict = twoChecks(endedV(), endedV());
    liveHere('s1c');
    ext._check(context, file, false);
    await drain();
    check('Show it on scripts too old to judge only - the process ended by the first check: the tab closed and opened again as before, no second check',
        calls.join() === 'check:judge,' + OPEN + ',close:T,' + OPENED, calls.join());
    // idle in another window alone - opened there after the run, so up to
    // date: nothing ended, nothing opened here, and said
    reset();
    frontTab();
    ext._getVerdict = twoChecks(liveV({ hostPids: [999991] }), endedV());
    const sE = await ext._showIt(reqT, file);
    check('Show it, the first check finding it idle in another window only: left there - no second check, no tab closed or opened here - and said',
        sE === 'elsewhere' && calls.join() === 'check:judge,ask' && asked[0] === ext._texts.liveElsewhere(reqT), sE + ' ' + calls.join());
    reset();
    cfgVals['chatManager.autoReloadAfterRun'] = false;
    liveHere('s2');
    ext._check(context, file, false);
    await settle();
    delete cfgVals['chatManager.autoReloadAfterRun'];
    const auOff = calls.join();
    reset();
    liveHere('s3', { at: new Date(Date.now() - 60000).toISOString() });
    ext._check(context, file, false);
    await settle();
    const auOld = calls.join();
    reset();
    aliveSet.add(999991);
    liveHere('s4', { hostPids: [999991] });
    ext._check(context, file, false);
    await settle();
    aliveSet.delete(999991);
    check('but asks with autoReloadAfterRun off, on a word a minute old, and leaves another window\'s chat to that window',
        auOff === 'ask' && auOld === 'ask' && calls.join() === '', auOff + ' / ' + auOld + ' / ' + calls.join());
    aliveSet.clear();
    // away, the run's check having ended the process: a tab by itself even
    // while another chat works - a tab cuts none off; a window of more than
    // the chat's folder still asks
    reset();
    logged.length = 0;
    fresh('s5', { busy: true });
    ext._check(context, file, false);
    await drain();
    const auBusy = calls.join(), auBusyLogged = logged.slice();
    reset();
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    fresh('s6', { busy: true });
    ext._check(context, file, false);
    await settle();
    folders.pop();
    check('away, its process ended by the run\'s check: a tab by itself though another chat works; a multi-root window asks',
        auBusy === OPENED && auBusyLogged.includes('ran 11111111 by itself: busy true, oldProcess ended') && calls.join() === 'ask', auBusy + ' / ' + calls.join());
    check('showsItself: Show it only for a chat live in this window; a tab only away, exact, nothing holding it; neither for new chats, held, other or kept',
        ext._showsItself({ kind: 'ran', oldProcess: 'live', hostPids: [process.pid] }, undefined, false, 0) === 'show it' &&
        ext._showsItself({ kind: 'ran', oldProcess: 'live', hostPids: [] }, undefined, true, 0) === null &&
        ext._showsItself({ kind: 'ran', oldProcess: 'none', away: true, busy: true }, undefined, true, 0) === 'tab' &&
        ext._showsItself({ kind: 'ran', oldProcess: 'none', away: false }, undefined, true, 0) === null &&
        ext._showsItself({ kind: 'ran', oldProcess: 'ended', away: true }, undefined, false, 0) === null &&
        ['held', 'other', 'kept'].every(o => ext._showsItself({ kind: 'ran', oldProcess: o, away: true, hostPids: [process.pid] }, undefined, true, 0) === null) &&
        ext._showsItself({ kind: 'new', oldProcess: 'live', hostPids: [process.pid] }, undefined, true, 0) === null &&
        ext._showsItself({ kind: 'ran', oldProcess: 'live', hostPids: [process.pid] }, false, true, 0) === null);
    // a run's offer answered Show it, its request finding the chat's process
    // left running; first: what Show it's first check answers
    const offerLive = async (id, first) => {
        reset();
        answer = 'Show it';
        ext._getVerdict = twoChecks(first, endedV());
        fresh(id, { away: false, oldProcess: 'live' });
        ext._check(context, file, false);
        await settle();
        answer = undefined;
    };
    await offerLive('f4', null);
    check('Show it with the first check failing on a process left running: the reload offer - nothing closed, no second check', calls.join() === 'ask,check:judge,warn' &&
        asked[1] === 'chatq could not end the old process of "T", so only a reload shows the run.' &&
        logged.includes('Show it 11111111: the check failed; the request\'s oldProcess live'), calls.join());
    for (const outcome of ['missing', 'bad']) {
        // what an early return prints - before 0.6.0's fix it said none, and a tab opened beside the live process
        await offerLive('f5' + outcome, { busy: null, oldProcess: 'none', outcome, hostPids: [], judged: 'only' });
        check('Show it on a first check that judged nothing (' + outcome + '), a process left running: the reload offer, never a tab beside it, no second check',
            calls.join() === 'ask,check:judge,warn' && !calls.includes(OPEN) && !calls.includes(OPEN_FULL), calls.join());
    }
    await offerLive('f6', { busy: true, oldProcess: 'held', outcome: 'running', hostPids: [], judged: 'only' });
    check('Show it while a print-mode run not chatq\'s goes into the chat: nothing closed, shown or reloaded, and says why',
        calls.join() === 'ask,check:judge,ask' && asked[1] === ext._texts.running(reqT), calls.join());
    // the check finds the chat held working, or another chat busy: the
    // reload the plan gives is asked as the offer asks it
    const heldSaid = ext._message(fr({ oldProcess: 'held' }), true);
    reset();
    answer = 'Show it';
    warnAnswer = 'Reload anyway';
    ext._getVerdict = async () => ({ busy: true, oldProcess: 'held', outcome: 'held', hostPids: [] });
    fresh('f7', { away: false });
    ext._check(context, file, false);
    await settle();
    const f7 = calls.join(), f7Asked = asked.slice();
    reset();
    answer = 'Show it';
    warnAnswer = 'Reload anyway';
    ext._getVerdict = async () => ({ busy: true, oldProcess: 'live', outcome: 'ok', hostPids: [] });
    fresh('f8', { away: false });
    ext._check(context, file, false);
    await settle();
    const f8 = calls.join(), f8Asked = asked.slice();
    reset();
    answer = 'Show it';
    ext._getVerdict = async () => ({ busy: true, oldProcess: 'kept', outcome: 'ok', hostPids: [] });
    fresh('f8b', { away: false });
    ext._check(context, file, false);
    await settle();
    answer = undefined;
    check('Show it finding the chat held working: the held wording and Reload anyway, never "could not end" and Reload',
        f7 === 'ask,warn,workbench.action.reloadWindow' && f7Asked[1] === heldSaid, f7 + ' | ' + f7Asked.join(' | '));
    check('Show it finding another chat busy, this one not held (live or kept): that other chat\'s work named, and Reload anyway - never the held wording, never "could not end"',
        f8 === 'ask,warn,workbench.action.reloadWindow' && f8Asked[1] === ext._texts.ranBusy(reqT) && f8Asked[1] !== heldSaid &&
        /another chat in this workspace is still working/.test(f8Asked[1]) && calls.join() === 'ask,warn' && asked[1] === ext._texts.ranBusy(reqT) &&
        !f8Asked.concat(asked).includes(ext._texts.couldNotEnd(reqT)), f8 + ' / ' + calls.join() + ' | ' + f8Asked.join(' | ') + ' | ' + asked.join(' | '));
    // the check failing, or judging nothing, on a request that found another
    // chat busy: that busy still stands
    const busyFallback = async (id, verdict) => {
        reset();
        answer = 'Show it';
        warnAnswer = 'Reload anyway';
        ext._getVerdict = async () => verdict;
        fresh(id, { away: false, busy: true, oldProcess: 'live' });
        ext._check(context, file, false);
        await settle();
        answer = undefined;
        return [calls.join(), asked.slice()];
    };
    const [f9, f9Asked] = await busyFallback('f9', null);
    const [f9b, f9bAsked] = await busyFallback('f9b', { busy: null, oldProcess: 'none', outcome: 'missing', hostPids: [] });
    check('Show it with the check failing, or judging nothing, on a request that found another chat busy: that chat\'s work named, and Reload anyway - never "could not end" and Reload',
        f9 === 'ask,warn,workbench.action.reloadWindow' && f9Asked[1] === ext._texts.ranBusy(reqT) &&
        f9b === 'ask,warn,workbench.action.reloadWindow' && f9bAsked[1] === ext._texts.ranBusy(reqT),
        f9 + ' | ' + f9Asked.join(' | ') + ' / ' + f9b + ' | ' + f9bAsked.join(' | '));
    check('says: a print-mode run going into the chat, either kind named, and no offer promised that only a queued one brings',
        [ext._texts.running(reqT), ext._texts.pickRunning(reqT)].every(t => t.startsWith('A print-mode run (a queued prompt, or claude -p) is going into "T"') &&
            !/offer|show it again|chatq/i.test(t) && /Open it once that run finishes\.$/.test(t)),
        ext._texts.running(reqT) + ' | ' + ext._texts.pickRunning(reqT));

    // end to end, the overlay's open request
    const ofile = path.join(dir, 'extension-check-open.json');
    const openReq = (id, sid, title) => ({ id, kind: 'open', title, sessionId: sid, cwd: path.resolve('/work/projA'), home: null, busy: null,
        oldProcess: 'none', hostPids: [], at: new Date().toISOString() });
    const open = (id, x) => fs.writeFileSync(ofile, JSON.stringify(Object.assign(openReq(id, SID, 'T'), x)));
    reset();
    logged.length = 0;
    open('o1');
    const o1 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('an open: a new tab, by editor.open pinned to a tab - never primaryEditor.open, never Reload Webviews, and logged',
        o1 === 'new' && calls.join() === OPENED && tabs.length === 1 &&
        logged.includes('open 11111111: new (oldProcess none, hostPids none)'), calls.join() + ' | ' + logged.join(' | '));
    reset();
    tabs.push(claudeTab(SID, 'T'));
    open('o2', { oldProcess: 'live' });
    const o2 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('an open the chat has a tab for: that tab brought forward, nothing closed, nothing said',
        o2 === 'revealed' && calls.join() === OPENED && tabs.length === 1 && asked.length === 0, calls.join());
    // the reveal leaving another group in use - a click on the overlay's
    // title while VS Code was already the window in front: the chat's group
    // focused when its tab is in front of it, left when its tab is behind
    // another there - Claude Code showed the chat elsewhere, and bringing a
    // tab restored over a reload forward would start a second claude
    const FOCUS2 = 'workbench.action.focusSecondEditorGroup';
    const twoGroups = (chatFront) => {
        reset();
        logged.length = 0;
        stub.window.state.focused = true;
        groupsNow = [group, group2];
        tabs.push(claudeTab(SID2x, 'X'));
        active.tab = tabs[0];
        tabs2.push(note(group2), claudeTab(SID, 'T', group2));
        active2.tab = chatFront ? tabs2[1] : tabs2[0];
        revealMode = 'nothing';
    };
    twoGroups(true);
    const fr1 = await openT({ oldProcess: 'live' });
    check('a revealed tab in front of a group not the one in use: that group focused, and logged',
        fr1 === 'revealed' && calls.join() === OPEN + ',' + FOCUS2 && activeGroup === group2 && active2.tab === tabs2[1] &&
        logged.includes('revealed, but in front: X - the chat\'s group, column 2, focused (window focused true)') &&
        !logged.some(l => /still not in front/.test(l)), fr1 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    twoGroups(true);
    focusStuck = true;
    const fr1b = await openT({ oldProcess: 'live' });
    const fr1bLogged = logged.slice();
    twoGroups(true);
    fail[FOCUS2] = 1;
    const fr1c = await openT({ oldProcess: 'live' });
    check('the focus moving nothing, or refused: said in the log, the open still revealed',
        fr1b === 'revealed' && fr1bLogged.includes('the chat\'s tab still not in front: X') &&
        fr1c === 'revealed' && logged.includes('bringing the chat\'s tab forward failed: boom'), fr1b + ' ' + fr1c + ' | ' + fr1bLogged.join(' | ') + ' / ' + logged.join(' | '));
    twoGroups(false);
    const fr2 = await openT({ oldProcess: 'live' });
    const fr2Calls = calls.join(), fr2Logged = logged.slice();
    reset();
    logged.length = 0;
    tabs.push(claudeTab(SID2x, 'X'), claudeTab(SID, 'T'));
    active.tab = tabs[0];
    revealMode = 'nothing';
    const fr2b = await openT({ oldProcess: 'live' });
    const behind = 'revealed, but its tab is behind another in its group - shown elsewhere, the side bar perhaps; left. In front: ';
    check('a revealed tab behind another in its own group: left - never woken by a command - and logged',
        fr2 === 'revealed' && fr2Calls === OPEN && activeGroup === group && active2.tab === tabs2[0] &&
        fr2Logged.includes(behind + 'X (window focused true)') &&
        fr2b === 'revealed' && calls.join() === OPEN && active.tab === tabs[0] && logged.includes(behind + 'X (window focused true)'),
        fr2Calls + ' / ' + calls.join() + ' | ' + fr2Logged.join(' | ') + ' / ' + logged.join(' | '));
    reset();
    logged.length = 0;
    tabs.push(claudeTab(SID2x, 'X'));
    active.tab = tabs[0];
    revealMode = 'nothing';
    const fr3 = await openT({ oldProcess: 'live' });
    const fr3Calls = calls.join(), fr3Logged = logged.slice();
    reset();
    tabs.push(claudeTab(SID2x, 'X'), claudeTab(SID, 'T'), claudeTab(SID2, 'T'));
    active.tab = tabs[0];
    revealMode = 'nothing';
    const fr4 = await openT({ oldProcess: 'live' });
    check('no one tab here reads as the chat - none, or twins: nothing brought forward, and logged',
        fr3 === 'revealed' && fr3Calls === OPEN && fr3Logged.includes('revealed: no one tab here reads as the chat (window focused true)') &&
        fr4 === 'revealed' && calls.join() === OPEN && active.tab === tabs[0], fr3Calls + ' / ' + calls.join() + ' | ' + fr3Logged.join(' | '));
    reset();
    aliveSet.add(process.pid);
    logged.length = 0;
    open('o2b', { oldProcess: 'live', hostPids: [process.pid] });
    const o2b = await ext._checkOpen(context, ofile, false);
    await settle();
    check('an open held idle by a process of this window, and a new tab: said once, it now runs in two places, the side bar\'s copy idle',
        o2b === 'new' && calls.join() === OPENED + ',ask' && asked.length === 1 && asked[0] === ext._texts.twoPlaces({ title: 'T', oldProcess: 'live' }) &&
        logged.includes('open 11111111: new (oldProcess live, hostPids ' + process.pid + ')'), calls.join() + ' | ' + logged.join(' | '));
    reset();
    tabs.push(claudeTab(SID, 'T'));
    open('o2c', { oldProcess: 'held', hostPids: [process.pid] });
    const o2c = await ext._checkOpen(context, ofile, false);
    await settle();
    const o2cSaid = calls.join() + ' ' + asked.length;
    reset();
    open('o2d', { oldProcess: 'none', hostPids: [process.pid] });
    const o2d = await ext._checkOpen(context, ofile, false);
    await settle();
    const o2dSaid = calls.join() + ' ' + asked.length;
    aliveSet.clear();
    reset();
    const o2e = await openT({ oldProcess: 'live', hostPids: [999991] });
    const o2eSaid = calls.join() + ' ' + asked.length;
    check('but not when a tab here showed it, when no process held it, nor when another window\'s held it',
        o2c === 'revealed' && o2cSaid === OPENED + ' 0' && o2d === 'new' && o2dSaid === OPENED + ' 0' && o2e === 'new' && o2eSaid === OPENED + ' 0',
        o2c + ' ' + o2cSaid + ' / ' + o2d + ' ' + o2dSaid + ' / ' + o2e + ' ' + o2eSaid);
    // working here outside the tabs, most likely the side bar: a tab now
    // would start a second process mid-turn
    aliveSet.add(process.pid);
    reset();
    logged.length = 0;
    open('o2w', { oldProcess: 'held', hostPids: [process.pid] });
    const o2w = await ext._checkOpen(context, ofile, false);
    await settle();
    const o2wSaid = calls.join(), o2wAsked = asked.slice();
    reset();
    tabs.push(claudeTab(SID, shortT));
    open('o2x', { oldProcess: 'held', hostPids: [process.pid], title: longT });
    const o2x = await ext._checkOpen(context, ofile, false);
    await settle();
    aliveSet.clear();
    check('an open working in a process of this window, and no tab here of its title: not opened, and says to click open again once it finishes',
        o2w === 'working' && o2wSaid === 'ask' && o2wAsked[0] === ext._texts.working({ title: 'T' }) &&
        logged.some(l => /^open 11111111: not opened - working here outside the tabs/.test(l)), o2w + ' ' + o2wSaid + ' | ' + logged.join(' | '));
    check('but a tab of its shortened title is opened - it is the chat\'s', o2x === 'revealed' && calls.join() === OPENED, o2x + ' ' + calls.join());
    reset();
    fail[OPEN] = 2;
    fail[OPEN_FULL] = 2;
    const o2f = await openT();
    check('an open the Claude extension refuses twice, both ways: said, and nothing else tried',
        o2f === 'failed' && calls.join() === [OPEN, OPEN_FULL, OPEN, OPEN_FULL, 'ask'].join() && asked[0] === ext._texts.notOpened({ title: 'T' }), calls.join());
    reset();
    claudeHere = false;
    open('o2g');
    await ext._checkOpen(context, ofile, false);
    await settle();
    claudeHere = true;
    check('an open with no Claude extension here: said, no command, no reload offer',
        calls.join() === 'ask' && asked[0] === ext._texts.noClaude({ title: 'T' }), calls.join());
    reset();
    cfgVals['chatManager.showFresh'] = false;
    open('o2h');
    await ext._checkOpen(context, ofile, false);
    await settle();
    delete cfgVals['chatManager.showFresh'];
    check('showFresh off does not stop an open: nothing was ended, so a tab still', calls.join() === OPENED, calls.join());
    reset();
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    open('o3');
    await ext._checkOpen(context, ofile, false);
    await settle();
    folders.pop();
    check('an open is not for a window that is not exactly its folder', calls.length === 0 && state['chatManagerReload.lastOpenId'] !== 'o3', calls.join());
    reset();
    open('o4', { at: new Date(Date.now() - 30000).toISOString() });
    await ext._checkOpen(context, ofile, true);
    await settle();
    check('a window just opened for it shows the chat in a tab, and nothing else', calls.join() === OPENED, calls.join());
    reset();
    open('o5', { at: new Date(Date.now() - 300000).toISOString() });
    await ext._checkOpen(context, ofile, true);
    await settle();
    check('one five minutes old is left, and taken as seen', calls.length === 0 && state['chatManagerReload.lastOpenId'] === 'o5', calls.join());
    reset();
    open('o6', { oldProcess: 'none' });
    await ext._checkOpen(context, ofile, false);
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('the same open twice acts once', calls.join() === OPENED, calls.join());
    // who took the chip's open of a chat no window holds: data/open-answer/<id>.json
    const ansDir = path.join(reloadData, 'open-answer'), consDir = path.join(reloadData, 'open-console');
    const cleanAns = () => { fs.rmSync(ansDir, { recursive: true, force: true }); fs.rmSync(consDir, { recursive: true, force: true }); };
    const ansFile = (id) => path.join(ansDir, id + '.json');
    const readAns = (id) => JSON.parse(fs.readFileSync(ansFile(id), 'utf8'));
    const putAns = (id, body) => { fs.mkdirSync(ansDir, { recursive: true }); fs.writeFileSync(ansFile(id), typeof body === 'string' ? body : JSON.stringify(body)); };
    const CA = (n) => 'c0000000-0000-4000-8000-' + String(n).padStart(12, '0');
    const ansOf = (by, pid) => ({ v: 1, id: 'x', sessionId: SID, by, pid, what: by === 'window' ? 'taken' : 'console', at: new Date().toISOString() });
    cleanAns();
    ext._resetSweep();
    reset();
    logged.length = 0;
    open(CA(1));
    const ca1 = await ext._checkOpen(context, ofile, false);
    await settle();
    let ca1b = {};
    try { ca1b = readAns(CA(1)); } catch (e) { /* checked below */ }
    check('an open of a chat no window holds: the window takes it - a claim for the overlay, written whole, keys in order, and no tmp left - and acts as before',
        ca1 === 'new' && calls.join() === OPENED && JSON.stringify(Object.keys(ca1b)) === '["v","id","sessionId","by","pid","what","at"]' &&
        ca1b.v === 1 && ca1b.id === CA(1) && ca1b.sessionId === SID && ca1b.by === 'window' && ca1b.pid === process.pid && ca1b.what === 'taken' &&
        Math.abs(Date.parse(ca1b.at) - Date.now()) < 60000 && fs.readdirSync(ansDir).join() === CA(1) + '.json', calls.join() + ' ' + JSON.stringify(ca1b) + ' ' + fs.readdirSync(ansDir).join());
    reset();
    logged.length = 0;
    putAns(CA(2), ansOf('overlay', 1));
    open(CA(2));
    const ca2 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a claim the overlay made first: console - no command, nothing asked, logged; the claim as it was',
        ca2 === 'console' && calls.length === 0 && asked.length === 0 && readAns(CA(2)).by === 'overlay' &&
        logged.some(l => l.includes('open 11111111: the overlay was starting it in a console')), ca2 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    reset();
    logged.length = 0;
    putAns(CA(3), ansOf('window', 999999));
    open(CA(3));
    const ca3 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('one another window made: elsewhere, nothing done, logged with its pid',
        ca3 === 'elsewhere' && calls.length === 0 && logged.some(l => l.includes('taken by window 999999')), ca3 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    reset();
    logged.length = 0;
    putAns(CA(4), 'not json {');
    open(CA(4));
    const ca4 = await ext._checkOpen(context, ofile, false);
    putAns(CA(5), JSON.stringify(ansOf('somebody', 7)));
    open(CA(5));
    const ca5 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a claim that does not read, or names neither side: taken by someone - elsewhere, nothing done',
        ca4 === 'elsewhere' && ca5 === 'elsewhere' && calls.length === 0 && logged.filter(l => l.includes('taken by a file that does not read')).length === 2, ca4 + ' ' + ca5 + ' | ' + logged.join(' | '));
    reset();
    putAns(CA(6), ansOf('window', process.pid));
    open(CA(6));
    const ca6 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('this window\'s own claim from before: it goes ahead', ca6 === 'new' && calls.join() === OPENED, ca6 + ' ' + calls.join());
    reset();
    tabs.push(claudeTab(SID, 'T'));
    open(CA(7), { oldProcess: 'live', hostPids: [process.pid] });
    const ca7 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a request naming its window (the hand to it): no claim, and it acts as before',
        ca7 === 'revealed' && calls.join() === OPENED && !fs.existsSync(ansFile(CA(7))), ca7 + ' ' + calls.join());
    reset();
    open(CA(8), { oldProcess: 'held' });
    const ca8 = await ext._checkOpen(context, ofile, false);
    await settle();
    open('not-a-guid');
    const ca9 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a held chat\'s request, and one whose id is no GUID: no claim file',
        !fs.existsSync(ansFile(CA(8))) && !fs.existsSync(ansFile('not-a-guid')) && ca9 === 'new' && ca8 !== undefined, ca8 + ' ' + ca9);
    reset();
    claudeHere = false;
    open(CA(9));
    await ext._checkOpen(context, ofile, false);
    await settle();
    claudeHere = true;
    check('no Claude extension here: said, and no claim - the overlay can still fall back',
        calls.join() === 'ask' && asked[0] === ext._texts.noClaude({ title: 'T' }) && !fs.existsSync(ansFile(CA(9))), calls.join());
    reset();
    const pidWasAlive = aliveSet.has(process.pid);
    aliveSet.add(process.pid);
    open(CA(10), { hostPids: [process.pid], oldProcess: 'none' });
    await ext._checkOpen(context, ofile, false);
    await settle();
    if (!pidWasAlive) aliveSet.delete(process.pid);
    check('a request with a live host pid, though its oldProcess says none: no claim', !fs.existsSync(ansFile(CA(10))), calls.join());
    // the sweep: ten minutes old goes, a young one stays - once in ten minutes
    const oldMs = (Date.now() - 20 * 60000) / 1000;
    putAns('c0000000-0000-4000-8000-0000000000aa', ansOf('window', 5));
    fs.writeFileSync(path.join(ansDir, 'c0000000-0000-4000-8000-0000000000bb.json.5.tmp'), 'x');
    fs.utimesSync(ansFile('c0000000-0000-4000-8000-0000000000aa'), oldMs, oldMs);
    fs.utimesSync(path.join(ansDir, 'c0000000-0000-4000-8000-0000000000bb.json.5.tmp'), oldMs, oldMs);
    const youngBefore = fs.existsSync(ansFile(CA(2)));
    ext._resetSweep();
    open(CA(11));
    await ext._checkOpen(context, ofile, false);
    await settle();
    const swept = fs.readdirSync(ansDir);
    check('a claim sweeps the folder: a file and a tmp twenty minutes old gone, the young ones and the new claim stay',
        !swept.includes('c0000000-0000-4000-8000-0000000000aa.json') && !swept.includes('c0000000-0000-4000-8000-0000000000bb.json.5.tmp') &&
        youngBefore && swept.includes(CA(2) + '.json') && swept.includes(CA(11) + '.json'), swept.join());
    putAns('c0000000-0000-4000-8000-0000000000cc', ansOf('window', 5));
    fs.utimesSync(ansFile('c0000000-0000-4000-8000-0000000000cc'), oldMs, oldMs);
    open(CA(12));
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('and only once in ten minutes: the next claim sweeps nothing', fs.existsSync(ansFile('c0000000-0000-4000-8000-0000000000cc')), fs.readdirSync(ansDir).join());
    cleanAns();
    ext._resetSweep();
    reset();
    // the overlay's new chat: kind 'newchat', no chat named - an empty Claude tab
    const NC = (n) => 'd0000000-0000-4000-8000-' + String(n).padStart(12, '0');
    const newReq = (id, cwd) => ({ id, kind: 'newchat', cwd: cwd || path.resolve('/work/projA'), at: new Date().toISOString() });
    const nw = (id, x) => fs.writeFileSync(ofile, JSON.stringify(Object.assign(newReq(id), x)));
    const ncSeen = (id) => state['chatManagerReload.lastOpenId'] === id;
    cleanAns();
    ext._resetSweep();
    reset();
    logged.length = 0;
    nw(NC(1));
    const nc1 = await ext._checkOpen(context, ofile, false);
    await settle();
    let nc1b = {};
    try { nc1b = readAns(NC(1)); } catch (e) { /* checked below */ }
    check('a new chat: the first claim wins, editor.open with no chat, a column and no prompt, pinned to a tab; one tab; the group unlocked',
        nc1 === 'new' && calls.join() === OPENED && tabs.length === 1 && openArgs.length === 1 &&
        JSON.stringify(openArgs[0]) === JSON.stringify([null, null, -1, null, false, { programmatic: 'pin-to-panel' }]) &&
        logged.some(l => /^new d0000000: opened in \d+ ms$/.test(l)), nc1 + ' ' + calls.join() + ' ' + JSON.stringify(openArgs) + ' | ' + logged.join(' | '));
    check('its answer: keys in order, no sessionId, taken by this window and rewritten to opened - the temp file gone',
        JSON.stringify(Object.keys(nc1b)) === '["v","id","by","pid","what","at"]' && nc1b.by === 'window' && nc1b.pid === process.pid &&
        nc1b.id === NC(1) && nc1b.what === 'opened' && fs.readdirSync(ansDir).join() === NC(1) + '.json', JSON.stringify(nc1b) + ' ' + fs.readdirSync(ansDir).join());
    reset();
    revealMode = 'nothing';
    nw(NC(2));
    const nc2 = await ext._checkOpen(context, ofile, false);
    await settle();
    const nc2b = readAns(NC(2));
    check('a new chat with no tab coming: failed, the answer rewritten to failed, the group not unlocked',
        nc2 === 'failed' && nc2b.what === 'failed' && nc2b.by === 'window' && calls.join() === OPEN && logged.includes('new d0000000: no tab came'), nc2 + ' ' + calls.join() + ' ' + JSON.stringify(nc2b));
    reset();
    fail[OPEN] = 2;
    fail[OPEN_FULL] = 2;
    nw(NC(3));
    const nc3 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a new chat the Claude extension refuses twice, both ways: failed, and the answer says so',
        nc3 === 'failed' && readAns(NC(3)).what === 'failed' && calls.join() === [OPEN, OPEN_FULL, OPEN, OPEN_FULL].join() && asked.length === 0, nc3 + ' ' + calls.join());
    reset();
    logged.length = 0;
    putAns(NC(4), ansOf('overlay', 1));
    nw(NC(4));
    const nc4 = await ext._checkOpen(context, ofile, false);
    putAns(NC(5), ansOf('window', 999999));
    nw(NC(5));
    const nc5 = await ext._checkOpen(context, ofile, false);
    putAns(NC(6), 'not json {');
    nw(NC(6));
    const nc6 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a claim the overlay made (given up), another window made, or one that does not read: nothing done, logged, the claim as it was',
        nc4 === 'given-up' && nc5 === 'elsewhere' && nc6 === 'elsewhere' && calls.length === 0 && readAns(NC(4)).by === 'overlay' && readAns(NC(5)).pid === 999999 &&
        logged.includes('new d0000000: the overlay gave up on it - nothing done here') && logged.includes('new d0000000: taken by window 999999 - nothing done here') &&
        logged.includes('new d0000000: taken by a file that does not read - nothing done here'), nc4 + ' ' + nc5 + ' ' + nc6 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    reset();
    nw(NC(7));
    await ext._checkOpen(context, ofile, false);
    await ext._checkOpen(context, ofile, false);
    await settle();
    // the stub gives a second chat-less open the tab the first made, as a
    // chat's own is revealed; the next one starts from no tab
    tabs.length = 0; active.tab = undefined;
    fs.writeFileSync(ofile, JSON.stringify(Object.assign(newReq(NC(8)), { earlier: [newReq(NC(7))] })));
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('the same new chat twice, or carried in earlier: acts once', calls.join() === OPENED + ',' + OPENED && openArgs.length === 2 && ncSeen(NC(8)), calls.join());
    reset();
    nw(NC(9), { cwd: path.resolve('/work/projA/sub') });
    await ext._checkOpen(context, ofile, false);
    folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
    nw(NC(10));
    await ext._checkOpen(context, ofile, false);
    folders.pop();
    await settle();
    check('a window on a parent folder, or a multi-root one, is not a target: nothing done, no claim, not marked seen',
        calls.length === 0 && !fs.existsSync(ansFile(NC(9))) && !fs.existsSync(ansFile(NC(10))) && !ncSeen(NC(9)) && !ncSeen(NC(10)), calls.join());
    reset();
    claudeHere = false;
    nw(NC(11));
    const nc11 = await ext._checkOpen(context, ofile, false);
    await settle();
    claudeHere = true;
    check('a new chat with no Claude extension here: said in its own words, no command, no answer file',
        nc11 === 'noclaude' && calls.join() === 'ask' && asked[0] === ext._texts.noClaudeNew && !fs.existsSync(ansFile(NC(11))), calls.join() + ' ' + asked.join());
    check('and it says no chat and no tab', /no new chat was opened/.test(ext._texts.noClaudeNew) && ext._timing.newMaxAge === 45000);
    reset();
    logged.length = 0;
    nw(NC(12), { at: new Date(Date.now() - 50000).toISOString() });
    const nc12 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a new chat older than newMaxAge: marked seen, nothing done, no claim, logged',
        nc12 === undefined && calls.length === 0 && ncSeen(NC(12)) && !fs.existsSync(ansFile(NC(12))) && logged.some(l => /^new d0000000: \d+ ms old - not opened$/.test(l)), calls.join() + ' | ' + logged.join(' | '));
    reset();
    ext._timing.startupOpen = 150;
    nw(NC(13));
    const tStart = Date.now();
    await ext._checkOpen(context, ofile, true);
    const startWait = Date.now() - tStart;
    ext._timing.startupOpen = 0;
    await settle();
    check('a window just started for it waits startupOpen, then opens', startWait >= 140 && calls.join() === OPENED, startWait + ' ' + calls.join());
    reset();
    claudeVer = '2.1.280';
    nw(NC(14));
    const nc14 = await ext._checkOpen(context, ofile, false);
    await settle();
    const nc14Args = JSON.stringify(openArgs);
    reset();
    fail[OPEN] = 1;
    nw(NC(15));
    const nc15 = await ext._checkOpen(context, ofile, false);
    await settle();
    check('a Claude extension before 2.1.281, or an editor.open refused: primaryEditor.open with no chat, and the tab opens',
        nc14 === 'new' && nc14Args === '[[null]]' && nc15 === 'new' && calls.join() === OPEN + ',' + OPEN_FULL + ',' + UNLOCK && readAns(NC(15)).what === 'opened',
        nc14 + ' ' + nc14Args + ' / ' + nc15 + ' ' + calls.join());
    reset();
    const execWas5 = stub.commands.executeCommand;
    stub.commands.executeCommand = async (c, ...rest) => {
        const r = await execWas5(c, ...rest);
        if (c === OPEN) tabs.push(claudeTab(SID2x, 'Z'));
        return r;
    };
    nw(NC(16));
    const nc16 = await ext._checkOpen(context, ofile, false);
    await settle();
    stub.commands.executeCommand = execWas5;
    check('two Claude tabs grown: the tab cannot be told, so its group stays locked - the answer still opened',
        nc16 === 'new' && calls.join() === OPEN && tabs.length === 2 && readAns(NC(16)).what === 'opened', nc16 + ' ' + calls.join());
    reset();
    logged.length = 0;
    nw(NC(17));
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('a new chat looks up no chat: no listing, no transcript, none of an open\'s log lines', calls.join() === OPENED && !logged.some(l => /^open /.test(l)), calls.join() + ' | ' + logged.join(' | '));
    reset();
    open('not-newchat', { kind: 'open', sessionId: undefined });
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('an open request with no sessionId is still ignored', calls.length === 0, calls.join());
    cleanAns();
    ext._resetSweep();
    // two clicks inside one poll: both chats opened, the earlier first
    reset();
    fs.writeFileSync(ofile, JSON.stringify(Object.assign(openReq('o7b', SID, 'T'), { earlier: [openReq('o7a', SID2x, 'A')] })));
    const o7 = await ext._checkOpen(context, ofile, false);
    await settle();
    const o7Calls = calls.join(), o7Args = openArgs.map(a => a[0]).join();
    calls.length = 0;
    await ext._checkOpen(context, ofile, false);
    await settle();
    check('an open file of two: both opened once, the earlier first, and what the newest came to returned',
        o7 === 'new' && o7Calls === OPENED + ',' + OPENED && o7Args === SID2x + ',' + SID && calls.length === 0 &&
        state['chatManagerReload.lastOpenId'] === 'o7b' && state['chatManager.openSeenIds'].slice(-2).join() === 'o7a,o7b', o7 + ' ' + o7Calls + ' ' + o7Args);
    // A run's Show it offered here and not taken: the chat's tab shows it
    // from before the run. The chip's open of it goes Show it's way - judged,
    // its tab closed, what outlived the close ended, opened again from disk -
    // and once that is done the next open only brings the tab forward.
    reset();
    logged.length = 0;
    aliveSet.add(process.pid);
    frontTab();
    ext._getVerdict = twoChecks(liveV(), endedV());
    liveHere('u1', { at: new Date(Date.now() - 60000).toISOString() });
    ext._check(context, file, false);
    await drain();
    const sn1Calls = calls.join(), sn1Asked = asked.slice(), sn1Kept = ext._unshown.has(SID);
    calls.length = 0;
    open('u2', { oldProcess: 'live', hostPids: [process.pid] });
    const sn2 = await ext._checkOpen(context, ofile, false);
    await drain();
    const sn2Calls = calls.join();
    calls.length = 0;
    open('u3', { oldProcess: 'live', hostPids: [process.pid] });
    const sn3 = await ext._checkOpen(context, ofile, false);
    await drain();
    const sn3Calls = calls.join();
    // a newer run's request, handled by itself, takes the place of one not taken
    reset();
    frontTab();
    liveHere('u4', { at: new Date(Date.now() - 60000).toISOString() });
    ext._check(context, file, false);
    await drain();
    liveHere('u5');
    ext._check(context, file, false);
    await drain();
    const sn5Kept = ext._unshown.has(SID);
    aliveSet.clear();
    check('Show it offered and not taken, then the chip: its tab closed, its process ended if it outlived the close, opened again - and said in the log',
        sn1Calls === 'ask' && /Show it\?$/.test(sn1Asked[0]) && sn1Kept && sn2 === 'reopened' &&
        sn2Calls === 'check:judge,' + OPEN + ',close:T,check:end,' + OPENED && !ext._unshown.has(SID) &&
        logged.includes('open 11111111: its run\'s Show it was not taken here - shown its way'),
        sn1Calls + ' ' + sn2 + ' ' + sn2Calls + ' | ' + logged.join(' | '));
    check('then the next open only brings the tab forward; and a newer run\'s request, shown by itself, takes the place of one not taken',
        sn3 === 'revealed' && sn3Calls === OPENED && !sn5Kept, sn3 + ' ' + sn3Calls);
    // its notice answered Show it only once the chip went its way: passed by -
    // shown again, the fresh tab would close and its new process end
    reset();
    logged.length = 0;
    aliveSet.add(process.pid);
    frontTab();
    ext._getVerdict = twoChecks(liveV(), endedV());
    const askBefore = stub.window.showInformationMessage;
    let answerLate = () => { };
    stub.window.showInformationMessage = (m, ...b) => {
        calls.push('ask'); asked.push(m);
        return new Promise(r => { answerLate = () => r(b.includes('Show it') ? 'Show it' : undefined); });
    };
    liveHere('u5b', { at: new Date(Date.now() - 60000).toISOString() });
    const lateOffer = ext._check(context, file, false);
    await drain();
    stub.window.showInformationMessage = askBefore;
    open('u5c', { oldProcess: 'live', hostPids: [process.pid] });
    const snLateChip = await ext._checkOpen(context, ofile, false);
    await drain();
    const snLateCalls = calls.join();
    calls.length = 0;
    answerLate();
    const snLate = await lateOffer;
    await drain();
    aliveSet.clear();
    check('its notice\'s Show it clicked once the chip went its way: passed by, nothing checked, closed or opened again',
        snLateChip === 'reopened' && snLateCalls === 'ask,check:judge,' + OPEN + ',close:T,check:end,' + OPENED && snLate === 'shown' &&
        calls.length === 0 && logged.includes('Show it 11111111: shown already, by the open chip - passed by'),
        snLateChip + ' ' + snLate + ' ' + snLateCalls + ' | ' + calls.join());
    // Show it's way only while the chip finds the old process idle here: none
    // left (its tab closed), or working (typed into since) - a plain open, the
    // offer forgotten; unjudged, or no window to tell (a Mac) - a plain open,
    // the offer kept
    const notTaken = { id: 'u0', kind: 'ran', title: 'T', sessionId: SID, cwd: path.resolve('/work/projA'), home: null, busy: false,
        away: false, oldProcess: 'live', hostPids: [process.pid], at: new Date(Date.now() - 60000).toISOString() };
    aliveSet.add(process.pid);
    const snWay = [];
    for (const [id, x] of [['u6', { oldProcess: 'none', hostPids: [] }], ['u7', { oldProcess: 'held', hostPids: [process.pid] }],
        ['u8', { oldProcess: 'kept', hostPids: [process.pid] }], ['u9', { oldProcess: 'live', hostPids: [] }]]) {
        reset();
        tabs.push(claudeTab(SID, 'T'));
        ext._unshown.set(SID, notTaken);
        open(id, x);
        const r = await ext._checkOpen(context, ofile, false);
        await drain();
        snWay.push(r + ':' + calls.join('+') + ':' + ext._unshown.has(SID));
    }
    // Show it's way, its check finding the chat working by then, or failing:
    // where Show it would ask to reload, the chip's own open - no ask
    const snAsk = [];
    for (const [id, v] of [['u10', liveV({ oldProcess: 'held', outcome: 'held' })], ['u11', null]]) {
        reset();
        tabs.push(claudeTab(SID, 'T'));
        ext._unshown.set(SID, notTaken);
        ext._getVerdict = twoChecks(v, endedV());
        open(id, { oldProcess: 'live', hostPids: [process.pid] });
        const r = await ext._checkOpen(context, ofile, false);
        await drain();
        snAsk.push(r + ':' + calls.join('+') + ':' + asked.length + ':' + ext._unshown.has(SID));
    }
    aliveSet.clear();
    ext._unshown.clear();
    check('a Show it not taken: the chip finding no process, or one working, opens as ever and forgets it; unjudged, or no window to tell, opens as ever and keeps it',
        snWay.join() === ['revealed:' + OPENED.replace(',', '+') + ':false', 'revealed:' + OPENED.replace(',', '+') + ':false',
            'revealed:' + OPENED.replace(',', '+') + ':true', 'revealed:' + OPENED.replace(',', '+') + ':true'].join(), snWay.join(' | '));
    check('a Show it not taken, the chip\'s check then finding the chat working, or failing: the chip\'s own open, never a reload asked',
        snAsk.join() === ['revealed:check:judge+' + OPENED.replace(',', '+') + ':0:false', 'revealed:check:judge+' + OPENED.replace(',', '+') + ':0:false'].join(),
        snAsk.join(' | '));

    // --- the chat picker: Chat Manager: Open chat... ---------------------------
    // a Claude home of its own, its transcripts and its registry written here
    const os = require('os');
    const pk = path.join(dir, 'ext-pick');
    fs.rmSync(pk, { recursive: true, force: true });
    const home = path.join(pk, 'home');
    const projA = path.resolve('/work/projA'), projB = path.resolve('/work/projB');
    check('pick: a folder\'s project, named as Get-ChatSlug names it', ext._chatSlug('C:\\work\\projA') === 'C--work-projA' &&
        ext._chatSlug('C:\\work\\projA\\') === 'C--work-projA' && ext._chatSlug('C:\\') === 'C--' && ext._chatSlug('/home/me/x.y') === '-home-me-x-y' &&
        ext._chatSlug('D:\\a b\\c_d') === 'D--a-b-c-d', ext._chatSlug('C:\\'));
    check('pick: noise and titles, as Test-ChatNoise and Format-ChatTitle have them',
        ext._isNoise('<command-name>') && ext._isNoise('Caveat: x') && ext._isNoise('a <SYSTEM-REMINDER> b') && ext._isNoise('[Request interrupted by user]') &&
        !ext._isNoise('fix it') && ext._formatTitle('') === '(empty)' && ext._formatTitle('  a \n b  ') === 'a b' &&
        ext._formatTitle('x'.repeat(59) + ' yz') === 'x'.repeat(59) + '...' && ext._formatTitle('y'.repeat(60)) === 'y'.repeat(60));
    const G = (n) => n.toString(16).padStart(8, '0') + '-0000-4000-8000-000000000000';
    const jl = (o) => JSON.stringify(o) + '\n';
    const user = (content, x) => jl(Object.assign({ type: 'user', isSidechain: false, message: { role: 'user', content } }, x));
    const asst = (text) => jl({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text }] } });
    const pnow = Date.now();
    const MIN = 60000, HOUR = 3600000, DAY = 86400000;
    const mkChat = (d, id, text, ago) => {
        fs.mkdirSync(d, { recursive: true });
        const f = path.join(d, id + '.jsonl');
        fs.writeFileSync(f, text);
        const t = new Date(pnow - ago);
        fs.utimesSync(f, t, t);
        return f;
    };
    // projA's folder in lower case, as another window's Claude may have made
    // it; projB's as it is
    const dirA = path.join(home, 'projects', ext._chatSlug(projA).toLowerCase());
    const dirB = path.join(home, 'projects', ext._chatSlug(projB));
    const S = { custom: G(1), ai: G(2), prompt: G(3), side: G(4), empty: G(5), big: G(6), sidecar: G(7), long: G(8), inB: G(9), bigHead: G(10) };
    // a quarter of a megabyte and more between a big file's ends
    const filler = asst('y'.repeat(1000)).repeat(700);
    const longPrompt = 'a long first prompt that goes on and on past the sixty characters a title keeps';
    mkChat(dirA, S.custom, user('first prompt') + asst('x') + jl({ type: 'ai-title', aiTitle: 'ai name' }) +
        jl({ type: 'custom-title', customTitle: 'my name' }) + jl({ type: 'ai-title', aiTitle: 'later ai name' }), 4 * MIN);
    mkChat(dirA, S.ai, user('p') + asst('x') + jl({ type: 'ai-title', aiTitle: 'old ai' }) + jl({ type: 'ai-title', aiTitle: 'new ai' }), 3 * HOUR);
    mkChat(dirA, S.prompt, user('<command-name>/clear</command-name>') + user('Caveat: the messages below') + user('<system-reminder>x</system-reminder> hi') +
        user('[Request interrupted by user]') + user([{ type: 'tool_result', content: 'r' }]) + user('meta', { isMeta: true }) +
        user([{ type: 'text', text: '  fix the\n  bug ' }, { type: 'text', text: 'please' }]) + asst('ok') + user('a later prompt'), 2 * DAY);
    mkChat(dirA, S.side, user('agent work', { isSidechain: true }) + asst('x'), 5 * MIN);
    mkChat(dirA, S.empty, jl({ type: 'ai-title', aiTitle: 'ghost' }) + jl({ type: 'mode', mode: 'x' }), 6 * MIN);
    mkChat(dirA, S.big, user('head prompt') + jl({ type: 'ai-title', aiTitle: 'head ai' }) + filler + jl({ type: 'ai-title', aiTitle: 'tail ai' }) + asst('z'), 7 * MIN);
    mkChat(dirA, S.sidecar, user('a prompt') + jl({ type: 'ai-title', aiTitle: 'ai one' }), 8 * MIN);
    fs.mkdirSync(path.join(dirA, S.sidecar), { recursive: true });
    fs.writeFileSync(path.join(dirA, S.sidecar, 'custom-title.json'), '\uFEFF{"customTitle":"from the side"}');
    mkChat(dirA, S.bigHead, user('only in the head') + filler, 9 * MIN);
    mkChat(dirA, S.long, user(longPrompt), 10 * MIN);
    mkChat(dirB, S.inB, user('in B'), 1 * MIN);
    // not chats: another name, another type, and one a folder deeper
    mkChat(dirA, 'notes', user('n'), 0);
    fs.writeFileSync(path.join(dirA, G(11) + '.json'), user('j'));
    mkChat(path.join(dirA, 'sub'), G(12), user('deep'), 0);
    const reg = path.join(home, 'sessions');
    fs.mkdirSync(reg, { recursive: true });
    // a live entry started just now: one from before the machine started is
    // dropped as a crash's leftover, and a CI runner booted only minutes
    // before the tests - so no fixed age, not even an hour, is safe
    const regPut = (pid, x) => fs.writeFileSync(path.join(reg, pid + '.json'),
        JSON.stringify(Object.assign({ pid, cwd: projA, startedAt: pnow, procStart: '1', status: 'idle', entrypoint: 'claude-vscode' }, x)));
    regPut(999101, { sessionId: S.custom });
    regPut(999102, { sessionId: S.ai, entrypoint: 'cli' });
    regPut(999112, { sessionId: S.ai });
    regPut(999103, { sessionId: S.prompt, status: 'busy' });
    regPut(999104, { sessionId: S.sidecar });
    regPut(999105, { sessionId: S.long, startedAt: pnow + HOUR });
    regPut(999106, { sessionId: S.big, status: 'waiting', startedAt: pnow - (os.uptime() + 3600) * 1000 });
    regPut(999107, { sessionId: S.inB, status: 'waiting' });
    fs.writeFileSync(path.join(reg, '999108.json'), '{not json');
    fs.writeFileSync(path.join(reg, 'x.json'), JSON.stringify({ pid: 999101, sessionId: S.bigHead, entrypoint: 'cli' }));
    // every pid but 999104's is running
    for (const p of [999101, 999102, 999112, 999103, 999105, 999106, 999107]) aliveSet.add(p);
    folders.push({ uri: { fsPath: projB } });
    const listed = await ext._listChats(home, folders);
    const newest = [S.inB, S.custom, S.side, S.empty, S.big, S.sidecar, S.bigHead, S.long, S.ai, S.prompt];
    check('pick: every folder\'s <GUID>.jsonl, newest first - a project folder of another case found, nothing else and nothing deeper listed',
        listed.map(c => c.sid).join() === newest.join() && listed[0].folder === 'projB' && listed[1].folder === 'projA',
        listed.map(c => c.sid.slice(0, 8)).join());
    ext._titleCache.clear();
    const realReadChat = ext._readChat;
    let reads = 0;
    ext._readChat = (c) => { reads++; return realReadChat(c); };
    const desc = {};
    for (const c of listed) desc[c.sid] = await ext._describeChat(c);
    const tl = (sid) => (desc[sid] || {}).title;
    check('pick: a rename first, the newest; then the newest ai-title; then the first prompt typed, past the noise',
        tl(S.custom) === 'my name' && tl(S.ai) === 'new ai' && tl(S.prompt) === 'fix the bug please' && tl(S.inB) === 'in B', JSON.stringify(desc));
    check('pick: the sidecar\'s rename over an ai-title; a big file\'s ai-title from its tail, its prompt from its head',
        tl(S.sidecar) === 'from the side' && tl(S.big) === 'tail ai' && tl(S.bigHead) === 'only in the head', JSON.stringify(desc));
    check('pick: a side transcript, and a small one holding no message, are left out',
        desc[S.side].skip === 'side' && desc[S.empty].skip === 'empty' && tl(S.long) === longPrompt, JSON.stringify(desc));
    // a big file's rename, or Claude's title, written only near its start:
    // the head looked in where the tail has none of that kind, as the
    // index's Describe does. Files of their own, outside the folders listed
    const headDir = path.join(home, 'heads');
    const headChat = async (n, text) => {
        const f = mkChat(headDir, G(n), text, 0);
        return (await realReadChat({ file: f, dir: headDir, sid: G(n), size: fs.statSync(f).size })) || {};
    };
    const hRename = await headChat(41, user('p') + jl({ type: 'custom-title', customTitle: 'renamed early' }) + filler + jl({ type: 'ai-title', aiTitle: 'tail ai' }) + asst('z'));
    const hAi = await headChat(42, user('p') + jl({ type: 'ai-title', aiTitle: 'early ai' }) + filler + asst('z'));
    const hTail = await headChat(43, user('p') + jl({ type: 'custom-title', customTitle: 'old name' }) + filler + jl({ type: 'custom-title', customTitle: 'new name' }) + asst('z'));
    fs.mkdirSync(path.join(headDir, G(44)), { recursive: true });
    fs.writeFileSync(path.join(headDir, G(44), 'custom-title.json'), '{"customTitle":"side name"}');
    const hSide = await headChat(44, user('p') + jl({ type: 'ai-title', aiTitle: 'early ai' }) + filler + asst('z'));
    check('pick: a big file\'s rename, or Claude\'s title, written only near its start - read from its head where its tail has none; the tail\'s still first, and a sidecar\'s rename over the head\'s ai-title',
        hRename.title === 'renamed early' && hAi.title === 'early ai' && hTail.title === 'new name' && hSide.title === 'side name',
        [hRename.title, hAi.title, hTail.title, hSide.title].join(' | '));
    const readsFirst = reads;
    for (const c of listed) await ext._describeChat(c);
    const readsAgain = reads;
    const tLong = new Date(pnow - 10 * MIN + 1000);
    fs.appendFileSync(path.join(dirA, S.long + '.jsonl'), jl({ type: 'ai-title', aiTitle: 'now titled' }));
    fs.utimesSync(path.join(dirA, S.long + '.jsonl'), tLong, tLong);
    const relisted = (await ext._listChats(home, folders)).find(c => c.sid === S.long);
    const retitled = await ext._describeChat(relisted);
    check('pick: titles kept by path, size and write time - read again only once the file changes',
        readsFirst === listed.length && readsAgain === readsFirst && reads === readsFirst + 1 && retitled.title === 'now titled', readsFirst + ' ' + readsAgain + ' ' + reads);
    const reg1 = ext._readRegistry(home, Date.now());
    const st = (sid) => ext._chatState(reg1.get(sid));
    check('pick: what runs each chat - a panel idle is open, busy or waiting is working, a terminal wins, and nothing is closed',
        st(S.custom) === 'open' && st(S.prompt) === 'working' && st(S.inB) === 'working' && st(S.ai) === 'terminal' && st(S.bigHead) === 'closed',
        [S.custom, S.prompt, S.inB, S.ai, S.bigHead].map(st).join());
    // a status word this version does not know: at work, the word kept. A
    // home of its own, so no other check sees these entries
    {
        const wordHome = fs.mkdtempSync(path.join(home, 'word-'));
        fs.mkdirSync(path.join(wordHome, 'sessions'));
        const words = ['compacting', 'shell', 'Busy', '', undefined];
        words.forEach((status, i) => {
            fs.writeFileSync(path.join(wordHome, 'sessions', (999101 + i) + '.json'),
                JSON.stringify({ pid: 999101, sessionId: G(60 + i), startedAt: pnow, status, entrypoint: 'claude-vscode' }));
        });
        const by = ext._readRegistry(wordHome, Date.now());
        const got = words.map((w, i) => {
            const e = (by.get(G(60 + i)) || [])[0] || {};
            return [e.status === undefined ? '-' : e.status, e.statusWord || '', ext._chatState(by.get(G(60 + i)))].join('/');
        }).join(' ');
        check('registry: a status word not known reads busy, the word kept - so the chat counts as working; busy, shell, empty and none as before',
            got === 'busy/compacting/working shell//open busy//working //open -//open', got);
    }
    check('pick: an entry whose pid is gone, whose startedAt is ahead, or from before the machine started, runs nothing',
        st(S.sidecar) === 'closed' && st(S.long) === 'closed' && st(S.big) === 'closed' && !reg1.has('999108'), [S.sidecar, S.long, S.big].map(st).join());
    check('pick: a run nobody types in - a kind set and not interactive, as chatq\'s claude -p - is running, never a terminal; an interactive one still is',
        ext._chatState([{ kind: 'print', entrypoint: 'sdk-cli', status: 'busy' }]) === 'running' &&
        ext._chatState([{ kind: 'print', entrypoint: 'sdk-cli' }, { entrypoint: 'claude-vscode', status: 'idle' }]) === 'running' &&
        ext._chatState([{ kind: 'interactive', entrypoint: 'cli' }]) === 'terminal' &&
        ext._chatState([{ kind: 'interactive', entrypoint: 'claude-vscode', status: 'busy' }]) === 'working',
        ext._chatState([{ kind: 'print', entrypoint: 'sdk-cli', status: 'busy' }]));
    check('pick: an entry naming no entrypoint is no terminal - as the script\'s where has it, only another entrypoint is',
        ext._chatState([{ status: 'idle' }]) === 'open' && ext._chatState([{ entrypoint: '', status: 'busy' }]) === 'working' &&
        ext._chatState([{ status: 'idle' }, { entrypoint: 'cli' }]) === 'terminal',
        ext._chatState([{ status: 'idle' }]) + ' ' + ext._chatState([{ entrypoint: '', status: 'busy' }]));
    check('pick: only a whole codicon pattern is escaped, as VS Code\'s escapeIcons does - any other "$(" left as typed, and one escaped already kept',
        ext._noIcons('x $(a b)') === 'x $(a b)' && ext._noIcons('echo $(git rev-parse HEAD)') === 'echo $(git rev-parse HEAD)' &&
        ext._noIcons('$(terminal)') === '\\$(terminal)' && ext._noIcons('$(sync~spin) and $(x') === '\\$(sync~spin) and $(x' &&
        ext._noIcons('\\$(terminal)') === '\\$(terminal)',
        [ext._noIcons('x $(a b)'), ext._noIcons('echo $(git rev-parse HEAD)'), ext._noIcons('$(terminal)')].join(' | '));
    const escItem = ext._pickItem({ sid: G(1), mtimeMs: pnow, folder: 'f$(x)' }, { title: 'use $(terminal) here' }, 'open', true, pnow);
    check('pick: a "$(" in a title, or a folder\'s name, is kept as typed - never drawn as a codicon',
        escItem.label === '$(window) use \\$(terminal) here' && escItem.detail === 'f\\$(x)', escItem.label + ' ' + escItem.detail);
    check('pick: the age, as Get-ChatAge gives it', ext._ageText(30000) === 'now' && ext._ageText(4 * MIN) === '4m' && ext._ageText(3 * HOUR) === '3h' &&
        ext._ageText(2 * DAY) === '2d' && ext._ageText(40 * DAY) === '1mo');
    // a chat only opened since its last turn: written now, by records with
    // no time - its age is the turn's, read with its title
    {
        const opened = path.join(__dirname, '.sandbox', 'ext-pick-opened', G(9) + '.jsonl');
        fs.mkdirSync(path.dirname(opened), { recursive: true });
        const turnAt = pnow - 3 * HOUR;
        fs.writeFileSync(opened, '{"type":"user","message":{"role":"user","content":"old ask"},"timestamp":"' + new Date(turnAt - 1000).toISOString() + '"}\n' +
            '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]},"timestamp":"' + new Date(turnAt).toISOString() + '"}\n' +
            '{"type":"last-prompt","lastPrompt":"old ask"}\n{"type":"cost-state"}\n');
        const st = fs.statSync(opened);
        const oc = { file: opened, dir: path.dirname(opened), sid: G(9), size: st.size, mtimeMs: st.mtimeMs, folder: 'f' };
        const od = await ext._readChat(oc);
        const oi = ext._pickItem(oc, od, 'closed', false, st.mtimeMs);
        const unread = ext._pickItem(oc, undefined, 'closed', false, st.mtimeMs);
        check('pick: a chat only opened since is as old as its last turn, not its write time; until read, by its write time',
            od && Math.abs(od.activeMs - turnAt) < 2 && oi.description === '3h' && unread.description === 'now', [od && od.activeMs, turnAt, oi.description, unread.description].join(' | '));
        check('pick: the time is the shared reader\'s - the last timestamp, never later than the cap, NaN for none',
            safe.lastStamp('{"timestamp":"2020-01-01T00:00:00Z"}\n{"timestamp":"2020-01-02T00:00:00Z"}\n{"type":"mode"}') === Date.parse('2020-01-02T00:00:00Z') &&
            safe.lastStamp('{"timestamp":"2099-01-01T00:00:00Z"}', 5) === 5 && Number.isNaN(safe.lastStamp('{"type":"mode"}')));
    }
    // the QuickPick, each assignment of its items recorded
    const qps = [];
    // called as each list is put in, for what a test wants to know just then
    let atSet = () => undefined;
    stub.window.createQuickPick = () => {
        let items = [];
        const qp = {
            activeItems: [], selectedItems: [], busy: false, sets: [], disposed: false,
            show() { }, hide() { if (this.hideCb) this.hideCb(); }, dispose() { this.disposed = true; },
            onDidAccept(cb) { this.acceptCb = cb; }, onDidHide(cb) { this.hideCb = cb; }
        };
        Object.defineProperty(qp, 'items', { get: () => items, set: (v) => { items = v; qp.sets.push({ at: Date.now(), labels: v.map(i => i.label), mark: atSet() }); } });
        qps.push(qp);
        return qp;
    };
    // up to 10 s: a slow machine only waits longer, it never fails for it
    const waitFor = async (fn) => {
        for (const end = Date.now() + 10000; !fn() && Date.now() < end;) await new Promise(r => setTimeout(r, 4));
        return fn();
    };
    const accept = (qp, sid) => { qp.selectedItems = [qp.items.find(i => i.chat.sid === sid)]; qp.acceptCb(); };
    reset();
    logged.length = 0;
    process.env.CLAUDE_CONFIG_DIR = home;
    warnAnswer = 'Cancel';
    const p1 = ext._openChat();
    const qp1 = qps[qps.length - 1];
    await waitFor(() => qp1.sets.length && !qp1.busy);
    const shownItems = qp1.items;
    const label = (sid) => (shownItems.find(i => i.chat.sid === sid) || {}).label;
    const descr = (sid) => (shownItems.find(i => i.chat.sid === sid) || {}).description;
    check('pick: the chats listed, newest first, each by its title, the side and empty ones left out',
        shownItems.map(i => i.chat.sid).join() === [S.inB, S.custom, S.big, S.sidecar, S.bigHead, S.long, S.ai, S.prompt].join() &&
        label(S.sidecar) === 'from the side' && label(S.long) === 'now titled', shownItems.map(i => i.label).join(' | '));
    check('pick: a codicon for what runs it - $(terminal), $(sync~spin), $(window), none when closed',
        label(S.ai) === '$(terminal) new ai' && label(S.prompt) === '$(sync~spin) fix the bug please' && label(S.inB) === '$(sync~spin) in B' &&
        label(S.custom) === '$(window) my name' && label(S.big) === 'tail ai', shownItems.map(i => i.label).join(' | '));
    check('pick: the age and what runs it beside it, nothing for closed; and the folder, in a multi-root window',
        descr(S.custom) === '4m \u00b7 open' && descr(S.ai) === '3h \u00b7 in a terminal' && descr(S.prompt) === '2d \u00b7 working' && descr(S.big) === '7m' &&
        (shownItems.find(i => i.chat.sid === S.inB) || {}).detail === 'projB' && (shownItems.find(i => i.chat.sid === S.custom) || {}).detail === 'projA',
        shownItems.map(i => i.description + ' ' + i.detail).join(' | '));
    accept(qp1, S.custom);
    const pick1 = await p1;
    check('pick: open idle elsewhere in VS Code, no tab here - asked, with Open here too and Cancel; Cancel opens nothing',
        pick1 === 'cancelled' && calls.join() === 'warn' && asked[0] === ext._texts.pickElsewhere({ title: 'my name' }) && qp1.disposed &&
        logged.includes('pick 00000001: open -> cancelled'), pick1 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    const chatOf = (sid) => listed.find(c => c.sid === sid);
    Object.assign(titles, { [S.custom]: 'my name', [S.prompt]: 'fix the bug please', [S.sidecar]: 'from the side' });
    reset();
    warnAnswer = 'Open here too';
    const a1 = await ext._acceptChat(chatOf(S.custom));
    check('pick: Open here too - opened, through the open chip\'s core', a1 === 'new' && calls.join() === 'warn,' + OPENED &&
        logged.includes('open 00000001: new (picked, open)'), a1 + ' ' + calls.join());
    reset();
    tabs.push(claudeTab(S.custom, 'my name'));
    const a2 = await ext._acceptChat(chatOf(S.custom));
    check('pick: open, and its one tab here - brought forward, nothing asked', a2 === 'revealed' && calls.join() === OPENED && asked.length === 0, a2 + ' ' + calls.join());
    reset();
    logged.length = 0;
    const a3 = await ext._acceptChat(chatOf(S.ai));
    check('pick: in a terminal - refused, and said', a3 === 'refused' && calls.join() === 'ask' && asked[0] === ext._texts.pickTerminal({ title: 'new ai' }) &&
        logged.includes('pick 00000002: terminal -> refused'), a3 + ' ' + calls.join());
    reset();
    const a4 = await ext._acceptChat(chatOf(S.prompt));
    const a4Calls = calls.join(), a4Asked = asked[0];
    reset();
    tabs.push(claudeTab(S.prompt, 'fix the bug please'), claudeTab(SID2, 'fix the bug please'));
    const a5 = await ext._acceptChat(chatOf(S.prompt));
    const a5Calls = calls.join();
    reset();
    tabs.push(claudeTab(S.prompt, 'fix the bug please'));
    const a6 = await ext._acceptChat(chatOf(S.prompt));
    check('pick: working - refused and told to open it once it finishes, twin tabs too; its one tab here only brought forward',
        a4 === 'refused' && a4Calls === 'ask' && a4Asked === ext._texts.pickWorking({ title: 'fix the bug please' }) && /once it finishes/.test(a4Asked) &&
        a5 === 'refused' && a5Calls === 'ask' && a6 === 'revealed' && calls.join() === OPENED, a4 + ' ' + a5 + ' ' + a6 + ' ' + calls.join());
    reset();
    logged.length = 0;
    const a7 = await ext._acceptChat(chatOf(S.sidecar));
    check('pick: closed - opened from disk, and logged', a7 === 'new' && calls.join() === OPENED && asked.length === 0 &&
        logged.includes('pick 00000007: closed -> new') && logged.includes('open 00000007: new (picked, closed)'), a7 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    // titles slow to come: the chats listed at once by their ids, filled in
    // later, the item under the cursor kept
    reset();
    ext._titleCache.clear();
    ext._timing.pickBudget = 0;
    ext._readChat = async (c) => { await new Promise(r => setTimeout(r, 150)); return realReadChat(c); };
    const p2 = ext._openChat();
    const qp2 = qps[qps.length - 1];
    await waitFor(() => qp2.sets.length);
    const firstLabels = qp2.sets[0].labels.slice();
    const cursor = qp2.items.find(i => i.chat.sid === S.sidecar);
    qp2.activeItems = [cursor];
    await waitFor(() => !qp2.busy);
    const lastLabels = qp2.items.map(i => i.label);
    const kept = qp2.activeItems[0];
    qp2.hide();
    const p2r = await p2;
    check('pick: titles slow to read - listed at once by id, filled in as they come, the item under the cursor kept',
        firstLabels.includes(S.sidecar) && firstLabels.includes(S.side) && !lastLabels.includes(S.sidecar) && !lastLabels.includes(S.side) &&
        lastLabels.includes('from the side') && kept !== cursor && kept.chat.sid === S.sidecar && p2r === 'none',
        firstLabels.join(' | ') + ' / ' + lastLabels.join(' | '));
    // the cap, and listed before every title is read: 205 chats, none read
    // before, each read taking a few ms more than it would. Timers fire in
    // the order they fall due, so a budget of 20 ms is up well before 200
    // reads 16 at a time, 5 ms each, can be done - however slow the machine
    // - and no wall-clock limit is asserted.
    const home2 = path.join(pk, 'home2');
    const dir2 = path.join(home2, 'projects', ext._chatSlug(projA));
    for (let i = 0; i < 205; i++) mkChat(dir2, G(0x1000 + i), user('chat number ' + i) + asst('x'), i * 1000);
    folders.pop();
    const capped = await ext._listChats(home2, folders);
    process.env.CLAUDE_CONFIG_DIR = home2;
    ext._titleCache.clear();
    ext._timing.pickBudget = 20;
    let readsDone = 0;
    ext._readChat = async (c) => { await new Promise(r => setTimeout(r, 5)); const d = await realReadChat(c); readsDone++; return d; };
    atSet = () => readsDone;
    const pickT0 = Date.now();
    const p3 = ext._openChat();
    const qp3 = qps[qps.length - 1];
    await waitFor(() => qp3.sets.length);
    const first3 = qp3.sets[0];
    await waitFor(() => !qp3.busy);
    const all3 = qp3.items;
    qp3.hide();
    await p3;
    atSet = () => undefined;
    ext._readChat = realReadChat;
    ext._timing.pickBudget = 250;
    check('pick: the newest 200 only, listed before every title was read - the rest by id - and then every title read',
        capped.length === 200 && capped[0].sid === G(0x1000) && capped[199].sid === G(0x1000 + 199) &&
        first3.labels.length === 200 && first3.mark < 200 && first3.labels.some(l => ext._isGuid(l)) && readsDone === 200 && all3.length === 200 &&
        all3[0].label === 'chat number 0' && all3.every(i => /^chat number \d+$/.test(i.label)) && !all3[0].detail,
        capped.length + ' first list after ' + (first3.at - pickT0) + ' ms, ' + first3.mark + ' read then, ' + readsDone + ' in all, ' + all3.length + ' listed');
    process.env.CLAUDE_CONFIG_DIR = noHome;

    // --- a tab label another chat shares ---------------------------------------
    // A Claude tab carries no session id, only its label: a lone tab of the
    // chat's label may be another chat's, of the same title or of the same
    // first 24 characters, and this chat have no tab here at all.
    const home3 = path.join(pk, 'home3');
    const dir3 = path.join(home3, 'projects', ext._chatSlug(projA));
    const L = { a: G(0x2001), b: G(0x2002), long1: G(0x2003), long2: G(0x2004), solo: G(0x2005) };
    mkChat(dir3, L.a, user('T') + asst('x'), 1 * MIN);
    mkChat(dir3, L.b, user('something else') + asst('x') + jl({ type: 'custom-title', customTitle: 'T' }), 2 * MIN);
    mkChat(dir3, L.long1, user(longT) + asst('x'), 3 * MIN);
    mkChat(dir3, L.long2, user('Extension icon IMG_8588.png') + asst('x'), 4 * MIN);
    mkChat(dir3, L.solo, user('only me') + asst('x'), 5 * MIN);
    Object.assign(titles, { [L.a]: 'T', [L.solo]: 'only me' });
    ext._titleCache.clear();
    // a window on projB alone, for a chat of projB: projA's chats are no
    // tab of it
    folders.splice(0, folders.length, { uri: { fsPath: projB } });
    const lsB = await ext._labelShared('T', projB, L.a, home3);
    folders.splice(0, folders.length, { uri: { fsPath: projA } });
    check('label: shared where another chat of the folder has the same title, or the same first 24 characters - never with itself, nor for no title, nor in a folder neither the window\'s nor the chat\'s',
        await ext._labelShared('T', projA, L.a, home3) && await ext._labelShared(longT, projA, L.long1, home3) &&
        !(await ext._labelShared('only me', projA, L.solo, home3)) && !(await ext._labelShared('', projA, L.a, home3)) &&
        !lsB && !(await ext._labelShared('T', projA, L.a)));
    // twins in two folders of a multi-root window: a tab may come from any
    const dir3b = path.join(home3, 'projects', ext._chatSlug(projB));
    const L2 = { a: G(0x2101), b: G(0x2102) };
    mkChat(dir3b, L2.b, user('Twins across the folders') + asst('x'), 6 * MIN);
    mkChat(dir3, L2.a, user('Twins across the folders') + asst('x'), 7 * MIN);
    const lsMulti1 = await ext._labelShared('Twins across the folders', projA, L2.a, home3);
    folders.push({ uri: { fsPath: projB } });
    const lsMulti2 = await ext._labelShared('Twins across the folders', projA, L2.a, home3);
    const lsMulti3 = await ext._labelShared('T', projB, L.a, home3);
    folders.pop();
    const lsOwn = await ext._labelShared('Twins across the folders', projB, L2.b, home3);
    check('label: every folder of the window looked in, and the chat\'s own beside them - a twin in another folder of a multi-root window is shared',
        !lsMulti1 && lsMulti2 && lsMulti3 && lsOwn, lsMulti1 + ' ' + lsMulti2 + ' ' + lsMulti3 + ' ' + lsOwn);
    fs.unlinkSync(path.join(dir3b, L2.b + '.jsonl'));
    fs.unlinkSync(path.join(dir3, L2.a + '.jsonl'));
    // the cost: each folder's newest 200 only, and a time budget
    ext._titleCache.clear();
    let labelReads = 0;
    ext._readChat = (c) => { labelReads++; return realReadChat(c); };
    const lsCap = await ext._labelShared('no chat has this title', projA, G(0x9999), home2);
    check('label: each folder\'s newest 200 transcripts read, what the picker lists - never all 205', !lsCap && labelReads === 200, lsCap + ' ' + labelReads);
    ext._titleCache.clear();
    ext._readChat = async (c) => { await new Promise(r => setTimeout(r, 200)); return realReadChat(c); };
    ext._timing.labelBudget = 30;
    logged.length = 0;
    const lsLate = await ext._labelShared('only me', projA, L.solo, home3);
    const lateLog = logged.slice();
    ext._timing.labelBudget = 0;
    const lsNoLimit = await ext._labelShared('only me', projA, L.solo, home3);
    ext._readChat = realReadChat;
    check('label: not all read within labelBudget - shared, the safe side, and logged; 0 is no limit',
        lsLate === true && lateLog.some(l => l === 'label ' + L.solo.slice(0, 8) + ': its folders\' chats not all read in 30 ms - taken as shared') && lsNoLimit === false,
        lsLate + ' ' + lsNoLimit + ' | ' + lateLog.join(' | '));
    ext._titleCache.clear();
    // showTab: the request names its Claude home
    reset();
    tabs.push(claudeTab(L.a, 'T'), other);
    active.tab = other;
    const ls1 = await ext._showTab({ kind: 'ran', sessionId: L.a, title: 'T', cwd: projA, home: home3 });
    const ls1Calls = calls.join(), ls1Asked = asked.slice();
    reset();
    tabs.push(claudeTab(L.solo, 'only me'), other);
    active.tab = other;
    const ls2 = await ext._showTab({ kind: 'ran', sessionId: L.solo, title: 'only me', cwd: projA, home: home3 });
    check('label shared: a stale tab of that label is never closed - stale, and says so; a label of its own is closed and opened again',
        ls1 === 'stale' && !ls1Calls.includes('close:') && ls1Asked[0] === ext._texts.staleTab({ title: 'T' }) &&
        ls2 === 'reopened' && calls.includes('close:only me'), ls1 + ' ' + ls1Calls + ' / ' + ls2 + ' ' + calls.join());
    // a revealed tab behind another, its label another chat of the folder has: left
    reset();
    logged.length = 0;
    tabs.push(claudeTab(L.a, 'T'), other);
    active.tab = other;
    revealMode = 'nothing';
    const lsOpen = await ext._openTab({ kind: 'open', sessionId: L.a, title: 'T', cwd: projA, home: home3, oldProcess: 'live', hostPids: [] });
    check('label shared: a revealed tab of that label is not brought forward, and logged',
        lsOpen === 'revealed' && !calls.some(c => /focus|openEditorAtIndex/.test(c)) && active.tab === other &&
        logged.includes('revealed: another chat of its folder gives its tab\'s label - left (window focused true)'), lsOpen + ' ' + calls.join() + ' | ' + logged.join(' | '));
    // a deleted chat's tab: its label another chat of the folder has - left,
    // whoever's it is; the label its own - closed
    {
        const GD = G(0x2099);
        const ct = (sid, label) => ({ sessionId: sid, label, title: label, hostPid: process.pid, cwd: projA, home: home3 });
        const sharedSay = (sid, label) => 'deleted ' + sid.slice(0, 8) + ': its tab ' + JSON.stringify(label) + ' not closed - another chat of its folder has that label';
        ext._titleCache.clear();
        reset();
        logged.length = 0;
        tabs.push(claudeTab(GD, 'T'));
        const cs1 = await ext._closeTabsHere({ id: 'cs1' }, [ct(GD, 'T')]);
        const cs1Calls = calls.join(), cs1Asked = asked.slice(), cs1Log = logged.slice();
        reset();
        tabs.push(claudeTab(L.solo, 'only me'));
        const cs2 = await ext._closeTabsHere({ id: 'cs2' }, [ct(L.solo, 'only me')]);
        check('deleted chat\'s tab: a label another chat of its folder has - left, said, and logged; a label of its own closed',
            cs1 === 0 && cs1Calls === 'ask' && cs1Asked[0] === ext._texts.tabLeft(['"T"']) && cs1Log.includes(sharedSay(GD, 'T')) &&
            cs2 === 1 && calls.join() === 'close:only me', cs1 + ' ' + cs1Calls + ' | ' + cs1Log.join(' | ') + ' / ' + cs2 + ' ' + calls.join());
        // the folders' chats not all read within labelBudget: shared, left
        ext._titleCache.clear();
        ext._readChat = async (c) => { await new Promise(r => setTimeout(r, 200)); return realReadChat(c); };
        ext._timing.labelBudget = 30;
        reset();
        logged.length = 0;
        tabs.push(claudeTab(L.solo, 'only me'));
        const cs3 = await ext._closeTabsHere({ id: 'cs3' }, [ct(L.solo, 'only me')]);
        ext._timing.labelBudget = 0;
        ext._readChat = realReadChat;
        check('deleted chat\'s tab: the folder\'s chats not all read within labelBudget - taken as shared, left, and said',
            cs3 === 0 && calls.join() === 'ask' && asked[0] === ext._texts.tabLeft(['"only me"']) && tabs.length === 1 &&
            logged.includes(sharedSay(L.solo, 'only me')), cs3 + ' ' + calls.join() + ' | ' + logged.join(' | '));
        // while labelShared reads: a twin tab comes, or the tab goes - the
        // last look before the close stops it
        const meanwhile = async (act) => {
            ext._titleCache.clear();
            let done = false;
            ext._readChat = async (c) => { if (!done) { done = true; act(); } return realReadChat(c); };
            reset();
            logged.length = 0;
            tabs.push(claudeTab(L.solo, 'only me'));
            const n = await ext._closeTabsHere({ id: 'cs4' }, [ct(L.solo, 'only me')]);
            ext._readChat = realReadChat;
            return { n, calls: calls.join(), asked: asked.slice(), log: logged.slice() };
        };
        const cs4 = await meanwhile(() => tabs.push(claudeTab(SID2, 'only me')));
        const cs5 = await meanwhile(() => tabs.splice(0, 1));
        const say = (s) => 'deleted ' + L.solo.slice(0, 8) + ': its tab "only me" ' + s;
        check('deleted chat\'s tab: a twin tab come, or the tab gone, while its label is looked at - nothing closed; the twin said, the gone one not',
            cs4.n === 0 && cs4.calls === 'ask' && cs4.asked[0] === ext._texts.tabLeft(['"only me"']) && cs4.log.includes(say('not closed - another Claude tab of that label came meanwhile')) &&
            cs5.n === 0 && cs5.calls === '' && cs5.log.includes(say('went meanwhile')),
            JSON.stringify(cs4) + ' / ' + JSON.stringify(cs5));
        // an archive's tab is closed the same, in an archive's words
        ext._titleCache.clear();
        reset();
        logged.length = 0;
        tabs.push(claudeTab(L.solo, 'only me'));
        const cs6 = await ext._closeTabsHere({ id: 'cs6', kind: 'archived' }, [ct(L.solo, 'only me')]);
        const cs6Log = logged.slice();
        reset();
        logged.length = 0;
        tabs.push(claudeTab(GD, 'T'));
        tabs.push(claudeTab(SID2, 'T'));
        const cs7 = await ext._closeTabsHere({ id: 'cs7', kind: 'archived' }, [ct(GD, 'T')]);
        check('an archived chat\'s tab: closed as a deleted one\'s, logged and, where left, said as archived',
            cs6 === 1 && cs6Log.includes('archived ' + L.solo.slice(0, 8) + ': its tab "only me" closed') &&
            cs7 === 0 && asked[0] === ext._texts.tabLeft(['"T"'], 'archived') && asked[0].includes(' was archived, but') && logged.some(l => l.startsWith('archived ' + GD.slice(0, 8))),
            cs6 + ' ' + cs6Log.join(' | ') + ' / ' + cs7 + ' ' + asked.join(' | ') + ' | ' + logged.join(' | '));
        // the chat's watch panel: an ended job's closed by the chat's id, a
        // running one's and another chat's left
        reset();
        logged.length = 0;
        const wv = (sid, running) => { const v = { jobId: 'wv' + ext._watchViews.size, job: { sessionId: sid }, running, disposed: false, panel: { dispose() { v.disposed = true; } } }; ext._watchViews.set(v.jobId, v); return v; };
        const wvEnded = wv(L.solo, false), wvRuns = wv(L.solo, true), wvOther = wv(GD, false);
        const cs8 = await ext._closeTabsHere({ id: 'cs8' }, [ct(L.solo.toUpperCase(), '✓ #1 only me')]);
        for (const v of [wvEnded, wvRuns, wvOther]) ext._watchViews.delete(v.jobId);
        check('a deleted chat\'s watch tab: an ended job\'s closed, by the chat\'s id - a running job\'s and another chat\'s left, and nothing said',
            cs8 === 1 && wvEnded.disposed && !wvRuns.disposed && !wvOther.disposed && asked.length === 0 &&
            logged.some(l => l.endsWith('its watch tab closed')), cs8 + ' ' + [wvEnded.disposed, wvRuns.disposed, wvOther.disposed].join() + ' ' + asked.join(' | ') + ' | ' + logged.join(' | '));
        ext._titleCache.clear();
    }
    // openTab: this window's Claude home, the request naming none
    process.env.CLAUDE_CONFIG_DIR = home3;
    const heldOpen = (sid, title) => ext._openTab({ kind: 'open', sessionId: sid, title, cwd: projA, home: null, oldProcess: 'held', hostPids: [process.pid] });
    reset();
    tabs.push(claudeTab(L.a, 'T'));
    const lw1 = await heldOpen(L.a, 'T');
    const lw1Calls = calls.join(), lw1Asked = asked.slice();
    reset();
    tabs.push(claudeTab(L.solo, 'only me'));
    const lw2 = await heldOpen(L.solo, 'only me');
    check('label shared: an open held working here, its label\'s one tab maybe another chat\'s - counted as in no tab, and not opened; a label of its own is',
        lw1 === 'working' && lw1Calls === 'ask' && lw1Asked[0] === ext._texts.working({ title: 'T' }) && lw2 === 'revealed' && calls.join() === OPENED,
        lw1 + ' ' + lw1Calls + ' / ' + lw2 + ' ' + calls.join());
    // the picker's accept: what runs each chat from home3's own registry
    const reg3 = path.join(home3, 'sessions');
    // a registry folder emptied, then an entry written for each [pid, fields],
    // each pid alive; entry(pid): the fields every entry starts from
    const regFill = (d, entry) => (entries) => {
        fs.rmSync(d, { recursive: true, force: true });
        fs.mkdirSync(d, { recursive: true });
        for (const [pid, x] of entries) {
            aliveSet.add(pid);
            fs.writeFileSync(path.join(d, pid + '.json'), JSON.stringify(Object.assign(entry(pid), x)));
        }
    };
    // started just now, as regPut's - a runner may have booted minutes ago
    const regSet = regFill(reg3, (pid) => ({ pid, cwd: projA, startedAt: pnow, status: 'idle', entrypoint: 'claude-vscode' }));
    const chats3 = await ext._listChats(home3, folders);
    const c3 = (sid) => chats3.find(c => c.sid === sid);
    reset();
    regSet([[999201, { sessionId: L.a, status: 'busy' }]]);
    tabs.push(claudeTab(L.a, 'T'));
    const la1 = await ext._acceptChat(c3(L.a));
    const la1Calls = calls.join(), la1Asked = asked.slice();
    reset();
    regSet([[999201, { sessionId: L.a }]]);
    tabs.push(claudeTab(L.a, 'T'));
    warnAnswer = 'Cancel';
    const la2 = await ext._acceptChat(c3(L.a));
    check('label shared: a pick working, or open, whose label\'s one tab may be another chat\'s - as with no tab here: refused, or asked',
        la1 === 'refused' && la1Calls === 'ask' && la1Asked[0] === ext._texts.pickWorking({ title: 'T' }) &&
        la2 === 'cancelled' && calls.join() === 'warn' && asked[0] === ext._texts.pickElsewhere({ title: 'T' }), la1 + ' ' + la1Calls + ' / ' + la2 + ' ' + calls.join());
    // a close asked of the window (onCloseRequest, closeByReveal): the twin
    // labels of a fork and its original
    {
        const GF = G(0x2301), GO = G(0x2302);
        const FORK = 'Notification items on demo (fork)', LAB = ext._claudeTabLabel(FORK);
        ext._timing.closeOpenBy = 60000; ext._timing.closeAckWindow = 60000;
        const reqFile = ext._closeRequestFile(), ackFile = ext._closeAckFile();
        const clean = () => { fs.rmSync(reqFile, { force: true }); fs.rmSync(path.dirname(ackFile), { recursive: true, force: true }); ext._closeHandled.clear(); };
        const put = (x) => {
            const r = Object.assign({ v: 1, id: G(0x2310 + Math.floor(Math.random() * 0xffff)), kind: 'deleted', sessionId: GF, title: FORK, label: LAB, home: home3,
                hostPids: [process.pid], at: new Date().toISOString() }, x);
            fs.mkdirSync(path.dirname(reqFile), { recursive: true });
            fs.writeFileSync(reqFile, JSON.stringify(r));
            return r;
        };
        const ack = () => fs.existsSync(ackFile) ? JSON.parse(fs.readFileSync(ackFile, 'utf8')) : null;
        const twins = () => { reset(); clean(); titles[GF] = FORK; tabs.push(claudeTab(GF, LAB), claudeTab(GO, LAB), other); active.tab = other; };
        regSet([]);
        twins();
        const r1 = put();
        const c1 = await ext._onCloseRequest();
        const a1 = ack();
        check('close request: twin labels - the fork\'s own panel revealed and closed, the original\'s tab left, answered closed',
            c1 === 'closed' && a1 && a1.id === r1.id && a1.answer === 'closed' && calls.filter(c => /^close:/.test(c)).join() === 'close:' + LAB &&
            calls.includes(OPEN) && tabs.length === 2 && tabs.some(t => t.sid === GO) && !tabs.some(t => t.sid === GF) && !calls.includes('ask'),
            c1 + ' ' + JSON.stringify(a1) + ' ' + calls.join());
        // the same request seen twice: handled once
        calls.length = 0;
        const c1b = await ext._onCloseRequest();
        check('close request: the same request seen twice is handled once', c1b === undefined && calls.length === 0, c1b + ' ' + calls.join());
        // no panel here: a new tab, closed again
        reset(); clean(); titles[GF] = FORK;
        tabs.push(claudeTab(GO, LAB), other); active.tab = other;
        put();
        const c2 = await ext._onCloseRequest();
        const a2 = ack();
        check('close request: no panel here - the open makes a new tab, closed again; unsure, said, answered',
            c2 === 'unsure' && a2 && a2.answer === 'unsure' && calls.filter(c => /^close:/.test(c)).length === 1 && tabs.length === 2 && tabs.some(t => t.sid === GO) &&
            asked.length === 1 && asked[0] === ext._texts.tabLeft(['"' + FORK + '"'], 'deleted'), c2 + ' ' + JSON.stringify(a2) + ' ' + calls.join() + ' | ' + asked.join());
        // no tab of the label here
        reset(); clean();
        tabs.push(other); active.tab = other;
        put();
        const c3 = await ext._onCloseRequest();
        check('close request: no Claude tab of the label here - none, and no open', c3 === 'none' && (ack() || {}).answer === 'none' && !calls.includes(OPEN) && !calls.includes('ask'),
            c3 + ' ' + calls.join());
        // the chat works
        twins();
        regSet([[999231, { sessionId: GF, status: 'busy' }]]);
        put();
        const c4 = await ext._onCloseRequest();
        regSet([]);
        check('close request: the chat working - nothing touched, said, answered working',
            c4 === 'working' && (ack() || {}).answer === 'working' && !calls.includes(OPEN) && !calls.some(c => /^close:/.test(c)) && calls.join() === 'ask',
            c4 + ' ' + calls.join());
        // another window's request
        twins();
        put({ hostPids: [process.pid + 1] });
        const c5 = await ext._onCloseRequest();
        check('close request: another window\'s - nothing called, no answer', c5 === undefined && calls.length === 0 && ack() === null, c5 + ' ' + calls.join());
        // late: older than closeOpenBy - not opened
        twins();
        ext._timing.closeOpenBy = 1000;
        const r6 = put({ at: new Date(Date.now() - 5000).toISOString() });
        const c6 = await ext._closeByReveal(r6);
        ext._timing.closeOpenBy = 60000;
        check('close request: past closeOpenBy no open starts, nothing written - late', c6 === 'late' && !calls.includes(OPEN) && ack() === null, c6 + ' ' + calls.join());
        // late: past closeAckWindow, onCloseRequest does nothing
        twins();
        ext._timing.closeAckWindow = 1000;
        put({ at: new Date(Date.now() - 5000).toISOString() });
        const c6b = await ext._onCloseRequest();
        ext._timing.closeAckWindow = 60000;
        check('close request: past closeAckWindow - only marked handled', c6b === undefined && calls.length === 0 && ack() === null && ext._closeHandled.size === 1, c6b + ' ' + calls.join());
        // late: the request replaced by another delete's before the answer
        twins();
        put();
        const execWas = stub.commands.executeCommand;
        stub.commands.executeCommand = async (c, ...rest) => { const r = await execWas(c, ...rest); if (c === OPEN) put({ id: G(0x2fff) }); return r; };
        const c7 = await ext._onCloseRequest();
        stub.commands.executeCommand = execWas;
        check('close request: the request replaced before the answer - no answer written', c7 === 'closed' && ack() === null, c7 + ' ' + JSON.stringify(ack()));
        // the open brings nothing forward
        twins();
        revealMode = 'nothing';
        put();
        const c8 = await ext._onCloseRequest();
        check('close request: the open brings nothing forward - unsure, nothing closed', c8 === 'unsure' && (ack() || {}).answer === 'unsure' && !calls.some(c => /^close:/.test(c)),
            c8 + ' ' + calls.join());
        // a new tab within restartHold: not closed
        reset(); clean(); titles[GF] = FORK;
        tabs.push(claudeTab(GO, LAB), other); active.tab = other;
        put();
        ext._runClock.hostStart = 'restart'; ext._runClock.activatedAt = Date.now();
        let c9;
        try { c9 = await ext._onCloseRequest(); } finally { ext._runClock.activatedAt = 0; ext._runClock.hostStart = null; }
        check('close request: a new tab within restartHold - not closed, unsure', c9 === 'unsure' && (ack() || {}).answer === 'unsure' && !calls.some(c => /^close:/.test(c)) && tabs.length === 3,
            c9 + ' ' + calls.join());
        // the revealed tab in the second group, the earlier front tab in the first: that group focused again
        twins();
        const fTab = claudeTab(GF, LAB, group2);
        tabs.splice(0, 1);
        tabs2.push(fTab);
        active.tab = other;
        groupsNow = [group, group2];
        activeGroup = group;
        put();
        // as VS Code's own open: the revealed tab's group comes in front
        const execWas2 = stub.commands.executeCommand;
        stub.commands.executeCommand = async (c, ...rest) => { const r = await execWas2(c, ...rest); if (c === OPEN) activeGroup = group2; return r; };
        const c10 = await ext._onCloseRequest();
        stub.commands.executeCommand = execWas2;
        check('close request: the revealed tab in another group - closed, then the earlier group focused again',
            c10 === 'closed' && calls.indexOf('workbench.action.focusFirstEditorGroup') > calls.findIndex(c => /^close:/.test(c)) && activeGroup === group,
            c10 + ' ' + calls.join());
        // the fork's own tab already in front (opened last): stepped off
        // first, so its reveal shows as a change - closed, the original's left
        twins();
        active.tab = tabs.find(t => t.sid === GF);
        const execWas3 = stub.commands.executeCommand;
        const STEP = 'workbench.action.previousEditorInGroup';
        stub.commands.executeCommand = async (c, ...rest) => {
            if (c !== STEP) return execWas3(c, ...rest);
            calls.push(c);
            const i = tabs.indexOf(active.tab);
            active.tab = tabs[(i + tabs.length - 1) % tabs.length];
        };
        put();
        const c11 = await ext._onCloseRequest();
        stub.commands.executeCommand = execWas3;
        check('close request: the fork\'s tab already in front - stepped off, revealed, closed; the original\'s left',
            c11 === 'closed' && calls.indexOf(STEP) >= 0 && calls.indexOf(STEP) < calls.indexOf(OPEN) &&
            !tabs.some(t => t.sid === GF) && tabs.some(t => t.sid === GO), c11 + ' ' + calls.join());
        // VS Code sends its tab model again with the open: every Tab a new
        // object. The fork's alone is closed - and where the open brought
        // nothing forward, nothing is
        const remake = () => {
            const i = tabs.indexOf(active.tab);
            const fresh = tabs.map(t => (t.sid ? claudeTab(t.sid, t.label) : t));
            tabs.splice(0, tabs.length, ...fresh);
            if (i >= 0) active.tab = fresh[i];
        };
        for (const mode of ['reveal', 'nothing']) {
            twins();
            if (mode === 'nothing') revealMode = 'nothing';
            const execWas4 = stub.commands.executeCommand;
            stub.commands.executeCommand = async (c, ...rest) => { const r = await execWas4(c, ...rest); if (c === OPEN) remake(); return r; };
            put();
            const c12 = await ext._onCloseRequest();
            stub.commands.executeCommand = execWas4;
            const ok = mode === 'reveal'
                ? c12 === 'closed' && calls.filter(c => /^close:/.test(c)).length === 1 && !tabs.some(t => t.sid === GF) && tabs.some(t => t.sid === GO)
                : c12 === 'unsure' && !calls.some(c => /^close:/.test(c)) && tabs.some(t => t.sid === GF) && tabs.some(t => t.sid === GO);
            check('close request: new Tab objects with the open (' + mode + ') - ' + (mode === 'reveal' ? 'the fork\'s alone closed' : 'nothing closed, unsure'),
                ok, c12 + ' ' + calls.join());
        }
        clean();
        reset();
    }
    // the question sits a while, and the chat begins to work meanwhile
    reset();
    regSet([[999202, { sessionId: L.solo }]]);
    warnAnswer = 'Open here too';
    const plainWarn = stub.window.showWarningMessage;
    stub.window.showWarningMessage = async (m, ...b) => { const r = await plainWarn(m, ...b); regSet([[999202, { sessionId: L.solo, status: 'busy' }]]); return r; };
    const lq1 = await ext._acceptChat(c3(L.solo));
    stub.window.showWarningMessage = plainWarn;
    const lq1Calls = calls.join(), lq1Asked = asked.slice();
    // closed when picked, and a terminal takes it while the open waits in
    // the queue behind another show
    reset();
    regSet([]);
    let release;
    const blocker = ext._enqueue(() => new Promise(r => { release = r; }));
    const pq = ext._acceptChat(c3(L.solo));
    await tick();
    regSet([[999203, { sessionId: L.solo, entrypoint: 'cli' }]]);
    release();
    await blocker;
    const lq2 = await pq;
    check('pick: read again after the question, and again right before the open - working, or in a terminal, by then: refused as it would have been at once',
        lq1 === 'refused' && lq1Calls === 'warn,ask' && lq1Asked[1] === ext._texts.pickWorking({ title: 'only me' }) &&
        lq2 === 'refused' && calls.join() === 'ask' && asked[0] === ext._texts.pickTerminal({ title: 'only me' }) && !calls.includes(OPEN),
        lq1 + ' ' + lq1Calls + ' / ' + lq2 + ' ' + calls.join());
    reset();
    logged.length = 0;
    regSet([[999204, { sessionId: L.solo, kind: 'print', entrypoint: 'sdk-cli', status: 'busy' }]]);
    const lr1 = await ext._acceptChat(c3(L.solo));
    check('pick: a queued prompt going into it (a print-mode run) - refused as running, not as a terminal',
        lr1 === 'refused' && calls.join() === 'ask' && asked[0] === ext._texts.pickRunning({ title: 'only me' }) &&
        logged.includes('pick ' + L.solo.slice(0, 8) + ': running -> refused'), lr1 + ' ' + calls.join() + ' | ' + asked.join(' | '));

    // --- this window's Claude tabs, for the overlay (writeTabs) ---------------
    // the tabs that name one chat each, from home3's chats of projA: 'T' is
    // two chats' (L.a, L.b), longT's label two's (L.long1, L.long2), 'only
    // me' one's, and 'Lonely tab' one's but on two tabs
    process.env.CLAUDE_CONFIG_DIR = home3;
    ext._titleCache.clear();
    const lonely = G(0x2006);
    mkChat(dir3, lonely, user('Lonely tab') + asst('x'), 8 * MIN);
    reset();
    groupsNow = [group, group2];
    tabs.push(claudeTab(L.solo, 'only me'), claudeTab(L.a, 'T'), claudeTab(L.long1, ext._claudeTabLabel(longT)), claudeTab(null, 'Claude Code'),
        claudeTab(lonely, 'Lonely tab'), other);
    tabs2.push(claudeTab(lonely, 'Lonely tab', group2));
    const tabsOf1 = await ext._openTabChats();
    check('open tabs: a label on one tab that one chat gives is that chat; an untitled tab, a label two tabs carry, and one two chats give are none',
        JSON.stringify(tabsOf1) === JSON.stringify([{ sessionId: L.solo, cwd: projA, label: 'only me' }]), JSON.stringify(tabsOf1));
    // as many tabs of a label as chats that give it: those chats, each
    // shared and never front, though a tab of that label is in front; one
    // tab more than the chats, none again
    tabs.push(claudeTab(L.b, 'T'));
    const tabsTwin = await ext._openTabChats();
    const frontWas = ext._tabsIo.front;
    ext._tabsIo.front = 'T';
    await ext._lookTabs();
    const twinFront = JSON.parse(fs.readFileSync(ext._tabsFile(), 'utf8')).tabs.filter(t => t.front).length;
    ext._tabsIo.front = frontWas;
    tabs.push(claudeTab(null, 'T'));
    const tabsThree = await ext._openTabChats();
    tabs.splice(-2);
    const twins = tabsTwin.filter(t => t.label === 'T');
    check('open tabs: two tabs of one label that two chats give are both chats, marked shared and never front; three tabs of two chats are none',
        JSON.stringify(twins.map(t => t.sessionId).sort()) === JSON.stringify([L.a, L.b].sort()) &&
        twins.every(t => t.shared === true && t.cwd === projA) &&
        tabsTwin.length === 3 && !('shared' in tabsTwin.find(t => t.sessionId === L.solo)) && twinFront === 0 &&
        JSON.stringify(tabsThree) === JSON.stringify(tabsOf1), JSON.stringify([tabsTwin, twinFront, tabsThree]));
    const tf = ext._tabsFile();
    fs.rmSync(path.dirname(tf), { recursive: true, force: true });
    ext._tabsIo.last = null;
    const realRename = fs.renameSync;
    const renamed = [];
    fs.renameSync = (a, b) => { renamed.push(path.basename(a) + '>' + path.basename(b)); return realRename(a, b); };
    const tw1 = await ext._lookTabs();
    const tb1 = JSON.parse(fs.readFileSync(tf, 'utf8'));
    check('open tabs: data/open-tabs/<host pid>.json - v, pid, started as reload-pending\'s, the window, the tabs - written whole and moved into place',
        tw1 === 'written' && path.dirname(tf) === path.join(reloadData, 'open-tabs') && path.basename(tf) === process.pid + '.json' &&
        tb1.v === 1 && tb1.answers === 1 && tb1.pid === process.pid && Math.abs(tb1.started - (Date.now() - process.uptime() * 1000)) < 5000 && tb1.window === 'projA' &&
        JSON.stringify(tb1.folders) === JSON.stringify(folders.map(w => w.uri.fsPath)) &&
        JSON.stringify(tb1.tabs) === JSON.stringify(tabsOf1) &&
        JSON.stringify(tb1.labels) === JSON.stringify(['Lonely tab', 'T', 'only me', ext._claudeTabLabel(longT)].sort()) &&
        renamed.join() === process.pid + '.json.tmp>' + process.pid + '.json' && !fs.existsSync(tf + '.tmp'),
        tw1 + ' ' + JSON.stringify(tb1) + ' | ' + renamed.join());
    const tw2 = await ext._lookTabs();
    // the tab's twin closed: its label is one tab's now; listed by id, so a
    // tab moved changes nothing
    tabs2.length = 0;
    const tw3 = await ext._lookTabs();
    const tb3 = JSON.parse(fs.readFileSync(tf, 'utf8'));
    tabs.reverse();
    const tw4 = await ext._lookTabs();
    check('open tabs: written only when what it says changed - a look with nothing new, or a tab moved, writes nothing',
        tw2 === 'same' && tw3 === 'written' && tb3.tabs.map(t => t.sessionId).join() === [L.solo, lonely].join() && tw4 === 'same' && renamed.length === 2,
        [tw2, tw3, tw4, renamed.length].join() + ' ' + JSON.stringify(tb3.tabs));
    fs.unlinkSync(tf);
    const tw5 = await ext._lookTabs();
    const tf5 = fs.existsSync(tf);
    tabs.length = 0;
    tabs.push(claudeTab(null, 'Claude Code'), other);
    const tw6 = await ext._lookTabs();
    const tf6 = fs.existsSync(tf);
    const tw7 = await ext._lookTabs();
    const tb6 = fs.existsSync(tf) ? JSON.parse(fs.readFileSync(tf, 'utf8')) : null;
    check('open tabs: the file gone, it is written again; no tab named while the window has folders, it is kept - tabs [] and the folders',
        tw5 === 'written' && tf5 && tw6 === 'written' && tf6 && tb6 && JSON.stringify(tb6.tabs) === '[]' &&
        JSON.stringify(tb6.folders) === JSON.stringify(folders.map(w => w.uri.fsPath)) && tw7 === 'same', [tw5, tf5, tw6, tf6, tw7].join());
    // no folder and no tab: it goes - and stays gone; a folder again, it is back
    const savedFolders = folders.splice(0);
    const tw7a = await ext._lookTabs();
    const tf7a = fs.existsSync(tf);
    const tw7b = await ext._lookTabs();
    const tf7b = fs.existsSync(tf);
    folders.push(...savedFolders);
    const tw7c = await ext._lookTabs();
    check('open tabs: no folder and no tab, the file goes and stays gone; a folder again, it is written again',
        tw7a === 'removed' && !tf7a && tw7b === 'same' && !tf7b && tw7c === 'written' && fs.existsSync(tf),
        [tw7a, tf7a, tw7b, tf7b, tw7c].join());
    // no folder, a tab label of a chat no entry names: labels alone keep the file
    folders.splice(0);
    tabs.push(claudeTab(null, 'twin label'));
    await ext._lookTabs();
    const tb7d = fs.existsSync(tf) ? JSON.parse(fs.readFileSync(tf, 'utf8')) : null;
    tabs.pop();
    const tw7e = await ext._lookTabs();
    folders.push(...savedFolders);
    await ext._lookTabs();
    check('open tabs: labels alone keep the file while there is no folder and no entry; gone again with the label',
        tb7d && JSON.stringify(tb7d.labels) === '["twin label"]' && JSON.stringify(tb7d.tabs) === '[]' && tw7e === 'removed', JSON.stringify(tb7d) + ' ' + tw7e);
    // a watch panel: listed once its job has ended, under the panel's title;
    // not while the job runs, and not beside the chat's own Claude tab
    // the entry says the job, its state word, title and end (epoch ms), and
    // the provider: a Codex job's is listed too, a failed job's by its state
    const wtEnd = '2026-12-17T01:02:03.1234567Z';
    const wtJob = { id: 'job-wt1', sessionId: lonely, cwd: projA, state: 'running', title: 'Lonely title', endedAt: wtEnd };
    const wtView = { jobId: 'job-wt1', job: wtJob, disposed: false, panel: { title: '▶ #4 Lonely tab' } };
    const wtTabs = async () => { await ext._lookTabs(); return JSON.parse(fs.readFileSync(tf, 'utf8')).tabs; };
    ext._watchViews.set('wtab', wtView);
    const wtp1 = await wtTabs();
    wtJob.state = 'done';
    wtView.panel.title = '✓ #4 Lonely tab';
    const wtp2 = await wtTabs();
    tabs.push(claudeTab(lonely, 'Lonely tab'));
    const wtp3 = await wtTabs();
    tabs.pop();
    wtJob.provider = 'codex';
    const wtp4 = await wtTabs();
    wtJob.provider = 'antigravity';
    const wtp4a = await wtTabs();
    wtJob.provider = 'copilotcli';
    const wtp4c = await wtTabs();
    check('open tabs: a Copilot CLI job\'s watch panel is listed as Copilot CLI\'s, not as a Claude chat',
        JSON.stringify(wtp4c) === JSON.stringify(wtp4).replace('"codex"', '"copilotcli"'), JSON.stringify(wtp4c));
    wtJob.state = 'failed';
    wtJob.provider = 'claude';
    wtJob.title = '';
    delete wtJob.endedAt;
    const wtp5 = await wtTabs();
    wtJob.endedAt = 'not a date';
    const wtp6 = await wtTabs();
    ext._watchViews.delete('wtab');
    const wtMs = Date.parse(wtEnd);
    check('open tabs: an ended job\'s watch panel is listed as its chat\'s tab, by the panel\'s title, with its provider, job, state, title and end in ms - not while it runs, not twice beside the chat\'s own tab; a Codex job\'s too; a failed job\'s state; no end, none said',
        JSON.stringify(wtp1) === '[]' &&
        JSON.stringify(wtp2) === JSON.stringify([{ sessionId: lonely, cwd: projA, label: '✓ #4 Lonely tab', provider: 'claude', job: 'job-wt1', state: 'done', title: 'Lonely title', endedAt: wtMs }]) &&
        JSON.stringify(wtp3) === JSON.stringify([{ sessionId: lonely, cwd: projA, label: 'Lonely tab' }]) &&
        JSON.stringify(wtp4) === JSON.stringify([{ sessionId: lonely, cwd: projA, label: '✓ #4 Lonely tab', provider: 'codex', job: 'job-wt1', state: 'done', title: 'Lonely title', endedAt: wtMs }]) &&
        JSON.stringify(wtp4a) === JSON.stringify(wtp4).replace('"codex"', '"antigravity"') &&
        wtMs === 1797469323123 &&
        JSON.stringify(wtp5) === JSON.stringify([{ sessionId: lonely, cwd: projA, label: '✓ #4 Lonely tab', provider: 'claude', job: 'job-wt1', state: 'failed', title: '' }]) &&
        JSON.stringify(wtp6) === JSON.stringify(wtp5),
        [wtp1, wtp2, wtp3, wtp4, wtp5, wtp6].map(x => JSON.stringify(x)).join(' '));
    // a look past labelBudget: the file as it was, said once - the reads held
    // until both looks are done, since one let go on a timer could land
    // before a slow second look and make it a cache hit in time; at most
    // 10 s, so a look that waited for them fails rather than hangs
    tabs.length = 0;
    tabs.push(claudeTab(L.solo, 'only me'));
    await ext._lookTabs();
    tabs.push(claudeTab(lonely, 'Lonely tab'));
    ext._titleCache.clear();
    let freeReads;
    const readsHeld = new Promise(r => { const t = setTimeout(r, 10000); freeReads = () => { clearTimeout(t); r(); }; });
    ext._readChat = async (c) => { await readsHeld; return realReadChat(c); };
    ext._timing.labelBudget = 30;
    logged.length = 0;
    ext._tabsIo.late = false;
    if (ext._tabsIo.timer) { clearTimeout(ext._tabsIo.timer); ext._tabsIo.timer = null; }
    const tw8 = await ext._lookTabs();
    const soon8 = !!ext._tabsIo.timer;
    if (ext._tabsIo.timer) { clearTimeout(ext._tabsIo.timer); ext._tabsIo.timer = null; }
    const tw9 = await ext._lookTabs();
    const soon9 = !!ext._tabsIo.timer;
    const lateSaid = logged.filter(l => /^open-tabs: /.test(l));
    ext._timing.labelBudget = 0;
    ext._readChat = realReadChat;
    freeReads();
    const tb9 = JSON.parse(fs.readFileSync(tf, 'utf8'));
    check('open tabs: the folders\' chats not all read within labelBudget - the file left as it was, and said once; the first late looks again soon, the next not',
        tw8 === 'late' && tw9 === 'late' && tb9.tabs.map(t => t.sessionId).join() === L.solo && soon8 && !soon9 &&
        lateSaid.join() === 'open-tabs: the folders\' chats not all read in 30 ms - the tabs looked at again later', [tw8, tw9, soon8, soon9].join() + ' | ' + lateSaid.join(' | '));
    // watched: soon after activation, as the tabs change, and gone with the
    // window
    ext._timing.tabsSettle = 0;
    ext._timing.tabsEvery = 0;
    let onTabs = null;
    stub.window.tabGroups.onDidChangeTabs = (fn) => { onTabs = fn; return { dispose() { } }; };
    let onFolders = null;
    stub.workspace.onDidChangeWorkspaceFolders = (fn) => { onFolders = fn; return { dispose() { } }; };
    const ctxT = { subscriptions: [] };
    tabs.length = 0;
    tabs.push(claudeTab(L.solo, 'only me'));
    fs.unlinkSync(tf);
    ext._tabsIo.last = null;
    ext._watchTabs(ctxT);
    for (let i = 0; i < 50 && !fs.existsSync(tf); i++) await tick();
    const wt1 = fs.existsSync(tf) ? JSON.parse(fs.readFileSync(tf, 'utf8')).tabs.length : 0;
    tabs.push(claudeTab(lonely, 'Lonely tab'));
    if (onTabs) { onTabs(); onTabs(); }
    for (let i = 0; i < 50 && JSON.parse(fs.readFileSync(tf, 'utf8')).tabs.length < 2; i++) await tick();
    const wt2 = JSON.parse(fs.readFileSync(tf, 'utf8')).tabs.length;
    // a folder added: looked at again, the file's folders say so
    folders.push({ uri: { fsPath: path.resolve('/work/projC') } });
    if (onFolders) onFolders();
    for (let i = 0; i < 50 && JSON.parse(fs.readFileSync(tf, 'utf8')).folders.length < 2; i++) await tick();
    const wt2f = JSON.parse(fs.readFileSync(tf, 'utf8')).folders.length;
    folders.pop();
    for (const s of ctxT.subscriptions) s.dispose();
    const wt3 = fs.existsSync(tf);
    if (onTabs) onTabs();
    if (onFolders) onFolders();
    await tick();
    await tick();
    delete stub.workspace.onDidChangeWorkspaceFolders;
    check('open tabs: looked at after activation and as the tabs or the folders change; the window gone, its file goes (folders or not), and a change after looks no more',
        typeof onTabs === 'function' && typeof onFolders === 'function' && wt1 === 1 && wt2 === 2 && wt2f === 2 && !wt3 && !fs.existsSync(tf),
        [typeof onTabs, typeof onFolders, wt1, wt2, wt2f, wt3].join());
    // the tab in front (lookFront): front: true once held tabFront in a
    // focused window, gone at once with the focus or the tab; a tab passed
    // through on the way to another never front
    ext._timing.tabFront = 40;
    let onWin = null;
    stub.window.onDidChangeWindowState = (fn) => { onWin = fn; return { dispose() { } }; };
    tabs.length = 0;
    tabs.push(claudeTab(L.solo, 'only me'), claudeTab(lonely, 'Lonely tab'));
    active.tab = tabs[1];
    activeGroup = group;
    stub.window.state.focused = true;
    ext._tabsIo.last = null;
    const ctxF = { subscriptions: [] };
    ext._watchTabs(ctxF);
    const fronts = () => (fs.existsSync(tf) ? JSON.parse(fs.readFileSync(tf, 'utf8')).tabs.filter(t => t.front === true).map(t => t.label).join() : '?');
    for (let i = 0; i < 50 && fronts() !== 'Lonely tab'; i++) await tick();
    const ft1 = fronts();
    stub.window.state.focused = false;
    if (onWin) onWin();
    const ft2 = fronts();
    await tick(); await tick(); await tick();
    const ft3 = fronts();
    stub.window.state.focused = true;
    if (onWin) onWin();
    active.tab = tabs[0];
    if (onTabs) onTabs();
    const ft4 = fronts();
    for (let i = 0; i < 50 && fronts() !== 'only me'; i++) await tick();
    const ft5 = fronts();
    for (const s of ctxF.subscriptions) s.dispose();
    delete stub.window.onDidChangeWindowState;
    active.tab = undefined;
    check('open tabs: the Claude tab in front of a focused window marked front once held tabFront; unfocused it is not at once; one passed through never is',
        typeof onWin === 'function' && ft1 === 'Lonely tab' && ft2 === '' && ft3 === '' && ft4 === '' && ft5 === 'only me', [typeof onWin, ft1, ft2, ft3, ft4, ft5].join(' | '));
    fs.renameSync = realRename;
    delete stub.window.tabGroups.onDidChangeTabs;
    // the activations below look at no tabs: the tabs here are the tests'
    ext._timing.tabsSettle = 3600000;
    reset();
    fs.unlinkSync(path.join(dir3, lonely + '.jsonl'));
    ext._titleCache.clear();

    // --- VS Code tasks: each one that ends leaves a file for the overlay -------
    {
        const tdir = ext._taskAlertDir();
        const clean = () => fs.rmSync(tdir, { recursive: true, force: true });
        const files = () => (fs.existsSync(tdir) ? fs.readdirSync(tdir).filter(n => n.endsWith('.json')).sort() : []);
        const body = (n) => JSON.parse(fs.readFileSync(path.join(tdir, n), 'utf8'));
        const tl = {};
        const on = (k) => (fn) => { tl[k] = fn; return { dispose() { } }; };
        stub.tasks = { onDidStartTask: on('start'), onDidStartTaskProcess: on('procStart'), onDidEndTaskProcess: on('procEnd'), onDidEndTask: on('end') };
        const ctxK = { subscriptions: [] };
        ext._watchTasks(ctxK);
        const realNow = Date.now;
        const platformWas = ext._overlayIo.platform;
        ext._overlayIo.platform = () => 'win32';
        let clock = 1765987066000;
        const X = (name, extra) => ({ task: Object.assign({ name, isBackground: false, scope: { name: 'Chat-Session-Agent-Mk5' } }, extra) });
        // a task that runs ms and ends with exitCode (undefined: stopped)
        const runTask = (x, ms, exitCode, withStart = true) => {
            if (withStart) { tl.start({ execution: x }); tl.procStart({ execution: x }); }
            clock += ms;
            tl.procEnd({ execution: x, exitCode });
            tl.end({ execution: x });
        };
        clean();
        Date.now = () => clock;
        let k1, k2, k3, k4, k5, k6, k7, k8;
        try {
            runTask(X('$(beaker) Package'), 134000, 0);
            k1 = files().map(n => [n, body(n)]);
            clean();
            runTask(X('Stopped'), 5000, undefined);
            k2 = files();
            runTask(X('Break'), 5000, -1073741510);
            runTask(X('Break2'), 5000, 3221225786);
            k3 = files();
            runTask(X('Watch', { isBackground: true }), 90000, 0);
            k4 = files();
            logged.length = 0;
            tl.procEnd({ execution: X('Old'), exitCode: 0 });
            k5 = [files(), logged.filter(l => /^task alerts: /.test(l))];
            // Try has no process of its own: the alert says Try, from its start
            const tryX = X('Try'), buildX = X('Try build');
            tl.start({ execution: tryX });
            clock += 5000;
            tl.start({ execution: buildX });
            tl.procStart({ execution: buildX });
            clock += 120000;
            tl.procEnd({ execution: buildX, exitCode: 1 });
            const mid = ext._taskRuns.size;
            tl.end({ execution: buildX });
            tl.end({ execution: tryX });
            k6 = [files().map(n => body(n)), mid, ext._taskRuns.size];
            // a failing task says its exit code and its time
            clean();
            const T1 = X('Failing');
            runTask(T1, 41000, 2);
            k7 = files().map(n => body(n));
            // "Dev" (dependsOn two background watchers) is open for hours: an
            // unrelated Lint ending in it is Lint, with Lint's own time
            clean();
            const devX = X('Dev'), w1 = X('Watch 1', { isBackground: true }), w2 = X('Watch 2', { isBackground: true });
            tl.start({ execution: devX });
            for (const w of [w1, w2]) { clock += 1000; tl.start({ execution: w }); tl.procStart({ execution: w }); }
            clock += 7200000;
            runTask(X('Lint'), 3000, 0);
            runTask(X('Slow lint'), 41000, 1);
            k8 = files().map(n => body(n));
            for (const x of [w2, w1, devX]) tl.end({ execution: x });
        } finally { Date.now = realNow; }
        const b1 = k1[0] && k1[0][1];
        check('tasks: an ended process task leaves one file with name, folder, exit code, seconds (the codicon is stripped)',
            k1.length === 1 && /^\d{13}-\d+-\d+\.json$/.test(k1[0][0]) && b1.v === 1 && b1.kind === 'task' && b1.name === 'Package' &&
            b1.folder === 'Chat-Session-Agent-Mk5' && b1.exitCode === 0 && b1.seconds === 134 && b1.endedAt - b1.startedAt === 134000 && b1.pid === process.pid && ext._taskRuns.size === 0,
            JSON.stringify(k1));
        check('tasks: a stopped task (no exit code) writes nothing', k2.length === 0, JSON.stringify(k2));
        check('tasks: Ctrl+C\'s exit code writes nothing, signed or unsigned', k3.length === 0, JSON.stringify(k3));
        check('tasks: a background task writes nothing', k4.length === 0, JSON.stringify(k4));
        check('tasks: an end with no start seen writes nothing, and says so',
            k5[0].length === 0 && k5[1].join() === "task alerts: 'Old' ended, its start not seen - no alert", JSON.stringify(k5));
        check('tasks: the process of a running composite alerts as the composite (Try, its start)',
            k6[0].length === 1 && k6[0][0].name === 'Try' && k6[0][0].exitCode === 1 && k6[0][0].seconds === 125 && k6[1] === 1 && k6[2] === 0, JSON.stringify(k6));
        check('tasks: a failing task carries its exit code and run time', k7.length === 1 && k7[0].exitCode === 2 && k7[0].seconds === 41 && k7[0].name === 'Failing', JSON.stringify(k7));
        check('tasks: a long-open composite over background watchers does not rename an unrelated task or lend it its run time',
            k8.length === 2 && k8[0].name === 'Lint' && k8[0].seconds === 3 && k8[1].name === 'Slow lint' && k8[1].seconds === 41, JSON.stringify(k8));
        // a file over 30 min old, json or tmp, goes at the next write; a fresh one stays
        clean();
        fs.mkdirSync(tdir, { recursive: true });
        const old = new Date(Date.now() - 31 * 60000);
        for (const n of ['0000000000001-1-1.json', '0000000000001-1-2.json.tmp']) { fs.writeFileSync(path.join(tdir, n), '{}'); fs.utimesSync(path.join(tdir, n), old, old); }
        fs.writeFileSync(path.join(tdir, '9999999999999-1-1.json'), '{}');
        ext._writeTaskAlert({ name: 'N', folder: 'F', exitCode: 0, startedAt: Date.now() - 40000, endedAt: Date.now() });
        const left = fs.readdirSync(tdir).sort();
        check('tasks: a file over 30 min old is pruned on the next write, a fresh one stays',
            left.length === 2 && left.includes('9999999999999-1-1.json') && left.some(n => n !== '9999999999999-1-1.json' && /^\d{13}-\d+-\d+\.json$/.test(n)), left.join());
        clean();
        // no chatq install here: nothing is written, no folder made, said once
        const realDir = ext._reloadIo.dir, realFolder = cfgVals['chatManager.folder'];
        const noTool = path.join(dir, 'ext-no-tool');
        fs.rmSync(noTool, { recursive: true, force: true });
        ext._reloadIo.dir = null;
        cfgVals['chatManager.folder'] = noTool;
        logged.length = 0;
        try {
            ext._writeTaskAlert({ name: 'N', folder: 'F', exitCode: 0, startedAt: 0, endedAt: 5000 });
            ext._writeTaskAlert({ name: 'N', folder: 'F', exitCode: 0, startedAt: 0, endedAt: 5000 });
        } finally { ext._reloadIo.dir = realDir; if (realFolder === undefined) delete cfgVals['chatManager.folder']; else cfgVals['chatManager.folder'] = realFolder; }
        check('tasks: no data folder - nothing written, no folder made',
            !fs.existsSync(noTool) && logged.filter(l => l === 'task alerts: no data folder - no alert').length === 1, logged.join(' | '));
        // off Windows the overlay's alert route is not there
        ext._overlayIo.platform = () => 'linux';
        try { ext._writeTaskAlert({ name: 'N', folder: 'F', exitCode: 0, startedAt: 0, endedAt: 5000 }); } finally { ext._overlayIo.platform = () => 'win32'; }
        check('tasks: off Windows nothing is written', files().length === 0, files().join());
        // a host with no tasks API, or one without the end event, is passed by
        let thrown = '';
        const noTasks = { subscriptions: [] };
        delete stub.tasks;
        try { ext._watchTasks(noTasks); stub.tasks = {}; ext._watchTasks(noTasks); } catch (e) { thrown = String(e && e.message); }
        check('tasks: activate with no vscode.tasks does not throw, and subscribes nothing', thrown === '' && noTasks.subscriptions.length === 0, thrown);
        delete stub.tasks;
        ext._overlayIo.platform = platformWas;
        ext._taskRuns.clear(); ext._taskEnds().length = 0;
        fs.rmSync(ext._tasksFile(), { force: true });
        clean();
    }

    // --- a queue of VS Code tasks ----------------------------------------------
    {
        const tl = {}, ran = [], warns = [], bars = [], cmdsQ = {}, guards = [];
        const on = (k) => (fn) => { tl[k] = fn; return { dispose() { } }; };
        const tick = () => new Promise(r => setImmediate(r));
        const PS = (name, args, extra) => Object.assign({ name, source: 'Workspace', isBackground: false, scope: { name: 'F' },
            execution: { process: 'powershell', args } }, extra);
        const T = {
            pack: PS('$(package) Package', ['-NoProfile', '-Command', '& a.ps1']), inst: PS('$(beaker) Install', ['-Command', '& b.ps1']),
            pub: PS('$(cloud-upload) Publish', ['-Command', '& c.ps1']), file: PS('Filed', ['-NoProfile', '-File', 'd.ps1']),
            reload: PS('$(refresh) Reload window', ['-Command', "'x' # ${command:workbench.action.reloadWindow}"]),
            comp: PS('Comp', [], { execution: undefined }), bg: PS('Watch', ['-Command', 'x'], { isBackground: true }), npm: PS('npm: x', ['-Command', 'x'], { source: 'npm' })
        };
        const was = { qp: stub.window.createQuickPick, sb: stub.window.createStatusBarItem, warn: stub.window.showWarningMessage, reg: stub.commands.registerCommand,
            guard: ext._safe._guardReload, start: ext._timing.taskStart, platform: ext._overlayIo.platform };
        let qp = null, fail = '', answer = null;
        const execs = new Map();   // as the real host: one execution a task, until its end
        const execOf = (t) => { if (!execs.has(t)) execs.set(t, { task: t }); return execs.get(t); };
        stub.tasks = { onDidStartTask: on('start'), onDidStartTaskProcess: on('procStart'), onDidEndTaskProcess: on('procEnd'), onDidEndTask: on('end'),
            fetchTasks: async () => Object.values(T),
            executeTask: async (t) => { if (fail) throw new Error(fail); ran.push(ext._taskName(t)); return execOf(t); } };
        stub.window.createQuickPick = () => {
            const q = { items: [], selectedItems: [], activeItems: [], open: false, show() { q.open = true; }, hide() { if (q.open) { q.open = false; q.hid(); } }, dispose() { },
                onDidAccept(f) { q.acc = f; }, onDidHide(f) { q.hid = f; } };
            return qp = q;
        };
        stub.window.createStatusBarItem = (al, pr) => { const it = { shown: false, show() { it.shown = true; }, hide() { it.shown = false; }, dispose() { } }; bars.push(it); return it; };
        stub.window.showWarningMessage = (m, ...b) => { warns.push(m); return new Promise(r => { answer = b.length ? r : null; if (!b.length) r(); }); };
        stub.commands.registerCommand = (id, fn) => { cmdsQ[id] = fn; return { dispose() { } }; };
        ext._safe._guardReload = async (...a) => { guards.push(a.concat(ext._taskQueueBusy())); return 'asked'; };
        ext._overlayIo.platform = () => 'linux';   // the alerts' files are not this test's
        ext._timing.taskStart = 30;
        ext._taskRuns.clear();
        const evWas = [stub.window.onDidChangeActiveTerminal, stub.window.onDidChangeWindowState];
        stub.window.onDidChangeActiveTerminal = on('term'); stub.window.onDidChangeWindowState = on('state');
        const ctxQ = { subscriptions: [] };
        ext._watchTasks(ctxQ);
        [stub.window.onDidChangeActiveTerminal, stub.window.onDidChangeWindowState] = evWas;
        const begin = (t) => { tl.start({ execution: execOf(t) }); tl.procStart({ execution: execOf(t) }); };
        const end = async (t, exitCode) => { const x = execOf(t); tl.procEnd({ execution: x, exitCode }); execs.delete(t); tl.end({ execution: x }); await tick(); };
        const open = async () => { await cmdsQ['chatManager.queueTask'](); return qp; };
        const pick = async (label, q = qp) => { q.selectedItems = [q.items.find(i => i.label === label) || q.items.find(i => i.label.includes(label))]; q.acc(); await tick(); };
        const bar = () => { const b = ext._taskItem(); return b && b.shown ? b.text : ''; };
        const labels = () => qp.items.map(i => i.label);
        const fresh = async () => {
            if (ext._taskQueueBusy()) { await open(); if (qp.items.some(i => /Clear the queue/.test(i.label))) await pick('Clear the queue'); }
            ext._taskEnds().length = 0;
            // every task ended, the one the queue started last too
            for (const x of [...execs.values()]) { execs.delete(x.task); tl.end({ execution: x }); }
            if (qp && qp.open) qp.hide();
            ran.length = warns.length = guards.length = 0; answer = null; fail = '';
        };
        try {
            check('task queue: the command is registered by watchTasks, and in the palette', typeof cmdsQ['chatManager.queueTask'] === 'function' &&
                require(path.join(__dirname, '..', 'extension', 'package.json')).contributes.commands.some(c => c.command === 'chatManager.queueTask' && c.title === 'Queue a task...' && c.category === 'Chat Manager'), Object.keys(cmdsQ).join());
            // Package from its button, then Install, Reload window, Publish picked
            begin(T.pack);
            const s0 = bar();
            await open();
            const l0 = labels().join(), p0 = qp.placeholder;
            check('task queue: listed are the workspace\'s own tasks that run a command and end - no composite, background or npm one',
                l0 === [T.pack, T.inst, T.pub, T.file, T.reload].map(t => t.name).join() && p0 === 'Starts after Package' && s0 === '$(list-ordered) Queue a task', l0 + ' / ' + p0 + ' / ' + s0);
            await pick(T.inst.name); await pick(T.reload.name); await pick(T.pub.name); await pick(T.reload.name);
            const s1 = bar(), r1 = ran.join(), openStill = qp.open;
            check('task queue: picks queue up and the list stays open; Reload window stays last, and once',
                s1 === '$(list-ordered) Then Install, Publish, Reload window' && r1 === '' && openStill, s1 + ' / ' + r1);
            await end(T.pack, 0);
            const r2 = ran.join();
            begin(T.inst); await end(T.inst, 0);
            const r3 = ran.join();
            begin(T.pub);
            const g3 = guards.length;
            await end(T.pub, 0);
            check('task queue: each starts at the good end of the one before; Reload window goes through the guard, once, with nothing queued by then, and never as a task',
                r2 === 'Install' && r3 === 'Install,Publish' && ran.join() === r3 && g3 === 0 && JSON.stringify(guards) === '[[true,null,false]]' && bar() === '', [r2, r3, ran.join(), JSON.stringify(guards), bar()].join(' / '));
            // a bad end, each kind
            const bad = [];
            for (const [code, word] of [[1, 'Package failed, exit 1'], [undefined, 'Package was stopped'], [-1073741510, 'Package was stopped'], [3221225786, 'Package was stopped']]) {
                await fresh(); begin(T.pack); await open(); await pick(T.inst.name); await pick(T.pub.name); await end(T.pack, code);
                if (ran.length || warns.join() !== word + '. Not run: Install, Publish.' || qp.open || ext._taskQueueBusy()) bad.push(code + ': ' + ran.join() + ' ' + warns.join());
            }
            check('task queue: a failed or stopped task empties it, closes the list, starts nothing and names what did not run', bad.length === 0, bad.join(' | '));
            // the list open with nothing queued when Package ends badly: a late pick starts nothing
            const late = [];
            for (const [t, code] of [[T.pack, 1], [T.file, 0]]) {
                await fresh(); begin(t); const q = await open(); await end(t, code); await pick(T.pub.name, q);
                if (q.open || ran.length || ext._taskQueueBusy()) late.push(code + ': ' + ran.join());
            }
            check('task queue: the list closes at a bad or unsure end with nothing queued too, and a late pick from it starts nothing', late.length === 0, late.join(' | '));
            // powershell -File gives 0 on Ctrl+C: held
            await fresh(); begin(T.file); await open(); await pick(T.pub.name); await end(T.file, 0);
            const h1 = [ran.join(), bar(), warns.length, /^Filed ended, but PowerShell/.test(warns[0])];
            await open(); await pick(T.inst.name);
            const h2 = ran.join();
            answer('Go on'); await tick();
            check('task queue: a -File PowerShell task\'s 0 holds the queue and asks; a pick meanwhile starts nothing, Go on does',
                h1.join() === ',$(question) Filed ended - go on?,1,true' && h2 === '' && ran.join() === 'Publish', JSON.stringify(h1) + ' / ' + h2 + ' / ' + ran.join());
            await fresh(); begin(T.file); await open(); await pick(T.pub.name); await end(T.file, 0);
            const firstAsk = answer;
            begin(T.file); await end(T.file, 0);
            firstAsk('Go on'); await tick();
            const h3 = ran.join();
            answer(undefined); await tick();
            const h4 = bar();
            await open(); await pick('Go on');
            check('task queue: an older notice\'s answer is ignored, one dismissed leaves the queue held, and the list has Go on',
                h3 === '' && /go on\?$/.test(h4) && ran.join() === 'Publish', h3 + ' / ' + h4 + ' / ' + ran.join());
            await fresh(); begin(T.file); await open(); await pick(T.pub.name); await end(T.file, 0); answer('Clear the queue'); await tick();
            check('task queue: Clear in the notice empties it', !ext._taskQueueBusy() && ran.length === 0 && bar() === '');
            const X = (process, ...args) => ext._stopReadsWell({ execution: { process, args } });
            check('task queue: whose 0 is no proof - powershell or pwsh, by any path, not run with -Command',
                X('powershell', '-File', 'a') && X('C:\\W\\PowerShell.exe', '-NoProfile', '-f', 'a') && X('/usr/bin/pwsh', 'a.ps1') && !X('powershell', '-NoProfile', '-Command', 'a') && !X('pwsh', '-c', 'a') &&
                X('powershell', '-ExecutionPolicy', 'Bypass', '-File', 'a.ps1', '-c', 'Release') && X('pwsh', 'a.ps1', '-c', 'x') && !X('powershell', '-Command', '& a.ps1', '-f') &&
                !X('node', 'a') && !X('cmd', '/c', 'powershell') && !ext._stopReadsWell({ execution: { commandLine: 'x' } }) && !ext._stopReadsWell({}));
            // never launched, three ways
            await fresh(); begin(T.pack); await open(); await pick(T.inst.name); await pick(T.pub.name); fail = 'no such task'; await end(T.pack, 0);
            const n1 = [ran.join(), warns.join(), ext._taskQueueBusy()].join('|');
            await fresh(); begin(T.pack); await open(); await pick(T.inst.name); await pick(T.pub.name); await end(T.pack, 0);
            tl.end({ execution: execOf(T.inst) }); await tick();
            const n2 = [ran.join(), warns.join(), ext._taskQueueBusy()].join('|');
            await fresh(); begin(T.pack); await open(); await pick(T.inst.name); await pick(T.pub.name); await end(T.pack, 0);
            await new Promise(r => setTimeout(r, 80));
            const n3 = [ran.join(), warns.join(), ext._taskQueueBusy()].join('|');
            begin(T.inst); await end(T.inst, 0);
            check('task queue: a start refused, an end with no process end, or no start seen in time stops it; the same execution\'s later run releases nothing',
                n1 === '|Install did not start: no such task. Not run: Publish.|false' && n2 === 'Install|Install was stopped. Not run: Publish.|false' &&
                n3 === 'Install|Install did not start. Not run: Publish.|false' && ran.join() === 'Install', [n1, n2, n3, ran.join()].join(' / '));
            // a task that asks for an input: no start is due until the question is answered
            const ask = PS('Asks', ['-Command', '& e.ps1 ${input:which}']);
            T.ask = ask;
            await fresh(); begin(T.pack); await open(); await pick(ask.name); await pick(T.pub.name); await end(T.pack, 0);
            await new Promise(r => setTimeout(r, 80));
            const i1 = [ran.join(), warns.join(), ext._taskQueueBusy()].join('|');
            begin(ask); await end(ask, 0);
            const i2 = ran.join();
            await fresh(); begin(T.pack); await open(); await pick(ask.name); await pick(T.pub.name); await end(T.pack, 0);
            tl.end({ execution: execOf(ask) }); await tick();
            const i3 = [ran.join(), warns.join(), ext._taskQueueBusy()].join('|');
            delete T.ask;
            check('task queue: a task that asks for an input is waited for past the start time; answered, the next follows, dismissed, the queue ends',
                i1 === 'Asks||true' && i2 === 'Asks,Publish' && i3 === 'Asks|Asks was stopped. Not run: Publish.|false', [i1, i2, i3].join(' / '));
            // another task beside it: waited for, and its failure stops the queue
            await fresh(); begin(T.inst); await open(); await pick(T.pub.name); begin(T.pack); await end(T.inst, 0);
            const o1 = ran.join();
            await end(T.pack, 1);
            const o2 = ran.join() + ext._taskQueueBusy();
            await fresh(); begin(T.bg); begin(T.pack); await open(); await pick(T.pub.name); await end(T.bg, 1); await end(T.pack, 0);
            check('task queue: every foreground task is waited for and its failure stops the queue; a background one does neither',
                o1 === '' && o2 === 'false' && ran.join() === 'Publish', [o1, o2, ran.join()].join(' / '));
            // nothing running: the first pick starts at once, the second waits; taken out, cleared
            await fresh(); await open();
            const f0 = qp.placeholder;
            await pick(T.pack.name); await pick(T.inst.name); await pick(T.pub.name); await pick(T.inst.name);
            const f1 = ran.join(), f2 = bar();
            await pick('3. Install');
            const f3 = bar();
            await pick('1. Install');
            const f4 = bar();
            await pick('Clear the queue');
            begin(T.pack); await end(T.pack, 0);
            check('task queue: idle, the first pick starts at once; an entry is taken out by its number, a double too; Clear leaves the running task alone',
                f0 === 'Nothing is running: the first pick starts now' && f1 === 'Package' && f2 === '$(list-ordered) Then Install, Publish, Install' && f3 === '$(list-ordered) Then Install, Publish' &&
                f4 === '$(list-ordered) Then Publish' && ran.join() === 'Package' && bar() === '', [f0, f1, f2, f3, f4, ran.join(), bar()].join(' / '));
            // the list open while an entry is being started: its numbers are the queue's as it now is
            await fresh(); begin(T.pack); await open(); await pick(T.inst.name); await pick(T.pub.name);
            let letGo = null;
            const exec0 = stub.tasks.executeTask;
            stub.tasks.executeTask = (t) => new Promise(r => { letGo = () => r(exec0(t)); });
            await end(T.pack, 0);
            const g1 = labels().filter(l => /^\d/.test(l)).join();
            await pick('1. Publish');
            stub.tasks.executeTask = exec0; letGo(); await tick();
            begin(T.inst); await end(T.inst, 0);
            check('task queue: an entry taken out while the one before it is being started does not run', g1 === '1. Publish' && ran.join() === 'Install', g1 + ' / ' + ran.join());
            // the overlay's file, data/tasks/<host pid>.json
            const tf = ext._tasksFile();
            const read = () => (fs.existsSync(tf) ? JSON.parse(fs.readFileSync(tf, 'utf8')) : null);
            const names = (l) => l.map(x => x.name).join();
            const seen = () => { const j = read(); return j ? names(j.running) + ' | ' + names(j.queued) + ' | ' + j.held.join() + j.ended.map(x => ' | ' + x.name + ' ' + x.exitCode).join('') : 'none'; };
            await fresh();
            const w0 = fs.existsSync(tf);
            begin(T.pack);
            check('tasks file: nothing is written off Windows', !w0 && !fs.existsSync(tf));
            await end(T.pack, 0);
            ext._overlayIo.platform = () => 'win32';
            T.pack.scope = { name: 'F', uri: { fsPath: 'C:\\ws\\F' } };
            begin(T.bg);
            const v0 = seen();
            begin(T.pack);
            const j1 = read(), v1 = seen();
            await open(); await pick(T.inst.name); await pick(T.pub.name); await pick(T.inst.name);
            const j2 = read(), v2 = seen();
            await pick('3. Install');
            const j3 = read();
            check('tasks file: a running task is in it with its name, start and folder, and no command line; a background one is not',
                v0 === 'none' && v1 === 'Package |  | ' && j1.v === 1 && j1.pid === process.pid && j1.started > 0 && j1.running[0].cwd === 'C:\\ws\\F' && j1.running[0].folder === 'F' &&
                Math.abs(Date.now() - j1.running[0].start) < 60000 && !/-Command|ps1/.test(fs.readFileSync(tf, 'utf8')) && !fs.existsSync(tf + '.tmp'), [v0, v1, JSON.stringify(j1)].join(' / '));
            check('tasks file: what is queued, in its order, one task queued twice under two ids; taken out, that one goes and the rest keep theirs',
                v2 === 'Package | Install,Publish,Install | ' && new Set([...j2.running, ...j2.queued].map(x => x.id)).size === 4 &&
                j3.queued.map(x => x.id).join() === j2.queued.slice(0, 2).map(x => x.id).join(), v2 + ' / ' + JSON.stringify(j3));
            await end(T.pack, 0);
            const v4 = seen(), j4 = read();
            begin(T.inst);
            const v5 = seen();
            await end(T.inst, 1);
            const v6 = seen();
            check('tasks file: the entry being started is still queued, under its id, until it runs; a bad end leaves what still runs, the background one not in it, and how it ended',
                v4 === ' | Install,Publish | ' && j4.queued[0].id === j3.queued[0].id && v5 === 'Install | Publish | ' && v6 === ' |  |  | Install 1', [v4, v5, v6].join(' / '));
            await fresh(); begin(T.file); await open(); await pick(T.pub.name); await end(T.file, 0);
            const v7 = seen();
            answer('Go on'); await tick();
            const v8 = seen();
            begin(T.pub); await end(T.pub, 0);
            check('tasks file: a held queue names what it is held by, and Go on clears it; nothing left, the file goes', v7 === ' | Publish | Filed' && v8 === ' | Publish | ' && seen() === 'none', [v7, v8, seen()].join(' / '));
            // how a task ended, till it is read
            {
                const was = { t: stub.window.activeTerminal, s: stub.window.state, r: ext._timing.taskRead };
                const pid = new Map([[T.pack, 41], [T.inst, 42], [T.comp, 43]]);
                const run = async (t, code, ms = 5000) => {
                    const x = execOf(t);
                    tl.start({ execution: x }); tl.procStart({ execution: x, processId: pid.get(t) });
                    ext._taskRuns.get(x).start -= ms;
                    await end(t, code);
                };
                const wait = () => new Promise(r => setTimeout(r, 60));
                const front = (p, focused = true) => { stub.window.activeTerminal = p && { name: 'x', processId: Promise.resolve(p) }; stub.window.state = { focused }; };
                try {
                    ext._timing.taskRead = 5; front(0);
                    await fresh();
                    await run(T.pack, 0); const k1 = seen(), k1j = read().ended[0];
                    ext._taskEnds()[0].end -= 2000;   // or Install is its chain's next step
                    await run(T.inst, 0, 0); const k2 = seen();
                    await run(T.inst, 3, 0); const k3 = seen();
                    await wait(); const k4 = seen();
                    check('tasks file: one that ended stays with its exit code, times and folder; one that ended well in under 2 s does not, one that failed does',
                        k1 === ' |  |  | Package 0' && k1j.end - k1j.start >= 5000 && k1j.cwd === 'C:\\ws\\F' && !('pid' in k1j) && k2 === k1 && k3 === ' |  |  | Package 0 | Install 3' && k4 === k3, [k1, JSON.stringify(k1j), k2, k3, k4].join(' / '));
                    // its terminal in front: a passed one is read, once the
                    // window has the focus; a failed one never so
                    front(41, false); tl.term(); await wait(); const f1 = seen();
                    front(41); tl.state(); await wait(); const f2 = seen();
                    front(42); tl.term(); await wait(); const f3 = seen();
                    await run(T.pack, 0); front(41); tl.term(); front(9); tl.term(); await wait(); const f4 = seen();
                    check('tasks file: one that ended well is read by its terminal in front of a focused window, not by one passed through; a failed one is not',
                        f1 === k3 && f2 === ' |  |  | Install 3' && f3 === f2 && f4 === ' |  |  | Install 3 | Package 0', [f1, f2, f3, f4].join(' / '));
                    // run again; a chain's next step; one the queue goes on from
                    begin(T.inst); const g1 = seen();
                    await end(T.inst, 1); const g2 = seen();
                    ext._taskEnds().find(x => x.name === 'Install').exitCode = 0; begin(T.pub); const g3 = seen();
                    await end(T.pub, undefined);
                    await fresh(); begin(T.pack); ext._taskRuns.get(execOf(T.pack)).start -= 5000; await open(); await pick(T.inst.name); await end(T.pack, 0); const g4 = seen();
                    check('tasks file: run again it is a running one; ended well just before another starts, or with one queued behind it, it is not kept',
                        g1 === 'Install |  | ' && g2 === ' |  |  | Install 1' && g3 === 'Publish |  | ' && g4 === ' | Install | ', [g1, g2, g3, g4].join(' / '));
                } finally { stub.window.activeTerminal = was.t; stub.window.state = was.s; ext._timing.taskRead = was.r; }
            }
            // what the panel asks: data/task-request
            {
                const stopWas = ext._timing.taskStop, termWas = stub.window.terminals;
                ext._timing.taskStop = 40;
                const rf = ext._taskRequestFile();
                let sent = [], ended = [], asked = 0;
                const term = (name, pid) => ({ name, processId: pid, sendText: (t, nl) => sent.push([name, t, nl]), show: () => sent.push([name, 'shown']) });
                const never = { name: 'Never started', processId: new Promise(() => { }), sendText() { sent.push(['never']); }, show() { } };
                stub.window.terminals = [never, term('Package', Promise.resolve(4)), term('zsh', Promise.resolve(41)), term('Install', 42)];
                const beginP = (t, pid) => { const x = execOf(t); x.terminate = () => ended.push(ext._taskName(t)); tl.start({ execution: x }); tl.procStart({ execution: x, processId: pid }); };
                const put = (act, task, o) => fs.writeFileSync(rf, JSON.stringify(Object.assign({ v: 1, id: 'rq' + (++asked), at: new Date().toISOString(), pid: process.pid, act, task }, o)));
                const ask3 = async (...a) => { put(...a); return ext._onTaskRequest(); };
                const wait = (ms) => new Promise(r => setTimeout(r, ms));
                const clear3 = async () => { await fresh(); sent = []; ended = []; fs.rmSync(ext._taskAlertDir(), { recursive: true, force: true }); };
                const alerts = () => (fs.existsSync(ext._taskAlertDir()) ? fs.readdirSync(ext._taskAlertDir()).length : 0);
                try {
                    // whose it is, how old, and once
                    await clear3(); beginP(T.pack, 41);
                    const id = read().running[0].id;
                    const a1 = [await ask3('stop', id, { pid: process.pid + 1 }), await ask3('stop', id, { at: new Date(Date.now() - 11000).toISOString() }), await ask3('stop', id, { at: '' }), await ask3('stop', 9999), await ask3('nonsense', id)];
                    const a2 = JSON.stringify(sent) + JSON.stringify(ended) + !!read().running[0].stopping;
                    put('show', id);
                    const a3 = [await ext._onTaskRequest(), await ext._onTaskRequest()];
                    check('task request: another window\'s, one over 10 s old or with no time, one for a task gone and an act not known do nothing; one is answered once',
                        a1.join() === 'none,late,late,gone,gone' && a2 === '[][]false' && a3.join() === 'done,none' && JSON.stringify(sent) === '[["zsh","shown"]]', [a1, a2, a3, JSON.stringify(sent)].join(' / '));
                    // the list, asked for from a task's row, and from a chat's by
                    // its window and folder
                    {
                        const foldersWas = stub.workspace.workspaceFolders, nameWas = stub.workspace.name;
                        const at = p => ({ name: path.basename(p), uri: { fsPath: p } });
                        const here = path.join(path.sep, 'w', 'Web'), two = path.join(path.sep, 'w', 'Api');
                        const ask4 = async (o, p) => {
                            if (qp && qp.open) qp.hide();
                            qp = null;
                            put('queue', undefined, Object.assign({ pid: p }, o));
                            return await ext._onTaskRequest() + (qp && qp.open ? ' ' + qp.items.length : '');
                        };
                        try {
                            await clear3();
                            stub.workspace.name = undefined; stub.workspace.workspaceFolders = [at(here), at(two)];
                            const w = { window: 'Web', cwd: here };
                            const q1 = [await ask4({}, process.pid), await ask4({ cwd: here.toUpperCase(), window: 'Web' }), await ask4({ cwd: two, window: 'Web' })];
                            const q2 = [await ask4({}, process.pid + 1), await ask4(w, process.pid + 1), await ask4({ cwd: here, window: 'Other' }), await ask4({ cwd: path.join(here, 'sub'), window: 'Web' }),
                                await ask4({ window: 'Web' }), await ask4({ cwd: '', window: 'Web' }), await ask4(Object.assign({ at: new Date(Date.now() - 11000).toISOString() }, w)), await ask4(Object.assign({ act: 'stop' }, w))];
                            check('task request: queue opens the list in the window its pid names, or in the one on that folder by that name; no other window\'s, no late one, and no other act by folder',
                                q1.join() === 'done 5,done 5,done 5' && q2.join() === 'none,none,none,none,none,none,late,none' && !ran.length, q1.concat(q2).join(' / '));
                        } finally { stub.workspace.workspaceFolders = foldersWas; stub.workspace.name = nameWas; }
                    }
                    // one that ended: read, and shown
                    await clear3(); beginP(T.pack, 41); await end(T.pack, 2); beginP(T.inst, 42); await end(T.inst, 3);
                    const r0 = seen(), rid = read().ended.map(x => x.id);
                    const r1 = await ask3('stop', rid[0]), r2 = seen();
                    const r3 = await ask3('read', rid[0]), r4 = seen();
                    const r5 = await ask3('show', rid[1]), r6 = seen(), r7 = await ask3('read', rid[1]);
                    check('task request: read takes one that ended off, show brings its terminal and does so too; stop leaves it',
                        r0 === ' |  |  | Package 2 | Install 3' && r2 === r0 && r3 === 'done' && r4 === ' |  |  | Install 3' && r5 === 'done' && r6 === 'none' && r7 === 'gone' &&
                        JSON.stringify(sent) === '[["Install","shown"]]', [r0, r1, r2, r3, r4, r5, r6, r7, JSON.stringify(sent)].join(' / '));
                    // a shell task ends with 1 on Ctrl+C: stopped, not failed
                    await clear3(); beginP(T.pack, 41); await open(); await pick(T.inst.name);
                    const b1 = await ask3('stop', read().running[0].id);
                    const b2 = JSON.stringify(sent), b3 = read().running[0].stopping;
                    await ask3('stop', read().running[0].id);
                    await end(T.pack, 1); await wait(80);
                    check('task request: stop is one Ctrl+C in the terminal with the task\'s own process, not the one with its name; ended by it with any code it was stopped - no alert, the queue dropped and named, no Terminate',
                        b1 === 'done' && b2 === '[["zsh","\\u0003",false]]' && b3 === true && sent.length === 1 && !ended.length && !alerts() && !ran.length &&
                        warns.join() === 'Package was stopped. Not run: Install.' && seen() === 'none', [b1, b2, b3, ended, alerts(), warns.join(), seen()].join(' / '));
                    // the next run of the same task is no stopped one
                    beginP(T.pack, 41); await end(T.pack, 1);
                    check('task request: the same task run again and failing does alert', alerts() === 1, String(alerts()));
                    // one with 0, where that would hold the queue
                    await clear3(); beginP(T.file, 41); await open(); await pick(T.pub.name);
                    await ask3('stop', read().running[0].id); await end(T.file, 0);
                    check('task request: a -File task stopped from the panel drops the queue and does not ask', !ext._taskQueueBusy() && warns.join() === 'Filed was stopped. Not run: Publish.' && !alerts(), warns.join());
                    // Ctrl+C ignored; and no terminal to send it to
                    await clear3(); beginP(T.pack, 41); await ask3('stop', read().running[0].id);
                    const c1 = ended.join(); await wait(80); const c2 = ended.join();
                    await end(T.pack, undefined);
                    await clear3(); beginP(T.inst, 77); await ask3('stop', read().running[0].id);
                    check('task request: one that does not end is terminated after the wait, one with no terminal at once', c1 === '' && c2 === 'Package' && ended.join() === 'Install' && !sent.length, [c1, c2, ended].join(' / '));
                    await end(T.inst, undefined);
                    // a queued one, one of two alike
                    await clear3(); beginP(T.pack, 41); await open(); await pick(T.inst.name); await pick(T.pub.name); await pick(T.inst.name);
                    await ask3('stop', read().queued[0].id);
                    check('task request: stop on a queued task takes that one out and leaves the running one alone', seen() === 'Package | Publish,Install | ' && !sent.length && !ended.length, seen());
                    // one being started: ended as it begins, with no Ctrl+C,
                    // which its shell would not hear yet
                    await end(T.pack, 0);
                    await ask3('stop', read().queued[0].id);
                    const d3 = read().queued[0].stopping && read().queued[0].starting;
                    beginP(T.pub, 42); await tick(); await tick();
                    const d4 = JSON.stringify(sent) + ended.join();
                    await end(T.pub, 1);
                    check('task request: one still being started is marked, and terminated as it begins', d3 === true && d4 === '[]Publish' && ran.join() === 'Publish' && alerts() === 1, [d3, d4, ran, alerts()].join(' / '));
                    // one that ran before the panel read so: asked for by the
                    // id it had while queued
                    await clear3(); beginP(T.pack, 41); await open(); await pick(T.pub.name);
                    const oldId = read().queued[0].id, waits = read().queued[0].starting;
                    await end(T.pack, 0); beginP(T.pub, 42); await tick(); await tick();
                    const g1 = read().running[0].id !== oldId, g2 = await ask3('stop', oldId), g3 = JSON.stringify(sent), g4 = (read().running[0] || {}).stopping;
                    await wait(80); await end(T.pub, 1);
                    check('task request: stop by the id a task had while queued stops it once it runs', g1 && g2 === 'done' && !waits && g3 === '[["Install","\\u0003",false]]' && g4 === true && ended.join() === 'Publish' && alerts() === 1, [g1, g2, waits, g3, g4, ended, alerts()].join(' / '));
                    // stopped between its start and its process
                    await clear3();
                    const xb = execOf(T.pack); xb.terminate = () => ended.push('early');
                    tl.start({ execution: xb }); await ask3('stop', read().running[0].id);
                    const j1 = ended.join(); tl.procStart({ execution: xb, processId: 41 }); await tick(); await tick();
                    const j2 = JSON.stringify(sent) + ended.join(); await end(T.pack, 1);
                    check('task request: one stopped before it has a process is terminated again as it gets one', j1 === 'early' && j2 === '[]early,early' && !alerts(), [j1, j2, alerts()].join(' / '));
                    // held: go, clear, and an answer to an older question
                    await clear3(); beginP(T.file, 41); await open(); await pick(T.pub.name); await end(T.file, 0);
                    const h1id = read().heldId;
                    beginP(T.file, 41); await end(T.file, 0);
                    const e1 = await ask3('go', h1id), e2 = ran.join();
                    const e3 = await ask3('go', read().heldId), e4 = ran.join();
                    await clear3(); beginP(T.file, 41); await open(); await pick(T.pub.name); await end(T.file, 0);
                    await ask3('clear', read().heldId);
                    check('task request: go starts what a held queue waits with, clear drops it, and the answer to an older question does neither',
                        e1 === 'gone' && e2 === '' && e3 === 'done' && e4 === 'Publish' && !ran.length && seen() === 'none', [e1, e2, e3, e4, ran, seen()].join(' / '));
                } finally {
                    ext._timing.taskStop = stopWas; stub.window.terminals = termWas;
                    fs.rmSync(rf, { force: true }); fs.rmSync(ext._taskAlertDir(), { recursive: true, force: true });
                }
            }
            // the last task's end while the file is held: tried again
            await fresh(); begin(T.pack);
            const unlinkWas = fs.unlinkSync;
            let held = 0;
            fs.unlinkSync = (p) => { if (p === tf && !held++) { const e = new Error('busy'); e.code = 'EBUSY'; throw e; } return unlinkWas(p); };
            try { await end(T.pack, 0); await new Promise(r => setTimeout(r, 700)); } finally { fs.unlinkSync = unlinkWas; }
            check('tasks file: a removal refused is tried again', held >= 2 && !fs.existsSync(tf), String(held));
            // the window goes with a task running; a late event writes nothing
            await fresh(); begin(T.pack);
            const d1 = fs.existsSync(tf);
            ctxQ.subscriptions.forEach(d => d.dispose());
            const d2 = fs.existsSync(tf);
            begin(T.inst);
            check('tasks file: it goes with the window, and a late event does not bring it back', d1 && !d2 && !fs.existsSync(tf), [d1, d2, fs.existsSync(tf)].join());
            await end(T.inst, 0); await end(T.pack, 0);
            ext._overlayIo.platform = () => 'linux';
            await fresh();
            delete stub.tasks.executeTask; delete cmdsQ['chatManager.queueTask'];
            ext._watchTasks({ subscriptions: [] });
            check('task queue: no command where VS Code cannot run a task', !cmdsQ['chatManager.queueTask']);
        } finally {
            ctxQ.subscriptions.forEach(d => d.dispose());
            stub.window.createQuickPick = was.qp; stub.window.createStatusBarItem = was.sb; stub.window.showWarningMessage = was.warn; stub.commands.registerCommand = was.reg;
            ext._safe._guardReload = was.guard; ext._timing.taskStart = was.start; ext._overlayIo.platform = was.platform;
            delete stub.tasks;
            ext._taskRuns.clear();
        }
    }

    // --- the picker: each registry entry's process, as the OS has it ----------
    // procFacts' PowerShell stood in for: procOf, by pid, what CIM would
    // say - a start as a FILETIME, the parent's pid and start, the names
    const ft = (ms) => ((BigInt(Math.round(ms)) + 11644473600000n) * 10000n).toString();
    const procOf = new Map();
    const realProcIo = ext._procIo;
    ext._procIo = {
        platform: () => 'win32',
        run: async (pids) => {
            procRuns.push(pids);
            return Object.fromEntries(pids.filter(p => procOf.has(p)).map(p => [p, procOf.get(p)]));
        }
    };
    const facts = (p, x) => procOf.set(p, Object.assign({ start: ft(pnow), ppid: 999301, parentStart: ft(pnow - HOUR), name: 'claude.exe', parentName: 'Code' }, x));
    const parsed = ext._parseProcs({
        12: { start: '133000000000000000', ppid: 34, parentStart: '132000000000000000', name: 'claude', parentName: 'Code' },
        56: { start: '0', ppid: 0, parentStart: '0', name: 'Code Helper', parentName: '' },
        78: { start: 'noise', ppid: 0, parentStart: '0', name: 'old' }, 90: null, 91: { start: '1', name: '' }
    });
    check('proc: the program\'s answer by pid, FILETIMEs kept as strings, a parent of no name, a row of another shape passed over; no answer is no process',
        parsed.size === 2 && parsed.get(12).start === '133000000000000000' && parsed.get(12).ppid === 34 && parsed.get(12).parentName === 'Code' &&
        parsed.get(56).name === 'Code Helper' && parsed.get(56).parentName === '' && ext._parseProcs(null).size === 0,
        JSON.stringify([...parsed]));
    const fits = (o, f) => ext._startFits(Object.assign({ startedAt: pnow }, o), Object.assign({ start: ft(pnow), name: 'claude.exe' }, f));
    check('proc: an entry\'s process still its own - a claude or node, started within 3 s of a FILETIME procStart, never over 10 s after startedAt; a start not read says nothing',
        fits({ procStart: ft(pnow + 2000) }, {}) && fits({ procStart: ft(pnow) }, { name: 'node.exe' }) && fits({ procStart: 'Tue Sep 30 2026' }, { start: ft(pnow + 5000) }) &&
        !fits({ procStart: ft(pnow - 4000) }, {}) && !fits({ procStart: ft(pnow) }, { name: 'notepad.exe' }) && !fits({}, { start: ft(pnow + 11000) }) &&
        fits({ procStart: ft(pnow - HOUR) }, { start: '0' }) && fits({}, { start: ft(pnow - HOUR) }));
    const vs = { entrypoint: 'claude-vscode' };
    aliveSet.add(999301);
    const code = (x) => Object.assign({ start: ft(pnow), ppid: 999301, parentStart: ft(pnow - HOUR), parentName: 'Code' }, x);
    check('proc: a panel\'s window by its parent - this extension host is here, another Code that is there is another window; a terminal\'s, a parent gone, of another name, or younger than its child cannot be told',
        ext._whereOf(vs, code({ ppid: process.pid })) === 'here' && ext._whereOf(vs, code({})) === 'window' &&
        ext._whereOf(vs, code({ parentName: 'Code - Insiders' })) === 'window' &&
        ext._whereOf({ entrypoint: 'cli' }, code({ ppid: process.pid })) === '' &&
        ext._whereOf(vs, code({ ppid: 999302 })) === '' && ext._whereOf(vs, code({ parentName: 'pwsh' })) === '' &&
        ext._whereOf(vs, code({ parentName: '' })) === '' &&
        ext._whereOf(vs, code({ parentStart: ft(pnow + MIN) })) === '' && ext._whereOf(vs, code({ parentStart: '0' })) === '');
    check('proc: a chat\'s place - every panel here, every one in other windows, else none; and those windows\' hosts',
        ext._placeOf([{ where: 'here' }, { where: 'here' }]) === 'here' && ext._placeOf([{ where: 'window', host: 5 }]) === 'window' &&
        ext._placeOf([{ where: 'here' }, { where: 'window' }]) === '' && ext._placeOf([{ where: 'window' }, {}]) === '' && ext._placeOf(undefined) === '' &&
        ext._hostsOf([{ where: 'window', host: 5 }, { where: 'window', host: 5 }, { where: 'here', host: 6 }, { where: 'window', host: 7 }]).join() === '5,7');
    // the look: once per pid within procFresh, a failed one not kept, and
    // none at all off Windows
    ext._procSeen.clear();
    procRuns.length = 0;
    facts(999211);
    aliveSet.add(999211);
    const pf1 = await ext._procFacts([999211, 999212], pnow);
    const pf2 = await ext._procFacts([999211, 999212], pnow + 5000);
    const runsKept = procRuns.length, firstRun = String(procRuns[0]);
    await ext._procFacts([999211], pnow + ext._timing.procFresh + 1);
    const runsLater = procRuns.length;
    ext._procSeen.clear();
    procOf.clear();
    procRuns.length = 0;
    logged.length = 0;
    const pfFail = await ext._procFacts([999211], pnow);
    await ext._procFacts([999211], pnow + 1);
    const failRuns = procRuns.length;
    const winIo = ext._procIo;
    ext._procIo = { platform: () => 'darwin', run: winIo.run };
    const pfMac = await ext._procFacts([999211], pnow);
    const macRuns = procRuns.length;
    ext._procIo = winIo;
    check('proc: every pid asked in one run, kept procFresh - a pid not there kept as unknown too; a look that found nothing kept not, and logged; off Windows, none',
        pf1.get(999211).name === 'claude.exe' && !pf1.has(999212) && pf2.size === 1 && runsKept === 1 && firstRun === '999211,999212' &&
        runsLater === 2 && pfFail.size === 0 && failRuns === 2 && logged.some(l => /^processes 999211: their start and parent could not be read$/.test(l)) &&
        pfMac.size === 0 && macRuns === 2, runsKept + ' ' + runsLater + ' ' + failRuns + ' ' + macRuns + ' | ' + logged.join(' | '));
    // a pick while the picker's look is still out waits for it; and a look
    // that fails never hands back an answer older than procFresh
    ext._procSeen.clear();
    procRuns.length = 0;
    facts(999213);
    const [pfA, pfB] = await Promise.all([ext._procFacts([999213, 999214], pnow), ext._procFacts([999213], pnow + 1)]);
    const sharedRuns = procRuns.length;
    procOf.clear();
    ext._procSeen.set(999215, { at: pnow - 3 * ext._timing.procFresh, f: { start: ft(pnow), ppid: 1, parentStart: '0', name: 'claude.exe', parentName: '' } });
    const pfOld = await ext._procFacts([999215], pnow);
    check('proc: a second look while one is out waits for that one - one ask, the same answer; a failed look gives no older answer back',
        sharedRuns === 1 && pfA.get(999213).name === 'claude.exe' && pfB.get(999213).name === 'claude.exe' && pfOld.size === 0,
        sharedRuns + ' ' + pfA.size + ' ' + pfB.size + ' ' + pfOld.size);
    // the registry with it: a pid handed on since boot is no chat's
    ext._procSeen.clear();
    regSet([[999221, { sessionId: L.a, procStart: ft(pnow) }], [999222, { sessionId: L.solo, procStart: ft(pnow) }], [999223, { sessionId: L.b, procStart: ft(pnow) }]]);
    facts(999221, { start: ft(pnow + 20 * MIN) });
    facts(999222, { name: 'svchost.exe' });
    facts(999223, { ppid: process.pid, parentStart: ft(pnow - DAY) });
    const lr = await ext._liveRegistry(home3, Date.now());
    const plain = ext._readRegistry(home3, Date.now());
    check('proc: the registry, each process looked at - a pid a later process has, or one of no claude\'s, runs nothing; a panel here is here, and the plain read still counts all three',
        !lr.has(L.a) && !lr.has(L.solo) && lr.get(L.b)[0].where === 'here' && lr.get(L.b)[0].host === process.pid && plain.size === 3,
        [...lr.keys()].join() + ' / ' + plain.size);
    // the middle dot between the age and the state
    const dotSp = ' ' + String.fromCharCode(0xb7) + ' ';
    check('proc: the picker says where - in this window, in another window - for a chat open or working; nothing more for the rest',
        ext._pickItem({ sid: G(1), mtimeMs: pnow, folder: 'f' }, { title: 't' }, 'open', false, pnow, 'window').description === 'now' + dotSp + 'open in another window' &&
        ext._pickItem({ sid: G(1), mtimeMs: pnow, folder: 'f' }, { title: 't' }, 'working', false, pnow, 'here').description === 'now' + dotSp + 'working in this window' &&
        ext._pickItem({ sid: G(1), mtimeMs: pnow, folder: 'f' }, { title: 't' }, 'terminal', false, pnow, 'here').description === 'now' + dotSp + 'in a terminal' &&
        ext._pickItem({ sid: G(1), mtimeMs: pnow, folder: 'f' }, { title: 't' }, 'open', false, pnow, '').description === 'now' + dotSp + 'open');
    // the accept, and the chat handed to the window that has it: its
    // open-request in a tool folder of the sandbox's own
    const handTool = path.join(pk, 'tool');
    cfgVals['chatManager.folder'] = handTool;
    const handFile = path.join(handTool, 'data', 'open-request');
    const handed = () => { try { return JSON.parse(fs.readFileSync(handFile, 'utf8')); } catch (e) { return null; } };
    const inOther = (pid, x) => { ext._procSeen.clear(); procOf.clear(); regSet([[pid, Object.assign({ sessionId: L.solo }, x)]]); facts(pid); };
    reset();
    logged.length = 0;
    fs.rmSync(handTool, { recursive: true, force: true });
    inOther(999231, { status: 'busy' });
    const hw1 = await ext._acceptChat(c3(L.solo));
    const hq1 = handed();
    check('hand: working in another window, no tab here - handed to that window through data/open-request, as the chip hands one, and said; nothing opened here',
        hw1 === 'handed to 999301' && calls.join() === 'ask' && asked[0] === ext._texts.pickHanded({ title: 'only me' }) &&
        !!hq1 && hq1.kind === 'open' && hq1.sessionId === L.solo && hq1.oldProcess === 'held' && hq1.hostPids.join() === '999301' && hq1.busy === null &&
        hq1.title === 'only me' && hq1.cwd === projA && ext._isGuid(hq1.id) && Math.abs(Date.parse(hq1.at) - Date.now()) < 60000 && !ext._isTarget(hq1) &&
        logged.includes('pick ' + L.solo.slice(0, 8) + ': working -> handed to 999301'), hw1 + ' ' + calls.join() + ' ' + JSON.stringify(hq1));
    reset();
    fs.rmSync(handTool, { recursive: true, force: true });
    inOther(999232);
    warnAnswer = 'Show it there';
    const hw2 = await ext._acceptChat(c3(L.solo));
    const hq2 = handed(), hw2Calls = calls.join(), hw2Asked = asked.slice();
    reset();
    fs.rmSync(handTool, { recursive: true, force: true });
    inOther(999233);
    warnAnswer = 'Open here too';
    const hw3 = await ext._acceptChat(c3(L.solo));
    check('hand: open idle in another window - asked, Show it there handing it over (live), Open here too opening a second copy here as before',
        hw2 === 'handed to 999301' && hw2Calls === 'warn,ask' && hw2Asked[0] === ext._texts.pickThere({ title: 'only me' }) && hq2 && hq2.oldProcess === 'live' &&
        hw3 === 'new' && calls.join() === 'warn,' + OPENED && handed() === null, hw2 + ' ' + hw2Calls + ' / ' + hw3 + ' ' + calls.join());
    // this window's own side bar: said so, and never handed anywhere
    reset();
    inOther(999234, { status: 'busy' });
    facts(999234, { ppid: process.pid });
    const hh1 = await ext._acceptChat(c3(L.solo));
    const hh1Asked = asked.slice();
    reset();
    inOther(999235);
    facts(999235, { ppid: process.pid });
    warnAnswer = 'Cancel';
    const hh2 = await ext._acceptChat(c3(L.solo));
    check('hand: held in this window outside its tabs - working refused as this window\'s side bar, idle asked as it; nothing handed',
        hh1 === 'refused' && hh1Asked[0] === ext._texts.pickWorkingHere({ title: 'only me' }) &&
        hh2 === 'cancelled' && asked[0] === ext._texts.pickSideBar({ title: 'only me' }) && handed() === null, hh1 + ' ' + hh2 + ' ' + asked.join(' | '));
    // Show it there, and the chat left that window meanwhile
    reset();
    inOther(999236);
    warnAnswer = 'Show it there';
    stub.window.showWarningMessage = async (m, ...b) => { const r = await plainWarn(m, ...b); ext._procSeen.clear(); facts(999236, { ppid: process.pid }); return r; };
    const hm1 = await ext._acceptChat(c3(L.solo));
    stub.window.showWarningMessage = plainWarn;
    check('hand: Show it there, the chat since in this window\'s side bar - nothing done, and said; no second copy unasked',
        hm1 === 'moved' && calls.join() === 'warn,ask' && asked[1] === ext._texts.pickMoved({ title: 'only me' }) && handed() === null && !calls.includes(OPEN),
        hm1 + ' ' + calls.join());
    // Show it there, and the chat closed meanwhile: nothing holds it now,
    // so it opens here from disk - the only place left to show it
    reset();
    logged.length = 0;
    inOther(999238);
    warnAnswer = 'Show it there';
    stub.window.showWarningMessage = async (m, ...b) => { const r = await plainWarn(m, ...b); ext._procSeen.clear(); regSet([]); return r; };
    const hc1 = await ext._acceptChat(c3(L.solo));
    stub.window.showWarningMessage = plainWarn;
    check('hand: Show it there, the chat closed since - opened here from disk, as a closed chat is; nothing handed',
        hc1 === 'new' && calls.join() === 'warn,' + OPENED && handed() === null && logged.includes('pick ' + L.solo.slice(0, 8) + ': closed -> new'),
        hc1 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    // the picker itself: its list put again once the look comes back - the
    // look held back here until the titles are listed, so only that second
    // put can say where a chat is, or drop a pid a later process has
    reset();
    ext._procSeen.clear();
    procOf.clear();
    regSet([[999241, { sessionId: L.solo }], [999242, { sessionId: L.long2, procStart: ft(pnow) }]]);
    facts(999241);
    facts(999242, { start: ft(pnow + 20 * MIN) });
    let lookGo;
    const lookHeld = new Promise(r => { lookGo = r; });
    const lookIo = ext._procIo;
    ext._procIo = { platform: lookIo.platform, run: async (pids) => { await lookHeld; return lookIo.run(pids); } };
    procRuns.length = 0;
    const pp = ext._openChat();
    const qpL = qps[qps.length - 1];
    const descL = (sid) => (qpL.items.find(i => i.chat.sid === sid) || {}).description || '';
    await waitFor(() => qpL.sets.length && !qpL.busy);
    const lookBefore = [descL(L.solo), descL(L.long2)];
    const setsBefore = qpL.sets.length;
    lookGo();
    await waitFor(() => qpL.sets.length > setsBefore);
    const lookAfter = [descL(L.solo), descL(L.long2)];
    const ppRuns = procRuns.slice();
    qpL.hide();
    const ppr = await pp;
    ext._procIo = lookIo;
    check('proc: the picker puts its list again once the look is back - a chat in another window says so, one whose pid a later process has drops to no state',
        lookBefore[0].endsWith(dotSp + 'open') && lookBefore[1].endsWith(dotSp + 'open') &&
        lookAfter[0].endsWith(dotSp + 'open in another window') && lookAfter[1] !== '' && !lookAfter[1].includes(dotSp) &&
        ppRuns.length === 1 && ppRuns[0].includes(999241) && ppRuns[0].includes(999242) && ppr === 'none',
        lookBefore.join(' | ') + ' / ' + lookAfter.join(' | ') + ' / ' + ppRuns.length + ' run(s)');
    // the open-request that cannot be written: said, nothing opened here
    reset();
    logged.length = 0;
    fs.rmSync(handTool, { recursive: true, force: true });
    fs.writeFileSync(handTool, 'a file where the tool folder would be');
    inOther(999237, { status: 'busy' });
    const hn1 = await ext._acceptChat(c3(L.solo));
    check('hand: data/open-request that cannot be written - not handed, said, and logged; nothing opened here',
        hn1 === 'not handed' && calls.join() === 'ask' && asked[0] === ext._texts.pickNotHanded({ title: 'only me' }) &&
        logged.some(l => l.startsWith('pick ' + L.solo.slice(0, 8) + ': ') && /could not be written/.test(l)), hn1 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    fs.rmSync(handTool, { force: true });
    delete cfgVals['chatManager.folder'];
    ext._procSeen.clear();
    procOf.clear();
    ext._procIo = realProcIo;

    // --- the queue, in the status bar ------------------------------------------
    // data/ of a tool folder of the sandbox's own: job files and
    // data/state.json as the tool names and writes them
    const qTool = path.join(pk, 'qtool'), qData = path.join(qTool, 'data');
    cfgVals['chatManager.folder'] = qTool;
    fs.rmSync(qTool, { recursive: true, force: true });
    fs.mkdirSync(path.join(qData, 'queue'), { recursive: true });
    const qJob = (id, x) => fs.writeFileSync(path.join(qData, 'queue', id + '.json'),
        JSON.stringify(Object.assign({ id, seq: Number(id.replace(/\D/g, '')) || 1, state: 'queued', provider: 'claude', home: null }, x)));
    const qState = (x) => fs.writeFileSync(path.join(qData, 'state.json'), JSON.stringify(Object.assign({ pid: 999401, blocked: {}, outage: {}, listening: false }, x)));
    const iso = (ms) => new Date(ms).toISOString();
    const qnow = Date.now();
    // the pure parts: the lanes' waits, the next send, the words
    const blk = ext._queueBlocks({ blocked: { claude: { until: iso(qnow + HOUR), type: 'session' }, 'claude|/h2': { until: iso(qnow - MIN), type: 'session' } }, outage: { codex: {} } }, true, qnow);
    check('queue: the lanes\' limits and overloads from the watcher\'s state - one ended left out; none where the watcher is down or only listening',
        blk.claude.until === Date.parse(iso(qnow + HOUR)) && !blk['claude|/h2'] && blk.codex.type === 'overloaded' &&
        Object.keys(ext._queueBlocks({ blocked: { claude: { until: iso(qnow + HOUR) } } }, false, qnow)).length === 0 &&
        Object.keys(ext._queueBlocks({ blocked: { claude: { until: iso(qnow + HOUR) } }, listening: true }, true, qnow)).length === 0, JSON.stringify(blk));
    const qn = (jobs, blocks) => ext._queueNext(jobs, blocks || {}, qnow);
    const qx1 = qn([{ state: 'queued', provider: 'claude', notBefore: iso(qnow + 2 * HOUR) }, { state: 'queued', provider: 'claude' }, { state: 'done', provider: 'claude' }]);
    const qx2 = qn([{ state: 'queued', provider: 'claude' }, { state: 'running', provider: 'claude', seq: 7 }]);
    const qx3 = qn([{ state: 'queued', provider: 'claude', notBefore: iso(qnow + 2 * HOUR) }, { state: 'queued', provider: 'claude', retryAt: iso(qnow + HOUR), notBefore: iso(qnow - HOUR) }]);
    const qx4 = qn([{ state: 'queued', provider: 'claude' }], { claude: { until: qnow + HOUR } });
    const qx5 = qn([{ state: 'queued', provider: 'claude', home: '/h2' }], { claude: { until: qnow + HOUR } });
    const qx6 = qn([{ state: 'queued', provider: 'claude' }, { state: 'queued', provider: 'codex', deferUntil: iso(qnow + 3 * HOUR) }], { claude: { type: 'overloaded' } });
    const qx7 = qn([{ state: 'queued', provider: 'claude' }], { claude: { type: 'overloaded' } });
    check('queue: the next send as Get-ChatqEta has it - one free now is next, or after the run going; else the soonest wait, each job\'s latest; a limit\'s end and a minute, by its own lane; an overload skipped, or when Claude is back',
        qx1.count === 2 && qx1.next === 'now' && qx2.next === 'after' && qx2.seq === 7 && qx3.next === 'at' && qx3.at === Date.parse(iso(qnow + HOUR)) &&
        qx4.next === 'at' && qx4.at === qnow + HOUR + MIN && qx5.next === 'now' && qx6.next === 'at' && qx6.at === Date.parse(iso(qnow + 3 * HOUR)) &&
        qx7.next === 'back' && qn([{ state: 'done' }, { state: 'running', seq: 2 }]) === null, JSON.stringify([qx1, qx2, qx3, qx4, qx5, qx6, qx7]));
    // N jobs side by side (state.json's slots): next while a place is free and no
    // run of its chat is going, else after the run N places back or its chat's
    const qRun = (seq, sid) => ({ state: 'running', provider: 'claude', seq, sessionId: sid });
    const qFree = (sid) => ({ state: 'queued', provider: 'claude', sessionId: sid });
    const qs1 = ext._queueNext([qFree('c'), qRun(7, 'a'), qRun(8, 'b')], {}, qnow, 3);
    const qs2 = ext._queueNext([qFree('c'), qRun(7, 'a'), qRun(8, 'b'), qRun(9, 'd')], {}, qnow, 3);
    const qs3 = ext._queueNext([qFree('B'), qRun(7, 'a'), qRun(8, 'b')], {}, qnow, 3);
    const qs4 = ext._queueNext([qFree('a'), qRun(7, 'a'), qRun(8, 'b')], {}, qnow, 3);
    const qs5 = ext._queueNext([qFree('c'), qRun(7, 'a')], {}, qnow);
    check('queue: with N slots the next send is next while a place is free, after the run N places back, or after the run of its own chat when that is later; one slot is as it was: the first run alone',
        qs1.next === 'now' && qs2.next === 'after' && qs2.seq === 7 && qs3.next === 'after' && qs3.seq === 8 && qs4.next === 'after' && qs4.seq === 7 &&
        qs5.next === 'after' && qs5.seq === 7 && ext._queueNext([qFree('c'), qRun(7, 'a'), qRun(8, 'b')], {}, qnow, 1).seq === 7,
        JSON.stringify([qs1, qs2, qs3, qs4, qs5]));
    check('queue: the slots are state.json\'s whole number 1 to 999, else 1',
        ext._slotsOf({ slots: 3 }) === 3 && ext._slotsOf({ slots: 12 }) === 12 && ext._slotsOf({ slots: 5000 }) === 999 && ext._slotsOf({ slots: 0 }) === 1 && ext._slotsOf({ slots: '3' }) === 1 &&
        ext._slotsOf({ slots: 2.5 }) === 1 && ext._slotsOf({}) === 1 && ext._slotsOf(null) === 1, '');
    // a deferUntil that is only the next look: the board's words, no time
    const qDefer = (x) => Object.assign({ state: 'queued', provider: 'claude', deferUntil: iso(qnow + 5 * MIN) }, x);
    const qw1 = qn([qDefer({ deferWhy: 'in-use' })]);
    const qw2 = qn([qDefer({ deferWhy: 'background', deferSince: iso(qnow - MIN) }), qDefer({ provider: 'codex', deferWhy: 'in-use' })]);
    const qw3 = qn([qDefer({ deferWhy: 'in-use' }), { state: 'queued', provider: 'claude', notBefore: iso(qnow + 2 * HOUR) }]);
    const qw4 = qn([qDefer({ deferWhy: 'background', retryAt: iso(qnow + HOUR) })]);
    const qw5 = qn([qDefer({ deferWhy: 'vscode' })]);
    const qw6 = qn([qDefer({ deferWhy: 'in-use', deferUntil: iso(qnow - MIN) })]);
    const qw7 = qn([qDefer({ deferWhy: 'in-use' }), { state: 'queued', provider: 'codex' }], { codex: { type: 'overloaded' } });
    check('queue: a job put off for a tab in use or a background command - its deferUntil only the next look - the board\'s words, no time; a later retry, a vscode hold, or another job\'s real time still a time; one past, free now',
        qw1.next === 'waits' && qw1.words === 'waits for you to leave its tab' && qw2.next === 'waits' && qw2.words === 'waits for a background command' &&
        qw3.next === 'at' && qw3.at === Date.parse(iso(qnow + 2 * HOUR)) && qw4.next === 'at' && qw4.at === Date.parse(iso(qnow + HOUR)) &&
        qw5.next === 'at' && qw5.at === Date.parse(iso(qnow + 5 * MIN)) && qw6.next === 'now' && qw7.next === 'waits',
        JSON.stringify([qw1, qw2, qw3, qw4, qw5, qw6, qw7]));
    const qw8 = qn([qDefer({ provider: 'codex', deferWhy: 'codex-held' })]);
    check('queue: a Codex job held by VS Code\'s Codex extension - the board\'s words, no time',
        qw8.next === 'waits' && qw8.words === "held by VS Code's Codex extension - reload its window", JSON.stringify(qw8));
    const qw10 = qn([qDefer({ provider: 'antigravity', deferWhy: 'antigravity-held' })]);
    check('queue: an Antigravity job held by another Antigravity session - the board\'s words, no time',
        qw10.next === 'waits' && qw10.words === 'open in another Antigravity session - close it there', JSON.stringify(qw10));
    const qw11 = qn([qDefer({ provider: 'copilotcli', deferWhy: 'copilotcli-held' })]);
    check('queue: a Copilot CLI job whose chat is open there - the board\'s words, no time; its lane\'s overload named Copilot CLI\'s',
        qw11.next === 'waits' && qw11.words === 'the chat is open in Copilot CLI' &&
        qn([{ state: 'queued', provider: 'copilotcli' }], { copilotcli: { type: 'overloaded' } }).who === 'Copilot CLI', JSON.stringify(qw11));
    const qw9 = qn([qDefer({ deferWhy: 'turn' })]);
    check('queue: a job waiting for its chat\'s turn to end - the board\'s words, no time',
        qw9.next === 'waits' && qw9.words === "waits for its chat's turn to end", JSON.stringify(qw9));
    const qw12 = qn([qDefer({ deferWhy: 'frozen' })]);
    check('queue: a wait word this version does not know - said with the word, no time',
        qw12.next === 'waits' && qw12.words === 'waits for a reason this version does not know: frozen', JSON.stringify(qw12));
    const midday = new Date(2026, 9, 1, 12, 0, 0).getTime();
    const qt = (q, up) => ext._queueText(q, up === undefined ? true : up, midday);
    check('queue: the item\'s words, the board\'s - next, after #seq, a time today, a weekday before one later, when Claude is back; the watcher stopped said instead; none queued, no item',
        qt({ count: 2, next: 'now' }).text === '$(clock) 2' + dotSp + 'next' &&
        qt({ count: 1, next: 'after', seq: 7 }).text === '$(clock) 1' + dotSp + 'after #7' &&
        qt({ count: 1, next: 'at', at: new Date(2026, 9, 1, 16, 5).getTime() }).text === '$(clock) 1' + dotSp + '16:05' &&
        qt({ count: 1, next: 'at', at: new Date(2026, 9, 2, 9, 0).getTime() }).text === '$(clock) 1' + dotSp + 'Fri 09:00' &&
        qt({ count: 3, next: 'back' }).text === '$(clock) 3' + dotSp + 'when Claude is back' &&
        qt({ count: 2, next: 'now' }, false).text === '$(clock) 2' + dotSp + 'watcher stopped' && /chatqrun/.test(qt({ count: 2, next: 'now' }, false).tooltip) &&
        /Click for the queue/.test(qt({ count: 1, next: 'after', seq: 7 }).tooltip) && qt(null) === null,
        [qt({ count: 1, next: 'at', at: new Date(2026, 9, 2, 9, 0).getTime() }).text, qt({ count: 2, next: 'now' }, false).tooltip].join(' | '));
    const qtw = qt({ count: 1, next: 'waits', words: 'waits for you to leave its tab' });
    check('queue: a wait of no time in the board\'s words - and the tooltip promises no send time',
        qtw.text === '$(clock) 1' + dotSp + 'waits for you to leave its tab' && /waits for you to leave its tab/.test(qtw.tooltip) && !/sends at/.test(qtw.tooltip),
        qtw.text + ' | ' + qtw.tooltip);
    // a Codex lane's outage is Codex's, never Claude's - as the board and
    // chatqlist say it; both down, both named
    const qcx = qn([{ state: 'queued', provider: 'codex' }], { codex: { type: 'overloaded' } });
    const qcxh = qn([{ state: 'queued', provider: 'codex', home: '/c2' }], { 'codex|/c2': { type: 'overloaded' } });
    const qboth = qn([{ state: 'queued', provider: 'codex' }, { state: 'queued', provider: 'claude' }], { codex: { type: 'overloaded' }, claude: { type: 'overloaded' } });
    const qag = qn([{ state: 'queued', provider: 'antigravity' }, { state: 'queued', provider: 'claude' }, { state: 'queued', provider: 'codex' }],
        { antigravity: { type: 'overloaded' }, claude: { type: 'overloaded' }, codex: { type: 'overloaded' } });
    check('queue: an Antigravity lane\'s overload is named Antigravity\'s, in the order Claude, Codex, Antigravity',
        qn([{ state: 'queued', provider: 'antigravity' }], { antigravity: { type: 'overloaded' } }).who === 'Antigravity' && qag.who === 'Claude, Codex and Antigravity', JSON.stringify(qag));
    const qtc = qt(qcx), qtb = qt(qboth);
    check('queue: a Codex overload says when Codex is back, text and tooltip, with no word of Claude; both down names both; a q with no who stays Claude\'s',
        qx7.who === 'Claude' && qcx.next === 'back' && qcx.who === 'Codex' && qcxh.who === 'Codex' && qboth.who === 'Claude and Codex' &&
        qtc.text === '$(clock) 1' + dotSp + 'when Codex is back' && /when Codex is back from its overload/.test(qtc.tooltip) && !/Claude/.test(qtc.text + qtc.tooltip) &&
        qtb.text === '$(clock) 2' + dotSp + 'when Claude and Codex are back' && /from their overloads/.test(qtb.tooltip),
        [JSON.stringify([qcx, qcxh, qboth]), qtc.text, qtc.tooltip, qtb.text, qtb.tooltip].join(' | '));
    // the item itself, from data/: the watcher's lock, its state, each job
    // file read again only once it changed
    const qItems = [];
    const plainSb = stub.window.createStatusBarItem, plainAlign = stub.StatusBarAlignment;
    stub.window.createStatusBarItem = (al, pr) => { const it = { text: '', shown: false, al, pr, show() { this.shown = true; }, hide() { this.shown = false; }, dispose() { } }; qItems.push(it); return it; };
    stub.StatusBarAlignment = { Left: 1, Right: 2 };
    const qIo = Object.assign({}, ext._overlayIo);
    let lockUp = true;
    const lockAsked = [];
    Object.assign(ext._overlayIo, { platform: () => 'win32', lockHeld: (f) => { lockAsked.push(f); return lockUp; } });
    const qu0 = ext._updateQueueItem(qnow);
    qJob('j1', { notBefore: iso(qnow + 2 * HOUR) });
    qJob('j2', { state: 'done' });
    qState({});
    const qu1 = ext._updateQueueItem(qnow);
    const qi = ext._queueItem();
    const qu1Item = qi ? { text: qi.text, label: qi.accessibilityInformation.label, shown: qi.shown, command: qi.command, pr: qi.pr } : null;
    // the cache, by file reads: nothing changed, no job file read again;
    // one rewritten, only that one
    const jobReads = [];
    const plainReadFile = fs.readFileSync;
    let qReads0 = [], qReads1 = [];
    fs.readFileSync = function (f, ...rest) {
        if (path.basename(path.dirname(String(f))) === 'queue') jobReads.push(path.basename(String(f)));
        return plainReadFile.call(this, f, ...rest);
    };
    try {
        ext._updateQueueItem(qnow);
        ext._updateQueueItem(qnow);
        qReads0 = jobReads.slice();
        qJob('j2', { state: 'done', note: 'rewritten' });
        ext._updateQueueItem(qnow);
        qReads1 = jobReads.slice(qReads0.length);
    } finally { fs.readFileSync = plainReadFile; }
    check('queue: each job file read again only once it changed - none while nothing did, then only the one rewritten',
        qReads0.length === 0 && qReads1.join() === 'j2.json', qReads0.join() + ' / ' + qReads1.join());
    // a job's file rewritten: read again; one not changed is not
    const readsBefore = ext._readQueue().length;
    qJob('j1', { notBefore: iso(qnow + 2 * HOUR), state: 'running' });
    qJob('j3', {});
    const qu2 = ext._updateQueueItem(qnow);
    lockUp = false;
    const qu3 = ext._updateQueueItem(qnow);
    qJob('j3', { state: 'done' });
    const qu4 = ext._updateQueueItem(qnow);
    const qu4Shown = qi && qi.shown;
    check('queue: the item from data/ - none before anything is queued; shown, the board\'s command on a click, beside the run\'s item; a job file changed read again; the watcher\'s lock down said; nothing queued, hidden',
        qu0 === 'hidden' && qItems.length === 1 && qu1Item && qu1Item.shown && qu1Item.command === 'chatManager.showQueue' && qu1Item.pr === 49 && qu1Item.label === qu1.replace('$(clock) 1', 'chatq 1 queued') &&
        qu1 === '$(clock) 1' + dotSp + ext._queueText({ count: 1, next: 'at', at: Date.parse(iso(qnow + 2 * HOUR)) }, true, qnow).text.split(dotSp)[1] &&
        readsBefore === 2 && qu2 === '$(clock) 1' + dotSp + 'after #1' && qu3 === '$(clock) 1' + dotSp + 'watcher stopped' &&
        lockAsked.every(f => f === path.join(qData, 'watcher.lock')) && qu4 === 'hidden' && qu4Shown === false,
        [qu0, qu1, qu2, qu3, qu4].join(' | ') + ' ' + qItems.length);
    // off Windows the lock is only advisory: the pid the state saved answers
    Object.assign(ext._overlayIo, { platform: () => 'darwin' });
    aliveSet.add(999401);
    const macUp = ext._watcherUp({ pid: 999401 });
    aliveSet.delete(999401);
    check('queue: off Windows the watcher is up while the pid its state saved is - not by its lock',
        macUp && !ext._watcherUp({ pid: 999401 }) && !ext._watcherUp(null) && !ext._watcherUp({ pid: 'x' }));
    // a click: the board in the Markdown preview, or said where there is none
    const qCmds = [];
    const plainExec = stub.commands.executeCommand;
    stub.commands.executeCommand = async (c, a) => { qCmds.push(c + (a && a.fsPath ? ':' + a.fsPath : '')); };
    reset();
    const sq1 = await ext._showQueue();
    fs.writeFileSync(path.join(qData, 'queue.md'), '# chatq\n');
    const sq2 = await ext._showQueue();
    check('queue: a click opens data/queue.md in the Markdown preview; no board yet - said, nothing opened',
        sq1 === 'none' && asked[0] === ext._texts.noBoard && sq2 === 'shown' && qCmds.join() === 'markdown.showPreview:' + path.join(qData, 'queue.md'),
        sq1 + ' ' + sq2 + ' ' + qCmds.join() + ' | ' + asked.join(' | '));
    stub.commands.executeCommand = plainExec;
    stub.window.createStatusBarItem = plainSb;
    stub.StatusBarAlignment = plainAlign;
    Object.assign(ext._overlayIo, qIo);
    delete cfgVals['chatManager.folder'];
    fs.rmSync(qTool, { recursive: true, force: true });

    // --- chats Claude Code leaves out of its lists -----------------------------
    // Its rule: the first entrypoint in a transcript's first 64 KB, else the
    // last in its last 64 KB; an SDK's hides the chat, and its tab opens blank.
    const ep = (s, last) => ext._entrypointIn(s, last);
    check('hidden: the first entrypoint found as Claude Code finds it - the key without a space first, wherever the other stands; the last by place; escapes read; one cut off is none',
        ep('{"entrypoint": "x"}\n{"entrypoint":"y"}', false) === 'y' && ep('{"entrypoint":"a"}\n{"entrypoint": "b"}', true) === 'b' &&
        ep('{"entrypoint": "b"}\n{"entrypoint":"a"}', true) === 'a' && ep('{"entrypoint":"s\\"x"}', false) === 's"x' &&
        ep('{"entrypoint":"sdk-c', false) === undefined && ep('{"entrypoint":"a"}\n{"entrypoint":"sdk-c', true) === 'a' && ep('none here', true) === undefined,
        [ep('{"entrypoint": "x"}\n{"entrypoint":"y"}', false), ep('{"entrypoint":"a"}\n{"entrypoint": "b"}', true)].join());
    const epl = (v) => jl({ type: 'user', entrypoint: v, message: { role: 'user', content: 'x' } });
    const uw = (h, t) => ext._unlistedWhy(h, t);
    check('hidden: an SDK\'s entrypoint first in the head hides it for good; with none in the head, the tail\'s last decides - a terminal\'s, or a window\'s, is listed',
        uw(epl('claude-vscode'), epl('sdk-cli')) === '' && uw(epl('sdk-cli'), epl('claude-vscode')) === 'head' && uw(epl('sdk-ts'), '') === 'head' &&
        uw(user('big'), epl('claude-vscode') + epl('sdk-cli')) === 'tail' && uw(user('big'), epl('sdk-cli') + epl('cli')) === '' &&
        uw(user('big'), user('no entrypoint')) === '' && uw(epl(''), epl('sdk-cli')) === '',
        [uw(epl('claude-vscode'), epl('sdk-cli')), uw(user('big'), epl('claude-vscode') + epl('sdk-cli'))].join());
    const home4 = path.join(pk, 'home4');
    const dir4 = path.join(home4, 'projects', ext._chatSlug(projA));
    const reg4 = path.join(home4, 'sessions');
    fs.mkdirSync(reg4, { recursive: true });
    // a first prompt of a pasted screenshot: 64 KB and more, and no entrypoint
    const shot = user([{ type: 'image', source: { type: 'base64', data: 'A'.repeat(70000) } }, { type: 'text', text: 'look' }]);
    const H = { tail: G(0x3001), cut: G(0x3002), held: G(0x3003), head: G(0x3004), fine: G(0x3005), open: G(0x3006), pick: G(0x3007),
        idle: G(0x3008), far: G(0x3009), busyOpen: G(0x300a) };
    const hidTail = shot + epl('claude-vscode') + asst('x') + epl('sdk-cli') + jl({ type: 'ai-title', aiTitle: 'hidden by its tail' });
    for (const k of ['tail', 'held', 'open', 'pick', 'idle', 'busyOpen']) mkChat(dir4, H[k], hidTail, 2 * MIN);
    // filed where the slug does not say: found only by the path the script sends
    const farFile = mkChat(path.join(home4, 'projects', 'named-elsewhere'), H.far, hidTail, 2 * MIN);
    mkChat(dir4, H.cut, hidTail.slice(0, -1), 2 * MIN);
    mkChat(dir4, H.head, epl('sdk-cli') + asst('x') + epl('sdk-cli'), 2 * MIN);
    mkChat(dir4, H.fine, shot + epl('claude-vscode') + epl('cli'), 2 * MIN);
    const f4 = (sid) => path.join(dir4, sid + '.jsonl');
    const read4 = (sid) => fs.readFileSync(f4(sid), 'utf8');
    const why4 = async (sid) => { const ht = await ext._headAndTail(f4(sid)); return ext._unlistedWhy(ht.head, ht.tail); };
    const req4 = (sid, x) => Object.assign({ kind: 'open', sessionId: sid, title: 'hidden by its tail', cwd: projA, home: home4, oldProcess: 'none', hostPids: [] }, x);
    logged.length = 0;
    const wasTail = await why4(H.tail);
    const mtimeTail = fs.statSync(f4(H.tail)).mtimeMs;
    const el1 = await ext._ensureListed(req4(H.tail));
    const nowTail = await why4(H.tail);
    const lastTail = read4(H.tail).trimEnd().split('\n').pop();
    const mtimeAfter = fs.statSync(f4(H.tail)).mtimeMs;
    const el1b = await ext._ensureListed(req4(H.tail));
    const linesTail = read4(H.tail).split('\n').filter(Boolean).length;
    check('hidden by its tail: one line of chatq\'s own added at the end, naming a VS Code panel, no timestamp - listed again, its write time kept, and a second look adds none',
        wasTail === 'tail' && el1 === 'relisted' && nowTail === '' &&
        lastTail === '{"type":"chatq-listed","entrypoint":"claude-vscode","sessionId":"' + H.tail + '"}' && ext._listedLine(H.tail) === lastTail + '\n' &&
        Math.abs(mtimeAfter - mtimeTail) < 2 && el1b === 'listed' && linesTail === hidTail.split('\n').filter(Boolean).length + 1 &&
        logged.includes('open ' + H.tail.slice(0, 8) + ': listed again - Claude Code had left it out, an SDK run\'s record last in it'),
        [wasTail, el1, nowTail, el1b, linesTail, lastTail, mtimeTail, mtimeAfter].join(' | '));
    const el2 = await ext._ensureListed(req4(H.cut));
    const cutLines = read4(H.cut).split('\n').filter(Boolean);
    let cutParse = true;
    for (const l of cutLines) { try { JSON.parse(l); } catch (e) { cutParse = false; } }
    check('hidden, its last line lacking its end: the added one is a line of its own - every line still parses',
        el2 === 'relisted' && cutParse && cutLines.length === hidTail.split('\n').filter(Boolean).length + 1, el2 + ' ' + cutParse + ' ' + cutLines.length);
    // started just now, as regPut's - a runner may have booted minutes ago
    const reg4Put = (pid, x) => {
        fs.writeFileSync(path.join(reg4, pid + '.json'), JSON.stringify(Object.assign({ pid, cwd: projA, startedAt: pnow, status: 'idle', entrypoint: 'claude-vscode' }, x)));
        aliveSet.add(pid);
    };
    reg4Put(999301, { sessionId: H.held, status: 'busy' });
    reg4Put(999302, { sessionId: H.idle });
    reg4Put(999303, { sessionId: H.busyOpen, kind: 'print', entrypoint: 'sdk-cli', status: 'idle' });
    const heldBefore = read4(H.held);
    const el3 = await ext._ensureListed(req4(H.held));
    const el3b = await ext._ensureListed(req4(H.idle));
    const el4 = await ext._ensureListed(req4(H.head));
    const el5 = await ext._ensureListed(req4(H.fine));
    const el6 = await ext._ensureListed(req4(G(0x3999)));
    const el7 = await ext._ensureListed({ kind: 'open', sessionId: H.tail, title: 'x' });
    check('hidden, a process busy in it: left as it is; one idle in it writes nothing - mended beside it; hidden by its head: unlistable, untouched; listed, or no transcript found: nothing written',
        el3 === 'held' && read4(H.held) === heldBefore && el3b === 'relisted' && el4 === 'unlistable' && read4(H.head) === epl('sdk-cli') + asst('x') + epl('sdk-cli') &&
        el5 === 'listed' && el6 === 'unknown' && el7 === 'unknown' && !fs.existsSync(f4(G(0x3999))), [el3, el3b, el4, el5, el6, el7].join());
    // the script's path for it: taken where the slug finds nothing - but only
    // a file named for the chat, never another the request names
    const el8 = await ext._ensureListed(req4(H.far, { cwd: projB, file: farFile }));
    const el9 = await ext._ensureListed(req4(H.far, { cwd: projB, file: f4(H.cut) }));
    check('a request\'s transcript path: mended there where the slug finds nothing; one not named for the chat is never written to',
        el8 === 'relisted' && fs.readFileSync(farFile, 'utf8').trimEnd().split('\n').pop().includes('"chatq-listed"') && el9 === 'unknown', el8 + ' ' + el9);
    // an open of each: the chip's and the picker's, through openCore
    const terms = [];
    stub.window.createTerminal = (o) => { terms.push(o); return { show() { calls.push('terminal'); } }; };
    reset();
    Object.assign(titles, { [H.open]: 'hidden by its tail' });
    // what the transcript's last line was as the open was asked for
    const plainCmd = stub.commands.executeCommand;
    let lastAtOpen = '';
    stub.commands.executeCommand = async (c, sid) => {
        if (c === OPEN && sid === H.open) lastAtOpen = read4(H.open).trimEnd().split('\n').pop();
        return plainCmd(c, sid);
    };
    const ho1 = await ext._openTab(req4(H.open));
    stub.commands.executeCommand = plainCmd;
    const ho1Calls = calls.join();
    check('the open chip on a chat hidden by its tail: listed again before the open is asked for, then opened in a tab as any other',
        ho1 === 'new' && ho1Calls === OPENED && lastAtOpen.includes('"chatq-listed"'), ho1 + ' ' + ho1Calls + ' ' + lastAtOpen.slice(0, 60));
    reset();
    const ho1b = await ext._openTab(req4(H.busyOpen));
    check('the open chip on a chat hidden by its tail while a run writes to it: not mended, not opened - no blank tab - and said',
        ho1b === 'held' && !calls.includes(OPEN) && asked[0] === ext._texts.hiddenBusy({ title: 'hidden by its tail' }) &&
        read4(H.busyOpen) === hidTail, ho1b + ' ' + calls.join());
    reset();
    answer = 'Open in a terminal';
    const ho2 = await ext._openTab(req4(H.head, { title: 'started by chatq' }));
    await settle();
    answer = undefined;
    check('the open chip on a chat hidden by its head: no blank tab - never opened - and a terminal offered, claude --resume run as its own process, in its folder and Claude home',
        ho2 === 'unlistable' && !calls.includes(OPEN) && asked[0] === ext._texts.unlistable({ title: 'started by chatq' }) &&
        terms.length === 1 && terms[0].shellPath === 'claude' && terms[0].shellArgs.join(' ') === '--resume ' + H.head &&
        terms[0].cwd === projA && terms[0].env.CLAUDE_CONFIG_DIR === home4 && calls.includes('terminal'),
        ho2 + ' ' + calls.join() + ' ' + JSON.stringify(terms));
    reset();
    const ho3 = await ext._openTab(req4(H.head, { title: 'started by chatq' }));
    await settle();
    check('and "Not now": no terminal', ho3 === 'unlistable' && terms.length === 1 && !calls.includes(OPEN), ho3 + ' ' + calls.join());
    reset();
    const ho4 = await ext._showTab({ kind: 'ran', sessionId: H.head, title: 'started by chatq', cwd: projA, home: home4 });
    await settle();
    check('Show it on a chat hidden by its head: nothing closed, nothing opened - the terminal offered', ho4 === 'unlistable' &&
        !calls.includes(OPEN) && !calls.some(c => c.startsWith('close:')) && asked[0] === ext._texts.unlistable({ title: 'started by chatq' }), ho4 + ' ' + calls.join());
    // the answer comes minutes later: what runs the chat is read again first
    cleanAns();
    ext._terminalOffers.clear();
    reset();
    logged.length = 0;
    reg4Put(999304, { sessionId: H.head });
    answer = 'Open in a terminal';
    const ot1 = await ext._offerTerminal(req4(H.head, { title: 'started by chatq' }));
    fs.unlinkSync(path.join(reg4, '999304.json'));
    aliveSet.delete(999304);
    const ot1Asked = asked.slice();
    answer = undefined;
    check('the terminal offer: taken minutes later, the chat running by then - no terminal, and said',
        ot1 === 'running' && terms.length === 1 && ot1Asked[1] === ext._texts.terminalBusy({ title: 'started by chatq' }) &&
        logged.some(l => l.includes('not in a terminal (from its offer) - it runs somewhere by now')), [ot1, terms.length].join() + ' | ' + logged.join(' | '));
    // an offer nobody answers - hidden in the bell - and the user clicks again
    const plainAsk = stub.window.showInformationMessage;
    let letGo;
    // only the offer hangs; the busy word said beside it goes through
    const pendingAsk = () => { stub.window.showInformationMessage = (m, ...b) => m !== busyText ? new Promise(r => { letGo = () => r('Open in a terminal'); }) : plainAsk(m, ...b); };
    const busyText = ext._texts.terminalBusy({ title: 'started by chatq' });
    const termsBefore = terms.length;
    ext._terminalOffers.clear();
    reset();
    logged.length = 0;
    pendingAsk();
    const ot2 = ext._offerTerminal(req4(H.head));
    const ot3 = await ext._offerTerminal(req4(H.head, { title: 'started by chatq' }));
    check('a click while the offer is unanswered: the terminal at once - claude --resume in its folder and Claude home - and logged',
        ot3 === 'terminal' && terms.length === termsBefore + 1 && terms[termsBefore].shellPath === 'claude' && terms[termsBefore].shellArgs.join(' ') === '--resume ' + H.head &&
        terms[termsBefore].cwd === projA && terms[termsBefore].env.CLAUDE_CONFIG_DIR === home4 && logged.some(l => l.includes('clicked again while its offer was unanswered')),
        ot3 + ' ' + terms.length + ' | ' + logged.join(' | '));
    calls.length = 0;
    const ot4 = await ext._offerTerminal(req4(H.head));
    check('a third click, its terminal open: that terminal brought forward - no new one',
        ot4 === 'shown' && terms.length === termsBefore + 1 && calls.includes('terminal') && logged.some(l => l.includes('clicked again - its terminal brought forward')), ot4 + ' ' + terms.length + ' ' + calls.join());
    letGo();
    const ot2r = await ot2;
    check('the old offer answered later: nothing more - no second terminal, and no "began to run meanwhile"',
        ot2r === 'taken' && terms.length === termsBefore + 1 && !asked.includes(busyText) && logged.some(l => l.includes('after a click took it - nothing more')), ot2r + ' ' + terms.length + ' | ' + asked.join(' | '));
    check('and the offer gone: a new click offers afresh', ext._terminalOffers.size === 0);
    // the click finding the chat running by then: said once, the old offer silent
    ext._terminalOffers.clear();
    reset();
    reg4Put(999305, { sessionId: H.head });
    pendingAsk();
    const ot5 = ext._offerTerminal(req4(H.head, { title: 'started by chatq' }));
    const ot6 = await ext._offerTerminal(req4(H.head, { title: 'started by chatq' }));
    const sayBusy = asked.filter(m => m === busyText).length;
    letGo();
    const ot5r = await ot5;
    check('a click while the offer is unanswered and the chat running by then: no terminal, said once; the old offer answered later says nothing',
        ot6 === 'running' && terms.length === termsBefore + 1 && sayBusy === 1 && ot5r === 'taken' && asked.filter(m => m === busyText).length === 1, [ot6, ot5r, terms.length, sayBusy].join());
    fs.unlinkSync(path.join(reg4, '999305.json'));
    aliveSet.delete(999305);
    stub.window.showInformationMessage = plainAsk;
    // a console the overlay started a moment ago runs the chat, whatever the registry knows yet
    reset();
    const guardFile = ext._openConsoleFile(H.head);
    const putGuard = (x) => { fs.mkdirSync(path.dirname(guardFile), { recursive: true }); fs.writeFileSync(guardFile, JSON.stringify(Object.assign({ v: 1, sessionId: H.head, overlay: 1, child: 999306, at: new Date().toISOString() }, x))); };
    check('the guard\'s file: open-console, the chat id in lower case', guardFile === path.join(reloadData, 'open-console', H.head.toLowerCase() + '.json') && ext._openAnswerDir() === ansDir, guardFile);
    aliveSet.add(999306);
    putGuard({});
    const sg1 = ext._startTerminal(req4(H.head), 'x');
    const sg1Terms = terms.length;
    putGuard({ at: new Date(Date.now() - 3 * 60000).toISOString() });
    const sg2 = ext._startTerminal(req4(H.head), 'x');
    putGuard({ child: null });
    const sg3 = ext._startTerminal(req4(H.head), 'x');
    cleanAns();
    aliveSet.delete(999306);
    check('a console of the overlay under two minutes old, its process alive: running, no terminal; older, or no child yet: the terminal starts (the overlay\'s own guard keeps the launch to one)',
        sg1.how === 'running' && sg1Terms === termsBefore + 1 && sg2.how === 'terminal' && sg3.how === 'terminal' && terms.length === termsBefore + 3, [sg1.how, sg2.how, sg3.how, terms.length].join());
    // a line that cannot be written: left out still, so not opened
    const roFile = mkChat(dir4, G(0x300b), hidTail, 2 * MIN);
    fs.chmodSync(roFile, 0o444);
    reset();
    logged.length = 0;
    const ho5 = await ext._openTab(req4(G(0x300b)));
    fs.chmodSync(roFile, 0o666);
    check('a chat hidden by its tail whose line cannot be written: not opened - no blank tab - and said',
        ho5 === 'unmended' && !calls.includes(OPEN) && asked[0] === ext._texts.unmended({ title: 'hidden by its tail' }) &&
        fs.readFileSync(roFile, 'utf8') === hidTail, ho5 + ' ' + calls.join() + ' | ' + logged.join(' | '));
    // the picker: its request names the transcript it listed
    process.env.CLAUDE_CONFIG_DIR = home4;
    const chats4 = await ext._listChats(home4, folders);
    reset();
    claudeHere = true;
    Object.assign(titles, { [H.pick]: 'hidden by its tail' });
    const hp1 = await ext._acceptChat(chats4.find(c => c.sid === H.pick));
    reset();
    const hp2 = await ext._acceptChat(chats4.find(c => c.sid === H.head));
    await settle();
    claudeHere = false;
    check('the picker: a chat hidden by its tail listed again and opened; one hidden by its head not opened, the terminal offered',
        hp1 === 'new' && read4(H.pick).trimEnd().split('\n').pop().includes('"chatq-listed"') &&
        hp2 === 'unlistable' && !calls.includes(OPEN) && asked[0] === ext._texts.unlistable({ title: 'x' }), hp1 + ' ' + hp2 + ' ' + calls.join() + ' | ' + asked.join(' | '));
    delete stub.window.createTerminal;
    process.env.CLAUDE_CONFIG_DIR = noHome;
    aliveSet.clear();
    fs.rmSync(pk, { recursive: true, force: true });

    // --- a queued run where the chat's tab was: data/run-state -----------------
    // A tool folder of its own - run-state, the job, its prompt and its log,
    // and the answers written to run-ack - with the watched files' callbacks
    // kept, to be fired by hand, the watch panel made as VS Code makes it (a
    // tab of its own in its group), and PowerShell stood in for.
    {
        const setupMod = require(path.join(__dirname, '..', 'extension', 'setup.js'));
        const realWatchFile = fs.watchFile, realUnwatchFile = fs.unwatchFile;
        const fileCbs = [];
        fs.watchFile = (f, o, cb) => { fileCbs.push([f, cb]); };
        fs.unwatchFile = (f, cb) => { for (let i = fileCbs.length - 1; i >= 0; i--) if (fileCbs[i][0] === f && (!cb || fileCbs[i][1] === cb)) fileCbs.splice(i, 1); };
        const fire = (f) => { for (const [g, cb] of fileCbs.slice()) if (g === f) cb(); };
        const rt = path.join(dir, 'ext-run');
        fs.rmSync(rt, { recursive: true, force: true });
        const rdata = path.join(rt, 'data');
        for (const d of ['queue', 'logs']) fs.mkdirSync(path.join(rdata, d), { recursive: true });
        cfgVals['chatManager.folder'] = rt;
        claudeHere = true;
        const JOB = '20260928-101500-1111', JOB2 = '20260928-101600-2222';
        const RUNNER = 999501;
        aliveSet.add(process.pid);
        aliveSet.add(RUNNER);
        const jobF = path.join(rdata, 'queue', JOB + '.json'), logF = path.join(rdata, 'logs', JOB + '.jsonl');
        let rsN = 0;
        // handoverId as chatq gives it: a handover's own id, else null unless
        // the write passes the one before it
        const putRs = (x) => {
            const id = 'rs-' + (++rsN);
            const o = Object.assign({ id, kind: 'prompt', phase: 'handover', jobId: JOB, seq: 15,
                provider: 'claude', sessionId: SID, title: 'T', cwd: projA, home: null, hostPids: [process.pid], runnerPid: RUNNER, away: false, beside: null,
                log: logF, job: jobF, at: new Date().toISOString() }, x);
            if (!(x && 'handoverId' in x)) o.handoverId = o.phase === 'handover' ? id : null;
            fs.writeFileSync(path.join(rdata, 'run-state'), JSON.stringify(o));
            return id;
        };
        const putJob = (x, id) => fs.writeFileSync(path.join(rdata, 'queue', (id || JOB) + '.json'), JSON.stringify(Object.assign({ id: id || JOB, seq: 15,
            provider: 'claude', sessionId: SID, title: 'T', cwd: projA, kind: 'prompt', promptFile: '#15 T.md', state: 'running',
            startedAt: new Date(Date.now() - 60000).toISOString(), runnerPid: RUNNER, history: [] }, x)));
        fs.writeFileSync(path.join(rdata, 'queue', '#15 T.md'), '﻿<!-- chatq: prompt for \'T\' (claude). Everything after this comment is sent -->\n\nfix the parser\nand the tests\nline three\nline four');
        const ackOf = () => { try { return JSON.parse(fs.readFileSync(path.join(rdata, 'run-ack', process.pid + '.json'), 'utf8')); } catch (e) { return null; } };
        const ws = {};
        context.workspaceState = memo(ws);
        const recs = () => ext._handovers(context);
        const panels = [];
        stub.window.createWebviewPanel = (viewType, title, show, opts) => {
            const g = show.viewColumn === 2 ? group2 : group;
            const p = {
                viewType, title, show, opts, posted: [], revealed: [], disposed: false, active: false, viewColumn: g.viewColumn,
                webview: { html: '', postMessage(m) { p.posted.push(m); return Promise.resolve(true); }, onDidReceiveMessage(cb) { p.onMsg = cb; return { dispose() { } }; } },
                onDidDispose(cb) { p.onDispose = cb; return { dispose() { } }; },
                reveal(c, pf) { p.revealed.push([c, pf]); },
                dispose() {
                    if (p.disposed) return;
                    p.disposed = true;
                    calls.push('dispose:watch');
                    const s = slot(g), i = s.list.indexOf(p.tab);
                    if (i >= 0) s.list.splice(i, 1);
                    if (s.act.tab === p.tab) s.act.tab = s.list[0];
                    if (p.onDispose) p.onDispose();
                }
            };
            p.tab = { label: title, input: new TabInputWebview('mainThreadWebview-chatManager.watch'), group: g, panel: p };
            const s = slot(g);
            s.list.push(p.tab);
            s.act.tab = p.tab;
            calls.push('watch:' + show.viewColumn + (show.preserveFocus ? ':pf' : ''));
            panels.push(p);
            return p;
        };
        const sbItems = [];
        stub.window.createStatusBarItem = () => { const it = { text: '', shown: false, show() { this.shown = true; }, hide() { this.shown = false; }, dispose() { } }; sbItems.push(it); return it; };
        stub.StatusBarAlignment = { Left: 1, Right: 2 };
        // chatq-cli, as it would answer each word
        const cliAsks = [];
        const realAsk = setupMod._askCli, realIoRun = Object.assign({}, ext._overlayIo);
        const said = (json) => ({ why: '', json, exe: 'CLI', detail: '' });
        const answering = async (folder, args) => {
            cliAsks.push(args.join(' '));
            if (args[0] === 'hand-over') return said({ word: 'now' });
            if (args[0] === 'job-stop') return said({ said: 'cancelling' });
            return said({});
        };
        setupMod._askCli = answering;
        Object.assign(ext._overlayIo, { exists: () => true, platform: () => 'win32' });
        // a Claude home whose registry says what runs the chat
        const homeR = path.join(rt, 'home');
        const regR = regFill(path.join(homeR, 'sessions'), (pid) => ({ pid, sessionId: SID, cwd: projA, startedAt: Date.now(), status: 'idle', kind: 'interactive', entrypoint: 'claude-vscode' }));
        const runOnce = async () => { const r = await ext._onRunState(context); await settle(); return r; };
        const resetRun = () => {
            for (const v of [...ext._watchViews.values()]) v.panel.dispose();
            reset();
            logged.length = 0;
            answer = undefined;
            fs.rmSync(path.join(rdata, 'run-ack'), { recursive: true, force: true });
            ext._forgetRuns();
            for (const k of Object.keys(ws)) delete ws[k];
            panels.length = 0;
            cliAsks.length = 0;
            stub.window.state.focused = true;
            aliveSet.add(RUNNER);
            regR([]);
        };
        const rsT = { seq: 15, title: 'T' };

        // the handover: each answer, and what this window does
        resetRun();
        putJob({});
        const idOff = putRs({});
        frontTab();
        cfgVals['chatManager.watchRuns'] = false;
        const h1 = await runOnce();
        delete cfgVals['chatManager.watchRuns'];
        check('handover: chatManager.watchRuns off - answered off in run-ack/<this pid>.json by the handover\'s id; nothing closed, nothing opened',
            h1.acted === 'off' && ackOf().answer === 'off' && ackOf().id === idOff && calls.join() === '' && tabs.length === 1,
            JSON.stringify(h1) + ' ' + JSON.stringify(ackOf()) + ' ' + calls.join());
        resetRun();
        putJob({});
        putRs({});
        const h2 = await runOnce();
        const h2Calls = calls.join(), h2Asked = asked.slice(), h2Panel = panels[0];
        resetRun();
        putJob({});
        putRs({});
        tabs.push(claudeTab(SID, 'T'), claudeTab(SID2x, 'T'));
        active.tab = tabs[0];
        const h2b = await runOnce();
        check('handover: no tab here reads as the chat, or two do - unsure; its live view beside, the old view said stale; never editor.open, which would start a second process mid-run',
            h2.acted === 'unsure' && h2Calls === 'watch:-2:pf,warn' && h2Asked[0] === ext._texts.handoverStale(rsT) && !h2Calls.includes(OPEN) &&
            h2b.acted === 'unsure' && ackOf().answer === 'unsure' && !calls.some(c => c.startsWith('close:')) && !calls.includes(OPEN),
            h2Calls + ' / ' + calls.join() + ' ' + JSON.stringify(h2b));
        check('the watch panel: its own viewType, scripts on, its page kept while hidden, no local files at all; titled by the play mark, #15 and the chat\'s title',
            !!h2Panel && h2Panel.viewType === 'chatManager.watch' && h2Panel.opts.enableScripts === true && h2Panel.opts.retainContextWhenHidden === true &&
            Array.isArray(h2Panel.opts.localResourceRoots) && h2Panel.opts.localResourceRoots.length === 0 && h2Panel.title === '▶ #15 T' &&
            /script-src 'nonce-[A-Za-z0-9]+'/.test(h2Panel.webview.html), h2Panel && JSON.stringify([h2Panel.title, h2Panel.opts]));
        // in front of you, you here, the chat idle: closed all the same - no
        // wait for you to leave the tab, and no notice
        resetRun();
        putJob({});
        putRs({});
        frontTab();
        const h3 = await runOnce();
        const h3Calls = calls.join(), h3Asked = asked.slice(), h3Ack = ackOf(), h3Recs = recs();
        check('handover: its tab in front of you in a focused window, you here, the chat idle - closed all the same: its live view opened in its group first, then the tab closed; answered closing, no notice asked',
            h3.acted === 'closing' && h3Ack.answer === 'closing' && h3Calls === 'watch:1,close:T' && h3Asked.length === 0 && tabs.length === 1 && ext._isWatchTab(tabs[0]) &&
            h3Recs.length === 1 && h3Recs[0].jobId === JOB && h3Recs[0].wasVisible === true,
            h3Calls + ' ' + JSON.stringify([h3, h3Ack, h3Recs]));
        resetRun();
        putJob({});
        putRs({});
        frontTab();
        stub.window.state.focused = false;
        // a Show it offered here before and not taken: the view it was for
        // goes with the tab
        ext._unshown.set(SID, { id: 'h5-ran', kind: 'ran', sessionId: SID });
        const h5 = await runOnce();
        const h5Calls = calls.join(), h5Recs = recs(), h5Unshown = ext._unshown.has(SID);
        resetRun();
        putJob({});
        putRs({ away: true });
        frontTab();
        const h5b = await runOnce();
        check('handover: the tab shown but nobody at it - its live view opened in its group first, then the tab closed; the record kept; away, in front of you - the same, the view taking the focus',
            h5.acted === 'closing' && h5Calls === 'watch:1:pf,close:T' && h5Recs.length === 1 && h5Recs[0].jobId === JOB && h5Recs[0].sessionId === SID &&
            h5Recs[0].viewColumn === 1 && h5Recs[0].wasVisible === true && !h5Recs[0].restored &&
            h5b.acted === 'closing' && calls.join() === 'watch:1,close:T' && tabs.length === 1 && ext._isWatchTab(tabs[0]),
            h5Calls + ' / ' + calls.join() + ' ' + JSON.stringify(h5Recs));
        check('handover: the tab closed forgets a Show it offered for it and not taken - the chat comes back from disk', !h5Unshown, String(h5Unshown));
        resetRun();
        putJob({});
        putRs({});
        tabs.push(claudeTab(SID, 'T'), note());
        active.tab = tabs[1];
        answer = 'Watch';
        const h6 = await runOnce();
        await settle();
        answer = undefined;
        check('handover: a tab behind others - closed, no live view put over what is shown there; said, and Watch opens it',
            h6.acted === 'closing' && calls.join() === 'close:T,ask,watch:1' && asked[0] === ext._texts.handedBack(rsT) && recs()[0].wasVisible === false,
            calls.join() + ' ' + asked.join(' | '));
        resetRun();
        regR([[999601, { status: 'busy' }]]);
        putJob({});
        putRs({ home: homeR });
        frontTab();
        stub.window.state.focused = false;
        const h7 = await runOnce();
        const h7Calls = calls.join();
        const h7Ack = ackOf();
        resetRun();
        putJob({});
        putRs({ hostPids: [999991] });
        frontTab();
        const h7b = await runOnce();
        const h7bAck = ackOf();
        resetRun();
        putJob({ state: 'failed' });
        putRs({});
        frontTab();
        const h7c = await runOnce();
        check('handover: the chat working by the registry - in-use, nothing said; another window\'s handover, or one whose job is not running - not answered here, nothing done',
            h7.acted === 'in-use' && h7Calls === '' && h7b.acted === null && h7bAck === null && h7c.acted === null && ackOf() === null && calls.join() === '',
            [h7Calls, JSON.stringify([h7, h7b, h7c])].join(' '));
        check('handover: in-use for the chat working carries its reason (why: working); a tab in front with the chat idle is answered closing, with no reason',
            h7Ack && h7Ack.answer === 'in-use' && h7Ack.why === 'working' && h3Ack.answer === 'closing' && !('why' in h3Ack), JSON.stringify([h7Ack, h3Ack]));
        // no handover at all: a background command the chat started still
        // runs, and the watcher runs beside its tab - closing it would end
        // that command
        resetRun();
        putJob({});
        const hbId = putRs({ phase: 'running', beside: 'background', handoverId: null });
        frontTab();
        const hb = await runOnce();
        const hbCalls = calls.join(), hbAsked = asked.slice();
        // the same write looked at again, as the timer does: nothing more
        const hbAgain = await runOnce();
        const hbAgainCalls = calls.join();
        // the job back in the queue at the limit, and run again beside the
        // tab: a new run, said again - its live view, open already, left
        putRs({ phase: 'running', beside: 'background', handoverId: null });
        const hb2 = await runOnce();
        check('a run beside its tab, for a background command the chat runs: the tab left open, its live view beside it, the old view said stale - once a run, and again for the job\'s next run',
            hb.acted === 'beside' && hbCalls === 'watch:-2:pf,warn' && hbAsked[0] === ext._texts.besideStale(rsT) && tabs.some(t => ext._isClaudeTab(t) && t.label === 'T') &&
            !hbCalls.includes('close:') && ackOf() === null && hbAgain.acted === null && hbAgainCalls === hbCalls &&
            hb2.acted === 'beside' && calls.join() === hbCalls + ',warn' && ext._runOf({ id: hbId, handoverId: null }) === hbId,
            hbCalls + ' / ' + calls.join() + ' ' + JSON.stringify([hb, hbAgain, hb2]));

        // A job answered in-use because its chat works (why: working): the
        // watcher waits it out ('turn'); when the turn ends its wait is cleared
        // at once and the watcher poked - once, whatever the front. (A tab in
        // front with the chat idle is no wait: it is closed.)
        const waiting = () => putJob({ state: 'queued', deferWhy: 'turn', deferUntil: new Date(Date.now() + 60000).toISOString() });
        const workFront = async () => { resetRun(); regR([[999601, { status: 'busy' }]]); putJob({}); putRs({ home: homeR }); frontTab(); return runOnce(); };
        const turnEnds = () => regR([[999601, { status: 'idle' }]]);
        const lt1 = await workFront();
        waiting();
        ext._leftTabs();
        await settle();
        const lt1Busy = cliAsks.length;
        turnEnds();
        ext._leftTabs();
        await settle();
        ext._leftTabs();
        await settle();
        const lt1Ps = cliAsks.slice(), lt1Log = logged.filter(l => /its chat works no more/.test(l)).length;
        check('a job in-use because its chat works, its tab in front: no poke while it works; the turn ended - its wait cleared and the watcher poked once, two events or more',
            lt1.acted === 'in-use' && lt1Busy === 0 && lt1Ps.length === 1 && lt1Ps[0] === 'hand-over --job ' + JOB &&
            lt1Log === 1, JSON.stringify(lt1) + ' ' + lt1Busy + ' ' + lt1Ps.join(' | ') + ' ' + lt1Log);
        // the job no longer queued: nothing run
        await workFront();
        putJob({ state: 'done' });
        turnEnds();
        ext._leftTabs();
        await settle();
        const lt3Ps = cliAsks.length;
        // its tab gone: the poke all the same
        await workFront();
        waiting();
        turnEnds();
        tabs.length = 0;
        ext._leftTabs();
        await settle();
        const lt3bPs = cliAsks.length;
        // an answer other than in-use drops the entry: no stale poke
        await workFront();
        turnEnds();
        putRs({ home: homeR });
        const lt3c = await runOnce();
        waiting();
        cliAsks.length = 0;
        ext._leftTabs();
        await settle();
        const lt3cPs = cliAsks.length;
        check('a job in-use because its chat works: no more queued - nothing run; its tab gone - the poke; a later answer other than in-use - the entry dropped, no poke',
            lt3Ps === 0 && lt3bPs === 1 && lt3c.acted === 'closing' && lt3cPs === 0, [lt3Ps, lt3bPs, lt3c.acted, lt3cPs].join());
        // working now: in-use whatever the front; the poke at its turn's end
        resetRun();
        regR([[999601, { status: 'busy' }]]);
        putJob({});
        putRs({ home: homeR });
        frontTab();
        const lt4 = await runOnce();
        // the watcher's word for an in-use answered with why working
        putJob({ state: 'queued', deferWhy: 'turn', deferUntil: new Date(Date.now() + 60000).toISOString() });
        stub.window.state.focused = false;
        ext._leftTabs();
        await settle();
        const lt4Ps = cliAsks.length;
        regR([[999601, { status: 'idle' }]]);
        ext._leftTabs();
        await settle();
        ext._leftTabs();
        await settle();
        check('a job in-use because its chat works now: no poke while it works, whatever the front; the turn ended - its wait cleared and the watcher poked, once',
            lt4.acted === 'in-use' && lt4Ps === 0 && cliAsks.length === 1 && logged.some(l => /its chat works no more - its wait cleared/.test(l)), JSON.stringify(lt4) + ' ' + lt4Ps + ' ' + cliAsks.length);
        regR([]);
        stub.window.state.focused = true;
        // a poke that fails: asked again, bounded, and only while the job
        // still waits for its chat's turn
        const wasRetry = ext._timing.pokeRetry;
        ext._timing.pokeRetry = 150;
        const failWith = (r) => { setupMod._askCli = async (folder, args) => { cliAsks.push(args.join(' ')); if (r === 'throw') throw new Error('timeout'); return r; }; };
        const lost = (why) => ({ why, json: null, exe: 'CLI', detail: why });
        const longer = () => new Promise(r => setTimeout(r, 700));
        const pokeWith = async (r) => {
            await workFront();
            waiting();
            turnEnds();
            failWith(r);
            cliAsks.length = 0;
            ext._leftTabs();
            await longer();
            return cliAsks.length;
        };
        const pk1 = await pokeWith(lost('failed'));
        const pk1Log = logged.some(l => /asking again \(2 of 2\)/.test(l)) && logged.some(l => /not asked again/.test(l));
        // the job moves on during the first failure, so before the next try
        // however slow the PC: no more tries
        await workFront();
        waiting();
        turnEnds();
        setupMod._askCli = async (folder, args) => { cliAsks.push(args.join(' ')); putJob({ state: 'done' }); return lost('timeout'); };
        cliAsks.length = 0;
        ext._leftTabs();
        await settle();
        await longer();
        const pk2 = cliAsks.length;
        // an answer that came: not asked again
        const pk3 = await pokeWith(said({ word: 'now' }));
        // no program, a blocked one, an older one: once, never again
        const pk4 = [await pokeWith(lost('missing')), await pokeWith(lost('blocked')), await pokeWith(lost('old'))];
        setupMod._askCli = answering;
        ext._timing.pokeRetry = wasRetry;
        stub.window.state.focused = true;
        check('a failed poke: asked again twice, then given up (3 in all); the job gone on - not asked again; an answer - once; no program, blocked or older - once',
            pk1 === 3 && pk1Log && pk2 === 1 && pk3 === 1 && pk4.join() === '1,1,1',
            [pk1, pk2, pk3, pk4].join());
        // the turn ended before the watcher wrote the wait: kept, looked at
        // again, and the poke once the wait is there
        await workFront();
        putJob({ state: 'queued' });
        turnEnds();
        ext._leftTabs();
        await settle();
        const lt6Ps = cliAsks.length;
        waiting();
        ext._leftTabs();
        await settle();
        const lt6b = cliAsks.length;
        // past leftGrace with no wait written: dropped, nothing run
        await workFront();
        putJob({ state: 'queued' });
        turnEnds();
        const wasGrace = ext._timing.leftGrace;
        ext._timing.leftGrace = 0;
        ext._leftTabs();
        await settle();
        ext._timing.leftGrace = wasGrace;
        waiting();
        ext._leftTabs();
        await settle();
        check('a job in-use because its chat works, the turn ended before the watcher wrote its wait: looked at again, the poke once the wait is there; past leftGrace - dropped',
            lt6Ps === 0 && lt6b === 1 && cliAsks.length === 0, [lt6Ps, lt6b, cliAsks.length].join());
        stub.window.state.focused = true;
        // the events themselves, as watchTabs hears them: the tabs, the
        // groups, the window's focus - each one brings the look
        const wasSettle = ext._timing.leftSettle;
        ext._timing.leftSettle = 30;
        const later = () => new Promise(r => setTimeout(r, 120));
        const fired = [];
        const hooks = [[stub.window.tabGroups, 'onDidChangeTabs'], [stub.window.tabGroups, 'onDidChangeTabGroups'], [stub.window, 'onDidChangeWindowState']];
        const fns = {};
        for (const [o, ev] of hooks) o[ev] = (fn) => { fns[ev] = fn; return { dispose() { } }; };
        const ctxL = { subscriptions: [] };
        ext._watchTabs(ctxL);
        for (const [, ev] of hooks) {
            await workFront();
            waiting();
            turnEnds();
            if (fns[ev]) fns[ev]();
            await later();
            fired.push(cliAsks.length);
        }
        for (const x of ctxL.subscriptions) x.dispose();
        for (const [o, ev] of hooks) delete o[ev];
        ext._timing.leftSettle = wasSettle;
        check('a job in-use because its chat works: each event of watchTabs - the tabs, the groups, the window - brings the look and its poke once the turn ended',
            fired.join() === '1,1,1', fired.join() + ' ' + Object.keys(fns).join());

        // the run's end: the chat put back
        const handOver = async (x) => {
            resetRun();
            putJob({});
            putRs(x || {});
            frontTab();
            stub.window.state.focused = false;
            await runOnce();
            return panels[0];
        };
        const endIt = async (job, rs) => {
            putJob(Object.assign({ state: 'done', endedAt: new Date().toISOString() }, job));
            putRs(Object.assign({ phase: 'ended', state: 'done' }, rs));
            calls.length = 0;
            openArgs.length = 0;
            asked.length = 0;
            const r = await runOnce();
            await drain();
            return r;
        };

        // A late answer: the watcher stopped listening - run-state moved on to
        // the run beside the tab, or the handover is older than the watcher
        // waits for answers. Nothing written, nothing closed, and no word that
        // the job waits: it runs.
        resetRun();
        putJob({});
        putRs({});
        const lateRs = ext._readRunState(JOB);
        putRs({ phase: 'running', beside: 'unsure', handoverId: lateRs.id });
        frontTab();
        const l1 = await ext._onHandover(context, lateRs);
        await settle();
        const l1Calls = calls.join();
        stub.window.state.focused = false;
        const l2 = await ext._onHandover(context, lateRs);
        await settle();
        const l2Calls = calls.join(), l2Tabs = tabs.length, l2Recs = recs().length;
        resetRun();
        putJob({});
        putRs({ at: new Date(Date.now() - 10000).toISOString() });
        frontTab();
        stub.window.state.focused = false;
        const l3 = await runOnce();
        check('handover: an answer come late - the watcher gone on beside the tab, or its handover older than it listens for - nothing written, no tab closed, no word that the job waits',
            l1 === 'late' && l1Calls === '' && l2 === 'late' && l2Calls === '' && l2Tabs === 1 && l2Recs === 0 &&
            l3.acted === 'late' && ackOf() === null && calls.join() === '' && tabs.length === 1 && logged.some(l => /late - the watcher went on without it/.test(l)),
            JSON.stringify([l1, l1Calls, l2, l2Calls, l3, calls.join(), ackOf()]));
        // the run beside this window's view of the chat: the handover unsure,
        // or timed out - the old view said stale, once a run: a write of
        // the same run - its handoverId - says nothing more
        resetRun();
        putJob({});
        // its handover gone by before this window looked
        const l4Id = putRs({});
        putRs({ phase: 'running', beside: 'unsure', handoverId: l4Id });
        frontTab();
        const l4 = await runOnce();
        const l4Calls = calls.join(), l4Asked = asked.slice();
        putRs({ phase: 'running', beside: 'unsure', handoverId: l4Id });
        const l5 = await runOnce();
        const pT = await handOver();
        const pTId = ext._readRunState(JOB).id;
        calls.length = 0;
        asked.length = 0;
        putRs({ phase: 'running', beside: 'timed-out', handoverId: pTId });
        const l6 = await runOnce();
        const l6Calls = calls.join(), l6Asked = asked.slice(), l6Kept = !!pT && !pT.disposed && pT.revealed.length === 0;
        resetRun();
        putJob({});
        const l7Id = putRs({});
        await runOnce();
        const l7Calls = calls.join();
        putRs({ phase: 'running', beside: 'unsure', handoverId: l7Id });
        const l7 = await runOnce();
        const l7After = calls.join();
        // that job back in the queue at the limit, then run again beside the
        // tab: its next run, a handover of its own - said again, the live
        // view open already left where it is (its handover gone by unseen)
        const l8Id = putRs({});
        putRs({ phase: 'running', beside: 'unsure', handoverId: l8Id });
        const l8 = await runOnce();
        check('a run beside its tab after a handover unsure or timed out: the old view said stale, its live view beside - one open already left where it is; once a run, the handover\'s own word counting',
            l4.acted === 'beside' && l4Calls === 'watch:-2:pf,warn' && l4Asked[0] === ext._texts.handoverStale(rsT) && l5.acted === 'said' &&
            l6.acted === 'beside' && l6Calls === 'warn' && l6Asked[0] === ext._texts.handoverStale(rsT) && l6Kept &&
            l7Calls === 'watch:-2:pf,warn' && l7.acted === 'said' && l7After === l7Calls,
            JSON.stringify([l4, l4Calls, l4Asked, l5, l6, l6Calls, l6Asked, l6Kept, l7Calls, l7, l7After]));
        check('and the same job run beside the tab again, after the limit: a new run - the old view said stale again',
            l8.acted === 'beside' && calls.join() === l7Calls + ',warn' && asked[asked.length - 1] === ext._texts.handoverStale(rsT),
            JSON.stringify([l8, calls.join()]));

        const p1 = await handOver();
        p1.active = true;
        const e1 = await endIt({});
        const e1Calls = calls.join(), e1Cols = openArgs.map(a => a[2]).join(), e1Recs = recs();
        const ranReq = { id: 'ran-e1', kind: 'ran', jobId: JOB, seq: 15, sessionId: SID, title: 'T', cwd: projA, hostPids: [process.pid], oldProcess: 'none', away: false, busy: false, at: new Date().toISOString() };
        asked.length = 0;
        calls.length = 0;
        const e1ran = await ext._offer(context, ranReq, file);
        check('the end: its live view in front - the chat opened in the view\'s place, loaded from disk, then the view closed; the record kept as put back',
            JSON.stringify(e1.restored) === '["new"]' && e1Calls === OPEN + ',' + UNLOCK + ',dispose:watch' && e1Cols === '1' && p1.disposed &&
            e1Recs.length === 1 && !!e1Recs[0].restored, e1Calls + ' ' + e1Cols + ' ' + JSON.stringify([e1, e1Recs]));
        check('and the run\'s own request after it, naming the job: taken as seen, nothing asked - the end already put the chat back',
            e1ran === 'handed over' && calls.join() === '' && asked.length === 0 && state['chatManagerReload.lastSeenId'] === 'ran-e1', e1ran + ' ' + calls.join());
        const e1again = await runOnce();
        check('and put back once: a later look does nothing more', JSON.stringify(e1again.restored) === '[]' && calls.join() === '', JSON.stringify(e1again));
        const p2 = await handOver();
        const e2 = await endIt({});
        // looked at before the next handover, whose start closes every view
        const e2Calls = calls.join(), e2Kept = !p2.disposed;
        const p3 = await handOver();
        const e3 = await endIt({}, { away: true });
        check('the end: its live view not in front, you here - the view stays, showing the end with Open chat; nobody at the PC - the chat in its place',
            JSON.stringify(e2.restored) === '["shown"]' && e2Calls === '' && e2Kept &&
            JSON.stringify(e3.restored) === '["new"]' && calls.join() === OPEN + ',' + UNLOCK + ',dispose:watch' && p3.disposed,
            e2Calls + ' / ' + calls.join() + ' ' + JSON.stringify([e2, e3]));
        const p4 = await handOver();
        p4.dispose();
        const e4 = await endIt({ state: 'failed', result: { reason: 'cancelled' } });
        check('the end, its live view closed already, you here: asked, Open chat - cancelled or failed alike', JSON.stringify(e4.restored) === '["asked"]' &&
            asked[0] === ext._texts.ranClosed(rsT) && !calls.includes(OPEN), calls.join() + ' ' + JSON.stringify(e4));
        // the watcher killed mid-run: run-state still says running
        const p5 = await handOver();
        p5.active = true;
        calls.length = 0;
        aliveSet.delete(RUNNER);
        const e5 = await runOnce();
        await drain();
        aliveSet.add(RUNNER);
        check('the end: a watcher that died mid-run - run-state still running, its runner gone - is an end too, and the chat put back',
            JSON.stringify(e5.restored) === '["new"]' && calls.join() === OPEN + ',' + UNLOCK + ',dispose:watch', calls.join() + ' ' + JSON.stringify(e5));
        // the limit mid-run: back in the queue - put back all the same, the
        // view saying when it goes on
        const p6 = await handOver();
        const e6 = await endIt({ state: 'queued', history: [{ at: 'x', state: 'queued', why: 'limited mid-run, continues at 14:05' }], result: { kind: 'limited' } }, { state: 'queued' });
        fire(jobF);
        const v6 = ext._watchViews.get(JOB);
        check('the end at the limit, the job back in the queue: put back as any end - the view says it stopped there, and when it goes on',
            JSON.stringify(e6.restored) === '["shown"]' && !!v6 && /stopped at the limit - back in the queue, continues at 14:05/.test(v6.head) && !p6.disposed &&
            v6.head.includes('data-act="open"'),
            JSON.stringify(e6) + ' ' + (v6 && v6.head));
        // a process holds the chat again by the end - opened mid-run
        await handOver({ home: homeR });
        regR([[999602, {}]]);
        ext._getVerdict = twoChecks(liveV({ oldProcess: 'held', outcome: 'held' }), endedV());
        const e7 = await endIt({}, { home: homeR });
        check('the end, a process holding the chat again by then: nothing opened beside it - Show it, which judges first',
            calls[0] === 'check:judge' && !calls.includes(OPEN) && calls.includes('warn'), calls.join() + ' ' + JSON.stringify(e7));
        regR([]);
        // A question left up in the notification centre holds nothing up: a
        // second job ends while the first one's waits, and its chat is put
        // back. stuck: what would wait on the question for good - 5 s, which
        // only a hang waits out: a look and three drains take some 170 ms,
        // and a busy machine once ran them past the 300 ms this had.
        const stuck = (p) => Promise.race([p, new Promise(r => setTimeout(() => r('stuck'), 5000))]);
        const pA = await handOver();
        pA.dispose();
        const infoWas = stub.window.showInformationMessage;
        let letGoA = null;
        stub.window.showInformationMessage = (m, ...b) => {
            calls.push('ask');
            asked.push(m);
            return m === ext._texts.ranClosed(rsT) ? new Promise(r => { letGoA = () => r(undefined); }) : Promise.resolve(undefined);
        };
        const qA = await stuck(endIt({}));
        const rsU = { jobId: JOB2, seq: 16, sessionId: SID2x, title: 'U' };
        putJob({ seq: 16, sessionId: SID2x, title: 'U' }, JOB2);
        putRs(rsU);
        tabs.push(claudeTab(SID2x, 'U'));
        active.tab = tabs[tabs.length - 1];
        const qB0 = await stuck(runOnce());
        const pB = panels[panels.length - 1];
        pB.active = true;
        putJob({ seq: 16, sessionId: SID2x, title: 'U', state: 'done' }, JOB2);
        putRs(Object.assign({ phase: 'ended', state: 'done' }, rsU));
        calls.length = 0;
        const qB = await stuck(runOnce().then(async r => { await drain(); return r; }));
        const qBCalls = calls.join();
        if (letGoA) letGoA();
        stub.window.showInformationMessage = infoWas;
        await settle();
        check('the end: a question left unanswered - the first job\'s "Open it again?" - holds up no later one: the second job\'s chat put back meanwhile, each record marked once handled',
            qA !== 'stuck' && JSON.stringify(qA.restored) === '["asked"]' && qB0 !== 'stuck' && qB0.acted === 'closing' &&
            qB !== 'stuck' && JSON.stringify(qB.restored) === '["new"]' && qBCalls === OPEN + ',' + UNLOCK + ',dispose:watch' && pB.disposed &&
            recs().length === 2 && recs().every(r => !!r.restored),
            JSON.stringify([qA, qB0, qB, qBCalls, recs()]));
        // A window started again: the watch panel of a run that ended while
        // it was away comes back through the serializer - maybe after the
        // first look at run-state, and a tab behind others only once shown.
        // The chat waits for its panel, and is put back as it comes.
        const p9 = await handOver();
        // the window gone: the panel's view with it, its tab left to come back
        p9.onDispose();
        ext._runClock.activatedAt = Date.now();
        const e9 = await endIt({});
        const e9Recs = recs(), e9Calls = calls.join();
        ext._runClock.activatedAt = 0;
        const e9b = await runOnce();
        tabs.splice(tabs.indexOf(p9.tab), 1);
        const pr9 = stub.window.createWebviewPanel('chatManager.watch', 'x', { viewColumn: 1 }, {});
        pr9.active = true;
        calls.length = 0;
        await ext._watchSerializer(context).deserializeWebviewPanel(pr9, { jobId: JOB });
        await drain();
        check('the end while the window was away: nothing put back before its watch panel is here - a moment after the start, and while its tab waits to come back - then, the panel back and in front, the chat in its place; marked only then',
            JSON.stringify(e9.restored) === '[]' && e9Calls === '' && e9Recs.length === 1 && !e9Recs[0].restored && JSON.stringify(e9b.restored) === '[]' &&
            calls.join() === OPEN + ',' + UNLOCK + ',dispose:watch' && pr9.disposed && !!recs()[0].restored,
            JSON.stringify([e9, e9Calls, e9Recs, e9b]) + ' ' + calls.join());
        // its panel closed before the window went: after the moment, asked
        const p9c = await handOver();
        p9c.dispose();
        ext._runClock.activatedAt = Date.now();
        const e9c = await endIt({});
        ext._runClock.activatedAt = 0;
        const e9d = await runOnce();
        check('and a run whose panel was closed before the window went: put back once the moment after the start is over - asked, the panel gone',
            JSON.stringify(e9c.restored) === '[]' && JSON.stringify(e9d.restored) === '["asked"]' && asked.includes(ext._texts.ranClosed(rsT)),
            JSON.stringify([e9c, e9d]));
        // its watch tab kept by VS Code but never shown again: the chat
        // waits for it tabHold from the run's end, not the record's two
        // days - then put back as for a closed view, the tab left
        const p9e = await handOver();
        p9e.onDispose();
        const e9e = await endIt({});
        const e9eRecs = recs();
        ext._timing.tabHold = 40;
        await new Promise(r => setTimeout(r, 60));
        const e9g = await runOnce();
        ext._timing.tabHold = 600000;
        check('a watch tab kept but never brought back: the chat waits for it tabHold from the run\'s end, then is put back as for a closed view - asked - the tab left where it is',
            JSON.stringify(e9e.restored) === '[]' && !e9eRecs[0].restored &&
            JSON.stringify(e9g.restored) === '["asked"]' && asked.includes(ext._texts.ranClosed(rsT)) && !!recs()[0].restored && tabs.includes(p9e.tab) &&
            logged.some(l => /its watch tab not brought back in 0 s - put back without it/.test(l)),
            JSON.stringify([e9e, e9g, recs()]) + ' ' + logged.join(' | '));
        // that tab shown after the put-back: VS Code brings its panel back,
        // which says how the run ended, with Open chat - nothing opened or
        // put back again
        tabs.splice(tabs.indexOf(p9e.tab), 1);
        const pr9e = stub.window.createWebviewPanel('chatManager.watch', 'x', { viewColumn: 1 }, {});
        calls.length = 0;
        asked.length = 0;
        await ext._watchSerializer(context).deserializeWebviewPanel(pr9e, { jobId: JOB });
        await drain();
        const v9e = ext._watchViews.get(JOB);
        check('and that tab shown after it: its panel back, saying how the run ended, with Open chat - nothing opened, asked or put back again',
            !!v9e && v9e.panel === pr9e && !pr9e.disposed && /class="state ok"/.test(v9e.head) && v9e.head.includes('data-act="open"') &&
            calls.join() === '' && asked.length === 0 && ext._tabWaits.size === 0,
            calls.join() + ' ' + (v9e && v9e.head));
        // the wait ends early: the tab shown before tabHold - its panel back
        // through the serializer - or closed; either way put back once, the
        // wait gone with it
        const p9h = await handOver();
        p9h.onDispose();
        const e9h = await endIt({});
        const e9hWait = ext._tabWaits.has(JOB);
        tabs.splice(tabs.indexOf(p9h.tab), 1);
        const pr9h = stub.window.createWebviewPanel('chatManager.watch', 'x', { viewColumn: 1 }, {});
        pr9h.active = true;
        calls.length = 0;
        await ext._watchSerializer(context).deserializeWebviewPanel(pr9h, { jobId: JOB });
        await drain();
        const e9hCalls = calls.join(), e9hWaitAfter = ext._tabWaits.has(JOB);
        const e9hAgain = await runOnce();
        check('a watch tab brought back before tabHold: the wait ends - the chat put back in the panel\'s place, once, nothing left waiting',
            JSON.stringify(e9h.restored) === '[]' && e9hWait && e9hCalls === OPEN + ',' + UNLOCK + ',dispose:watch' && pr9h.disposed &&
            !e9hWaitAfter && !!recs()[0].restored && JSON.stringify(e9hAgain.restored) === '[]',
            JSON.stringify([e9h, e9hWait, e9hCalls, e9hWaitAfter, e9hAgain]));
        const p9i = await handOver();
        p9i.onDispose();
        const e9i = await endIt({});
        const e9iWait = ext._tabWaits.has(JOB);
        // closed unshown: no panel to come back
        tabs.splice(tabs.indexOf(p9i.tab), 1);
        asked.length = 0;
        const e9j = await runOnce();
        const e9jAgain = await runOnce();
        check('a watch tab closed before tabHold: the wait ends - the chat put back as for a closed view, asked, once, nothing left waiting',
            JSON.stringify(e9i.restored) === '[]' && e9iWait && JSON.stringify(e9j.restored) === '["asked"]' && asked.includes(ext._texts.ranClosed(rsT)) &&
            !ext._tabWaits.has(JOB) && JSON.stringify(e9jAgain.restored) === '[]',
            JSON.stringify([e9i, e9iWait, e9j, e9jAgain]));
        // the clock: from the first look past restoreHold that finds the run
        // over - none while a window just started still waits on the
        // serializer
        const p9k = await handOver();
        p9k.onDispose();
        ext._runClock.activatedAt = Date.now();
        const e9k = await endIt({});
        const e9kWait = ext._tabWaits.has(JOB);
        ext._runClock.activatedAt = 0;
        const t9k = Date.now();
        const e9l = await runOnce();
        const e9lAt = ext._tabWaits.get(JOB);
        check('tabHold counts from the first look past restoreHold that finds the run over: no clock while a window just started waits, one set at the next look',
            JSON.stringify(e9k.restored) === '[]' && !e9kWait && JSON.stringify(e9l.restored) === '[]' && typeof e9lAt === 'number' && e9lAt >= t9k,
            JSON.stringify([e9k, e9kWait, e9l, e9lAt, t9k]));
        // a wait begun after one run of a job, the job run again - back in
        // the queue at the limit, then on - before the tab came back: the
        // next run's end waits tabHold of its own, not what is left of the
        // first
        const p9m = await handOver();
        p9m.onDispose();
        ext._timing.tabHold = 40;
        const e9m = await endIt({});
        const e9mWait = ext._tabWaits.has(JOB);
        putJob({});
        putRs({ phase: 'running' });
        await runOnce();
        const e9mRunWait = ext._tabWaits.has(JOB);
        await new Promise(r => setTimeout(r, 60));
        const e9n = await endIt({});
        const e9nWait = ext._tabWaits.has(JOB);
        await new Promise(r => setTimeout(r, 60));
        asked.length = 0;
        const e9o = await runOnce();
        ext._timing.tabHold = 600000;
        check('a job run again while its record waits on a watch tab: the wait starts over - the next run\'s end waits tabHold of its own, then is put back',
            JSON.stringify(e9m.restored) === '[]' && e9mWait && !e9mRunWait && JSON.stringify(e9n.restored) === '[]' && e9nWait &&
            JSON.stringify(e9o.restored) === '["asked"]' && asked.includes(ext._texts.ranClosed(rsT)),
            JSON.stringify([e9m, e9mWait, e9mRunWait, e9n, e9nWait, e9o]));

        // the status bar item
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        await runOnce();
        const item = sbItems[sbItems.length - 1] || {};
        const sb1 = [item.shown, item.text, item.tooltip, item.command, item.backgroundColor, item.accessibilityInformation];
        putJob({ permitWaiting: { tool: 'Bash', until: '2026-09-28T10:05:00Z' } });
        fire(jobF);
        await settle();
        const sb2 = [item.shown, item.text, item.tooltip, item.backgroundColor && item.backgroundColor.id, item.accessibilityInformation];
        putJob({});
        putRs({ phase: 'running', hostPids: [999991], cwd: path.resolve('/elsewhere') });
        await runOnce();
        const sb3 = item.shown;
        putRs({ phase: 'running', hostPids: [999991] });
        aliveSet.delete(RUNNER);
        await runOnce();
        const sb4 = item.shown;
        aliveSet.add(RUNNER);
        putRs({ phase: 'ended', hostPids: [999991] });
        await runOnce();
        check('status bar: a run into a chat of this window\'s folders - a play mark and "#15", a click watches it; waiting on the phone - a bell, in the warning colour; the words in the tooltip and the screen reader\'s label',
            sb1[0] === true && sb1[1] === '$(play-circle) #15' && sb1[2] === 'chatq #15 T - running - click to watch it live' && sb1[3] === 'chatManager.watchRun' && !sb1[4] && sb1[5].label === 'chatq #15 running' && sb2[4].label === 'chatq #15 waits for your answer' &&
            sb2[0] === true && sb2[1] === '$(bell) #15' && sb2[3] === 'statusBarItem.warningBackground' &&
            sb2[2] === 'chatq #15 T - waits for your answer on the phone: Bash, until ' + wv.hhmm('2026-09-28T10:05:00Z') + ' - click to watch it live',
            JSON.stringify([sb1, sb2]));
        check('status bar: none for another folder\'s run, for one whose watcher is gone, or once it ended', sb3 === false && sb4 === false && item.shown === false,
            [sb3, sb4, item.shown].join());

        // --- runs side by side: each job's own file ----------------------
        // data/run-states/<jobId>.json beside the slot, which holds the last
        // write of any job. A second job, JOB2, its chat SID2x, titled U.
        {
            const jobF2 = path.join(rdata, 'queue', JOB2 + '.json'), rsDirT = path.join(rdata, 'run-states');
            const iso = (ms) => new Date(ms).toISOString();
            const putJob2 = (x) => putJob(Object.assign({ seq: 17, sessionId: SID2x, title: 'U' }, x), JOB2);
            // as chatq writes it: the job's own file, and the slot unless slot is false
            const putRsOf = (jobId, x, slot) => {
                const id = 'rs-' + (++rsN), two = jobId === JOB2;
                const o = Object.assign({ id, kind: 'prompt', phase: 'running', jobId, seq: two ? 17 : 15, provider: 'claude', sessionId: two ? SID2x : SID, title: two ? 'U' : 'T',
                    cwd: projA, home: null, hostPids: [process.pid], runnerPid: RUNNER, away: false, beside: null, log: logF, job: jobFileOf(jobId), at: new Date().toISOString() }, x);
                if (!(x && 'handoverId' in x)) o.handoverId = o.phase === 'handover' ? id : null;
                fs.mkdirSync(rsDirT, { recursive: true });
                fs.writeFileSync(path.join(rsDirT, jobId + '.json'), JSON.stringify(o));
                if (slot !== false) fs.writeFileSync(path.join(rdata, 'run-state'), JSON.stringify(o));
                return id;
            };
            const jobFileOf = (id) => path.join(rdata, 'queue', id + '.json');
            const twoRuns = () => {
                resetRun();
                fs.rmSync(rsDirT, { recursive: true, force: true });
                putJob({});
                putJob2({});
                putRsOf(JOB, {});
                putRsOf(JOB2, {});
            };
            const elsewhere = path.resolve('/elsewhere');
            const SID3 = '44444444-4444-4444-8444-444444444444';

            // the union reader: a file and the slot of one job, the later by its at
            resetRun();
            fs.rmSync(rsDirT, { recursive: true, force: true });
            putJob({});
            putJob2({});
            const t0 = Date.now();
            putRsOf(JOB, { at: iso(t0 - 5000) }, false);
            putRsOf(JOB2, { at: iso(t0) });
            const u1 = ext._readRunStates();
            // another job's write took the slot and the slot is newer than JOB's file: its end
            // (an older watcher writes only the slot); JOB2's own file still holds its run
            putRs({ jobId: JOB, phase: 'ended', at: iso(t0 + 1000) });
            const u2 = ext._readRunStates();
            // the file newer than the slot: the file's
            putRsOf(JOB, { phase: 'ended', at: iso(t0 + 2000) }, false);
            putRs({ jobId: JOB, phase: 'running', at: iso(t0 + 500) });
            const u3 = ext._readRunStates();
            check('run-states: one entry for each job, the job\'s own file and the slot - the slot only where it is later, its job\'s file kept where the slot names another',
                u1.size === 2 && u1.get(JOB.toLowerCase()).phase === 'running' && u1.get(JOB2.toLowerCase()).phase === 'running' &&
                u2.size === 2 && u2.get(JOB.toLowerCase()).phase === 'ended' && u2.get(JOB2.toLowerCase()).phase === 'running' &&
                u3.get(JOB.toLowerCase()).phase === 'ended' && ext._readRunState(JOB).phase === 'ended' && ext._readRunState(JOB2).phase === 'running',
                JSON.stringify([...u1.values()].map(r => r.phase)) + ' ' + JSON.stringify([...u2.values()].map(r => r.phase)) + ' ' + JSON.stringify([...u3.values()].map(r => r.phase)));
            // a job gone: its file removed, the slot names another: nothing of it; its job file gone: no run
            fs.rmSync(path.join(rsDirT, JOB + '.json'));
            putRs({ jobId: JOB2, phase: 'running', at: iso(t0 + 3000) });
            const u4 = ext._readRunStates();
            const u4b = ext._readRunState(JOB);
            fs.writeFileSync(path.join(rsDirT, 'junk.json'), '{');
            fs.writeFileSync(path.join(rsDirT, 'notes.txt'), JSON.stringify({ id: 'x', phase: 'running', jobId: 'notes' }));
            fs.writeFileSync(path.join(rsDirT, 'odd.json'), JSON.stringify({ id: 'x', phase: 'bogus', jobId: 'odd' }));
            fs.writeFileSync(path.join(rsDirT, 'bad.json'), JSON.stringify({ id: 'x', phase: 'running', jobId: '../../x' }));
            const u5 = [...ext._readRunStates().keys()];
            fs.rmSync(jobF2);
            const u6 = ext._liveRunFor(SID2x);
            putJob2({});
            check('run-states: a job whose file is gone is gone, the slot naming it or not; files that are no run-state - broken, not .json, of no phase, of no job id - are left out; a run whose job file is gone is none',
                u4.size === 1 && u4.has(JOB2.toLowerCase()) && u4b === null && u5.length === 1 && u5[0] === JOB2.toLowerCase() && u6 === null,
                JSON.stringify([[...u4.keys()], u4b, u5, u6]));

            // one chat, one run: each chat's own, whichever job wrote last
            twoRuns();
            const lr1 = ext._liveRunFor(SID), lr2 = ext._liveRunFor(SID2x), lr3 = ext._liveRunFor(SID3);
            check('liveRunFor: each chat\'s own run from its own job\'s state - the slot holds only the last write - and none for a chat no run goes into',
                !!lr1 && lr1.jobId === JOB && lr1.phase === 'running' && !!lr2 && lr2.jobId === JOB2 && lr3 === null,
                JSON.stringify([lr1 && lr1.jobId, lr2 && lr2.jobId, lr3]));

            // the status bar: the runs of this window
            await runOnce();
            const m1 = [item.shown, item.text, item.tooltip];
            const wBoth = [jobF, jobF2].every(f => fileCbs.some(([g]) => g === f));
            putJob2({ permitWaiting: { tool: 'Bash', until: '2026-09-28T10:05:00Z' } });
            fire(jobF2);
            await settle();
            const m2 = [item.text, item.backgroundColor && item.backgroundColor.id];
            putJob({ permitWaiting: { tool: 'Edit' } });
            fire(jobF);
            await settle();
            const m3 = item.text;
            putRsOf(JOB2, { cwd: elsewhere });
            await runOnce();
            const m4 = [item.text, fileCbs.some(([g]) => g === jobF2)];
            putRsOf(JOB2, {});
            putJob({ state: 'done' });
            putJob2({});
            putRsOf(JOB, { phase: 'ended', state: 'done' });
            await runOnce();
            const m5 = [item.text, item.backgroundColor, fileCbs.some(([g]) => g === jobF), fileCbs.some(([g]) => g === jobF2)];
            putJob2({ state: 'done' });
            putRsOf(JOB2, { phase: 'ended', state: 'done' });
            await runOnce();
            check('status bar: several runs of this window - "#15 #17", the tooltip listing them; one waiting on the phone - its seq alone, in the warning colour; two - both',
                m1[0] === true && m1[1] === '$(play-circle) #15 #17' && m1[2] === 'chatq #15 T - running\nchatq #17 U - running\nclick to pick one to watch live' &&
                m2[0] === '$(bell) #17' && m2[1] === 'statusBarItem.warningBackground' && m3 === '$(bell) #15 #17',
                JSON.stringify([m1, m2, m3]));
            check('status bar: another folder\'s run is not counted and its job file not watched; a run that ended leaves it and its job file unwatched, the other goes on; none left - hidden',
                m4[0] === '$(bell) #15' && m4[1] === false && m5[0] === '$(play-circle) #17' && !m5[1] && m5[2] === false && m5[3] === true && item.shown === false,
                JSON.stringify([m4, m5, item.shown]));
            check('the run\'s job file watched for each run of this window, both at once', wBoth, String(wBoth));

            // Watch the running queued prompt: a pick of this window's runs
            twoRuns();
            const qpWas = stub.window.showQuickPick;
            let qpItems = null, qpOpts = null, qpPick = JOB2;
            stub.window.showQuickPick = async (items, o) => { qpItems = items; qpOpts = o; return qpPick ? items.find(i => i.rs.jobId === qpPick) : undefined; };
            const wp1 = await ext._watchRun();
            const wp1Views = [ext._watchViews.has(JOB), ext._watchViews.has(JOB2)];
            const wp1Items = qpItems.map(i => i.label), wp1Opts = qpOpts.placeHolder;
            qpPick = null;
            const wp2 = await ext._watchRun();
            putRsOf(JOB2, { cwd: elsewhere });
            qpItems = null;
            const wp3 = await ext._watchRun();
            if (qpWas) stub.window.showQuickPick = qpWas; else delete stub.window.showQuickPick;
            check('Watch the running queued prompt: two runs of this window - a pick of them, and the one picked opened; none picked - nothing opened; one of this window\'s - its own, no pick',
                wp1 === 'watch' && wp1Views[1] === true && wp1Views[0] === false && wp1Items.join() === '#15 T,#17 U' && wp1Opts === ext._texts.pickRun &&
                wp2 === 'none' && wp3 === 'watch' && qpItems === null && ext._watchViews.has(JOB),
                JSON.stringify([wp1, wp1Views, wp1Items, wp2, wp3, qpItems]));

            // a handover of two jobs in one window, one after the other: each
            // answered by its own state, the slot having moved on to the next
            resetRun();
            fs.rmSync(rsDirT, { recursive: true, force: true });
            putJob({});
            putJob2({});
            frontTab();
            stub.window.state.focused = false;
            const idA = putRsOf(JOB, { phase: 'handover' });
            const hA = await runOnce();
            const ackA = ackOf();
            putRsOf(JOB, { phase: 'running', handoverId: idA });
            tabs.push(claudeTab(SID2x, 'U'));
            const idB = putRsOf(JOB2, { phase: 'handover' });
            const hB = await runOnce();
            const ackB = ackOf();
            await settle();
            check('handover of two jobs in one window, one after the other: each closes its own chat\'s tab, answered with its own handover\'s id, both kept to be put back',
                hA.acted === 'closing' && ackA.id === idA && hB.acted === 'closing' && ackB.id === idB && calls.includes('close:T') && calls.includes('close:U') &&
                recs().map(r => r.jobId).join() === JOB + ',' + JOB2,
                JSON.stringify([hA, hB, ackA, ackB]) + ' ' + calls.join() + ' ' + JSON.stringify(recs().map(r => r.jobId)));
            // the first one's run ends, the second's goes on: only the first put back
            putJob({ state: 'done', endedAt: new Date().toISOString() });
            putRsOf(JOB, { phase: 'ended', state: 'done' });
            calls.length = 0;
            const eA = await runOnce();
            await drain();
            const rA = recs().find(r => r.jobId === JOB), rB = recs().find(r => r.jobId === JOB2);
            check('handover of two jobs: one run ends - its chat put back, the other\'s record left waiting for its own run',
                eA.restored.length === 1 && !!rA.restored && !rB.restored, JSON.stringify([eA, rA, rB]));
            putJob2({ state: 'done' });
            putRsOf(JOB2, { phase: 'ended', state: 'done' });
            await runOnce();
            await drain();

            // the folder watched, and polled where it does not fire
            fs.rmSync(rsDirT, { recursive: true, force: true });
            const pollWas = ext._timing.runPoll;
            ext._timing.runPoll = 30;
            let looks = 0;
            const stopWatch = ext._watchRunStates(() => { looks++; });
            const wait = (ms) => new Promise(r => setTimeout(r, ms));
            await wait(100);
            const l0 = looks;
            putRsOf(JOB, {}, false);
            await wait(250);
            const l1 = looks;
            fs.writeFileSync(path.join(rsDirT, JOB + '.json'), JSON.stringify({ id: 'x', phase: 'ended', jobId: JOB, at: new Date().toISOString(), pad: 'x'.repeat(40) }));
            await wait(250);
            const l2 = looks;
            stopWatch();
            fs.writeFileSync(path.join(rsDirT, JOB + '.json'), JSON.stringify({ id: 'y', phase: 'ended', jobId: JOB, at: new Date().toISOString() }));
            await wait(150);
            ext._timing.runPoll = pollWas;
            check('run-states: nothing while the folder is not there, a look once a run makes it, another as its file changes, none once stopped',
                l0 === 0 && l1 > l0 && l2 > l1 && looks === l2, [l0, l1, l2, looks].join());
            fs.rmSync(rsDirT, { recursive: true, force: true });
            resetRun();
        }

        // the panel itself: the log, the page's messages, its buttons
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        fs.writeFileSync(logF, wLines.join('\n'));
        const wv1 = ext._openWatch(JOB, {});
        const pw1 = panels[0];
        const wv1b = ext._openWatch(JOB, { viewColumn: 1 });
        pw1.onMsg({ type: 'ready' });
        await settle();
        const first = pw1.posted[0] || {};
        check('the panel: one per job - a second open brings it forward; once the page is ready, every row, the header, the pinned todo',
            panels.length === 1 && wv1b === wv1 && pw1.revealed.length === 1 && first.reset === true && first.rows.length === wItems.length &&
            first.running === true && first.pin === 'Now: Fixing the parser (3/4)' && first.head.includes('#15 · T') &&
            first.head.includes('fix the parser\nand the tests\nline three') && !first.head.includes('line four') && !first.head.includes('chatq:'),
            JSON.stringify([panels.length, first.reset, first.rows && first.rows.length, first.pin, first.head]));
        // the log's last line ended already: the newline written first comes
        // as a blank line of its own, which makes no row and sends nothing
        fs.appendFileSync(logF, '\n{"type":"assistant","message":{"content":[{"type":"text","text":"more');
        fire(logF);
        const nPart = pw1.posted.length;
        fs.appendFileSync(logF, ' to come"}]}}\n');
        fire(logF);
        const next = pw1.posted[pw1.posted.length - 1] || {};
        check('the panel: the log tailed - a line not yet whole is not shown; once it is, that row alone goes to the page',
            nPart === 1 && pw1.posted.length === 2 && !next.reset && next.rows.length === 1 && next.rows[0].html.includes('more to come'),
            nPart + ' ' + pw1.posted.length + ' ' + JSON.stringify(next.rows));
        // the first read of a long log: its last part only
        putJob({}, JOB2);
        const longLines = [];
        for (let i = 0; i < 20; i++) longLines.push(JSON.stringify({ type: 'assistant', message: { content: [{ type: 'text', text: 'row ' + i + ' ' + 'x'.repeat(60) }] } }));
        fs.writeFileSync(path.join(rdata, 'logs', JOB2 + '.jsonl'), longLines.join('\n') + '\n');
        ext._watchIo.firstRead = 500;
        const wv2 = ext._openWatch(JOB2, {});
        ext._watchIo.firstRead = 2 * 1024 * 1024;
        const texts2 = wv2.parser.items.map(i => i.text);
        check('the panel: a long log read from its last part - the line cut in two left out - and the header says so',
            wv2.cut === true && texts2.length > 0 && texts2.length < 20 && /^row 19 /.test(texts2[texts2.length - 1]) && texts2.every(t => /^row \d+ x+$/.test(t)) &&
            wv2.head.includes('the log\'s last 2 MB'), texts2.length + ' ' + wv2.head);
        // the watcher runs one job at a time: the long log's job is over, or
        // it would read as a second run going into the chat (runningJobFor)
        putJob({ state: 'done' }, JOB2);
        // A job set running before run-state says so - the seconds of its
        // handover: taken for the run going in, so nothing opens the chat
        {
            const JOB3 = '20260928-101700-3333', DEAD = 999599;
            const t0 = Date.now();
            // the block's own job alone runs meanwhile; JOB as it was after
            const jobWas = fs.readFileSync(jobF);
            putJob({ state: 'done' });
            putRs({ phase: 'ended', jobId: JOB, at: new Date(t0 - 30000).toISOString() });
            putJob({ seq: 17, state: 'running', startedAt: new Date(t0 - 5000).toISOString() }, JOB3);
            const gap = ext._liveRunFor(SID);
            aliveSet.delete(DEAD);
            putJob({ seq: 17, state: 'running', runnerPid: DEAD }, JOB3);
            const deadRunner = ext._liveRunFor(SID);
            putJob({ seq: 17, state: 'running', startedAt: new Date(t0 - 60000).toISOString() }, JOB3);
            putRs({ phase: 'ended', jobId: JOB3, at: new Date(t0 - 30000).toISOString() });
            const behind = ext._liveRunFor(SID);
            putJob({ seq: 17, state: 'running', startedAt: new Date(t0 - 5000).toISOString() }, JOB3);
            const retry = ext._liveRunFor(SID);
            const other = ext._liveRunFor(SID2x);
            putJob({ seq: 17, state: 'done' }, JOB3);
            fs.writeFileSync(jobF, jobWas);
            check('a job set running before run-state says so - its handover\'s seconds - is the run going in; not with its watcher gone, not a file behind a run-state end of that job, though a later try of it is; not for another chat',
                !!gap && gap.jobId === JOB3 && gap.seq === 17 && deadRunner === null && behind === null && !!retry && retry.jobId === JOB3 && other === null,
                JSON.stringify([gap, deadRunner, behind, retry, other]));
        }
        // Cancel: VS Code's own modal, then chatq-cli job-stop
        const warnWas = stub.window.showWarningMessage;
        const modal = [];
        stub.window.showWarningMessage = async (m, ...b) => { modal.push(b[0]); return warnWas(m, ...b); };
        warnAnswer = undefined;
        cliAsks.length = 0;
        const c1 = await ext._onWatchMessage(wv1, { type: 'cancel' });
        const c1Ps = cliAsks.length;
        warnAnswer = 'Stop the run';
        const c2 = await ext._onWatchMessage(wv1, { type: 'cancel' });
        const c2Asks = cliAsks.slice();
        setupMod._askCli = async () => ({ why: 'blocked', json: null, exe: 'C:\\t\\chatq-cli.exe', code: 'EPERM', detail: 'spawn EPERM' });
        const c3 = await ext._onWatchMessage(wv1, { type: 'cancel' });
        const c3Said = modal[modal.length - 1];
        setupMod._askCli = answering;
        stub.window.showWarningMessage = warnWas;
        warnAnswer = undefined;
        check('the panel: Cancel asks in a modal of VS Code\'s own - not now stops nothing; Stop the run asks job-stop for that job, as the console\'s Stop does; a blocked program is said',
            c1 === 'kept' && c1Ps === 0 && modal.slice(0, 2).every(o => o && o.modal === true) && c2 === 'cancelling' &&
            c2Asks.join() === 'job-stop --job ' + JOB && c3 === 'failed' && c3Said === undefined, [c1, c2, c3].join() + ' ' + c2Asks.join(' | '));
        calls.length = 0;
        const lg = await ext._onWatchMessage(wv1, { type: 'log' });
        check('the panel: Log opens the job\'s log', lg === 'log' && calls.join() === 'vscode.open', calls.join());
        // the end, and Open chat: in the view's place
        putJob({ state: 'done' });
        fire(jobF);
        const endHead = wv1.head;
        calls.length = 0;
        openArgs.length = 0;
        const oc = await ext._onWatchMessage(wv1, { type: 'open' });
        await drain();
        check('the panel: once the run ended, Open chat, no Cancel - the chat opened in the view\'s place, and the view closed',
            endHead.includes('data-act="open"') && !endHead.includes('data-act="cancel"') && oc === 'new' && calls.join() === OPEN + ',' + UNLOCK + ',dispose:watch' &&
            openArgs[0][2] === 1 && pw1.disposed && !ext._watchViews.has(JOB), oc + ' ' + calls.join() + ' ' + endHead);
        putJob({ state: 'done', provider: 'codex' });
        const wvc = ext._openWatch(JOB, {});
        const occ = await ext._onWatchMessage(wvc, { type: 'open' });
        check('the panel: no Open chat for a Codex chat, which no Claude tab shows', occ === 'none' && !wvc.head.includes('data-act="open"'), occ + ' ' + wvc.head);
        // a continue sends "continue", not its prompt file; a prompt file
        // named with a path is never read
        putJob({ kind: 'continue' });
        fire(jobF);
        const contHead = wvc.head;
        check('the panel: a continue headed as one - never its prompt file; a prompt file naming a path is not read',
            /continue \(after the limit\)/.test(contHead) && !contHead.includes('fix the parser') &&
            ext._promptOf({ kind: 'prompt', retryAs: 'continue', promptFile: '#15 T.md' }) === 'continue (after the limit)' &&
            ext._promptOf({ kind: 'prompt', promptFile: '..\\..\\x.md' }) === '' && ext._promptOf({ kind: 'prompt', promptFile: '#15 T.md' }).startsWith('fix the parser'),
            contHead);
        // a pasted log line of megabytes: the header goes to the page with
        // every row the log gains
        const promptHead = '<!-- chatq: prompt for \'T\' (claude). Everything after this comment is sent -->\n\n';
        fs.writeFileSync(path.join(rdata, 'queue', '#16 big.md'), promptHead + '{"k":"' + 'v'.repeat(2 * 1024 * 1024) + '"}\nsecond\n');
        fs.writeFileSync(path.join(rdata, 'queue', '#17 wide.md'), promptHead + 'first ' + 'u'.repeat(500) + '\nsecond ' + 'w'.repeat(500) + '\nthird\nfourth\n');
        const readWas = fs.readSync;
        let promptRead = 0;
        fs.readSync = function () { const n = readWas.apply(fs, arguments); promptRead += n; return n; };
        let bigPrompt;
        try { bigPrompt = ext._promptOf({ kind: 'prompt', promptFile: '#16 big.md' }); } finally { fs.readSync = readWas; }
        const wideLines = ext._promptOf({ kind: 'prompt', promptFile: '#17 wide.md' }).split('\n');
        check('the panel: a prompt of megabytes on one line - only the file\'s first few KB read, and each of its first lines cut at 300 characters',
            bigPrompt === '{"k":"' + 'v'.repeat(294) + '...' && promptRead > 0 && promptRead <= ext._promptIo.bytes &&
            wideLines.length === 3 && wideLines[0] === 'first ' + 'u'.repeat(294) + '...' && wideLines[1] === 'second ' + 'w'.repeat(293) + '...' && wideLines[2] === 'third',
            promptRead + ' ' + String(bigPrompt).length + ' ' + wideLines.map(l => l.length).join());
        check('openCall: a column given - the one the chat is put back in - goes to editor.open',
            JSON.stringify(ext._openCall(SID, 2)) === JSON.stringify([OPEN, SID, null, 2, null, false, { programmatic: 'pin-to-panel' }]), JSON.stringify(ext._openCall(SID, 2)));
        // a window reload brings the panel back, by the job id in its state
        resetRun();
        putJob({});
        const ser = ext._watchSerializer();
        const pr = stub.window.createWebviewPanel('chatManager.watch', 'x', { viewColumn: 1 }, {});
        await ser.deserializeWebviewPanel(pr, { jobId: JOB });
        const pbad = stub.window.createWebviewPanel('chatManager.watch', 'x', { viewColumn: 1 }, {});
        await ser.deserializeWebviewPanel(pbad, { jobId: '../../x' });
        check('the panel after a window reload: brought back for its job, fed again; one whose state names no job closed',
            ext._watchViews.has(JOB) && ext._watchViews.get(JOB).panel === pr && /<script nonce=/.test(pr.webview.html) && pbad.disposed,
            ext._watchViews.has(JOB) + ' ' + pbad.disposed);

        // the ways in: the command, the chip's watch, the chip's open, the picker, Show it
        resetRun();
        putJob({});
        putRs({ phase: 'ended' });
        const wr1 = await ext._watchRun();
        const wr1Asked = asked.slice();
        putRs({ phase: 'running', hostPids: [999991] });
        const wr2 = await ext._watchRun();
        check('Watch the running queued prompt: none running - said; one running - its live view',
            wr1 === 'none' && wr1Asked[0] === ext._texts.noRun && wr2 === 'watch' && panels.length === 1, wr1 + ' ' + wr2 + ' ' + wr1Asked.join());
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        const wOpen = (id, x) => fs.writeFileSync(ofile, JSON.stringify(Object.assign({ id, kind: 'watch', jobId: JOB, seq: 15, sessionId: SID, title: 'T', cwd: projA,
            home: null, hostPids: [], at: new Date().toISOString() }, x)));
        wOpen('w1');
        const cw1 = await ext._checkOpen(context, ofile, false);
        const cw1Calls = calls.join();
        wOpen('w2', { jobId: undefined });
        const cw2 = await ext._checkOpen(context, ofile, false);
        folders.push({ uri: { fsPath: path.resolve('/work/projB') } });
        wOpen('w3');
        const cw3 = await ext._checkOpen(context, ofile, false);
        folders.pop();
        // where a chat would open (claudeColumn): no Claude tab here, so the
        // active group - ViewColumn.Active, -1
        check('the chip\'s watch: its live view opened, no Claude tab; one naming no job is nothing; a window not exactly its folder leaves it, as for an open',
            cw1 === 'watch' && cw1Calls === 'watch:-1' && cw2 === undefined && cw3 === undefined && state['chatManagerReload.lastOpenId'] === 'w1',
            [cw1, cw1Calls, cw2, cw3].join(' '));
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        const ot = await openT();
        const otCalls = calls.join();
        calls.length = 0;
        const pc = await ext._acceptChat({ sid: SID, cwd: projA, file: path.join(rt, 'none', SID + '.jsonl'), dir: rt, size: 0, mtimeMs: 0 });
        check('the chip\'s open and the picker: a chatq run going into the chat - its live view, looked at before anything else; never a tab mid-run',
            ot === 'watch' && otCalls === 'watch:-1' && pc === 'watch' && calls.join() === '' && !otCalls.includes(OPEN) && logged.includes('pick 11111111: running -> watch'),
            ot + ' ' + otCalls + ' / ' + pc + ' ' + calls.join());
        check('pick: a claude -p registered as interactive with an SDK\'s entrypoint, as 2.1.283 does - running, never a terminal',
            ext._chatState([{ kind: 'interactive', entrypoint: 'sdk-cli', status: 'busy' }]) === 'running' && ext._chatState([{ entrypoint: 'sdk-ts' }]) === 'running');
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        frontTab();
        ext._getVerdict = twoChecks(liveV(), endedV());
        const sw = await ext._showLive(reqT, file);
        const swCalls = calls.join();
        resetRun();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991] });
        ext._getVerdict = twoChecks(liveV({ outcome: 'running', oldProcess: 'held' }), endedV());
        const sw2 = await ext._showIt(reqT, file);
        check('Show it: a chatq run gone into the chat by the time it would open it again - that run\'s live view where the tab was; the first check finding one running - the live view too',
            sw === 'watch' && swCalls === OPEN + ',close:T,check:end,watch:1' && sw2 === 'watch' && calls.join() === 'check:judge,watch:-1', swCalls + ' / ' + sw2 + ' ' + calls.join());
        // a turn begun between the look and the close: the tab stays
        resetRun();
        regR([[999603, { status: 'busy' }]]);
        frontTab();
        ext._getVerdict = twoChecks(liveV(), endedV());
        const sb = await ext._showLive(Object.assign({}, reqT, { home: homeR }), file);
        check('Show it: the chat working by the registry right before the close - not closed, nothing ended under it, and said', sb === 'stale' && !calls.includes('close:T') && !calls.includes('check:end') &&
            logged.includes('Show it 11111111: not closed - it began to work meanwhile'), sb + ' ' + calls.join());

        // --- Ultracode and effort, lost by a reopen ------------------------
        // Ultracode's notices, as Claude Code writes them into the transcript;
        // a claude -p run writes its own exit as it starts
        const ua = (on, ep) => jl({ type: 'attachment', attachment: on ? { type: 'ultra_effort_enter', reminderType: 'full' } : { type: 'ultra_effort_exit' },
            entrypoint: ep, sessionId: SID, timestamp: new Date().toISOString() });
        // /effort's answer, a local_command record, as 2.1.284 wrote it in c303a4d5
        const lc = (text, ep, x) => jl(Object.assign({ type: 'system', subtype: 'local_command', content: '<local-command-stdout>' + text + '</local-command-stdout>',
            level: 'info', isMeta: false, commandRun: { command: 'effort', args: 'x' }, entrypoint: ep || 'claude-vscode', sessionId: SID, version: '2.1.284', isSidechain: false }, x));
        // an assistant turn, and the level it ran at
        const at = (effort, ep, x) => jl(Object.assign({ type: 'assistant', effort, perTurnEffort: effort, entrypoint: ep || 'claude-vscode', isSidechain: false,
            message: { role: 'assistant', content: [{ type: 'text', text: 'ran at ' + effort }] } }, x));
        const uHead = user('hi', { entrypoint: 'claude-vscode' });
        const uFill = (n) => { let s = ''; for (let i = 0; i < n; i++) s += asst('row ' + i + ' ' + 'y'.repeat(300)); return s; };
        const uDir = path.join(rt, 'ultra');
        fs.mkdirSync(uDir, { recursive: true });
        const uf = (n, text) => { const f = path.join(uDir, n + '.jsonl'); fs.writeFileSync(f, text); return f; };
        // every text /effort answers with that says something of the two
        const MID = ' \u00b7 ';
        const T = {
            ucOn: 'Ultracode on (this session only): dynamic workflows on every task. Effort stays max.',
            ucOnX: 'Ultracode on (this session only): dynamic workflows on every task. Effort stays xhigh.',
            ucOnRemote: 'Ultracode on (this session only): dynamic workflows on every task. Effort stays max. (applied locally \u2014 this remote transport can\'t change the remote session\'s settings)',
            ucOff: 'Ultracode off. Effort stays max.',
            max: 'Set effort level to max (this session only): Maximum capability with deepest reasoning. May use excessive tokens resulting in long response times or overthinking. Use sparingly for the hardest tasks.',
            highSession: 'Set effort level to high (this session only): Comprehensive implementation',
            highSaved: 'Set effort level to high (saved as your default for new sessions): Comprehensive implementation',
            highOrg: 'Set effort level to high (saved, though your organization starts new sessions on claude-opus-5-5 at xhigh effort): Comprehensive implementation',
            highRemote: 'Set effort level to high (this session only): Comprehensive implementation' + MID + 'Ultracode off',
            capSession: 'Effort \'max\' exceeds the cap for claude-opus-5-5 set by your settings or organization; set to \'xhigh\' instead (this session only): Deeper reasoning',
            capSaved: 'Effort \'max\' exceeds the cap for claude-opus-5-5 set by your settings or organization; set to \'xhigh\' instead (saved as your default for new sessions): Deeper reasoning',
            auto: 'Effort level set to auto',
            autoRemote: 'Effort level set to auto (this session only)' + MID + 'Ultracode off',
            envAuto: 'Effort set to auto for this session, but CLAUDE_CODE_EFFORT_LEVEL=high still controls this session',
            statusOn: 'Current effort level: max (Maximum capability with deepest reasoning)' + MID + 'Ultracode on',
            statusAutoOn: 'Effort level: auto (currently xhigh)' + MID + 'Ultracode on',
            statusOff: 'Current effort level: max (Maximum capability with deepest reasoning)',
            old: 'Set effort level to ultracode (this session only): xhigh + dynamic workflow orchestration',
            invalid: 'Invalid argument: max ultracode. Valid options are: low, medium, high, xhigh, max, auto, ultracode [on|off]',
            notApplied: 'Not applied: CLAUDE_CODE_EFFORT_LEVEL=high overrides effort this session, and max is session-only (nothing saved)',
            needs: 'Ultracode needs dynamic workflows enabled (see /config). Valid options are: low, medium, high, xhigh, max, auto'
        };
        // the rules' vector (fixtures/session-vector.json, which
        // make-session-vector.js writes): every answer through effortSaid,
        // every transcript through the reader - at its chunk, and at a small
        // one; a case's budget where it has one
        const vec = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'session-vector.json'), 'utf8'));
        const saysBad = vec.says.filter(s => {
            const o = ext._effortSaid(s.text, s.version);
            return ('ultracode' in o ? o.ultracode : null) !== s.ultracode || ('set' in o) !== s.level || ('set' in o ? o.set : null) !== s.effort;
        });
        check('effort: every /effort answer of the vector read as it says - Ultracode on, off or unsaid, by the version too; a level set, kept only where for this session only; a refusal, nothing',
            vec.says.length > 0 && saysBad.length === 0, saysBad.map(s => s.version + ' ' + s.text.slice(0, 50) + ': ' + JSON.stringify(ext._effortSaid(s.text, s.version))).join(' | '));
        const vDir = path.join(rt, 'vector');
        fs.mkdirSync(vDir, { recursive: true });
        const ioWas = Object.assign({}, ext._sessionIo);
        const casesBad = [];
        try {
            for (const [i, c] of vec.cases.entries()) {
                const f = path.join(vDir, i + '.jsonl');
                fs.writeFileSync(f, c.lines.map(l => (c.pad ? l.split('@PAD@').join('x'.repeat(c.pad)) : l)).join('\n') + '\n', 'utf8');
                for (const chunk of [ioWas.chunk, 777]) {
                    ext._sessionIo.chunk = chunk;
                    ext._sessionIo.budget = c.budget || ioWas.budget;
                    const r = await ext._sessionSettingsIn(f);
                    if (r.ultracode !== c.expect.ultracode || r.effort !== c.expect.effort) casesBad.push(c.name + ' (chunk ' + chunk + '): ' + JSON.stringify(r));
                }
            }
        } finally {
            Object.assign(ext._sessionIo, ioWas);
        }
        check('effort: every transcript of the vector read as it says - at the reader\'s chunk and at 777 bytes alike, within a case\'s budget where it has one',
            vec.cases.length > 0 && casesBad.length === 0, casesBad.join(' | '));
        // a prompt the user typed, as the Claude extension writes it, 20 s
        // after the one before; a queued run's
        let hpAt = Date.parse('2026-09-29T09:00:00.000Z');
        const hp = (content, x) => user(content, Object.assign({ timestamp: new Date(hpAt += 20000).toISOString(), origin: { kind: 'human' }, entrypoint: 'claude-vscode' }, x));
        const rp = (content) => user(content, { timestamp: new Date(hpAt += 20000).toISOString(), entrypoint: 'sdk-cli' });
        const cb = (x) => jl(Object.assign({ type: 'system', subtype: 'compact_boundary', content: 'Conversation compacted', timestamp: new Date(hpAt += 20000).toISOString(),
            entrypoint: 'claude-vscode', isSidechain: false }, x));
        const at0 = '2026-09-29T08:00:00.000Z', ts0 = Date.parse(at0);
        // ts: its time where it has one - at0, or 'other' for any other
        const lineOf = (l) => {
            const r = ext._effortLine(l);
            if (r === undefined) return JSON.stringify('none');
            if (!Number.isFinite(r.ts)) delete r.ts;
            else if (r.ts !== ts0) r.ts = 'other';
            return JSON.stringify(r);
        };
        const lines = [lc(T.max), lc(T.max, 'sdk-cli'), lc(T.ucOn, 'sdk-py'), lc(T.max, 'claude-vscode', { commandRun: { command: 'model', args: 'max' } }), lc(T.invalid),
            at('max'), at('high', 'sdk-ts'), at('high', 'claude-vscode', { isSidechain: true }), ua(true, 'claude-vscode'), ua(false, 'cli'), ua(false, 'sdk-py'),
            '{"type":"attachment","attachment":{"type":"ultra_effort_x"}}', '{"type":"attachment","attachment":{"type":"ultra_effort_enter"',
            hp('why "Set effort level to max (this session only)" in <local-command-stdout>x</local-command-stdout>, local_command, "effort":"max"?', { timestamp: at0 }),
            user('[Request interrupted by user]', { entrypoint: 'claude-vscode' }), user([{ type: 'tool_result', tool_use_id: 't1', content: 'ultra_effort_enter' }], { entrypoint: 'claude-vscode' }),
            user('<command-name>/effort</command-name>', { entrypoint: 'claude-vscode', isMeta: true }), hp('the summary', { isCompactSummary: true }),
            hp('go', { entrypoint: 'sdk-cli' }), hp('go', { isSidechain: true }), cb({ entrypoint: 'sdk-cli', timestamp: at0 })].map(lineOf);
        check('effort: a line\'s kind, and its time where it has one - /effort\'s answer, an assistant turn\'s level, an Ultracode notice, a prompt typed, another user record, a compaction; of a claude -p run\'s only its notices and compactions; none of a subagent\'s, another command\'s, a tool\'s result, a meta record - nor the words in a message',
            lines.join() === ['{"k":"S","set":"max"}', '"none"', '"none"', '"none"', '"none"', '{"k":"A","effort":"max"}', '"none"', '"none"', '{"k":"N","on":true,"own":true,"ts":"other"}',
                '{"k":"N","on":false,"own":true,"ts":"other"}', '{"k":"N","on":false,"own":false,"ts":"other"}', '"none"', '"none"', '{"k":"H","ts":' + ts0 + '}', '{"k":"F"}', '"none"', '"none"', '{"k":"F","ts":"other"}',
                '"none"', '"none"', '{"k":"B","ts":' + ts0 + '}'].join(), lines.join());
        const U = {
            on: uf('on', uHead + ua(true, 'claude-vscode') + uFill(5)),
            sdkExit: uf('sdkexit', uHead + ua(true, 'claude-vscode') + uFill(5) + ua(false, 'sdk-cli') + uFill(3)),
            off: uf('off', uHead + ua(true, 'claude-vscode') + uFill(2) + ua(false, 'claude-vscode') + uFill(2) + ua(true, 'sdk-cli')),
            none: uf('none', uHead + uFill(5)),
            term: uf('term', uHead + ua(false, 'claude-vscode') + ua(true, 'cli')),
            // the word in a message is no switch
            said: uf('said', uHead + ua(false, 'claude-vscode') + user('why "type":"ultra_effort_enter" and {"type":"attachment"}?', { entrypoint: 'claude-vscode' })),
            far: uf('far', uHead + ua(true, 'claude-vscode') + uFill(300) + ua(false, 'sdk-ts') + asst('the last, no newline').trimEnd()),
            lastNoEol: uf('lastnoeol', uHead + uFill(3) + ua(true, 'claude-vscode').trimEnd())
        };
        const uIn = async (f) => ext._ultracodeIn(f);
        const uPlain = [await uIn(U.on), await uIn(U.sdkExit), await uIn(U.off), await uIn(U.none), await uIn(U.term), await uIn(U.said),
            await uIn(U.far), await uIn(U.lastNoEol), await uIn(path.join(uDir, 'missing.jsonl'))];
        check('Ultracode, no prompt typed since: the last notice of the chat\'s own - an enter on, an exit off; a claude -p run\'s exit, or enter, is not the chat\'s and passes; a terminal\'s counts; none, or no file, unknown; the word in a message is no switch',
            JSON.stringify(uPlain) === JSON.stringify([true, true, false, null, true, false, true, true, null]), JSON.stringify(uPlain));
        // the transcripts of the reading rules, prompts typed between: what
        // the chat's own records say, each setting on its own
        const S = {
            // c303a4d5 as it went: Ultracode on at xhigh, max, Ultracode on again
            real: uf('real', hp('a') + at('xhigh') + lc(T.ucOnX) + lc(T.max) + lc(T.ucOn) + hp('b') + ua(true, 'claude-vscode') + at('max') + at('max')),
            ucOnly: uf('uconly', hp('a') + at('xhigh') + lc(T.ucOnX) + hp('b') + ua(true, 'claude-vscode') + at('xhigh')),
            maxOnly: uf('maxonly', hp('a') + at('xhigh') + lc(T.max) + hp('b') + at('max')),
            // the menu set high since: saved, and nothing lost
            menu: uf('menu', lc(T.max) + hp('a') + at('max') + hp('b') + at('high')),
            saved: uf('saved', lc(T.max) + hp('a') + at('max') + lc(T.highSaved) + hp('b') + at('high')),
            // a queued run since, at its own level, Ultracode off in it; and a
            // prompt of the chat's after it, with no notice: off since
            run: uf('run', lc(T.ucOn) + lc(T.max) + hp('a') + ua(true, 'claude-vscode') + at('max') + rp('go') + ua(false, 'sdk-cli') + at('high', 'sdk-cli') + lc(T.ucOff, 'sdk-cli')),
            runThen: uf('runthen', lc(T.ucOn) + lc(T.max) + hp('a') + ua(true, 'claude-vscode') + at('max') + rp('go') + ua(false, 'sdk-cli') + at('high', 'sdk-cli') + hp('b') + at('max')),
            off: uf('offcmd', lc(T.ucOn) + lc(T.max) + hp('a') + ua(true, 'claude-vscode') + at('max') + lc(T.ucOff)),
            exit: uf('exit', lc(T.ucOn) + hp('a') + ua(true, 'claude-vscode') + at('max') + hp('b') + ua(false, 'claude-vscode') + at('xhigh')),
            // a compaction, and a prompt since with no notice: off
            compact: uf('compact', hp('a') + ua(true, 'claude-vscode') + at('xhigh') + cb() + hp('b') + at('xhigh')),
            statusOff: uf('statusoff', hp('a') + ua(true, 'claude-vscode') + at('xhigh') + lc(T.statusOff)),
            statusOn: uf('statuson', hp('a') + at('xhigh') + lc(T.statusOn)),
            old: uf('old', hp('a') + at('xhigh') + lc(T.old, 'claude-vscode', { version: '2.1.283' })),
            cap: uf('cap', lc(T.capSession) + hp('a') + at('xhigh')),
            high: uf('high', lc(T.highSession) + hp('a') + at('high')),
            sidechain: uf('sidechain', lc(T.max) + hp('a') + at('max') + at('high', 'claude-vscode', { isSidechain: true })),
            auto: uf('auto', lc(T.max) + hp('a') + at('max') + lc(T.auto) + hp('b') + at('xhigh')),
            // no turn yet at the level just set: it stands
            fresh: uf('fresh', hp('a') + at('xhigh') + lc(T.max)),
            far: uf('farset', lc(T.ucOn) + lc(T.max) + hp('a') + ua(true, 'claude-vscode') + at('max') + uFill(300))
        };
        const sWant = { real: [true, 'max'], ucOnly: [true, null], maxOnly: [false, 'max'], menu: [false, null], saved: [false, null], run: [true, 'max'], runThen: [false, 'max'],
            off: [false, 'max'], exit: [false, null], compact: [false, null], statusOff: [false, null], statusOn: [true, null], old: [true, null], cap: [false, 'xhigh'],
            high: [false, 'high'], sidechain: [false, 'max'], auto: [false, null], fresh: [false, 'max'], far: [true, 'max'] };
        const sRead = async () => {
            const o = {};
            for (const k of Object.keys(S)) { const r = await ext._sessionSettingsIn(S[k]); o[k] = [r.ultracode, r.effort]; }
            const m = await ext._sessionSettingsIn(path.join(uDir, 'missing.jsonl'));
            o.missing = [m.ultracode, m.effort];
            return o;
        };
        const sAll = await sRead();
        const sExpect = Object.assign({}, sWant, { missing: [null, null] });
        check('effort: the chat\'s own session-only settings - Ultracode by its notice or /effort answer since the last prompt typed, else as that prompt found it: a queued run\'s notice before it counts, a compaction between is off; the level of the latest turn a prompt started, where max, or set by the last /effort before it for the session only; a claude -p run\'s own records passed over',
            JSON.stringify(sAll) === JSON.stringify(sExpect), JSON.stringify(sAll));
        // read backwards in small chunks: lines cut across them put together;
        // and past the budget, given up on - unknown
        ext._sessionIo.chunk = 777;
        const uSmall = [await uIn(U.on), await uIn(U.sdkExit), await uIn(U.off), await uIn(U.said), await uIn(U.far), await uIn(U.lastNoEol)];
        const sSmall = await sRead();
        ext._sessionIo.budget = 20000;
        const uCut = await uIn(U.far);
        const uNear = await uIn(U.sdkExit);
        const sCut = await ext._sessionSettingsIn(S.far);
        ext._sessionIo.chunk = 1024 * 1024;
        ext._sessionIo.budget = 16 * 1024 * 1024;
        check('effort: read backwards in chunks, a line cut across two put together; what is far back found; past the read budget - unknown, so nothing said',
            JSON.stringify(uSmall) === JSON.stringify([true, true, false, false, true, true]) && JSON.stringify(sSmall) === JSON.stringify(sExpect) &&
            fs.statSync(U.far).size > 90000 && uCut === null && uNear === true && sCut.ultracode === null && sCut.effort === null,
            JSON.stringify(uSmall) + ' ' + JSON.stringify(sSmall) + ' ' + uCut + ' ' + uNear + ' ' + JSON.stringify(sCut));

        // bounded by the launch of the chat's current process: a record from
        // before it is an older process's, whose settings died with it
        const tOld = Date.parse('2026-09-28T07:58:45.000Z'), tLaunch = Date.parse('2026-09-30T00:00:00.000Z');
        const iso = (t) => ({ timestamp: new Date(t).toISOString() });
        const enterAt = (t) => jl(Object.assign({ type: 'attachment', attachment: { type: 'ultra_effort_enter', reminderType: 'full' }, entrypoint: 'claude-vscode', sessionId: SID }, iso(t)));
        const BT = {
            // ac284315 as it went: Ultracode in a 2.1.283 process two days
            // back, max set for the session in today's
            stale: uf('bstale', hp('a', iso(tOld)) + enterAt(tOld) + at('xhigh', 'claude-vscode', iso(tOld + 3000)) + lc(T.max, 'claude-vscode', iso(tLaunch + 60000))),
            // Ultracode on in today's process
            fresh: uf('bfresh', hp('a', iso(tOld)) + at('high', 'claude-vscode', iso(tOld + 3000)) + hp('b', iso(tLaunch + 1000)) + enterAt(tLaunch + 1000) +
                at('xhigh', 'claude-vscode', iso(tLaunch + 2000))),
            // nothing of today's process yet
            quiet: uf('bquiet', hp('a', iso(tOld)) + enterAt(tOld) + lc(T.max, 'claude-vscode', iso(tOld + 3000))),
            // a turn of today's process at high
            turned: uf('bturned', hp('a', iso(tOld)) + enterAt(tOld) + hp('b', iso(tLaunch + 1000)) + at('high', 'claude-vscode', iso(tLaunch + 2000)))
        };
        const bRead = async (f, start) => { const r = await ext._sessionSettingsIn(f, start); return [r.ultracode, r.effort]; };
        const L0 = { at: tLaunch, ultracode: false, effort: null }, LUM = { at: tLaunch, ultracode: true, effort: 'max' };
        const bAll = [await bRead(BT.stale), await bRead(BT.stale, L0), await bRead(BT.fresh, L0), await bRead(BT.quiet, L0), await bRead(BT.quiet, LUM),
            await bRead(BT.turned, LUM), await bRead(BT.turned, { at: tLaunch, ultracode: false, effort: 'high' })];
        check('effort: bounded by the launch of the chat\'s process - Ultracode entered in an older one, a level set before: gone, the level set since kept; on since: on; nothing since: what the launch was given; a level it was given, a turn since at another: changed since',
            JSON.stringify(bAll) === JSON.stringify([[true, 'max'], [false, 'max'], [true, null], [false, null], [true, 'max'], [true, null], [false, 'high']]), JSON.stringify(bAll));

        // what a reopen loses, and what goes into the new panel's input box:
        // with chatManager.keepSessionSettings off, as before it was carried
        cfgVals['chatManager.keepSessionSettings'] = false;
        const uChatDir = path.join(homeR, 'projects', ext._chatSlug(projA));
        fs.mkdirSync(uChatDir, { recursive: true });
        const uChat = path.join(uChatDir, SID + '.jsonl');
        const uPut = (f) => fs.copyFileSync(f, uChat);
        const reqU = Object.assign({}, reqT, { cwd: projA, home: homeR });
        const LU = { ultracode: true, effort: null, prefill: '/effort ultracode' };
        const LM = { ultracode: false, effort: 'max', prefill: '/effort max' };
        const LB = { ultracode: true, effort: 'max', prefill: '/effort ultracode' };
        const lostOf = async (f) => { if (f) uPut(f); else fs.rmSync(uChat, { force: true }); return JSON.stringify(await ext._lostByReopen(reqU)); };
        const lostAll = [await lostOf(S.ucOnly), await lostOf(S.maxOnly), await lostOf(S.real), await lostOf(S.high), await lostOf(S.menu), await lostOf(U.off), await lostOf(null)];
        check('effort: the pre-fill - /effort ultracode where Ultracode was on, with or without a session-only level; else /effort <level> for that level alone; nothing lost, or unknown - none',
            lostAll.join(' ') === [JSON.stringify(LU), JSON.stringify(LM), JSON.stringify(LB), JSON.stringify({ ultracode: false, effort: 'high', prefill: '/effort high' }), 'null', 'null', 'null'].join(' '),
            lostAll.join(' '));
        const say = (lost, pre) => ext._texts.settingsLost(reqU, lost, pre);
        const LBH = { ultracode: true, effort: 'high', prefill: '/effort ultracode' };
        const sayU = say(LU, true), sayM = say(LM, true), sayB = say(LB, true), typeU = say(LU, false), typeM = say(LM, false), typeB = say(LB, false);
        const sayBH = say(LBH, true), typeBH = say(LBH, false);
        check('effort: the word - naming the chat and what the reopen lost; pre-filled, what its input box holds and that Enter applies it; both lost, the level after, typed - which leaves Ultracode on; never the effort menu, which would save a level as every new session\'s',
            sayU.startsWith('"T" was opened again without Ultracode: ') && sayU.includes('input box holds /effort ultracode') && /Enter/.test(sayU) && !/menu/.test(sayU) &&
            sayM.startsWith('"T" was opened again without effort max: ') && sayM.includes('input box holds /effort max') && /Enter/.test(sayM) && !/Ultracode/.test(sayM) &&
            sayB.startsWith('"T" was opened again without Ultracode and effort max: ') && sayB.includes('input box holds /effort ultracode') && !/menu/.test(sayB) &&
            sayB.endsWith(' Then type /effort max and press Enter: typed, it leaves Ultracode on.') && /leaves Ultracode on/.test(sayB) &&
            sayBH.startsWith('"T" was opened again without Ultracode and effort high: ') && !/menu/.test(sayBH) &&
            sayBH.endsWith(' Then type /effort high and press Enter: typed, it leaves Ultracode on.'),
            [sayU, sayM, sayB, sayBH].join(' | '));
        check('effort: the word where no pre-fill could go - the commands named to type, nothing said to be in the box',
            typeU.includes('Type /effort ultracode') && !/holds/.test(typeU) && typeM.includes('Type /effort max') && !/holds/.test(typeM) &&
            typeB.includes('Type /effort ultracode') && typeB.endsWith(', then type /effort max and press Enter: typed, it leaves Ultracode on.') && !/menu/.test(typeB) && !/holds/.test(typeB) &&
            typeBH.endsWith(', then type /effort high and press Enter: typed, it leaves Ultracode on.') && !/menu/.test(typeBH),
            [typeU, typeM, typeB, typeBH].join(' | '));
        // the key that sends there: Ctrl+Enter - Cmd+Enter on a Mac - where
        // the Claude extension's useCtrlEnterToSend is on
        const platformWas = Object.getOwnPropertyDescriptor(process, 'platform');
        const keyed = (on, platform) => {
            if (on === undefined) delete cfgVals['claudeCode.useCtrlEnterToSend']; else cfgVals['claudeCode.useCtrlEnterToSend'] = on;
            Object.defineProperty(process, 'platform', Object.assign({}, platformWas, { value: platform }));
            asked.length = 0;
            ext._sayLost(reqU, LB, true);
            return asked.join(' | ');
        };
        const keys = [];
        try {
            keys.push(keyed(true, 'win32'), keyed(true, 'darwin'), keyed(false, 'darwin'), keyed(undefined, 'linux'));
        } finally {
            Object.defineProperty(process, 'platform', platformWas);
            delete cfgVals['claudeCode.useCtrlEnterToSend'];
        }
        check('effort: the key the word names - Ctrl+Enter where the Claude extension sends with it, Cmd+Enter on a Mac; else Enter',
            keys[0] === sayB.split('Enter').join('Ctrl+Enter') && keys[1] === sayB.split('Enter').join('Cmd+Enter') && keys[2] === sayB && keys[3] === sayB &&
            process.platform === platformWas.value, keys.join(' || '));
        // the prompt every open was given, as the Claude extension got it
        const prompts = () => openArgs.map(a => (a[1] === undefined ? null : a[1]));
        const noticed = () => asked.filter(m => / was opened again without /.test(m));
        const quiet = async () => { resetRun(); putJob({ state: 'done' }); putRs({ phase: 'ended' }); };
        // openCall, openOnce, openWith: the prompt as editor.open's second
        // argument, primaryEditor.open's too; kept through a fallback and a retry
        reset();
        const ocP = JSON.stringify(ext._openCall(SID, 2, '/effort max'));
        claudeVer = '2.1.280';
        const ocOld = JSON.stringify(ext._openCall(SID, undefined, '/effort max'));
        reset();
        fail[OPEN] = 1;
        await ext._openOnce(SID, undefined, '/effort ultracode');
        const fbArgs = JSON.stringify(openArgs);
        reset();
        fail[OPEN] = 1;
        fail[OPEN_FULL] = 1;
        const owOk = await ext._openWith(SID, undefined, '/effort max');
        check('the open with a prompt: editor.open\'s second argument, and primaryEditor.open\'s - where an old Claude extension takes that one, or editor.open was refused; the retry keeps it',
            ocP === JSON.stringify([OPEN, SID, '/effort max', 2, null, false, { programmatic: 'pin-to-panel' }]) && ocOld === JSON.stringify([OPEN_FULL, SID, '/effort max']) &&
            fbArgs === JSON.stringify([[SID, '/effort ultracode', -1, null, false, { programmatic: 'pin-to-panel' }], [SID, '/effort ultracode']]) &&
            owOk === true && prompts().join() === '/effort max,/effort max,/effort max',
            ocP + ' ' + ocOld + ' ' + fbArgs + ' ' + owOk + ' ' + prompts().join());
        // Show it: its tab closed, the process gone, the chat opened again -
        // the second open, sure of a new panel, takes the pre-fill
        const uShow = async (f) => {
            await quiet();
            uPut(f);
            frontTab();
            ext._getVerdict = twoChecks(liveV(), endedV());
            const r = await ext._showLive(reqU, file);
            return JSON.stringify([r, prompts(), noticed()]);
        };
        const us = [await uShow(U.sdkExit), await uShow(S.maxOnly), await uShow(S.real), await uShow(U.off), await uShow(U.none)];
        check('effort: Show it\'s close and reopen - the reopen alone given the pre-fill, said once: Ultracode (a claude -p run\'s exit since passed over), effort max, both; off, or none recorded - no prompt, nothing said',
            us.join(' ') === [JSON.stringify(['reopened', [null, '/effort ultracode'], [sayU]]), JSON.stringify(['reopened', [null, '/effort max'], [sayM]]),
                JSON.stringify(['reopened', [null, '/effort ultracode'], [sayB]]), JSON.stringify(['reopened', [null, null], []]), JSON.stringify(['reopened', [null, null], []])].join(' '),
            us.join(' '));
        // a new tab where a process of this window held the chat outside the
        // tabs - Show it's, or a plan's tab: its open was not sure of a new
        // panel, so no prompt, and the commands named instead
        const uNew = async (f, run) => { await quiet(); uPut(f); const r = await run(); return JSON.stringify([r, prompts(), noticed(), asked.includes(ext._texts.sideBarStale(reqU))]); };
        ext._getVerdict = twoChecks(liveV(), endedV());
        const un = [await uNew(U.on, () => ext._showLive(reqU, file)), await uNew(U.off, () => ext._showLive(reqU, file)),
            await uNew(S.real, () => ext._perform('tab', Object.assign({}, reqU, { hostPids: [process.pid] }))),
            await uNew(U.off, () => ext._perform('tab', Object.assign({}, reqU, { hostPids: [process.pid] }))),
            await uNew(U.on, () => ext._perform('tab', Object.assign({}, reqU, { hostPids: [] }))),
            await uNew(U.on, () => ext._perform('tab', Object.assign({}, reqU, { hostPids: [999991], oldProcess: 'ended' })))];
        check('effort: a new tab for a chat a process of this window held outside the tabs - Show it\'s, or a run\'s tab - no prompt; the commands to type named where something was lost, beside the side bar\'s copy said stale; off - only that; no process of this window - nothing; one of another window\'s the check ended - the commands named, nothing stale here',
            un.join(' ') === [JSON.stringify(['new', [null], [typeU], true]), JSON.stringify(['new', [null], [], true]), JSON.stringify(['new', [null], [typeB], true]),
                JSON.stringify(['new', [null], [], true]), JSON.stringify(['new', [null], [], false]), JSON.stringify(['new', [null], [typeU], false])].join(' '),
            un.join(' '));
        // Show it the other way: the script ended the process, the stale tab
        // closed and opened again (showTab)
        const uTab = async (f) => {
            await quiet();
            uPut(f);
            tabs.push(claudeTab(SID, 'T'), note());
            active.tab = tabs[1];
            const r = await ext._showTab(reqU);
            return JSON.stringify([r, prompts(), noticed()]);
        };
        const ut = [await uTab(S.maxOnly), await uTab(U.off)];
        check('effort: a stale tab closed and opened again after the script ended its process - the reopen alone given the pre-fill, and said; nothing lost - no prompt, nothing said',
            ut.join(' ') === [JSON.stringify(['reopened', [null, '/effort max'], [sayM]]), JSON.stringify(['reopened', [null, null], []])].join(' '), ut.join(' '));
        // the chat put back after a handover, its run a claude -p's: no
        // process holds it, so the open takes the pre-fill; a Claude tab here
        // reading as the chat is only revealed - no prompt, the commands named
        const uRestore = async (f, keep) => {
            await handOver({ home: homeR });
            if (f) uPut(f); else fs.rmSync(uChat, { force: true });
            if (keep) tabs.push(claudeTab(SID, 'T'));
            panels[0].active = true;
            const e = await endIt({}, { home: homeR });
            return JSON.stringify([e.restored, prompts(), noticed()]);
        };
        const ur = [await uRestore(U.sdkExit), await uRestore(S.real), await uRestore(U.off), await uRestore(null), await uRestore(S.maxOnly, true)];
        check('effort: the chat put back after a handover - the pre-fill given, and said: the run\'s own exit passed over; off, or no transcript - no prompt, nothing said; a tab of it here - no prompt, the commands named',
            ur.join(' ') === [JSON.stringify([['new'], ['/effort ultracode'], [sayU]]), JSON.stringify([['new'], ['/effort ultracode'], [sayB]]), JSON.stringify([['new'], [null], []]),
                JSON.stringify([['new'], [null], []]), JSON.stringify([['revealed'], [null], [typeM]])].join(' '),
            ur.join(' '));
        // the handover's record keeps when the process its close ended began:
        // a transcript all from before that - an older process's - puts
        // nothing back; a host started since - a reload between - does not
        // move it
        const uBound = async (f, hostAtHandover, hostAtRestore) => {
            ext._carryIo.hostStart = hostAtHandover;
            try {
                await handOver({ home: homeR });
                uPut(f);
                ext._carryIo.hostStart = hostAtRestore;
                panels[0].active = true;
                const e = await endIt({}, { home: homeR });
                return JSON.stringify([e.restored, prompts(), noticed()]);
            } finally { ext._carryIo.hostStart = 0; }
        };
        const tLater = Date.parse('2099-01-01T00:00:00.000Z');
        const ub = [await uBound(S.real, tLater, 0), await uBound(S.real, 0, tLater)];
        check('effort: the chat put back after a handover - bounded by the start its record kept: a transcript from before it puts nothing back; a reload since leaves it',
            ub.join(' ') === [JSON.stringify([['new'], [null], []]), JSON.stringify([['new'], ['/effort ultracode'], [sayB]])].join(' '), ub.join(' '));
        // asked, and the answer late: the chat opened by hand meanwhile, a
        // process of it idle - Show it, nothing given or said; still closed -
        // the pre-fill, and said
        const uLate = async (reg) => {
            await handOver({ home: homeR });
            uPut(S.real);
            panels[0].dispose();
            const infoWas = stub.window.showInformationMessage;
            let click = null;
            stub.window.showInformationMessage = (m, ...b) => {
                calls.push('ask');
                asked.push(m);
                return m === ext._texts.ranClosed(rsT) ? new Promise(r => { click = () => r('Open chat'); }) : Promise.resolve(undefined);
            };
            try {
                const e = await endIt({}, { home: homeR });
                regR(reg);
                ext._getVerdict = twoChecks(liveV({ oldProcess: 'held', outcome: 'held' }), endedV());
                calls.length = 0;
                openArgs.length = 0;
                asked.length = 0;
                if (click) click();
                await drain();
                return JSON.stringify([e.restored, calls.includes('check:judge'), calls.includes(OPEN), prompts(), noticed()]);
            } finally {
                stub.window.showInformationMessage = infoWas;
                regR([]);
            }
        };
        const ul = [await uLate([[999605, { status: 'idle' }]]), await uLate([])];
        check('effort: the chat put back, asked, and Open chat clicked late - a process holding it by then: Show it, which judges first, nothing opened beside it, no prompt, nothing said; still none - the pre-fill, and said',
            ul.join(' ') === [JSON.stringify([['asked'], true, false, [], []]), JSON.stringify([['asked'], false, true, ['/effort ultracode'], [sayB]])].join(' '),
            ul.join(' '));
        // the live view's Open chat: the pre-fill only where the registry
        // shows no process of the chat, and no tab here reads as it
        const uWatch = async (f, reg, tab) => {
            await quiet();
            uPut(f);
            putJob({ state: 'done', home: homeR });
            if (reg) regR(reg);
            if (tab) tabs.push(claudeTab(SID, 'T'));
            const w = ext._openWatch(JOB, {});
            calls.length = 0;
            openArgs.length = 0;
            asked.length = 0;
            const r = await ext._onWatchMessage(w, { type: 'open' });
            await drain();
            return JSON.stringify([r, prompts(), noticed(), w.disposed]);
        };
        const uw = [await uWatch(S.real), await uWatch(U.off), await uWatch(S.real, [[999604, { status: 'idle' }]]), await uWatch(S.real, null, true)];
        check('effort: the live view\'s Open chat - no process of the chat: the pre-fill given, and said; nothing lost - none; a process of it idle somewhere - no prompt, nothing said; a Claude tab here reading as it - revealed, no prompt, the commands named',
            uw.join(' ') === [JSON.stringify(['new', ['/effort ultracode'], [sayB], true]), JSON.stringify(['new', [null], [], true]), JSON.stringify(['new', [null], [], true]),
                JSON.stringify(['revealed', [null], [typeB], true])].join(' '),
            uw.join(' '));

        // --- Ultracode and the level carried into the new process ------------
        // chatManager.keepSessionSettings on, as by default. The hook goes into
        // stand-ins of child_process; a new tab's launch is made by hand
        // (onMake), as the Claude extension's SDK makes it
        {
        delete cfgVals['chatManager.keepSessionSettings'];
        ext._removeSpawnHook();
        const fakeSpawn = fakeCp.spawn;
        const launch = (argv, opts) => fakeCp.spawn('claude.exe', argv, opts || { cwd: projA });
        const lastArgs = () => { const a = fakeCp.spawned[fakeCp.spawned.length - 1]; return a ? a[1] : null; };
        const R = '--resume=' + SID;
        const NONE = '{"ultracode":false,"effort":null}';
        // an arm's promise, or 'late': its timer is unref'd, so an arm that
        // never settles would otherwise end the run here
        const within = (p) => Promise.race([p, new Promise(r => setTimeout(() => r('late'), 1000))]);
        const modA = { spawn(...a) { return { self: this, a }; } };
        const origA = modA.spawn;
        const hIn = ext._installSpawnHook(modA);
        const hWrapped = modA.spawn !== origA;
        const hAgain = ext._installSpawnHook(modA);
        const hThrough = modA.spawn('x', ['a', R], { cwd: 'c' });
        const hOut = ext._removeSpawnHook();
        const hBack = modA.spawn === origA;
        ext._installSpawnHook(modA);
        const ours = modA.spawn;
        const theirs = function () { return ours.apply(this, arguments); };
        modA.spawn = theirs;
        const hCovered = ext._removeSpawnHook();
        const hKept = modA.spawn === theirs;
        const frozen = Object.freeze({ spawn() { } });
        const hFrozen = ext._installSpawnHook(frozen);
        check('carry: the spawn hook - in once, as the module\'s spawn; a launch with nothing armed through as it came, its this kept; out, the original back; another hook put over it later - left in place, theirs kept; a module that refuses it - not in',
            hIn === true && hWrapped && hAgain === true && hThrough.self === modA && JSON.stringify(hThrough.a) === JSON.stringify(['x', ['a', R], { cwd: 'c' }]) &&
            hOut === 'removed' && hBack && hCovered === 'covered' && hKept && hFrozen === false && ext._removeSpawnHook() === 'none',
            JSON.stringify([hIn, hWrapped, hAgain, hOut, hBack, hCovered, hKept, hFrozen]));
        // no hook to be had: the pre-fill as before, and an arm carries nothing
        ext._carryIo.mod = frozen;
        const noHook = await Promise.race([ext._armCarry(SID, { ultracode: true, effort: 'max' }), new Promise(r => setTimeout(() => r('late'), 50))]);
        uPut(S.real);
        const planNoHook = JSON.stringify(await ext._lostByReopen(reqU));
        ext._carryIo.mod = fakeCp;
        const planOn = JSON.stringify(await ext._lostByReopen(reqU));
        cfgVals['chatManager.keepSessionSettings'] = false;
        const planOff = JSON.stringify(await ext._lostByReopen(reqU));
        delete cfgVals['chatManager.keepSessionSettings'];
        check('carry: planned - the setting on and the hook in: both lost, nothing to pre-fill; off, or no hook to be had: the pre-fill as before; no hook - an arm carries nothing, at once',
            planOn === JSON.stringify({ ultracode: true, effort: 'max', prefill: null }) && planOff === JSON.stringify(LB) && planNoHook === JSON.stringify(LB) &&
            JSON.stringify(noHook) === NONE && fakeCp.spawn !== fakeSpawn, [planOn, planOff, planNoHook, JSON.stringify(noHook)].join(' '));
        // a remote window: claude starts on the remote host, out of the
        // hook's reach - the pre-fill and the word at once, as before, no arm
        let planRemote, reachRemote, showRemote, armsRemote;
        try {
            stub.env = { remoteName: 'wsl' };
            planRemote = JSON.stringify(await ext._lostByReopen(reqU));
            reachRemote = ext._carryReaches();
            showRemote = await uShow(S.real);
            armsRemote = ext._carryArms.size;
        } finally {
            delete stub.env;
        }
        check('carry: a remote window - not planned: the pre-fill as before, Show it\'s reopen given it and said at once, nothing armed; a local one - reached',
            planRemote === JSON.stringify(LB) && reachRemote === false && showRemote === JSON.stringify(['reopened', [null, '/effort ultracode'], [sayB]]) && armsRemote === 0 &&
            ext._carryReaches() === true, JSON.stringify([planRemote, reachRemote, showRemote, armsRemote]));
        // what a launch takes
        fakeCp.spawned.length = 0;
        logged.length = 0;
        const o1 = { cwd: projA };
        const c1 = ext._armCarry(SID, { ultracode: true, effort: 'max' });
        launch(['--output-format', 'stream-json', R], o1);
        const a1 = fakeCp.spawned[0];
        const g1 = await within(c1);
        launch(['--output-format', 'stream-json', R]);
        const a2 = lastArgs();
        const c3 = ext._armCarry(SID.toUpperCase(), { effort: 'max' });
        launch(['--resume', SID, '--', 'x']);
        const a3 = lastArgs();
        const g3 = await within(c3);
        check('carry: a launch of the armed chat - --resume=<id>, or --resume and the id - takes --settings {"ultracode":true} and --effort max, before a -- where there is one, its command and options as they were; once: its next launch as it came; logged',
            JSON.stringify(a1[1]) === JSON.stringify(['--output-format', 'stream-json', R, '--settings', '{"ultracode":true}', '--effort', 'max']) && a1[0] === 'claude.exe' && a1[2] === o1 &&
            JSON.stringify(g1) === '{"ultracode":true,"effort":"max"}' && JSON.stringify(a2) === JSON.stringify(['--output-format', 'stream-json', R]) &&
            JSON.stringify(a3) === JSON.stringify(['--resume', SID, '--effort', 'max', '--', 'x']) && JSON.stringify(g3) === '{"ultracode":false,"effort":"max"}' &&
            logged.includes('spawn 11111111: carried Ultracode, effort max') && logged.includes('spawn 11111111: carried effort max') && ext._carryArms.size === 0,
            JSON.stringify([a1, g1, a2, a3, g3]) + ' ' + logged.join(' | '));
        const SIDx = '44444444-4444-4444-8444-444444444444';
        const c4 = ext._armCarry(SID, { ultracode: true, effort: 'max' });
        fakeCp.spawned.length = 0;
        for (const a of [['--resume=' + SIDx], ['--output-format', 'stream-json'], ['--resume']]) launch(a);
        fakeCp.spawn('claude.exe', { cwd: projA });
        const oSeen = JSON.stringify(fakeCp.spawned.map(a => a.slice(1)));
        const pending = ext._carryArms.has(SID);
        const c5 = ext._armCarry(SID, { ultracode: true });
        const g4 = await within(c4);
        launch([R]);
        const g5 = await within(c5);
        check('carry: another chat\'s launch, one of no chat, --resume with no id, a launch with no list of arguments - each as it came, the arm still there; a newer arm for the chat - the older settles null, taken over, the newer carries what it asked',
            oSeen === JSON.stringify([[['--resume=' + SIDx], { cwd: projA }], [['--output-format', 'stream-json'], { cwd: projA }], [['--resume'], { cwd: projA }], [{ cwd: projA }]]) &&
            pending && g4 === null && JSON.stringify(g5) === '{"ultracode":true,"effort":null}' &&
            JSON.stringify(lastArgs()) === JSON.stringify([R, '--settings', '{"ultracode":true}']), oSeen + ' ' + JSON.stringify([g4, g5, lastArgs()]));
        // every launch of a chat noted, armed or not, with what went in: the
        // bound of what a later reopen carries (processStart)
        ext._carryIo.now = () => 7;
        launch(['--resume', SIDx.toUpperCase()]);
        ext._carryIo.now = () => 0;
        const pX = ext._processStart(SIDx), pS = ext._processStart(SID.toUpperCase());
        const pNone = ext._processStart('55555555-5555-4555-8555-555555555555');
        const vs = [ext._validStart({ at: 5, ultracode: true, effort: 'max' }), ext._validStart({ at: 5, ultracode: 'yes', effort: 'huge' }), ext._validStart({ at: 'x' }), ext._validStart(null)];
        check('carry: every launch of a chat noted - one of no arm with nothing put in, the armed one with what went in; a chat never launched here - this extension host\'s start; a kept one read back, or null',
            JSON.stringify(pX) === JSON.stringify({ at: 7, ultracode: false, effort: null }) && JSON.stringify(pS) === JSON.stringify({ at: 0, ultracode: true, effort: null }) &&
            JSON.stringify(pNone) === JSON.stringify({ at: 0, ultracode: false, effort: null }) &&
            JSON.stringify(vs) === JSON.stringify([{ at: 5, ultracode: true, effort: 'max' }, { at: 5, ultracode: false, effort: null }, null, null]),
            JSON.stringify([pX, pS, pNone, vs]));
        // a launch naming either flag itself
        logged.length = 0;
        const c6 = ext._armCarry(SID, { ultracode: true, effort: 'max' });
        launch([R, '--settings', '{"model":"x"}']);
        const a6 = lastArgs(), g6 = await within(c6);
        const c7 = ext._armCarry(SID, { ultracode: true, effort: 'max' });
        launch([R, '--effort=high']);
        const a7 = lastArgs(), g7 = await within(c7);
        const c8 = ext._armCarry(SID, { ultracode: true, effort: 'max' });
        launch([R, '--settings=x.json', '--effort', 'low']);
        const a8 = lastArgs(), g8 = await within(c8);
        check('carry: a launch naming --settings or --effort of its own keeps it - nothing merged - and takes the other alone; both named - nothing added; what was not carried logged',
            JSON.stringify(a6) === JSON.stringify([R, '--settings', '{"model":"x"}', '--effort', 'max']) && JSON.stringify(g6) === '{"ultracode":false,"effort":"max"}' &&
            JSON.stringify(a7) === JSON.stringify([R, '--effort=high', '--settings', '{"ultracode":true}']) && JSON.stringify(g7) === '{"ultracode":true,"effort":null}' &&
            JSON.stringify(a8) === JSON.stringify([R, '--settings=x.json', '--effort', 'low']) && JSON.stringify(g8) === NONE &&
            logged.includes('spawn 11111111: carried effort max; not carried: Ultracode - the launch has --settings of its own') &&
            logged.includes('spawn 11111111: nothing carried; not carried: Ultracode - the launch has --settings of its own; effort max - the launch has --effort of its own'),
            JSON.stringify([a6, g6, a7, g7, a8, g8]) + ' ' + logged.join(' | '));
        // the arm's end, and the hook failing
        ext._timing.carryWait = 20;
        logged.length = 0;
        const g9 = await within(ext._armCarry(SID, { effort: 'max' }));
        const expired = ext._carryArms.size === 0 && logged.some(l => /^open 11111111: no launch of it within \d+ s - nothing carried$/.test(l));
        launch([R]);
        const a9 = lastArgs();
        ext._timing.carryWait = 60000;
        const c10 = ext._armCarry(SID, { ultracode: true });
        const bad = new Proxy([R], { get(t, k) { if (k === 'length') throw new Error('boom'); return t[k]; } });
        let threwW = false, got10 = null;
        try { got10 = fakeCp.spawn('claude.exe', bad, o1); } catch (e) { threwW = true; }
        const passedBad = !threwW && !!got10 && got10.args[1] === bad && got10.args[2] === o1;
        fakeCp.spawned.length = 0;
        const still = ext._carryArms.has(SID);
        launch([R]);
        await within(c10);
        check('carry: no launch within timing.carryWait - the arm gone, nothing carried, logged, a later launch as it came; anything failing in the hook - the launch through as it came, never thrown, the arm kept',
            JSON.stringify(g9) === NONE && expired && JSON.stringify(a9) === JSON.stringify([R]) && passedBad && still,
            JSON.stringify([g9, expired, a9, passedBad, still, threwW]));
        // the reopens: armed before the open, the new tab's launch takes both -
        // no prompt, nothing said, a line in the log
        const RA = JSON.stringify(['--output-format', 'stream-json', R, '--settings', '{"ultracode":true}', '--effort', 'max']);
        const carriedLine = 'reopened 11111111: Ultracode, effort max carried';
        onMake = (sid) => launch(['--output-format', 'stream-json', '--resume=' + sid]);
        const seen = () => [prompts(), noticed(), JSON.stringify(lastArgs()) === RA, logged.includes(carriedLine)];
        const cShow = async () => {
            await quiet();
            uPut(S.real);
            frontTab();
            ext._getVerdict = twoChecks(liveV(), endedV());
            fakeCp.spawned.length = 0;
            const r = await ext._showLive(reqU, file);
            await settle();
            return JSON.stringify([r].concat(seen()));
        };
        const cNew = async (run) => {
            await quiet();
            uPut(S.real);
            ext._getVerdict = twoChecks(liveV(), endedV());
            fakeCp.spawned.length = 0;
            const r = await run();
            await settle();
            return JSON.stringify([r, asked.includes(ext._texts.sideBarStale(reqU))].concat(seen()));
        };
        const cRestore = async () => {
            await handOver({ home: homeR });
            uPut(S.real);
            panels[0].active = true;
            fakeCp.spawned.length = 0;
            const e = await endIt({}, { home: homeR });
            return JSON.stringify([e.restored].concat(seen()));
        };
        const cWatch = async () => {
            await quiet();
            uPut(S.real);
            putJob({ state: 'done', home: homeR });
            const w = ext._openWatch(JOB, {});
            calls.length = 0;
            openArgs.length = 0;
            asked.length = 0;
            fakeCp.spawned.length = 0;
            const r = await ext._onWatchMessage(w, { type: 'open' });
            await drain();
            return JSON.stringify([r, w.disposed].concat(seen()));
        };
        const cs = [await cShow(), await cNew(() => ext._showLive(reqU, file)), await cNew(() => ext._perform('tab', Object.assign({}, reqU, { hostPids: [process.pid] }))),
            await cNew(() => ext._perform('tab', Object.assign({}, reqU, { hostPids: [999991], oldProcess: 'ended' }))), await cRestore(), await cWatch()];
        check('carry: Show it\'s reopen, its new tab beside the side bar\'s copy, a run\'s tab where this window held the chat or the check ended another\'s, the chat put back after a handover, the live view\'s Open chat - each launch takes Ultracode and max; no prompt, no word but the side bar\'s, "carried" in the log',
            cs.join(' ') === [JSON.stringify(['reopened', [null, null], [], true, true]), JSON.stringify(['new', true, [null], [], true, true]),
                JSON.stringify(['new', true, [null], [], true, true]), JSON.stringify(['new', false, [null], [], true, true]),
                JSON.stringify([['new'], [null], [], true, true]), JSON.stringify(['new', true, [null], [], true, true])].join(' '),
            cs.join(' '));
        // a carry missed, or in part: said once the arm settles, what did not
        // go in to be typed - nothing in the box - in the key that sends. With
        // no launch the arm is left a second, so a slow machine still reads
        // nothing said before it goes, and its word is waited for; a launch
        // settles it at once, and the short arm's due time is looked past for
        // a second word
        const cMiss = async (mk) => {
            onMake = mk;
            ext._timing.carryWait = mk ? 30 : 1000;
            await quiet();
            uPut(S.real);
            frontTab();
            ext._getVerdict = twoChecks(liveV(), endedV());
            const r = await ext._showLive(reqU, file);
            const atOnce = noticed().length;
            if (mk) await new Promise(res => setTimeout(res, 120));
            else { await waitFor(() => noticed().length > 0); await settle(); }
            return JSON.stringify([r, prompts(), atOnce, noticed()]);
        };
        const cm = [await cMiss(null), await cMiss((sid) => launch(['--resume=' + sid, '--settings', '{}'])), await cMiss((sid) => launch(['--resume=' + sid, '--effort', 'high']))];
        const platformNow = Object.getOwnPropertyDescriptor(process, 'platform');
        let cmKey;
        try {
            cfgVals['claudeCode.useCtrlEnterToSend'] = true;
            Object.defineProperty(process, 'platform', Object.assign({}, platformNow, { value: 'win32' }));
            cmKey = await cMiss(null);
        } finally {
            Object.defineProperty(process, 'platform', platformNow);
            delete cfgVals['claudeCode.useCtrlEnterToSend'];
        }
        check('carry: no launch of the reopened chat - nothing said until the arm goes, then both named to type; a launch with --settings of its own - Ultracode alone named, as it came; with --effort - the level alone; Ctrl+Enter where that sends',
            cm.join(' ') === [JSON.stringify(['reopened', [null, null], 0, [typeB]]), JSON.stringify(['reopened', [null, null], 1, [typeU]]),
                JSON.stringify(['reopened', [null, null], 1, [typeM]])].join(' ') &&
            cmKey === JSON.stringify(['reopened', [null, null], 0, [typeB.split('Enter').join('Ctrl+Enter')]]),
            cm.join(' ') + ' ' + cmKey);
        // an open that only reveals a Claude tab reading as the chat: armed
        // all the same - one not revived yet may start its process as it
        // shows - so nothing said at once; no launch, and the commands named
        // once the arm goes. The arm outlasts the run's end on a slow machine,
        // and its word is waited for
        onMake = null;
        ext._timing.carryWait = 1500;
        const later = async () => { await waitFor(() => noticed().length > 0); await settle(); };
        const rvRestore = async () => {
            await handOver({ home: homeR });
            uPut(S.real);
            tabs.push(claudeTab(SID, 'T'));
            panels[0].active = true;
            const e = await endIt({}, { home: homeR });
            const atOnce = noticed().length;
            await later();
            return JSON.stringify([e.restored, prompts(), atOnce, noticed()]);
        };
        const rvWatch = async () => {
            await quiet();
            uPut(S.real);
            putJob({ state: 'done', home: homeR });
            tabs.push(claudeTab(SID, 'T'));
            const w = ext._openWatch(JOB, {});
            openArgs.length = 0;
            asked.length = 0;
            const r = await ext._onWatchMessage(w, { type: 'open' });
            await drain();
            const atOnce = noticed().length;
            await later();
            return JSON.stringify([r, prompts(), atOnce, noticed(), w.disposed]);
        };
        const rv = [await rvRestore(), await rvWatch()];
        check('carry: the chat put back, or the live view\'s Open chat, where a Claude tab here reads as it - revealed, no prompt, nothing said at once; no launch - both named to type once the arm goes',
            rv.join(' ') === [JSON.stringify([['revealed'], [null], 0, [typeB]]), JSON.stringify(['revealed', [null], 0, [typeB], true])].join(' '),
            rv.join(' '));
        // an arm a newer open took over says nothing: a revealed Open chat
        // still waiting on its arm, then Show it's reopen of the chat - the
        // newer launch takes both, and no word says the first one missed
        ext._timing.carryWait = 60000;
        onMake = (sid) => launch(['--output-format', 'stream-json', '--resume=' + sid]);
        await quiet();
        uPut(S.real);
        putJob({ state: 'done', home: homeR });
        tabs.push(claudeTab(SID, 'T'));
        const wT = ext._openWatch(JOB, {});
        openArgs.length = 0;
        asked.length = 0;
        const rT1 = await ext._onWatchMessage(wT, { type: 'open' });
        await drain();
        const tWaiting = ext._carryArms.has(SID);
        tabs.length = 0;
        frontTab();
        ext._getVerdict = twoChecks(liveV(), endedV());
        fakeCp.spawned.length = 0;
        openArgs.length = 0;
        const rT2 = await ext._showLive(reqU, file);
        await settle();
        await drain();
        const tSeen = JSON.stringify([rT1, tWaiting, rT2].concat(seen(), logged.includes('reopened 11111111: armed again by a newer open - its word, not this one')));
        check('carry: a revealed Open chat still waiting, then Show it\'s reopen of the chat - the first arm taken over, said nothing; the reopen\'s launch takes both, "carried" in the log',
            tSeen === JSON.stringify(['revealed', true, 'reopened', [null, null], [], true, true, true]), tSeen);
        // the chat put back, and no launch of it yet: its open does not wait
        // on the arm - the show queue goes on
        ext._timing.carryWait = 60000;
        onMake = null;
        await handOver({ home: homeR });
        uPut(S.real);
        panels[0].active = true;
        const tH = Date.now();
        const eH = await endIt({}, { home: homeR });
        const nextUp = await Promise.race([ext._enqueue(async () => 'next'), new Promise(r => setTimeout(() => r('held'), 1000))]);
        const heldMs = Date.now() - tH;
        check('carry: the chat put back, its launch not come yet - the open done and the show queue free at once, the arm waiting, nothing said yet',
            JSON.stringify(eH.restored) === '["new"]' && nextUp === 'next' && heldMs < 5000 && ext._carryArms.has(SID) && noticed().length === 0,
            JSON.stringify([eH.restored, nextUp, heldMs, ext._carryArms.has(SID), noticed()]));
        // the run's end, the chat not opened by chatq - asked, or its live
        // view left up behind others - and opened another way meanwhile
        // (Session history, the side bar): that launch takes both, armed as
        // the run ended; no launch at all - nothing said once the arm goes;
        // Open chat clicked after - its own arm takes over, and carries
        const putBackNot = async (how, click) => {
            onMake = click ? (sid) => launch(['--output-format', 'stream-json', '--resume=' + sid]) : null;
            launch([R]);    // the check before left its arm waiting: taken
            await handOver({ home: homeR });
            uPut(S.real);
            if (how === 'asked') panels[0].dispose(); else panels[0].active = false;
            const infoWas = stub.window.showInformationMessage;
            let clickIt = null;
            stub.window.showInformationMessage = (m, ...b) => {
                asked.push(m);
                return m === ext._texts.ranClosed(rsT) ? new Promise(r => { clickIt = () => r('Open chat'); }) : Promise.resolve(undefined);
            };
            try {
                logged.length = 0;
                fakeCp.spawned.length = 0;
                const e = await endIt({}, { home: homeR });
                await within(ext._putBackLast());
                const armed = ext._carryArms.has(SID);
                if (click && clickIt) { clickIt(); await drain(); await settle(); }
                else if (!click) launch(['--output-format', 'stream-json', R]);
                return JSON.stringify([e.restored, armed, JSON.stringify(lastArgs()) === RA, noticed(), ext._carryArms.has(SID),
                    logged.some(l => /^run 11111111 ended, the chat not opened again: Ultracode, effort max armed for its next launch here, for \d+ min$/.test(l)),
                    logged.includes('spawn 11111111: carried Ultracode, effort max'), logged.includes('reopened 11111111: armed again by a newer open - its word, not this one')]);
            } finally {
                stub.window.showInformationMessage = infoWas;
            }
        };
        const pb = [await putBackNot('asked'), await putBackNot('shown'), await putBackNot('asked', true)];
        check('carry: the chat put back by no open of chatq\'s - asked, or its live view left up - armed as the run ends; a launch of it by other means takes Ultracode and max, logged, nothing said; Open chat clicked after - its own arm takes over, the launch carries both, the first arm says nothing',
            pb.join(' ') === [JSON.stringify([['asked'], true, true, [], false, true, true, false]), JSON.stringify([['shown'], true, true, [], false, true, true, false]),
                JSON.stringify([['asked'], true, true, [], false, true, true, false])].join(' '),
            pb.join(' '));
        // its going waited for by the line it logs, not timed: a slow machine
        // only waits longer. That it was armed as the run ended is the checks
        // above, with arms that outlast any machine
        ext._timing.putBackWait = 300;
        onMake = null;
        await handOver({ home: homeR });
        uPut(S.real);
        panels[0].dispose();
        logged.length = 0;
        const eQ = await endIt({}, { home: homeR });
        const putBackGone = l => /^open 11111111: no launch of it within \d+ s - nothing carried$/.test(l);
        await waitFor(() => logged.some(putBackGone));
        await settle();
        ext._timing.putBackWait = 30 * 60000;
        check('carry: the chat put back by no open of chatq\'s, and no launch of it within timing.putBackWait - the arm gone, logged, nothing said',
            JSON.stringify(eQ.restored) === '["asked"]' && !ext._carryArms.has(SID) && noticed().length === 0 && logged.some(putBackGone),
            JSON.stringify([eQ.restored, ext._carryArms.has(SID), noticed(), logged]));
        // a run into a chat no process held - a VS Code restart ended its
        // tab's, and chatq continued it before the tab was shown: no handover,
        // so no record; the run's own end says what the chat had. The chat's
        // Ultracode is from before this extension host, as after a restart
        const oldChat = [
            { type: 'attachment', attachment: { type: 'ultra_effort_enter' }, timestamp: new Date(Date.now() - 36e6).toISOString(), entrypoint: 'claude-vscode' },
            { type: 'user', message: { role: 'user', content: 'go on' }, origin: { kind: 'human' }, timestamp: new Date(Date.now() - 36e6 + 1000).toISOString(), entrypoint: 'claude-vscode' }];
        const hostWas = ext._carryIo.hostStart;
        ext._carryIo.hostStart = Date.now() - 5 * 60000;
        ext._carryIo.now = () => Date.now();
        const chatIs = (more) => fs.writeFileSync(uChat, oldChat.concat(more || []).map(r => JSON.stringify(r)).join('\n') + '\n');
        const RU = JSON.stringify([R, '--settings', '{"ultracode":true}']);
        const minsAgo = (m) => new Date(Date.now() - m * 60000).toISOString();
        const ranAlone = (x) => putRs(Object.assign({ phase: 'ended', state: 'done', home: homeR, hostPids: [], oldProcess: 'none', ultracode: true, effort: null, startedAt: minsAgo(2) }, x));
        const armedNow = () => { const a = ext._carryArms.get(SID); return a ? [a.ultracode, a.effort] : null; };
        const alone = async (x, more) => {
            await quiet();
            ext._launches.clear();
            launch([R]);        // any arm left: taken
            ext._launches.clear();
            fakeCp.spawned.length = 0;
            logged.length = 0;
            asked.length = 0;
            chatIs(more);
            ranAlone(x);
        };
        onMake = null;
        await alone();
        const raLost = JSON.stringify(await ext._lostByReopen(reqU));
        await runOnce();
        const ra1 = armedNow();
        launch([R]);
        const ra1Args = JSON.stringify(lastArgs());
        await runOnce();
        const ra1Again = armedNow();
        check('carry: a run into a chat no process held, its Ultracode from before a restart - by this window alone nothing is known lost, and the run\'s own end arms it: the tab\'s launch takes Ultracode, logged, nothing said; once - the same end looked at again arms nothing',
            raLost === 'null' && JSON.stringify(ra1) === '[true,null]' && ra1Args === RU && ra1Again === null && noticed().length === 0 &&
            logged.some(l => /^run 11111111 ended, the chat not opened again: Ultracode armed for its next launch here, for (29|30) min$/.test(l)),
            JSON.stringify([raLost, ra1, ra1Args, ra1Again, noticed(), logged]));
        await alone({ ultracode: null, effort: 'max' });
        await runOnce();
        const ra2 = armedNow();
        // a window reloaded since: what is left of the wait
        await alone({ at: minsAgo(20) });
        await runOnce();
        const ra3 = armedNow(), ra3Log = logged.some(l => /armed for its next launch here, for (9|10) min$/.test(l));
        // a second run's end takes the first one's place
        ranAlone({ ultracode: true, effort: 'max' });
        await runOnce();
        const ra4 = armedNow();
        check('carry: such a run\'s end - a level alone; looked at 20 minutes on, as by a window reloaded since, armed for the 10 left; a later run\'s end in the place of the earlier one\'s',
            JSON.stringify([ra2, ra3, ra3Log, ra4]) === '[[false,"max"],[true,null],true,[true,"max"]]', JSON.stringify([ra2, ra3, ra3Log, ra4]));
        // switched off in the chat since the run
        await alone({ at: minsAgo(5), startedAt: minsAgo(8) }, [{ type: 'attachment', attachment: { type: 'ultra_effort_exit' }, timestamp: minsAgo(3), entrypoint: 'claude-vscode' }]);
        await runOnce();
        const no = { off: armedNow() };
        const never = async (name, x, before) => {
            await alone(x);
            if (before) await before();
            await runOnce();
            no[name] = armedNow();
        };
        await never('neither', { ultracode: null });
        await never('late', { at: minsAgo(31), startedAt: minsAgo(33) });
        await never('held then', { hostPids: [process.pid] });
        await never('a terminal\'s', { oldProcess: 'held' });
        await never('another folder', { cwd: path.join(rt, 'elsewhere') });
        await never('codex', { provider: 'codex' });
        await never('launched since', {}, () => { launch([R]); });
        await never('held now', {}, () => regR([[999601, { status: 'idle' }]]));
        regR([]);
        cfgVals['chatManager.keepSessionSettings'] = false;
        await never('setting off', {});
        delete cfgVals['chatManager.keepSessionSettings'];
        const envWas = stub.env;
        stub.env = { remoteName: 'wsl' };
        await never('remote', {});
        stub.env = envWas;
        await never('running again', { phase: 'running' }, () => { putJob({}); });
        check('carry: such a run\'s end arms nothing - Ultracode switched off in the chat since, a run with neither, one ended over 30 minutes ago, a chat a process held as it went in or holds now, another window\'s folder, Codex, a chat launched here since, the setting off, a remote window, the run going again',
            Object.values(no).every(v => v === null) && Object.keys(no).length === 12, JSON.stringify(no));
        // the tab brought back by itself after the restart, and handed over:
        // the process it had began without them, the run had them
        const backAfter = async (rule) => {
            await alone({ phase: 'running' });
            onMake = (sid) => launch(['--resume=' + sid]);
            await handOver({ home: homeR });
            chatIs();
            panels[0].active = true;
            fakeCp.spawned.length = 0;
            const e = await endIt({ rule, home: homeR }, { home: homeR, ultracode: true, effort: null });
            onMake = null;
            return JSON.stringify([e.restored, JSON.stringify(lastArgs()) === RU, noticed().length]);
        };
        const ba = [await backAfter('restart'), await backAfter('picked')];
        ext._carryIo.hostStart = hostWas;
        ext._carryIo.now = () => 0;
        check('carry: a tab back by itself after a restart, handed to the run that continued its chat - put back with the Ultracode the run had; handed to any other run - as its own process was, without',
            ba.join(' ') === '[["new"],true,0] [["new"],false,0]', ba.join(' '));
        // deactivate: the arms dropped unsaid, child_process.spawn as it was
        ext.deactivate();
        const pkS = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'extension', 'package.json'), 'utf8')).contributes.configuration.properties['chatManager.keepSessionSettings'];
        check('carry: deactivate puts spawn back and drops every arm; chatManager.keepSessionSettings declared, a boolean, on by default',
            fakeCp.spawn === fakeSpawn && ext._carryArms.size === 0 && !!pkS && pkS.type === 'boolean' && pkS.default === true && ext._keepSettings() === true,
            JSON.stringify([fakeCp.spawn === fakeSpawn, ext._carryArms.size, pkS]));
        }
        // opens that are not chatq's reopens: the chip's and the picker's
        await quiet();
        uPut(S.real);
        const uo1 = await ext._openTab({ kind: 'open', sessionId: SID, title: 'T', cwd: projA, home: homeR, oldProcess: 'none', hostPids: [] });
        const uo1Seen = JSON.stringify([prompts(), noticed()]);
        await quiet();
        uPut(S.real);
        const uo2 = await ext._acceptChat({ sid: SID, cwd: projA, file: uChat, dir: uChatDir, size: fs.statSync(uChat).size, mtimeMs: Date.now() });
        const uo2Seen = JSON.stringify([prompts(), noticed()]);
        check('effort: the chip\'s open and the picker\'s, Ultracode and max in the transcript - no prompt, nothing said: neither closed a tab of chatq\'s',
            uo1 === 'new' && uo1Seen === '[[null],[]]' && uo2 === 'new' && uo2Seen === '[[null],[]]', uo1 + ' ' + uo1Seen + ' ' + uo2 + ' ' + uo2Seen);
        // the watch panel's header, where the run carries Ultracode or a level
        await quiet();
        putJob({ ultracode: true, effort: 'max' });
        const uw1 = ext._openWatch(JOB, {});
        const uh1 = uw1.head;
        uw1.panel.dispose();
        putJob({});
        putRs({ phase: 'running', hostPids: [999991], ultracode: true, effort: 'max' });
        await runOnce();
        const uw2 = ext._openWatch(JOB, {});
        const uh2 = uw2.head;
        uw2.panel.dispose();
        putRs({ phase: 'running', hostPids: [999991] });
        await runOnce();
        const uw3 = ext._openWatch(JOB, {});
        const uh3 = uw3.head;
        const hasU = (h) => /class="ultra">Ultracode</.test(h), hasM = (h) => /class="effort">effort max</.test(h);
        check('the panel: "Ultracode" and "effort max" in the header where the job carries them, or run-state does; neither - none; a level Claude Code does not know - not shown',
            hasU(uh1) && hasM(uh1) && hasU(uh2) && hasM(uh2) && !/Ultracode|effort /.test(uh3) &&
            hasU(wv.headerHtml({ state: 'done' }, { ultracode: true })) && !/Ultracode/.test(wv.headerHtml({ state: 'done', ultracode: false }, {})) &&
            hasM(wv.headerHtml({ state: 'done' }, { effort: 'max' })) && !hasU(wv.headerHtml({ state: 'done' }, { effort: 'max' })) &&
            /class="effort">effort high</.test(wv.headerHtml({ state: 'done', effort: 'high' }, { effort: 'max' })) &&
            !/class="effort"/.test(wv.headerHtml({ state: 'done', effort: '<b>x</b>' }, { effort: 'ultracode' })),
            uh1 + ' / ' + uh2 + ' / ' + uh3);
        const uhQ = wv.headerHtml({ state: 'queued', ultracode: true, effort: 'max' }, { ultracode: true, effort: 'high' });
        const uhR = wv.headerHtml({ state: 'running', ultracode: true, effort: 'max' }, {});
        check('the panel: a job back in the queue - neither "Ultracode" nor a level, whatever it or run-state carries from its last run; running - both',
            !/class="ultra"|class="effort"/.test(uhQ) && hasU(uhR) && hasM(uhR), uhQ + ' / ' + uhR);
        fs.rmSync(uChatDir, { recursive: true, force: true });

        for (const v of [...ext._watchViews.values()]) v.panel.dispose();
        setupMod._askCli = realAsk;
        Object.assign(ext._overlayIo, realIoRun);
        fs.watchFile = realWatchFile;
        fs.unwatchFile = realUnwatchFile;
        delete context.workspaceState;
        delete cfgVals['chatManager.folder'];
        claudeHere = false;
        aliveSet.clear();
        fs.rmSync(rt, { recursive: true, force: true });
    }

    // --- the terminal half: setup.js and build.js -----------------------------
    const su = require(path.join(__dirname, '..', 'extension', 'setup.js'));
    const bj = require(path.join(__dirname, '..', 'extension', 'build.js'));
    check('setup: the loader\'s version read from its text', su._readVersion("# x\r\n$script:ChatVersion = '0.7.0'\r\n") === '0.7.0' &&
        su._readVersion('none') === null && su._readVersion("$script:ChatVersion = '0.8.0-rc1'") === null);
    check('setup: versions compare by number, 0.10.0 after 0.9.1', su._compareVersions('0.10.0', '0.9.1') === 1 &&
        su._compareVersions('0.7.0', '0.7.0') === 0 && su._compareVersions('0.6.9', '0.7.0') === -1);
    const dcd = (bundled, disk, git, extra) => su._decide(Object.assign({ bundled, loader: disk !== null, onDisk: disk, git, foreign: false }, extra));
    check('setup: nothing there - install; older - update; the same - nothing; newer - left alone',
        dcd('0.7.0', null, false) === 'install' && dcd('0.7.0', '0.6.0', false) === 'update' && dcd('0.7.0', '0.7.0', false) === 'none' && dcd('0.7.0', '0.8.0', false) === 'newer');
    check('setup: a git checkout is never written - another version there is only said',
        dcd('0.7.0', '0.6.0', true) === 'skew' && dcd('0.7.0', '0.7.0', true) === 'none' && dcd('0.7.0', null, true) === 'none');
    check('setup: a loader whose version cannot be read is left, never taken for no loader',
        dcd('0.7.0', null, false, { loader: true }) === 'unknown' && dcd('0.7.0', null, true, { loader: true }) === 'unknown');
    check('setup: a folder holding other things is not installed into', dcd('0.7.0', null, false, { foreign: true }) === 'foreign');
    check('setup: a build carrying no scripts does nothing', dcd(null, '0.6.0', false) === 'none' && dcd(null, null, false) === 'none');
    check('setup: the profile looked at when files changed, or when not settled for this version',
        su._needsProbe('update', { profile: 'yes' }, '0.7.0') && su._needsProbe('none', {}, '0.7.0') && !su._needsProbe('none', { profile: 'yes' }, '0.7.0') &&
        !su._needsProbe('none', { profile: 'never' }, '0.7.0') && !su._needsProbe('none', { notNowFor: '0.7.0' }, '0.7.0') && su._needsProbe('none', { notNowFor: '0.6.0' }, '0.7.0'));
    check('setup: asked only where a PowerShell lacks the line; never after Never; after Not now, at the next version; always from the palette',
        !su._shouldAsk({}, [], '0.7.0', true) && su._shouldAsk({}, ['p'], '0.7.0', false) && !su._shouldAsk({ profile: 'never' }, ['p'], '0.7.0', false) &&
        su._shouldAsk({ profile: 'never' }, ['p'], '0.7.0', true) && !su._shouldAsk({ notNowFor: '0.7.0' }, ['p'], '0.7.0', false) && su._shouldAsk({ notNowFor: '0.6.0' }, ['p'], '0.7.0', false));
    check('setup: the policies a profile line cannot run under', su._blocksProfile('Restricted') && su._blocksProfile('AllSigned') &&
        !su._blocksProfile('RemoteSigned') && !su._blocksProfile('Bypass') && !su._blocksProfile(null));
    check('setup: the last True or False a PowerShell printed, and none is no answer', su._lastBool('WARNING: x\r\nFalse\r\nTrue\r\n') === true && su._lastBool('noise') === null);
    const pa = su._psArgs("C:\\it's\\Chat-Session-Agent-Mk5.ps1", 'Test-ChatProfileLine');
    const pt = dec(pa);
    check('setup: its PowerShell loads no profile, is marked as no interactive shell, and quotes the path',
        pa.includes('-NoProfile') && pa.includes('Bypass') && pt === "$env:CHATQ_OVERLAY='1'; . 'C:\\it''s\\Chat-Session-Agent-Mk5.ps1'; Test-ChatProfileLine", pt);

    // one word of chatq-cli: which file, what argv, and why there is no answer
    {
        const tool = path.join(dir, 'ext-cli-tool');
        fs.rmSync(tool, { recursive: true, force: true });
        const at = (v) => path.join(tool, 'bin', v, 'x86_64-pc-windows-msvc', 'chatq-cli.exe');
        const put = (f) => { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, ''); };
        fs.mkdirSync(tool, { recursive: true });
        fs.writeFileSync(path.join(tool, su.LOADER), "$script:ChatVersion = '0.7.1'\r\n");
        const none = su._nativeOf(tool, 'cli', 'win32');
        put(at('current'));
        const cur = su._nativeOf(tool, 'cli', 'win32');
        put(at('0.7.1'));
        const own = su._nativeOf(tool, 'cli', 'win32');
        check('a word of chatq-cli: the program of the loader\'s version, else bin/current to be asked, and none names where it was looked for',
            none.exe === null && none.spare === null && none.expected === at('0.7.1') && cur.exe === null && cur.spare === at('current') &&
            own.exe === at('0.7.1') && own.spare === null &&
            su._nativeOf(tool, 'cli', 'linux').exe === null, JSON.stringify([none, cur, own]));

        const execWas = su._execCli, asked = [];
        let answer = [null, 'WARNING: x\r\n{"result":"off"}\r\n', ''];
        su._execCli = (exe, argv, opt, done) => { asked.push({ exe, argv, opt }); if (answer === 'throw') throw Object.assign(new Error('spawn UNKNOWN'), { code: 'UNKNOWN' }); done(...answer); };
        try {
            const ok = await su._askCli(tool, ['auto-continue', 'status'], { platform: 'win32', timeout: 5000 });
            check('a word of chatq-cli: the word, --root and the tool folder, then its own arguments; a timeout and windowsHide; the JSON line read past noise',
                ok.why === '' && ok.json.result === 'off' && asked[0].exe === at('0.7.1') && asked[0].argv.join('|') === ['auto-continue', '--root', tool, 'status'].join('|') &&
                asked[0].opt.timeout === 5000 && asked[0].opt.windowsHide === true, JSON.stringify([ok, asked]));
            await su._askCli(tool, ['procs'], { platform: 'win32' });
            check('a word of chatq-cli: never without a timeout', asked[1].opt.timeout === 60000, JSON.stringify(asked[1].opt));
            const why = async (a) => { answer = a; return (await su._askCli(tool, ['procs'], { platform: 'win32' })).why; };
            const err = (code, extra) => Object.assign(new Error('x'), { code }, extra);
            const whys = [await why([err(null, { killed: true, signal: 'SIGTERM' }), '', '']), await why([err(64), '', 'unknown']), await why([err('ENOENT'), '', '']),
                await why([err('EPERM'), '', '']), await why([err(null, { signal: 'SIGKILL' }), '', '']), await why([err(1), '', 'no']), await why([null, 'no json', '']), await why('throw')];
            check('a word of chatq-cli that gives no answer: stopped by us, older, missing, blocked or failed - never a rejection',
                whys.join() === 'timeout,old,missing,blocked,blocked,failed,failed,blocked', whys.join());
            const before = asked.length;
            const lin = await su._askCli(tool, ['procs'], { platform: 'linux' });
            fs.rmSync(path.join(tool, 'bin'), { recursive: true, force: true });
            const gone = await su._askCli(tool, ['procs'], { platform: 'win32' });
            check('a word of chatq-cli on Linux, or with no program: nothing started',
                lin.why === 'none' && gone.why === 'missing' && gone.exe === at('0.7.1') && asked.length === before, JSON.stringify([lin, gone]));
        } finally { su._execCli = execWas; }

        // bin/current alone: used only where it says it is the loader's version
        {
            const execWas2 = su._execCli, ran = [];
            let says = 'chatq-cli 0.7.0';
            su._execCli = (exe, argv, opt, done) => { ran.push(exe === at('current') && argv[0]); argv[0] === '--version' ? done(null, says + '\r\n', '') : done(null, '{"result":"off"}', ''); };
            try {
                put(at('current'));
                const other = await su._askCli(tool, ['overlay-auto'], { platform: 'win32' });
                const ranOther = ran.join();
                says = 'chatq-cli 0.7.1'; fs.writeFileSync(at('current'), 'x'); ran.length = 0;
                const same = await su._askCli(tool, ['overlay-auto'], { platform: 'win32' });
                check('bin/current of another version is never run for a word - it is said missing; of this version it is',
                    other.why === 'missing' && ranOther === '--version' && same.why === '' && ran.join() === '--version,overlay-auto',
                    JSON.stringify([other, ranOther, same, ran]));
            } finally { su._execCli = execWas2; fs.rmSync(path.join(tool, 'bin'), { recursive: true, force: true }); }
        }

        // one message a cause for what nobody asked for
        {
            su._forgetSaid();
            const first = [su._firstSaid('blocked', 'win32'), su._firstSaid('missing', 'win32'), su._firstSaid('blocked', 'win32'), su._firstSaid('old', 'win32'),
                su._firstSaid('missing', 'darwin')];
            su._forgetSaid();
            check('one message a cause: on Windows missing and blocked are one, on a Mac two', first.join() === 'true,false,false,true,true', first.join());
        }

        const mac = '/t/bin/chatq-cli';
        const said = [su.notRun('missing', mac, 'darwin'), su.notRun('blocked', mac, 'darwin', 'EACCES'), su.notRun('blocked', mac, 'darwin', 'UNKNOWN'), su.notRun('old', mac, 'darwin')];
        check('a Mac is told the program is missing, not executable, not run by macOS or older, and never of Windows',
            said[0] === 'chatq-cli is missing. Reinstall the extension, or run install.ps1 again.' && said[1] === mac + ' is not executable. Run: chmod 755 ' + mac &&
            /^macOS did not run \/t\/bin\/chatq-cli\. .*xattr -d com\.apple\.quarantine \/t\/bin\/chatq-cli$/.test(said[2]) && /^chatq-cli is older/.test(said[3]) &&
            !said.some(t => /Windows/.test(t)), JSON.stringify(said));
        check('no sentence for an answer, a timeout, a failed run or Linux',
            su.notRun('', 'x', 'win32') === '' && su.notRun('timeout', 'x', 'win32') === '' && su.notRun('failed', 'x', 'win32') === '' && su.notRun('missing', 'x', 'linux') === '' &&
            /^chatq-cli\.exe is missing or Windows blocked it/.test(su.notRun('blocked', 'C:\\t\\chatq-cli.exe', 'win32', 'EPERM')));
    }

    // locks, folders and copies, in the sandbox
    const sbx = path.join(dir, 'ext-setup');
    fs.rmSync(sbx, { recursive: true, force: true });
    fs.mkdirSync(sbx, { recursive: true });
    const lk = path.join(sbx, 'x.lock');
    const t0 = Date.now();
    check('lock: the first window takes it, a second does not', su._takeLock(lk, t0, 60000) && !su._takeLock(lk, t0, 60000));
    check('lock: one older than its limit is taken over', su._takeLock(lk, t0 + 120000, 60000));
    su._releaseLock(lk);
    check('lock: released, it is free again', su._takeLock(lk, t0, 60000));
    su._releaseLock(lk);
    let lockThrew = false;
    try { su._takeLock(path.join(sbx, 'no-such-dir', 'x.lock'), t0, 60000); } catch (e) { lockThrew = true; }
    check('lock: a place that cannot be written throws, never reads as another window', lockThrew);
    fs.mkdirSync(path.join(sbx, 'repo', '.git'), { recursive: true });
    fs.mkdirSync(path.join(sbx, 'repo', 'Tools', 'tool'), { recursive: true });
    // the sandbox is inside this repo, so every look stops at it
    const realGit = su._inGitCheckout;
    check('setup: a folder inside a git work tree counts as one, however deep', realGit(path.join(sbx, 'repo', 'Tools', 'tool'), sbx) &&
        !realGit(path.join(sbx, 'x'), sbx));
    su._inGitCheckout = (f) => realGit(f, sbx);
    fs.mkdirSync(path.join(sbx, 'docs'), { recursive: true });
    fs.writeFileSync(path.join(sbx, 'docs', 'letter.txt'), 'x');
    fs.mkdirSync(path.join(sbx, 'empty'), { recursive: true });
    fs.mkdirSync(path.join(sbx, 'withdata', 'data'), { recursive: true });
    check('setup: someone else\'s folder is foreign; an empty or missing one, or one with data/, is not',
        su._isForeign(path.join(sbx, 'docs')) && !su._isForeign(path.join(sbx, 'empty')) && !su._isForeign(path.join(sbx, 'missing')) &&
        !su._isForeign(path.join(sbx, 'withdata')));

    // packages carrying 0.7.0 and 0.7.1, and a tool folder to put them in
    const mkPayload = (at, v) => {
        const p = path.join(at, 'payload');
        fs.mkdirSync(path.join(p, 'src'), { recursive: true });
        fs.writeFileSync(path.join(p, su.LOADER), "$script:ChatVersion = '" + v + "'\r\n");
        fs.writeFileSync(path.join(p, 'src', 'core.ps1'), '# core ' + v + '\r\n');
        return at;
    };
    const ext70 = mkPayload(path.join(sbx, 'ext70'), '0.7.0');
    const ext71 = mkPayload(path.join(sbx, 'ext71'), '0.7.1');
    const tool = path.join(sbx, 'tool');
    const steps = [];
    const realStep = su._profileStep;
    su._profileStep = async (o) => { steps.push(o.action); };
    const said = [];
    const warned = [];
    stub.window.showInformationMessage = async (m) => { said.push(m); };
    stub.window.showWarningMessage = async (m) => { warned.push(m); };
    const up = (at, force, where) => su.setUp({ extensionPath: at, folder: where || tool, log: () => { }, force });
    const diskText = () => { try { return fs.readFileSync(path.join(tool, su.LOADER), 'latin1'); } catch (e) { return ''; } };
    const coreText = () => { try { return fs.readFileSync(path.join(tool, 'src', 'core.ps1'), 'latin1'); } catch (e) { return ''; } };
    const r1s = await up(ext70);
    check('setUp: an empty folder gets the scripts, then the profile step, and says where',
        r1s === 'install' && diskText().includes("'0.7.0'") && coreText().includes('0.7.0') && steps.join() === 'install' &&
        !fs.existsSync(path.join(tool, su.LOADER + '.new')) && said.length === 1 && said[0].includes(tool), r1s + ' ' + steps.join() + ' ' + said.join('|'));
    steps.length = 0; said.length = 0;
    const r2s = await up(ext70);
    check('setUp: the same package again copies nothing; the profile question is still open', r2s === 'none' && steps.join() === 'none', r2s + ' ' + steps.join());
    steps.length = 0;
    su._writeState(tool, { profile: 'yes' });
    const r3s = await up(ext70);
    check('setUp: settled, a start runs no PowerShell at all', r3s === 'none' && steps.length === 0, r3s + ' ' + steps.join());
    const r4s = await up(ext71);
    check('setUp: a newer package updates the copy, and says so', r4s === 'update' && diskText().includes("'0.7.1'") && coreText().includes('0.7.1') &&
        steps.join() === 'update' && said.some(m => m.includes('0.7.1')), r4s + ' ' + steps.join());
    steps.length = 0;
    const r5s = await up(ext70);
    check('setUp: an older package leaves a newer copy alone', r5s === 'newer' && diskText().includes("'0.7.1'") && steps.length === 0, r5s);
    // the way back: a click on an older package asks, and puts it over
    {
        const asked = [];
        let pick = false;
        stub.window.showWarningMessage = async (m, o, button) => { asked.push(button); warned.push(m); return pick ? button : undefined; };
        steps.length = 0;
        const no = await up(ext70, true);
        const kept = diskText().includes("'0.7.1'");
        pick = true;
        steps.length = 0; said.length = 0;
        const yes = await up(ext70, true);
        check('setUp: asked for by hand, an older package asks before it replaces a newer copy - no leaves it, yes puts it over, and runs the profile step as an update',
            no === 'newer' && kept && yes === 'update' && diskText().includes("'0.7.0'") && coreText().includes('0.7.0') && steps.join() === 'update' &&
            asked[0] === 'Install 0.7.0' && said.some(m => m.includes('0.7.0')), no + ' ' + yes + ' ' + steps.join() + ' ' + asked.join('|') + ' ' + said.join('|'));
        stub.window.showWarningMessage = async (m) => { warned.push(m); };
        // and back, for what follows
        steps.length = 0;
        await up(ext71);
        steps.length = 0;
    }
    fs.writeFileSync(path.join(tool, su.LOADER), "$script:ChatVersion = '0.9.0-dev'\r\n");
    warned.length = 0;
    const u1 = await up(ext70);
    const u2 = await up(ext70);
    check('setUp: a loader of no readable version is left as it is, and said once', u1 === 'unknown' && u2 === 'unknown' &&
        diskText().includes('0.9.0-dev') && warned.length === 1 && steps.length === 0, u1 + ' ' + warned.join('|'));
    fs.writeFileSync(path.join(tool, su.LOADER), "$script:ChatVersion = '0.6.0'\r\n");
    fs.writeFileSync(path.join(tool, 'data', 'install.lock'), '1');
    const r6s = await up(ext70);
    check('setUp: while another window holds the lock, nothing is copied', r6s === 'elsewhere' && diskText().includes("'0.6.0'"), r6s);
    fs.unlinkSync(path.join(tool, 'data', 'install.lock'));
    // a copy that fails: src is a file where the folder goes
    const bad = path.join(sbx, 'bad');
    fs.mkdirSync(path.join(bad, 'data'), { recursive: true });
    fs.writeFileSync(path.join(bad, 'src'), 'not a folder');
    warned.length = 0;
    const b1 = await up(ext70, false, bad);
    const b2 = await up(ext70, false, bad);
    check('setUp: a copy that fails says so once a version, leaves no .new, and keeps no half install',
        b1 === 'failed' && b2 === 'failed' && warned.length === 1 && /could not put/.test(warned[0]) && !fs.existsSync(path.join(bad, su.LOADER)) &&
        !fs.readdirSync(bad).some(n => n.endsWith('.new')), b1 + ' ' + warned.join('|'));
    warned.length = 0;
    const f1 = await up(ext70, false, path.join(sbx, 'docs'));
    check('setUp: someone else\'s folder gets nothing, not even a data/, and is said', f1 === 'foreign' &&
        !fs.existsSync(path.join(sbx, 'docs', 'data')) && !fs.existsSync(path.join(sbx, 'docs', su.LOADER)) && warned.length === 1, f1);
    fs.mkdirSync(path.join(tool, '.git'));
    said.length = 0;
    const g1 = await up(ext70);
    const g2 = await up(ext70);
    check('setUp: a git checkout is never written, and the difference is said once',
        g1 === 'skew' && g2 === 'skew' && diskText().includes("'0.6.0'") && said.length === 1 && /pull to match/.test(said[0]), g1 + ' ' + said.join('|'));
    // a folder from before 0.11.11: the loader under its old name alone
    const toolOld = path.join(sbx, 'tool-old');
    fs.mkdirSync(path.join(toolOld, 'data'), { recursive: true });
    fs.writeFileSync(path.join(toolOld, su.OLD_LOADER), "$script:ChatVersion = '0.6.0'\r\n");
    steps.length = 0;
    const old1 = await up(ext71, false, toolOld);
    const stubNow = (() => { try { return fs.readFileSync(path.join(toolOld, su.OLD_LOADER), 'latin1'); } catch (e) { return ''; } })();
    const old2 = await up(ext71, false, toolOld);
    check('setUp: a folder with the loader under its old name is an update, that name then a stand-in that loads the new one and carries its version; none where there was none',
        old1 === 'update' && old2 === 'none' && steps[0] === 'update' && fs.readFileSync(path.join(toolOld, su.LOADER), 'latin1').includes("'0.7.1'") &&
        su._readVersion(stubNow) === '0.7.1' && stubNow.includes("Combine($PSScriptRoot, '" + su.LOADER + "')") &&
        su._findLoader(toolOld) === path.join(toolOld, su.LOADER) && !fs.existsSync(path.join(tool, su.OLD_LOADER)), old1 + ' ' + old2 + ' ' + steps.join() + ' ' + stubNow);
    // src/ files of releases before (b7 D1)
    {
        const over = path.join(sbx, 'retire'), fresh = path.join(sbx, 'retire-new');
        const put = (root, rel, text) => { fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true }); fs.writeFileSync(path.join(root, rel), text || 'x'); };
        const has = (rel) => fs.existsSync(path.join(over, rel));
        for (const n of ['core', 'overlay-host', 'native-step', 'mine']) put(over, 'src/' + n + '.ps1');
        put(over, 'data/overlay-host.ps1');
        put(fresh, 'src/core.ps1');
        put(over, 'data/watcher.pid', '4242');
        const realIs = su._isPowerShell;
        let alive = true;
        su._isPowerShell = (pid) => pid === 4242 && alive;
        // the watcher's lock, held or not: Windows refuses node the open
        const realOpen = su._openForWrite;
        let held = true;
        su._openForWrite = (p) => { if (held && path.basename(p) === 'watcher.lock') throw Object.assign(new Error('held'), { code: 'EBUSY' }); };
        const win = { waitMs: 60, pollMs: 10, platform: 'win32' };
        const stuck = await su._retire(fresh, over, () => { }, win);
        check('retire: while the old PowerShell watcher runs on, it is asked to stop and its files stay',
            stuck.length === 0 && has('src/overlay-host.ps1') && has('src/native-step.ps1') && fs.readFileSync(path.join(over, 'data', 'stop'), 'utf8') === 'stop', stuck.join());
        let thereWhenEnded = false;
        setTimeout(() => { thereWhenEnded = has('src/overlay-host.ps1'); alive = false; }, 80);
        const gone = await su._retire(fresh, over, () => { }, { waitMs: 5000, pollMs: 10, platform: 'win32' });
        check('retire: once it has ended, the retired parts go - never an unknown file, a listed one or anything in data/',
            thereWhenEnded && gone.slice().sort().join() === 'native-step,overlay-host' && !has('src/overlay-host.ps1') && !has('src/native-step.ps1') &&
            has('src/core.ps1') && has('src/mine.ps1') && has('data/overlay-host.ps1'), thereWhenEnded + ' ' + gone.join());
        // a stale watcher.pid: its number is a terminal's now, or this process's
        const left = async (opts) => {
            put(over, 'src/agyhub.ps1');
            fs.rmSync(path.join(over, 'data', 'stop'), { force: true });
            const went = await su._retire(fresh, over, () => { }, opts);
            return went.join() === 'agyhub' && !has('data/stop');
        };
        alive = true;
        held = false;
        check('retire: a PowerShell under a stale watcher.pid, the watcher\'s lock free, is not asked or waited for', await left(win));
        held = true;
        su._isPowerShell = () => true;
        put(over, 'data/watcher.pid', String(process.pid));
        check('retire: this process\'s own number in watcher.pid is no watcher', await left(win));
        put(over, 'data/watcher.pid', '4242');
        // a Mac's lock is not node's to see: the command line says
        const realCommand = su._commandOf;
        const mac = { waitMs: 60, pollMs: 10, platform: 'darwin' };
        su._commandOf = () => '/usr/local/bin/pwsh -NoLogo';
        const terminal = await left(mac);
        su._commandOf = () => 'pwsh -NoProfile -EncodedCommand ' + Buffer.from('. s; Invoke-ChatqWatchLoop', 'utf16le').toString('base64');
        put(over, 'src/agyhub.ps1');
        const waited = await su._retire(fresh, over, () => { }, mac);
        check('retire: on a Mac a terminal under that number is left be, the watcher\'s command line waited for',
            terminal && waited.length === 0 && has('src/agyhub.ps1') && has('data/stop'), terminal + ' ' + waited.join());
        su._commandOf = realCommand;
        su._openForWrite = realOpen;
        su._isPowerShell = realIs;
        check('retire: this process, which is node, is no PowerShell', su._isPowerShell(process.pid) === false);
    }
    {
        const where = path.join(sbx, 'on-linux');
        warned.length = 0;
        const on = () => su.setUp({ extensionPath: ext70, folder: where, log: () => { }, platform: 'linux' });
        const got = [await on(), await on()];
        check('setUp: on Linux nothing is installed, and one line says Windows and Mac only for now',
            got.join() === 'none,none' && !fs.existsSync(where) && warned.length === 1 && /Windows and Mac only for now/.test(warned[0]), got.join() + ' ' + warned.join(' / '));
        warned.length = 0;
    }
    // onReady: once the loader is in place, before the profile step, which
    // waits on a question nobody may ever answer
    const tool3 = path.join(sbx, 'tool3');
    const readyAt = [];
    let stepGo = null;
    su._profileStep = () => { readyAt.push('step'); return new Promise(r => { stepGo = r; }); };
    const onReady = () => readyAt.push('ready:' + fs.existsSync(path.join(tool3, su.LOADER)));
    const pending = su.setUp({ extensionPath: ext70, folder: tool3, log: () => { }, onReady });
    for (let i = 0; i < 50 && !stepGo; i++) await tick();
    const readyWhileAsking = readyAt.join();
    if (stepGo) stepGo();
    const rr1 = await pending;
    readyAt.length = 0;
    su._profileStep = async () => { readyAt.push('step'); };
    su._writeState(tool3, {});
    const rr2 = await su.setUp({ extensionPath: ext70, folder: tool3, log: () => { }, onReady });
    const readyThere = readyAt.join();
    readyAt.length = 0;
    const rr3 = await su.setUp({ extensionPath: ext70, folder: path.join(sbx, 'docs'), log: () => { }, onReady });
    check('setUp: onReady the moment its copy put the loader there, or at once where it was there, and before the profile step, which may never end; never for a folder it did not install into',
        readyWhileAsking === 'ready:true,step' && rr1 === 'install' && readyThere === 'ready:true,step' && rr2 === 'none' && rr3 === 'foreign' && readyAt.length === 0,
        readyWhileAsking + ' / ' + readyThere + ' / ' + rr1 + ' ' + rr2 + ' ' + rr3 + ' ' + readyAt.join());
    su._profileStep = realStep;

    // chatManager.folder on a drive that refuses writes (D:\): usable() says
    // why, nothing is copied, the toast names the setting and offers the
    // default, and the profile line comes from the default's copy
    const realUsable = su._usable;
    const realMkdir = fs.mkdirSync;
    fs.mkdirSync = (p, ...a) => { if (String(p).includes('refused-drive')) throw new Error('UNKNOWN: unknown error, mkdir'); return realMkdir(p, ...a); };
    const refused = realUsable(path.join(sbx, 'refused-drive'));
    fs.mkdirSync = realMkdir;
    check('usable: a folder whose mkdir throws is refused with the reason; a writable one is null and leaves no probe',
        /unknown error, mkdir/.test(refused) && realUsable(path.join(sbx, 'usable-ok')) === null &&
        fs.readdirSync(path.join(sbx, 'usable-ok', 'data')).length === 0, String(refused));
    const defTool = path.join(sbx, 'default-tool');
    fs.mkdirSync(path.join(defTool, 'data'), { recursive: true });
    fs.writeFileSync(path.join(defTool, su.LOADER), "$script:ChatVersion = '0.7.0'\r\n");
    const dropped = path.join(sbx, 'unwritable');
    const toasts = [], stepsAt = [], picks = [];
    let copyCalls = 0;
    su._usable = (f) => (f === dropped ? 'UNKNOWN: unknown error, mkdir' : realUsable(f));
    let lineThere = true;
    su._profileStep = async (o) => { stepsAt.push(o); return lineThere; };
    stub.window.showWarningMessage = async (m, ...b) => { toasts.push({ m, b }); return picks.shift(); };
    const upSet = (force, o) => su.setUp(Object.assign({ extensionPath: ext70, folder: dropped, log: () => { }, force, defaultFolder: defTool, fromSetting: true }, o));
    const copyWatch = su._put;
    su._put = (...a) => { copyCalls++; return copyWatch(...a); };
    su._saidUnusable = false;
    const u0 = await upSet(true);
    const w0 = toasts[0];
    check('setUp: a chatManager.folder that cannot be written is never copied into; the toast names it, the reason and the default\'s copy, with both buttons',
        u0 === 'failed' && copyCalls === 0 && toasts.length === 1 && w0.b.join() === 'Use default,Open setting' &&
        w0.m === su.texts.folderUnusable(dropped, 'UNKNOWN: unknown error, mkdir', true, defTool) &&
        w0.m.startsWith('chatManager.folder is ' + dropped) && w0.m.includes('A working copy is already in ' + defTool + '.'), u0 + ' ' + (w0 && w0.m));
    check('setUp: forced, the profile step runs on the default\'s own loader and version, and says so',
        stepsAt.length === 1 && stepsAt[0].folder === defTool && stepsAt[0].loader === path.join(defTool, su.LOADER) && stepsAt[0].version === '0.7.0' &&
        stepsAt[0].action === 'none' && stepsAt[0].force === true && said.includes(su.texts.fallback(defTool)) && !fs.existsSync(path.join(defTool, 'data', 'ask.lock')));
    // the default's copy with no data/ yet (found on Tier 1: its ask.lock
    // could not be made); and a line not added (Not now) is not called used
    fs.rmSync(path.join(defTool, 'data'), { recursive: true, force: true });
    said.length = 0; stepsAt.length = 0; lineThere = false;
    await upSet(true);
    check('setUp: the fallback makes the default\'s data/ for its lock, and claims the line only where it is there',
        stepsAt.length === 1 && !said.includes(su.texts.fallback(defTool)) && !fs.existsSync(path.join(defTool, 'data', 'ask.lock')), JSON.stringify(said));
    lineThere = true;
    toasts.length = 0; stepsAt.length = 0;
    await upSet(false);
    await upSet(false);
    check('setUp: automatic runs speak once a window session and take no fallback; a forced one speaks again',
        toasts.length === 0 && (await upSet(true), toasts.length === 1));
    toasts.length = 0; su._saidUnusable = false;
    await upSet(false);
    await upSet(false);
    check('setUp: the first automatic run speaks once, the second not', toasts.length === 1, String(toasts.length));
    toasts.length = 0; stepsAt.length = 0;
    const noDef = await upSet(true, { defaultFolder: path.join(sbx, 'no-default') });
    check('setUp: no default copy - the question says so without it, and no profile step runs', noDef === 'failed' && !/A working copy/.test(toasts[0].m) && stepsAt.length === 0);
    toasts.length = 0;
    await upSet(true, { fromSetting: false });
    check('setUp: an unwritable folder that is not from the setting gets the plain copyFailed, without the buttons',
        toasts.length === 1 && toasts[0].b.length === 0 && /could not put/.test(toasts[0].m) && !/chatManager\.folder/.test(toasts[0].m));
    check('texts: copyFailed names chatManager.folder when it came from the setting, and not otherwise',
        /in X \(from chatManager\.folder\): boom\./.test(su.texts.copyFailed('X', 'boom', true)) && !/chatManager/.test(su.texts.copyFailed('X', 'boom', false)));
    // a copy that fails inside the lock, for a setting's folder: the question, not a second toast
    su._usable = realUsable;
    toasts.length = 0;
    const badSet = await su.setUp({ extensionPath: ext70, folder: bad, log: () => { }, force: true, defaultFolder: defTool, fromSetting: true });
    check('setUp: a copy that fails in a setting\'s folder asks about the default once, not twice', badSet === 'failed' && toasts.length === 1 && /cannot write to/.test(toasts[0].m), toasts.length + ' ' + (toasts[0] && toasts[0].m));
    // the buttons, picked
    su._usable = (f) => (f === dropped ? 'UNKNOWN: unknown error, mkdir' : realUsable(f));
    toasts.length = 0; stepsAt.length = 0; picks.push('Use default');
    const pickedWith = [];
    await upSet(true, { onPick: (p) => pickedWith.push(p) });
    await tick();
    check('setUp: the pick reaches onPick', pickedWith.join() === 'Use default', pickedWith.join());
    const reran = [], realSetUpA = su.setUp, cleared = [];
    const plainCfg = stub.workspace.getConfiguration;
    stub.workspace.getConfiguration = (sec) => Object.assign(plainCfg(sec), {
        inspect: (k) => ({ key: k, workspaceValue: 'D:\\x' }),
        update: async (k, v, t) => { cleared.push(sec + '.' + k + '=' + v + '@' + t); }
    });
    stub.ConfigurationTarget = { Global: 1, Workspace: 2, WorkspaceFolder: 3 };
    su.setUp = async (o) => { reran.push(o.force); return 'none'; };
    await ext._useDefaultOrOpen({ extensionPath: ext70 }, 'Use default');
    su.setUp = realSetUpA;
    stub.workspace.getConfiguration = plainCfg;
    check('Use default: chatManager.folder cleared at the level it is set, then setup run again, forced',
        cleared.join() === 'chatManager.folder=undefined@2' && reran.join() === 'true', cleared.join() + ' ' + reran.join());
    const opened = [];
    stub.commands.executeCommand = async (...a) => { opened.push(a.join(' ')); };
    await ext._useDefaultOrOpen({}, 'Open setting');
    check('Open setting: the Settings editor opens on chatManager.folder', opened.join() === 'workbench.action.openSettings chatManager.folder', opened.join());
    // a path on this PC: Settings Sync must not carry it to another, where
    // it names a folder that is not there and the tool folder is never updated
    const folderProp = selfManifest.contributes.configuration.properties['chatManager.folder'];
    check('chatManager.folder is machine-scoped, so Settings Sync leaves it on this PC', folderProp && folderProp.scope === 'machine', JSON.stringify(folderProp && folderProp.scope));
    // the status bar item
    const setupItems = [];
    const plainSb2 = stub.window.createStatusBarItem;
    stub.window.createStatusBarItem = () => { const it = { text: '', shown: false, show() { this.shown = true; }, hide() { this.shown = false; }, dispose() { } }; setupItems.push(it); return it; };
    const si1 = ext._updateSetupItem('failed', dropped, 'boom');
    const it0 = setupItems[0];
    const si2 = ext._updateSetupItem('install', dropped, '');
    const shownThenHidden = it0.shown === false;
    ext._updateSetupItem('failed', dropped, 'boom');
    stub.window.createStatusBarItem = plainSb2;
    check('status item: shown on a failed setup with the folder and reason, the warning colour and the install command; hidden after any other result; one item',
        si1 === 'shown' && si2 === 'hidden' && shownThenHidden && it0.shown === true && setupItems.length === 1 && it0.text === '$(warning) Chat Manager setup' &&
        it0.tooltip.includes(dropped) && it0.tooltip.includes('boom') && it0.command === 'chatManager.installTerminal' &&
        it0.backgroundColor && it0.backgroundColor.id === 'statusBarItem.warningBackground', si1 + ' ' + si2);
    su._usable = realUsable;
    su._put = copyWatch;
    su._profileStep = realStep;
    stub.window.showWarningMessage = async (m) => { warned.push(m); };
    su._inGitCheckout = realGit;

    // the native panel's exe in the package (payload/bin, build.js
    // stageBin): copied first, best-effort, Windows only; other versions'
    // bin folders pruned after
    const TGT = 'x86_64-pc-windows-msvc';
    // as build.js leaves it: one exe, and build.json saying whether it is the watcher too
    const mkBinPayload = (at, v, watcher) => {
        mkPayload(at, v);
        const b = path.join(at, 'payload', 'bin', v, TGT);
        fs.mkdirSync(b, { recursive: true });
        fs.writeFileSync(path.join(b, 'chatq-overlay.exe'), 'exe ' + v);
        fs.writeFileSync(path.join(b, 'THIRD-PARTY-NOTICES.html'), 'notices ' + v);
        fs.writeFileSync(path.join(at, 'payload', 'build.json'), JSON.stringify({ version: v, watcher: !!watcher }) + '\n');
        return path.join(at, 'payload');
    };
    const binPay = mkBinPayload(path.join(sbx, 'extbin'), '0.7.1');
    const realPut = su._put, realRenameDir = su._renameDir;
    const binLog = [];
    const blog = (m) => binLog.push(m);
    const exeAt = (f, v) => path.join(f, 'bin', v, TGT, 'chatq-overlay.exe');
    const bt1 = path.join(sbx, 'bt1');
    const putSeen = [];
    su._put = (a, b) => { putSeen.push(path.basename(b) + ':' + fs.existsSync(path.join(bt1, 'src')) + ':' + fs.existsSync(path.join(bt1, su.LOADER))); realPut(a, b); };
    su._copyPayload(binPay, bt1, blog, 'win32');
    su._put = realPut;
    check('bin: the exe and its notices are put before src/ and the loader, and land where the tool looks',
        putSeen.length === 2 && putSeen.every(s => s.endsWith(':false:false')) && fs.readFileSync(exeAt(bt1, '0.7.1'), 'latin1') === 'exe 0.7.1' &&
        fs.existsSync(path.join(bt1, 'bin', '0.7.1', TGT, 'THIRD-PARTY-NOTICES.html')) && fs.existsSync(path.join(bt1, su.LOADER)) &&
        fs.existsSync(path.join(bt1, 'src', 'core.ps1')), putSeen.join());
    // the same version's exe running: Windows refuses the rename over it
    const bt2 = path.join(sbx, 'bt2');
    binLog.length = 0;
    su._put = (a, b) => { if (/chatq-overlay\.exe$/.test(b)) throw new Error('EBUSY: resource busy or locked'); realPut(a, b); };
    let bt2Threw = false, bt2Failed = null;
    try { su._copyPayload(binPay, bt2, blog, 'win32'); bt2Failed = su._copyBin(binPay, bt2, blog, 'win32'); } catch (e) { bt2Threw = true; }
    su._put = realPut;
    check('bin: an exe that cannot be written is logged and left - the notices, src/ and the loader still land, and nothing throws',
        !bt2Threw && !fs.existsSync(exeAt(bt2, '0.7.1')) && fs.existsSync(path.join(bt2, 'bin', '0.7.1', TGT, 'THIRD-PARTY-NOTICES.html')) &&
        fs.readFileSync(path.join(bt2, su.LOADER), 'latin1').includes("'0.7.1'") && fs.existsSync(path.join(bt2, 'src', 'core.ps1')) &&
        binLog.some(m => /could not put bin\\0\.7\.1\\x86_64-pc-windows-msvc\\chatq-overlay\.exe/.test(m)) &&
        bt2Failed && bt2Failed.length === 1 && /chatq-overlay\.exe$/.test(bt2Failed[0]) &&
        !fs.readdirSync(path.join(bt2, 'bin', '0.7.1', TGT)).some(n => n.endsWith('.new')), binLog.join(' | '));
    // (bin/current, the stable copy of the exe, is no version: the prune leaves it, and the lists below hold it)
    // prune: an old version, one whose exe runs (its open for writing
    // refused, as Windows does - and Windows would let the folder be
    // renamed, so no rename may touch it), one whose rename is refused, one
    // whose delete fails after its rename, a prune left half-done, a build
    // of your own
    const realOpenForWrite = su._openForWrite, realRmDir = su._rmDir;
    const bt3 = path.join(sbx, 'bt3');
    for (const n of ['0.7.0', '0.6.0', '0.4.0', '0.3.0', '0.5.0.prune', 'mine', '0.7']) {
        fs.mkdirSync(path.join(bt3, 'bin', n, TGT), { recursive: true });
        fs.writeFileSync(path.join(bt3, 'bin', n, TGT, 'chatq-overlay.exe'), n);
    }
    binLog.length = 0;
    const bt3Opened = [], bt3Renamed = [];
    let bt3Threw = false;
    su._openForWrite = (p) => {
        bt3Opened.push(path.relative(path.join(bt3, 'bin'), p));
        if (p.includes(path.sep + '0.6.0' + path.sep)) { const e = new Error('EBUSY: resource busy or locked, open'); e.code = 'EBUSY'; throw e; }
        realOpenForWrite(p);
    };
    su._renameDir = (a, b) => { bt3Renamed.push(path.basename(a) + '>' + path.basename(b)); if (path.basename(a) === '0.3.0') throw new Error('EPERM: operation not permitted'); realRenameDir(a, b); };
    su._rmDir = (p) => { if (path.basename(p) === '0.4.0.prune') throw new Error('EBUSY: resource busy or locked, rmdir'); realRmDir(p); };
    try { su._copyPayload(binPay, bt3, blog, 'win32'); } catch (e) { bt3Threw = true; }
    su._renameDir = realRenameDir; su._openForWrite = realOpenForWrite; su._rmDir = realRmDir;
    const bt3Has = fs.readdirSync(path.join(bt3, 'bin')).sort().join();
    check('bin: other versions\' folders pruned; one whose exe runs kept whole and never renamed, and said; a refused rename kept; a failed delete put back; a half-done prune finished; names not a version left',
        !bt3Threw && bt3Has === '0.3.0,0.4.0,0.6.0,0.7,0.7.1,current,mine' &&
        fs.existsSync(exeAt(bt3, '0.6.0')) && fs.existsSync(exeAt(bt3, '0.4.0')) && fs.existsSync(exeAt(bt3, '0.7.1')) &&
        bt3Opened.includes(path.join('0.6.0', TGT, 'chatq-overlay.exe')) && !bt3Renamed.some(r => r.includes('0.6.0')) &&
        bt3Renamed.includes('0.4.0>0.4.0.prune') && bt3Renamed.includes('0.4.0.prune>0.4.0') &&
        binLog.some(m => /kept bin\\0\.6\.0, in use: .*chatq-overlay\.exe/.test(m)) && binLog.some(m => /kept bin\\0\.3\.0, in use/.test(m)) &&
        binLog.some(m => /kept bin\\0\.4\.0, in use: .*, put back/.test(m)) &&
        binLog.some(m => /removed bin\\0\.7\.0/.test(m)) && binLog.some(m => /removed bin\\0\.5\.0\.prune/.test(m)),
        bt3Has + ' | ' + bt3Renamed.join() + ' | ' + binLog.join(' | '));
    // and for real on Windows: an exe running from an old version's folder
    // - a copy of ping.exe, which waits - keeps that folder, by its own
    // name; this process's child only, killed after
    if (process.platform === 'win32') {
        const bt5 = path.join(sbx, 'bt5');
        const held = path.join(bt5, 'bin', '0.6.0', TGT, 'chatq-overlay.exe');
        fs.mkdirSync(path.dirname(held), { recursive: true });
        fs.copyFileSync(path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'ping.exe'), held);
        const child = require('child_process').spawn(held, ['-n', '30', '127.0.0.1'], { stdio: 'ignore', windowsHide: true });
        const nap = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
        let bt5Busy = false;
        for (let i = 0; i < 50 && !bt5Busy; i++) {
            try { su._openForWrite(held); nap(100); } catch (e) { bt5Busy = true; }
        }
        binLog.length = 0;
        su._copyPayload(binPay, bt5, blog, 'win32');
        const bt5Has = fs.readdirSync(path.join(bt5, 'bin')).sort().join();
        child.kill();
        // gone before the sandbox is removed
        for (let i = 0; i < 50; i++) { try { su._openForWrite(held); break; } catch (e) { nap(100); } }
        check('bin: a folder whose exe really runs is kept under its own name, not renamed aside',
            bt5Busy && bt5Has === '0.6.0,0.7.1,current' && fs.existsSync(held) && binLog.some(m => /kept bin\\0\.6\.0, in use/.test(m)),
            bt5Busy + ' | ' + bt5Has + ' | ' + binLog.join(' | '));
    }
    const bt4 = path.join(sbx, 'bt4');
    fs.mkdirSync(path.join(bt4, 'bin', '0.6.0'), { recursive: true });
    su._copyPayload(binPay, bt4, blog, 'darwin');
    su._copyPayload(binPay, bt4, blog, 'linux');
    check('bin: a package with no Mac part copies no exe on a Mac, nor any on Linux, and nothing in bin/ is pruned there; the scripts still land',
        !fs.existsSync(path.join(bt4, 'bin', '0.7.1')) && fs.existsSync(path.join(bt4, 'bin', '0.6.0')) &&
        fs.existsSync(path.join(bt4, su.LOADER)) && su._copyBin(binPay, bt4, blog, 'darwin').length === 0);

    // the stable copy for the token saver's hook (docs/maintenance-spec.md 4.6): bin/current/<target>/
    // chatq-overlay.exe, put with the release's exe, replaced by a later release, never pruned
    const stableAt = (f) => path.join(f, 'bin', 'current', TGT, 'chatq-overlay.exe');
    const stableDir = (f) => path.join(f, 'bin', 'current', TGT);
    const binPay2 = mkBinPayload(path.join(sbx, 'extbin2'), '0.7.2');
    const sk1 = path.join(sbx, 'sk1');
    su._copyPayload(binPay, sk1, blog, 'win32');
    const sk1First = fs.readFileSync(stableAt(sk1), 'latin1');
    su._copyPayload(binPay2, sk1, blog, 'win32');
    check('stable: the exe is copied to bin/current with the release\'s; a later release replaces it, its old folder is pruned and current is not',
        sk1First === 'exe 0.7.1' && fs.readFileSync(stableAt(sk1), 'latin1') === 'exe 0.7.2' &&
        fs.readdirSync(path.join(sk1, 'bin')).sort().join() === '0.7.2,current' && fs.readdirSync(stableDir(sk1)).join() === 'chatq-overlay.exe');
    // held by a running hook: the write over it is refused, the rename is not - the new copy goes in, the old one
    // aside as .old-<n>, kept while it is held and deleted once it is not
    const sk2 = path.join(sbx, 'sk2');
    su._copyPayload(binPay, sk2, blog, 'win32');
    const realStablePut = su._stablePut, realUnlink = su._unlinkFile, realRenameFile = su._renameFile;
    let sk2Held = true;
    su._stablePut = (a, b) => { if (sk2Held && fs.existsSync(b)) { const e = new Error('EPERM: operation not permitted, rename'); e.code = 'EPERM'; throw e; } realStablePut(a, b); };
    su._unlinkFile = (p) => { if (sk2Held) { const e = new Error('EBUSY: resource busy or locked, unlink'); e.code = 'EBUSY'; throw e; } realUnlink(p); };
    binLog.length = 0;
    let sk2Threw = false;
    try { su._copyPayload(binPay2, sk2, blog, 'win32'); } catch (e) { sk2Threw = true; }
    const sk2Names = fs.readdirSync(stableDir(sk2)).sort().join();
    const sk2Now = fs.readFileSync(stableAt(sk2), 'latin1'), sk2Aside = fs.readFileSync(path.join(stableDir(sk2), 'chatq-overlay.old-1.exe'), 'latin1');
    const sk2Log = binLog.join(' | ');
    // the next release while the first aside is still held: the next number
    const binPay3 = mkBinPayload(path.join(sbx, 'extbin3'), '0.7.3');
    su._copyPayload(binPay3, sk2, blog, 'win32');
    const sk2Names3 = fs.readdirSync(stableDir(sk2)).sort().join();
    sk2Held = false;
    su._copyPayload(binPay3, sk2, blog, 'win32');
    su._stablePut = realStablePut; su._unlinkFile = realUnlink;
    check('stable: a copy held by a running hook is renamed aside to .old-<n>, the new one copied in, nothing logged; the asides stay while held and go once not',
        !sk2Threw && sk2Now === 'exe 0.7.2' && sk2Aside === 'exe 0.7.1' && sk2Names === 'chatq-overlay.exe,chatq-overlay.old-1.exe' &&
        sk2Names3 === 'chatq-overlay.exe,chatq-overlay.old-1.exe,chatq-overlay.old-2.exe' && fs.readFileSync(stableAt(sk2), 'latin1') === 'exe 0.7.3' &&
        fs.readdirSync(stableDir(sk2)).join() === 'chatq-overlay.exe' && !sk2Log.includes('could not'), sk2Names + ' | ' + sk2Names3 + ' | ' + sk2Log);
    // even the rename refused: said, the old copy left as it was, nothing thrown, no .new left
    const sk3 = path.join(sbx, 'sk3');
    su._copyPayload(binPay, sk3, blog, 'win32');
    su._stablePut = (a, b) => { if (fs.existsSync(b)) throw new Error('EPERM: operation not permitted, rename'); realStablePut(a, b); };
    su._renameFile = () => { throw new Error('EPERM: operation not permitted, rename'); };
    binLog.length = 0;
    let sk3Threw = false;
    try { su._copyPayload(binPay2, sk3, blog, 'win32'); } catch (e) { sk3Threw = true; }
    su._stablePut = realStablePut; su._renameFile = realRenameFile;
    check('stable: when even the rename is refused it is logged, the old copy is left as it was, and nothing throws',
        !sk3Threw && fs.readFileSync(stableAt(sk3), 'latin1') === 'exe 0.7.1' && fs.readdirSync(stableDir(sk3)).join() === 'chatq-overlay.exe' &&
        binLog.some(m => /could not replace bin\\current\\x86_64-pc-windows-msvc\\chatq-overlay\.exe - left as it was: EPERM/.test(m)), binLog.join(' | '));
    // a payload with no exe puts no stable copy, and off Windows none is made
    const sk4 = path.join(sbx, 'sk4');
    su._stableExe(sk4, '0.7.1', blog);
    su._copyPayload(binPay, sk4, blog, 'linux');
    check('stable: no exe of that version, or not Windows: no bin/current', !fs.existsSync(path.join(sk4, 'bin', 'current')));
    // and for real on Windows: the copy running (a copy of ping.exe, which waits) is replaced by a rename, the
    // child still running from the old copy; once it ends the next call deletes the aside. On a loaded PC the
    // file was at times held at first and free by the call (why is not known; the child gone is the likely one):
    // a round whose child is not running right after the call shows nothing, and is taken again
    if (process.platform === 'win32') {
        const nap = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
        const running = (c) => { try { process.kill(c.pid, 0); return true; } catch (e) { return false; } };
        let sk5, sk5Busy, sk5Running, sk5Names, sk5Now, child, sk5Round = 0;
        do {
            sk5Round++;
            sk5 = path.join(sbx, 'sk5-' + sk5Round);
            const heldExe = stableAt(sk5);
            fs.mkdirSync(path.dirname(heldExe), { recursive: true });
            fs.copyFileSync(path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'ping.exe'), heldExe);
            fs.mkdirSync(path.dirname(exeAt(sk5, '0.7.1')), { recursive: true });
            fs.writeFileSync(exeAt(sk5, '0.7.1'), 'exe 0.7.1');
            child = require('child_process').spawn(heldExe, ['-n', '30', '127.0.0.1'], { stdio: 'ignore', windowsHide: true });
            sk5Busy = false;
            for (let i = 0; i < 50 && !sk5Busy; i++) {
                try { su._openForWrite(heldExe); nap(100); } catch (e) { sk5Busy = true; }
            }
            binLog.length = 0;
            su._stableExe(sk5, '0.7.1', blog);
            sk5Names = fs.readdirSync(stableDir(sk5)).sort().join();
            sk5Now = fs.readFileSync(stableAt(sk5), 'latin1');
            sk5Running = running(child);
            child.kill();
        } while (!sk5Running && sk5Round < 5);
        let sk5Gone = false;
        for (let i = 0; i < 50 && !sk5Gone; i++) { try { su._openForWrite(path.join(stableDir(sk5), 'chatq-overlay.old-1.exe')); sk5Gone = true; } catch (e) { nap(100); } }
        su._stableExe(sk5, '0.7.1', blog);
        check('stable: a copy that really runs is renamed aside and replaced, and its aside is deleted once it has ended',
            sk5Busy && sk5Running && sk5Now === 'exe 0.7.1' && sk5Names === 'chatq-overlay.exe,chatq-overlay.old-1.exe' && sk5Gone &&
            fs.readdirSync(stableDir(sk5)).join() === 'chatq-overlay.exe' && binLog.length === 0,
            ['round ' + sk5Round, sk5Busy, sk5Running, sk5Names, binLog.join(' | ')].join(' | '));
    }

    // the watcher is the same exe under the name chatqd.exe, for the firewall rule's one path: put with the
    // release's where build.json says the exe is the watcher, replaced by a later release, and each name's own
    // set-asides
    const qdAt = (f) => path.join(f, 'bin', 'current', TGT, 'chatqd.exe');
    const qdVer = (f, v) => path.join(f, 'bin', v, TGT, 'chatqd.exe');
    const qdPay1 = mkBinPayload(path.join(sbx, 'qdbin1'), '0.7.1', true);
    const qdPay2 = mkBinPayload(path.join(sbx, 'qdbin2'), '0.7.2', true);
    const qdPay3 = mkBinPayload(path.join(sbx, 'qdbin3'), '0.7.3', true);
    const cq1 = path.join(sbx, 'cq1');
    binLog.length = 0;
    su._copyPayload(qdPay1, cq1, blog, 'win32');
    const cq1First = fs.readFileSync(qdVer(cq1, '0.7.1'), 'latin1') + '/' + fs.readFileSync(qdAt(cq1), 'latin1') + '/' + fs.readFileSync(stableAt(cq1), 'latin1');
    su._copyPayload(qdPay2, cq1, blog, 'win32');
    check('stable: the one exe is put as chatqd.exe too, in the version\'s folder and in bin/current, created where there was none, and a later release replaces both names',
        cq1First === 'exe 0.7.1/exe 0.7.1/exe 0.7.1' && fs.readFileSync(qdAt(cq1), 'latin1') === 'exe 0.7.2' && fs.readFileSync(stableAt(cq1), 'latin1') === 'exe 0.7.2' &&
        fs.readFileSync(qdVer(cq1, '0.7.2'), 'latin1') === 'exe 0.7.2' && fs.readdirSync(stableDir(cq1)).sort().join() === 'chatq-overlay.exe,chatqd.exe' &&
        !binLog.some(m => /chatqd/.test(m)), cq1First + ' | ' + fs.readdirSync(stableDir(cq1)).join() + ' | ' + binLog.join(' | '));
    // only the watcher held: it goes aside as chatqd.old-<n>.exe, the overlay is written over as usual, the asides
    // stay while held and go once not
    const cq2 = path.join(sbx, 'cq2');
    su._copyPayload(qdPay1, cq2, blog, 'win32');
    let cq2Held = true;
    su._stablePut = (a, b) => { if (cq2Held && path.basename(b) === 'chatqd.exe' && fs.existsSync(b)) { const e = new Error('EPERM: operation not permitted, rename'); e.code = 'EPERM'; throw e; } realStablePut(a, b); };
    su._unlinkFile = (p) => { if (cq2Held) { const e = new Error('EBUSY: resource busy or locked, unlink'); e.code = 'EBUSY'; throw e; } realUnlink(p); };
    binLog.length = 0;
    let cq2Threw = false;
    try { su._copyPayload(qdPay2, cq2, blog, 'win32'); } catch (e) { cq2Threw = true; }
    const cq2Names = fs.readdirSync(stableDir(cq2)).sort().join();
    const cq2Aside = fs.readFileSync(path.join(stableDir(cq2), 'chatqd.old-1.exe'), 'latin1');
    const cq2Now = fs.readFileSync(qdAt(cq2), 'latin1') + '/' + fs.readFileSync(stableAt(cq2), 'latin1');
    const cq2Log = binLog.join(' | ');
    su._copyPayload(qdPay3, cq2, blog, 'win32');
    const cq2Names3 = fs.readdirSync(stableDir(cq2)).sort().join();
    cq2Held = false;
    su._copyPayload(qdPay3, cq2, blog, 'win32');
    su._stablePut = realStablePut; su._unlinkFile = realUnlink;
    check('stable: a chatqd.exe held by the running watcher is renamed aside to chatqd.old-<n>.exe and the new one copied in; the overlay\'s own copy and asides are not mixed with it',
        !cq2Threw && cq2Aside === 'exe 0.7.1' && cq2Now === 'exe 0.7.2/exe 0.7.2' && cq2Names === 'chatq-overlay.exe,chatqd.exe,chatqd.old-1.exe' &&
        cq2Names3 === 'chatq-overlay.exe,chatqd.exe,chatqd.old-1.exe,chatqd.old-2.exe' && fs.readdirSync(stableDir(cq2)).sort().join() === 'chatq-overlay.exe,chatqd.exe' &&
        fs.readFileSync(qdAt(cq2), 'latin1') === 'exe 0.7.3' && !cq2Log.includes('could not'), cq2Names + ' | ' + cq2Names3 + ' | ' + cq2Log);
    // the rename of chatqd.exe refused: said with its own name, its old copy left, the overlay's copy still replaced
    const cq3 = path.join(sbx, 'cq3');
    su._copyPayload(qdPay1, cq3, blog, 'win32');
    su._stablePut = (a, b) => { if (path.basename(b) === 'chatqd.exe' && fs.existsSync(b)) throw new Error('EPERM: operation not permitted, rename'); realStablePut(a, b); };
    su._renameFile = () => { throw new Error('EPERM: operation not permitted, rename'); };
    binLog.length = 0;
    let cq3Threw = false;
    try { su._copyPayload(qdPay2, cq3, blog, 'win32'); } catch (e) { cq3Threw = true; }
    su._stablePut = realStablePut; su._renameFile = realRenameFile;
    check('stable: when chatqd.exe cannot even be renamed it is logged by name, its old copy is left and said to differ, the overlay\'s is still replaced and nothing throws',
        !cq3Threw && fs.readFileSync(qdAt(cq3), 'latin1') === 'exe 0.7.1' && fs.readFileSync(stableAt(cq3), 'latin1') === 'exe 0.7.2' &&
        binLog.some(m => /could not replace bin\\current\\x86_64-pc-windows-msvc\\chatqd\.exe - left as it was: EPERM/.test(m)) &&
        binLog.some(m => /bin\\current\\x86_64-pc-windows-msvc\\chatqd\.exe and the panel's exe beside it are not the same file/.test(m)) &&
        !binLog.some(m => /chatq-overlay/.test(m)), binLog.join(' | '));
    // the same version's watcher running from its own folder: copyBin cannot write over it
    const cq4 = path.join(sbx, 'cq4');
    binLog.length = 0;
    su._put = (a, b) => { if (path.basename(b) === 'chatqd.exe') throw new Error('EBUSY: resource busy or locked'); realPut(a, b); };
    let cq4Failed = null;
    try { cq4Failed = su._copyBin(qdPay1, cq4, blog, 'win32'); } finally { su._put = realPut; }
    check('bin: a chatqd.exe that cannot be written is logged by its own name and left; the overlay\'s exe and the notices still land',
        cq4Failed.length === 1 && /chatqd\.exe$/.test(cq4Failed[0]) && fs.existsSync(exeAt(cq4, '0.7.1')) && !fs.existsSync(qdVer(cq4, '0.7.1')) &&
        fs.existsSync(path.join(cq4, 'bin', '0.7.1', TGT, 'THIRD-PARTY-NOTICES.html')) &&
        binLog.some(m => /could not put bin\\0\.7\.1\\x86_64-pc-windows-msvc\\chatqd\.exe/.test(m)), binLog.join(' | '));
    // a package with no watcher (Chat Manager's) over a folder that has one: no chatqd.exe is written, and the
    // older one left beside the newer panel is said - in bin/current for a later version, in the version's own
    // folder too for the same one
    const noQd2 = mkBinPayload(path.join(sbx, 'noqd2'), '0.7.2');
    const cq5 = path.join(sbx, 'cq5');
    su._copyPayload(qdPay1, cq5, blog, 'win32');
    binLog.length = 0;
    su._copyPayload(noQd2, cq5, blog, 'win32');
    const cq5Log = binLog.filter(m => /are not the same file/.test(m));
    check('stable: a package with no watcher writes no chatqd.exe, and the older one it leaves beside its newer exe in bin/current is said',
        fs.readFileSync(qdAt(cq5), 'latin1') === 'exe 0.7.1' && fs.readFileSync(stableAt(cq5), 'latin1') === 'exe 0.7.2' && !fs.existsSync(qdVer(cq5, '0.7.2')) &&
        cq5Log.length === 1 && /bin\\current\\/.test(cq5Log[0]), binLog.join(' | '));
    const cq6 = path.join(sbx, 'cq6');
    su._copyPayload(qdPay2, cq6, blog, 'win32');
    fs.writeFileSync(path.join(noQd2, 'bin', '0.7.2', TGT, 'chatq-overlay.exe'), 'panel 0.7.2');
    binLog.length = 0;
    su._copyPayload(noQd2, cq6, blog, 'win32');
    check('bin: the same version with no watcher leaves the folder\'s chatqd.exe and says so for that folder',
        fs.readFileSync(qdVer(cq6, '0.7.2'), 'latin1') === 'exe 0.7.2' && fs.readFileSync(exeAt(cq6, '0.7.2'), 'latin1') === 'panel 0.7.2' &&
        binLog.some(m => /bin\\0\.7\.2\\x86_64-pc-windows-msvc\\chatqd\.exe and the panel's exe beside it are not the same file/.test(m)), binLog.join(' | '));

    // the Mac's part of the same package (setup.js MAC_BIN): the platform is passed in, and as Windows
    // stores no mode the calls that set one are recorded
    const MT = 'universal-apple-darwin';
    const mkMacPayload = (at, v) => {
        const p = mkBinPayload(at, v, true);
        const b = path.join(p, 'bin', v, MT);
        fs.mkdirSync(b, { recursive: true });
        fs.writeFileSync(path.join(b, 'chatq-overlay'), 'mac ' + v);
        fs.writeFileSync(path.join(b, 'THIRD-PARTY-NOTICES.html'), 'mac notices ' + v);
        return p;
    };
    const macPay1 = mkMacPayload(path.join(sbx, 'macbin1'), '0.7.1');
    const macPay2 = mkMacPayload(path.join(sbx, 'macbin2'), '0.7.2');
    const macDir = (f, v) => path.join(f, 'bin', v, MT);
    const read = (p) => fs.existsSync(p) ? fs.readFileSync(p, 'latin1') : null;
    const names = (d) => fs.existsSync(d) ? fs.readdirSync(d).sort().join() : '';
    const modes = [];
    const realWrite = fs.writeFileSync, realMove = fs.renameSync, realChmod = su._chmod;
    const recording = (run) => {
        fs.writeFileSync = (p, data, o) => { if (/chatq(d|-overlay)(\.new)?$/.test(String(p))) modes.push('write ' + path.basename(String(p)) + ' ' + (o && o.mode && o.mode.toString(8))); return realWrite.call(fs, p, data, o); };
        fs.renameSync = (a, b) => { if (/chatq(d|-overlay)$/.test(String(b))) modes.push('rename ' + path.basename(String(a)) + '>' + path.basename(String(b))); return realMove.call(fs, a, b); };
        su._chmod = (p, m) => { modes.push('chmod ' + path.basename(p) + ' ' + m.toString(8)); };
        try { run(); } finally { fs.writeFileSync = realWrite; fs.renameSync = realMove; su._chmod = realChmod; }
    };
    const mc1 = path.join(sbx, 'mc1');
    fs.mkdirSync(macDir(mc1, '0.6.0'), { recursive: true });
    fs.writeFileSync(path.join(macDir(mc1, '0.6.0'), 'chatq-overlay'), 'mac 0.6.0');
    binLog.length = 0;
    recording(() => su._copyPayload(macPay1, mc1, blog, 'darwin'));
    const count = (s) => modes.filter(x => x === s).length;
    check('mac: both names in the version\'s folder and in bin/current, each written 0755 beside its name, set 0755 and renamed over it; no Windows file; the old version pruned',
        names(macDir(mc1, '0.7.1')) === 'THIRD-PARTY-NOTICES.html,chatq-overlay,chatqd' && names(macDir(mc1, 'current')) === 'chatq-overlay,chatqd' &&
        ['chatq-overlay', 'chatqd'].every(n => read(path.join(macDir(mc1, '0.7.1'), n)) === 'mac 0.7.1' && read(path.join(macDir(mc1, 'current'), n)) === 'mac 0.7.1' &&
            count('write ' + n + '.new 755') === 2 && count('chmod ' + n + '.new 755') === 2 && count('rename ' + n + '.new>' + n) === 2 &&
            count('write ' + n + ' 755') === 0) &&
        !fs.existsSync(path.join(mc1, 'bin', '0.7.1', TGT)) && !fs.existsSync(path.join(mc1, 'bin', 'current', TGT)) &&
        names(path.join(mc1, 'bin')) === '0.7.1,current' && !binLog.some(m => /could not|not the same/.test(m)),
        modes.join(' ; ') + ' | ' + names(path.join(mc1, 'bin')) + ' | ' + binLog.join(' | '));
    modes.length = 0;
    recording(() => su._copyPayload(macPay2, mc1, blog, 'darwin'));
    check('mac: a later release replaces both names by rename, nothing set aside, and the version before is pruned',
        read(path.join(macDir(mc1, 'current'), 'chatqd')) === 'mac 0.7.2' && read(path.join(macDir(mc1, 'current'), 'chatq-overlay')) === 'mac 0.7.2' &&
        names(macDir(mc1, 'current')) === 'chatq-overlay,chatqd' && names(path.join(mc1, 'bin')) === '0.7.2,current' &&
        count('rename chatqd.new>chatqd') === 2, names(path.join(mc1, 'bin')) + ' | ' + modes.join(' ; '));
    modes.length = 0;
    recording(() => su._stableExe(mc1, '0.7.2', blog, 'darwin'));
    check('mac: a stable copy that is already the release\'s gets its exec bit set again',
        count('chmod chatqd 755') === 1 && count('chmod chatq-overlay 755') === 1, modes.join(' ; '));
    // the Mac's exe could not be written: the version before stays, scripts still land
    const mc2 = path.join(sbx, 'mc2');
    su._copyPayload(macPay1, mc2, blog, 'darwin');
    const realExec = su._putExec;
    su._putExec = () => { throw new Error('ENOSPC: no space left on device'); };
    binLog.length = 0;
    let mc2Threw = false;
    try { su._copyPayload(macPay2, mc2, blog, 'darwin'); } catch (e) { mc2Threw = true; } finally { su._putExec = realExec; }
    check('mac: a program that cannot be written is logged by its path; the scripts land and no older version is pruned',
        !mc2Threw && fs.readFileSync(path.join(mc2, su.LOADER), 'latin1').includes("'0.7.2'") && read(path.join(macDir(mc2, '0.7.1'), 'chatqd')) === 'mac 0.7.1' &&
        read(path.join(macDir(mc2, 'current'), 'chatqd')) === 'mac 0.7.1' && binLog.some(m => /could not put bin\/0\.7\.2.universal-apple-darwin.chatqd /.test(m)), binLog.join(' | '));
    const mc3 = path.join(sbx, 'mc3');
    su._copyPayload(macPay1, mc3, blog, 'win32');
    const mc4 = path.join(sbx, 'mc4');
    su._copyPayload(macPay1, mc4, blog, 'linux');
    check('mac: Windows copies no Mac file, nor makes its folder, and Linux copies no program at all',
        names(path.join(mc3, 'bin', '0.7.1')) === TGT && names(path.join(mc3, 'bin', 'current')) === TGT &&
        names(path.join(mc3, 'bin', '0.7.1', TGT)) === 'THIRD-PARTY-NOTICES.html,chatq-overlay.exe,chatqd.exe' && !fs.existsSync(path.join(mc4, 'bin')),
        names(path.join(mc3, 'bin', '0.7.1')) + ' | ' + names(path.join(mc3, 'bin', 'current')));

    // chatq-cli, the console program the chat* commands run (src/thin.ps1): beside the panel's exe in the
    // version's folder and in bin/current, on a Mac with its exec bit; and asked --version once after a copy
    const cliPay = mkMacPayload(path.join(sbx, 'clibin'), '0.7.1');
    fs.writeFileSync(path.join(cliPay, 'bin', '0.7.1', TGT, 'chatq-cli.exe'), 'cli 0.7.1');
    fs.writeFileSync(path.join(macDir(cliPay, '0.7.1'), 'chatq-cli'), 'mac cli 0.7.1');
    const cl1 = path.join(sbx, 'cl1'), cl2 = path.join(sbx, 'cl2');
    modes.length = 0;
    su._copyPayload(cliPay, cl1, blog, 'win32');
    recording(() => su._copyPayload(cliPay, cl2, blog, 'darwin'));
    const clMac = [];
    const realExecC = su._putExec;
    su._putExec = (a, b) => { clMac.push(path.basename(b)); realExecC(a, b); };
    const realChmodC = su._chmod;
    su._chmod = () => { };
    try { su._copyPayload(cliPay, path.join(sbx, 'cl3'), blog, 'darwin'); } finally { su._putExec = realExecC; su._chmod = realChmodC; }
    check('cli: chatq-cli is put in the version\'s folder and in bin/current on Windows and on a Mac, where it gets the exec bit',
        ['0.7.1', 'current'].every(v => read(path.join(cl1, 'bin', v, TGT, 'chatq-cli.exe')) === 'cli 0.7.1' && read(path.join(macDir(cl2, v), 'chatq-cli')) === 'mac cli 0.7.1') &&
        clMac.filter(n => n === 'chatq-cli').length >= 1, names(path.join(cl1, 'bin', 'current', TGT)) + ' | ' + names(macDir(cl2, 'current')) + ' | ' + clMac.join());
    const realRunC = su._run, warnWasC = stub.window.showWarningMessage;
    const clSaid = [], clRan = [];
    stub.window.showWarningMessage = async (m) => { clSaid.push(m); };
    let clBlocked, clFine, clNone, clSlow, clAgain;
    try {
        su._forgetSaid();
        su._run = async (e, a) => { clRan.push(path.basename(e) + ' ' + a.join(' ')); return { ok: false }; };
        binLog.length = 0;
        clBlocked = await su._startCli(cl1, '0.7.1', blog, 'win32');
        clNone = await su._startCli(path.join(sbx, 'bt1'), '0.7.1', blog, 'win32');
        clAgain = await su._startCli(cl1, '0.7.1', blog, 'win32');
        clRan.pop();
        su._run = async () => ({ ok: true });
        clFine = await su._startCli(cl1, '0.7.1', blog, 'win32');
        const clOnce = clSaid.length;
        let clTimeout = 0;
        su._run = async (e, a, shown, ms) => { clTimeout = ms; return { ok: false, why: 'timeout' }; };
        clSlow = await su._startCli(cl1, '0.7.1', blog, 'win32');
        const slowSaid = clSaid.splice(clOnce).join();
        check('cli: a --version that only timed out is not said to be blocked, and is given a minute',
            clSlow === false && clTimeout === 60000 && /did not answer within 60 seconds/.test(slowSaid) && !/blocked/i.test(slowSaid), clTimeout + ' ' + slowSaid);
        su._forgetSaid();
    } finally { su._run = realRunC; stub.window.showWarningMessage = warnWasC; }
    check('cli: after a copy chatq-cli is asked --version once; one that does not start is said, warned once and logged, and a package without it is not asked',
        clBlocked === false && clAgain === false && clFine === true && clNone === true && clRan.join() === 'chatq-cli.exe --version' && clSaid.length === 1 &&
        /chatq-cli\.exe is missing or Windows blocked it \(it is not signed\)/.test(clSaid[0]) && binLog.some(m => /blocked it/.test(m)), clRan.join() + ' | ' + clSaid.join() + ' | ' + binLog.join());

    // a rename Windows holds locked is tried again with a growing wait; the
    // exes of an update are asked their version first; a click may put an
    // older version over a newer one
    {
        const realRen = su._rename, realSleep = su._sleep;
        const waits = [];
        let refusals = 3;
        const hr = path.join(sbx, 'held-rename');
        fs.mkdirSync(hr, { recursive: true });
        fs.writeFileSync(path.join(hr, 'from'), 'new');
        su._sleep = (ms) => waits.push(ms);
        su._rename = (a, b) => { if (refusals-- > 0) { const e = new Error('EPERM: held'); e.code = 'EPERM'; throw e; } realRen(a, b); };
        su._put(path.join(hr, 'from'), path.join(hr, 'to'));
        const first = waits.join();
        waits.length = 0;
        su._rename = () => { const e = new Error('EBUSY: held'); e.code = 'EBUSY'; throw e; };
        let gave = '';
        try { su._put(path.join(hr, 'from'), path.join(hr, 'to2')); } catch (e) { gave = e.code; }
        const second = waits.join();
        waits.length = 0;
        try { su._stablePut(path.join(hr, 'from'), path.join(hr, 'to3')); } catch (e) { gave += ' ' + e.code; }
        su._rename = realRen; su._sleep = realSleep;
        check('setup: a rename held locked is tried again, 100 ms doubling to 3.2 s, then given up with no .new left; stableExe\'s own is not retried',
            first === '100,200,400' && read(path.join(hr, 'to')) === 'new' && second === '100,200,400,800,1600,3200' && gave === 'EBUSY EBUSY' && waits.length === 0 &&
            !fs.readdirSync(hr).some(n => n.endsWith('.new')), first + ' | ' + second + ' | ' + gave + ' | ' + waits.join());

        const realRun2 = su._run;
        const ask = mkBinPayload(path.join(sbx, 'askbin'), '0.7.1');
        su._run = async () => ({ ok: false, why: 'blocked' });
        const blocked = await su._blockedPayload(ask, '0.7.1', () => { }, 'win32');
        su._run = async () => ({ ok: false, why: 'timeout' });
        const slow = await su._blockedPayload(ask, '0.7.1', () => { }, 'win32');
        su._run = async () => ({ ok: true });
        const fine = await su._blockedPayload(ask, '0.7.1', () => { }, 'win32');
        su._run = realRun2;
        check('setup: a package whose program does not run is said before an update replaces anything; a slow one is not a blocked one',
            /chatq-overlay\.exe in this extension does not run on this PC/.test(blocked) && slow === '' && fine === '', blocked + ' | ' + slow + ' | ' + fine);
    }

    // the profile step itself, with PowerShell stood in for: hosts A and B,
    // what each answers, and every command recorded
    const ps = { A: { line: true, policy: 'RemoteSigned' }, B: { line: false, policy: 'RemoteSigned' } };
    const psRan = [];
    let installWorks = true;
    const real = { hosts: su._hosts, runPs: su._runPs, policyOf: su._policyOf, allowScripts: su._allowScripts, askCli: su._askCli };
    su._askCli = async (folder, args) => { psRan.push('cli:' + args[0]); return { why: '', json: { watcher: 'asked', overlay: 'not running' }, exe: 'CLI', detail: '' }; };
    su._hosts = () => Object.keys(ps);
    su._runPs = async (exe, loader, cmd) => {
        psRan.push(exe + ':' + cmd.split(' ')[0]);
        if (/Test-ChatProfileLine/.test(cmd)) return { ok: true, stdout: ps[exe].line === null ? 'garbage' : String(ps[exe].line ? 'True' : 'False') };
        if (/^chatinstall/.test(cmd) && installWorks) ps[exe].line = true;
        return { ok: true, stdout: '' };
    };
    su._policyOf = async (exe) => ps[exe].policy;
    // locked: a group policy decides it, and nothing here changes it
    su._allowScripts = async (exe) => { psRan.push(exe + ':allow'); if (!ps[exe].locked) ps[exe].policy = 'RemoteSigned'; return ps[exe].policy === 'RemoteSigned'; };
    let answer2 = 'Add';
    const asked2 = [];
    stub.window.showInformationMessage = async (m, ...b) => { asked2.push(m); return b.length ? answer2 : undefined; };
    stub.window.showWarningMessage = async (m, ...b) => { asked2.push('warn:' + m); return b.length ? 'Allow' : undefined; };
    const pf = path.join(sbx, 'pf');
    fs.mkdirSync(pf, { recursive: true });
    const step = (action, force) => su._profileStep({ folder: pf, loader: 'L', version: '0.7.0', action, force, log: () => { } });
    const reset2 = () => { psRan.length = 0; asked2.length = 0; su._writeState(pf, {}); };
    reset2();
    await step('update');
    check('profile: Add - chatinstall where the line was missing, checked again; after an update also where it was; one restart',
        psRan.filter(x => /chatinstall/.test(x)).sort().join() === 'A:chatinstall,B:chatinstall' && psRan.filter(x => /restart-background/.test(x)).length === 1 &&
        su._readState(pf).profile === 'yes' && asked2.includes(su.texts.added), psRan.join() + ' | ' + asked2.join(' | '));
    // a restart that could not be asked: the old ones still run, and the user is told once
    {
        const askWas = su._askCli;
        su._askCli = async (folder, args) => ({ why: 'failed', json: null, exe: 'C:\\t\\chatq-cli.exe', detail: 'exit 1' });
        reset2();
        ps.B.line = true;
        await step('update');
        const afterUpdate = asked2.filter(m => /^warn:.*still the old version/.test(m));
        reset2();
        await step('install');
        const afterInstall = asked2.filter(m => /still the old version/.test(m)).length;
        su._askCli = askWas;
        check('profile: a restart-background that fails after an update is said once, with what to do; after a first install it is not',
            afterUpdate.length === 1 && /cyberdeck -Stop/.test(afterUpdate[0]) && afterInstall === 0, JSON.stringify([afterUpdate, afterInstall]));
    }
    // the question left open: the restart is not held back by it
    reset2();
    ps.B.line = false;
    const quickInfo = stub.window.showInformationMessage;
    let answerIt = null;
    const askedNow = new Promise(r => {
        stub.window.showInformationMessage = (m, ...b) => { asked2.push(m); if (!b.length) return Promise.resolve(undefined); r(); return new Promise(a => { answerIt = a; }); };
    });
    const openStep = step('update');
    await askedNow;
    const whileOpen = psRan.filter(x => /chatinstall|restart-background/.test(x)).join();
    answerIt('Not now');
    await openStep;
    stub.window.showInformationMessage = quickInfo;
    check('profile: after an update the running watcher and overlay restart before the question is answered - and once only',
        whileOpen === 'A:chatinstall,cli:restart-background' && psRan.filter(x => /restart-background/.test(x)).length === 1, whileOpen + ' / ' + psRan.join());
    reset2();
    ps.B.line = false;
    installWorks = false;
    await step('none');
    installWorks = true;
    check('profile: Add, and the line still not there after - no "Added", the answer not kept as yes, and said',
        su._readState(pf).profile !== 'yes' && su._readState(pf).notNowFor === '0.7.0' && !asked2.includes(su.texts.added) &&
        asked2.includes('warn:' + su.texts.addFailed), JSON.stringify(su._readState(pf)) + ' | ' + asked2.join(' | '));
    reset2();
    ps.B = { line: false, policy: 'Restricted' };
    await step('none');
    check('profile: the policy would stop the line - the question says so, and Add allows scripts before the line is written',
        asked2[0] === su.texts.askPolicy('Restricted') && psRan.indexOf('B:allow') >= 0 && psRan.indexOf('B:allow') < psRan.indexOf('B:chatinstall') &&
        su._readState(pf).profile === 'yes', psRan.join() + ' | ' + asked2.join(' | '));
    reset2();
    ps.B = { line: false, policy: 'Restricted', locked: true };
    await step('none');
    check('profile: a policy that will not change - the line is not written, and said',
        !psRan.includes('B:chatinstall') && asked2.includes('warn:' + su.texts.policyStuck) && su._readState(pf).profile !== 'yes', psRan.join() + ' | ' + asked2.join(' | '));
    reset2();
    ps.B = { line: null, policy: 'RemoteSigned' };
    await step('none');
    check('profile: a PowerShell that gives no answer is neither asked about nor installed into', asked2.length === 0 &&
        !psRan.some(x => /chatinstall/.test(x)), psRan.join() + ' | ' + asked2.join(' | '));
    reset2();
    ps.A = { line: true, policy: 'Restricted', locked: true };
    ps.B = { line: true, policy: 'RemoteSigned' };
    await step('none');
    const firstAsk = asked2.slice();
    asked2.length = 0;
    await step('none');
    check('profile: a line already there that the policy never runs - offered once a version, tried on the click, and a refusal said',
        firstAsk[0] === 'warn:' + su.texts.policyHave('Restricted') && firstAsk.includes('warn:' + su.texts.policyStuck) &&
        psRan.includes('A:allow') && asked2.length === 0, firstAsk.join(' | ') + ' / ' + asked2.join(' | '));
    reset2();
    ps.A = { line: false, policy: 'RemoteSigned' };
    ps.B = { line: false, policy: 'RemoteSigned' };
    answer2 = 'Never';
    await step('none');
    const afterNever = su._readState(pf).profile;
    asked2.length = 0;
    await step('none');
    const askedAgain = asked2.length;
    await step('none', true);
    answer2 = 'Add';
    check('profile: Never is kept and never asked again - until the palette asks', afterNever === 'never' && askedAgain === 0 && asked2.length >= 1,
        afterNever + ' ' + askedAgain + ' ' + asked2.length);
    Object.assign(su, { _hosts: real.hosts, _runPs: real.runPs, _policyOf: real.policyOf, _allowScripts: real.allowScripts, _askCli: real.askCli });

    check('build: the part names in the loader\'s own list, in its order', bj._partsOf("x\r\n$chatParts = 'core', 'providers', 'overlay'\r\n").join() === 'core,providers,overlay');
    check('build: an SVG image is caught; a PNG, and a plain link to an SVG, are not',
        bj._svgImages('![a](x/demo.svg) ![b](y.png) [c](z.svg) <img alt="w" src="w.SVG">').join() === 'x/demo.svg,w.SVG');
    const realLoader = fs.readFileSync(path.join(__dirname, '..', su.LOADER), 'latin1');
    const realParts = bj._partsOf(realLoader);
    check('build: the real loader lists 3 parts, each one in src/', realParts.join() === 'shell,discoverability,thin' &&
        realParts.every(p => fs.existsSync(path.join(__dirname, '..', 'src', p + '.ps1'))), realParts.join());
    // the VSIX once left out a script a native window starts by path (the
    // loader does not load it): a script in src/ that is neither a loader part
    // nor in build.js's EXTRAS is not packed
    const srcNames = fs.readdirSync(path.join(__dirname, '..', 'src')).filter(n => /\.ps1$/i.test(n)).map(n => n.slice(0, -4)).sort();
    const packedNames = realParts.concat(bj._extras);
    check('build: every script in src/ is in the package - a loader part or one of build.js\'s extras',
        srcNames.filter(n => !packedNames.includes(n)).length === 0 && new Set(packedNames).size === packedNames.length &&
        packedNames.every(n => srcNames.includes(n)), 'not packed: ' + srcNames.filter(n => !packedNames.includes(n)).join() + ' / extras ' + bj._extras.join());
    const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'extension', 'package.json'), 'utf8'));
    check('build: the extension\'s version is the script\'s', pkg.version === su._readVersion(realLoader), pkg.version + ' / ' + su._readVersion(realLoader));
    check('build: the public changelog keeps each version\'s heading and first paragraph only',
        bj._publicChangelog('# Changelog\r\n\r\n## Unreleased\r\n\r\nsecret plan\r\n\r\n- **a**\r\n\r\n## 1.1.0 \u2014 Two\r\n\r\n- **b.** more\r\n  - deeper\r\n\r\nafter\r\n\r\n## 1.0.0 \u2014 One\r\n\r\nWhat it\r\nis.\r\n\r\nsecond\r\n\r\n- c\r\n')
            === '# Changelog\n\n## 1.1.0 \u2014 Two\n\n## 1.0.0 \u2014 One\n\nWhat it\nis.\n');
    check('build: the public changelog keeps the newest version and the milestones, no other',
        bj._publicChangelog('# Changelog\n\n## Next\n\n- n\n\n## 1.3.0 \u2014 C\n\n- c\n\n## 1.2.0 \u2014 B\n\nb\n\n## 1.1.0 \u2014 A\n\na\n', ['1.1.0'])
            === '# Changelog\n\n## 1.3.0 \u2014 C\n\n## 1.1.0 \u2014 A\n\na\n');
    const fullLog = fs.readFileSync(path.join(__dirname, '..', 'CHANGELOG.md'), 'utf8');
    const lostMiles = bj._milestones.filter(v => !fullLog.includes('\n## ' + v + ' '));
    check('build: each milestone is a version of CHANGELOG.md, and what is public never says the old name',
        lostMiles.length === 0 && !/charlie/i.test(bj._publicChangelog(fullLog)), 'not there: ' + lostMiles.join());
    check('build: the listing README shows no SVG', bj._svgImages(fs.readFileSync(path.join(__dirname, '..', 'extension', 'README.md'), 'utf8')).length === 0);
    // stamp: payload/build.json's commit and changes, git stood in for
    const sha = 'a'.repeat(40);
    const fakeGit = (head, status) => (args) => {
        if (args[0] === 'rev-parse') { if (head === null) throw new Error('not a git repository'); return head + '\n'; }
        return status;
    };
    const at = new Date('2026-11-28T01:02:03.000Z');
    const st1 = bj._stamp('1.4.0', {}, fakeGit(sha, ''), at);
    check('build: stamp of a clean checkout - its HEAD, not dirty, none changed, the build time in UTC',
        JSON.stringify(st1) === JSON.stringify({ version: '1.4.0', commit: sha, dirty: false, changed: 0, built: '2026-11-28T01:02:03.000Z' }), JSON.stringify(st1));
    const st2 = bj._stamp('1.4.0', {}, fakeGit(sha, ' M src/a.ps1\r\n?? tools/x.ps1\n D README.md\n'), at);
    check('build: stamp of a dirty checkout counts the porcelain lines', st2.commit === sha && st2.dirty === true && st2.changed === 3, JSON.stringify(st2));
    const st3 = bj._stamp('1.4.0', {}, fakeGit(null), at);
    check('build: stamp with no git and no env - commit, dirty and changed all null', st3.commit === null && st3.dirty === null && st3.changed === null, JSON.stringify(st3));
    const st4 = bj._stamp('1.4.0', { CHATQ_COMMIT: 'b'.repeat(40), GITHUB_SHA: 'c'.repeat(40) }, fakeGit(null), at);
    check('build: stamp with no git takes CHATQ_COMMIT (before GITHUB_SHA) and vouches for a clean copy',
        st4.commit === 'b'.repeat(40) && st4.dirty === false && st4.changed === 0, JSON.stringify(st4));
    const st5 = bj._stamp('1.4.0', { GITHUB_SHA: 'c'.repeat(40) }, fakeGit(null), at);
    check('build: stamp with no git takes GITHUB_SHA for the commit alone - dirty and changed stay null',
        st5.commit === 'c'.repeat(40) && st5.dirty === null && st5.changed === null, JSON.stringify(st5));
    const st6 = bj._stamp('1.4.0', { CHATQ_COMMIT: 'b'.repeat(40) }, fakeGit(sha, ' M a\n'), at);
    check('build: stamp in a checkout trusts git over CHATQ_COMMIT', st6.commit === sha && st6.dirty === true && st6.changed === 1, JSON.stringify(st6));
    const st7 = bj._stamp('1.4.0', {}, () => { throw new Error('spawn git ENOENT'); }, at);
    check('build: stamp with git missing is no error', st7.commit === null && st7.dirty === null, JSON.stringify(st7));
    // make-chat-manager: <exe> [<stage dir>] [<out dir>]
    const mcm = require(path.join(__dirname, '..', 'tools', 'make-chat-manager.js'));
    const mcmA = mcm._parseArgs(['p.exe'], path.join(sbx, 'tmp'), path.join(sbx, 'repo'));
    const mcmB = mcm._parseArgs(['p.exe', 'st', 'o'], path.join(sbx, 'tmp'), path.join(sbx, 'repo'));
    check('make-chat-manager: the out dir is the third argument, data/chat-manager of the checkout without one',
        mcmA.out === path.join(sbx, 'repo', 'data', 'chat-manager') && mcmA.stage === path.join(sbx, 'tmp', 'chat-manager-stage') &&
        mcmB.out === path.resolve('o') && mcmB.stage === path.resolve('st') && mcmB.exe === path.resolve('p.exe'), JSON.stringify([mcmA, mcmB]));
    const mcmE = mcm._packEnv({ PATH: 'p', CHATQ_OVERLAY_MAC_EXE: 'm', CHATQ_REQUIRE_MAC: '1' }, 'x.exe');
    check('make-chat-manager: build.js gets the exe and must find it whole, and no Mac exe of the caller\'s',
        JSON.stringify(mcmE) === JSON.stringify({ PATH: 'p', CHATQ_OVERLAY_EXE: 'x.exe', CHATQ_REQUIRE_BIN: '1' }), JSON.stringify(mcmE));
    const cmPack = fs.readFileSync(path.join(__dirname, '..', 'tools', 'pack.ps1'), 'utf8');
    check('pack: Chat Manager\'s exe is built panel-only and the watcher too, chatq-cli beside it',
        /--no-default-features --features 'panel-only,watcher' /.test(cmPack) && /-p chatq-cli --target-dir \$panelOnly/.test(cmPack));
    // stageBin: the one native exe into payload/bin, from CHATQ_OVERLAY_EXE
    const peOf = (machine) => {
        const b = Buffer.alloc(0x80);
        b.write('MZ', 0, 'latin1');
        b.writeUInt32LE(0x40, 0x3c);
        b.write('PE\0\0', 0x40, 'latin1');
        b.writeUInt16LE(machine, 0x44);
        return b;
    };
    check('build: an x64 Windows exe is told from an ARM64 one, a text file and a cut-off header',
        bj._isWinX64Exe(peOf(0x8664)) && !bj._isWinX64Exe(peOf(0xaa64)) && !bj._isWinX64Exe(Buffer.from('not an exe at all, only text, long enough to read 0x3c....')) &&
        !bj._isWinX64Exe(peOf(0x8664).subarray(0, 0x42)));
    const stg = path.join(sbx, 'stage');
    fs.mkdirSync(stg, { recursive: true });
    const stgExe = path.join(stg, 'chatq-overlay.exe');
    fs.writeFileSync(stgExe, peOf(0x8664));
    fs.writeFileSync(path.join(stg, 'THIRD-PARTY-NOTICES.html'), '<html>notices</html>');
    const stgCli = path.join(stg, 'chatq-cli.exe');
    fs.writeFileSync(stgCli, peOf(0x8664));
    const stgWarn = [];
    const stgRan = [];
    const stgArgs = [];
    // the stand-in for the exe's own answers: --version as the overlay, `version --root R` as chatqd
    const stgO = (said, saidQd, facts) => ({ facts, warn: (m) => stgWarn.push(m), run: (e, a) => { stgRan.push(e); stgArgs.push(a.join(' ')); return path.basename(e) === 'chatq-cli.exe' ? 'chatq-cli 0.7.1' : a[0] === 'version' ? saidQd : said; } });
    const stage = (name, env, said, saidQd) => {
        const p = path.join(sbx, 'stage-' + name, 'payload');
        const facts = {};
        let r, err = null;
        try { r = bj._stageBin(p, '0.7.1', env, stgO(said === undefined ? 'chatq-overlay 0.7.1' : said, saidQd === undefined ? 'chatqd 0.7.1 ' + TGT : saidQd, facts)); } catch (e) { err = e.message; }
        return { p, r, err, facts };
    };
    const stagedOne = (x) => !!x.r && fs.existsSync(path.join(x.r, 'chatq-overlay.exe')) && !fs.existsSync(path.join(x.r, 'chatqd.exe'));
    const sb1 = stage('ok', { CHATQ_OVERLAY_EXE: stgExe, CHATQ_REQUIRE_BIN: '1' });
    check('build: the exe named is staged once, with the notices, in payload/bin/<version>/x86_64-pc-windows-msvc - asked --version, and version --root <checkout> as the watcher',
        !sb1.err && sb1.r === path.join(sb1.p, 'bin', '0.7.1', TGT) && stagedOne(sb1) && sb1.facts.watcher === true &&
        fs.existsSync(path.join(sb1.r, 'THIRD-PARTY-NOTICES.html')) && stgRan.join() === stgExe + ',' + stgExe + ',' + stgCli &&
        fs.existsSync(path.join(sb1.r, 'chatq-cli.exe')) && stgArgs.join('|') === '--version|version --root ' + path.resolve(__dirname, '..') + '|--version' && stgWarn.length === 0, sb1.err || stgWarn.join(' | ') + ' | ' + stgArgs.join('|'));
    // the desk device's firmware: the folder beside the overlay's, packed when it is there
    const stgBoard = path.join(sbx, 'esp32s3-175c');
    fs.mkdirSync(stgBoard, { recursive: true });
    fs.writeFileSync(path.join(stgBoard, 'chatq-device.bin'), 'fw');
    fs.writeFileSync(path.join(stgBoard, 'chatq-device.json'), '{}');
    const sbFw = stage('board', { CHATQ_OVERLAY_EXE: stgExe, CHATQ_REQUIRE_BIN: '1' });
    fs.rmSync(stgBoard, { recursive: true });
    const boardAt = (s) => path.join(s.p, 'bin', '0.7.1', 'esp32s3-175c');
    check('build: the desk device firmware beside the overlay folder is packed with it, and its absence is no error',
        !sbFw.err && fs.readdirSync(boardAt(sbFw)).sort().join() === 'chatq-device.bin,chatq-device.json' &&
        !fs.existsSync(boardAt(sb1)) && stgWarn.length === 0, sbFw.err || stgWarn.join(' | '));
    stgWarn.length = 0;
    const stq6 = stage('qd-older', { CHATQ_OVERLAY_EXE: stgExe }, undefined, 'chatqd 0.7.0 ' + TGT);
    const stq7 = stage('qd-scripts', { CHATQ_OVERLAY_EXE: stgExe }, undefined, 'chatqd 0.7.1 ' + TGT + ': the scripts are 0.7.0');
    const stq5 = stage('qd-not', { CHATQ_OVERLAY_EXE: stgExe }, undefined, '');
    check('build: an exe that does not answer as this version\'s chatqd - another version, told the scripts are another one, or no watcher in it - fails it even locally, and nothing is staged',
        /not chatqd 0\.7\.1/.test(stq6.err || '') && /the scripts are 0\.7\.0/.test(stq7.err || '') && /version --root .* says ""/.test(stq5.err || '') &&
        [stq5, stq6, stq7].every(x => !fs.existsSync(path.join(x.p, 'bin'))), stq5.err + ' / ' + stq6.err + ' / ' + stq7.err);
    // the real asker: a non-zero exit that said something (chatqd's 2 and 3) is its answer; one that said nothing throws
    const ev = (code, text) => bj._exeVersion(process.execPath, ['-e', (text ? 'console.log(' + JSON.stringify(text) + ');' : '') + 'process.exit(' + code + ')']);
    let evSilent = false;
    try { ev(2, ''); } catch (e) { evSilent = true; }
    check('build: exeVersion returns what the exe printed, whatever its exit code, and throws when it printed nothing and failed',
        ev(0, 'chatqd 1.0.0 t') === 'chatqd 1.0.0 t' && ev(2, 'chatqd 1.0.0 t: the scripts are 0.9.0') === 'chatqd 1.0.0 t: the scripts are 0.9.0' && evSilent);
    const sb2 = stage('none', { CHATQ_REQUIRE_BIN: '1' });
    const sb3 = stage('gone', { CHATQ_OVERLAY_EXE: path.join(stg, 'nope.exe'), CHATQ_REQUIRE_BIN: '1' });
    check('build: with CHATQ_REQUIRE_BIN=1, no exe named or none there fails the build',
        /CHATQ_REQUIRE_BIN/.test(sb2.err || '') && /not there/.test(sb3.err || '') && !fs.existsSync(path.join(sb2.p, 'bin')), sb2.err + ' / ' + sb3.err);
    const sb4 = stage('local', {});
    check('build: a local build with no exe warns, naming the panel and the watcher, and packs none',
        !sb4.err && sb4.r === null && sb4.facts.watcher === undefined && stgWarn.length === 1 && /will not start on Windows/.test(stgWarn[0]) && /there is no watcher/.test(stgWarn[0]) &&
        !fs.existsSync(path.join(sb4.p, 'bin')), sb4.err + ' / ' + stgWarn.join(' | '));
    // stageMac: the Mac's exe from the artifact mac-exe, checked against the build.json beside it
    const fat = (cpus, cut) => {
        const b = Buffer.alloc(0x100);
        b.writeUInt32BE(0xcafebabe, 0);
        b.writeUInt32BE(cpus.length, 4);
        cpus.forEach((c, i) => { b.writeUInt32BE(c, 8 + i * 20); b.writeUInt32BE(0x80 + i * 0x20, 16 + i * 20); b.writeUInt32BE(0x20, 20 + i * 20); });
        return cut ? b.subarray(0, cut) : b;
    };
    const ARM = 0x0100000c, X64 = 0x01000007;
    check('mac: a universal file with both slices is told from a one-slice one, a thin one, a text file and one cut short',
        bj._isUniversalMac(fat([X64, ARM])) && !bj._isUniversalMac(fat([ARM])) && !bj._isUniversalMac(fat([ARM, ARM])) && !bj._isUniversalMac(fat([X64, X64])) &&
        !bj._isUniversalMac(peOf(0x8664)) && !bj._isUniversalMac(fat([X64, ARM], 0x90)));
    const tree = 'd'.repeat(40);
    const shaOf = (b) => require('crypto').createHash('sha256').update(b).digest('hex');
    const macStage = (name, o) => {
        const dir = path.join(sbx, 'mac-' + name), p = path.join(dir, 'payload');
        fs.mkdirSync(dir, { recursive: true });
        const buf = o.buf || fat([X64, ARM]);
        const file = path.join(dir, 'chatq-overlay');
        fs.writeFileSync(file, buf);
        if (o.notices !== false) fs.writeFileSync(path.join(dir, 'THIRD-PARTY-NOTICES.html'), '<html>mac</html>');
        const cliBuf = o.cliBuf || fat([X64, ARM]);
        if (o.cli !== false) fs.writeFileSync(path.join(dir, 'chatq-cli'), cliBuf);
        fs.writeFileSync(path.join(dir, 'build.json'), '\uFEFF' + JSON.stringify(Object.assign({ version: '0.7.1', tree, sha256: shaOf(buf), cliSha256: shaOf(cliBuf) }, o.said)));
        const facts = {}, warned = [];
        let r, err = null;
        try { r = bj._stageMac(p, '0.7.1', Object.assign({ CHATQ_OVERLAY_MAC_EXE: file }, o.env), { facts, warn: (m) => warned.push(m) }); } catch (e) { err = e.message; }
        return { p, r, err, facts, warned };
    };
    const ms1 = macStage('ok', {});
    check('mac: the programs and notices are staged in payload/bin/<version>/universal-apple-darwin, and build.json\'s four go into the stamp\'s mac',
        !ms1.err && ms1.r === path.join(ms1.p, 'bin', '0.7.1', 'universal-apple-darwin') && fs.readdirSync(ms1.r).sort().join() === 'THIRD-PARTY-NOTICES.html,chatq-cli,chatq-overlay' &&
        fs.readFileSync(path.join(ms1.r, 'chatq-overlay')).equals(fat([X64, ARM])) && ms1.facts.mac.version === '0.7.1' && ms1.facts.mac.tree === tree &&
        ms1.facts.mac.sha256 === shaOf(fat([X64, ARM])) && ms1.facts.mac.cliSha256 === shaOf(fat([X64, ARM])) && ms1.warned.length === 0, ms1.err || JSON.stringify(ms1.facts));
    const msBad = [
        macStage('sha', { said: { sha256: 'e'.repeat(64) } }), macStage('version', { said: { version: '0.7.0' } }), macStage('slice', { buf: fat([ARM]) }),
        macStage('tree', { said: { tree: 'HEAD' } }), macStage('notices', { notices: false })];
    check('mac: a wrong sha256, another version, one slice, no tree hash or no notices fails the build, and nothing is staged',
        /sha256/.test(msBad[0].err) && /version 0\.7\.0, not 0\.7\.1/.test(msBad[1].err) && /arm64 and x86_64/.test(msBad[2].err) && /native tree/.test(msBad[3].err) &&
        /THIRD-PARTY/.test(msBad[4].err) && msBad.every(x => !fs.existsSync(path.join(x.p, 'bin')) && x.facts.mac === undefined), msBad.map(x => x.err).join(' / '));
    const msCli = [macStage('cli-gone', { cli: false }), macStage('cli-sha', { said: { cliSha256: 'e'.repeat(64) } }), macStage('cli-slice', { cliBuf: fat([ARM]) })];
    check('mac: no chatq-cli beside the exe, one its build.json does not describe, or one of one slice fails the build, and nothing is staged',
        /no chatq-cli beside/.test(msCli[0].err) && /chatq-cli is not the file its build\.json describes/.test(msCli[1].err) && /chatq-cli is not a universal/.test(msCli[2].err) &&
        msCli.every(x => !fs.existsSync(path.join(x.p, 'bin')) && x.facts.mac === undefined), msCli.map(x => x.err).join(' / '));
    const ms2 = macStage('none', { env: { CHATQ_OVERLAY_MAC_EXE: '', CHATQ_REQUIRE_BIN: '1' } });
    const ms3 = macStage('required', { env: { CHATQ_OVERLAY_MAC_EXE: '', CHATQ_REQUIRE_MAC: '1' } });
    check('mac: with no Mac exe named the package says it holds no Mac part - an error with CHATQ_REQUIRE_MAC=1 alone, never with CHATQ_REQUIRE_BIN',
        !ms2.err && ms2.r === null && ms2.facts.mac === undefined && ms2.warned.length === 1 && /no Mac part/.test(ms2.warned[0]) &&
        /CHATQ_REQUIRE_MAC=1/.test(ms3.err || ''), ms2.warned.join() + ' / ' + ms3.err);
    const txt = path.join(stg, 'text.exe');
    fs.writeFileSync(txt, 'echo not an exe');
    const sb5 = stage('text', { CHATQ_OVERLAY_EXE: txt });
    const sb6 = stage('older', { CHATQ_OVERLAY_EXE: stgExe }, 'chatq-overlay 0.7.0');
    check('build: a file that is not an x64 exe, or an exe of another version, fails it even locally',
        /not an x64 Windows exe/.test(sb5.err || '') && /not chatq-overlay 0\.7\.1/.test(sb6.err || '') &&
        !fs.existsSync(path.join(sb5.p, 'bin')) && !fs.existsSync(path.join(sb6.p, 'bin')), sb5.err + ' / ' + sb6.err);
    const bare = path.join(sbx, 'stage-bare');
    fs.mkdirSync(bare, { recursive: true });
    fs.writeFileSync(path.join(bare, 'chatq-overlay.exe'), peOf(0x8664));
    fs.writeFileSync(path.join(bare, 'chatq-cli.exe'), peOf(0x8664));
    stgWarn.length = 0;
    const sb7 = stage('bare-ci', { CHATQ_OVERLAY_EXE: path.join(bare, 'chatq-overlay.exe'), CHATQ_REQUIRE_BIN: '1' });
    const sb8 = stage('bare-local', { CHATQ_OVERLAY_EXE: path.join(bare, 'chatq-overlay.exe') });
    check('build: no licence notices beside the exe fail CI\'s build; a local one warns and stages the exe alone',
        /THIRD-PARTY-NOTICES/.test(sb7.err || '') && !sb8.err && fs.existsSync(path.join(sb8.r, 'chatq-overlay.exe')) &&
        !fs.existsSync(path.join(sb8.r, 'THIRD-PARTY-NOTICES.html')) && stgWarn.length === 1 && /cargo about/.test(stgWarn[0]), sb7.err + ' / ' + stgWarn.join(' | '));
    // chatq-cli beside the exe: asked its own version, and missed where CI needs it
    const cliStage = (name, cliBytes, env, saidCli) => {
        const dir = path.join(sbx, 'stage-cli-' + name), p = path.join(dir, 'payload');
        fs.mkdirSync(dir, { recursive: true });
        const exe = path.join(dir, 'chatq-overlay.exe');
        fs.writeFileSync(exe, peOf(0x8664));
        fs.writeFileSync(path.join(dir, 'THIRD-PARTY-NOTICES.html'), 'n');
        if (cliBytes) fs.writeFileSync(path.join(dir, 'chatq-cli.exe'), cliBytes);
        const warned = [];
        let r, err = null;
        const run = (e, a) => path.basename(e) === 'chatq-cli.exe' ? saidCli || 'chatq-cli 0.7.1' : a[0] === 'version' ? 'chatqd 0.7.1 ' + TGT : 'chatq-overlay 0.7.1';
        try { r = bj._stageBin(p, '0.7.1', Object.assign({ CHATQ_OVERLAY_EXE: exe }, env), { facts: {}, warn: (m) => warned.push(m), run }); } catch (e) { err = e.message; }
        return { p, r, err, warned };
    };
    const sc1 = cliStage('none-ci', null, { CHATQ_REQUIRE_BIN: '1' }), sc2 = cliStage('none-local', null, {});
    const sc3 = cliStage('older', peOf(0x8664), {}, 'chatq-cli 0.7.0'), sc4 = cliStage('arm', peOf(0xaa64), {});
    check('build: no chatq-cli.exe beside the exe fails CI\'s build, and a local one warns and packs without it; another version or another machine\'s fails either',
        /no chatq-cli\.exe beside/.test(sc1.err || '') && !sc2.err && sc2.warned.length === 1 && /chatq-cli\.exe/.test(sc2.warned[0]) && !fs.existsSync(path.join(sc2.r, 'chatq-cli.exe')) &&
        /not chatq-cli 0\.7\.1/.test(sc3.err || '') && /chatq-cli\.exe is not an x64/.test(sc4.err || '') && [sc1, sc3, sc4].every(x => !fs.existsSync(path.join(x.p, 'bin'))),
        [sc1.err, sc2.warned.join(), sc3.err, sc4.err].join(' / '));
    check('package: .vscodeignore keeps payload/, the exe inside it', !fs.readFileSync(path.join(__dirname, '..', 'extension', '.vscodeignore'), 'utf8').split(/\r?\n/).map(s => s.trim()).some(p => /^(payload|payload\/\*\*|\*\*\/\*\.exe|\*\.exe|\*\*\/\*\.html|\*\.html)$/.test(p)));
    // the watch panel: its half in watch.js, which the package must carry -
    // vsce packs every file .vscodeignore does not name - and what VS Code
    // reads of package.json to offer it and bring it back after a reload
    const ignored = fs.readFileSync(path.join(__dirname, '..', 'extension', '.vscodeignore'), 'utf8').split(/\r?\n/).map(s => s.trim()).filter(Boolean);
    const cmds = ((pkg.contributes || {}).commands || []).map(c => c.command);
    const wr = ((pkg.contributes || {}).configuration || {}).properties || {};
    check('package: watch.js carried - no .vscodeignore line names it; the watch command, chatManager.watchRuns (on by default) and the panel\'s activation event declared',
        !ignored.some(p => /^(watch\.js|\*\.js|\*\*\/\*\.js)$/.test(p)) && fs.existsSync(path.join(__dirname, '..', 'extension', 'watch.js')) &&
        cmds.includes('chatManager.watchRun') && !!wr['chatManager.watchRuns'] && wr['chatManager.watchRuns'].type === 'boolean' && wr['chatManager.watchRuns'].default === true &&
        (pkg.activationEvents || []).includes('onWebviewPanel:chatManager.watch'), ignored.join() + ' / ' + JSON.stringify(pkg.activationEvents));
    // the package's files, as vsce takes them: every file under extension/
    // that no .vscodeignore line names. icon.png among them, the one
    // package.json names, a 256 px PNG (scaled from its master by
    // skins/tools/make_icon.py); nothing from a data/ folder or a skin pack -
    // a pack picked on this PC stays in data/skins, never in the package
    const extDir = path.join(__dirname, '..', 'extension');
    const ignRx = ignored.map(p => new RegExp('^' + p.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*\*/g, '\0').replace(/\*/g, '[^/]*').replace(/\0/g, '.*') + '(/.*)?$'));
    const walkExt = (d, rel) => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => {
        const r = rel ? rel + '/' + e.name : e.name;
        return e.isDirectory() ? walkExt(path.join(d, e.name), r) : [r];
    });
    const packed = walkExt(extDir, '').filter(r => !ignRx.some(rx => rx.test(r)));
    const iconBuf = fs.readFileSync(path.join(extDir, 'icon.png'));
    const iconPng = iconBuf.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) && iconBuf.toString('latin1', 12, 16) === 'IHDR';
    const iconWH = iconPng ? iconBuf.readUInt32BE(16) + 'x' + iconBuf.readUInt32BE(20) : 'not a PNG';
    const strays = packed.filter(r => /(^|\/)(data|skins|design)\//i.test(r));
    check('package: icon.png packed - the file package.json names, a 256x256 PNG - and nothing from a data/ folder or a skin pack',
        pkg.icon === 'icon.png' && packed.includes('icon.png') && iconWH === '256x256' && packed.includes('package.json') && strays.length === 0,
        pkg.icon + ' / ' + iconWH + ' / ' + packed.length + ' files / ' + strays.join());
    // the hook VS Code runs once the extension is gone: plain Node, so no
    // vscode module, and the note it reads is never packed
    check('package: uninstall.js carried and run by vscode:uninstall with node; data/ never packed; Uninstall everything... in the palette',
        (pkg.scripts || {})['vscode:uninstall'] === 'node uninstall.js' && packed.includes('uninstall.js') && ignored.includes('data/**') &&
        !packed.some(r => /^data\//.test(r)) && !/require\(['"]vscode['"]\)/.test(fs.readFileSync(path.join(extDir, 'uninstall.js'), 'utf8')) &&
        ((pkg.contributes || {}).commands || []).some(c => c.command === 'chatManager.uninstallAll' && c.title === 'Uninstall everything...' && c.category === 'Chat Manager'),
        JSON.stringify(pkg.scripts) + ' / ' + packed.join());
    // uninstall.js's main, PowerShell stood in for: one detached spawn per
    // host, the profile answer forgotten, and nothing thrown whatever is wrong
    const un = require(path.join(__dirname, '..', 'extension', 'uninstall.js'));
    const unDir = path.join(sbx, 'un-ext');
    const unTool = path.join(sbx, 'un-tool');
    const unLoader = path.join(unTool, su.LOADER);
    const unNote = (o) => { fs.mkdirSync(path.join(unDir, 'data'), { recursive: true }); fs.writeFileSync(path.join(unDir, 'data', 'uninstall.json'), JSON.stringify(o)); };
    fs.mkdirSync(path.join(unTool, 'data'), { recursive: true });
    fs.writeFileSync(unLoader, "$script:ChatVersion = '0.7.0'\r\n");
    fs.writeFileSync(path.join(unTool, 'data', 'extension.json'), JSON.stringify({ profile: 'yes' }));
    const unSpawns = [];
    let unUnref = 0, unThrows = false;
    const realUnSpawn = un._spawn, realUnHosts = su._hosts;
    un._spawn = (exe, args, o) => { if (unThrows) throw new Error('no spawn'); unSpawns.push({ exe, args, o }); return { on() { }, unref() { unUnref++; } }; };
    su._hosts = () => ['PS', 'PWSH'];
    unNote({ folder: unTool });
    const un1 = un._main(unDir);
    check('uninstall.js: a plain chatuninstall -ByExtension in every PowerShell, each detached with its output dropped, its cwd beside the folder - and the profile answer forgotten',
        un1 === 'started in 2' && unSpawns.length === 2 && unSpawns.map(s => s.exe).join() === 'PS,PWSH' && unUnref === 2 &&
        unSpawns.every(s => dec(s.args) === "$env:CHATQ_OVERLAY='1'; . '" + unLoader + "'; chatuninstall -ByExtension *> $null" &&
            s.o.detached === true && s.o.stdio === 'ignore' && s.o.windowsHide && s.o.cwd === path.dirname(unTool)) &&
        su._readState(unTool).profile === undefined,
        un1 + ' | ' + unSpawns.map(s => s.exe + ':' + dec(s.args)).join(' | ') + ' | ' + JSON.stringify(su._readState(unTool)));
    unSpawns.length = 0;
    fs.rmSync(unTool, { recursive: true, force: true });
    const un2 = un._main(unDir);
    fs.rmSync(path.join(unDir, 'data', 'uninstall.json'), { force: true });
    const un3 = un._main(unDir);
    unNote({ folder: 'relative/tool' });
    const un4 = un._main(unDir);
    check('uninstall.js: the folder or its loader gone - Uninstall everything ran - or no note, or a relative folder: nothing started',
        un2 === 'no loader in ' + unTool && un3 === 'no folder' && un4 === 'no folder' && unSpawns.length === 0, [un2, un3, un4, unSpawns.length].join(' / '));
    fs.mkdirSync(path.join(unTool, 'data'), { recursive: true });
    fs.writeFileSync(unLoader, "$script:ChatVersion = '0.7.0'\r\n");
    unNote({ folder: unTool });
    su._hosts = () => [];
    const un5 = un._main(unDir);
    su._hosts = () => ['PS', 'PWSH'];
    unThrows = true;
    let unWent = false, un6;
    try { un6 = un._main(unDir); } catch (e) { unWent = true; }
    unThrows = false;
    check('uninstall.js: no PowerShell - said; a spawn that throws - failed, never thrown',
        un5 === 'no PowerShell' && /^failed - no spawn$/.test(un6) && !unWent && unSpawns.length === 0, un5 + ' / ' + un6);
    un._spawn = realUnSpawn;
    su._hosts = realUnHosts;

    // the tool folder, as set
    cfgVals['chatManager.folder'] = 'Tools/relative';
    const relTo = ext._toolFolder();
    delete cfgVals['chatManager.folder'];
    cfgVals['chatManagerReload.signalFile'] = path.resolve('/c/Users/me/reload-request');
    const oddTo = ext._toolFolder();
    delete cfgVals['chatManagerReload.signalFile'];
    const dflt = ext._defaultFolder(require('os').homedir());
    check('the tool folder: a relative one, or a signalFile not in a data/ folder, falls back to the default - never C:\\ or C:\\Users',
        relTo === dflt && oddTo === dflt, relTo + ' | ' + oddTo);
    // the default under a home: the new name, unless it is not there and the
    // folder from before 0.11.11 holds the tool
    const dfHome = path.join(dir, 'home-default-ext');
    fs.rmSync(dfHome, { recursive: true, force: true });
    const dfNew = path.join(dfHome, 'Tools', 'Chat-Session-Agent-Mk5'), dfOld = path.join(dfHome, 'Tools', 'Charlie-and-the-chat-factory');
    const df1 = ext._defaultFolder(dfHome);
    fs.mkdirSync(dfOld, { recursive: true });
    const df2 = ext._defaultFolder(dfHome);
    fs.writeFileSync(path.join(dfOld, su.OLD_LOADER), '');
    const df3 = ext._defaultFolder(dfHome);
    fs.mkdirSync(dfNew, { recursive: true });
    const df4 = ext._defaultFolder(dfHome);
    check('the default tool folder: ~/Tools/Chat-Session-Agent-Mk5, or the one from before 0.11.11 while it holds the tool and the new one is not there',
        df1 === dfNew && df2 === dfNew && df3 === dfOld && df4 === dfNew, [df1, df2, df3, df4].join(' | '));

    // the overlay started on activation, with the platform, the config, the
    // lock and PowerShell stood in for
    const ov = path.join(sbx, 'ov');
    fs.mkdirSync(path.join(ov, 'data'), { recursive: true });
    fs.writeFileSync(path.join(ov, su.LOADER), "$script:ChatVersion = '0.7.1'\r\n");
    const lockFile = path.join(ov, 'data', 'overlay.lock');
    check('the overlay lock: missing, or there and opened by nobody, is not held', !ext._lockHeld(lockFile) &&
        (fs.writeFileSync(lockFile, ''), !ext._lockHeld(lockFile)));
    // force: a first look that fails skips the write, and the check says so
    fs.rmSync(lockFile, { force: true });
    // the real thing, as the overlay holds it: opened with no sharing, and held
    // till its stdin ends - no set time a starved check could sleep through. One
    // that never says it holds it is started again, three in all: a machine short
    // of memory can fail its start - refused to node, or dead as it loads - or
    // its open. The detail has each exit code, and the last one's first error line
    const winPs = su.windowsPowerShell();
    if (process.platform === 'win32' && fs.existsSync(winPs)) {
        const heldFile = path.join(ov, 'data', 'held.lock');
        const exits = [];
        let opened = false, whileHeld = false, afterExit = false, err = '';
        for (let i = 0; i < 3 && !opened; i++) {
            let child;
            err = '';
            try {
                child = require('child_process').spawn(winPs, ['-NoProfile', '-NonInteractive', '-Command',
                    "$ErrorActionPreference = 'Stop'; $f = [IO.File]::Open(" + ext._psQuote(heldFile) + ", 'OpenOrCreate', 'ReadWrite', 'None'); [Console]::Out.WriteLine('held'); $null = [Console]::In.ReadLine(); $f.Close()"],
                    { windowsHide: true });
            } catch (e) {
                // a refused start node throws for, most codes; the rest come
                // as 'error', with 'close' after it
                exits.push(e.code || 'spawn');
                err = e.message;
                continue;
            }
            child.on('error', e => { err += e.message; });
            child.stderr.on('data', d => { err += d; });
            // on close, not exit: its output is all read by then
            const exited = new Promise(r => child.on('close', r));
            let giveUp;
            opened = await new Promise(r => {
                let out = '';
                child.stdout.on('data', d => { out += d; if (/held/.test(out)) r(true); });
                exited.then(() => r(false));
                giveUp = setTimeout(() => r(false), 30000);
            });
            clearTimeout(giveUp);
            whileHeld = opened && ext._lockHeld(heldFile);
            if (opened) child.stdin.end(); else child.kill();
            exits.push(await exited);
            afterExit = ext._lockHeld(heldFile);
        }
        check('the overlay lock, held for real by a PowerShell: held while it is open, free once it lets go', whileHeld && !afterExit,
            opened + ' ' + whileHeld + ' ' + afterExit + ', exit ' + exits.join(' ') + (err.trim() ? ': ' + err.trim().split(/\r?\n/)[0] : ''));
    } else {
        console.log('  skip  the overlay lock, held for real by a PowerShell: no Windows PowerShell here');
    }
    const realIo = Object.assign({}, ext._overlayIo);
    const ovRan = [];
    let ovSays = 'started';
    // chatq-cli, as it answers each word; lost: a program that gave no answer
    const realAsk = su._askCli;
    const cliSays = (json) => ({ why: '', json, exe: 'CLI', detail: '' });
    const lost = (why, x) => Object.assign({ why, json: null, exe: 'C:\\t\\chatq-cli.exe', detail: why }, x);
    su._askCli = async (folder, args) => {
        ovRan.push(args.join(' ') + ' @ ' + folder);
        if (ovSays === 'throw') throw new Error('boom');
        return typeof ovSays === 'object' ? ovSays : cliSays({ result: ovSays });
    };
    let ovCfg = null;
    let ovHeld = false;
    // overlay.log as the blocked-start watch reads it (null: none), and the
    // reads it put off (later), run by hand
    let ovLog = null;
    const ovLater = [];
    const ioError = (code) => { const e = new Error(code); e.code = code; return e; };
    Object.assign(ext._overlayIo, {
        platform: () => 'win32',
        later: (fn) => { ovLater.push(fn); },
        readFile: (f) => {
            if (f === path.join(ov, 'data', 'logs', 'overlay.log') && ovLog !== null) return ovLog;
            if (ovCfg === null || f !== path.join(ov, 'data', 'config.json')) throw ioError('ENOENT');
            if (ovCfg === 'EACCES') throw ioError('EACCES');
            return ovCfg;
        },
        lockHeld: (f) => ovHeld && f === lockFile
    });
    cfgVals['chatManager.folder'] = ov;
    const ovStart = async (x) => {
        ovRan.length = 0;
        ovCfg = x.cfg === undefined ? null : x.cfg;
        ovHeld = !!x.held;
        ext._overlayIo.platform = () => x.platform || 'win32';
        return ext._startOverlay({});
    };
    const s1 = await ovStart({});
    check('overlay: on Windows with no config.json, started - chatq-cli overlay-auto, once, on the tool folder, and its word taken',
        s1 === 'started' && ovRan.length === 1 && ovRan[0] === 'overlay-auto @ ' + ov, s1 + ' ' + ovRan.join());
    const ctxOv = {};
    ovRan.length = 0;
    const s2a = await ext._startOverlay(ctxOv);
    const s2b = await ext._startOverlay(ctxOv);
    check('overlay: one start per activation', s2a === 'started' && s2b === 'already' && ovRan.length === 1, s2a + ' ' + s2b + ' ' + ovRan.join());
    const s3 = await ovStart({ cfg: '\uFEFF{"overlay":{"autoStart":false}}' });
    const s3b = await ovStart({ cfg: '{"overlay":{"autoStart":false}}', platform: 'darwin' });
    check('overlay: autoStart false - not started, BOM or not', s3 === 'off' && s3b === 'off' && ovRan.length === 0, s3 + ' ' + s3b);
    const s4 = await ovStart({ platform: 'darwin' });
    const s4b = await ovStart({ platform: 'darwin', cfg: '{"overlay":{"theme":"dark"}}' });
    const s4c = await ovStart({ platform: 'darwin', cfg: '{"overlay":{"autoStart":true}}' });
    check('overlay: off by default on a Mac, started there only when turned on', s4 === 'off' && s4b === 'off' && s4c === 'started' && ovRan.length === 1, s4 + ' ' + s4b + ' ' + s4c);
    const s4d = await ovStart({ cfg: '{"overlay":{"autoStart":"vscode"}}' });
    const s4e = await ovStart({ platform: 'darwin', cfg: '{"overlay":{"autoStart":"VSCode"}}' });
    check('overlay: autoStart vscode is on for a VS Code window, on a Mac too', s4d === 'started' && s4e === 'started' && ovRan.length === 1, s4d + ' ' + s4e);
    const s5 = await ovStart({ platform: 'linux', cfg: '{"overlay":{"autoStart":true}}' });
    check('overlay: never where there is no panel to draw', s5 === 'no panel' && ovRan.length === 0, s5);
    const s6 = await ovStart({ held: true });
    check('overlay: its lock held - already running, nothing started', s6 === 'running' && ovRan.length === 0, s6);
    cfgVals['chatManager.folder'] = path.join(sbx, 'no-loader');
    const s7 = await ovStart({});
    cfgVals['chatManager.folder'] = ov;
    check('overlay: no loader in the tool folder - not started', s7 === 'no loader' && ovRan.length === 0, s7);
    ovSays = 'running';
    const s8 = await ovStart({});
    ovSays = 'nonsense';
    const s8b = await ovStart({});
    ovSays = 'throw';
    let s8c, ovThrew = false;
    try { s8c = await ovStart({}); } catch (e) { ovThrew = true; }
    ovSays = 'started';
    check('overlay: the program\'s word as it said it; no word, or the ask failing, is failed and never thrown',
        s8 === 'running' && s8b === 'failed' && s8c === 'failed' && !ovThrew, s8 + ' ' + s8b + ' ' + s8c);
    const ovWarnWas = stub.window.showWarningMessage;
    const ovWarned = [];
    stub.window.showWarningMessage = async (m) => { ovWarned.push(m); };
    ext._forgetCliSaid();
    ovLater.length = 0;
    ovSays = lost('timeout');
    const s8d = await ovStart({});
    const s8dSaid = ovWarned.length;
    ovSays = lost('blocked', { code: 'EPERM' });
    const s8e = await ovStart({});
    const s8f = await ovStart({});
    ovSays = 'started';
    stub.window.showWarningMessage = ovWarnWas;
    ext._forgetCliSaid();
    check('overlay: chatq-cli blocked - failed, said once a window as Windows\' block, and no log watched; one that only ran out of time is only logged',
        s8d === 'failed' && s8dSaid === 0 && s8e === 'failed' && s8f === 'failed' && ovWarned.length === 1 && /^chatq-cli\.exe .*Windows blocked it/.test(ovWarned[0]) && ovLater.length === 0,
        [s8d, s8dSaid, s8e, s8f, ovWarned.join(' | '), ovLater.length].join(' '));
    const s9 = await ovStart({ cfg: '{"overlay":{"autoStart":fal' });
    const s9b = await ovStart({ cfg: 'EACCES' });
    const s9c = await ovStart({ cfg: '{"theme":"dark"}' });
    check('overlay: a config.json that does not parse, or cannot be read, is off - it may be what turned it off; a missing key is the default',
        s9 === 'off' && s9b === 'off' && s9c === 'started' && ovRan.length === 1, s9 + ' ' + s9b + ' ' + s9c);
    const ctxL = {};
    ovRan.length = 0;
    ovCfg = null;
    cfgVals['chatManager.folder'] = path.join(sbx, 'no-loader');
    const s10a = await ext._startOverlay(ctxL);
    cfgVals['chatManager.folder'] = ov;
    const s10b = await ext._startOverlay(ctxL);
    const s10c = await ext._startOverlay(ctxL);
    check('overlay: a look before the loader is there does not use up the one start; a start that ran does',
        s10a === 'no loader' && s10b === 'started' && s10c === 'already' && ovRan.length === 1, s10a + ' ' + s10b + ' ' + s10c);

    // Smart App Control blocks the unsigned exe: overlay.log has Windows'
    // words, and the window says so once (overlay.log 2026-12-11, this PC)
    const blLine = (iso) => iso + '  the Rust host did not start (it would not start: This command cannot be run due to the error: ' +
        'An Application Control policy has blocked this file.) - cyberdeck tries again';
    const bl = blLine('2026-12-11T15:10:25.3431041+09:00');
    const blAt = Date.parse('2026-12-11T15:10:25.343+09:00');
    check('overlay blocked: a blocked line stamped at or after the start is found, 7 fraction digits and all; an older one or another line is not',
        ext._blockedSince('2026-12-11T15:10:20.1+09:00  overlay 1 started\r\n' + bl + '\r\n', blAt - 1000) === bl &&
        ext._blockedSince(bl, blAt + 1000) === null && ext._blockedSince('2026-12-11T15:10:25.3+09:00  overlay 1 started', 0) === null &&
        ext._blockedSince('', 0) === null && ext._blockedSince(blLine('2026-12-11T06:10:25.343Z'), blAt) !== null,
        String(ext._blockedSince(bl, blAt - 1000)));
    const blErrWas = stub.window.showErrorMessage;
    const blErrs = [];
    stub.window.showErrorMessage = async (m, ...b) => { blErrs.push({ m, b }); return undefined; };
    ext._forgetBlocked();
    ovLater.length = 0;
    ovLog = '';
    const ob1 = await ovStart({});
    const blQueued = ovLater.length;
    ovLater.shift()();
    const blRequeued = ovLater.length;
    ovLog = blLine('2026-12-11T00:00:00.000Z') + '\r\n';
    ovLater.shift()();
    const blOld = blErrs.length;
    ovLog += blLine(new Date().toISOString()) + '\r\n';
    ovLater.shift()();
    await new Promise(r => setImmediate(r));
    const blSaid = blErrs.length;
    const ob2 = await ovStart({});
    while (ovLater.length) ovLater.shift()();
    ovSays = 'running';
    const ob3 = await ovStart({});
    const blRunning = ovLater.length;
    ovSays = 'started';
    const ob4 = await ovStart({ platform: 'darwin', cfg: '{"overlay":{"autoStart":true}}' });
    const blMac = ovLater.length;
    stub.window.showErrorMessage = blErrWas;
    ovLog = null;
    ovLater.length = 0;
    ext._forgetBlocked();
    check('overlay blocked: after a start that ran, overlay.log is read until a blocked line from this start shows, then said once as an error naming Smart App Control - never for an older line, a running overlay or a Mac',
        ob1 === 'started' && blQueued === 1 && blRequeued === 1 && blOld === 0 && blSaid === 1 && /Smart App Control/.test(blErrs[0].m) &&
        blErrs[0].b[0] === ext._texts.overlayBlockedLog && ob2 === 'started' && blErrs.length === 1 &&
        ob3 === 'running' && blRunning === 0 && ob4 === 'started' && blMac === 0,
        [ob1, blQueued, blRequeued, blOld, blSaid, ob2, blErrs.length, ob3, blRunning, ob4, blMac].join(' '));

    // one message a cause: what setup or a start already said, neither Show it nor overlay.log says again
    {
        const warnWas3 = stub.window.showWarningMessage, errWas3 = stub.window.showErrorMessage;
        const said3 = [];
        stub.window.showWarningMessage = async (m) => { said3.push(m); };
        stub.window.showErrorMessage = async (m) => { said3.push(m); };
        ext._forgetCliSaid();
        ext._forgetBlocked();
        su._firstSaid('blocked', 'win32');
        ovLog = blLine(new Date().toISOString()) + '\r\n';
        ovLater.length = 0;
        ovSays = 'started';
        await ovStart({});
        while (ovLater.length) ovLater.shift()();
        const quiet = said3.length;
        ovSays = lost('blocked', { code: 'EPERM' });
        await ovStart({});
        ovSays = 'started';
        const unprompted = said3.length;
        stub.window.showWarningMessage = warnWas3; stub.window.showErrorMessage = errWas3;
        ovLog = null;
        ovLater.length = 0;
        ext._forgetCliSaid();
        ext._forgetBlocked();
        check('a blocked program already said: no second message from the overlay\'s start or its blocked line', quiet === 0 && unprompted === 0, said3.join(' | '));
    }

    // Chat Manager: Overlay: start by itself... - On or Off picked, set by
    // chatq-cli overlay-autostart; Off closes a running overlay too
    const ovAsk = su._askCli;
    const asRan = [], asSaid = [], asPicks = [];
    let asPick = 'on', asStop = 'closed', asWorks = true;
    su._askCli = async (folder, args) => {
        asRan.push(args.join(' ') + ' @ ' + folder);
        if (args[0] === 'overlay-autostart') return asWorks ? cliSays({ result: args[1] }) : lost('failed');
        return cliSays({ result: asStop });
    };
    stub.window.showQuickPick = async (items, o) => { asPicks.push(o && o.placeHolder); return items.find(i => i.value === asPick); };
    stub.window.showInformationMessage = async (m) => { asSaid.push(m); };
    stub.window.showWarningMessage = async (m) => { asSaid.push('warn:' + m); };
    const asRun = async (x) => {
        asRan.length = 0; asSaid.length = 0; asPicks.length = 0;
        asPick = x.pick === undefined ? 'on' : x.pick; asStop = x.stop || 'closed'; asWorks = x.works !== false;
        ext._overlayIo.platform = () => x.platform || 'win32';
        return ext._overlayAutoStart();
    };
    logged.length = 0;
    const as1 = await asRun({ pick: 'on' });
    check('autostart: On - chatq-cli overlay-autostart on, on the tool folder, nothing stopped, said, and logged',
        as1 === 'on' && asRan.length === 1 && asRan[0] === 'overlay-autostart on @ ' + ov &&
        asPicks[0] === ext._texts.autoStartAsk && asSaid.join() === ext._texts.autoStartOn && logged.includes('overlay autoStart: on'),
        as1 + ' ' + asRan.join(' / ') + ' | ' + asSaid.join(' | '));
    const as2 = await asRun({ pick: 'off' });
    const as2Ran = asRan.slice(), as2Said = asSaid.slice();
    const as3 = await asRun({ pick: 'off', stop: 'not yet' });
    const as3Said = asSaid.slice();
    const as4 = await asRun({ pick: 'off', stop: 'not running' });
    check('autostart: Off - set off, then overlay-stop closes a running overlay; what it did said',
        as2 === 'off, the overlay closed' && as2Ran.length === 2 && as2Ran[0] === 'overlay-autostart off @ ' + ov &&
        as2Ran[1] === 'overlay-stop @ ' + ov && as2Said.join() === ext._texts.autoStartOff('closed') &&
        as3 === 'off, the overlay not yet' && as3Said.join() === ext._texts.autoStartOff('not yet') &&
        as4 === 'off, the overlay not running' && asSaid.join() === ext._texts.autoStartOff('not running') &&
        /, and was closed\.$/.test(ext._texts.autoStartOff('closed')) && /by itself\.$/.test(ext._texts.autoStartOff('not running')),
        as2 + ' ' + as3 + ' ' + as4 + ' | ' + as2Ran.join(' / ') + ' | ' + as2Said.join(' | '));
    const asV = await asRun({ pick: 'vscode' });
    check('autostart: VS Code only - overlay-autostart vscode, nothing stopped, said',
        asV === 'vscode' && asRan.length === 1 && asRan[0] === 'overlay-autostart vscode @ ' + ov &&
        asSaid.join() === ext._texts.autoStartVsCode, asV + ' ' + asRan.join(' / ') + ' | ' + asSaid.join(' | '));
    const asV2 = await asRun({ pick: 'vscode', works: false });
    check('autostart: VS Code only, the program not taking it - failed, said', asV2 === 'vscode - failed: failed' &&
        asSaid.join() === 'warn:' + ext._texts.autoStartFailed, asV2 + ' ' + asSaid.join(' | '));
    const as5 = await asRun({ pick: 'off', works: false });
    check('autostart: the program not saying it took - failed, said, and no overlay-stop', as5 === 'off - failed: failed' && asRan.length === 1 &&
        asSaid.join() === 'warn:' + ext._texts.autoStartFailed, as5 + ' ' + asRan.join(' / ') + ' | ' + asSaid.join(' | '));
    const as6 = await asRun({ pick: null });
    const as6Ran = asRan.length, as6Said = asSaid.length;
    cfgVals['chatManager.folder'] = path.join(sbx, 'no-loader');
    const as7 = await asRun({ pick: 'off' });
    cfgVals['chatManager.folder'] = ov;
    const as7Picks = asPicks.length, as7Said = asSaid.join();
    const as8 = await asRun({ pick: 'off', platform: 'linux' });
    check('autostart: nothing picked does nothing; no loader in the tool folder - said, before any question; no panel to draw - said',
        as6 === 'nothing picked' && as6Ran === 0 && as6Said === 0 &&
        as7 === 'no loader in ' + path.join(sbx, 'no-loader') && as7Picks === 0 && asRan.length === 0 &&
        as7Said === 'warn:' + ext._texts.autoStartNoLoader(path.join(sbx, 'no-loader')) &&
        as8 === 'no panel' && asSaid.join() === ext._texts.autoStartNoPanel,
        as6 + ' / ' + as7 + ' / ' + as8 + ' ' + asSaid.join(' | '));
    const asPkg = (pkg.contributes.commands || []).find(c => c.command === 'chatManager.overlayAutoStart') || {};
    check('autostart: in the palette as Chat Manager: Overlay: start by itself...', asPkg.title === 'Overlay: start by itself...' && asPkg.category === 'Chat Manager',
        JSON.stringify(asPkg));

    // Chat Manager: Overlay: open - chatq-cli overlay-open; only a failure is
    // said, in the program's words
    let opAns = cliSays({ result: 'started' });
    su._askCli = async (folder, args) => { asRan.push(args.join(' ') + ' @ ' + folder); return opAns; };
    const opRun = async (ans, platform) => {
        asRan.length = 0; asSaid.length = 0; opAns = ans;
        ext._overlayIo.platform = () => platform || 'win32';
        return ext._overlayOpen();
    };
    const op1 = await opRun(cliSays({ result: 'started' }));
    const op1Ran = asRan.join(), op1Said = asSaid.length;
    const op2 = await opRun(cliSays({ result: 'shown' }));
    const op2Said = asSaid.length;
    check('overlay open: chatq-cli overlay-open on the tool folder; started or shown, and nothing said',
        op1 === 'started' && op1Ran === 'overlay-open @ ' + ov && op1Said === 0 && op2 === 'shown' && op2Said === 0,
        op1 + ' ' + op1Said + ' / ' + op2 + ' ' + op2Said + ' | ' + op1Ran);
    const op3 = await opRun(cliSays({ result: 'failed', why: 'the overlay did not start - data/logs/overlay.log may say why' }));
    const op3Said = asSaid.join();
    const op4 = await opRun(lost('timeout'));
    const op4Said = asSaid.join();
    const op4b = await opRun(lost('old'));
    const op4bSaid = asSaid.join();
    cfgVals['chatManager.folder'] = path.join(sbx, 'no-loader');
    const op5 = await opRun(cliSays({}));
    const op5Said = asSaid.join(), op5Ran = asRan.length;
    cfgVals['chatManager.folder'] = ov;
    const op6 = await opRun(cliSays({}), 'linux');
    check('overlay open: a start that failed is said in the program\'s words, one with none without, an older program as that; no loader and no panel are said, nothing run',
        op3 === 'failed' && op3Said === 'warn:' + ext._texts.overlayNotOpened('the overlay did not start - data/logs/overlay.log may say why.') &&
        op4 === 'failed - timeout' && op4Said === 'warn:' + ext._texts.overlayNotOpened('') &&
        op4b === 'failed - old' && /^warn:chatq-cli\.exe is older than this extension/.test(op4bSaid) &&
        op5 === 'no loader in ' + path.join(sbx, 'no-loader') && op5Ran === 0 && op5Said === 'warn:' + ext._texts.overlayNoLoader(path.join(sbx, 'no-loader')) &&
        op6 === 'no panel' && asRan.length === 0 && asSaid.join() === ext._texts.autoStartNoPanel,
        [op3, op3Said, op4, op4Said, op4b, op4bSaid, op5, op5Said, op6, asSaid.join()].join(' | '));
    const opPkg = (pkg.contributes.commands || []).find(c => c.command === 'chatManager.overlayOpen') || {};
    check('overlay open: in the palette as Chat Manager: Overlay: open', opPkg.title === 'Overlay: open' && opPkg.category === 'Chat Manager',
        JSON.stringify(opPkg));

    // Chat Manager: Phone alerts... - chatq-cli phone-setup, as chatnotify
    // -Setup opens the window; its result decides what is said. Windows only:
    // elsewhere it only says so.
    const phRan = [];
    let phSays = cliSays({ result: 'opening' });
    su._askCli = async (folder, args) => {
        phRan.push(args.join(' ') + ' @ ' + folder);
        if (phSays === 'throw') throw new Error('boom');
        return phSays;
    };
    const phRun = async (x) => {
        phRan.length = 0; asSaid.length = 0;
        phSays = x.says === undefined ? cliSays({ result: 'opening' }) : x.says;
        ext._overlayIo.platform = () => x.platform || 'win32';
        return ext._phoneAlerts();
    };
    logged.length = 0;
    const ph1 = await phRun({});
    check('phone alerts: chatq-cli phone-setup, once, on the tool folder; a window that came is the answer - nothing said, logged',
        ph1 === 'opening' && phRan.length === 1 && phRan[0] === 'phone-setup @ ' + ov &&
        asSaid.length === 0 && logged.includes('phone alerts: opening'),
        ph1 + ' ' + phRan.join(' / ') + ' | ' + asSaid.join(' | '));
    const ph2 = await phRun({ says: cliSays({ result: 'already' }) });
    const ph2Said = asSaid.join();
    const gone = 'phone setup did not open: chatq-overlay.exe is missing - chatnotify -? lists the same settings as switches';
    const ph3 = await phRun({ says: cliSays({ result: 'failed', why: gone }) });
    const ph3Said = asSaid.join();
    const ph4 = await phRun({ says: lost('timeout') });
    const ph4Said = asSaid.join();
    let ph5, phThrew = false;
    try { ph5 = await phRun({ says: 'throw' }); } catch (e) { phThrew = true; }
    const ph5Said = asSaid.join();
    check('phone alerts: already open - said; did not open (the missing-exe line among them) - said with the program\'s reason; no answer, or the ask failing - failed, said, never thrown',
        ph2 === 'already open' && /^The phone alerts window is already open/.test(ph2Said) &&
        ph3 === 'failed - ' + gone && ph3Said.startsWith('warn:The phone alerts window: ' + gone + '.') &&
        ph4 === 'failed - timeout' && /^warn:.*did not open\./.test(ph4Said) &&
        /^failed - boom$/.test(ph5) && !phThrew && /^warn:/.test(ph5Said),
        [ph2, ph3, ph4, ph5].join(' / ') + ' | ' + [ph2Said, ph3Said, ph4Said, ph5Said].join(' | '));
    const ph6 = await phRun({ platform: 'darwin' });
    const ph6Ran = phRan.length, ph6Said = asSaid.join();
    const ph7 = await phRun({ platform: 'linux' });
    const ph7Ran = phRan.length;
    cfgVals['chatManager.folder'] = path.join(sbx, 'no-loader');
    const ph8 = await phRun({});
    cfgVals['chatManager.folder'] = ov;
    check('phone alerts: off Windows nothing run, only that the window is Windows-only and the terminal command; no loader - said, nothing run',
        ph6 === 'Windows only' && ph7 === 'Windows only' && ph6Ran === 0 && ph7Ran === 0 && /Windows-only.*chatnotify -Setup/.test(ph6Said) &&
        !/^warn:/.test(ph6Said) && ph8 === 'no loader in ' + path.join(sbx, 'no-loader') && phRan.length === 0 &&
        /^warn:.*not in .*Install terminal commands/.test(asSaid.join()),
        ph6 + ' / ' + ph7 + ' / ' + ph8 + ' | ' + ph6Said + ' | ' + asSaid.join());
    const phCmds = pkg.contributes.commands || [];
    // found by its id: commands added after it (0.9.0's auto-continue) come later
    const phPkg = phCmds.filter(c => c.command === 'chatManager.phoneAlerts')[0] || {};
    check('phone alerts: in the palette as Chat Manager: Phone alerts...',
        phPkg.command === 'chatManager.phoneAlerts' && phPkg.title === 'Phone alerts...' && phPkg.category === 'Chat Manager', JSON.stringify(phPkg));

    // Chat Manager: Auto-continue cut-off chats... (0.9.0) - chatq-cli
    // auto-continue on|ask|off; the value it answers with says whether it took
    const acRan = [];
    let acWorks = true;
    su._askCli = async (folder, args, o) => {
        acRan.push(args.join(' ') + ' @ ' + folder);
        if (acWorks === 'throw') throw new Error('boom');
        if (o.platform === 'linux') return lost('none', { exe: '' });
        return acWorks ? cliSays({ result: args[1] }) : lost('failed');
    };
    const acRun = async (x) => {
        acRan.length = 0; asSaid.length = 0; asPicks.length = 0;
        asPick = x.pick === undefined ? 'on' : x.pick; acWorks = x.works === undefined ? true : x.works;
        ext._overlayIo.platform = () => x.platform || 'win32';
        return ext._autoContinue();
    };
    logged.length = 0;
    const ac1 = await acRun({ pick: 'on' });
    const ac1Ran = acRan.slice(), ac1Said = asSaid.join(), ac1Pick = asPicks[0];
    const ac2 = await acRun({ pick: 'off', platform: 'darwin' });
    const ac2Ran = acRan.slice(), ac2Said = asSaid.join();
    const ac2a = await acRun({ pick: 'ask' });
    const ac2aRan = acRan.slice(), ac2aSaid = asSaid.join();
    check('auto-continue: Continue, Ask and Leave run chatq-cli auto-continue on|ask|off on the tool folder; the value answered checked; said and logged',
        ac1 === 'on' && ac1Ran.length === 1 && ac1Ran[0] === 'auto-continue on @ ' + ov && ac1Pick === ext._autoTexts.ask &&
        ac1Said === 'Chats the usage limit cuts off are now continued by chatq, a minute after the reset.' && logged.includes('auto-continue: on') &&
        ac2 === 'off' && ac2Ran[0] === 'auto-continue off @ ' + ov && ac2Said === 'chatq no longer continues chats the limit cuts off.' &&
        ac2a === 'ask' && ac2aRan[0] === 'auto-continue ask @ ' + ov && ac2aSaid === ext._autoTexts.asks,
        [ac1, ac2, ac2a].join(' / ') + ' | ' + ac1Ran.join(' / ') + ' | ' + ac1Said + ' | ' + ac2Said + ' | ' + ac2aSaid);
    const ac2b = await acRun({ pick: 'on', platform: 'linux' });
    const ac2bSaid = asSaid.join();
    check('auto-continue: on Linux - Windows and Mac only for now', ac2b === 'on - failed: none' && ac2bSaid === 'warn:' + ext._autoTexts.noPanel, ac2b + ' | ' + ac2bSaid);
    const ac3 = await acRun({ pick: 'off', works: false });
    const ac3Said = asSaid.join();
    let ac4, acThrew = false;
    try { ac4 = await acRun({ pick: 'on', works: 'throw' }); } catch (e) { acThrew = true; }
    const ac4Said = asSaid.join();
    const ac5 = await acRun({ pick: null });
    const ac5Ran = acRan.length;
    check('auto-continue: the program not saying it took, or the ask failing - failed and said, never thrown; nothing picked does nothing',
        ac3 === 'off - failed: failed' && ac3Said === 'warn:Auto-continue could not be set. Chat Manager: Show log has the details.' &&
        /^failed - boom$/.test(ac4) && !acThrew && ac4Said === ac3Said && ac5 === 'nothing picked' && ac5Ran === 0,
        [ac3, ac4, ac5].join(' / ') + ' | ' + ac3Said + ' | ' + ac4Said);
    const acPkg = phCmds.find(c => c.command === 'chatManager.autoContinue') || {};
    check('auto-continue: in the palette as Chat Manager: Auto-continue cut-off chats...', acPkg.title === 'Auto-continue cut-off chats...' && acPkg.category === 'Chat Manager',
        JSON.stringify(acPkg));
    // the offer after a run auto-continue made: its own words, Show it or a reload
    const acReq = { kind: 'ran', title: 'Parser rewrite', sessionId: '11111111-1111-4111-8111-111111111111', oldProcess: 'live', auto: true };
    const acFresh = ext._message(acReq, true), acReload = ext._message(acReq, false), acPlain = ext._message(Object.assign({}, acReq, { auto: false }), true);
    check('message(): a run auto-continue made is worded as one - Show it, or Reload where it cannot be shown; others as before',
        acFresh === 'chatq continued "Parser rewrite" after the usage limit reset, and this window still has it open. Show it?' &&
        acReload === 'chatq continued "Parser rewrite" after the usage limit reset, and this window still has it open. Reload to show it?' &&
        acPlain === 'A queued prompt ran in "Parser rewrite", which this window still has open. Show it?', acFresh + ' | ' + acReload + ' | ' + acPlain);
    su._askCli = ovAsk;
    delete cfgVals['chatManager.folder'];
    // the activations below start it through the same stand-ins: never a
    // real program from a test
    ext._overlayIo.platform = () => 'win32';
    ext._overlayIo.readFile = realIo.readFile;
    ext._overlayIo.lockHeld = () => false;
    ovRan.length = 0;

    // runs of the setup, one at a time per window, a palette one after a
    // start's rather than dropped
    const realSetUp = su.setUp;
    const runs = [];
    su.setUp = async (o) => { runs.push(o.force ? 'force' : 'start'); await new Promise(r => setTimeout(r, 15)); return 'none'; };
    const ctxR = { extensionPath: sbx };
    const pr1 = ext._runSetup(ctxR, false);
    const pr2 = ext._runSetup(ctxR, false);
    const pr3 = ext._runSetup(ctxR, true);
    await Promise.all([pr1, pr2, pr3]);
    su.setUp = realSetUp;
    check('setup runs one at a time; a second start joins the first, the palette\'s runs after it', runs.join() === 'start,force', runs.join());

    // activation: the old extension left to handle requests where it watches
    // the same file, and one window offering it away
    const watched = [];
    const realWatch = fs.watchFile;
    fs.watchFile = (f) => { watched.push(f); };
    const registered = [], serialized = [];
    stub.commands.registerCommand = (id) => { registered.push(id); return { dispose() { } }; };
    stub.window.registerWebviewPanelSerializer = (type) => { serialized.push(type); return { dispose() { } }; };
    const acts = [];
    stub.commands.executeCommand = async (c, a) => { acts.push(c + (a ? ':' + a : '')); };
    const asks = [];
    stub.window.showWarningMessage = async (m, ...b) => { asks.push(m); return b[0]; };
    stub.window.showInformationMessage = async (m, ...b) => { asks.push(m); return undefined; };
    // this extension under its ID before 0.11.20 installed beside it: that
    // one does everything and this one nothing - no command, which VS Code
    // refuses twice, no watch, no setup - but offer it away, in one window,
    // under a lock of its own
    const renamedTool = path.join(sbx, 'tool-renamed');
    const renamedLock = path.join(renamedTool, 'data', 'old-id.lock');
    cfgVals['chatManager.folder'] = renamedTool;
    renamedHere = true;
    const renamedRuns = [];
    su.setUp = async () => { renamedRuns.push('setup'); return 'none'; };
    logged.length = 0;
    const ctxN = { subscriptions: [], extensionPath: path.join(sbx, 'no-payload'), globalState: context.globalState };
    ext.activate(ctxN);
    {
        // activate hands context.extensionPath to Show it's exe lookup; with no context it is ''
        const cpM = require('child_process'), skM = require('../extension/skins');
        const execW = cpM.execFile, exeW = skM._exeFor, platW = Object.getOwnPropertyDescriptor(process, 'platform');
        const asked = [];
        skM._exeFor = (p) => { asked.push(p); return null; };
        // as after an earlier Show it of this window: its no-program sentence is not this check's
        su._firstSaid('missing', 'win32');
        cpM.execFile = (e, a2, o2, cb) => setImmediate(() => cb(null, ''));
        Object.defineProperty(process, 'platform', { value: 'win32', configurable: true });
        try {
            await realGet({ sessionId: SID, cwd: 'D:\\w' }, 'C:\\t\\data\\x', { judgeOnly: true });
            let noCtx = 'threw'; try { ext.activate(undefined); await realGet({ sessionId: SID, cwd: 'D:\\w' }, 'C:\\t\\data\\x', { judgeOnly: true }); noCtx = asked[1]; } catch (e) { }
            check('activate stores context.extensionPath for the exe lookup, and "" with no context', asked[0] === ctxN.extensionPath && noCtx === '', JSON.stringify(asked));
        } finally {
            cpM.execFile = execW; skM._exeFor = exeW; Object.defineProperty(process, 'platform', platW);
            ext._setExtensionPath('');
        }
    }
    await settle();
    await settle();
    check('the old ID installed beside it: nothing of this one runs - no command, watch, serializer, setup or subscription - and the old one offered away by its ID',
        watched.length === 0 && registered.length === 0 && serialized.length === 0 && renamedRuns.length === 0 && ctxN.subscriptions.length === 0 &&
        asks[0] === ext._texts.renamedThere && acts.join() === 'workbench.extensions.uninstallExtension:redaechan.charlie-and-the-chat-factory' &&
        asks[1] === ext._texts.oldGone && fs.existsSync(renamedLock) &&
        logged.includes('redaechan.charlie-and-the-chat-factory is installed: everything is left to it'),
        [watched.length, registered.join(), serialized.join(), renamedRuns.join(), ctxN.subscriptions.length, acts.join(), asks.join(' | ')].join(' / '));
    const noteFile = path.join(sbx, 'no-payload', 'data', 'uninstall.json');
    check('the old ID installed: the note for uninstall.js is not written either - nothing of this one runs', !fs.existsSync(noteFile), noteFile);
    // uninstalled, Reload clicked: the old ID's code still runs in this host,
    // on this pid's data/reload-pending and reload-answer files, so the guard
    // asks by the VS Code notice alone - never askReload, the overlay's way
    const realAskReload = ext._askReload;
    const overlayAsked = [];
    ext._askReload = async (...a) => { overlayAsked.push(a[1]); return undefined; };
    stub.window.showInformationMessage = async (m, ...b) => { asks.push(m); return b[0]; };
    safe._hostWork = async () => ({ hostPid: process.pid, known: true, chats: [{ sessionId: 'abcdef12-3456-4789-8abc-def123456789', pids: [7], file: null, why: 'turn', written: false }] });
    for (const plainBusy of [true, false]) {
        if (!plainBusy) safe._hostWork = noWork;
        fs.rmSync(renamedLock, { force: true });
        asks.length = 0; acts.length = 0; overlayAsked.length = 0;
        const pendingBefore = ext._pendingAsks.size;
        const plainGone = await ext._askToRemoveOld(true);
        await settle();
        await settle();
        check('the old ID uninstalled, Reload - ' + (plainBusy ? 'a chat working here: asked by the notice alone, Reload anyway reloads' : 'nothing working: reloaded at once') +
            '; nothing put on the overlay, whose files the old ID\'s code still holds',
            plainGone === 'removed' && overlayAsked.length === 0 && ext._pendingAsks.size === pendingBefore &&
            asks[0] === ext._texts.renamedThere && asks[1] === ext._texts.oldGone &&
            (plainBusy ? asks.length === 3 && /^Reloading this window now would stop the chat working here: a chat \(abcdef12\)/.test(asks[2]) : asks.length === 2) &&
            acts.join() === 'workbench.extensions.uninstallExtension:redaechan.charlie-and-the-chat-factory,workbench.action.reloadWindow',
            plainGone + ' | ' + overlayAsked.join(' | ') + ' | ' + acts.join() + ' | ' + asks.join(' | '));
    }
    ext._askReload = realAskReload;
    stub.window.showInformationMessage = async (m, ...b) => { asks.push(m); return undefined; };
    asks.length = 0; acts.length = 0;
    check('the old ID: another window within 10 minutes does not ask again', (await ext._askToRemoveOld(true)) === 'elsewhere' && asks.length === 0 && acts.length === 0);
    stub.window.showWarningMessage = async (m, ...b) => { asks.push(m); return 'Not now'; };
    const reloadAsked = await ext._askToRemoveOld();
    check('the old ID\'s lock holds back only its own question: the reload extension\'s is still asked',
        reloadAsked === 'kept' && asks.join() === ext._texts.oldThere && acts.length === 0, reloadAsked + ' | ' + asks.join(' | '));
    fs.rmSync(path.join(renamedTool, 'data', 'old-extension.lock'), { force: true });
    fs.rmSync(renamedLock, { force: true });
    asks.length = 0;
    const renamedKept = await ext._askToRemoveOld(true);
    check('the old ID, Not now: left installed, nothing uninstalled', renamedKept === 'kept' && asks.join() === ext._texts.renamedThere && acts.length === 0,
        renamedKept + ' | ' + acts.join());
    fs.rmSync(renamedLock, { force: true });
    asks.length = 0;
    stub.window.showWarningMessage = async (m, ...b) => { asks.push(m); return b[0]; };
    stub.commands.executeCommand = async (c, a) => { acts.push(c + (a ? ':' + a : '')); throw new Error('no'); };
    const renamedFailed = await ext._askToRemoveOld(true);
    check('the old ID, its uninstall refused: said, naming the ID to uninstall in the Extensions view',
        renamedFailed === 'failed' && asks[1] === ext._texts.renamedStuck && /redaechan\.charlie-and-the-chat-factory/.test(ext._texts.renamedStuck) &&
        logged.some(l => /^uninstalling redaechan\.charlie-and-the-chat-factory failed: no$/.test(l)), renamedFailed + ' | ' + asks.join(' | '));
    stub.commands.executeCommand = async (c, a) => { acts.push(c + (a ? ':' + a : '')); };
    renamedHere = false;
    su.setUp = realSetUp;
    delete cfgVals['chatManager.folder'];
    asks.length = 0; acts.length = 0;
    cfgVals['chatManagerReload.signalFile'] = path.join(tool, 'data', 'reload-request');
    oldHere = true;
    const ctxA = { subscriptions: [], extensionPath: path.join(sbx, 'no-payload'), globalState: context.globalState };
    ext.activate(ctxA);
    await settle();
    // the overlay waits on the setup's run, which takes a moment of its own
    for (let i = 0; i < 100 && !ovRan.length; i++) await tick();
    const ovFirst = ovRan.slice();
    check('the old extension installed on the same file: none of it watched here, and the old one offered away',
        watched.length === 0 && asks[0] === ext._texts.oldThere && acts.includes('workbench.extensions.uninstallExtension:phal40lax78.chat-manager-reload') &&
        asks[1] === ext._texts.oldGone, acts.join() + ' | ' + asks.join(' | '));
    asks.length = 0;
    check('another window within 10 minutes does not ask again', (await ext._askToRemoveOld()) === 'elsewhere' && asks.length === 0);
    cfgVals['chatManager.folder'] = path.join(sbx, 'tool2');
    ext.activate(ctxA);
    await settle();
    check('the old one on another file than chatManager.folder\'s: this one handles its own - run-state and the overlay\'s reload answers too', !ext._oldWatchesMine() && watched.length === 5 &&
        watched[0] === path.join(sbx, 'tool2', 'data', 'reload-request') && watched[2] === ext._closeRequestFile() && watched[3] === path.join(sbx, 'tool2', 'data', 'run-state') &&
        watched[4] === ext._answerFile(), watched.join());
    watched.length = 0;
    delete cfgVals['chatManager.folder'];
    oldHere = false;
    ext.activate(ctxA);
    await settle();
    check('without it, both request files are watched, in the tool folder, data/run-state beside them, and the overlay\'s answer to a reload', watched.length === 5 &&
        watched[0] === path.join(tool, 'data', 'reload-request') && watched[1] === path.join(tool, 'data', 'open-request') &&
        watched[2] === ext._closeRequestFile() && watched[3] === path.join(tool, 'data', 'run-state') && watched[4] === ext._answerFile(), watched.join());
    check('and the palette has every command - the autostart switch and Uninstall everything among them',
        ['chatManager.installTerminal', 'chatManager.showLog', 'chatManager.openChat', 'chatManager.overlayOpen', 'chatManager.overlayAutoStart', 'chatManager.phoneAlerts', 'chatManager.uninstallAll'].every(c => registered.includes(c)),
        registered.join());
    check('activation writes the tool folder to data/uninstall.json in the extension\'s own folder, for uninstall.js',
        JSON.stringify(su.readJson(noteFile)) === JSON.stringify({ folder: ext._toolFolder() }), JSON.stringify(su.readJson(noteFile)) + ' / ' + ext._toolFolder());
    check('and auto-continue\'s, 0.9.0', registered.includes('chatManager.autoContinue'), registered.join());
    check('and Watch the running queued prompt, and the watch panel\'s serializer, so a reload brings one back',
        registered.includes('chatManager.watchRun') && serialized.includes('chatManager.watch'), registered.join() + ' / ' + serialized.join());
    check('and Show the queue, the queue item\'s click - registered, and in the palette',
        registered.includes('chatManager.showQueue') && cmds.includes('chatManager.showQueue'), registered.join());
    const skinCmds = [['chatManager.skinImport', 'Skin pack: import a .zip...'], ['chatManager.skinExport', 'Skin pack: export as a .zip...']];
    check('skins: both commands registered and in package.json - Chat Manager\'s category, their titles, no menus entry to hide them',
        skinCmds.every(([id, title]) => registered.includes(id) && cmds.includes(id) &&
            ((pkg.contributes || {}).commands || []).some(c => c.command === id && c.title === title && c.category === 'Chat Manager')) &&
        !(pkg.contributes || {}).menus, registered.join());
    const maintCmds = [['chatManager.maintenance', 'Maintenance'], ['chatManager.exportSetup', 'Export setup'], ['chatManager.importSetup', 'Import setup'], ['chatManager.checkSetup', 'Check setup'], ['chatManager.setupView', 'Setup view'],
        ['chatManager.backupHistory', 'Back up chat history now'], ['chatManager.chatHistory', 'Chat history'], ['chatManager.tokenSaver', 'Token saver']];
    check('maintenance: the three step-2, the step-4, the step-5, the two step-3 and the step-6 palette commands registered and in package.json - Chat Manager\'s category, their titles, no menus entry; the skin commands unchanged',
        maintCmds.every(([id, title]) => registered.includes(id) && cmds.includes(id) &&
            ((pkg.contributes || {}).commands || []).some(c => c.command === id && c.title === title && c.category === 'Chat Manager')) &&
        skinCmds.every(([id]) => registered.includes(id)) && !(pkg.contributes || {}).menus, registered.join());
    await settle();
    check('activation, the loader in place: the overlay started once, from the tool folder\'s loader - however often it runs',
        ovFirst.join() === 'overlay-auto @ ' + tool && ovRan.length === 1, ovFirst.join() + ' / ' + ovRan.join());

    // a setup that never settles - its profile question left unanswered -
    // holds up no overlay whose loader is in place
    // - onReady called as the real setUp calls it where the loader is in
    // place and nothing is to be copied: before its first await
    let setupDone = null;
    su.setUp = (o) => { o.onReady(); return new Promise(r => { setupDone = r; }); };
    ovRan.length = 0;
    ext.activate({ subscriptions: [], extensionPath: sbx, globalState: context.globalState });
    for (let i = 0; i < 50 && !ovRan.length; i++) await tick();
    const ovWhileAsking = ovRan.slice();
    const askingStill = !!setupDone;
    if (setupDone) setupDone('none');
    await settle();
    check('activation, the loader in place and the setup waiting on its question: the overlay started at once, and only once',
        askingStill && ovWhileAsking.join() === 'overlay-auto @ ' + tool && ovRan.length === 1,
        askingStill + ' ' + ovWhileAsking.join() + ' / ' + ovRan.join());
    // a first install: no loader until the setup's copy puts it there, and
    // then the profile question, which nobody answers
    const first = path.join(sbx, 'first');
    fs.mkdirSync(first, { recursive: true });
    cfgVals['chatManager.folder'] = first;
    const firstOrder = [];
    let firstGo = null;
    su.setUp = async (o) => {
        firstOrder.push('setup');
        await tick();
        fs.writeFileSync(path.join(o.folder, su.LOADER), "$script:ChatVersion = '0.7.1'\r\n");
        firstOrder.push('copied');
        o.onReady();
        await new Promise(r => { firstGo = r; });
        return 'install';
    };
    const ranAsk = su._askCli;
    su._askCli = async (...a) => { firstOrder.push('overlay'); return ranAsk(...a); };
    ovRan.length = 0;
    ext.activate({ subscriptions: [], extensionPath: sbx, globalState: context.globalState });
    for (let i = 0; i < 50 && !ovRan.length; i++) await tick();
    await settle();
    const firstAsking = !!firstGo;
    const firstRan = ovRan.join();
    if (firstGo) firstGo();
    await settle();
    su._askCli = ranAsk;
    su.setUp = realSetUp;
    delete cfgVals['chatManager.folder'];
    // the colour theme's first look comes before a first install has made the
    // tool folder: the setup's ready looks again
    const themeLate = path.join(sbx, 'theme-late');
    fs.rmSync(themeLate, { recursive: true, force: true });
    cfgVals['chatManager.folder'] = themeLate;
    const themeWas = { settle: ext._timing.themeSettle, focused: stub.window.state.focused };
    ext._timing.themeSettle = 5;
    stub.window.state.focused = true;
    stub.window.activeColorTheme = { kind: 2 };
    su.setUp = async (o) => { await new Promise(r => setTimeout(r, 40)); fs.mkdirSync(o.folder, { recursive: true }); o.onReady(); return 'none'; };
    ext.activate({ subscriptions: [], extensionPath: sbx, globalState: context.globalState });
    const lateFile = path.join(themeLate, 'data', 'vscode-theme.json');
    for (let i = 0; i < 100 && !fs.existsSync(lateFile); i++) await new Promise(r => setTimeout(r, 5));
    check('theme: a first install, its tool folder made after the first look - written once the setup is ready',
        fs.existsSync(lateFile), lateFile);
    ext._stopTheme();
    await settle();
    su.setUp = realSetUp;
    ext._timing.themeSettle = themeWas.settle;
    stub.window.state.focused = themeWas.focused;
    delete stub.window.activeColorTheme;
    delete cfgVals['chatManager.folder'];
    check('activation on a first install: the overlay started once the setup put the loader there, from it, once - with the profile question still unanswered',
        firstAsking && firstOrder.join() === 'setup,copied,overlay' && firstRan === 'overlay-auto @ ' + first &&
        ovRan.length === 1, firstAsking + ' ' + firstOrder.join() + ' / ' + ovRan.join());
    // the real setUp from here, each run's promise kept to be waited on, and
    // the version of the loader the overlay was started from, as it was then
    const setupRuns = [];
    su.setUp = (o) => { const p = realSetUp(o); setupRuns.push(p); return p; };
    su._inGitCheckout = (f) => realGit(f, sbx);
    su._profileStep = async () => { };
    const startedFrom = [];
    su._askCli = async (folder, args, o) => { startedFrom.push(su._readVersion(fs.readFileSync(path.join(folder, su.LOADER), 'latin1'))); return ranAsk(folder, args, o); };
    const activateOn = async (folder) => {
        cfgVals['chatManager.folder'] = folder;
        setupRuns.length = 0; startedFrom.length = 0; ovRan.length = 0;
        ext.activate({ subscriptions: [], extensionPath: ext71, globalState: context.globalState });
        for (let i = 0; i < 50 && !setupRuns.length; i++) await tick();
        const r = await setupRuns[0];
        await settle();
        return r;
    };
    // an update: 0.6.0 in place, and this window's setup copying 0.7.1 over it
    const upd = path.join(sbx, 'upd');
    fs.mkdirSync(path.join(upd, 'data'), { recursive: true });
    fs.writeFileSync(path.join(upd, su.LOADER), "$script:ChatVersion = '0.6.0'\r\n");
    const updR = await activateOn(upd);
    check('activation during an update: the overlay not started from the old loader, only once the copy was whole - from the new one, once',
        updR === 'update' && startedFrom.join() === '0.7.1' && ovRan.join() === 'overlay-auto @ ' + upd,
        updR + ' ' + startedFrom.join() + ' / ' + ovRan.join());
    // another window holds the install lock: it may be copying right now
    const els = path.join(sbx, 'els');
    fs.mkdirSync(path.join(els, 'data'), { recursive: true });
    fs.writeFileSync(path.join(els, su.LOADER), "$script:ChatVersion = '0.6.0'\r\n");
    fs.writeFileSync(path.join(els, 'data', 'install.lock'), '1');
    const elsR = await activateOn(els);
    check('activation while another window copies an update (elsewhere): the overlay not started at all - that window starts it',
        elsR === 'elsewhere' && ovRan.length === 0 && startedFrom.length === 0, elsR + ' ' + ovRan.join());
    su._askCli = ranAsk;
    su._inGitCheckout = realGit;
    su._profileStep = realStep;
    // a run with an onReady that joins a setup already going - the palette's
    // - is called once that one's loader is ready, or at once where it was
    let joinGo = null;
    su.setUp = async (o) => { await tick(); o.onReady(); await new Promise(r => { joinGo = r; }); return 'none'; };
    const ctxJ = { extensionPath: sbx };
    const joined = [];
    const j1 = ext._runSetup(ctxJ, true);
    ext._runSetup(ctxJ, false, () => joined.push('waited'));
    const joinedEarly = joined.length;
    for (let i = 0; i < 50 && !joinGo; i++) await tick();
    ext._runSetup(ctxJ, false, () => joined.push('at once'));
    const joinedReady = joined.join();
    if (joinGo) joinGo();
    await j1;
    su.setUp = realSetUp;
    delete cfgVals['chatManager.folder'];
    check('setup: an onReady joining a run already going is called once that run\'s loader is ready - at once where it was ready already',
        joinedEarly === 0 && joinedReady === 'waited,at once', joinedEarly + ' ' + joinedReady);
    Object.assign(ext._overlayIo, realIo);
    su._hosts = real.hosts;
    su._runPs = real.runPs;
    su._askCli = realAsk;
    fs.watchFile = realWatch;
    delete cfgVals['chatManagerReload.signalFile'];

    // Chat Manager: Uninstall everything... - chatuninstall -All through the
    // loader, then the extension itself, only once the folder is gone.
    // PowerShell and VS Code stood in for; every stand-in is put back, and the
    // window's flag forgotten, as the checks after this one activate again.
    {
        const ua = { hosts: su._hosts, runPs: su._runPs, git: su._inGitCheckout, setUp: su.setUp, warn: stub.window.showWarningMessage,
            info: stub.window.showInformationMessage, exec: stub.commands.executeCommand, bar: stub.window.setStatusBarMessage };
        const uaTexts = ext._uninstallTexts;
        const uaCtx = { subscriptions: [], extensionPath: sbx };
        const refusal = '  1 archived chat is in data/archive/ - the only copy there is\r\n  chatrestore brings them back; chatuninstall -All -Force deletes them with the rest\r\n';
        const uaPS = [], uaWarn = [], uaInfo = [], uaActs = [], uaBars = [];
        let uaSays = refusal, uaMode = 'delete', uaPick = uaTexts.go, uaReload = 'Reload', uaThrows = false, uaHold = null, uaSetupHold = null, uaSetups = 0, uaDisposed = 0;
        const mkTool = (loader) => {
            fs.rmSync(unTool, { recursive: true, force: true });
            fs.mkdirSync(path.join(unTool, 'data'), { recursive: true });
            if (loader !== false) fs.writeFileSync(unLoader, "$script:ChatVersion = '0.7.0'\r\n");
        };
        const reset = () => { uaPS.length = 0; uaWarn.length = 0; uaInfo.length = 0; uaActs.length = 0; uaBars.length = 0; uaSetups = 0; uaDisposed = 0; ext._forgetUninstalling(); };
        const acted = (c) => uaActs.some(a => a.startsWith(c));
        try {
            su._hosts = () => ['PS', 'PWSH'];
            su._inGitCheckout = () => false;
            su.setUp = async () => { uaSetups++; if (uaSetupHold) await uaSetupHold; return 'none'; };
            su._runPs = async (exe, loader, cmd) => {
                uaPS.push(exe + ':' + cmd + ':' + loader);
                if (uaHold) await uaHold;
                if (/-Preflight/.test(cmd)) return { ok: true, stdout: uaMode === 'delete' ? 'preflight ok\r\n' : uaSays };
                if (!/-All/.test(cmd)) return { ok: true, stdout: '' };
                if (uaMode === 'delete') { fs.rmSync(unTool, { recursive: true, force: true }); return { ok: true, stdout: '  deleted  ' + unTool + '\r\n' }; }
                return { ok: true, stdout: uaSays };
            };
            stub.window.showWarningMessage = async (m, o, ...b) => { uaWarn.push({ m, o }); return o && o.modal && b.includes(uaTexts.go) ? uaPick : undefined; };
            stub.window.showInformationMessage = async (m) => { uaInfo.push(m); return uaReload; };
            stub.window.setStatusBarMessage = (m) => { uaBars.push(m); return { dispose() { uaDisposed++; } }; };
            stub.commands.executeCommand = async (c, a) => {
                uaActs.push(c + (a ? ':' + a : ''));
                if (uaThrows && c === 'workbench.extensions.uninstallExtension') throw new Error('refused');
            };
            cfgVals['chatManager.folder'] = unTool;
            const selfStop = 'workbench.extensions.uninstallExtension:' + selfId;
            const allCmd = (exe, all, pre) => exe + ':chatuninstall ' + (all ? '-All ' : '') + '-ByExtension ' + (pre ? '-Preflight ' : '') + '*>&1 | Out-String -Width 200:' + unLoader;

            // cancelled at the modal: nothing touched
            reset(); mkTool(); uaPick = undefined;
            logged.length = 0;
            const ua1 = await ext._uninstallAll(uaCtx);
            check('uninstall everything: the modal ask names the tool folder and what goes; Cancel runs nothing and uninstalls nothing, and the window carries on',
                ua1 === 'cancelled' && uaWarn.length === 1 && uaWarn[0].o.modal === true && uaWarn[0].m === uaTexts.ask(unTool) && uaWarn[0].m.includes(unTool) &&
                uaPS.length === 0 && !acted('workbench.extensions.uninstallExtension') && !ext._uninstalling() && logged.includes('uninstall everything: cancelled'),
                ua1 + ' | ' + JSON.stringify(uaWarn) + ' | ' + uaPS.join());

            // confirmed, the folder deleted: the other host's profile line, then -All; then the extension itself
            reset(); mkTool(); uaPick = uaTexts.go; uaReload = 'Reload'; uaMode = 'delete';
            logged.length = 0;
            const ua2 = await ext._uninstallAll(uaCtx);
            const ua2Setup = await ext._runSetup(uaCtx, true);
            const ua2Setups = uaSetups, ua2Ran = uaPS.length;
            const ua2Over = await ext._startOverlay({});
            check('uninstall everything: the first PowerShell\'s -Preflight, -ByExtension in the other, then -All -ByExtension in the first; the folder gone, the extension uninstalls itself, offering Reload - which reloads',
                ua2 === 'removed' && uaPS.join(' || ') === [allCmd('PS', true, true), allCmd('PWSH', false), allCmd('PS', true)].join(' || ') && uaActs.join() === selfStop + ',workbench.action.reloadWindow' &&
                uaInfo.join() === uaTexts.done && uaBars.join() === uaTexts.running && uaDisposed === 1 && logged.includes('uninstall everything: removed') && !fs.existsSync(unTool),
                ua2 + ' | ' + uaPS.join(' || ') + ' | ' + uaActs.join() + ' | ' + uaInfo.join());
            check('uninstall everything: once it ran, this window runs no setup and starts no overlay - the scripts are not put back - until it reloads',
                ext._uninstalling() && ua2Setup === 'none' && ua2Setups === 0 && ua2Over === 'uninstalling' && uaPS.length === ua2Ran && ext._tabsIo.off === true,
                ext._uninstalling() + ' ' + ua2Setup + ' ' + ua2Setups + ' ' + ua2Over + ' ' + (uaPS.length - ua2Ran));
            ext._forgetUninstalling();

            // chatuninstall refused: its words shown, the extension kept, the window working again
            reset(); mkTool(); uaMode = 'refuse'; uaReload = undefined;
            logged.length = 0;
            const ua3 = await ext._uninstallAll(uaCtx);
            const ua3Warn = uaWarn[uaWarn.length - 1];
            const ua3Flag = ext._uninstalling();
            await ext._runSetup(uaCtx, true);
            check('uninstall everything: chatuninstall left the folder - stopped, its own lines as the modal\'s detail, the extension not uninstalled, and setup runs again; only the -Preflight ran, so no other PowerShell lost its profile line',
                ua3 === 'stopped - ' + unTool + ' is still there' && uaPS.join(' || ') === allCmd('PS', true, true) && uaWarn.length === 2 && ua3Warn.m === uaTexts.stopped(unTool) && ua3Warn.o.modal === true &&
                ua3Warn.o.detail === refusal.split(/\r?\n/).map(l => l.trim()).filter(Boolean).join('\n') && !acted('workbench.extensions.uninstallExtension') &&
                uaInfo.length === 0 && !ua3Flag && uaSetups === 1 && logged.includes('uninstall everything: stopped - ' + unTool + ' is still there'),
                ua3 + ' | ' + JSON.stringify(ua3Warn) + ' | ' + uaActs.join() + ' | ' + ua3Flag + ' ' + uaSetups);
            // refused with nothing said
            reset(); mkTool(); uaSays = '';
            await ext._uninstallAll(uaCtx);
            uaSays = refusal;
            check('uninstall everything: a refusal that said nothing points at the log', uaWarn[uaWarn.length - 1].o.detail === uaTexts.saidNothing, JSON.stringify(uaWarn[uaWarn.length - 1]));

            // the folder never there: only the extension
            reset(); fs.rmSync(unTool, { recursive: true, force: true }); uaMode = 'delete';
            const ua4 = await ext._uninstallAll(uaCtx);
            check('uninstall everything: no tool folder - asked as such, no PowerShell, the extension uninstalled',
                ua4 === 'removed' && uaWarn.length === 1 && uaWarn[0].m === uaTexts.askNoFolder(unTool) && uaWarn[0].o.modal === true && uaPS.length === 0 && uaActs.includes(selfStop),
                ua4 + ' | ' + JSON.stringify(uaWarn) + ' | ' + uaActs.join());

            // nothing to run: said before any question, nothing run
            reset(); mkTool(false);
            const ua5 = await ext._uninstallAll(uaCtx);
            const ua5Warn = uaWarn.slice();
            reset(); mkTool();
            su._inGitCheckout = () => true;
            const ua6 = await ext._uninstallAll(uaCtx);
            const ua6Warn = uaWarn.slice(), ua6Ran = uaPS.length;
            su._inGitCheckout = () => false;
            reset(); mkTool();
            su._hosts = () => [];
            const ua7 = await ext._uninstallAll(uaCtx);
            const ua7Warn = uaWarn.slice(), ua7Ran = uaPS.length;
            su._hosts = () => ['PS', 'PWSH'];
            check('uninstall everything: a folder with no loader, a git checkout, no PowerShell - each said at once, no question asked, nothing run, nothing uninstalled',
                ua5 === 'no loader in ' + unTool && ua5Warn.length === 1 && ua5Warn[0].m === uaTexts.noLoader(unTool) && ua5Warn[0].o === undefined &&
                ua6 === 'git checkout' && ua6Warn.length === 1 && ua6Warn[0].m === uaTexts.git(unTool) && ua6Warn[0].o === undefined && ua6Ran === 0 &&
                ua7 === 'no PowerShell' && ua7Warn.length === 1 && ua7Warn[0].m === uaTexts.noPowerShell && ua7Warn[0].o === undefined && ua7Ran === 0 &&
                uaActs.length === 0 && fs.existsSync(unTool) && !ext._uninstalling(),
                [ua5, ua6, ua7].join(' / ') + ' | ' + JSON.stringify([ua5Warn, ua6Warn, ua7Warn]));

            // the extension's own uninstall refused
            reset(); mkTool(); uaThrows = true;
            logged.length = 0;
            const ua8 = await ext._uninstallAll(uaCtx);
            uaThrows = false;
            check('uninstall everything: the extension refusing its own uninstall - said, naming the Extensions view; logged with the reason',
                ua8 === 'self failed' && uaWarn[uaWarn.length - 1].m === uaTexts.selfStuck && uaInfo.length === 0 &&
                logged.includes('uninstalling ' + selfId + ' failed: refused') && logged.includes('uninstall everything: self failed'),
                ua8 + ' | ' + JSON.stringify(uaWarn[uaWarn.length - 1]));

            // a second call while one runs
            reset(); mkTool(); uaMode = 'delete';
            let uaRelease;
            uaHold = new Promise(r => { uaRelease = r; });
            const first = ext._uninstallAll(uaCtx);
            for (let i = 0; i < 50 && !uaPS.length; i++) await tick();
            const ua9 = await ext._uninstallAll(uaCtx);
            const ua9Ran = uaPS.length, ua9Asked = uaWarn.length;
            uaRelease();
            const ua9First = await first;
            uaHold = null;
            check('uninstall everything: a second call while one runs does nothing - and the first still finishes',
                ua9 === 'already under way' && ua9Ran === 1 && ua9Asked === 1 && ua9First === 'removed' && uaPS.length === 3, [ua9, ua9Ran, ua9Asked, ua9First, uaPS.length].join(' / '));

            // a setup still running when the command is confirmed: waited for, so it cannot copy the scripts back
            reset(); mkTool(); uaMode = 'delete';
            let uaSetupRelease;
            uaSetupHold = new Promise(r => { uaSetupRelease = r; });
            const pendingSetup = ext._runSetup(uaCtx, true);
            const ua10p = ext._uninstallAll(uaCtx);
            for (let i = 0; i < 20; i++) await tick();
            const ua10Early = uaPS.length;
            uaSetupRelease();
            const ua10 = await ua10p;
            await pendingSetup;
            uaSetupHold = null;
            check('uninstall everything: a setup already running is waited for before chatuninstall runs - none in the meantime',
                ua10Early === 0 && ua10 === 'removed' && uaPS.length === 3, [ua10Early, ua10, uaPS.length].join(' / '));

            // the folder setting changed since activation: the note for uninstall.js follows it
            reset(); mkTool();
            const unNoteFile = path.join(sbx, 'data', 'uninstall.json');
            fs.rmSync(unNoteFile, { force: true });
            await ext._runSetup(uaCtx, true);
            check('a setup run notes the tool folder it uses for uninstall.js, so a folder set after activation is the one cleaned',
                JSON.stringify(su.readJson(unNoteFile)) === JSON.stringify({ folder: unTool }), JSON.stringify(su.readJson(unNoteFile)) + ' / ' + unTool);
            fs.rmSync(unNoteFile, { force: true });
        } finally {
            ext._forgetUninstalling();
            const ti = ext._tabsIo;
            ti.off = true;
            for (const k of ['timer', 'frontTimer', 'retry']) if (ti[k]) { clearTimeout(ti[k]); ti[k] = null; }
            if (ti.every) { clearInterval(ti.every); ti.every = null; }
            su._hosts = ua.hosts; su._runPs = ua.runPs; su._inGitCheckout = ua.git; su.setUp = ua.setUp;
            stub.window.showWarningMessage = ua.warn; stub.window.showInformationMessage = ua.info; stub.commands.executeCommand = ua.exec;
            stub.window.setStatusBarMessage = ua.bar;
            if (ua.bar === undefined) delete stub.window.setStatusBarMessage;
            delete cfgVals['chatManager.folder'];
        }
    }
    fs.rmSync(sbx, { recursive: true, force: true });

    // --- a new version installed, and reloads held to this window's chats -----
    // safe-restart.js: the notice a new install brings, the wait for this
    // window's chats to go idle, and the reloads chatq asks for - with stand-
    // ins for the script's verdict, the clock, the status bar, VS Code's list
    // of installed extensions and the restart command. Nothing restarts.
    {
        const sr = safe;
        const srDir = path.join(dir, 'ext-safe');
        const exts = path.join(srDir, 'exts');
        const mineDir = path.join(exts, 'redaechan.chat-session-agent-mk5-0.8.1');
        fs.mkdirSync(mineDir, { recursive: true });
        const list = (version, stamp) => fs.writeFileSync(path.join(exts, 'extensions.json'), JSON.stringify([
            { identifier: { id: 'anthropic.claude-code' }, version: '2.1.283', relativeLocation: 'anthropic.claude-code-2.1.283-win32-x64', metadata: { installedTimestamp: 5 } },
            { identifier: { id: 'redaechan.charlie-and-the-chat-factory' }, version: '0.11.19', relativeLocation: 'redaechan.charlie-and-the-chat-factory-0.11.19', metadata: { installedTimestamp: 99999 } },
            { identifier: { id: 'redaechan.chat-session-agent-mk5' }, version, relativeLocation: 'redaechan.chat-session-agent-mk5-' + version, metadata: { installedTimestamp: stamp, pinned: true, source: 'vsix' } }]));
        list('0.8.1', 1000);
        const srCalls = [], srAsked = [], items = [], srWatched = [], srHeard = [];
        const srAnswer = { info: undefined, warn: undefined };
        fs.watchFile = (f, o, cb) => { srWatched.push([f, cb]); };
        stub.commands.executeCommand = async (c) => { srCalls.push(c); };
        stub.commands.registerCommand = (id) => ({ dispose() { } });
        stub.window.showInformationMessage = async (m, ...b) => { srAsked.push({ m, b, kind: 'info' }); return b.includes(srAnswer.info) ? srAnswer.info : undefined; };
        stub.window.showWarningMessage = async (m, ...b) => { srAsked.push({ m, b, kind: 'warn' }); return b.includes(srAnswer.warn) ? srAnswer.warn : undefined; };
        stub.window.createStatusBarItem = () => { const it = { text: '', shown: false, disposed: false, show() { this.shown = true; }, dispose() { this.disposed = true; } }; items.push(it); return it; };
        stub.StatusBarAlignment = { Left: 1, Right: 2 };
        stub.extensions.onDidChange = (fn) => { srHeard.push(fn); return { dispose() { } }; };
        const srReset = () => { srCalls.length = 0; srAsked.length = 0; srAnswer.info = undefined; srAnswer.warn = undefined; };
        // a chat's transcript, titled as Claude titles it
        const SA = 'abcdef12-3456-4789-8abc-def123456789', SB = 'fedcba98-7654-4321-8fed-cba987654321', SC = '0a0a0a0a-0b0b-4c0c-8d0d-0e0e0e0e0e0e';
        const tA = path.join(srDir, SA + '.jsonl');
        fs.writeFileSync(tA, '{"type":"user","message":{"role":"user","content":"hello"}}\n{"type":"ai-title","aiTitle":"Refactor the parser"}\n');
        const chat = (sid, why, written, file) => ({ sessionId: sid, pids: [7], file: file || null, why, written: !!written });
        let verdict = noWork;
        sr._hostWork = async (pid) => verdict(pid);
        const as = (chats) => async () => ({ hostPid: process.pid, known: true, chats });

        // the pure parts
        check('safe restart: another version installed, newer or older, is said by its version; the same one again only by another install time',
            sr._installKey({ version: '0.8.1', stamp: 1 }, { version: '0.9.0', stamp: 2 }) === '0.9.0' &&
            sr._installKey({ version: '0.8.1', stamp: 1 }, { version: '0.8.0', stamp: 2 }) === '0.8.0' &&
            sr._installKey({ version: '0.8.1', stamp: 1 }, { version: '0.8.1', stamp: 2 }) === '0.8.1@2' &&
            sr._installKey({ version: '0.8.1', stamp: 1 }, { version: '0.8.1', stamp: 1 }) === '' &&
            sr._installKey({ version: '0.8.1', stamp: null }, { version: '0.8.1', stamp: 2 }) === '' &&
            sr._installKey({ version: '0.8.1', stamp: 1 }, null) === '');
        check('safe restart: a host that came back up older than installed - its folder not the list\'s, so no stamp of its own - is said by the installed version',
            sr._installKey({ version: '1.3.18', stamp: null }, { version: '1.3.29', stamp: 5 }) === '1.3.29');
        check('safe restart: its own ID is the manifest\'s publisher.name',
            sr.ID === pkg.publisher + '.' + pkg.name, sr.ID + ' / ' + pkg.publisher + '.' + pkg.name);
        // activate leaves everything to RENAMED_FROM while it is installed:
        // were it this extension's own ID - which getExtension always finds,
        // as the stub does - no window would ever run anything
        const renamedFrom = require(path.join(__dirname, '..', 'extension', 'setup.js')).RENAMED_FROM;
        check('the old ID it leaves everything to is never its own: not the manifest\'s publisher.name, nor safe restart\'s ID, in any case',
            typeof renamedFrom === 'string' && renamedFrom.includes('.') &&
            renamedFrom.toLowerCase() !== (pkg.publisher + '.' + pkg.name).toLowerCase() && renamedFrom.toLowerCase() !== sr.ID.toLowerCase() &&
            !!stub.extensions.getExtension(pkg.publisher + '.' + pkg.name) && !!stub.extensions.getExtension(sr.ID),
            renamedFrom + ' / ' + pkg.publisher + '.' + pkg.name + ' / ' + sr.ID);
        check('safe restart: this extension\'s entry in VS Code\'s list, by its id in any case, the newest where two - never the old ID\'s, newer as it is',
            sr._entryOf([{ identifier: { id: 'x.y' }, version: '1' }, { identifier: { id: 'Redaechan.Claude-Codex-Chat-Manager' }, version: '2', metadata: { installedTimestamp: 1 } },
                { identifier: { id: 'redaechan.charlie-and-the-chat-factory' }, version: '0.11.19', metadata: { installedTimestamp: 99 } },
                { identifier: { id: 'Redaechan.Chat-Session-Agent-Mk5' }, version: '3', metadata: { installedTimestamp: 9 } }], 'redaechan.chat-session-agent-mk5').version === '3' &&
            sr._entryOf(null, 'a.b') === null);
        const hwGood = '{"hostPid":12,"known":true,"chats":[{"sessionId":"' + SA + '","pids":[7],"file":null,"why":"background","written":false}]}';
        check('safe restart: the program\'s answer - every field of its kind; a field of the wrong kind is none',
            (sr._parseHostWork(JSON.parse(hwGood)) || {}).hostPid === 12 &&
            sr._parseHostWork({ hostPid: 12, known: true, chats: [] }).chats.length === 0 &&
            sr._parseHostWork(JSON.parse(hwGood.replace('background', 'napping'))) === null && sr._parseHostWork(JSON.parse(hwGood.replace('"written":false', '"written":"no"'))) === null &&
            sr._parseHostWork({ hostPid: '12', known: true, chats: [] }) === null && sr._parseHostWork(null) === null);
        const hwArgs = sr._hostWorkArgs(4321, "D:\\h's", 1700000000000.7);
        const hwStart = sr._hostStart();
        check('safe restart: the look asks host-work of this host\'s pid and start and the Claude home; no start known, 0; no home, none named',
            hwArgs.join('|') === ['host-work', '--host-pid', '4321', '--host-start', '1700000000000', '--claude', "D:\\h's"].join('|') &&
            [undefined, NaN, -5].every(x => sr._hostWorkArgs(1, '', x).join('|') === 'host-work|--host-pid|1|--host-start|0') &&
            Number.isInteger(hwStart) && hwStart > 0 && hwStart <= Date.now(), hwArgs.join(' ') + ' | ' + hwStart);
        const wk = sr._workingOf({ chats: [chat(SA, 'background'), chat(SB, '', true), chat(SC, '', false)] }, SB);
        check('safe restart: working - a background-only chat counts; one only written this minute counts, unless it is the run\'s own chat; an idle one never',
            wk.map(c => c.sessionId).join() === SA && sr._workingOf({ chats: [chat(SB, '', true)] }).length === 1 &&
            sr._workingOf({ chats: [chat(SC, '')] }).length === 0);

        // activation: what runs, and both ways a new install is heard of
        const ctxS = { subscriptions: [], extensionPath: mineDir, extension: { id: 'redaechan.chat-session-agent-mk5', packageJSON: { version: '0.8.1' } } };
        // the one look after activation, caught rather than left to fire mid-test
        const srTimers = [], setTimeoutWas = global.setTimeout;
        global.setTimeout = (fn, ms) => { srTimers.push({ fn, ms }); return { unref() { } }; };
        try { sr.activate(ctxS); } finally { global.setTimeout = setTimeoutWas; }
        const run0 = sr._running();
        check('safe restart: and one look at the list atStart (5 s) after activation, the same look as the list changing - for a host restarted onto an older version than installed, which neither fires for',
            sr.timing.atStart === 5000 && srTimers.length === 1 && srTimers[0].ms === 5000 && srWatched.length === 1 && srTimers[0].fn === srWatched[0][1] && srTimers[0].fn === srHeard[0],
            JSON.stringify(srTimers.map(t => t.ms)));
        check('safe restart: at activation, the version it runs and its folder\'s install time; VS Code\'s event and its list on disk both listened to',
            run0.version === '0.8.1' && run0.stamp === 1000 && srHeard.length === 1 && srWatched.length === 1 &&
            srWatched[0][0] === path.join(exts, 'extensions.json'), JSON.stringify(run0) + ' ' + srWatched.map(w => w[0]).join());
        // a window in a profile of its own reads another list: no look at start
        const gsU = (f) => ({ fsPath: f });
        const ctxP = Object.assign({}, ctxS, { subscriptions: [], globalStorageUri: gsU(String.raw`C:\Users\u\AppData\Roaming\Code\User\profiles\-5a1b2c\globalStorage\redaechan.chat-session-agent-mk5`) });
        global.setTimeout = (fn, ms) => { srTimers.push({ fn, ms }); return { unref() { } }; };
        try { sr.activate(ctxP); } finally { global.setTimeout = setTimeoutWas; }
        check('safe restart: a window in a VS Code profile of its own (User/profiles/<id>/globalStorage) gets no look at start - the list read is the default profile\'s; the default profile does',
            srTimers.length === 1 && sr._ownProfile(ctxP) && sr._ownProfile({ globalStorageUri: gsU('/home/u/.config/Code/User/profiles/x1/globalStorage/e') }) &&
            !sr._ownProfile({ globalStorageUri: gsU(String.raw`C:\Users\u\AppData\Roaming\Code\User\globalStorage\redaechan.chat-session-agent-mk5`) }) && !sr._ownProfile(ctxS) && !sr._ownProfile(undefined),
            JSON.stringify(srTimers.map(t => t.ms)));
        srReset();
        check('safe restart: nothing new installed - nothing said', (await sr._checkInstall()) === 'none' && srAsked.length === 0);

        // a newer version, nothing working here: the short notice; Later
        list('0.9.0', 2000);
        verdict = noWork;
        const n1 = await sr._checkInstall();
        const n1Said = srAsked.slice();
        srReset();
        const n1b = await sr._checkInstall();
        check('safe restart: a newer version, nothing working here - the short notice; Later reloads nothing, and that version is not said again',
            n1 === 'later' && n1Said.length === 1 && n1Said[0].m === sr.texts.short('0.9.0') && n1Said[0].m === 'Cyberdeck Mk.5 0.9.0 is installed - reload the window to load it.' &&
            n1Said[0].b.join() === 'Reload the window,Later' && n1b === 'none' && srAsked.length === 0 && !srCalls.includes(sr.RESTART),
            n1 + ' ' + JSON.stringify(n1Said) + ' ' + n1b);

        // the same version installed again with other files, two chats working:
        // the long notice with their titles; Restart now
        list('0.8.1', 3000);
        verdict = as([chat(SA, 'turn', true, tA), chat(SB, 'background'), chat(SC, '')]);
        srAnswer.warn = sr.NOW;
        const n2 = await sr._checkInstall();
        check('safe restart: installed again, two chats working - the long notice naming them, a background-only one too; Reload now reloads the window - never Restart Extension Host, which loads nothing new',
            n2 === 'restarted' && srAsked.length === 1 && srAsked[0].kind === 'warn' &&
            srAsked[0].m === 'Cyberdeck Mk.5 0.8.1 is installed. Loading it reloads this window, which stops the 2 chats working here: "Refactor the parser" and a chat (fedcba98) (background work running).' &&
            srAsked[0].b.join() === 'Reload when they\'re idle,Reload now,Later' && srCalls.join() === 'workbench.action.reloadWindow',
            n2 + ' ' + JSON.stringify(srAsked) + ' ' + srCalls.join());
        srReset();
        // a look that fails: said without names, never taken for nothing working
        list('0.9.2', 3500);
        verdict = async () => null;
        const n3 = await sr._checkInstall();
        check('safe restart: the chats here could not be checked - the long notice, never the short one; Later restarts nothing',
            n3 === 'later' && srAsked.length === 1 && srAsked[0].m === sr.texts.unknown('0.9.2') && srAsked[0].b.length === 3 && !srCalls.length,
            n3 + ' ' + JSON.stringify(srAsked));
        srReset();
        // the short notice clicked hours later, a chat working by then: asked
        // again, the long way
        list('0.9.3', 3600);
        let looks = 0;
        verdict = async () => (++looks === 1 ? { hostPid: 1, known: true, chats: [] } : { hostPid: 1, known: true, chats: [chat(SA, 'prompt', false, tA)] });
        srAnswer.info = sr.GO;
        const n4 = await sr._checkInstall();
        check('safe restart: Restart extensions clicked once a chat began to work - no restart; the long notice instead, naming it',
            n4 === 'later' && srAsked.length === 2 && srAsked[0].kind === 'info' && srAsked[1].kind === 'warn' &&
            /stops the chat working here: "Refactor the parser" \(waiting on you\)\.$/.test(srAsked[1].m) && !srCalls.length,
            n4 + ' ' + JSON.stringify(srAsked));
        srReset();
        list('0.9.4', 3700);
        verdict = noWork;
        srAnswer.info = sr.GO;
        const n5 = await sr._checkInstall();
        check('safe restart: Restart extensions, still nothing working - the extensions restart', n5 === 'restarted' && srCalls.join() === sr.RESTART, n5 + ' ' + srCalls.join());
        srReset();

        // Reload when they're idle: the status bar, and a look every poll; the
        // registry's last word before the reload stood in for (movedSince)
        let clock = 1e9;
        sr._now = () => clock;
        let moved = '';
        const movedWas = sr._movedSince;
        sr._movedSince = () => moved;
        sr.timing.poll = 1e9;   // the looks below are made by hand
        list('0.9.5', 3800);
        verdict = as([chat(SB, 'background')]);
        srAnswer.warn = sr.WAIT;
        const w0 = await sr._checkInstall();
        await tick();
        const item = items[items.length - 1];
        const wText0 = item && item.text;
        clock += 100000;
        const w1 = await sr._poll();
        verdict = as([chat(SB, ''), chat(SC, '')]);
        const w2 = await sr._poll();
        clock += 30000;
        const w3 = await sr._poll();
        // a queued run going into a chat of the window; then a turn, only written
        verdict = as([chat(SB, 'run')]);
        clock += 10000;
        const w4 = await sr._poll();
        verdict = as([chat(SC, '', true)]);
        clock += 10000;
        const w5 = await sr._poll();
        verdict = async () => null;
        clock += 10000;
        const w6 = await sr._poll();
        const beforeIdle = srCalls.slice();
        verdict = as([chat(SB, ''), chat(SC, '')]);
        clock += 10000;
        const w7 = await sr._poll();
        clock += 50000;
        const w8 = await sr._poll();
        const at59 = srCalls.slice();
        clock += 10000;
        // idle 60 s by the looks, but a turn began since the last one began
        moved = 'fedcba98 busy';
        const w9a = await sr._poll();
        const afterMoved = srCalls.slice();
        moved = '';
        clock += 30000;
        const w9b = await sr._poll();
        clock += 60000;
        const w9 = await sr._poll();
        check('safe restart: Reload when they\'re idle - a status-bar item that cancels, saying how many chats work',
            w0 === 'waiting' && !!item && item.shown && item.command === sr.CANCEL && wText0 === '$(debug-restart) Chat Manager: reloads when 1 chat is idle' &&
            /Click to cancel/.test(item.tooltip), w0 + ' ' + wText0);
        check('safe restart: it waits while any chat works - background only, a queued run going in, a turn only written, a look that failed',
            w1 === 'working' && w4 === 'working' && w5 === 'working' && w6 === 'unknown' && !beforeIdle.length && w2 === 'idle' && w3 === 'idle',
            [w1, w2, w3, w4, w5, w6].join());
        check('safe restart: and reloads only once every chat here was idle 60 s straight and the registry, read once more, says so too - the window; the item gone',
            w7 === 'idle' && w8 === 'idle' && !at59.length && w9a === 'working' && !afterMoved.length && w9b === 'idle' && w9 === 'restarted' &&
            srCalls.join() === 'workbench.action.reloadWindow' && item.disposed && sr._wait() === null, [w7, w8, w9a, w9b, w9].join() + ' ' + srCalls.join());
        sr._movedSince = movedWas;
        srReset();
        // the registry's last word itself, read with ext's own reader stood in for
        {
            const regWas = ext._readRegistry;
            const since = Date.now() - 1000;
            const tMoved = path.join(srDir, SB + '.jsonl');
            fs.writeFileSync(tMoved, '{}\n');
            const look = { chats: [chat(SA, ''), chat(SB, '', false, tMoved)] };
            ext._readRegistry = () => new Map([[SA, [{ pid: 7, sessionId: SA, status: 'busy', kind: 'interactive', entrypoint: 'claude-vscode', startedAt: since - 60000 }]]]);
            const m1 = sr._movedSince(look, Date.now() + 60000);
            ext._readRegistry = () => new Map([[SC, [{ pid: 8, sessionId: SC, status: 'idle', kind: 'interactive', entrypoint: 'claude-vscode', startedAt: Date.now() }]]]);
            const m2 = sr._movedSince(look, since);
            ext._readRegistry = () => new Map([[SC, [{ pid: 8, sessionId: SC, status: 'idle', kind: 'interactive', entrypoint: 'cli', startedAt: Date.now() }]]]);
            const m3 = sr._movedSince(look, Date.now() + 60000);
            const m4 = sr._movedSince(look, since);
            ext._readRegistry = () => new Map();
            const m5 = sr._movedSince(look, Date.now() + 60000);
            // written as a window reloads - a record with no turn, no time -
            // after a last turn of an hour ago: its mtime is fresh, it is not
            const tTouched = path.join(srDir, SC + '.jsonl');
            const hourAgo = Date.now() - 3600000;
            fs.writeFileSync(tTouched, '{"type":"user","message":{"role":"user","content":"say \\"timestamp\\":\\"2099-01-01T00:00:00Z\\""},"timestamp":"' + new Date(hourAgo).toISOString() + '"}\n{"type":"cost-state"}\n');
            const m6 = sr._movedSince({ chats: [chat(SC, '', false, tTouched)] }, since);
            const lw = sr._lastWritten(tTouched), lwPlain = sr._lastWritten(tMoved);
            ext._readRegistry = regWas;
            check('safe restart: a transcript written since the look is by its last turn\'s time - one only touched since, as a reload touches it, is not; no time in it at all, its mtime',
                m6 === '' && Math.abs(lw - hourAgo) < 2 && Math.abs(lwPlain - fs.statSync(tMoved).mtimeMs) < 1, [m6, lw, hourAgo, lwPlain].join(' | '));
            check('safe restart: the registry\'s last word - a chat of the look busy now, a VS Code chat started since the look began, a transcript written since: each holds the reload; a terminal\'s claude does not',
                m1 === SA.slice(0, 8) + ' busy' && m2 === SC.slice(0, 8) + ' started' && m3 === '' && m4 === SB.slice(0, 8) + ' written' && m5 === '',
                [m1, m2, m3, m4, m5].join(' | '));
        }
        // the real look: what it asks, and a program too old for it told
        // apart from one that failed
        {
            const su2 = require(path.join(__dirname, '..', 'extension', 'setup.js'));
            const askWas = su2._askCli, ioWas = Object.assign({}, ext._overlayIo);
            const asks = [];
            let ans = { why: '', json: JSON.parse(hwGood), detail: '' };
            su2._askCli = async (folder, args, o) => { asks.push({ folder, args, o }); return ans; };
            Object.assign(ext._overlayIo, { exists: () => true, platform: () => 'win32' });
            const good = await realHostWork(12), goodWhy = sr._lookWhy();
            logged.length = 0;
            ans = { why: 'old', json: null, detail: 'exit 64' };
            const old = await realHostWork(12), oldWhy = sr._lookWhy();
            ans = { why: 'missing', json: null, detail: 'no chatq-cli' };
            const gone = await realHostWork(12), goneWhy = sr._lookWhy();
            ans = { why: '', json: { nonsense: true }, detail: '' };
            const odd = await realHostWork(12);
            su2._askCli = askWas;
            Object.assign(ext._overlayIo, ioWas);
            check('safe restart: the look runs host-work on the tool folder within timing.look; an older program is said as too old, any other failure as not checked, and logged',
                good && good.hostPid === 12 && goodWhy === '' && asks[0].args[0] === 'host-work' && asks[0].args[2] === '12' && asks[0].folder === ext._toolFolder() &&
                asks[0].o.timeout === sr.timing.look && old === null && oldWhy === 'old' && gone === null && goneWhy === 'failed' && odd === null &&
                logged.some(l => /checking the chats here failed: exit 64/.test(l)) && logged.some(l => /an answer of another shape/.test(l)),
                [goodWhy, oldWhy, goneWhy, JSON.stringify(asks[0]), logged.join(' | ')].join(' '));
        }
        // a reload that fails: said, with a try again - not only logged
        const execWas = stub.commands.executeCommand;
        let refusals = 1;
        stub.commands.executeCommand = async (c) => { srCalls.push(c); if (refusals-- > 0) throw new Error('refused'); };
        list('0.9.55', 3850);
        verdict = noWork;
        srAnswer.info = sr.GO;
        srAnswer.warn = sr.AGAIN;
        const rf = await sr._checkInstall();
        await settle();
        check('safe restart: a reload that fails is said, with Try again - which reloads',
            rf === 'failed' && srAsked.some(a => a.kind === 'warn' && a.m === sr.texts.failed('0.9.55') && a.b.join() === 'Try again,Later') &&
            srCalls.filter(c => c === 'workbench.action.reloadWindow').length === 2, rf + ' ' + JSON.stringify(srAsked) + ' ' + srCalls.join());
        stub.commands.executeCommand = execWas;
        srReset();
        // cancelled from the status bar: nothing restarts, whatever comes after
        list('0.9.6', 3900);
        verdict = as([chat(SA, 'turn')]);
        srAnswer.warn = sr.WAIT;
        await sr._checkInstall();
        await tick();
        const item2 = items[items.length - 1];
        const c1 = sr._cancel();
        verdict = noWork;
        const c2 = await sr._poll();
        clock += 1e6;
        const c3 = await sr._poll();
        check('safe restart: the status-bar item clicked - the wait is off, said, and nothing restarts',
            c1 === 'cancelled' && item2.disposed && c2 === 'skipped' && c3 === 'skipped' && !srCalls.length &&
            srAsked.some(a => a.m === sr.texts.cancelled('0.9.6')), [c1, c2, c3].join() + ' ' + srCalls.join());
        srReset();
        // a newer install while waiting: taken by the wait, not said again
        verdict = as([chat(SA, 'turn')]);
        srAnswer.warn = sr.WAIT;
        list('0.9.7', 4000);
        await sr._checkInstall();
        await tick();
        const asked1 = srAsked.length;
        list('0.9.8', 4100);
        const nw = await sr._checkInstall();
        check('safe restart: a newer install while it waits - no second notice; the wait loads that one',
            asked1 === 1 && nw === 'waiting' && srAsked.length === 1 && sr._wait().version === '0.9.8', asked1 + ' ' + nw);
        sr._stopWait();
        srReset();

        // chatq's own reloads, held to the chats of this window
        let reloads = () => srCalls.filter(c => c === 'workbench.action.reloadWindow').length;
        verdict = as([chat(SB, 'background')]);
        srAnswer.warn = 'Not now';
        const g1 = await sr._guardReload(true, null);
        await settle();
        const g1Said = srAsked.slice(), g1n = reloads();
        srReset();
        verdict = async () => null;
        const g2 = await sr._guardReload(true, null);
        await settle();
        const g2Said = srAsked.slice(), g2n = reloads();
        srReset();
        const g3 = await sr._guardReload(false, null);
        const g3n = reloads();
        srReset();
        verdict = as([chat(SA, '', true), chat(SC, '')]);
        const g4 = await sr._guardReload(true, SA);
        const g4n = reloads();
        srReset();
        verdict = as([chat(SB, 'background')]);
        srAnswer.warn = 'Reload anyway';
        const g5 = await sr._guardReload(true, null);
        await settle();
        const g5n = reloads();
        srReset();
        check('reload guard: by itself, a chat of this window working - background only - says which and does not reload',
            g1 === 'asked' && g1n === 0 && g1Said.length === 1 && g1Said[0].m === 'Reloading this window now would stop the chat working here: a chat (fedcba98) (background work running). Reload once it finishes.' &&
            g1Said[0].b.join() === 'Reload anyway,Not now', g1 + ' ' + JSON.stringify(g1Said));
        check('reload guard: by itself on a look that failed - not reloaded, and said; on a click, the reload as before',
            g2 === 'asked' && g2n === 0 && g2Said[0].m === sr.texts.reloadUnchecked && g3 === 'reloaded' && g3n === 1, [g2, g2n, g3, g3n].join());
        check('reload guard: the chat a queued run just wrote reads live only by its write - left out; Reload anyway reloads',
            g4 === 'reloaded' && g4n === 1 && g5 === 'asked' && g5n === 1, [g4, g4n, g5, g5n].join());
        // a queue of VS Code tasks here: no reload by itself, a click's as before
        const realBusy = ext._taskQueueBusy;
        ext._taskQueueBusy = () => true;
        verdict = as([]);
        const q1 = await sr._guardReload(true, null);
        await settle();
        const q1n = reloads(), q1Said = srAsked.map(a => a.m).join();
        srReset();
        const q2 = await sr._guardReload(false, null), q2n = reloads();
        srReset();
        sr._startWait('9.9.9');
        await settle();
        const q3 = await sr._poll(), q3t = sr._wait().item.text, q3s = sr._wait().since;
        ext._taskQueueBusy = realBusy;
        const q4 = await sr._poll();
        sr._stopWait();
        srReset();
        check('reload guard: VS Code tasks queued - by itself it asks, on a click it reloads, and the wait for idle chats holds until they are done',
            q1 === 'asked' && q1n === 0 && q1Said === sr.texts.reloadTasks && q2 === 'reloaded' && q2n === 1 && q3 === 'working' && q3t === sr.texts.tasks && q3s === null && q4 === 'idle',
            [q1, q1n, q1Said, q2, q2n, q3, q3t, q3s, q4].join());
        // Reload anyway clicked on chatq's own warning: within a minute it
        // reloads; an hour on the window is looked at again, the chat the
        // warning named left out - another working since is asked about
        {
            let clk = 5e9;
            const nowWas = sr._now;
            sr._now = () => clk;
            verdict = as([chat(SA, 'turn'), chat(SB, 'background')]);
            srAnswer.warn = 'Not now';
            const a1 = await ext._reloadAnyway(clk - 30000, SA, null);
            const a1n = reloads();
            srReset();
            const a2 = await ext._reloadAnyway(clk - 3600000, SA, null);
            await settle();
            const a2n = reloads(), a2Said = srAsked.slice();
            srReset();
            verdict = as([chat(SA, 'turn')]);
            const a3 = await ext._reloadAnyway(clk - 3600000, SA, null);
            const a3n = reloads();
            srReset();
            sr._now = nowWas;
            check('reload guard: Reload anyway within a minute of its warning reloads; an hour on, a chat it never named working since is asked about - the one it named is not',
                a1n === 1 && a2 === 'asked' && a2n === 0 && a2Said.length === 1 && /stop the chat working here: a chat \(fedcba98\) \(background work running\)/.test(a2Said[0].m) &&
                a3 === 'reloaded' && a3n === 1, [a1, a1n, a2, a2n, a3, a3n].join() + ' ' + JSON.stringify(a2Said));
        }
        // end to end through the request file: autoReload after a delete, and a
        // queued run's reload by itself, with a background-only chat working here
        cfgVals['chatManager.autoReload'] = true;
        verdict = as([chat(SB, 'background')]);
        srAnswer.warn = 'Not now';
        fs.writeFileSync(file, JSON.stringify(del('sr-d1', 'T')));
        await ext._check(context, file, false);
        await settle();
        const e1 = reloads(), e1Said = srAsked.slice();
        srReset();
        delete cfgVals['chatManager.autoReload'];
        srAnswer.warn = 'Not now';
        const wasClaude = claudeHere;
        claudeHere = false;
        put('sr-r1');
        await ext._check(context, file, false);
        await settle();
        const e2 = reloads(), e2Said = srAsked.slice();
        srReset();
        // a plain Reload clicked on a delete the script found quiet
        srAnswer.info = 'Reload';
        srAnswer.warn = 'Not now';
        fs.writeFileSync(file, JSON.stringify(del('sr-d2', 'T')));
        await ext._check(context, file, false);
        await settle();
        const e3 = reloads(), e3Said = srAsked.slice();
        srReset();
        verdict = noWork;
        put('sr-r2');
        await ext._check(context, file, false);
        await settle();
        const e4 = reloads();
        claudeHere = wasClaude;
        srReset();
        check('reload guard: autoReload after a delete, a chat of this window running a workflow - not reloaded, and asked',
            e1 === 0 && e1Said.length === 1 && /would stop the chat working here/.test(e1Said[0].m), e1 + ' ' + JSON.stringify(e1Said));
        check('reload guard: a queued run\'s reload by itself, the same - not reloaded; nothing working, it reloads as before',
            e2 === 0 && e2Said.length === 1 && /would stop the chat working here/.test(e2Said[0].m) && e4 === 1, e2 + ' ' + e4 + ' ' + JSON.stringify(e2Said));
        check('reload guard: a plain Reload clicked while a chat here works - asked again, not reloaded',
            e3 === 0 && e3Said.length === 2 && e3Said[0].b.join() === 'Reload,Not now' && /would stop the chat working here/.test(e3Said[1].m),
            e3 + ' ' + JSON.stringify(e3Said));

        // the question left unanswered for good holds no show behind it -
        // any other check's left unanswered forgotten first, so the overlay's
        // list below holds this one alone
        ext._pendingAsks.clear();
        const warnWas = stub.window.showWarningMessage;
        stub.window.showWarningMessage = () => new Promise(() => { });
        verdict = as([chat(SB, 'background')]);
        const qFirst = ext._enqueue(() => sr._guardReload(false, null));
        let qNext = false;
        const qAfter = ext._enqueue(async () => { qNext = true; });
        await Promise.race([qAfter, new Promise(r => setTimeout(r, 500))]);
        stub.window.showWarningMessage = warnWas;
        check('reload guard: its question, never answered, holds up no show queued after it', qNext && reloads() === 0, qNext + ' ' + srCalls.join());
        await qFirst;
        srReset();

        // that question, on the overlay too: listed in reload-pending/<pid>
        // .json while it is up, and the overlay's reload is its Reload anyway
        {
            const readJson = (f) => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch (e) { return null; } };
            const answer = (id, a, at) => {
                fs.mkdirSync(path.dirname(ext._answerFile()), { recursive: true });
                fs.writeFileSync(ext._answerFile(), String.fromCharCode(0xFEFF) + JSON.stringify({ id, answer: a, at: at || new Date().toISOString() }));
                return ext._onReloadAnswer();
            };
            const p1 = readJson(ext._pendingFile());
            const a1 = p1 && p1.asks[0];
            check('reload on the overlay: an unanswered reload question is listed for it - this host\'s pid, when it started, its window, the ask\'s id, state and line',
                p1 && p1.pid === process.pid && typeof p1.started === 'number' && p1.window === 'projA' && p1.asks.length === 1 &&
                a1.state === 'anyway' && a1.say === 'it would stop 1 working chat' && /would stop the chat working here/.test(a1.text) &&
                path.dirname(ext._pendingFile()) === path.join(reloadData, 'reload-pending'), JSON.stringify(p1));
            const r1 = answer(a1.id, 'reload');
            await settle();
            check('reload on the overlay: its reload is the notice\'s Reload anyway - the window reloads, the answer and the listing both gone',
                r1 === 'reload' && reloads() === 1 && !fs.existsSync(ext._pendingFile()) && !fs.existsSync(ext._answerFile()) && !ext._pendingAsks.size,
                r1 + ' ' + srCalls.join());
            srReset();
            // later: every ask of this window off the overlay, the notices
            // still up and still answering
            let letGo = null;
            stub.window.showWarningMessage = (m, ...b) => new Promise(r => { letGo = r; });
            stub.window.showInformationMessage = (m, ...b) => new Promise(() => { });
            let picked = 'none';
            ext._askReload(false, 'Reload?', 'Reload', ext._askSay({ kind: 'deleted', title: 'Old chat' })).then(p => { picked = p; });
            ext._askReload(true, 'Reload anyway?', 'Reload anyway', 'x').then(p => { picked = p; });
            const p2 = readJson(ext._pendingFile());
            const ids2 = p2 ? p2.asks.map(a => a.id) : [];
            const st2 = p2 ? p2.asks.map(a => a.state).join() : '';
            // later on the older: an ask made since - not yet on the overlay
            // when it was answered - stays; later on the newest, all go
            const r2a = answer(ids2[0], 'later');
            const kept2 = [...ext._pendingAsks.keys()].join();
            const r2 = answer(ids2[1], 'later');
            await tick();
            const gone2 = !fs.existsSync(ext._pendingFile()) && !ext._pendingAsks.size && picked === 'none';
            letGo('Reload anyway');
            await tick();
            check('reload on the overlay: later takes the ask it answered, and those before it, off; one asked since stays; the notice left up still answers',
                ids2.length === 2 && ids2[0] !== ids2[1] && st2 === 'offered,anyway' && p2.asks[0].say === '"Old chat" deleted - the chat list still shows it' &&
                r2a === 'later' && kept2 === ids2[1] && r2 === 'later' && gone2 && picked === 'Reload anyway' && !fs.existsSync(ext._pendingFile()),
                [ids2.join(), st2, r2a, kept2, r2, gone2, picked].join(' '));
            srReset();
            // answered on the overlay, its notice cannot be taken down: its
            // button there still acts - Reload anyway reloads
            let letGo2 = null, picked2 = 'none';
            stub.window.showWarningMessage = (m, ...b) => new Promise(r => { letGo2 = r; });
            ext._askReload(true, 'Reload anyway?', 'Reload anyway', 'x').then(p => { picked2 = p; });
            const r7 = answer(ext._pendingAsks.keys().next().value, 'reload');
            await tick();
            const n7 = reloads();
            letGo2('Reload anyway');
            await settle();
            check('reload on the overlay: the notice\'s own button, clicked after the overlay answered it, still reloads',
                r7 === 'reload' && picked2 === 'Reload anyway' && n7 === 0 && reloads() === 1, [r7, picked2, n7, reloads()].join());
            srReset();
            // an answer to an ask no longer open, or an old one: nothing
            stub.window.showWarningMessage = () => new Promise(() => { });
            ext._askReload(true, 'Reload anyway?', 'Reload anyway', 'x');
            const id3 = ext._pendingAsks.keys().next().value;
            const r3 = answer('nope-1', 'reload');
            const r4 = answer(id3, 'reload', new Date(Date.now() - 11 * 60000).toISOString());
            const r5 = answer(id3, 'maybe');
            const r6 = ext._onReloadAnswer();
            await settle();
            check('reload on the overlay: an answer to no open ask, one over ten minutes old, or no answer at all does nothing - and is removed',
                r3 === 'stale' && r4 === 'stale' && r5 === 'stale' && r6 === 'none' && reloads() === 0 && ext._pendingAsks.size === 1 &&
                fs.existsSync(ext._pendingFile()) && !fs.existsSync(ext._answerFile()), [r3, r4, r5, r6, reloads()].join());
            ext._pendingAsks.clear();
            ext._writePending();
            stub.window.showWarningMessage = warnWas;
            stub.window.showInformationMessage = async (m, ...b) => { srAsked.push({ m, b, kind: 'info' }); return b.includes(srAnswer.info) ? srAnswer.info : undefined; };
            // at activation: the files of windows gone swept, a live one's kept
            const pd = path.dirname(ext._pendingFile()), ad = path.dirname(ext._answerFile());
            fs.mkdirSync(ad, { recursive: true });
            for (const n of ['424242.json', '515151.json', '424242.json.tmp', process.pid + '.json', 'notes.txt']) fs.writeFileSync(path.join(pd, n), '{}');
            fs.writeFileSync(path.join(ad, '424242.json'), '{}');
            // and the open tabs of each (writeTabs)
            const td = path.dirname(ext._tabsFile());
            fs.mkdirSync(td, { recursive: true });
            // and its tasks (writeTasks)
            const kd = path.dirname(ext._tasksFile());
            fs.mkdirSync(kd, { recursive: true });
            for (const d of [td, kd]) for (const n of ['424242.json', '515151.json', '424242.json.tmp', process.pid + '.json']) fs.writeFileSync(path.join(d, n), '{}');
            const aliveWas = ext._alive;
            ext._alive = (p) => p === 515151;
            ext._sweepPending();
            ext._alive = aliveWas;
            const left = fs.readdirSync(pd).sort().join(), leftA = fs.readdirSync(ad).join();
            check('reload on the overlay: activation sweeps the files of hosts gone, and this host\'s own - a live window\'s stay',
                left === '515151.json,notes.txt' && leftA === '', left + ' / ' + leftA);
            const leftT = fs.readdirSync(td).sort().join();
            check('open tabs: activation sweeps those of hosts gone too, and this host\'s own - a live window\'s stay', leftT === '515151.json', leftT);
            const leftK = fs.readdirSync(kd).sort().join();
            check('tasks file: activation sweeps those of hosts gone too, and this host\'s own - a live window\'s stay', leftK === '515151.json', leftK);
            check('reload on the overlay: the line each request gets there',
                ext._askSay({ kind: 'archived', title: 'A' }) === '"A" archived - the chat list still shows it' &&
                ext._askSay({ kind: 'ran', title: 'R' }) === 'a queued prompt ran in "R" - a reload shows it' &&
                ext._askSay({ kind: 'deleted' }) === 'a chat deleted - the chat list still shows it' && ext._askSay({ kind: 'other' }) === 'a reload is waiting',
                [ext._askSay({ kind: 'archived', title: 'A' }), ext._askSay({ kind: 'ran', title: 'R' })].join(' | '));
            fs.rmSync(reloadData, { recursive: true, force: true });
            srReset();
        }

        sr._stopWait();
        sr._now = () => Date.now();
        sr.timing.poll = 25000;
        sr._hostWork = noWork;
        fs.watchFile = realWatch;
        delete stub.extensions.onDidChange;
        fs.rmSync(srDir, { recursive: true, force: true });
    }

    // --- skin packs as .zip files ------------------------------------------------
    // skins.js: where the exe is, what it is asked, and what each answer says.
    // The exe, the files that name it, VS Code's dialogs and messages are all
    // stand-ins; nothing runs and nothing is written.
    {
        const sk = require(path.join(__dirname, '..', 'extension', 'skins.js'));
        const skSetup = require(path.join(__dirname, '..', 'extension', 'setup.js'));
        const skDir = path.join(dir, 'ext-skins');
        const skTool = path.join(skDir, 'tool'), skExt = path.join(skDir, 'ext');
        const skData = path.join(skTool, 'data'), skSkins = path.join(skData, 'skins');
        const TRIPLE = 'x86_64-pc-windows-msvc';
        const exeIn = (base, v) => path.join(base, 'bin', v, TRIPLE, 'chatq-overlay.exe');
        const payloadLoader = path.join(skExt, 'payload', skSetup.LOADER), payloadExe = exeIn(path.join(skExt, 'payload'), '0.12.1');
        const toolLoader = path.join(skTool, skSetup.LOADER), toolExe = exeIn(skTool, '0.12.0');
        const loaderText = (v) => '# the loader\r\n$script:ChatVersion = \'' + v + '\'\r\n';
        const skCtx = { extensionPath: skExt, subscriptions: [] };

        // what the tests change, and put back
        const realSkIo = Object.assign({}, sk._io);
        const realFind = skSetup._findLoader;
        const realWin = { open: stub.window.showOpenDialog, save: stub.window.showSaveDialog, pick: stub.window.showQuickPick,
            info: stub.window.showInformationMessage, warn: stub.window.showWarningMessage, err: stub.window.showErrorMessage };
        const realExec = stub.commands.executeCommand, realParse = stub.Uri.parse, realEnv = stub.env;
        cfgVals['chatManager.folder'] = skTool;

        // the machine: files read and present, the platform, the loader found
        const reads = {}, have = new Set();
        let hasLoader = true;
        const machine = () => {
            for (const k of Object.keys(reads)) delete reads[k];
            have.clear();
            reads[payloadLoader] = loaderText('0.12.1');
            reads[toolLoader] = loaderText('0.12.0');
            have.add(payloadExe);
            hasLoader = true;
            sk._io.platform = () => 'win32';
            sk._io.read = (f) => (f in reads ? reads[f] : null);
            sk._io.exists = (f) => have.has(f);
            skSetup._findLoader = (t) => (hasLoader && t === skTool ? toolLoader : null);
        };
        // the exe: each run takes the next answer, as {code, stdout}
        const runs = [], answers = [];
        const json = (o, code) => ({ code: code === undefined ? 0 : code, stdout: JSON.stringify(o) + '\n' });
        sk._io.run = async (exe, args) => { runs.push([exe].concat(args)); return answers.length ? answers.shift() : { code: 0, stdout: '' }; };
        // VS Code: messages, with the button each kind of message gets clicked
        const msgs = [], skCmdsRun = [], dialogs = [], opened = [];
        const click = { info: undefined, warn: undefined, err: undefined };
        const msgOf = (kind) => async (m, ...rest) => {
            const b = rest.filter(x => typeof x === 'string');
            msgs.push({ kind, m, b, modal: rest.some(x => x && typeof x === 'object' && x.modal) });
            return b.includes(click[kind]) ? click[kind] : undefined;
        };
        stub.window.showInformationMessage = msgOf('info');
        stub.window.showWarningMessage = msgOf('warn');
        stub.window.showErrorMessage = msgOf('err');
        let openAnswer, saveAnswer, pickAnswer;
        stub.window.showOpenDialog = async (o) => { dialogs.push(['open', o]); return openAnswer; };
        stub.window.showSaveDialog = async (o) => { dialogs.push(['save', o]); return saveAnswer; };
        stub.window.showQuickPick = async (items, o) => { dialogs.push(['pick', o, items]); return pickAnswer ? pickAnswer(items) : undefined; };
        stub.commands.executeCommand = async (c, a) => { skCmdsRun.push([c, a]); };
        stub.Uri.parse = (s) => ({ raw: s, scheme: 'https' });
        stub.env = { openExternal: async (u) => { opened.push(u); return true; } };
        const reset = () => {
            machine();
            runs.length = 0; answers.length = 0; msgs.length = 0; skCmdsRun.length = 0; dialogs.length = 0; opened.length = 0;
            click.info = click.warn = click.err = undefined;
            openAnswer = saveAnswer = pickAnswer = undefined;
            logged.length = 0;
        };
        const zip = path.join(skDir, 'my-pack.zip');
        const imported = (x) => Object.assign({ ok: true, op: 'import', outcome: 'imported', id: 'my-pack', name: 'My Pack', version: '1.0.0', replaced: '',
            skipped: [], skippedCount: 0, notes: [], notesCount: 0, overlay: 'told' }, x);

        // the exe: the extension's own first, the tool folder's second
        reset();
        const exeAll = sk._exeFor(skExt, skTool);
        have.delete(payloadExe); have.add(toolExe);
        const exeTool = sk._exeFor(skExt, skTool);
        have.add(payloadExe);
        delete reads[payloadLoader];
        const exeNoOwnLoader = sk._exeFor(skExt, skTool);
        reads[payloadLoader] = '# no version in this one\r\n';
        const exeNoOwnVersion = sk._exeFor(skExt, skTool);
        reads[payloadLoader] = loaderText('0.12.1');
        have.clear();
        const exeNone = sk._exeFor(skExt, skTool);
        have.add(toolExe);
        hasLoader = false;
        const exeNoToolLoader = sk._exeFor(skExt, skTool);
        hasLoader = true;
        have.clear(); have.add(exeIn(skTool, '0.12.1'));
        const exeWrongVersion = sk._exeFor(skExt, skTool);
        have.clear(); have.add(payloadExe); have.add(toolExe);
        const exeList = sk._exesFor(skExt, skTool);
        check('skins: each exe there is to run comes with the version its path was built from, the extension\'s own first',
            exeList.length === 2 && exeList[0].exe === payloadExe && exeList[0].version === '0.12.1' && exeList[1].exe === toolExe && exeList[1].version === '0.12.0',
            JSON.stringify(exeList));
        have.clear(); have.add(exeIn(skTool, '0.12.1'));
        const noExe = await sk.importPack(skCtx);
        check('skins: the exe is the payload\'s, then the tool\'s bin, else none - a loader with no readable version gives no candidate, and the version comes out of the loader\'s text',
            exeAll === payloadExe && exeTool === toolExe && exeNoOwnLoader === toolExe && exeNoOwnVersion === toolExe && exeNone === null && exeNoToolLoader === null &&
            exeWrongVersion === null && noExe === 'noExe' && runs.length === 0 && msgs.length === 1 && msgs[0].kind === 'err' &&
            msgs[0].m === 'chatq-overlay.exe was not found - in this extension or in ' + skTool + '\\bin. Run "Chat Manager: Install terminal commands", then try again.',
            [exeAll, exeTool, exeNoOwnLoader, exeNoOwnVersion, exeNone, exeNoToolLoader, exeWrongVersion, noExe].join(' | '));

        // not Windows
        reset();
        sk._io.platform = () => 'darwin';
        const nwI = await sk.importPack(skCtx), nwE = await sk.exportPack(skCtx);
        check('skins: not Windows says so and runs nothing - no dialog, no exe',
            nwI === 'notWindows' && nwE === 'notWindows' && runs.length === 0 && dialogs.length === 0 && msgs.length === 2 &&
            msgs.every(m => m.kind === 'info' && m.m === 'Skin packs are for the Windows overlay; this command runs on Windows only.' && m.b.length === 0),
            nwI + ' ' + nwE + ' ' + msgs.map(m => m.m).join(' | '));

        // no loader in the tool folder
        reset();
        hasLoader = false;
        const nlI = await sk.importPack(skCtx), nlE = await sk.exportPack(skCtx);
        check('skins: no loader says set up first, naming the folder, and runs nothing',
            nlI === 'noLoader' && nlE === 'noLoader' && runs.length === 0 && dialogs.length === 0 && msgs.length === 2 &&
            msgs.every(m => m.kind === 'warn' && m.m === 'Chat Manager is not set up in ' + skTool + ' yet: run "Chat Manager: Install terminal commands" first.'),
            nlI + ' ' + nlE + ' ' + msgs.map(m => m.m).join(' | '));

        // a cancelled picker
        reset();
        openAnswer = undefined;
        const cI1 = await sk.importPack(skCtx);
        openAnswer = [];
        const cI2 = await sk.importPack(skCtx);
        const openOpts = dialogs[0][1];
        const listed = { ok: true, op: 'list', outcome: 'listed', packs: [{ id: 'default', name: 'Default', version: '0.12.1', broken: '', file: 'my-pack.zip', starter: true }] };
        answers.push(json(listed));
        const cE1 = await sk.exportPack(skCtx);
        answers.push(json(listed));
        pickAnswer = (items) => items[0];
        const cE2 = await sk.exportPack(skCtx);
        check('skins: a cancelled picker runs nothing - not the import, and not the export past the list, whether the pack or the place is not chosen',
            cI1 === 'cancelled' && cI2 === 'cancelled' && cE1 === 'cancelled' && cE2 === 'cancelled' && runs.length === 2 &&
            runs.every(r => r[1] === '--skin-list') && msgs.length === 0 &&
            openOpts.canSelectMany === false && openOpts.openLabel === 'Import' && openOpts.title === 'Import a skin pack' &&
            JSON.stringify(openOpts.filters) === '{"Skin pack":["zip"]}', runs.map(r => r.join(' ')).join(' | '));

        // an import, and what the overlay was told
        const wornText = (suffix) => 'Imported "My Pack" 1.0.0 into ' + skSkins + '\\my-pack.' + suffix;
        const sfx = {
            told: ' The overlay is wearing it now.',
            off: ' The overlay is not running; the pack is in its Skin menu (from the overlay\'s tray icon) when it starts.',
            old: ' The overlay that runs now is older and cannot take it by itself: choose Skin > Refresh in its menu (from its tray icon), then pick the pack - or restart the overlay.'
        };
        const toldRes = [];
        for (const o of ['told', 'off', 'old', 'none']) {
            reset();
            openAnswer = [stub.Uri.file(zip)];
            answers.push(json(imported({ overlay: o })));
            const r = await sk.importPack(skCtx);
            toldRes.push(r === 'imported' && runs.length === 1 && runs[0].join('|') === [payloadExe, '--skin-import', skData, zip].join('|') &&
                msgs.length === 1 && msgs[0].kind === 'info' && msgs[0].m === wornText(sfx[o] || '') && msgs[0].b.join() === 'Show pack folder');
        }
        check('skins: import told, off and old say so - the exe run with the data folder and the zip, the pack folder to show, and nothing more for none',
            toldRes.every(Boolean), toldRes.join() + ' / ' + msgs.map(m => m.m).join(' | '));
        // the rest of the sentence: what was left out, the old pack, the notes
        reset();
        openAnswer = [stub.Uri.file(zip)];
        const full = imported({ overlay: 'off', replaced: '.replaced/my-pack-20261102T010203Z', skipped: ['README.md', 'drafts/a.txt', 'moods/idle.webm', 'x.txt', 'y.txt'],
            skippedCount: 25, notes: ['skin my-pack: one', 'skin my-pack: two'], notesCount: 2 });
        answers.push(json(full));
        click.info = 'Show log';
        const rFull = await sk.importPack(skCtx);
        const fullText = wornText(sfx.off) + ' Left out: README.md, drafts/a.txt, moods/idle.webm and 22 more. The one it replaced is kept in ' + skSkins + '\\.replaced\\. 2 note(s) in the log.';
        check('skins: an import says what was left out (three, then how many more), the pack it replaced and its notes; the notes one line each in the log, with Show log to open it',
            rFull === 'imported' && msgs[0].m === fullText && msgs[0].b.join() === 'Show pack folder,Show log' &&
            logged.includes('skins: note: skin my-pack: one') && logged.includes('skins: note: skin my-pack: two') &&
            skCmdsRun.length === 1 && skCmdsRun[0][0] === 'chatManager.showLog', msgs[0].m + ' | ' + JSON.stringify(skCmdsRun));
        check('skins: an empty version is left out with its space, three left out are all named, none left out says nothing',
            sk._importText(imported({ version: '' }), skData) === 'Imported "My Pack" into ' + skSkins + '\\my-pack. The overlay is wearing it now.' &&
            sk._importText(imported({ skipped: ['a', 'b', 'c'], skippedCount: 3 }), skData).endsWith(' Left out: a, b, c.'));
        // Show pack folder
        reset();
        answers.push(json(imported()));
        click.info = 'Show pack folder';
        await sk.importPack(skCtx, zip);
        check('skins: Show pack folder reveals the pack\'s skin.json, and a zip given needs no picker',
            dialogs.length === 0 && skCmdsRun.length === 1 && skCmdsRun[0][0] === 'revealFileInOS' && skCmdsRun[0][1].fsPath === path.join(skSkins, 'my-pack', 'skin.json'), JSON.stringify(skCmdsRun));

        // a pack there already
        const exists = { ok: false, op: 'import', outcome: 'exists', id: 'my-pack', name: 'My Pack', version: '1.0.1', oldName: 'My Pack', oldVersion: '1.0.0' };
        const replaceAsk = (oldV, zipV, same) => 'A skin pack with the id "my-pack" is there already. Now: "My Pack" ' + oldV + '. Zip: "My Pack" ' + zipV + (same ? ' - the same version' : '') +
            '. Replace it? The one there now is kept in ' + skSkins + '\\.replaced\\.';
        reset();
        answers.push(json(exists, 3), json(imported({ version: '1.0.1', replaced: '.replaced/x' })));
        click.warn = 'Replace';
        const exYes = await sk.importPack(skCtx, zip);
        const exYesRuns = runs.map(r => r.slice(1).join(' '));
        const exYesAsk = msgs[0];
        reset();
        answers.push(json(exists, 3), json(imported()));
        const exNo = await sk.importPack(skCtx, zip);
        const exNoRuns = runs.length, exNoMsgs = msgs.length;
        reset();
        answers.push(json(Object.assign({}, exists, { version: '1.0.0' }), 3), json(Object.assign({}, exists, { version: '1.0.0' }), 3));
        click.warn = 'Replace';
        const exLoop = await sk.importPack(skCtx, zip);
        const exLoopRuns = runs.length, exLoopMsgs = msgs.slice();
        reset();
        answers.push(json(Object.assign({}, exists, { version: '', oldVersion: '' }), 3));
        await sk.importPack(skCtx, zip);
        const exEmpty = msgs[0].m;
        check('skins: an existing pack asks Replace (modal, both versions shown) and runs again with --replace; no answer keeps it, with no further message',
            exYes === 'imported' && exYesRuns.join(' | ') === ['--skin-import ' + skData + ' ' + zip, '--skin-import ' + skData + ' ' + zip + ' --replace'].join(' | ') &&
            exYesAsk.kind === 'warn' && exYesAsk.modal && exYesAsk.b.join() === 'Replace' && exYesAsk.m === replaceAsk('1.0.0', '1.0.1', false) &&
            exNo === 'kept' && exNoRuns === 1 && exNoMsgs === 1,
            exYesRuns.join(' | ') + ' / ' + exYesAsk.m + ' / ' + exNoRuns + ' ' + exNoMsgs);
        check('skins: the replace question says the same version, shows an empty one as (no version), and a pack that still exists after Replace is no answer, not a loop',
            exLoop === 'noAnswer' && exLoopRuns === 2 && exLoopMsgs.length === 2 && exLoopMsgs[0].m === replaceAsk('1.0.0', '1.0.0', true) && exLoopMsgs[1].kind === 'err' &&
            exEmpty === replaceAsk('(no version)', '(no version)', false), exLoopMsgs.map(m => m.m).join(' | ') + ' / ' + exEmpty);

        // a refusal
        reset();
        const refusal = { ok: false, op: 'import', outcome: 'refused', error: 'This file is not a .zip, or it is damaged.', help: true, shown: false };
        answers.push(json(refusal, 1));
        click.err = 'Pack format';
        const refHelp = await sk.importPack(skCtx, zip);
        const refMsg = msgs[0], refOpened = opened.slice();
        reset();
        answers.push(json(Object.assign({}, refusal, { help: false, error: 'No data folder at X. Set up Chat Manager first.' }), 1));
        const refPlain = await sk.importPack(skCtx, zip);
        check('skins: a refusal offers Pack format, which opens the format page - and none when the exe offers no help',
            refHelp === 'refused' && refMsg.kind === 'err' && refMsg.m === 'Not imported: This file is not a .zip, or it is damaged.' && refMsg.b.join() === 'Pack format' &&
            refOpened.length === 1 && refOpened[0].raw === sk.FORMAT_URL &&
            sk.FORMAT_URL === 'https://github.com/phal40lax78/cyberdeck-mk5/blob/main/docs/skin-pack.md' &&
            refPlain === 'refused' && msgs.length === 1 && msgs[0].b.length === 0 && msgs[0].m === 'Not imported: No data folder at X. Set up Chat Manager first.' && opened.length === 0,
            refMsg.m + ' | ' + msgs.map(m => m.m).join(' | '));

        // no JSON
        reset();
        answers.push({ code: 0, stdout: 'not json at all\n' });
        const nj1 = await sk.importPack(skCtx, zip);
        answers.push({ code: 101, stdout: '{"x":1}\n' });
        const nj2 = await sk.importPack(skCtx, zip);
        answers.push({ code: 'ENOENT', stdout: '' });
        const nj3 = await sk.importPack(skCtx, zip);
        check('skins: no JSON says the exe may be old - with its exit code; a line with no outcome is no answer, the last line that is one is',
            nj1 === 'noAnswer' && nj2 === 'noAnswer' && nj3 === 'noAnswer' && msgs.length === 3 && msgs.every(m => m.kind === 'err') &&
            msgs[0].m === 'chatq-overlay.exe gave no answer (exit 0). If it is older than this extension, run "Chat Manager: Install terminal commands", then try again.' &&
            / \(exit 101\)\./.test(msgs[1].m) &&
            sk._answerOf('noise\n{"outcome":"a"}\n{"x":1}\r\n').outcome === 'a' && sk._answerOf('') === null && sk._answerOf('[1]\n{"outcome":3}') === null,
            msgs.map(m => m.m).join(' | '));
        // a timeout or a spawn failure is no "older exe": it says what happened
        reset();
        answers.push({ code: 'timeout', stdout: '' });
        const to1 = await sk.importPack(skCtx, zip);
        answers.push({ code: 'ENOENT', stdout: '' });
        const to2 = await sk.importPack(skCtx, zip);
        answers.push({ code: 'timeout', stdout: '' });
        const to3 = await sk.exportPack(skCtx);
        answers.push({ code: 'EACCES', stdout: '' });
        const to4 = await sk.exportPack(skCtx);
        check('skins: a timeout says the import or export took longer than 2 minutes; any other string code says the exe could not be started, with the code and the exe - neither blames an older exe',
            to1 === 'noAnswer' && to2 === 'noAnswer' && to3 === 'noAnswer' && to4 === 'noAnswer' && msgs.length === 4 && msgs.every(m => m.kind === 'err') &&
            msgs[0].m === 'The skin pack import took longer than 2 minutes and was stopped.' &&
            msgs[1].m === 'chatq-overlay.exe could not be started (ENOENT): ' + payloadExe &&
            msgs[2].m === 'The skin pack export took longer than 2 minutes and was stopped.' &&
            msgs[3].m === 'chatq-overlay.exe could not be started (EACCES): ' + payloadExe &&
            !msgs.some(m => /older/.test(m.m)),
            msgs.map(m => m.m).join(' | '));

        // the real run: its options, and what it makes of a failing exit
        {
            const cpMod = require('child_process');
            const realExecFile = cpMod.execFile;
            const seen = [];
            let outcome = [null, '{"outcome":"imported"}\n', ''];
            cpMod.execFile = (exe, args, opts, cb) => { seen.push({ exe, args, opts }); cb(...outcome); };
            let r1, r2, r3;
            try {
                r1 = await realSkIo.run('E', ['a']);
                outcome = [Object.assign(new Error('Command failed'), { code: 3 }), '{"outcome":"exists"}\n', ''];
                r2 = await realSkIo.run('E', ['b']);
                outcome = [Object.assign(new Error('spawn E ENOENT'), { code: 'ENOENT' }), undefined, ''];
                r3 = await realSkIo.run('E', ['c']);
            } finally { cpMod.execFile = realExecFile; }
            check('skins: run passes a 4 MiB maxBuffer, a 2 minute timeout and no window; it resolves a failing exit with its code and stdout, and never rejects',
                seen.length === 3 && seen[0].exe === 'E' && seen[0].args.join() === 'a' && seen[0].opts.maxBuffer === 4 * 1024 * 1024 && seen[0].opts.timeout === 120000 && seen[0].opts.windowsHide === true &&
                r1.code === 0 && r1.stdout === '{"outcome":"imported"}\n' && r2.code === 3 && r2.stdout === '{"outcome":"exists"}\n' && r3.code === 'ENOENT' && r3.stdout === '',
                JSON.stringify([r1, r2, r3]));
        }

        // an export
        const pk = (x) => Object.assign({ id: 'neon', name: 'Neon', version: '1.2.0', broken: '', file: 'neon-1.2.0.zip', starter: false }, x);
        const packs = { ok: true, op: 'list', outcome: 'listed', packs: [pk({ id: 'default', name: 'Default', version: '0.12.1', file: 'my-pack.zip', starter: true }), pk(), pk({ id: 'bad', name: 'Bad', broken: 'skin.json: x', file: 'bad.zip' })] };
        const out = path.join(skDir, 'neon-1.2.0.zip');
        const exported = (x) => Object.assign({ ok: true, op: 'export', outcome: 'exported', from: 'neon', id: 'neon', name: 'Neon', version: '1.2.0', zip: out, files: 12, starter: false }, x);
        reset();
        answers.push(json(packs), json(exported()));
        pickAnswer = (items) => items.find(i => i.label === 'Neon');
        saveAnswer = stub.Uri.file(out);
        const exRes = await sk.exportPack(skCtx);
        const pickDlg = dialogs.find(d => d[0] === 'pick'), saveDlg = dialogs.find(d => d[0] === 'save');
        check('skins: export lists packs that load, the starter row as a starter, saves under the list\'s file name, and runs the export for the id and the place chosen',
            exRes === 'exported' && runs.length === 2 && runs[0].join('|') === [payloadExe, '--skin-list', skData].join('|') &&
            runs[1].join('|') === [payloadExe, '--skin-export', skData, 'neon', out].join('|') &&
            pickDlg[1].title === 'Export a skin pack' && pickDlg[1].placeHolder === 'Which pack?' &&
            pickDlg[2].map(i => i.label + '/' + i.description).join() === 'Default/the built-in - saved as a new pack of your own,Neon/version 1.2.0' &&
            saveDlg[1].defaultUri.fsPath === path.join(require('os').homedir(), 'neon-1.2.0.zip') && saveDlg[1].saveLabel === 'Export' &&
            saveDlg[1].title === 'Export "Neon" as a .zip' && JSON.stringify(saveDlg[1].filters) === '{"Skin pack":["zip"]}' &&
            msgs.length === 1 && msgs[0].kind === 'info' && msgs[0].m === 'Saved ' + out + '.' && msgs[0].b.join() === 'Show in folder',
            runs.map(r => r.join(' ')).join(' | ') + ' / ' + JSON.stringify(pickDlg[2].map(i => i.label)));
        // Default: the starter's own title and file name
        reset();
        answers.push(json(packs), json(exported({ id: 'my-pack', name: 'My Pack', version: '0.1.0', starter: true, from: 'default' }), 0));
        pickAnswer = (items) => items[0];
        saveAnswer = stub.Uri.file(path.join(skDir, 'my-pack.zip'));
        click.info = 'Show in folder';
        await sk.exportPack(skCtx);
        const stSave = dialogs.find(d => d[0] === 'save')[1];
        check('skins: the Default row asks for a new pack - its own title and my-pack.zip - and a starter says its name and id, with Import it, Pack format and Show in folder',
            stSave.title === 'Export Sparky as a new pack - the file name is its name' && stSave.defaultUri.fsPath === path.join(require('os').homedir(), 'my-pack.zip') &&
            msgs[0].m === 'Saved ' + out + ': a new pack, "My Pack" (id my-pack), from the built-in Default. Import it to wear it, then edit it in ' + skSkins +
                '\\my-pack\\ - Pack format says what each file is.' && msgs[0].b.join() === 'Import it,Pack format,Show in folder', msgs[0].m);
        check('skins: Show in folder reveals the zip',
            skCmdsRun.length === 1 && skCmdsRun[0][0] === 'revealFileInOS' && skCmdsRun[0][1].fsPath === out, JSON.stringify(skCmdsRun));
        // Import it: that zip, no picker
        reset();
        answers.push(json(packs), json(exported({ id: 'my-pack', name: 'My Pack', version: '0.1.0', starter: true, from: 'default' })), json(imported({ version: '0.1.0' })));
        pickAnswer = (items) => items[0];
        saveAnswer = stub.Uri.file(path.join(skDir, 'my-pack.zip'));
        click.info = 'Import it';
        const stRes = await sk.exportPack(skCtx);
        check('skins: a starter\'s Import it imports that zip - no picker - and says what the import did',
            stRes === 'exported' && runs.length === 3 && runs[2].join('|') === [payloadExe, '--skin-import', skData, out].join('|') &&
            !dialogs.some(d => d[0] === 'open') && msgs.length === 2 && msgs[1].m === 'Imported "My Pack" 0.1.0 into ' + skSkins + '\\my-pack. The overlay is wearing it now.',
            runs.map(r => r.slice(1).join(' ')).join(' | ') + ' / ' + msgs.map(m => m.m).join(' | '));
        // Pack format from a starter; a refused export; no list
        reset();
        answers.push(json(packs), json(exported({ starter: true })));
        pickAnswer = (items) => items[0];
        saveAnswer = stub.Uri.file(out);
        click.info = 'Pack format';
        await sk.exportPack(skCtx);
        const fmtOpened = opened.map(u => u.raw).join();
        reset();
        answers.push(json(packs), json({ ok: false, op: 'export', outcome: 'refused', error: 'The file name must end in .zip.', help: false, shown: false }, 1));
        pickAnswer = (items) => items[1];
        saveAnswer = stub.Uri.file(out);
        const exRef = await sk.exportPack(skCtx);
        const exRefMsg = msgs.slice();
        reset();
        answers.push({ code: 0, stdout: '' });
        const exNo2 = await sk.exportPack(skCtx);
        check('skins: a starter\'s Pack format opens the format page; a refused export says Not exported with the exe\'s words; a list with no answer is no answer',
            fmtOpened === sk.FORMAT_URL && exRef === 'refused' && exRefMsg.length === 1 && exRefMsg[0].kind === 'err' && exRefMsg[0].m === 'Not exported: The file name must end in .zip.' &&
            exNo2 === 'noAnswer' && msgs.length === 1 && msgs[0].kind === 'err' && dialogs.length === 0, fmtOpened + ' | ' + exRefMsg.map(m => m.m).join(' | '));

        // put back
        Object.assign(sk._io, realSkIo);
        skSetup._findLoader = realFind;
        stub.window.showOpenDialog = realWin.open; stub.window.showSaveDialog = realWin.save; stub.window.showQuickPick = realWin.pick;
        stub.window.showInformationMessage = realWin.info; stub.window.showWarningMessage = realWin.warn; stub.window.showErrorMessage = realWin.err;
        stub.commands.executeCommand = realExec;
        if (realParse) stub.Uri.parse = realParse; else delete stub.Uri.parse;
        if (realEnv) stub.env = realEnv; else delete stub.env;
        for (const k of ['showOpenDialog', 'showSaveDialog', 'showQuickPick', 'showInformationMessage', 'showWarningMessage', 'showErrorMessage']) {
            if (stub.window[k] === undefined) delete stub.window[k];
        }
        delete cfgVals['chatManager.folder'];
        logged.length = 0;
    }

    // maintenance.js: the palette's way to the Maintenance window (spec 3.5).
    // The exe, the files that name it and VS Code's messages are stand-ins;
    // nothing starts.
    {
        const mt = require(path.join(__dirname, '..', 'extension', 'maintenance.js'));
        const mtSk = require(path.join(__dirname, '..', 'extension', 'skins.js'));
        const mtSetup = require(path.join(__dirname, '..', 'extension', 'setup.js'));
        const mDir = path.join(dir, 'ext-maint');
        const mTool = path.join(mDir, 'tool'), mExt = path.join(mDir, 'ext');
        const TRIPLE = 'x86_64-pc-windows-msvc';
        const mPayloadLoader = path.join(mExt, 'payload', mtSetup.LOADER);
        const since = mt.SETTINGS_SINCE;
        const mExeIn = (base, v) => path.join(base, 'bin', v, TRIPLE, 'chatq-overlay.exe');
        const mPayloadExe = mExeIn(path.join(mExt, 'payload'), since);
        const mToolLoader = path.join(mTool, mtSetup.LOADER);
        const mLoaderText = (v) => '$script:ChatVersion = \'' + v + '\'\r\n';
        const mCtx = { extensionPath: mExt, subscriptions: [] };

        const realMt = Object.assign({}, mt._io), realSkIo = Object.assign({}, mtSk._io), realFind = mtSetup._findLoader;
        const realMsg = { info: stub.window.showInformationMessage, warn: stub.window.showWarningMessage, err: stub.window.showErrorMessage };
        cfgVals['chatManager.folder'] = mTool;

        const starts = [], msgs = [];
        let startAnswer = null, hasLoader = true, haveExe = true;
        const reset = () => {
            starts.length = 0; msgs.length = 0; logged.length = 0;
            startAnswer = null; hasLoader = true; haveExe = true;
            mt._io.platform = () => 'win32';
            mt._io.start = async (exe, args) => { starts.push([exe].concat(args)); return startAnswer; };
            mtSk._io.read = (f) => (f === mPayloadLoader ? mLoaderText(since) : null);
            mtSk._io.exists = (f) => haveExe && f === mPayloadExe;
            mtSetup._findLoader = (t) => (hasLoader && t === mTool ? mToolLoader : null);
        };
        const msgOf = (kind) => async (m, ...rest) => { msgs.push({ kind, m, b: rest }); return undefined; };
        stub.window.showInformationMessage = msgOf('info');
        stub.window.showWarningMessage = msgOf('warn');
        stub.window.showErrorMessage = msgOf('err');
        const settleMsgs = () => new Promise(r => setImmediate(r));

        // each command: its page, the exe from the payload, the tool folder as the root
        const got = {};
        for (const [name, page] of [['maintenance', 'export'], ['exportSetup', 'export'], ['importSetup', 'import'], ['checkSetup', 'check'], ['setupView', 'setup'], ['chatHistory', 'history']]) {
            reset();
            const out = await mt.commands[name](mCtx);
            got[name] = out === 'started' && starts.length === 1 && starts[0].join('|') === [mPayloadExe, '--settings', page, '--root', mTool].join('|') &&
                msgs.length === 0 && logged.some(l => l.includes('maintenance: ' + page + ' started'));
        }
        check('maintenance: Maintenance and Export setup open the export page, Import setup the import page, Check setup the check page, Setup view the setup page, Chat history the history page - the extension\'s exe, --root the tool folder, no message',
            got.maintenance && got.exportSetup && got.importSetup && got.checkSetup && got.setupView && got.chatHistory, JSON.stringify(got));

        // not Windows, no loader, no exe: said, and nothing started
        reset();
        mt._io.platform = () => 'darwin';
        const nw = await mt.open(mCtx, 'export');
        await settleMsgs();
        const nwMsgs = msgs.slice(); msgs.length = 0;
        reset();
        hasLoader = false;
        const nl = await mt.open(mCtx, 'export');
        await settleMsgs();
        const nlMsgs = msgs.slice(); msgs.length = 0;
        reset();
        haveExe = false;
        const ne = await mt.open(mCtx, 'import');
        await settleMsgs();
        check('maintenance: not Windows, no loader and no exe each say so - the text of skins.js for the two it shares - and start nothing',
            nw === 'notWindows' && nl === 'noLoader' && ne === 'noExe' && starts.length === 0 &&
            nwMsgs.length === 1 && nwMsgs[0].kind === 'info' && nwMsgs[0].m === mt.texts.notWindows &&
            nlMsgs.length === 1 && nlMsgs[0].kind === 'warn' && nlMsgs[0].m === mtSk.texts.noLoader(mTool) &&
            msgs.length === 1 && msgs[0].kind === 'err' && msgs[0].m === mtSk.texts.noExe(mTool) && msgs[0].b.length === 0,
            [nw, nl, ne].join(' ') + ' ' + JSON.stringify(msgs));

        // an exe that cannot be started
        reset();
        startAnswer = 'EACCES';
        const ns = await mt.open(mCtx, 'export');
        await settleMsgs();
        check('maintenance: an exe that cannot be started says so, with the code and the exe, and logs it',
            ns === 'noStart' && msgs.length === 1 && msgs[0].kind === 'err' && msgs[0].m === 'The Settings window could not be started (EACCES): ' + mPayloadExe &&
            logged.some(l => l.includes('maintenance: export did not start (EACCES)')), JSON.stringify(msgs));

        // an exe too old to know --settings is never handed it
        {
            const newer = '99.0.0', older = '1.6.20';
            const toolExe = mExeIn(mTool, since);
            // own, tool: the version of each one's loader, null where it has no exe
            const gate = async (own, tool) => {
                reset();
                mtSk._io.read = (f) => (f === mPayloadLoader && own ? mLoaderText(own) : f === mToolLoader && tool ? mLoaderText(tool) : null);
                mtSk._io.exists = (f) => (!!own && f === mExeIn(path.join(mExt, 'payload'), own)) || (!!tool && f === mExeIn(mTool, tool));
                const out = await mt.open(mCtx, 'check');
                await settleMsgs();
                return { out, starts: starts.map(a => a.join('|')), msgs: msgs.map(m => m.kind + ': ' + m.m) };
            };
            const argv = (exe) => [exe, '--settings', 'check', '--root', mTool].join('|');
            const gNewer = await gate(newer, null);
            const gToolOnly = await gate(null, since);
            const gOwnOld = await gate(older, since);
            const gOld = await gate(older, null);
            const gBothOld = await gate(null, '1.6.19');
            const refusal = (found) => 'err: The Settings window needs chatq-overlay.exe ' + since + ' or newer; the one found is ' + found + ' - update the tool folder';
            check('maintenance: an exe at or above SETTINGS_SINCE is handed --settings, the tool folder\'s where the extension\'s own is missing or older',
                gNewer.out === 'started' && gNewer.starts[0] === argv(mExeIn(path.join(mExt, 'payload'), newer)) &&
                gToolOnly.out === 'started' && gToolOnly.starts[0] === argv(toolExe) &&
                gOwnOld.out === 'started' && gOwnOld.starts[0] === argv(toolExe),
                JSON.stringify([gNewer, gToolOnly, gOwnOld]));
            check('maintenance: with only an older exe nothing starts, and the refusal names the version needed and the one found',
                gOld.out === 'tooOld' && gOld.starts.length === 0 && gOld.msgs.length === 1 && gOld.msgs[0] === refusal(older) &&
                gBothOld.out === 'tooOld' && gBothOld.starts.length === 0 && gBothOld.msgs[0] === refusal('1.6.19'),
                JSON.stringify([gOld, gBothOld]));
        }

        // the start itself: detached, no stdio, a window, unref'd - and a refusing spawn answers its code
        {
            const cpM = require('child_process');
            const realSpawn = cpM.spawn;
            const seen = [];
            const fake = (ev) => {
                const h = {}; let unref = false;
                const c = { once: (e, f) => { h[e] = f; return c; }, unref: () => { unref = true; }, _h: h, _unref: () => unref };
                seen.push({ c, ev });
                setImmediate(() => h[ev] && h[ev](ev === 'error' ? Object.assign(new Error('spawn'), { code: 'ENOENT' }) : undefined));
                return c;
            };
            cpM.spawn = (exe, args, opts) => { seen[0] = { exe, args, opts }; return fake('spawn'); };
            let spawnOk, spawnErr, spawnThrow;
            try {
                spawnOk = await realMt.start('C:\\x\\chatq-overlay.exe', ['--settings', 'export', '--root', 'C:\\t']);
                const first = seen[0];
                const unrefd = seen.length > 1 && seen[1].c._unref();
                cpM.spawn = () => fake('error');
                spawnErr = await realMt.start('C:\\x\\chatq-overlay.exe', []);
                cpM.spawn = () => { const e = new Error('boom'); e.code = 'EPERM'; throw e; };
                spawnThrow = await realMt.start('C:\\x\\chatq-overlay.exe', []);
                check('maintenance: the window starts detached with no stdio and a window of its own, unref\'d so it outlives VS Code; ENOENT or a throw gives the code, never a rejection',
                    spawnOk === null && first.exe === 'C:\\x\\chatq-overlay.exe' && first.args.join(' ') === '--settings export --root C:\\t' &&
                    first.opts.detached === true && first.opts.stdio === 'ignore' && first.opts.windowsHide === false && unrefd === true &&
                    spawnErr === 'ENOENT' && spawnThrow === 'EPERM', JSON.stringify([spawnOk, spawnErr, spawnThrow, first.opts]));
            } finally { cpM.spawn = realSpawn; }
        }

        // Back up chat history now: not a page. `backup run --root <tool>` is run
        // through execFile and its last line is said in the panel's words.
        {
            const runs = [];
            let runAnswer = { code: 0, stdout: '' }, lastPass = null;
            const run = async (stdout, code) => {
                reset();
                runs.length = 0;
                mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
                mt._io.lastPass = () => lastPass;
                runAnswer = { code: code || 0, stdout };
                const out = await mt.commands.backupHistory(mCtx);
                await settleMsgs();
                return out;
            };
            const line = (o) => 'progress line\r\n' + JSON.stringify({ kind: 'step', step: 'files', done: 1, of: 2 }) + '\r\n' + JSON.stringify(o) + '\r\n';
            const o1 = await run(line({ outcome: 'backedUp', dir: 'E:/Backups/chats', copied: 12, bytes: 3 * 1024 * 1024, kept: 0, gone: 0 }));
            const m1 = msgs.slice(), r1 = runs.slice();
            lastPass = JSON.stringify({ at: '2026-12-11T10:15:00Z', dir: 'E:\\x', outcome: 'backedUp', copied: 1, bytes: 1 });
            const o2 = await run(line({ outcome: 'backedUp', dir: 'E:/Backups/chats', copied: 0, bytes: 0 }));
            const m2 = msgs.slice();
            lastPass = null;
            const o3 = await run(line({ outcome: 'backedUp', copied: 0, bytes: 0 }));
            const m3 = msgs.slice();
            const o4 = await run(line({ outcome: 'partly', copied: 3, failed: [{ path: 'a' }, { path: 'b' }] }), 6);
            const m4 = msgs.slice();
            const o5 = await run(line({ outcome: 'refused', error: 'a backup pass is running' }), 1);
            const m5 = msgs.slice();
            const o6 = await run('not json at all', 'timeout');
            const m6 = msgs.slice();
            check('maintenance: Back up chat history now runs `backup run --root <tool folder>` from the extension\'s exe through execFile, and says the outcome in the panel\'s words - files and size and folder, nothing changed since the pass before, partly, refused, no answer',
                o1 === 'backedUp' && r1.length === 1 && r1[0].join('|') === [mPayloadExe, 'backup', 'run', '--root', mTool].join('|') &&
                m1.length === 1 && m1[0].kind === 'info' && m1[0].m === 'Chat history backed up: 12 files, 3.0 MB to E:\\Backups\\chats.' &&
                o2 === 'backedUp' && m2.length === 1 && m2[0].kind === 'info' && m2[0].m === 'Chat history: nothing changed since 2026-12-11 10:15.' &&
                o3 === 'backedUp' && m3[0].m === 'Chat history: no chats were found to back up.' &&
                o4 === 'partly' && m4[0].kind === 'warn' && m4[0].m === 'Chat history backed up, partly: 2 files could not be copied; see data\\logs\\setup.log.' &&
                o5 === 'refused' && m5[0].kind === 'warn' && m5[0].m === 'Not done: a backup pass is running' &&
                o6 === 'noAnswer' && m6[0].kind === 'warn' && m6[0].m === 'The Maintenance task ended with no answer; see data\\logs\\setup.log.',
                JSON.stringify([o1, r1, m1, o2, m2, o3, m3, o4, m4, o5, m5, o6, m6]));

            // not Windows, no loader, no exe: said, and nothing run
            reset(); runs.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            mt._io.platform = () => 'darwin';
            const bw = await mt.commands.backupHistory(mCtx);
            await settleMsgs();
            const bwMsgs = msgs.slice(); msgs.length = 0;
            reset(); runs.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            hasLoader = false;
            const bl = await mt.commands.backupHistory(mCtx);
            await settleMsgs();
            const blMsgs = msgs.slice(); msgs.length = 0;
            reset(); runs.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            haveExe = false;
            const be = await mt.commands.backupHistory(mCtx);
            await settleMsgs();
            check('maintenance: Back up chat history now off Windows, with no loader or with no exe says so in the same words as the pages and runs nothing',
                bw === 'notWindows' && bl === 'noLoader' && be === 'noExe' && runs.length === 0 &&
                bwMsgs.length === 1 && bwMsgs[0].m === mt.texts.notWindows && blMsgs.length === 1 && blMsgs[0].m === mtSk.texts.noLoader(mTool) &&
                msgs.length === 1 && msgs[0].m === mtSk.texts.noExe(mTool), JSON.stringify([bw, bl, be, runs, bwMsgs, blMsgs, msgs]));

            // the real run: execFile, piped, no window of its own
            const cpM = require('child_process');
            const realExec = cpM.execFile;
            let seen = null;
            cpM.execFile = (exe, args, opts, cb) => { seen = { exe, args, opts }; setImmediate(() => cb(null, '{"outcome":"backedUp","copied":0}\n')); };
            let real;
            try { real = await realMt.run('C:\\x\\chatq-overlay.exe', ['backup', 'run', '--root', 'C:\\t']); } finally { cpM.execFile = realExec; }
            cpM.execFile = (exe, args, opts, cb) => setImmediate(() => cb(Object.assign(new Error('x'), { code: 6 }), '{"outcome":"partly"}\n'));
            let real6;
            try { real6 = await realMt.run('x', []); } finally { cpM.execFile = realExec; }
            check('maintenance: the run is execFile with a hidden window and its stdout read, and a non-zero exit still gives the outcome line and the code',
                seen && seen.args.join(' ') === 'backup run --root C:\\t' && seen.opts.windowsHide === true && real.code === 0 && real.stdout.includes('backedUp') &&
                real6.code === 6 && real6.stdout.includes('partly'), JSON.stringify([seen, real, real6]));
        }

        // Token saver (step 6): a quick pick of Off, Warn and Deny, then `hook saver
        // <mode> --root <tool>` through execFile, the answer in spec 3.3's words.
        {
            const runs = [], picks = [];
            let runAnswer = { code: 0, stdout: '' }, choice = null, chosenFile = null;
            const go = async (mode, stdout, code) => {
                reset();
                runs.length = 0; picks.length = 0;
                mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
                mt._io.choices = () => chosenFile;
                mt._io.pick = async (items, options) => { picks.push({ items, options }); return mode === null ? undefined : items.find(i => i.mode === mode); };
                runAnswer = { code: code || 0, stdout };
                const out = await mt.commands.tokenSaver(mCtx);
                await settleMsgs();
                return out;
            };
            const line = (o) => 'progress\r\n' + JSON.stringify({ kind: 'step', step: 'plugin', done: 0, of: 1 }) + '\r\n' + JSON.stringify(o) + '\r\n';
            chosenFile = JSON.stringify({ format: 1, tokenSaver: 'warn' });
            const s1 = await go('deny', line({ outcome: 'saver', mode: 'deny', plugin: 'installed', say: 'x' }));
            const m1 = msgs.slice(), r1 = runs.slice(), p1 = picks.slice();
            const s2 = await go('warn', line({ outcome: 'saver', mode: 'warn', plugin: 'unchanged', say: 'x' }));
            const m2 = msgs.slice();
            const s3 = await go('off', line({ outcome: 'saver', mode: 'off', plugin: 'removed', say: 'x' }));
            const m3 = msgs.slice();
            const s4 = await go('warn', line({ outcome: 'refused', error: 'claude is not on PATH - your choice (warn) is saved, and Check shows the difference' }), 1);
            const m4 = msgs.slice();
            const s5 = await go('deny', 'not json at all', 'timeout');
            const m5 = msgs.slice();
            const s6 = await go('warn', line({ outcome: 'saver', mode: 'warn', plugin: 'updated', say: 'x' }));
            const m6 = msgs.slice();
            // the pick is dismissed: nothing run, nothing said
            const s7 = await go(null, '');
            const m7 = msgs.slice(), r7 = runs.slice();
            // no choices file at all: Off is the current one
            chosenFile = null;
            await go(null, '');
            const pNone = picks.slice();
            const marked = (p) => p.items.map(i => i.label + (i.description ? '(' + i.description + ')' : '')).join(',');
            check('maintenance: Token saver is a quick pick of Off, Warn and Deny - the one in choices.json marked current, each item\'s detail the menu radio\'s tip - then `hook saver <mode> --root <tool folder>` from the extension\'s exe through execFile',
                p1.length === 1 && marked(p1[0]) === 'Off,Warn(current),Deny' && pNone.length === 1 && marked(pNone[0]) === 'Off(current),Warn,Deny' &&
                p1[0].items.every((i, k) => i.detail === mt.SAVER_CHOICES[k].tip) && p1[0].items[0].detail === 'Waits run as the model writes them' &&
                p1[0].options.title === 'Token saver' &&
                r1.length === 1 && r1[0].join('|') === [mPayloadExe, 'hook', 'saver', 'deny', '--root', mTool].join('|'),
                JSON.stringify([p1, pNone, r1]));
            check('maintenance: Token saver says its answer in spec 3.3\'s words - new chats have it after an install or an update, taken at once when unchanged, off, a refusal as Not done, no answer',
                s1 === 'saver' && m1.length === 1 && m1[0].kind === 'info' && m1[0].m === 'Token saver: Deny. New chats have it; chats open now after Reload Window.' &&
                s2 === 'saver' && m2[0].kind === 'info' && m2[0].m === 'Token saver: Warn. Chats that have it take this at once.' &&
                s3 === 'saver' && m3[0].kind === 'info' && m3[0].m === 'Token saver off. Chats that have it stop at once; it leaves new chats.' &&
                s4 === 'refused' && m4[0].kind === 'warn' && m4[0].m === 'Not done: claude is not on PATH - your choice (warn) is saved, and Check shows the difference' &&
                s5 === 'noAnswer' && m5[0].kind === 'warn' && m5[0].m === 'The Maintenance task ended with no answer; see data\\logs\\setup.log.' &&
                s6 === 'saver' && m6[0].m === 'Token saver: Warn. New chats have it; chats open now after Reload Window.',
                JSON.stringify([s1, m1, s2, m2, s3, m3, s4, m4, s5, m5, s6, m6]));
            check('maintenance: a dismissed Token saver pick runs nothing and says nothing',
                s7 === 'cancelled' && r7.length === 0 && m7.length === 0, JSON.stringify([s7, r7, m7]));

            // not Windows, no loader, no exe: said, nothing picked, nothing run
            reset(); runs.length = 0; picks.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            mt._io.pick = async (items) => { picks.push(items); return items[1]; };
            mt._io.platform = () => 'darwin';
            const tw = await mt.commands.tokenSaver(mCtx);
            await settleMsgs();
            const twMsgs = msgs.slice(); msgs.length = 0;
            reset(); runs.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            mt._io.pick = async (items) => { picks.push(items); return items[1]; };
            hasLoader = false;
            const tl = await mt.commands.tokenSaver(mCtx);
            await settleMsgs();
            const tlMsgs = msgs.slice(); msgs.length = 0;
            reset(); runs.length = 0;
            mt._io.run = async (exe, args) => { runs.push([exe].concat(args)); return runAnswer; };
            mt._io.pick = async (items) => { picks.push(items); return items[1]; };
            haveExe = false;
            const te = await mt.commands.tokenSaver(mCtx);
            await settleMsgs();
            check('maintenance: Token saver off Windows, with no loader or with no exe says so in the same words as the pages and picks and runs nothing',
                tw === 'notWindows' && tl === 'noLoader' && te === 'noExe' && runs.length === 0 && picks.length === 0 &&
                twMsgs.length === 1 && twMsgs[0].m === mt.texts.notWindows && tlMsgs.length === 1 && tlMsgs[0].m === mtSk.texts.noLoader(mTool) &&
                msgs.length === 1 && msgs[0].m === mtSk.texts.noExe(mTool), JSON.stringify([tw, tl, te, runs, picks, twMsgs, tlMsgs, msgs]));

            // the default readers: the choices file as it is on disk, the quick pick VS Code's
            const toolData = path.join(mTool, 'data', 'setup');
            fs.mkdirSync(toolData, { recursive: true });
            fs.writeFileSync(path.join(toolData, 'choices.json'), '{"format":1,"tokenSaver":"deny"}');
            const readBack = realMt.choices(mTool), readNone = realMt.choices(path.join(mDir, 'nowhere'));
            let shown = null;
            const realQp = stub.window.showQuickPick;
            stub.window.showQuickPick = async (items, options) => { shown = { items, options }; return items[2]; };
            let pickedBack;
            try { pickedBack = await realMt.pick([{ label: 'a' }, { label: 'b' }, { label: 'c' }], { title: 't' }); } finally { stub.window.showQuickPick = realQp; if (realQp === undefined) delete stub.window.showQuickPick; }
            check('maintenance: Token saver reads data/setup/choices.json of the tool folder (null when none) and the pick is VS Code\'s showQuickPick',
                JSON.parse(readBack).tokenSaver === 'deny' && readNone === null && shown && shown.items.length === 3 && shown.options.title === 't' && pickedBack.label === 'c',
                JSON.stringify([readBack, readNone, shown, pickedBack]));
        }

        // put back
        Object.assign(mt._io, realMt);
        Object.assign(mtSk._io, realSkIo);
        mtSetup._findLoader = realFind;
        stub.window.showInformationMessage = realMsg.info; stub.window.showWarningMessage = realMsg.warn; stub.window.showErrorMessage = realMsg.err;
        for (const k of ['showInformationMessage', 'showWarningMessage', 'showErrorMessage']) {
            if (stub.window[k] === undefined) delete stub.window[k];
        }
        delete cfgVals['chatManager.folder'];
        logged.length = 0;
    }

    // --- the colour theme, for the overlay's "VS Code" theme -------------------
    {
        const th = ext._theme;
        const J = JSON.stringify;

        const jsonc = th.parseJsonc('\uFEFF// head\n{ "a": "//x /* y */", /* c\n */ "b": ["q,]", "r\\",}",], "c": { "d": 1, // e\n }, }');
        check('theme: JSON with a BOM, comments and trailing commas is read, and what looks like either inside a string stays',
            J(jsonc) === J({ a: '//x /* y */', b: ['q,]', 'r",}'], c: { d: 1 } }), J(jsonc));
        check('theme: vscode.ColorThemeKind\'s numbers are the four kinds', [1, 2, 3, 4].map(th.kindOf).join() === 'light,dark,hc-dark,hc-light', [1, 2, 3, 4].map(th.kindOf).join());

        const T = (id, uiTheme, label) => ({ id, uiTheme, label: label || id, file: id + '.json' });
        const all = [T('Dark Modern', 'vs-dark'), T('Light Modern', 'vs'), T('Default High Contrast', 'hc-black', 'Dark High Contrast'),
            T('Default High Contrast Light', 'hc-light', 'Light High Contrast'), T('mono-id', 'vs-dark', 'Monokai'),
            T('other', 'vs-dark', 'Abyss'), T('Abyss', 'vs-dark', 'the deep')];
        const conf = (x) => Object.assign({ colorTheme: 'Dark Modern', preferredDark: 'Monokai', preferredLight: 'Light Modern',
            preferredHC: 'Default High Contrast', preferredHCLight: 'Default High Contrast Light', autoDetect: false }, x);
        const picked = (kind, x, list) => { const t = th.pickTheme(kind, conf(x), list || all); return t ? t.id : null; };
        const p1 = [picked('dark'), picked('dark', { colorTheme: 'Monokai' }), picked('dark', { colorTheme: 'Abyss' }), picked('dark', { colorTheme: 'Default Dark Modern' }),
            picked('hc-dark', { colorTheme: 'Default High Contrast' })];
        check('theme: the colour theme named by id before any label, or by the id it had with "Default " in front',
            p1.join() === 'Dark Modern,mono-id,Abyss,Dark Modern,Default High Contrast', p1.join());
        const p2 = [picked('dark', { autoDetect: true }), picked('light', { autoDetect: true }), picked('light'), picked('hc-dark'), picked('hc-light'),
            picked('dark', { colorTheme: 'gone', preferredDark: 'gone too' })];
        check('theme: with autoDetect on the preferred theme of the kind first, off the colour theme first; one of another kind passed over (high contrast switched by itself); none is null',
            J(p2) === J(['mono-id', 'Light Modern', 'Light Modern', 'Default High Contrast', 'Default High Contrast Light', null]), J(p2));
        const looked = (kind, x) => th.previewing(kind, conf(x), all);
        const p3 = [looked('light'), looked('dark', { colorTheme: 'Light Modern' }), looked('dark', { colorTheme: 'Default High Contrast' }), looked('light', { colorTheme: 'Default Dark Modern' })];
        const p4 = [looked('dark'), looked('dark', { colorTheme: 'gone' }), looked('light', { autoDetect: true }), looked('hc-dark'), looked('hc-light')];
        check('theme: dark or light drawn while the settings name a theme of another kind is a preview; not one of its own kind, one no extension contributes, nor what the OS may have switched - autoDetect on, or high contrast',
            p3.every(x => x === true) && p4.every(x => x === false), J(p3) + ' ' + J(p4));

        const files = {};
        const at = (...n) => path.join(path.resolve('/themes'), ...n);
        const readFile = (f) => { if (!(f in files)) throw new Error('ENOENT ' + f); return files[f]; };
        const read = (name) => th.readTheme(at(name), readFile);
        files[at('hc.json')] = '{ "name": "hc", "colors": { "editor.background": "#000000", "editor.foreground": "#FFFFFF" }, "tokenColors": [] }';
        files[at('top.json')] = '{ "include": "./sub/mid.json", "colors": { "a": "#111111", "gone": "default" } }';
        files[at('sub', 'mid.json')] = '{ "include": "../base.json", "colors": { "a": "#222222", "b": "#222222" } } // trailing';
        files[at('base.json')] = '{ "colors": { "a": "#333333", "b": "#333333", "c": "#333333", "gone": "#333333" } }';
        check('theme: a theme file\'s colours, and its include chain\'s under them - relative to each file, the including one winning, "default" taking one out',
            J(read('hc.json')) === J({ 'editor.background': '#000000', 'editor.foreground': '#FFFFFF' }) &&
            J(read('top.json')) === J({ a: '#111111', b: '#222222', c: '#333333' }), J([read('hc.json'), read('top.json')]));
        files[at('loop.json')] = '{ "include": "loop2.json", "colors": { "a": "#111111" } }';
        files[at('loop2.json')] = '{ "include": "loop.json", "colors": { "b": "#222222" } }';
        for (let i = 0; i < 13; i++) files[at('d' + i + '.json')] = J({ include: 'd' + (i + 1) + '.json', colors: { ['c' + i]: '#000000' } });
        const deep = Object.keys(read('d0.json') || {}).length;
        check('theme: an include loop ends, and a chain is followed 10 deep',
            J(read('loop.json')) === J({ b: '#222222', a: '#111111' }) && deep === 11, J(read('loop.json')) + ' ' + deep);
        files[at('x.tmTheme')] = '{ "colors": {} }';
        files[at('bad.json')] = '{ "colors": ';
        files[at('bare.json')] = '{ "tokenColors": [] }';
        files[at('lost.json')] = '{ "include": "nowhere.json", "colors": { "a": "#111111" } }';
        const nulls = ['x.tmTheme', 'none.json', 'bad.json', 'bare.json', 'lost.json'].map(read);
        check('theme: not .json, unreadable, unparsable, no colors anywhere in the chain, or an include that fails: null',
            nulls.every(v => v === null), J(nulls));

        const under = { a: '#000000', b: '#000000', keep: '#000000' };
        const custom = {
            a: '#111111', b: 'default', n: 3,
            '[Other]': { keep: '#999999' }, '[Abyss]': { c: '#222222' }, '[Nope][Abyss]': { d: '#333333' },
            '[*yss]': { e: '#444444' }, '[Aby*]': { f: '#555555' }, '[*by*]': { g: '#666666' }, '[Abyss Light]': { keep: '#999999' }
        };
        const custd = th.customise(under, custom, 'Abyss');
        check('theme: colorCustomizations - the plain ones, then the [Name] blocks that name it: several names, * at either end; "default" takes a colour out; nothing set changes nothing',
            J(custd) === J({ a: '#111111', keep: '#000000', c: '#222222', d: '#333333', e: '#444444', f: '#555555', g: '#666666' }) &&
            under.a === '#000000' && under.b === '#000000' && J(th.customise(under, undefined, 'Abyss')) === J(under), J(custd));

        const hcDark = th.resolve('hc-dark', 'Default High Contrast', read('hc.json'));
        check('theme: a high contrast theme of two colours takes VS Code\'s own for the rest - contrastBorder the border too',
            J(hcDark) === J({ background: '#000000', foreground: '#FFFFFF', surface: '#0C141F', contrastBorder: '#6FC3DF', border: '#6FC3DF', accent: '#F38518', hover: '#FFFFFF1A', input: '#000000' }), J(hcDark));
        const bare = ['dark', 'light', 'hc-light'].map(k => th.resolve(k, 'n', {}));
        check('theme: VS Code\'s defaults by kind - no contrastBorder outside high contrast, the border there panel.border\'s',
            J(bare) === J([
                { background: '#1E1E1E', foreground: '#BBBBBB', surface: '#252526', border: '#80808059', accent: '#007FD4', hover: '#2A2D2E', input: '#3C3C3C' },
                { background: '#FFFFFF', foreground: '#333333', surface: '#F3F3F3', border: '#80808059', accent: '#0090F1', hover: '#F0F0F0', input: '#FFFFFF' },
                { background: '#FFFFFF', foreground: '#292929', surface: '#FFFFFF', contrastBorder: '#0F4A85', border: '#0F4A85', accent: '#006BBD', hover: '#0F4A851A', input: '#FFFFFF' }
            ]), J(bare));
        const mono = th.resolve('dark', 'Monokai', { 'editor.background': '#272822', foreground: '#f8f8f2', 'widget.border': '#414339', 'panel.border': '#000000', 'input.background': '#414339' });
        check('theme: a theme like Monokai - foreground where editor.foreground is not set, widget.border before panel.border, the default accent with no focusBorder',
            mono.foreground === '#f8f8f2' && mono.border === '#414339' && mono.accent === '#007FD4' && mono.input === '#414339' && !('contrastBorder' in mono) &&
            th.resolve('dark', 'n', { 'panel.border': '#123456', 'editor.foreground': '#111111', foreground: '#222222' }).border === '#123456' &&
            th.resolve('dark', 'n', { 'editor.foreground': '#111111', foreground: '#222222' }).foreground === '#111111', J(mono));
        const clear = ['#00000000', '#0000'].map(c => th.resolve('dark', 'n', { contrastBorder: c, 'widget.border': '#414339' }));
        check('theme: a contrastBorder with no alpha is none - the border stays the widget\'s',
            clear.every(c => c.border === '#414339' && !('contrastBorder' in c)), J(clear));

        // the wiring: a stubbed vscode, a theme extension and a tool folder of its own
        const sbx = path.join(__dirname, '.sandbox', 'ext-theme');
        fs.rmSync(sbx, { recursive: true, force: true });
        const tool = path.join(sbx, 'tool'), pack = path.join(sbx, 'pack');
        fs.mkdirSync(tool, { recursive: true });
        fs.mkdirSync(path.join(pack, 'themes'), { recursive: true });
        fs.writeFileSync(path.join(pack, 'themes', 'hc.json'), files[at('hc.json')]);
        fs.writeFileSync(path.join(pack, 'themes', 'mono.json'), '// Monokai\n{ "colors": { "editor.background": "#272822", "editor.foreground": "#f8f8f2", }, }');
        const realSettle = ext._timing.themeSettle, realState = stub.window.state.focused;
        const realWarn = stub.window.showWarningMessage, realInfo = stub.window.showInformationMessage, realExec = stub.commands.executeCommand;
        ext._timing.themeSettle = 5;
        cfgVals['chatManager.folder'] = tool;
        cfgVals['workbench.colorTheme'] = 'Default High Contrast';
        stub.extensions.all = [{ packageJSON: {} }, {
            extensionPath: pack, packageJSON: { contributes: { themes: [
                { id: 'Default High Contrast', uiTheme: 'hc-black', path: './themes/hc.json' },
                { label: 'Monokai', uiTheme: 'vs-dark', path: './themes/mono.json' }] } }
        }];
        let onTheme = null, onConf = null, onFocus = null;
        const noEvents = { subscriptions: [] };
        ext._watchTheme(noEvents);
        check('theme: a host with no colour theme to ask is passed by', noEvents.subscriptions.length === 0 && ext._themeIo.timer === null);
        stub.window.activeColorTheme = { kind: 3 };
        stub.window.onDidChangeActiveColorTheme = (fn) => { onTheme = fn; return { dispose() { } }; };
        stub.workspace.onDidChangeConfiguration = (fn) => { onConf = fn; return { dispose() { } }; };
        stub.window.onDidChangeWindowState = (fn) => { onFocus = fn; return { dispose() { } }; };
        const conf1 = (key) => ({ affectsConfiguration: (k) => k === key });
        const settled = () => new Promise(r => setTimeout(r, 60));
        const tf = path.join(tool, 'data', 'vscode-theme.json');
        const onDisk = () => (fs.existsSync(tf) ? fs.readFileSync(tf, 'utf8') : '');
        const long = new Date(2020, 0, 1);
        try {
            stub.window.state.focused = true;
            logged.length = 0;
            const ctx = { subscriptions: [] };
            ext._watchTheme(ctx);
            const before = onDisk();
            await settled();
            const first = onDisk();
            check('theme: at activation, soon after, the focused window writes data/vscode-theme.json of the theme',
                before === '' && ext._themeFile() === tf && typeof onTheme === 'function' && typeof onConf === 'function' && typeof onFocus === 'function' &&
                first === J({ v: 1, kind: 'hc-dark', name: 'Default High Contrast', colors: hcDark }) && !fs.existsSync(tf + '.tmp') &&
                logged.includes("theme: hc-dark 'Default High Contrast'"), first + ' | ' + logged.join(' | '));
            fs.utimesSync(tf, long, long);
            onFocus(); onTheme();
            await settled();
            check('theme: what the file says already is not written again - the focus going between windows of one theme writes nothing',
                onDisk() === first && fs.statSync(tf).mtimeMs === long.getTime(), String(fs.statSync(tf).mtimeMs));
            stub.window.state.focused = false;
            stub.window.activeColorTheme = { kind: 2 };
            cfgVals['workbench.colorTheme'] = 'Monokai';
            onTheme(); onConf(conf1('workbench.colorTheme')); onFocus();
            await settled();
            check('theme: an unfocused window leaves the file as it is', onDisk() === first, onDisk());
            stub.window.state.focused = true;
            onFocus();
            await settled();
            const monoSaid = JSON.parse(onDisk());
            check('theme: the window gaining the focus writes its theme',
                monoSaid.kind === 'dark' && monoSaid.name === 'Monokai' && monoSaid.colors.background === '#272822' && monoSaid.colors.accent === '#007FD4', onDisk());
            // the theme list: a light one looked at, then left; then one picked,
            // its setting changing before the theme does, and after
            const mono = onDisk();
            stub.window.activeColorTheme = { kind: 1 };
            onTheme();
            await settled();
            const lookedAt = onDisk();
            stub.window.activeColorTheme = { kind: 2 };
            onTheme();
            await settled();
            const leftAlone = onDisk();
            cfgVals['workbench.colorTheme'] = 'Default High Contrast';
            onConf(conf1('workbench.colorTheme'));
            await settled();
            const early = onDisk();
            stub.window.activeColorTheme = { kind: 3 };
            onTheme();
            await settled();
            const settingFirst = onDisk();
            stub.window.activeColorTheme = { kind: 2 };
            onTheme();
            await settled();
            const unpicked = onDisk();
            cfgVals['workbench.colorTheme'] = 'Monokai';
            onConf(conf1('workbench.colorTheme'));
            await settled();
            check('theme: one of another kind only looked at in the theme list leaves the file as it is; a pick writes it, whichever of setting and theme changes first',
                lookedAt === mono && leftAlone === mono && early === mono && settingFirst === first && unpicked === first && onDisk() === mono,
                [lookedAt, leftAlone, early, settingFirst, unpicked, onDisk()].join(' | '));
            cfgVals['workbench.colorCustomizations'] = { '[Monokai]': { focusBorder: '#99947c' } };
            onConf(conf1('editor.fontSize'));
            await settled();
            const unrelated = JSON.parse(onDisk()).colors.accent;
            onConf(conf1('workbench.colorCustomizations'));
            await settled();
            check('theme: a change of the colour settings rewrites it, another setting\'s looks at nothing',
                unrelated === '#007FD4' && JSON.parse(onDisk()).colors.accent === '#99947c', unrelated + ' | ' + onDisk());
            delete cfgVals['workbench.colorCustomizations'];
            stub.window.state.focused = false;
            fs.rmSync(tf);
            onTheme();
            await settled();
            check('theme: an unfocused window writes where there is no file yet', onDisk() !== '' && JSON.parse(onDisk()).name === 'Monokai', onDisk());
            stub.window.state.focused = true;
            cfgVals['workbench.colorTheme'] = 'Not Installed';
            onConf(conf1('workbench.colorTheme'));
            await settled();
            check('theme: a name no extension contributes: the kind and the name alone, no colours',
                onDisk() === J({ v: 1, kind: 'dark', name: 'Not Installed' }), onDisk());
            for (const x of ctx.subscriptions) x.dispose();
            fs.rmSync(tf);
            onTheme(); onFocus();
            await settled();
            check('theme: the window gone, nothing more is written', !fs.existsSync(tf) && ext._themeIo.timer === null, onDisk());
            fs.rmSync(tool, { recursive: true, force: true });
            logged.length = 0;
            ext._watchTheme(ctx);
            await settled();
            check('theme: no tool folder - nothing written, no folder made', !fs.existsSync(tool), logged.join(' | '));
            // Uninstall everything stops it, and it writes nothing while that runs
            stub.window.showWarningMessage = async (m, o, ...b) => b[0];
            stub.window.showInformationMessage = async () => undefined;
            stub.commands.executeCommand = async () => { };
            const gone = await ext._uninstallAll({ subscriptions: [] });
            const stopped = ext._themeIo.off;
            fs.mkdirSync(tool, { recursive: true });
            ext._watchTheme(ctx);
            await settled();
            check('theme: Uninstall everything stops the look, and none writes while it is under way',
                gone === 'removed' && stopped === true && !fs.existsSync(tf), gone + ' ' + stopped + ' ' + onDisk());
        } finally {
            ext._forgetUninstalling();
            ext._stopTheme();
            ext._timing.themeSettle = realSettle;
            stub.window.state.focused = realState;
            stub.window.showWarningMessage = realWarn; stub.window.showInformationMessage = realInfo; stub.commands.executeCommand = realExec;
            delete stub.window.activeColorTheme;
            delete stub.window.onDidChangeActiveColorTheme;
            delete stub.workspace.onDidChangeConfiguration;
            delete stub.window.onDidChangeWindowState;
            delete stub.extensions.all;
            delete cfgVals['chatManager.folder'];
            delete cfgVals['workbench.colorTheme'];
            delete cfgVals['workbench.colorCustomizations'];
            logged.length = 0;
        }
    }

    try { fs.unlinkSync(file); } catch (e) { }
    try { fs.unlinkSync(ofile); } catch (e) { }
    delete process.env.CLAUDE_CONFIG_DIR;
    console.log('');
    console.log('  ' + (total - failed) + ' passed, ' + failed + ' failed');
    summed = true;
    process.exit(failed);
})();
