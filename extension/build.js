// Builds what the package carries besides the extension itself: payload/ -
// the loader and exactly the parts its list names, the native exe (the panel
// and the watcher in one) where CHATQ_OVERLAY_EXE names it (stageBin), and
// build.json, the stamp of the commit and changes it was built from (stamp)
// and whether that exe is the watcher too - and the two files the Marketplace
// listing shows: the repo's LICENSE, and its CHANGELOG cut short
// (publicChangelog). vsce runs it before every package and publish
// (vscode:prepublish); so can you:
//
//     node extension/build.js
//
// tools/sync-public.ps1 has it cut the public repo's CHANGELOG the same way,
// building nothing:
//
//     node extension/build.js --public-changelog <from> <to>
//
// It fails, and nothing gets packed, when the extension's version is not the
// script's, a script is not pure ASCII, the listing's README or CHANGELOG
// holds an SVG image, which the Marketplace refuses, or the exe named is
// not this version's.
const fs = require('fs');
const path = require('path');
const setup = require('./setup');

const here = __dirname;
const root = path.dirname(here);
const fail = (m) => { console.error('build: ' + m); process.exit(1); };

// the part names in the loader's own list, in its order
function partsOf(loaderText) {
    const line = /^\$chatParts = (.+)$/m.exec(loaderText);
    return line ? [...line[1].matchAll(/'([^']+)'/g)].map(m => m[1]) : [];
}

// The scripts in src/ that the loader does not load but something starts by
// path: the question hook's launcher, which Claude Code starts on its own
// (src/ask.ps1), the helper step chatqd starts (native/SPEC.md 3.6), the
// overlay collector's (3.9) and the one the native phone setup window starts
// for each action (docs/phone-setup-slint-spec.md 4.1), and the bridge a
// hub run is started as in agy's place (src/agy-hub-run.ps1), and the one a
// Codex sidebar run is started as in codex's (src/codex-sidebar-run.ps1). The package carries
// these beside the loader's parts; tests/extension-check.js fails when a
// file in src/ is in neither list.
const EXTRAS = ['ask-hook', 'agy-hub-run', 'codex-sidebar-run', 'native-step', 'overlay-step', 'phone-setup-ops'];

// an image in Markdown or HTML whose address ends in .svg. Pure.
function svgImages(md) {
    const found = [];
    for (const m of String(md).matchAll(/!\[[^\]]*\]\(([^)\s]+)[^)]*\)|<img[^>]+src=["']([^"']+)["']/gi)) {
        const url = m[1] || m[2];
        if (/\.svg(\?|#|$)/i.test(url)) found.push(url);
    }
    return found;
}

// the versions people outside are told of, besides the newest: what the tool
// can do that it could not before. The rest - fixes, inner work, its old
// names - is in the private repo's changelog alone. Add a version here when
// its heading should stay public after the next one.
const MILESTONES = [
    '1.6.46', '1.6.45', '1.6.44', '1.6.43', '1.6.42', '1.6.38', '1.6.29', '1.6.26', '1.6.19', '1.6.7', '1.6.2', '1.5.5', '1.5.0', '1.4.5', '1.4.3', '1.4.2',
    '1.3.35', '1.3.26', '1.3.25', '1.3.22', '1.3.20', '1.3.9', '1.0.0', '0.12.5', '0.10.4', '0.9.0', '0.8.0', '0.7.0',
    '0.4.0', '0.3.0', '0.1.0'];

// The changelog other people get: the newest version and each milestone, its
// heading, and the paragraph right under it when there is one. The bullets,
// whatever follows them and "Unreleased" stay in the private repo, so a
// version says more in public only when a paragraph is written above its
// bullets. Pure.
function publicChangelog(md, milestones = MILESTONES) {
    const out = ['# Changelog'];
    for (const section of String(md).replace(/\r\n/g, '\n').split(/^(?=## )/m)) {
        const v = /^## (\d+\.\d+\.\d+)/.exec(section);
        if (!v || (out.length > 1 && !milestones.includes(v[1]))) continue;
        const [heading, ...rest] = section.split('\n');
        out.push(heading.trimEnd());
        const first = rest.join('\n').trim().split(/\n\s*\n/)[0];
        const intro = first.split(/^\s*(?:[-*+]|\d+[.)]|#+)\s/m)[0].trim();
        if (intro) out.push(intro);
    }
    return out.join('\n\n') + '\n';
}

function isAscii(buf) { for (const b of buf) if (b > 127) return false; return true; }

const TARGET = 'x86_64-pc-windows-msvc';
// the desk device's board: its firmware's folder beside TARGET's
const BOARD = 'esp32s3-175c';
const NOTICES = 'THIRD-PARTY-NOTICES.html';

// An x64 Windows exe: MZ, then the PE header where e_lfanew points, its
// machine AMD64. Pure.
function isWinX64Exe(buf) {
    if (!buf || buf.length < 64 || buf[0] !== 0x4d || buf[1] !== 0x5a) return false;
    const pe = buf.readUInt32LE(0x3c);
    return pe + 6 <= buf.length && buf.readUInt32LE(pe) === 0x00004550 && buf.readUInt16LE(pe + 4) === 0x8664;
}

// what `<exe> <args>` prints, trimmed: `chatq-overlay --version`, or
// `chatqd version --root <R>`, which exits 2 (the scripts under R are another
// version) or 3 with its answer on stdout, so a non-zero exit that said
// something is returned, not thrown
function exeVersion(exe, args) {
    try {
        return String(require('child_process').execFileSync(exe, args || ['--version'],
            { timeout: 15000, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] })).trim();
    } catch (e) {
        const said = String(e.stdout || '').trim();
        if (said) return said;
        throw e;
    }
}

// The native exe (native/overlay: the panel, and under the name chatqd.exe the
// watcher of native/crates/chatqd), staged where the tool looks for it:
// payload/bin/<version>/x86_64-pc-windows-msvc/chatq-overlay.exe, from the
// file CHATQ_OVERLAY_EXE names, with the THIRD-PARTY-NOTICES.html that
// native/notices.ps1 wrote beside it (.github/workflows/test.yml). Staged once:
// extension/setup.js puts it under both names. It is staged only when it is an
// x64 Windows exe whose version is this version, asked both ways: --version,
// and as the watcher `version --root <the checkout>`, whose loader says this
// version (chatqd has no version answer without a root); anything else fails
// the build, and nothing is written. CHATQ_NO_CHATQD=1 - Chat Manager's
// package - says the exe is the panel alone, which is not asked as the watcher.
// o.facts.watcher is set to which it was, for build.json. With
// CHATQ_REQUIRE_BIN=1 - CI's package and publish - a missing exe or notices
// fail it too; without, a local build warns and packs no exe: the panel will
// not start on Windows, and the script watcher is the only engine. Throws what
// fails; returns the folder staged, or null when nothing was.
// The desk device's firmware, where tools/pack.ps1 put it in the folder beside
// the exe's (bin/<version>/esp32s3-175c), goes along; without it the Desk
// device page has no update to offer, and nothing else changes.
// Deferred: DEFERRED.md "Platform-specific VSIXes"
function stageBin(payload, version, env, o) {
    o = o || {};
    const warn = o.warn || ((m) => console.warn('build: warning: ' + m));
    const run = o.run || exeVersion;
    const required = env.CHATQ_REQUIRE_BIN === '1';
    const exe = env.CHATQ_OVERLAY_EXE;
    // null (warned) when the exe is missing and that is allowed
    const miss = (m) => {
        if (required) throw new Error(m + ' (CHATQ_REQUIRE_BIN=1)');
        warn(m + ' - packing no exe; the overlay will not start on Windows, and the script watcher stays the only engine');
        return null;
    };
    if (!exe) return miss('CHATQ_OVERLAY_EXE names no chatq-overlay.exe');
    if (!fs.existsSync(exe)) return miss(exe + ' is not there');
    if (!isWinX64Exe(fs.readFileSync(exe))) throw new Error(exe + ' is not an x64 Windows exe');
    const says = (args, want) => {
        let said;
        try { said = run(exe, args); } catch (e) { throw new Error(exe + ' ' + args.join(' ') + ' failed: ' + e.message); }
        if (said !== want) throw new Error(exe + ' ' + args.join(' ') + ' says "' + said + '", not ' + want);
    };
    says(['--version'], 'chatq-overlay ' + version);
    const watcher = env.CHATQ_NO_CHATQD !== '1';
    if (watcher) says(['version', '--root', o.root || root], 'chatqd ' + version + ' ' + TARGET);
    const notices = path.join(path.dirname(exe), NOTICES);
    const hasNotices = fs.existsSync(notices);
    if (!hasNotices) {
        if (required) throw new Error('no ' + NOTICES + ' beside ' + exe + ' (CHATQ_REQUIRE_BIN=1) - native\\stage.ps1 writes it with the checkout\'s data\\tools\\cargo-about\\bin\\cargo-about.exe (cargo about generate)');
        warn('no ' + NOTICES + ' beside ' + exe + ' - packing the exe without its licence notices; native\\stage.ps1 writes them with data\\tools\\cargo-about\\bin\\cargo-about.exe (cargo about generate)');
    }
    const to = path.join(payload, 'bin', version, TARGET);
    fs.mkdirSync(to, { recursive: true });
    fs.copyFileSync(exe, path.join(to, 'chatq-overlay.exe'));
    if (hasNotices) fs.copyFileSync(notices, path.join(to, NOTICES));
    const board = path.join(path.dirname(path.dirname(path.resolve(exe))), BOARD);
    if (fs.existsSync(board)) fs.cpSync(board, path.join(payload, 'bin', version, BOARD), { recursive: true });
    if (o.facts) o.facts.watcher = watcher;
    return to;
}

// git's answer in the extension's parent folder, or a throw where it is no
// checkout (a staged copy has no .git) or git is not installed. <dir>/.git is
// looked for before git is asked, so a staged copy inside another repo does not
// take that repo's commit; a .git file, as in Package's worktree, counts.
function gitIn(dir) {
    return (args) => {
        if (!fs.existsSync(path.join(dir, '.git'))) throw new Error('not a git checkout');
        return String(require('child_process').execFileSync('git', ['-C', dir].concat(args),
            { encoding: 'utf8', timeout: 30000, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] }));
    };
}

// What payload/build.json says of where this package came from: the version,
// the commit, and whether the files differed from it. `git(args)` returns
// git's stdout or throws. No git, or no repo, is no error: the commit then
// comes from CHATQ_COMMIT (a stage dir has no .git; tools/make-chat-manager.js
// names its checkout's HEAD there, a clean one) or GITHUB_SHA, else null, and
// dirty and changed stay null - "unknown" - unless CHATQ_COMMIT vouches for a
// clean copy. Dirty is not refused here: Publish and sync-public do that. Pure.
function stamp(version, env, git, now) {
    let commit = null, dirty = null, changed = null;
    try {
        const head = git(['rev-parse', 'HEAD']).trim();
        if (/^[0-9a-f]{40}$/.test(head)) {
            commit = head;
            const lines = git(['status', '--porcelain']).split(/\r?\n/).filter(Boolean);
            changed = lines.length;
            dirty = changed > 0;
        }
    } catch (e) { /* not a checkout */ }
    if (commit === null) {
        if (env.CHATQ_COMMIT) { commit = env.CHATQ_COMMIT; dirty = false; changed = 0; }
        else if (env.GITHUB_SHA) commit = env.GITHUB_SHA;
    }
    return { version, commit, dirty, changed, built: (now || new Date()).toISOString() };
}

function build() {
    const loaderPath = path.join(root, setup.LOADER);
    const loaderBuf = fs.readFileSync(loaderPath);
    const loader = loaderBuf.toString('latin1');
    const version = setup._readVersion(loader);
    const pkg = JSON.parse(fs.readFileSync(path.join(here, 'package.json'), 'utf8'));
    if (!version) fail('no $script:ChatVersion in ' + setup.LOADER);
    if (pkg.version !== version) fail('package.json is ' + pkg.version + ' but ' + setup.LOADER + ' is ' + version + ' - bump both together');
    const parts = partsOf(loader);
    if (!parts.length) fail('no $chatParts list in ' + setup.LOADER);

    // read before anything is written, so the stamp counts the user's changes only
    const stampOf = stamp(version, process.env, gitIn(root), new Date());
    const payload = path.join(here, 'payload');
    fs.rmSync(payload, { recursive: true, force: true });
    fs.mkdirSync(path.join(payload, 'src'), { recursive: true });
    const copy = (from, to) => {
        const buf = fs.readFileSync(from);
        if (/\.ps1$/i.test(from) && !isAscii(buf)) fail(path.relative(root, from) + ' is not pure ASCII');
        fs.writeFileSync(to, buf);
    };
    copy(loaderPath, path.join(payload, setup.LOADER));
    // a part into payload/src, or the build fails saying missing
    const copyPart = (name, missing) => {
        const from = path.join(root, 'src', name + '.ps1');
        if (!fs.existsSync(from)) fail(missing);
        copy(from, path.join(payload, 'src', name + '.ps1'));
    };
    for (const p of parts) copyPart(p, 'the loader lists src/' + p + '.ps1, which is not there');
    // files beside the parts that the loader does not load (EXTRAS)
    for (const extra of EXTRAS) copyPart(extra, 'src/' + extra + '.ps1 is not there');
    let bin = null;
    // whether the packed exe is the watcher too, which setup.js and
    // tools/install-local.ps1 read without starting it
    stampOf.watcher = false;
    try { bin = stageBin(payload, version, process.env, { facts: stampOf }); } catch (e) { fail(e.message); }
    fs.writeFileSync(path.join(payload, 'build.json'), JSON.stringify(stampOf) + '\n');
    fs.writeFileSync(path.join(here, 'CHANGELOG.md'), publicChangelog(fs.readFileSync(path.join(root, 'CHANGELOG.md'), 'utf8')));
    copy(path.join(root, 'LICENSE'), path.join(here, 'LICENSE'));
    for (const md of ['README.md', 'CHANGELOG.md']) {
        const svg = svgImages(fs.readFileSync(path.join(here, md), 'utf8'));
        if (svg.length) fail(md + ' shows SVG images, which the Marketplace refuses: ' + svg.join(', '));
    }
    console.log('build: ' + version + ', the loader and ' + parts.length + ' parts in payload/' + (bin ? ', and the native exe in ' + path.relative(here, bin) : ''));
    return { version, parts, bin, stamp: stampOf };
}

if (require.main === module) {
    const [verb, from, to] = process.argv.slice(2);
    if (verb === '--public-changelog') fs.writeFileSync(to, publicChangelog(fs.readFileSync(from, 'utf8')));
    else build();
}
module.exports = { build, _partsOf: partsOf, _extras: EXTRAS, _svgImages: svgImages, _publicChangelog: publicChangelog, _milestones: MILESTONES, _isAscii: isAscii, _isWinX64Exe: isWinX64Exe, _stageBin: stageBin, _exeVersion: exeVersion, _stamp: stamp };
