// The terminal half. This package carries the PowerShell scripts - payload/,
// which build.js fills - and, on Windows and a Mac, the native exe
// (copyBin), and puts them in the tool folder, where data/ lives:
// never into a git checkout, never over a copy it cannot read the version of
// or a newer one, never into a folder of someone else's, one window at a
// time. Then it asks, once, before adding the line that loads them to a
// PowerShell profile - and before allowing local scripts, where the policy
// would stop that line. Every process it starts is logged with its command
// line first.
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const LOADER = 'Chat-Session-Agent-Mk5.ps1';
// The loader's name before 0.11.11. A folder holding it alone is the tool's,
// at its version, and an update leaves a stand-in under that name (stubText)
// for whatever still names it: a profile line chatinstall has not rewritten
// yet, a watcher or overlay of the old version starting itself again, a
// window still on the old extension.
// Deferred: DEFERRED.md "The old name's alias and loader"
const OLD_LOADER = 'Charlie-and-the-chat-factory.ps1';
const OLD_ID = 'phal40lax78.chat-manager-reload';
// This extension's own ID until 0.11.20, when it moved to a new Marketplace
// listing under the Mk.5 name: the same code, which does all this one would
// while it is installed (extension.js activate).
const RENAMED_FROM = 'redaechan.charlie-and-the-chat-factory';
// a lock older than this was left by a window that died holding it
const COPY_STALE_MS = 2 * 60 * 1000;
// how long one window's question keeps the others from asking the same
const ASK_STALE_MS = 10 * 60 * 1000;
// chatinstall builds the search index on a first install: ~30 s, longer
// with many chats, and the version stamp is written after it
const CHATINSTALL_MS = 10 * 60 * 1000;
const PROBE = '[Console]::Out.WriteLine([string](Test-ChatProfileLine))';

// lazily: build.js and the tests load this file without VS Code
function vs() { return require('vscode'); }

// the loader's $script:ChatVersion, read from its text
function readVersion(text) {
    const m = /^\$script:ChatVersion = '(\d+)\.(\d+)\.(\d+)'/m.exec(String(text || ''));
    return m ? m[1] + '.' + m[2] + '.' + m[3] : null;
}

// null when the file cannot be read, or its version not
function readVersionFile(file) {
    try { return readVersion(fs.readFileSync(file, 'latin1')); } catch (e) { return null; }
}

function compareVersions(a, b) {
    const x = String(a).split('.').map(Number), y = String(b).split('.').map(Number);
    for (let i = 0; i < 3; i++) {
        if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) < (y[i] || 0) ? -1 : 1;
    }
    return 0;
}

// What to do with the tool folder. Pure. Given the version this package
// carries, whether a loader is there and the version read from it, whether
// the folder is in a git checkout, and whether it is someone else's folder
// (neither our loader nor a data/ in it, and not empty):
//   install  nothing there        update  older there      none  the same
//   newer    newer there (the one-liner or a pull got there first): left
//   skew     a git checkout at another version: never written, only said
//   unknown  a loader whose version cannot be read: left, and said
//   foreign  a folder that is not the tool's: nothing written, and said
function decide(o) {
    if (!o.bundled) return 'none';
    if (o.loader && !o.onDisk) return 'unknown';
    if (o.git) return o.onDisk && compareVersions(o.onDisk, o.bundled) !== 0 ? 'skew' : 'none';
    if (!o.loader) return o.foreign ? 'foreign' : 'install';
    const c = compareVersions(o.onDisk, o.bundled);
    return c < 0 ? 'update' : (c > 0 ? 'newer' : 'none');
}

// Is the folder, or any folder above it, a git work tree? A worktree's .git
// is a file, so either counts. ~/Tools itself may be someone's dotfiles repo.
// ceiling, for the tests, whose sandbox sits inside this repo: the last
// folder looked at, as GIT_CEILING_DIRECTORIES does for git.
function inGitCheckout(folder, ceiling) {
    const stop = ceiling ? path.resolve(ceiling).toLowerCase() : null;
    for (let d = path.resolve(folder); ;) {
        if (fs.existsSync(path.join(d, '.git'))) return true;
        const up = path.dirname(d);
        if (up === d || d.toLowerCase() === stop) return false;
        d = up;
    }
}

// a folder that exists, holds something, and is not the tool's
function isForeign(folder) {
    try {
        if (!fs.readdirSync(folder).length) return false;
    } catch (e) { return false; }
    return !findLoader(folder) && !fs.existsSync(path.join(folder, 'data'));
}

// The loader in a folder: this name, else the one from before 0.11.11,
// else null
function findLoader(folder) {
    for (const n of [LOADER, OLD_LOADER]) if (fs.existsSync(path.join(folder, n))) return path.join(folder, n);
    return null;
}

// The stand-in under the old name: it loads the loader beside it, and
// carries its version, so the old extension, which reads it, sees this
// version and leaves the folder alone. Pure.
function stubText(version) {
    return [
        '# ' + OLD_LOADER + ' was the loader\'s name until 0.11.11; it is ' + LOADER + ' now.',
        '# This stand-in, which every update writes, loads that one for whatever still',
        '# names this file. chatinstall rewrites a profile line to the new name.',
        "$script:ChatVersion = '" + version + "'",
        ". ([System.IO.Path]::Combine($PSScriptRoot, '" + LOADER + "'))",
        ''
    ].join('\r\n');
}

// Look at the profile at all? A PowerShell in every window at every start
// costs a second of CPU each, so only when files changed, or when the
// question was never settled for this version. Pure.
function needsProbe(action, state, version) {
    if (action === 'install' || action === 'update') return true;
    if (state.profile === 'yes' || state.profile === 'never') return false;
    return state.notNowFor !== version;
}

// Ask about the profile line? Only where a PowerShell lacks it; never after
// Never, and after Not now not again for the same version - unless asked for
// from the command palette. Pure.
function shouldAsk(state, lacking, version, force) {
    if (!lacking.length) return false;
    if (force) return true;
    if (state.profile === 'never') return false;
    return state.notNowFor !== version;
}

// An exclusive file as a lock between windows: the first to create it acts,
// and false means another holds it. One older than staleMs is taken as
// abandoned and taken over, once. Any error but the file being there - a
// data/ that cannot be written - is thrown, not taken for another window.
function takeLock(file, now, staleMs) {
    for (let i = 0; i < 2; i++) {
        try {
            fs.writeFileSync(file, String(process.pid), { flag: 'wx' });
            return true;
        } catch (e) {
            if (e.code !== 'EEXIST') throw e;
            let st;
            try { st = fs.statSync(file); } catch (e2) { continue; }
            if (now - st.mtimeMs < staleMs) return false;
            try { fs.unlinkSync(file); } catch (e3) { return false; }
        }
    }
    return false;
}

function releaseLock(file) { try { fs.unlinkSync(file); } catch (e) { } }

// A JSON file, or null where it cannot be read or does not parse.
// PowerShell's Set-Content -Encoding UTF8 emits a BOM on Windows PowerShell
// and JSON.parse rejects it outright. The script writes without one, but a
// file edited by hand may well have it.
function readJson(file) {
    let raw;
    try { raw = fs.readFileSync(file, 'utf8'); } catch (e) { return null; }
    if (raw.charCodeAt(0) === 0xFEFF) raw = raw.slice(1);
    try { return JSON.parse(raw); } catch (e) { return null; }
}

// data/extension.json: what the owner answered and what was said, kept
// beside the rest of the tool's data rather than in VS Code's own storage
function statePath(folder) { return path.join(folder, 'data', 'extension.json'); }

function readState(folder) {
    const o = readJson(statePath(folder));
    return o && typeof o === 'object' && !Array.isArray(o) ? o : {};
}

// A temp name of this window's own: two windows writing at once must not
// rename each other's file away. Windows refuses a rename over a file that
// something has open for a moment - a virus scanner looking at the last
// write, or another window reading it - so a refusal is tried again a few
// times, briefly, before it counts.
function writeState(folder, s) {
    fs.mkdirSync(path.join(folder, 'data'), { recursive: true });
    const f = statePath(folder);
    const tmp = f + '.' + process.pid + '.' + Math.random().toString(36).slice(2) + '.new';
    fs.writeFileSync(tmp, JSON.stringify(s, null, 1));
    for (let i = 0; ; i++) {
        try { fs.renameSync(tmp, f); return; }
        catch (e) {
            if (i < 5 && e && ['EPERM', 'EACCES', 'EBUSY'].includes(e.code)) {
                Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20 * (i + 1));
                continue;
            }
            try { fs.unlinkSync(tmp); } catch (e2) { }
            throw e;
        }
    }
}

// Say something once per key, ever: the key goes into the state first. With
// data/ unwritable it is said each time, which is what that needs.
function sayOnce(folder, key, show, log) {
    const state = readState(folder);
    const said = state.said && typeof state.said === 'object' ? state.said : {};
    if (said[key]) return false;
    said[key] = true;
    state.said = said;
    try { writeState(folder, state); } catch (e) { log('setup: could not note what was said: ' + e.message); }
    show();
    return true;
}

// A rename Windows refuses while something holds the file for a moment (a
// virus scanner, another window): tried again, 100 ms doubling to 3.2 s.
function renameHeld(from, to) {
    for (let ms = 100; ; ms *= 2) {
        try { module.exports._rename(from, to); return; }
        catch (e) {
            if (ms > 3200 || !e || !['EPERM', 'EACCES', 'EBUSY'].includes(e.code)) throw e;
            module.exports._sleep(ms);
        }
    }
}

// written beside the target, then renamed over it: never half a file, and
// no .new left behind when it fails. rename: stableExe's own has no retry,
// since its refusal is most often a running exe, which it moves aside.
function put(from, to, rename) {
    const tmp = to + '.new';
    try {
        fs.copyFileSync(from, tmp);
        (typeof rename === 'function' ? rename : renameHeld)(tmp, to);
    } catch (e) {
        try { fs.unlinkSync(tmp); } catch (e2) { }
        throw e;
    }
}

// a folder under bin/ that is a version - x.y.z - or one a prune got part
// way through (pruneBin)
const VERSION_DIR = /^\d+\.\d+\.\d+(\.prune)?$/;

// Whether build.js says the package's exe is the watcher too: it is not in a
// package with no exe. Read from build.json, so nothing is started to ask.
function hasWatcher(payload) {
    try { return JSON.parse(fs.readFileSync(path.join(payload, 'build.json'), 'utf8')).watcher === true; }
    catch (e) { return false; }
}

// What each system's part of bin/ is: its folder under bin/<version>/ and
// bin/current/, the one program's two names, and the console program the
// chat* commands run. Linux has none, and gets no exe.
const WINDOWS_BIN = { target: 'x86_64-pc-windows-msvc', panel: 'chatq-overlay.exe', watcher: 'chatqd.exe', cli: 'chatq-cli.exe', sep: '\\' };
const MAC_BIN = { target: 'universal-apple-darwin', panel: 'chatq-overlay', watcher: 'chatqd', cli: 'chatq-cli', sep: '/' };
const binOf = (platform) => platform === 'win32' ? WINDOWS_BIN : platform === 'darwin' ? MAC_BIN : null;

// A Mac's program, written by read, write, chmod and rename: a VSIX keeps no
// exec bit and the umask may take one from writeFile; the rename gives the
// name a new file, so what runs from the old one goes on; and a file this
// process wrote carries no quarantine attribute. The signature is inside it.
function putExec(from, to) {
    const tmp = to + '.new';
    try {
        fs.writeFileSync(tmp, fs.readFileSync(from), { mode: 0o755 });
        module.exports._chmod(tmp, 0o755);
        fs.renameSync(tmp, to);
    } catch (e) {
        try { fs.unlinkSync(tmp); } catch (e2) { }
        throw e;
    }
}

// The native exe and its licence notices - payload/bin/<version>/<target>/,
// which build.js stages - into the tool folder's bin/, this system's target
// alone, the exe under the name chatqd too when it is the watcher: on Windows
// where build.json says so (hasWatcher), on a Mac always, as the one Mac
// build holds both. Two copies, not a link, as Windows can refuse to replace
// one name of a running linked exe. All before the scripts: the loader, last,
// is what moves a launch onto the new version's folder
// (the overlay's exe lookup), and by then the exe is there. Each file
// best-effort: one that cannot be written - held by an antivirus, or the same
// version's exe running on Windows - is logged and left, and the scripts
// still land; no exe, no overlay. The files that failed, by their path under
// bin/.
// Deferred: DEFERRED.md "Signing chatq-overlay.exe"
function copyBin(payload, folder, log, platform) {
    const from = path.join(payload, 'bin');
    const os = binOf(platform);
    if (!os || !fs.existsSync(from)) return [];
    const mac = os === MAC_BIN;
    const failed = [];
    const watcher = mac || hasWatcher(payload);
    const copy = (src, r, exec) => {
        try {
            fs.mkdirSync(path.dirname(path.join(folder, 'bin', r)), { recursive: true });
            (exec ? module.exports._putExec : module.exports._put)(src, path.join(folder, 'bin', r));
        } catch (err) {
            failed.push(r);
            log('setup: could not put bin' + os.sep + r + ' - left as it was: ' + (err && err.message));
        }
    };
    // ours: whether rel is inside a folder this system takes - on a Mac its
    // target's alone; on Windows everything but the Mac's (the desk device's
    // firmware goes with it)
    const walk = (rel, ours) => {
        for (const e of fs.readdirSync(path.join(from, rel), { withFileTypes: true })) {
            const r = path.join(rel, e.name);
            if (e.isDirectory()) {
                if (mac) walk(r, ours || e.name === os.target);
                else if (e.name !== MAC_BIN.target) walk(r, true);
                continue;
            }
            if (mac && !ours) continue;
            const exec = mac && (e.name === os.panel || e.name === os.cli);
            copy(path.join(from, r), r, exec);
            if (watcher && e.name === os.panel) copy(path.join(from, r), path.join(rel, os.watcher), exec);
        }
    };
    try { walk('', !mac); } catch (err) { failed.push(''); log('setup: could not read the package\'s bin: ' + (err && err.message)); }
    return failed;
}

// The first exe under dir that cannot be opened for writing - Windows
// refuses that (EBUSY, a sharing violation) while the exe runs, its image
// mapped - by its path under dir; '' when none is. One that cannot be read
// for any other reason counts as in use too: kept is the safe side.
function exeInUse(dir) {
    const walk = (rel) => {
        for (const e of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
            const r = path.join(rel, e.name);
            if (e.isDirectory()) { const u = walk(r); if (u) return u; continue; }
            if (!/\.exe$/i.test(e.name)) continue;
            try { module.exports._openForWrite(path.join(dir, r)); }
            catch (err) { if (!err || err.code !== 'ENOENT') return r + ' (' + (err && err.message) + ')'; }
        }
        return '';
    };
    return walk('');
}

// The panel's exe where the token saver's hook finds it whatever the release
// (docs/maintenance-spec.md 4.6), and chatqd's where the firewall rule names
// it: bin/current/<target>/chatq-overlay.exe and chatqd.exe, paths no release
// moves. The hook is named in Claude Code's plugin, which
// outlives a release until the question hook is next synced, and pruneBin deletes
// the old version's folder at the update: a hook whose exe is gone errs on
// every Bash call. The firewall rule (chatqd's stable path, the watcher's)
// is one path too, so chatqd.exe is put there with each
// release rather than a path per version. Called with the version copyBin has
// just put; an exe the release does not carry is skipped. A copy that
// differs and is held by a running hook or watcher cannot be written over, but Windows
// lets it be renamed: it goes aside to chatq-overlay.old-<n>.exe (chatqd.old-<n>.exe)
// and the new one is copied in; earlier .old-<n> copies are deleted where nothing holds
// them. Logged only when even the rename fails; the old copy then still
// answers (the hook's contract does not change with a release). pruneBin
// never touches current (VERSION_DIR names versions only). Best-effort:
// nothing here throws. native/stage.ps1 does the same for a build in place.
// On a Mac the same two paths under bin/current/universal-apple-darwin/, by
// putExec's rename, which a running program does not stop: nothing goes
// aside there.
// Deferred: DEFERRED.md "Signing chatq-overlay.exe"
function stableExe(folder, version, log, platform) {
    log = log || (() => { });
    const os = binOf(platform || 'win32');
    if (!os) return;
    const dir = path.join(folder, 'bin', 'current', os.target);
    const m = module.exports;
    for (const name of [os.panel, os.watcher, os.cli]) {
        const from = path.join(folder, 'bin', version, os.target, name);
        const to = path.join(dir, name);
        const base = name.replace(/\.exe$/, '');
        const asideOf = (n) => path.join(dir, base + '.old-' + n + '.exe');
        const shown = ['bin', 'current', os.target, name].join(os.sep);
        try {
            if (!fs.existsSync(from)) continue;
            fs.mkdirSync(dir, { recursive: true });
            let same = false;
            try { same = fs.existsSync(to) && fs.readFileSync(from).equals(fs.readFileSync(to)); } catch (e) { }
            if (os === MAC_BIN) {
                // the same bytes may have lost their exec bit
                if (same) m._chmod(to, 0o755);
                else m._putExec(from, to);
                continue;
            }
            if (!same) {
                try { m._stablePut(from, to); }
                catch (e) {
                    let n = 1;
                    while (fs.existsSync(asideOf(n))) n++;
                    const aside = asideOf(n);
                    try { m._renameFile(to, aside); }
                    catch (e2) { log('setup: could not replace ' + shown + ' - left as it was: ' + (e2 && e2.message)); continue; }
                    try { m._put(from, to); }
                    catch (e3) {
                        let back = '';
                        try { m._renameFile(aside, to); } catch (e4) { back = ' (and the old copy is left as ' + path.basename(aside) + ')'; }
                        log('setup: could not replace ' + shown + ' - left as it was: ' + (e3 && e3.message) + back);
                        continue;
                    }
                }
            }
            const old = new RegExp('^' + base + '\\.old-\\d+\\.exe$');
            for (const f of fs.readdirSync(dir)) {
                if (old.test(f)) { try { m._unlinkFile(path.join(dir, f)); } catch (e) { } }
            }
        } catch (err) { log('setup: could not put ' + shown + ': ' + (err && err.message)); }
    }
}

// chatqd.exe and chatq-overlay.exe are one file under two names. A chatqd.exe
// that differs from the exe beside it is left from an earlier install - this
// package has no watcher, or one of the two could not be written - and is
// said, in the release's folder and in bin/current. Nothing is changed.
function sayOddWatcher(folder, version, log, platform) {
    const os = binOf(platform || 'win32');
    if (!os) return;
    for (const v of [version, 'current']) {
        const dir = path.join(folder, 'bin', v, os.target);
        const watcher = path.join(dir, os.watcher), panel = path.join(dir, os.panel);
        try {
            if (fs.existsSync(watcher) && fs.existsSync(panel) && !fs.readFileSync(watcher).equals(fs.readFileSync(panel))) {
                log('setup: ' + ['bin', v, os.target, os.watcher].join(os.sep) + ' and the panel\'s exe beside it are not the same file - one is left from an earlier install');
            }
        } catch (e) { }
    }
}

// Other versions' bin/<x.y.z> folders, once the new loader is in. One with
// an exe running (exeInUse) is skipped whole, never renamed: Windows lets a
// folder holding a running exe be renamed - only the delete fails - so a
// rename would pull the path from under a running panel or chatqd, and its
// host's next start of it would fail. It stays for the next update to take.
// The rest are renamed aside, then deleted; one renamed whose delete still
// fails is renamed back. Only names that are a version, never keep's;
// anything else in bin/ - a build of your own - stays. Best-effort
// throughout: nothing here throws.
function pruneBin(folder, keep, log) {
    const bin = path.join(folder, 'bin');
    let names;
    try { names = fs.readdirSync(bin); } catch (e) { return; }
    for (const n of names) {
        if (!VERSION_DIR.test(n) || n === keep) continue;
        const was = path.join(bin, n);
        const aside = n.endsWith('.prune') ? was : was + '.prune';
        let busy;
        try { busy = exeInUse(was); } catch (e) { busy = '(' + (e && e.message) + ')'; }
        if (busy) { log('setup: kept bin\\' + n + ', in use: ' + busy); continue; }
        try { if (aside !== was) module.exports._renameDir(was, aside); }
        catch (e) { log('setup: kept bin\\' + n + ', in use: ' + (e && e.message)); continue; }
        try {
            module.exports._rmDir(aside);
            log('setup: removed bin\\' + n);
        } catch (e) {
            let back = '';
            if (aside !== was) {
                try { module.exports._renameDir(aside, was); back = ', put back'; }
                catch (e2) { back = ', left as bin\\' + path.basename(aside) + ': ' + (e2 && e2.message); }
            }
            log('setup: kept bin\\' + n + ', in use: ' + (e && e.message) + back);
        }
    }
}

// One message a cause a window for what nobody asked for: setup, the overlay's
// own start, its blocked line, Show it. A click is answered each time, and
// marks its cause too. On Windows missing and blocked are one sentence, so one
// cause. True the first time.
const causesSaid = new Set();
function firstSaid(why, platform) {
    const cause = why === 'missing' && binOf(platform || process.platform) !== MAC_BIN ? 'blocked' : why;
    if (causesSaid.has(cause)) return false;
    causesSaid.add(cause);
    return true;
}
function forgetSaid() { causesSaid.clear(); }

// The programs the package carries, each asked its version before an update
// replaces anything: '' when they run, else what to say. A slow one is not a
// blocked one. Windows alone; a Mac's get their exec bit only once put.
async function blockedPayload(payload, version, log, platform) {
    const on = platform || process.platform;
    const os = binOf(on);
    if (!os || os === MAC_BIN) return '';
    for (const name of [os.cli, os.panel]) {
        const exe = path.join(payload, 'bin', version, os.target, name);
        if (!fs.existsSync(exe)) continue;
        const r = await module.exports._run(exe, ['--version'], '--version', VERSION_MS, log);
        if (!r.ok && r.why !== 'timeout') return texts.keptOld(name);
    }
    return '';
}

// The console program started once with --version, right after it was put:
// one Windows blocks (it is not signed) is said here first, not at the first
// command. The same sentence as the command's own (src/thin.ps1).
async function startCli(folder, version, log, platform) {
    const on = platform || process.platform;
    if (!binOf(on)) return true;
    const m = module.exports;
    // the program the words will use (nativeUse): a package with none is not asked
    const found = m._nativeOf(folder, 'cli', on, version);
    if (!found.exe && !found.spare) return true;
    const use = await m._nativeUse(folder, 'cli', on, version, VERSION_MS);
    const exe = use.exe || found.spare;
    let why = use.why, code = use.code;
    if (use.exe) {
        const r = await m._run(exe, ['--version'], '--version', VERSION_MS, log);
        if (r.ok) return true;
        why = r.why || 'blocked';
        code = r.code;
    }
    // slow is not blocked: a virus scanner's first look at a new program
    const name = path.basename(exe);
    const said = why === 'timeout' ? texts.slowStart(name) : why === 'failed' ? texts.failedStart(name, code) : notRun(why, exe, on, code);
    log('setup: ' + said + ' (' + exe + ')');
    if (firstSaid(why, on)) vs().window.showWarningMessage(said);
    return false;
}

// The panel's program (chatqd is the same file) started once too, so a block
// is said here and not at the first run. One warning a cause, so after
// startCli this one only where the console program ran.
async function startPanel(folder, version, log, platform) {
    const on = platform || process.platform;
    if (!binOf(on)) return true;
    const panel = module.exports._nativeOf(folder, 'panel', on, version).exe;
    if (!panel) return true;
    const r = await module.exports._run(panel, ['--version'], '--version', VERSION_MS, log);
    if (r.ok || r.why === 'timeout') return true;
    const why = r.why || 'blocked';
    const said = why === 'failed' ? texts.failedStart(path.basename(panel), r.code) : notRun(why, panel, on, r.code);
    log('setup: ' + said + ' (' + panel + ')');
    if (firstSaid(why, on)) vs().window.showWarningMessage(said);
    return false;
}

// --- the words the extension asks of chatq-cli -------------------------------
// One of the tool folder's programs for this system: exe, that of the
// loader's own version (or the version given), which matches the scripts
// beside it; where that is not there, spare, bin/current's, to be used only
// once it says it is that version (nativeUse). expected is what a message
// names when neither can be used.
function nativeOf(folder, which, platform, version) {
    const os = binOf(platform);
    if (!os) return { exe: null, spare: null, expected: '', version: null };
    const loader = findLoader(folder);
    const v = version || (loader ? readVersionFile(loader) : null);
    const at = (d) => path.join(folder, 'bin', d, os.target, os[which]);
    const own = v ? at(v) : null, current = at('current');
    const exe = own && fs.existsSync(own) ? own : null;
    return { exe, spare: !exe && fs.existsSync(current) ? current : null, expected: own || current, version: v };
}

// long enough for a virus scanner's first look at a new program
const VERSION_MS = 60000;
// what a program said its version is, by file and its time and size
const versionsSaid = new Map();
function versionSaid(exe, timeout) {
    let key = exe;
    try { const s = fs.statSync(exe); key += '|' + s.mtimeMs + '|' + s.size; } catch (e) { }
    if (versionsSaid.has(key)) return Promise.resolve({ why: '', said: versionsSaid.get(key) });
    return new Promise(resolve => {
        const done = (err, stdout) => {
            if (err) return resolve({ why: cliWhy(err), said: '', code: err.code });
            const said = lastSaid(stdout, /\S/).split(/\s+/).pop();
            versionsSaid.set(key, said);
            resolve({ why: '', said });
        };
        try { module.exports._execCli(exe, ['--version'], { timeout, windowsHide: true }, done); }
        catch (e) { done(e, ''); }
    });
}

// The program to run: { exe, expected, why }. exe null with why as cliWhy has
// it; a bin/current of another version is 'missing', and its
// readers take it: never a program of another version than the scripts.
async function nativeUse(folder, which, platform, version, timeout) {
    const f = module.exports._nativeOf(folder, which, platform, version);
    if (f.exe) return { exe: f.exe, expected: f.expected, why: '' };
    if (!f.spare || !f.version) return { exe: null, expected: f.expected, why: 'missing' };
    const r = await versionSaid(f.spare, timeout || VERSION_MS);
    if (!r.why && r.said === f.version) return { exe: f.spare, expected: f.expected, why: '' };
    return { exe: null, expected: f.expected, why: r.why === 'blocked' || r.why === 'timeout' ? r.why : 'missing', code: r.code, said: r.said };
}

// Why a program that was started gave no answer:
//   missing  no file          blocked  the system did not run it
//   old      exit 64: it is from before this command
//   timeout  stopped by us    failed   it ran, and said nothing usable
// Pure.
function cliWhy(err) {
    if (!err) return 'failed';
    if (err.killed) return 'timeout';
    if (err.code === 64) return 'old';
    if (err.code === 'ENOENT') return 'missing';
    // a spawn errno (EACCES, EPERM, UNKNOWN), and a Mac's kill of a program it
    // will not run; node's own ERR_* is about a child that ran
    if ((typeof err.code === 'string' && !/^ERR_/.test(err.code)) || err.signal === 'SIGKILL') return 'blocked';
    return 'failed';
}

// One word of chatq-cli on the tool folder: `<word> --root <folder> [...]`,
// which prints one JSON line. { why: '', json } when it answered, else why as
// cliWhy has it, or 'none' on a system with no program (Windows and Mac only
// for now). exe: the program asked, or looked for. Never rejects.
function askCli(folder, args, o) {
    const m = module.exports;
    const platform = (o && o.platform) || process.platform;
    if (!binOf(platform)) return Promise.resolve({ why: 'none', json: null, exe: '', detail: 'Windows and Mac only for now' });
    const timeout = (o && o.timeout) || 60000;
    const ask = (exe) => new Promise(resolve => {
        const done = (err, stdout, stderr) => {
            let json = null;
            try { json = JSON.parse(lastSaid(stdout, /^\{/)); } catch (e) { }
            if (!err && json && typeof json === 'object') return resolve({ why: '', json, exe, detail: '' });
            const said = String(stderr || '').split(/\r?\n/).map(l => l.trim()).find(Boolean) || '';
            resolve({ why: cliWhy(err), json: null, exe, code: err && err.code, detail: (err ? err.message : 'no answer') + (said ? ' - ' + said : '') });
        };
        try {
            m._execCli(exe, [args[0], '--root', folder, ...args.slice(1)],
                { timeout, windowsHide: true, maxBuffer: 1 << 20 }, done);
        } catch (e) { done(e, '', ''); }
    });
    const found = m._nativeOf(folder, 'cli', platform);
    if (found.exe) return ask(found.exe);
    return m._nativeUse(folder, 'cli', platform, undefined, timeout).then(use => use.exe ? ask(use.exe) : {
        why: use.why, json: null, exe: use.why === 'missing' ? use.expected : found.spare, code: use.code,
        detail: 'no ' + use.expected + (use.said ? ' (bin/current is ' + use.said + ')' : '')
    });
}

// The sentence for a program that cannot do what was asked - missing, blocked
// or older than the extension - else ''. A Mac is never told of Windows. Pure.
function notRun(why, exe, platform, code) {
    const os = binOf(platform);
    if (!os) return '';
    // the program that was asked: Show it's is the panel's, the words' is the cli
    const name = String(exe || '').split(/[\\/]/).pop() || os.cli;
    if (why === 'old') return texts.old(name, exe);
    if (why !== 'missing' && why !== 'blocked') return '';
    if (os !== MAC_BIN) return texts.blocked(name);
    if (why === 'missing') return texts.macMissing(name);
    return code === 'EACCES' ? texts.macNotExecutable(exe) : texts.macRefused(exe);
}

// The panel's exe first (copyBin), then every part, then the loader, as
// install.ps1 does: stopped half-way, the old loader still loads whole, or
// names the part it cannot find. Then other versions' bin/ folders go.
// platform: process.platform, unless the tests say otherwise.
function copyPayload(payload, folder, log, platform) {
    log = log || (() => { });
    platform = platform || process.platform;
    copyBin(payload, folder, log, platform);
    const from = path.join(payload, 'src'), to = path.join(folder, 'src');
    fs.mkdirSync(to, { recursive: true });
    for (const n of fs.readdirSync(from).filter(n => /\.ps1$/i.test(n)).sort()) put(path.join(from, n), path.join(to, n));
    put(path.join(payload, LOADER), path.join(folder, LOADER));
    const bundled = readVersionFile(path.join(payload, LOADER));
    // after the loader: the stand-in names it, so it must be whole first
    const old = path.join(folder, OLD_LOADER);
    if (bundled && fs.existsSync(old)) {
        const tmp = old + '.new';
        try { fs.writeFileSync(tmp, stubText(bundled)); fs.renameSync(tmp, old); log('setup: ' + OLD_LOADER + ' now loads ' + LOADER); }
        catch (e) { try { fs.unlinkSync(tmp); } catch (e2) { } log('setup: could not write the stand-in ' + OLD_LOADER + ': ' + (e && e.message)); }
    }
    // On a Mac only where this version's program landed: a package with no
    // Mac part, or a copy that failed, prunes nothing there. No program of a
    // Mac counts as in use (exeInUse): removing a running one's file leaves it
    // running.
    const os = binOf(platform);
    if (os && bundled && (os !== MAC_BIN || fs.existsSync(path.join(folder, 'bin', bundled, os.target, os.panel)))) {
        stableExe(folder, bundled, log, platform);
        sayOddWatcher(folder, bundled, log, platform);
        pruneBin(folder, bundled, log);
    }
}

// Windows PowerShell on Windows, where it is; PowerShell 7 wherever it is on
// PATH. Each keeps a profile, and an execution policy, of its own.
function which(name) {
    try {
        const r = cp.spawnSync(process.platform === 'win32' ? 'where.exe' : 'which', [name],
            { encoding: 'utf8', windowsHide: true, timeout: 5000 });
        const first = String(r.stdout || '').split(/\r?\n/).map(s => s.trim()).find(Boolean);
        return r.status === 0 && first ? first : null;
    } catch (e) { return null; }
}

// Windows PowerShell, where Windows keeps it - what hosts() puts first,
// without its look on PATH for pwsh
function windowsPowerShell() {
    return path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
}

function hosts() {
    const out = [];
    if (process.platform === 'win32') {
        const ps = windowsPowerShell();
        if (fs.existsSync(ps)) out.push(ps);
    }
    const pwsh = which('pwsh');
    if (pwsh) out.push(pwsh);
    return out;
}

// ' and the curly quotes doubled: PowerShell reads all four as a quote
function psQuote(s) {
    return "'" + String(s).replace(/['\u2018-\u201B]/g, m => m + m) + "'";
}

// The arguments for one command after the loader is dot-sourced, marked as
// no interactive shell so the loader starts nothing of its own. Pure.
function psArgs(loader, command) {
    const cmd = "$env:CHATQ_OVERLAY='1'; . " + psQuote(loader) + '; ' + command;
    return ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand',
        Buffer.from(cmd, 'utf16le').toString('base64')];
}

function run(exe, args, shown, timeoutMs, log) {
    log('run: ' + exe + ' ' + shown);
    return new Promise(resolve => {
        cp.execFile(exe, args, { timeout: timeoutMs, windowsHide: true, maxBuffer: 4 * 1024 * 1024 }, (err, stdout, stderr) => {
            const out = String(stdout || '').trim();
            if (out) log(out.split(/\r?\n/).map(l => '    ' + l).join('\n'));
            if (err) log('  failed: ' + err.message + (stderr ? ' ' + String(stderr).trim().slice(0, 500) : ''));
            resolve({ ok: !err, code: err ? err.code : 0, why: err ? cliWhy(err) : '', stdout: String(stdout || '') });
        });
    });
}

function runPs(exe, loader, command, timeoutMs, log) {
    return run(exe, psArgs(loader, command), '(loads ' + loader + ') ' + command, timeoutMs, log);
}

// The last word of an answer's lines that matches, else ''. Pure.
function lastSaid(stdout, re) {
    const hit = String(stdout || '').split(/\r?\n/).map(s => s.trim()).filter(s => re.test(s));
    return hit.length ? hit[hit.length - 1] : '';
}

// the last line that is True or False, else null: no answer at all
function lastBool(stdout) {
    const l = lastSaid(stdout, /^(True|False)$/);
    return l ? l === 'True' : null;
}

// Get-ExecutionPolicy as a user's own shell sees it: a plain -Command, which
// even Restricted allows, and no -ExecutionPolicy of ours in the way
async function policyOf(exe, log) {
    const r = await run(exe, ['-NoProfile', '-NonInteractive', '-Command', '(Get-ExecutionPolicy).ToString()'],
        '-Command (Get-ExecutionPolicy).ToString()', 30000, log);
    return lastSaid(r.stdout, /\S/) || null;
}

// a policy under which the profile line cannot run. Pure.
function blocksProfile(policy) { return policy === 'Restricted' || policy === 'AllSigned'; }

// RemoteSigned for this user in this PowerShell; true when it took - a group
// policy can overrule it
async function allowScripts(exe, log) {
    await run(exe, ['-NoProfile', '-NonInteractive', '-Command', 'Set-ExecutionPolicy -Scope CurrentUser RemoteSigned -Force'],
        '-Command Set-ExecutionPolicy -Scope CurrentUser RemoteSigned -Force', 30000, log);
    return !blocksProfile(await module.exports._policyOf(exe, log));
}

const texts = {
    keptOld: (name) => name + ' in this extension does not run on this PC (Windows blocks the program - it is not signed), so nothing was replaced and the version here stays.',
    older: (there, mine) => 'The tool folder holds ' + there + ', newer than this extension\'s ' + mine + '. Put ' + mine + ' over it?',
    platform: 'Cyberdeck Mk.5 runs on Windows and Mac only for now - not on Linux. Nothing was installed.',
    ask: 'Cyberdeck Mk.5: add chatrm, chatq and cyberdeck to your PowerShell profile, so every new terminal has them? The profile is backed up first.',
    askPolicy: (p) => 'Cyberdeck Mk.5: add chatrm, chatq and cyberdeck to your PowerShell profile, so every new terminal has them? ' +
        'PowerShell\'s execution policy is ' + p + ', which would stop that line, so Add also allows local scripts for your user (RemoteSigned). The profile is backed up first.',
    policyHave: (p) => 'Your PowerShell profile loads the chat commands, but PowerShell\'s execution policy is ' + p +
        ', so it never runs. Allow local scripts for your user (RemoteSigned)?',
    policyStuck: 'The execution policy did not change - a group policy decides it on this machine - so the profile line was not added.',
    installed: (v, folder) => 'Cyberdeck Mk.5 ' + v + ' put its PowerShell commands in ' + folder + '.',
    updated: (v) => 'Chat Manager\'s PowerShell commands are now ' + v + '. Terminals already open keep the old ones until reopened.',
    skew: (folder, disk, mine) => 'The scripts in ' + folder + ' are ' + disk + ' and this extension is ' + mine +
        '. It never writes into a git checkout - pull to match.',
    unknown: (folder) => 'The scripts in ' + folder + ' carry no version this extension can read, so it leaves them as they are.',
    foreign: (folder) => folder + ' holds other files and is not Chat Manager\'s folder, so nothing was put there. Set chatManager.folder to an empty or new folder.',
    copyFailed: (folder, m, fromSetting) => 'Cyberdeck Mk.5 could not put its PowerShell commands in ' + folder +
        (fromSetting ? ' (from chatManager.folder)' : '') + ': ' + m + '. Chat Manager: Show log has the details.',
    folderUnusable: (folder, m, defaultHasCopy, def) => 'chatManager.folder is ' + folder + ', which Cyberdeck Mk.5 cannot write to (' + m + ').' +
        (defaultHasCopy ? ' A working copy is already in ' + def + '.' : '') + ' Use the default, ' + def + ', instead?',
    fallback: (def) => 'The profile line uses the copy in ' + def + ' until chatManager.folder can be written.',
    added: 'Added. New terminals have the chat commands; type chat for the list.',
    addFailed: 'The chat commands could not be added to your PowerShell profile. Chat Manager: Show log has the details, and Chat Manager: Install terminal commands tries again.',
    present: 'Your PowerShell profile already loads the chat commands.',
    blocked: (name) => name + ' is missing or Windows blocked it (it is not signed). See \'Windows blocks the program\' in the guide, or run chatdoctor.',
    macMissing: (name) => name + ' is missing. Reinstall the extension, or run install.ps1 again.',
    macNotExecutable: (exe) => exe + ' is not executable. Run: chmod 755 ' + exe,
    macRefused: (exe) => 'macOS did not run ' + exe + '. If it was downloaded in a browser, run: xattr -d com.apple.quarantine ' + exe,
    old: (name, exe) => name + ' is older than this extension and has no such command (' + exe + '). Update the tool folder.',
    slowStart: (name) => name + ' did not answer within 60 seconds. A virus scanner\'s first look at a new program can take that long; the next command starts it again.',
    failedStart: (name, code) => name + ' started and ended with ' + code + ' when asked its version. Chat Manager: Show log has the details.',
    notRestarted: (why) => 'Chat Manager was updated, but a running watcher and overlay could not be asked to restart, so they are still the old version. ' +
        why + ' To restart the overlay: cyberdeck -Stop, then cyberdeck.',
    noPayload: 'This build of the extension carries no scripts - nothing to install.'
};

// The profile step. Which PowerShells load the commands and which lack the
// line - one that cannot be asked counts as neither - and each one's policy;
// after files changed, chatinstall where the line already is and one restart
// of a running watcher and overlay; the question where one lacks the line;
// chatinstall where the owner said Add (the policy first, where it would
// stop the line); the answer kept only once the line is really there.
// True where some PowerShell loads the line at the end.
async function profileStep(o) {
    const vscode = vs();
    const m = module.exports;
    const { folder, loader, version, action, force, log } = o;
    const exes = m._hosts();
    if (!exes.length) { log('setup: no PowerShell found'); return false; }
    const have = [], lacking = [], policy = {};
    for (const exe of exes) {
        const b = lastBool((await m._runPs(exe, loader, PROBE, 60000, log)).stdout);
        if (b === null) { log('setup: could not tell whether ' + exe + ' loads the commands - left alone'); continue; }
        (b ? have : lacking).push(exe);
        policy[exe] = await m._policyOf(exe, log);
    }
    // before any question: one nobody answers must not leave a running
    // watcher and overlay on the old code
    const changed = action === 'install' || action === 'update';
    if (changed) {
        for (const exe of have) await m._runPs(exe, loader, 'chatinstall -NoRestart *>&1 | Out-String -Width 200', CHATINSTALL_MS, log);
        const restart = await m._askCli(folder, ['restart-background'], { timeout: 60000 });
        log('setup: restart-background ' + (restart.why ? 'failed: ' + restart.detail : JSON.stringify(restart.json)));
        // the old watcher and overlay go on running: said, not only logged
        if (restart.why && restart.why !== 'none' && action === 'update') {
            const known = notRun(restart.why, restart.exe, process.platform, restart.code);
            if (known) firstSaid(restart.why, process.platform);
            vscode.window.showWarningMessage(texts.notRestarted(known ||
                (restart.why === 'timeout' ? 'chatq-cli did not answer in time.' : 'Chat Manager: Show log says why.')));
        }
    }
    let state = readState(folder);
    const added = [], failed = [];
    if (shouldAsk(state, lacking, version, force)) {
        const blocked = lacking.filter(e => blocksProfile(policy[e]));
        const pick = await vscode.window.showInformationMessage(
            blocked.length ? texts.askPolicy(policy[blocked[0]]) : texts.ask, 'Add', 'Not now', 'Never');
        if (pick === 'Add') {
            for (const exe of lacking) {
                if (blocksProfile(policy[exe]) && !(await m._allowScripts(exe, log))) {
                    vscode.window.showWarningMessage(texts.policyStuck);
                    failed.push(exe);
                    continue;
                }
                await m._runPs(exe, loader, 'chatinstall -NoRestart *>&1 | Out-String -Width 200', CHATINSTALL_MS, log);
                (lastBool((await m._runPs(exe, loader, PROBE, 60000, log)).stdout) === true ? added : failed).push(exe);
            }
        }
        state = readState(folder);
        if (pick === 'Never') state.profile = 'never';
        else if (pick === 'Add' && !failed.length) state.profile = 'yes';
        else state.notNowFor = version;
        writeState(folder, state);
    } else if (!lacking.length && have.length && state.profile !== 'yes') {
        state.profile = 'yes';
        writeState(folder, state);
        if (force) vscode.window.showInformationMessage(texts.present);
    }
    if (added.length) vscode.window.showInformationMessage(texts.added);
    if (failed.length) vscode.window.showWarningMessage(texts.addFailed);
    // a line already there that the policy never lets run: offered once a
    // version, or whenever asked from the palette
    const stuck = have.filter(e => blocksProfile(policy[e]));
    state = readState(folder);
    if (stuck.length && (force || state.policyAskedFor !== version)) {
        state.policyAskedFor = version;
        writeState(folder, state);
        if (await vscode.window.showWarningMessage(texts.policyHave(policy[stuck[0]]), 'Allow', 'Not now') === 'Allow') {
            for (const exe of stuck) if (!(await m._allowScripts(exe, log))) vscode.window.showWarningMessage(texts.policyStuck);
        }
    }
    return have.length > 0 || added.length > 0;
}

// Can the folder be written at all - null when it can, else why not. Tried
// before any copy: a drive that refuses even a mkdir (D:\ with no rights)
// would otherwise fail inside the lock, where the note of it cannot be
// written either.
function usable(folder) {
    const probe = path.join(folder, 'data', '.probe-' + process.pid);
    try {
        fs.mkdirSync(path.join(folder, 'data'), { recursive: true });
        fs.writeFileSync(probe, '');
        fs.unlinkSync(probe);
        return null;
    } catch (e) {
        try { fs.unlinkSync(probe); } catch (e2) { }
        return (e && e.message) || String(e);
    }
}

// src/ files past releases had. Those this package has none of are removed
// from the folder by name - never another file, nothing in data/ but the stop
// asked of a PowerShell watcher from before, which is waited for first. While
// it runs they stay.
const RETIRED = ['agy-hub-run', 'agyhub', 'alerts', 'ask', 'ask-hook', 'auto-continue', 'chatrm', 'codex-appserver',
    'codex-sidebar-run', 'commands', 'console', 'core', 'host-work', 'icon', 'live-chats', 'native-step', 'overlay',
    'overlay-data', 'overlay-host', 'overlay-mac', 'overlay-step', 'overlay-windows', 'permit', 'phone', 'phone-board',
    'phone-down', 'phone-extras', 'phone-setup', 'phone-setup-ops', 'providers', 'queue', 'watcher'];
const RETIRE_WAIT_MS = 10 * 60000;

// whether pid is a PowerShell's, as the watcher of releases before was
function isPowerShell(pid, platform) {
    const win = (platform || process.platform) === 'win32';
    try {
        const r = cp.spawnSync(win ? 'tasklist' : 'ps', win ? ['/FI', 'PID eq ' + pid, '/FO', 'CSV', '/NH'] : ['-p', String(pid), '-o', 'comm='],
            { encoding: 'utf8', windowsHide: true, timeout: 10000 });
        return (win ? /^"(powershell|pwsh)\.exe"/im : /(^|\/)pwsh\s*$/m).test(String(r.stdout || ''));
    } catch (e) { return false; }
}

// Whether pid is that watcher's and not, watcher.pid being stale, some
// terminal's that got its number: the watcher holds data/watcher.lock
// (chatq's alive check tries that lock). A Mac's lock is not one node can see, so there the
// command line is asked: the watcher's ran Invoke-ChatqWatchLoop.
function isOldWatcher(pid, folder, platform) {
    const m = module.exports;
    const on = platform || process.platform;
    if (pid === process.pid || !m._isPowerShell(pid, on)) return false;
    if (on === 'win32') {
        try { m._openForWrite(path.join(folder, 'data', 'watcher.lock')); return false; }
        catch (e) { return !e || e.code !== 'ENOENT'; }
    }
    const enc = /-EncodedCommand\s+(\S+)/i.exec(m._commandOf(pid));
    return !!enc && Buffer.from(enc[1], 'base64').toString('utf16le').includes('Invoke-ChatqWatchLoop');
}

function commandOf(pid) {
    try {
        const r = cp.spawnSync('ps', ['-ww', '-p', String(pid), '-o', 'command='], { encoding: 'utf8', timeout: 10000 });
        return String(r.stdout || '');
    } catch (e) { return ''; }
}

// Removes them, and resolves to their names. opts: waitMs, pollMs and platform for the tests.
async function retire(payload, folder, log, opts) {
    const m = module.exports;
    const o = opts || {};
    const file = (root, n) => path.join(root, 'src', n + '.ps1');
    const gone = RETIRED.filter(n => fs.existsSync(file(folder, n)) && !fs.existsSync(file(payload, n)));
    if (!gone.length) return [];
    let pid = 0;
    try { pid = Number(fs.readFileSync(path.join(folder, 'data', 'watcher.pid'), 'utf8').trim()) || 0; } catch (e) { }
    const running = () => isOldWatcher(pid, folder, o.platform);
    if (pid > 0 && running()) {
        log('setup: asking the old PowerShell watcher (' + pid + ') to stop');
        try { fs.writeFileSync(path.join(folder, 'data', 'stop'), 'stop'); } catch (e) { log('setup: could not ask: ' + e.message); }
        const until = Date.now() + (o.waitMs !== undefined ? o.waitMs : RETIRE_WAIT_MS);
        while (running() && Date.now() < until) await new Promise(r => setTimeout(r, o.pollMs || 500));
        if (running()) { log('setup: it is still running - the old files in src stay'); return []; }
    }
    const removed = [];
    for (const n of gone) {
        try { fs.unlinkSync(file(folder, n)); removed.push(n); } catch (e) { log('setup: could not remove src/' + n + '.ps1: ' + e.message); }
    }
    if (removed.length) log('setup: removed from src, of releases before: ' + removed.join(', '));
    return removed;
}

// the copy, under the install lock: 'copied', 'elsewhere' (another window
// holds the lock), 'done' (another window finished it meanwhile) or 'failed'
function copyUnderLock(o) {
    const vscode = vs();
    const { payload, folder, bundled, action, git, log, fromSetting, quiet, why } = o;
    const data = path.join(folder, 'data');
    const lock = path.join(data, 'install.lock');
    const fail = (e) => {
        log('setup: copying into ' + folder + ' failed: ' + (e && e.message));
        // why: the reason, for a caller that speaks for itself (quiet)
        if (why) why.msg = e && e.message;
        const state = readState(folder);
        if (state.failedFor !== bundled) {
            state.failedFor = bundled;
            try { writeState(folder, state); } catch (e2) { }
            if (!quiet) vscode.window.showWarningMessage(texts.copyFailed(folder, e && e.message, fromSetting));
        }
        return 'failed';
    };
    try {
        fs.mkdirSync(data, { recursive: true });
        if (!takeLock(lock, Date.now(), COPY_STALE_MS)) { log('setup: another window is installing'); return 'elsewhere'; }
    } catch (e) { return fail(e); }
    try {
        // again under the lock: another window may have just done it
        const loader = findLoader(folder);
        const now = decide({ bundled, loader: !!loader, onDisk: loader ? readVersionFile(loader) : null, git, foreign: false });
        if (now !== action) { log('setup: done meanwhile'); return 'done'; }
        copyPayload(payload, folder, log);
        log('setup: copied ' + bundled + ' into ' + folder);
        return 'copied';
    } catch (e) { return fail(e); } finally { releaseLock(lock); }
}

// On activation, in every window, and from the command palette (force).
// onReady, when given, is called once the loader is in place - copied here,
// or there already - and before the profile step, whose question may never
// be answered: what needs only the loader need not wait on that. Where
// nothing is to be copied it is called before the first await, so a caller
// needs no look of its own at the loader; where a copy is due, only once it
// is whole - and not at all while another window is copying, or where the
// copy failed, since the scripts may then be half old and half new.
async function setUp(o) {
    const vscode = vs();
    const { extensionPath, folder, log, force, onReady, defaultFolder, fromSetting, onPick } = o;
    if (!path.isAbsolute(folder)) { log('setup: not a full path, nothing done: ' + folder); return 'none'; }
    if (!binOf(o.platform || process.platform)) {
        log('setup: ' + texts.platform);
        if (force || !module.exports._saidPlatform) { module.exports._saidPlatform = true; vscode.window.showWarningMessage(texts.platform); }
        return 'none';
    }
    const payload = path.join(extensionPath, 'payload');
    const bundled = readVersionFile(path.join(payload, LOADER));
    const loader = path.join(folder, LOADER);
    // a folder from before 0.11.11 has only the old name: an update, not an
    // install
    const found = findLoader(folder);
    const hasLoader = !!found;
    const onDisk = hasLoader ? readVersionFile(found) : null;
    const git = module.exports._inGitCheckout(folder);
    const foreign = !hasLoader && isForeign(folder);
    let action = decide({ bundled, loader: hasLoader, onDisk, git, foreign });
    log('setup: ' + action + ' - carries ' + (bundled || 'nothing') + ', ' + folder + ' has ' +
        (hasLoader ? (onDisk || 'a loader of no readable version') : 'nothing') + (git ? ' (in a git checkout)' : ''));
    if (force && !bundled && !hasLoader) { vscode.window.showWarningMessage(texts.noPayload); return action; }
    // an older version chosen: asked only of a click, never on activation
    let chosen = false;
    if (action === 'newer' && force) {
        const yes = 'Install ' + bundled;
        chosen = await vscode.window.showWarningMessage(texts.older(onDisk, bundled), { modal: true }, yes) === yes;
    }
    // not our folder: nothing written there, not even a note of having said so
    if (action === 'foreign') {
        if (force || !module.exports._saidForeign) { module.exports._saidForeign = true; vscode.window.showWarningMessage(texts.foreign(folder)); }
        return action;
    }
    const ready = () => {
        if (!onReady || !fs.existsSync(loader)) return;
        try { onReady(); } catch (e) { log('setup: onReady failed: ' + (e && e.message)); }
    };
    // A folder from chatManager.folder that cannot be written, with the
    // default to fall back on: offered, never taken silently. Not awaited -
    // a toast nobody answers must not hold setup, and the next run, up.
    const pickable = fromSetting && defaultFolder && path.resolve(folder).toLowerCase() !== path.resolve(defaultFolder).toLowerCase();
    // failedFor cannot be kept on an unwritable folder, so an automatic run
    // speaks once per window session; a forced one every time
    const failedWith = async (msg, unwritable) => {
        if (o.onFailed) { try { o.onFailed(msg); } catch (e) { } }
        if (force || !module.exports._saidUnusable) {
            module.exports._saidUnusable = true;
            if (pickable) {
                const has = !!findLoader(defaultFolder);
                Promise.resolve(vscode.window.showWarningMessage(texts.folderUnusable(folder, msg, has, defaultFolder), 'Use default', 'Open setting'))
                    .then(pick => { if (pick && onPick) onPick(pick); }, () => { });
            } else if (unwritable) {
                vscode.window.showWarningMessage(texts.copyFailed(folder, msg, fromSetting));
            }
        }
        // the profile line from the default's copy, under its own ask lock,
        // as the normal path takes: the commands still reach a new terminal
        if (force && pickable) {
            const there = findLoader(defaultFolder);
            if (!there) return;
            const ask = path.join(defaultFolder, 'data', 'ask.lock');
            try {
                fs.mkdirSync(path.join(defaultFolder, 'data'), { recursive: true });
                if (!takeLock(ask, Date.now(), 0)) { log('setup: another window is asking'); return; }
            } catch (e) { log('setup: cannot write ' + path.join(defaultFolder, 'data') + ': ' + e.message); return; }
            try {
                // said only where a PowerShell really loads the line now - not
                // after Not now or a failed add
                if (await module.exports._profileStep({ folder: defaultFolder, loader: there, version: readVersionFile(there), action: 'none', force, log })) {
                    vscode.window.showInformationMessage(texts.fallback(defaultFolder));
                }
            } finally { releaseLock(ask); }
        }
    };
    if (action === 'install' || action === 'update' || chosen) {
        // a failed update leaves the version that worked: one whose programs
        // do not run here replaces nothing
        if (action !== 'install') {
            const blocked = await module.exports._blockedPayload(payload, bundled, log);
            if (blocked) { log('setup: ' + blocked); vscode.window.showWarningMessage(blocked); return 'failed'; }
        }
        const why = {};
        const bad = module.exports._usable(folder);
        let r;
        if (bad) { log('setup: ' + folder + ' cannot be written: ' + bad); why.msg = bad; r = 'failed'; }
        else r = copyUnderLock({ payload, folder, bundled, action, git, log, fromSetting, why, quiet: !!pickable });
        // done: another window's copy is whole; failed or elsewhere, what is
        // there may be half old and half new
        if (r === 'done') ready();
        if (r === 'failed') await failedWith(why.msg, !!bad);
        if (r !== 'copied') return r === 'done' ? 'none' : r;
        if (chosen) action = 'update';
        // not awaited: a watcher running a job stops only when it ends, and
        // setup must not wait on that
        module.exports._retire(payload, folder, log).catch(e => log('setup: removing old files failed: ' + (e && e.message)));
        await module.exports._startCli(folder, bundled, log);
        await module.exports._startPanel(folder, bundled, log);
    }
    ready();
    const notice = action === 'skew' || action === 'unknown';
    if (!notice && !fs.existsSync(loader)) return action;
    const version = readVersionFile(loader);
    const probe = action !== 'unknown' && (force || needsProbe(action, readState(folder), version));
    if (!notice && !probe) return action;
    // one window speaks; the others leave it to that one for a while
    const ask = path.join(folder, 'data', 'ask.lock');
    try {
        fs.mkdirSync(path.join(folder, 'data'), { recursive: true });
        if (!takeLock(ask, Date.now(), force ? 0 : ASK_STALE_MS)) { log('setup: another window is asking'); return action; }
    } catch (e) { log('setup: cannot write ' + path.join(folder, 'data') + ': ' + e.message); return action; }
    try {
        if (action === 'skew') sayOnce(folder, 'skew ' + onDisk + '/' + bundled, () => vscode.window.showInformationMessage(texts.skew(folder, onDisk, bundled)), log);
        if (action === 'unknown') sayOnce(folder, 'unknown ' + bundled, () => vscode.window.showWarningMessage(texts.unknown(folder)), log);
        // through the exports, so the tests can stand in for PowerShell
        if (probe) await module.exports._profileStep({ folder, loader, version, action, force, log });
    } finally { releaseLock(ask); }
    if (action === 'install') vscode.window.showInformationMessage(texts.installed(bundled, folder));
    else if (action === 'update') vscode.window.showInformationMessage(texts.updated(bundled));
    return action;
}

module.exports = {
    setUp, OLD_ID, RENAMED_FROM, LOADER, OLD_LOADER, texts, psQuote, windowsPowerShell, lastSaid, readJson,
    _readVersion: readVersion, _compareVersions: compareVersions, _decide: decide, _needsProbe: needsProbe,
    _shouldAsk: shouldAsk, _takeLock: takeLock, _releaseLock: releaseLock, _readState: readState, _writeState: writeState,
    _retire: retire, _isPowerShell: isPowerShell, _isOldWatcher: isOldWatcher, _commandOf: commandOf, _retired: RETIRED, _copyPayload: copyPayload, _copyBin: copyBin, _pruneBin: pruneBin, _stableExe: stableExe, _startCli: startCli, _startPanel: startPanel, _blockedPayload: blockedPayload, _run: run, _psArgs: psArgs, _lastBool: lastBool, _blocksProfile: blocksProfile,
    _inGitCheckout: inGitCheckout, _isForeign: isForeign, _findLoader: findLoader, _stubText: stubText,
    // replaced by the tests, which start no PowerShell - and stand in for
    // an exe Windows holds, which no file of node's own can be
    _put: put, _stablePut: (a, b) => put(a, b, (x, y) => module.exports._rename(x, y)), _putExec: putExec, _chmod: (p, m) => fs.chmodSync(p, m), _renameFile: renameHeld,
    _rename: (a, b) => fs.renameSync(a, b), _sleep: (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms), _unlinkFile: (p) => fs.unlinkSync(p),
    _renameDir: (a, b) => fs.renameSync(a, b),
    _openForWrite: (p) => fs.closeSync(fs.openSync(p, 'r+')), _rmDir: (p) => fs.rmSync(p, { recursive: true, force: true }),
    _nativeOf: nativeOf, _nativeUse: nativeUse, _firstSaid: firstSaid, _forgetSaid: forgetSaid, _askCli: askCli, _execCli: (exe, args, opts, done) => cp.execFile(exe, args, opts, done), _cliWhy: cliWhy, notRun, binOf,
    _hosts: hosts, _runPs: runPs, _policyOf: policyOf, _allowScripts: allowScripts, _profileStep: profileStep, _usable: usable,
    _saidForeign: false, _saidUnusable: false
};
