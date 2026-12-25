// Maintenance from the command palette (docs/maintenance-spec.md 3.5). Each
// page command opens a Maintenance page of chatq-overlay.exe's Settings
// window, `--settings <page> --root <tool folder>`, detached - the window
// outlives VS Code: Import refuses while VS Code runs, and the user closes it
// from there. The window and what it does are the exe's; this file finds an
// exe new enough to know `--settings` (skins.js's exesFor), starts it and says
// why when it cannot.
//
// Back up chat history now is no page: the exe's `backup run --root <tool
// folder>` is run with execFile (piped stdio, as skins.js runs its verbs) and
// its one outcome line is said in a notification (spec 3.3's words).
//
// Token saver is no page either: a quick pick of Off, Warn and Deny, then the
// exe's `hook saver <mode> --root <tool folder>` through execFile, its outcome
// said in a notification (spec 3.3's words).
//
// Windows only, as skins.js: no `when` clause on the commands, since with
// extensionKind ui `isWindows` would describe a remote window's machine - the
// command answers texts.notWindows instead.
const fs = require('fs');
const path = require('path');
const cp = require('child_process');
const setup = require('./setup');
const skins = require('./skins');

// lazily: the tests load this file with the vscode module stubbed out
function vs() { return require('vscode'); }
// extension.js, loaded by the time anything here runs
function ext() { return require('./extension'); }
function log(s) { ext()._log(s); }

const texts = {
    notWindows: 'Maintenance is for the Windows overlay; this command runs on Windows only.',
    // the two it shares with the skin commands: the same words
    noLoader: skins.texts.noLoader,
    noExe: skins.texts.noExe,
    noStart: (code, exe) => 'The Settings window could not be started (' + code + '): ' + exe,
    tooOld: (need, found) => 'The Settings window needs chatq-overlay.exe ' + need + ' or newer; the one found is ' + found + ' - update the tool folder',
    // a pass's words (spec 3.3)
    backedUp: (n, size, dir) => 'Chat history backed up: ' + n + (n === 1 ? ' file, ' : ' files, ') + size + ' to ' + dir + '.',
    nothingChanged: (since) => since ? 'Chat history: nothing changed since ' + since + '.' : 'Chat history: no chats were found to back up.',
    partly: (n) => 'Chat history backed up, partly: ' + n + (n === 1 ? ' file' : ' files') + ' could not be copied; see data\\logs\\setup.log.',
    notDone: (error) => 'Not done: ' + error,
    noAnswer: 'The Maintenance task ended with no answer; see data\\logs\\setup.log.',
    // the token saver's (spec 3.3; saver.rs words)
    saverTitle: 'Token saver',
    saverNew: (mode) => 'Token saver: ' + mode + '. New chats have it; chats open now after Reload Window.',
    saverNow: (mode) => 'Token saver: ' + mode + '. Chats that have it take this at once.',
    saverOff: 'Token saver off. Chats that have it stop at once; it leaves new chats.'
};

// The first release whose exe takes `--settings`: an older one dies on it with
// no window and no word, so it is never handed it.
const SETTINGS_SINCE = '1.6.26';

// the page each command opens
const PAGES = {
    maintenance: 'export',
    exportSetup: 'export',
    importSetup: 'import',
    checkSetup: 'check',
    setupView: 'setup',
    chatHistory: 'history'
};

// What the tests replace: the platform, and the start of the window - which
// never throws, and answers null when it started, else why not - and the run
// of a verb (never rejects: its code, a number or why there was none, and its
// stdout) and the text of the file of the last pass (null when none).
const io = {
    platform: () => process.platform,
    run: (exe, args) => new Promise(resolve => {
        cp.execFile(exe, args, { timeout: 10 * 60 * 1000, windowsHide: true, maxBuffer: 4 * 1024 * 1024 }, (err, stdout) => {
            const code = !err ? 0 : (typeof err.code === 'number' ? err.code : (err.killed ? 'timeout' : String(err.code || err.message)));
            resolve({ code, stdout: String(stdout || '') });
        });
    }),
    lastPass: (tool) => { try { return fs.readFileSync(path.join(tool, 'data', 'setup', 'backup-last.json'), 'utf8'); } catch (e) { return null; } },
    // the text of the choices file (null when none), and a quick pick: the
    // item picked, or undefined
    choices: (tool) => { try { return fs.readFileSync(path.join(tool, 'data', 'setup', 'choices.json'), 'utf8'); } catch (e) { return null; } },
    pick: (items, options) => Promise.resolve(vs().window.showQuickPick(items, options)),
    start: (exe, args) => new Promise(resolve => {
        try {
            const child = cp.spawn(exe, args, { detached: true, stdio: 'ignore', windowsHide: false });
            child.once('error', e => resolve(String((e && (e.code || e.message)) || e)));
            // an exe that cannot be started says so at once; one that can has
            // no more to say to us
            child.once('spawn', () => { child.unref(); resolve(null); });
        } catch (e) { resolve(String((e && (e.code || e.message)) || e)); }
    })
};

// A message nobody has to answer: shown, not waited on.
function say(kind, text) {
    try { Promise.resolve(vs().window[kind](text)).catch(() => { }); } catch (e) { }
}

// Opens the Settings window on a Maintenance page. Never throws; the outcome
// is notWindows, noLoader, noExe, tooOld, noStart or started.
async function open(context, page) {
    try {
        if (io.platform() !== 'win32') { say('showInformationMessage', texts.notWindows); return 'notWindows'; }
        const tool = ext()._toolFolder();
        if (!setup._findLoader(tool)) { say('showWarningMessage', texts.noLoader(tool)); return 'noLoader'; }
        const found = skins._exesFor(context && context.extensionPath, tool);
        if (!found.length) { say('showErrorMessage', texts.noExe(tool)); return 'noExe'; }
        const fit = found.find(c => setup._compareVersions(c.version, SETTINGS_SINCE) >= 0);
        if (!fit) {
            log('maintenance: ' + page + ' not started, chatq-overlay.exe ' + found[0].version + ' is older than ' + SETTINGS_SINCE);
            say('showErrorMessage', texts.tooOld(SETTINGS_SINCE, found[0].version));
            return 'tooOld';
        }
        const exe = fit.exe;
        const why = await io.start(exe, ['--settings', page, '--root', tool]);
        if (why !== null) {
            log('maintenance: ' + page + ' did not start (' + why + '): ' + exe);
            say('showErrorMessage', texts.noStart(why, exe));
            return 'noStart';
        }
        log('maintenance: ' + page + ' started');
        return 'started';
    } catch (e) {
        log('maintenance: ' + page + ' failed: ' + ((e && e.stack) || e));
        say('showErrorMessage', 'Maintenance could not be opened: ' + (e && e.message));
        return 'noStart';
    }
}

// A size as the panel says it: 312 B, 11.2 KB, 4.0 MB, 1.5 GB. Pure.
function sizeWords(bytes) {
    const b = Number(bytes) || 0;
    if (b < 1024) return b + ' B';
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + ' KB';
    if (b < 1024 * 1024 * 1024) return (b / 1024 / 1024).toFixed(1) + ' MB';
    return (b / 1024 / 1024 / 1024).toFixed(1) + ' GB';
}

// 2026-12-11T10:15:00Z as 2026-12-11 10:15; what is not in that shape as it is.
function whenWords(iso) {
    const m = /^(\d{4}-\d\d-\d\d)T(\d\d:\d\d)/.exec(String(iso || ''));
    return m ? m[1] + ' ' + m[2] : String(iso || '');
}

// The notification for a pass's answer (null: no answer): its text and which
// of VS Code's messages shows it. `since` is the time of the pass before,
// read before this one wrote its own. Pure.
function backupSaid(answer, since) {
    if (!answer) return { kind: 'showWarningMessage', text: texts.noAnswer };
    if (answer.outcome === 'backedUp') {
        const text = answer.copied > 0
            ? texts.backedUp(answer.copied, sizeWords(answer.bytes), String(answer.dir || '').replace(/\//g, '\\'))
            : texts.nothingChanged(since ? whenWords(since) : '');
        return { kind: 'showInformationMessage', text };
    }
    if (answer.outcome === 'partly') return { kind: 'showWarningMessage', text: texts.partly(Array.isArray(answer.failed) ? answer.failed.length : 0) };
    if (answer.outcome === 'refused') return { kind: 'showWarningMessage', text: texts.notDone(answer.error || '') };
    return { kind: 'showWarningMessage', text: texts.noAnswer };
}

// Back up chat history now: one pass of the mirror, run as `backup run --root
// <tool folder>`, its answer in a notification. Never throws; the outcome is
// notWindows, noLoader, noExe, backedUp, partly, refused or noAnswer.
async function backup(context) {
    try {
        if (io.platform() !== 'win32') { say('showInformationMessage', texts.notWindows); return 'notWindows'; }
        const tool = ext()._toolFolder();
        if (!setup._findLoader(tool)) { say('showWarningMessage', texts.noLoader(tool)); return 'noLoader'; }
        const exe = skins._exeFor(context && context.extensionPath, tool);
        if (!exe) { say('showErrorMessage', texts.noExe(tool)); return 'noExe'; }
        let since = '';
        try { since = String((JSON.parse(io.lastPass(tool) || 'null') || {}).at || ''); } catch (e) { }
        const r = await io.run(exe, ['backup', 'run', '--root', tool]);
        const answer = skins._answerOf(r && r.stdout);
        const said = backupSaid(answer, since);
        const outcome = answer ? answer.outcome : 'noAnswer';
        log('maintenance: backup ' + outcome + (r && r.code ? ' (exit ' + r.code + ')' : ''));
        say(said.kind, said.text);
        return outcome === 'backedUp' || outcome === 'partly' || outcome === 'refused' ? outcome : 'noAnswer';
    } catch (e) {
        log('maintenance: backup failed: ' + ((e && e.stack) || e));
        say('showWarningMessage', texts.noAnswer);
        return 'noAnswer';
    }
}

// The three choices of the token saver as the menu's radios say them (spec
// 3.2; native/overlay/src/maint/hook/saver.rs CHOICES, which a test there
// holds to these words): the mode `hook saver` takes, its label, its tip.
const SAVER_CHOICES = [
    { mode: 'off', label: 'Off', tip: `Waits run as the model writes them` },
    {
        mode: 'warn', label: 'Warn',
        tip: `A wait that wakes the chat again and again (Monitor, a polling loop, tail -f, a long sleep) goes through, and the model is told to wait in the background next time. Turning it on adds a hook to Chat Manager's Claude Code plugin chatq-ask (installed, user scope, if it is not there yet)`
    },
    {
        mode: 'deny', label: 'Deny',
        tip: `Such a wait is refused, with the way to wait in the background instead; a command that only names "while" and "sleep" as words is refused too. Turning it on adds a hook to Chat Manager's Claude Code plugin chatq-ask (installed, user scope, if it is not there yet)`
    }
];

// The notification for a switch's answer (null: no answer), in spec 3.3's
// words (saver.rs words). Pure.
function saverSaid(answer) {
    if (!answer) return { kind: 'showWarningMessage', text: texts.noAnswer };
    if (answer.outcome === 'refused') return { kind: 'showWarningMessage', text: texts.notDone(answer.error || '') };
    if (answer.outcome !== 'saver') return { kind: 'showWarningMessage', text: texts.noAnswer };
    const mode = answer.mode === 'warn' ? 'Warn' : answer.mode === 'deny' ? 'Deny' : '';
    if (!mode) return { kind: 'showInformationMessage', text: texts.saverOff };
    const fresh = answer.plugin === 'installed' || answer.plugin === 'updated';
    return { kind: 'showInformationMessage', text: fresh ? texts.saverNew(mode) : texts.saverNow(mode) };
}

// Token saver: pick Off, Warn or Deny (the one in choices.json marked), then
// run `hook saver <mode> --root <tool folder>` and say the answer. Never
// throws; the outcome is notWindows, noLoader, noExe, cancelled, saver, refused
// or noAnswer.
async function tokenSaver(context) {
    try {
        if (io.platform() !== 'win32') { say('showInformationMessage', texts.notWindows); return 'notWindows'; }
        const tool = ext()._toolFolder();
        if (!setup._findLoader(tool)) { say('showWarningMessage', texts.noLoader(tool)); return 'noLoader'; }
        const exe = skins._exeFor(context && context.extensionPath, tool);
        if (!exe) { say('showErrorMessage', texts.noExe(tool)); return 'noExe'; }
        let now = 'off';
        try { now = String((JSON.parse(io.choices(tool) || 'null') || {}).tokenSaver || 'off'); } catch (e) { }
        const picked = await io.pick(SAVER_CHOICES.map(c => ({
            label: c.label, description: c.mode === now ? 'current' : '', detail: c.tip, mode: c.mode
        })), { title: texts.saverTitle, placeHolder: texts.saverTitle });
        if (!picked || !SAVER_CHOICES.some(c => c.mode === picked.mode)) return 'cancelled';
        const r = await io.run(exe, ['hook', 'saver', picked.mode, '--root', tool]);
        const answer = skins._answerOf(r && r.stdout);
        const said = saverSaid(answer);
        const outcome = answer && (answer.outcome === 'saver' || answer.outcome === 'refused') ? answer.outcome : 'noAnswer';
        log('maintenance: token saver ' + picked.mode + ' ' + outcome + (r && r.code ? ' (exit ' + r.code + ')' : ''));
        say(said.kind, said.text);
        return outcome;
    } catch (e) {
        log('maintenance: token saver failed: ' + ((e && e.stack) || e));
        say('showWarningMessage', texts.noAnswer);
        return 'noAnswer';
    }
}

// command name (after "chatManager.") -> function(context)
const commands = {};
for (const name of Object.keys(PAGES)) commands[name] = (context) => open(context, PAGES[name]);
commands.backupHistory = backup;
commands.tokenSaver = tokenSaver;

module.exports = { open, backup, tokenSaver, commands, PAGES, texts, SAVER_CHOICES, SETTINGS_SINCE, _io: io, _backupSaid: backupSaid, _saverSaid: saverSaid };
