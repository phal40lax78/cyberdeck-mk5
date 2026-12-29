// Packs chat-manager.vsix: the extension with a panel-only native panel
// (native/overlay's `panel-only` feature, app::PANEL_ONLY) that is the
// watcher too, chatq-cli beside it, a short
// listing, no skin-pack commands in the palette, Chat Manager's name in
// what the scripts show and ~/Tools/Chat-Manager its tool folder. Same id as the full
// extension, so installing one replaces the other. Local use only: never
// published.
//
//     node tools/make-chat-manager.js <chatq-overlay.exe built --no-default-features --features panel-only,watcher> [<stage dir>] [<out dir>]
//
// The exe's THIRD-PARTY-NOTICES.html is taken from beside it, else from
// bin/<version>/ (the full exe's, which covers every crate this one has). The package
// is staged in <stage dir> (default: the OS temp folder) as a copy of the
// checkout's loader, src/ and extension/, packed there by vsce (which runs
// extension/build.js), and lands in <out dir> (default data/chat-manager/) with
// docs/install-chat-manager.md beside it as HOW-TO-INSTALL.md.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');

const root = path.dirname(__dirname);
const fail = (m) => { console.error('make-chat-manager: ' + m); process.exit(1); };

// <exe> [<stage dir>] [<out dir>], each resolved; the stage dir defaults to
// the OS temp folder, the out dir to data/chat-manager. Pure.
function parseArgs(argv, tmp, repo) {
    return {
        exe: argv[0] ? path.resolve(argv[0]) : null,
        stage: path.resolve(argv[1] || path.join(tmp, 'chat-manager-stage')),
        out: path.resolve(argv[2] || path.join(repo, 'data', 'chat-manager')),
    };
}
// The environment vsce's build.js runs in: the exe to stage, asked as the
// panel and as the watcher, chatq-cli and the notices required. Chat Manager's
// package is Windows', so no Mac exe the caller's environment names goes in.
// Pure.
function packEnv(env, exe) {
    const out = Object.assign({}, env, { CHATQ_OVERLAY_EXE: exe, CHATQ_REQUIRE_BIN: '1' });
    delete out.CHATQ_OVERLAY_MAC_EXE;
    delete out.CHATQ_REQUIRE_MAC;
    return out;
}
module.exports = { _parseArgs: parseArgs, _packEnv: packEnv };
if (require.main !== module) return; // loaded by a check: no packing

const { exe, stage, out } = parseArgs(process.argv.slice(2), os.tmpdir(), root);
if (!exe || !fs.existsSync(exe)) fail('name the panel-only chatq-overlay.exe');
const pkg = JSON.parse(fs.readFileSync(path.join(root, 'extension', 'package.json'), 'utf8'));
const version = pkg.version;

const NOTICES = 'THIRD-PARTY-NOTICES.html';
const exeDir = path.join(stage, 'exe');
let notices = path.join(path.dirname(exe), NOTICES);
if (!fs.existsSync(notices)) notices = path.join(root, 'bin', version, 'x86_64-pc-windows-msvc', NOTICES);
if (!fs.existsSync(notices)) fail('no ' + NOTICES + ' beside the exe nor in bin/' + version);

fs.rmSync(stage, { recursive: true, force: true });
fs.mkdirSync(exeDir, { recursive: true });
fs.copyFileSync(exe, path.join(exeDir, 'chatq-overlay.exe'));
fs.copyFileSync(notices, path.join(exeDir, NOTICES));
// the console program the chat* commands run, built beside the panel's exe
const cli = path.join(path.dirname(exe), 'chatq-cli.exe');
if (!fs.existsSync(cli)) fail('no chatq-cli.exe beside ' + exe + ' - cargo build -p chatq-cli into the same target dir');
fs.copyFileSync(cli, path.join(exeDir, 'chatq-cli.exe'));

// the checkout's layout, as build.js reads it: loader, src/, LICENSE and
// extension/ (its payload and old packages left out)
fs.copyFileSync(path.join(root, 'Chat-Session-Agent-Mk5.ps1'), path.join(stage, 'Chat-Session-Agent-Mk5.ps1'));
fs.copyFileSync(path.join(root, 'LICENSE'), path.join(stage, 'LICENSE'));
fs.cpSync(path.join(root, 'src'), path.join(stage, 'src'), { recursive: true });
const ext = path.join(stage, 'extension');
fs.cpSync(path.join(root, 'extension'), ext, {
    recursive: true,
    filter: (p) => !/[\\/](payload|node_modules)([\\/]|$)|\.vsix$/i.test(p),
});

// the listing: its name, words and palette
pkg.displayName = 'Chat Manager';
pkg.description = 'Every Claude Code chat on one compact always-on-top panel, prompts queued for the usage reset. Codex and Copilot too.';
pkg.contributes.commands = pkg.contributes.commands.filter(c => !/^chatManager\.skin/.test(c.command));
pkg.contributes.configuration.title = 'Chat Manager';
fs.writeFileSync(path.join(ext, 'package.json'), JSON.stringify(pkg, null, 4) + '\n');

// Chat Manager's name in every text the scripts and the extension show,
// and ~/Tools/Chat-Manager its default tool folder; the loader's file name
// and the project's URLs stay. Each folder rule must hit, so a moved line
// fails here instead of packing the old folder.
const rename = [
    [/Cyberdeck Mk\.5 - Command Every AI Agent/g, 'Chat Manager'],
    [/Cyberdeck Mk\.5/g, 'Chat Manager'],
    [/Chat Session Agent Mk\.5/g, 'Chat Manager'],
    [/\bMk\.5\b/g, 'Chat Manager'],
];
const folderRules = [
    [/'Tools', 'Chat-Session-Agent-Mk5'/g, "'Tools', 'Chat-Manager'"],
    [/Join-Path \$tools 'Chat-Session-Agent-Mk5'/g, "Join-Path $tools 'Chat-Manager'"],
    [/Tools([\\/])Chat-Session-Agent-Mk5(?!\w|\.ps1)/g, 'Tools$1Chat-Manager'],
];
const hits = folderRules.map(() => 0);
const texts = [path.join(stage, 'Chat-Session-Agent-Mk5.ps1'), path.join(ext, 'package.json')]
    .concat(fs.readdirSync(path.join(stage, 'src')).filter(n => /\.ps1$/i.test(n)).map(n => path.join(stage, 'src', n)))
    .concat(fs.readdirSync(ext).filter(n => /\.js$/i.test(n) && n !== 'build.js').map(n => path.join(ext, n)));
for (const f of texts) {
    let t = fs.readFileSync(f, 'latin1');
    for (const [re, to] of rename) t = t.replace(re, to);
    folderRules.forEach(([re, to], i) => { t = t.replace(re, (m, sep) => { hits[i]++; return to.replace('$1', typeof sep === 'string' ? sep : ''); }); });
    fs.writeFileSync(f, t, 'latin1');
}
folderRules.forEach(([re], i) => { if (!hits[i]) fail('no ' + re + ' to rename'); });

fs.writeFileSync(path.join(ext, 'README.md'), [
    '# Chat Manager',
    '',
    'Every Claude Code chat in one compact panel that stays on top of your',
    'windows: which chats work, which wait on you, which were cut off at the',
    'usage limit, and the prompts queued for when the limit resets. Codex and',
    'Copilot chats too.',
    '',
    'The panel starts with VS Code. Right-click it, or its tray icon, for the',
    'menu: the console and Settings (phone alerts and maintenance are in it).',
    'The command palette\'s',
    '**Chat Manager** commands do the rest.',
    '',
].join('\n'));
fs.writeFileSync(path.join(stage, 'CHANGELOG.md'), [
    '# Changelog',
    '',
    '## ' + version,
    '',
    'Chat Manager, the compact panel.',
    '',
].join('\n'));

// vsce runs build.js (vscode:prepublish), which stages the exe named here
fs.mkdirSync(out, { recursive: true });
const vsix = path.join(out, 'chat-manager.vsix');
const env = packEnv(process.env, path.join(exeDir, 'chatq-overlay.exe'));
// The stage dir has no .git, so build.js cannot read the commit there: name
// this checkout's HEAD for its build.json stamp (a CHATQ_COMMIT already set
// stands - the caller packs from a worktree it knows better).
if (!env.CHATQ_COMMIT && fs.existsSync(path.join(root, '.git'))) {
    try {
        const head = String(execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'],
            { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] })).trim();
        if (/^[0-9a-f]{40}$/.test(head)) env.CHATQ_COMMIT = head;
    } catch (e) { /* no git: the stamp's commit stays null */ }
}
execFileSync('npx', ['--no-install', '@vscode/vsce', 'package', '-o', vsix],
    { cwd: ext, env, stdio: 'inherit', shell: process.platform === 'win32' });
fs.copyFileSync(path.join(root, 'docs', 'install-chat-manager.md'), path.join(out, 'HOW-TO-INSTALL.md'));
console.log('make-chat-manager: ' + vsix);
