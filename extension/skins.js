// Skin packs as .zip files, from the command palette. The zip work itself -
// reading, checking, staging, replacing, writing - is chatq-overlay.exe's
// (--skin-import, --skin-export, --skin-list: one JSON line on stdout, native/
// overlay/src/packcli.rs); this file finds the exe, asks the questions in
// VS Code's own windows, runs it, and says what it answered. Windows only:
// the exe is. The command is not hidden elsewhere - no `when` clause, since
// with extensionKind ui `isWindows` would describe a remote window's machine -
// it answers texts.notWindows instead.
//
// The exe is the one in this extension's own payload, which always ships with
// this feature, else the tool folder's copy, which may be older (an older exe
// gives no JSON, and texts.noAnswer says to update).
const fs = require('fs');
const path = require('path');
const os = require('os');
const cp = require('child_process');
const setup = require('./setup');

// lazily: the tests load this file with the vscode module stubbed out
function vs() { return require('vscode'); }
// extension.js, loaded by the time anything here runs
function ext() { return require('./extension'); }
function log(s) { ext()._log(s); }

const FORMAT_URL = 'https://github.com/phal40lax78/cyberdeck-mk5/blob/main/docs/skin-pack.md';
const TARGET = 'x86_64-pc-windows-msvc';
const EXE = 'chatq-overlay.exe';
const FILTERS = { 'Skin pack': ['zip'] };

const REPLACE = 'Replace';
const FORMAT = 'Pack format';
const SHOW_LOG = 'Show log';
const SHOW_IN_FOLDER = 'Show in folder';
const SHOW_PACK = 'Show pack folder';
const IMPORT_IT = 'Import it';

// {skins} is the pack folder, in the Windows spelling the user knows it by
const sk = (data) => path.join(data, 'skins');
const ver = (a) => (a.version ? ' ' + a.version : '');
const shown = (v) => v || '(no version)';

const texts = {
    notWindows: 'Skin packs are for the Windows overlay; this command runs on Windows only.',
    noLoader: (folder) => 'Chat Manager is not set up in ' + folder + ' yet: run "Chat Manager: Install terminal commands" first.',
    noExe: (tool) => 'chatq-overlay.exe was not found - in this extension or in ' + tool + '\\bin. Run "Chat Manager: Install terminal commands", then try again.',
    noAnswer: (code) => 'chatq-overlay.exe gave no answer (exit ' + code + '). If it is older than this extension, run "Chat Manager: Install terminal commands", then try again.',
    timedOut: (op) => 'The skin pack ' + op + ' took longer than 2 minutes and was stopped.',
    noStart: (code, exe) => 'chatq-overlay.exe could not be started (' + code + '): ' + exe,
    defaultDesc: 'the built-in - saved as a new pack of your own',
    told: ' The overlay is wearing it now.',
    off: ' The overlay is not running; the pack is in its Skin menu (from the overlay\'s tray icon) when it starts.',
    old: ' The overlay that runs now is older and cannot take it by itself: choose Skin > Refresh in its menu (from its tray icon), then pick the pack - or restart the overlay.',
    refusedImport: (e) => 'Not imported: ' + e,
    refusedExport: (e) => 'Not exported: ' + e,
    exists: (a, data) => 'A skin pack with the id "' + a.id + '" is there already. Now: "' + a.oldName + '" ' + shown(a.oldVersion) +
        '. Zip: "' + a.name + '" ' + shown(a.version) + (a.version && a.version === a.oldVersion ? ' - the same version' : '') +
        '. Replace it? The one there now is kept in ' + sk(data) + '\\.replaced\\.',
    saved: (file) => 'Saved ' + file + '.',
    starter: (a, data) => 'Saved ' + a.zip + ': a new pack, "' + a.name + '" (id ' + a.id + '), from the built-in Default. Import it to wear it, then edit it in ' +
        sk(data) + '\\' + a.id + '\\ - Pack format says what each file is.',
    saveTitle: (name) => 'Export "' + name + '" as a .zip',
    starterTitle: 'Export Default as a new pack - the file name is its name'
};

// What the tests replace: the platform, one file's text (latin1, null when it
// cannot be read) and whether a file is there, and the exe run - which never
// rejects. A code that is not a number says why there was none.
const io = {
    platform: () => process.platform,
    exists: (f) => fs.existsSync(f),
    read: (f) => { try { return fs.readFileSync(f, 'latin1'); } catch (e) { return null; } },
    run: (exe, args) => new Promise(resolve => {
        cp.execFile(exe, args, { timeout: 120000, windowsHide: true, maxBuffer: 4 * 1024 * 1024 }, (err, stdout) => {
            const code = !err ? 0 : (typeof err.code === 'number' ? err.code : (err.killed ? 'timeout' : String(err.code || err.message)));
            resolve({ code, stdout: String(stdout || '') });
        });
    })
};

// the loader's version, read from its text; null when it cannot be had
function versionOf(file) {
    if (!file) return null;
    const text = io.read(file);
    return text === null ? null : setup._readVersion(text);
}

// The exes there are to run, the first to be preferred: the extension's own
// payload/bin/<its loader's version>/, then the tool folder's bin/<its
// loader's version>/, each with the version that names its folder. A loader
// whose version cannot be read gives no candidate.
function exesFor(extensionPath, tool) {
    const at = (base, version) => (version ? { exe: path.join(base, 'bin', version, TARGET, EXE), version } : null);
    const own = extensionPath ? path.join(extensionPath, 'payload') : null;
    const candidates = [
        own && at(own, versionOf(path.join(own, setup.LOADER))),
        tool && at(tool, versionOf(setup._findLoader(tool)))
    ];
    return candidates.filter(c => c && io.exists(c.exe));
}

// The exe to run, the first of those; null when neither is there.
function exeFor(extensionPath, tool) {
    const found = exesFor(extensionPath, tool)[0];
    return found ? found.exe : null;
}

// The last line of stdout that is a JSON object with an outcome, else null.
// Pure.
function answerOf(stdout) {
    const lines = String(stdout || '').split(/\r?\n/);
    for (let i = lines.length - 1; i >= 0; i--) {
        const l = lines[i].trim();
        if (l[0] !== '{') continue;
        try {
            const o = JSON.parse(l);
            if (o && typeof o === 'object' && !Array.isArray(o) && typeof o.outcome === 'string') return o;
        } catch (e) { }
    }
    return null;
}

// What an import did, in a sentence: the pack, whether the overlay was told,
// what was left out of the zip, the pack it replaced and the notes (which go
// to the log). Pure.
function importText(a, data) {
    const skins = sk(data);
    let s = 'Imported "' + a.name + '"' + ver(a) + ' into ' + skins + '\\' + a.id + '.';
    s += { told: texts.told, off: texts.off, old: texts.old }[a.overlay] || '';
    const skipped = Array.isArray(a.skipped) ? a.skipped : [];
    const count = Number.isFinite(a.skippedCount) ? a.skippedCount : skipped.length;
    if (count > 0) {
        const first = skipped.slice(0, 3);
        const more = count - first.length;
        s += ' Left out: ' + first.join(', ') + (more > 0 ? ' and ' + more + ' more' : '') + '.';
    }
    if (a.replaced) s += ' The one it replaced is kept in ' + skins + '\\.replaced\\.';
    const notes = Number.isFinite(a.notesCount) ? a.notesCount : (Array.isArray(a.notes) ? a.notes.length : 0);
    if (notes > 0) s += ' ' + notes + ' note(s) in the log.';
    return s;
}

// A message nobody has to answer: shown, not waited on - one with no button
// stays up until it is dismissed.
function say(kind, text) {
    try { Promise.resolve(vs().window[kind](text)).catch(() => { }); } catch (e) { }
}

function openFormat() { return vs().env.openExternal(vs().Uri.parse(FORMAT_URL)); }
function reveal(file) { return vs().commands.executeCommand('revealFileInOS', vs().Uri.file(file)); }

// The three things every command needs before it asks anything, else the
// outcome it stops with (after saying why).
function ready(context) {
    if (io.platform() !== 'win32') { say('showInformationMessage', texts.notWindows); return { out: 'notWindows' }; }
    const tool = ext()._toolFolder();
    if (!setup._findLoader(tool)) { say('showWarningMessage', texts.noLoader(tool)); return { out: 'noLoader' }; }
    const exe = exeFor(context && context.extensionPath, tool);
    if (!exe) { say('showErrorMessage', texts.noExe(tool)); return { out: 'noExe' }; }
    return { exe, data: path.join(tool, 'data') };
}

// The exe has no JSON to give. A numeric exit is an older exe or one that
// died; a code that is a string is a run that timed out or never started
// (io.run). op is import or export, exe the one that was run.
function noAnswer(r, op, exe) {
    log('skins: no answer from chatq-overlay.exe (exit ' + r.code + '): ' + String(r.stdout).slice(0, 400));
    say('showErrorMessage', typeof r.code === 'number' ? texts.noAnswer(r.code)
        : r.code === 'timeout' ? texts.timedOut(op) : texts.noStart(r.code, exe));
    return 'noAnswer';
}

// One import of a zip, and the questions it brings. again: the run after
// Replace was said - a second "exists" then is no answer, not a loop.
async function runImport(r0, zip, again) {
    const win = vs().window;
    const r = await io.run(r0.exe, ['--skin-import', r0.data, zip].concat(again ? ['--replace'] : []));
    const a = answerOf(r.stdout);
    if (!a) return noAnswer(r, 'import', r0.exe);
    if (a.outcome === 'exists' && !again) {
        const pick = await win.showWarningMessage(texts.exists(a, r0.data), { modal: true }, REPLACE);
        if (pick !== REPLACE) { log('skins: ' + a.id + ' left as it was'); return 'kept'; }
        return runImport(r0, zip, true);
    }
    if (a.outcome === 'imported') {
        const notes = Array.isArray(a.notes) ? a.notes : [];
        for (const n of notes) log('skins: note: ' + n);
        const buttons = [SHOW_PACK].concat(notes.length ? [SHOW_LOG] : []);
        const pick = await win.showInformationMessage(importText(a, r0.data), ...buttons);
        if (pick === SHOW_PACK) await reveal(path.join(sk(r0.data), a.id, 'skin.json'));
        else if (pick === SHOW_LOG) await vs().commands.executeCommand('chatManager.showLog');
        return 'imported';
    }
    if (a.outcome === 'refused') {
        log('skins: not imported: ' + a.error);
        const pick = await win.showErrorMessage(texts.refusedImport(a.error), ...(a.help ? [FORMAT] : []));
        if (pick === FORMAT) await openFormat();
        return 'refused';
    }
    return noAnswer(r, 'import', r0.exe);
}

// Import a .zip: the one asked for, else the one picked. Never throws; the
// outcome is notWindows, noLoader, noExe, cancelled, imported, kept, refused
// or noAnswer.
async function importPack(context, zip) {
    try {
        const r0 = ready(context);
        if (r0.out) return r0.out;
        let file = zip;
        if (!file) {
            const picked = await vs().window.showOpenDialog({ canSelectMany: false, filters: FILTERS, openLabel: 'Import', title: 'Import a skin pack' });
            if (!picked || !picked.length) return 'cancelled';
            file = picked[0].fsPath;
        }
        return await runImport(r0, file, false);
    } catch (e) {
        log('skins: import failed: ' + ((e && e.stack) || e));
        say('showErrorMessage', 'Skin pack import failed: ' + (e && e.message));
        return 'noAnswer';
    }
}

// Export a pack as a .zip: pick among the packs that load (Default as a new
// pack of the user's own among them), then where to save. Never throws; the
// outcome is notWindows, noLoader, noExe, cancelled, exported, refused or
// noAnswer.
async function exportPack(context) {
    try {
        const r0 = ready(context);
        if (r0.out) return r0.out;
        const win = vs().window;
        const l = await io.run(r0.exe, ['--skin-list', r0.data]);
        const list = answerOf(l.stdout);
        if (!list || list.outcome !== 'listed' || !Array.isArray(list.packs)) return noAnswer(l, 'export', r0.exe);
        const items = list.packs.filter(p => p && !p.broken).map(p => ({
            label: p.name || p.id,
            description: p.starter ? texts.defaultDesc : (p.version ? 'version ' + p.version : ''),
            pack: p
        }));
        const item = await win.showQuickPick(items, { title: 'Export a skin pack', placeHolder: 'Which pack?' });
        if (!item) return 'cancelled';
        const pack = item.pack;
        const to = await win.showSaveDialog({
            defaultUri: vs().Uri.file(path.join(os.homedir(), pack.file)), filters: FILTERS, saveLabel: 'Export',
            title: pack.starter ? texts.starterTitle : texts.saveTitle(item.label)
        });
        if (!to) return 'cancelled';
        const r = await io.run(r0.exe, ['--skin-export', r0.data, pack.id, to.fsPath]);
        const a = answerOf(r.stdout);
        if (!a) return noAnswer(r, 'export', r0.exe);
        if (a.outcome === 'exported') {
            if (a.starter) {
                const pick = await win.showInformationMessage(texts.starter(a, r0.data), IMPORT_IT, FORMAT, SHOW_IN_FOLDER);
                if (pick === IMPORT_IT) await importPack(context, a.zip);
                else if (pick === FORMAT) await openFormat();
                else if (pick === SHOW_IN_FOLDER) await reveal(a.zip);
            } else {
                const pick = await win.showInformationMessage(texts.saved(a.zip), SHOW_IN_FOLDER);
                if (pick === SHOW_IN_FOLDER) await reveal(a.zip);
            }
            return 'exported';
        }
        if (a.outcome === 'refused') {
            log('skins: not exported: ' + a.error);
            say('showErrorMessage', texts.refusedExport(a.error));
            return 'refused';
        }
        if (a.outcome === 'cancelled') return 'cancelled';
        return noAnswer(r, 'export', r0.exe);
    } catch (e) {
        log('skins: export failed: ' + ((e && e.stack) || e));
        say('showErrorMessage', 'Skin pack export failed: ' + (e && e.message));
        return 'noAnswer';
    }
}

module.exports = {
    importPack, exportPack, texts, FORMAT_URL,
    _io: io, _exeFor: exeFor, _exesFor: exesFor, _answerOf: answerOf, _importText: importText
};
