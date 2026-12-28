// The pipe check (TESTING.md "Permissions and questions", rust-port-spec Q15): a GUI-subsystem
// chatqd reads and writes piped stdio the way Claude Code starts it - a hook
// through Git Bash, an MCP server directly - and shows no window.
//
//     node tests/hook-pipe-check.js [path\to\chatqd.exe]
//
// The exe is the argument, CHATQ_PIPE_EXE, or native/target/release/chatqd.exe.
// Its scratch folder is data/pipe-check/ under the repo. The exit code is the
// number of failed checks.
const fs = require('fs');
const path = require('path');
const { spawn, spawnSync } = require('child_process');

let failed = 0, total = 0;
const check = (name, ok, note) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (note ? '  (' + note + ')' : ''));
};

if (process.platform !== 'win32') {
    console.log('  skip  Windows only');
    process.exit(0);
}

const repo = path.resolve(__dirname, '..');
const exe = path.resolve(process.argv[2] || process.env.CHATQ_PIPE_EXE ||
    path.join(repo, 'native', 'target', 'release', 'chatqd.exe'));
const bash = process.env.CHATQ_BASH || 'C:\\Program Files\\Git\\bin\\bash.exe';
const scratch = path.join(repo, 'data', 'pipe-check');
fs.rmSync(scratch, { recursive: true, force: true });
fs.mkdirSync(scratch, { recursive: true });
const fwd = (p) => p.replace(/\\/g, '/');
const sq = (s) => "'" + s.replace(/'/g, "'\\''") + "'";

if (!fs.existsSync(exe) || !fs.existsSync(bash)) {
    check('chatqd.exe and Git Bash are there', false, exe + ' / ' + bash);
    process.exit(1);
}

// the wrapper of native/SPEC.md 5.5.3, over a fallback that is only a marker here: the real
// PowerShell hook's own answers are the ask section's twin
const wrapper = (exePath) =>
    `[ -x ${sq(fwd(exePath))} ] && exec ${sq(fwd(exePath))} ask-hook --root ${sq(fwd(scratch))}; exec printf fallback`;

// Starts a process with piped stdio and no window, as Claude Code does.
const start = (cmd, args) => {
    const p = spawn(cmd, args, { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
    const o = { p, out: '', err: '', code: null, done: null };
    p.stdout.on('data', (d) => { o.out += d; });
    p.stderr.on('data', (d) => { o.err += d; });
    o.done = new Promise((res) => p.on('close', (c) => { o.code = c; res(o); }));
    p.stdin.on('error', () => {});
    return o;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (f, ms) => {
    const t = Date.now();
    while (Date.now() - t < ms) { if (f()) return true; await sleep(50); }
    return f();
};
const timeout = (o, ms) => Promise.race([o.done, sleep(ms).then(() => { o.p.kill(); return o; })]);

// EnumWindows for the pid: how many visible top-level windows it owns
const probe = path.join(scratch, 'probe.ps1');
fs.writeFileSync(probe, `
param([int]$ProcId)
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Wnd {
    delegate bool Cb(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Cb f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    public static int Count(uint pid) {
        int n = 0;
        EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) n++; return true; }, IntPtr.Zero);
        return n;
    }
}
'@
[Wnd]::Count([uint32]$ProcId)
`);
const windowsOf = (pid) => {
    const r = spawnSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', probe, String(pid)],
        { encoding: 'utf8', windowsHide: true });
    return parseInt((r.stdout || '').trim(), 10);
};

const lines = (s) => s.split('\n').filter((l) => l.length);

(async () => {
    // [ -x ] under Git Bash, for the real exe in the wrapper's path form
    const x = spawnSync(bash, ['-c', `[ -x ${sq(fwd(exe))} ]`], { windowsHide: true });
    check("[ -x '<exe>' ] is true under Git Bash for the real path", x.status === 0, 'exit ' + x.status);

    // the ask hook through the wrapper: stdin read to EOF, nothing written, exit 0
    for (const [label, bom] of [['no BOM', ''], ['a BOM', '\ufeff']]) {
        const o = start(bash, ['-c', wrapper(exe)]);
        o.p.stdin.end(Buffer.from(bom + '{"hook_event_name":"PermissionRequest"}', 'utf8'));
        await timeout(o, 15000);
        check(`ask-hook through bash, stdin with ${label}: exit 0, stdout empty`,
            o.code === 0 && o.out === '', `exit ${o.code}, stdout ${JSON.stringify(o.out)}`);
    }

    // a real question with no pairing under this root: the gate says off, one log line, nothing
    // written or printed. The held, answered and refused cases are the ask section's twin, which
    // has a registered chat and a sealed answer
    {
        const question = JSON.stringify({
            hook_event_name: 'PermissionRequest', tool_name: 'AskUserQuestion', session_id: 's-pipe',
            permission_mode: 'default', tool_input: { questions: [{ question: 'Q?', header: 'H', multiSelect: false, options: [] }] },
        });
        const o = start(bash, ['-c', wrapper(exe)]);
        o.p.stdin.end(Buffer.from('﻿' + question, 'utf8'));
        await timeout(o, 15000);
        const log = (() => { try { return fs.readFileSync(path.join(scratch, 'data', 'logs', 'ask.log'), 'utf8'); } catch { return ''; } })();
        check('ask-hook through bash, a question with no pairing: exit 0, stdout empty, the gate logged',
            o.code === 0 && o.out === '' && /\[\d+\] hook s-pipe - off: the dialog alone/.test(log) &&
            !fs.existsSync(path.join(scratch, 'data', 'ask')), `exit ${o.code}, stdout ${JSON.stringify(o.out)}, log ${JSON.stringify(log)}`);
    }

    // holding: the hook waits on stdin; no visible window belongs to the chatqd pid
    {
        const o = start(exe, ['ask-hook', '--root', scratch]);
        await sleep(300);
        const n = windowsOf(o.p.pid);
        check('ask-hook holds with no visible window', n === 0, 'windows ' + n);
        o.p.stdin.end();
        await timeout(o, 15000);
        check('ask-hook directly: exit 0, stdout empty', o.code === 0 && o.out === '', `exit ${o.code}`);
    }

    // the bridge, directly: initialize, tools/list and ping, with and without a BOM
    for (const [label, bom] of [['no BOM', ''], ['a BOM', '\ufeff']]) {
        const o = start(exe, ['permit', '--root', scratch, '--job', 'pipecheck', '--run', 'pipecheck']);
        const send = (m) => o.p.stdin.write(Buffer.from(m + '\n', 'utf8'));
        send(bom + '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}');
        send('{"jsonrpc":"2.0","method":"notifications/initialized"}');
        send('{"jsonrpc":"2.0","id":2,"method":"tools/list"}');
        send('{"jsonrpc":"2.0","id":3,"method":"ping"}');
        await until(() => lines(o.out).length >= 3, 10000);
        const r = lines(o.out).map((l) => { try { return JSON.parse(l); } catch { return null; } });
        check(`permit, ${label}: initialize echoes the protocol and names chatqpermit`,
            !!r[0] && r[0].id === 1 && r[0].result.protocolVersion === '2025-03-26' &&
            r[0].result.serverInfo.name === 'chatqpermit');
        check(`permit, ${label}: tools/list holds decide alone and ping answers`,
            !!r[1] && r[1].id === 2 && r[1].result.tools.length === 1 && r[1].result.tools[0].name === 'decide' &&
            !!r[2] && r[2].id === 3 && JSON.stringify(r[2].result) === '{}');
        check(`permit, ${label}: three replies for four lines (a notification gets none)`, lines(o.out).length === 3);
        if (!bom) {
            const n = windowsOf(o.p.pid);
            check('permit holds with no visible window', n === 0, 'windows ' + n);
        }
        o.p.stdin.end();
        await timeout(o, 15000);
        check(`permit, ${label}: stdin closed ends it with exit 0`, o.code === 0, 'exit ' + o.code);
    }
    {
        const o = start(exe, ['permit', '--root', scratch]);
        o.p.stdin.end();
        await timeout(o, 15000);
        check('permit with a bad argv exits 64', o.code === 64, 'exit ' + o.code);
    }
    {
        const o = start(exe, ['permit', '--root', scratch, '--job', 'j', '--run', 'r', '--wait', 'abc']);
        o.p.stdin.end();
        await timeout(o, 15000);
        check('permit with --wait abc exits 64', o.code === 64, 'exit ' + o.code);
    }
    {
        const o = start(exe, ['ask-hook']);
        o.p.stdin.end('{}');
        await timeout(o, 15000);
        check('ask-hook with no --root exits 0, stdout empty', o.code === 0 && o.out === '', `exit ${o.code}`);
    }

    // the bridge behind bash.exe's pipes, as a plugin's command would start it: the replies
    // come back through them, and a bare CR ends a line as ReadLineAsync ends it
    {
        const o = start(bash, ['-c',
            `exec ${sq(fwd(exe))} permit --root ${sq(fwd(scratch))} --job pipecheck --run pipecheck`]);
        o.p.stdin.write(Buffer.from(
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}\r' +
            '{"jsonrpc":"2.0","id":2,"method":"ping"}\n', 'utf8'));
        await until(() => lines(o.out).length >= 2, 10000);
        const r = lines(o.out).map((l) => { try { return JSON.parse(l); } catch { return null; } });
        check('permit through bash: both replies come back, the CR ending the first line',
            lines(o.out).length === 2 && !!r[0] && r[0].id === 1 && r[0].result.serverInfo.name === 'chatqpermit' &&
            !!r[1] && r[1].id === 2, `stdout ${JSON.stringify(o.out)}`);
        o.p.stdin.end();
        await timeout(o, 15000);
        check('permit through bash: stdin closed ends it with exit 0', o.code === 0, 'exit ' + o.code);
    }

    // the exe renamed away: the wrapper runs the line behind it
    {
        const o = start(bash, ['-c', wrapper(path.join(scratch, 'gone', 'chatqd.exe'))]);
        o.p.stdin.end('{}');
        await timeout(o, 15000);
        check('the exe missing: the line behind the wrapper runs', o.code === 0 && o.out === 'fallback',
            `exit ${o.code}, stdout ${JSON.stringify(o.out)}`);
    }

    // present but cannot run: a few bytes that are not text and not a program
    {
        const dir = path.join(scratch, 'standin');
        fs.mkdirSync(dir, { recursive: true });
        const fake = path.join(dir, 'chatqd.exe');
        fs.writeFileSync(fake, Buffer.from([0x00, 0x01, 0xff, 0xfe, 0x02, 0x80, 0x00, 0x03]));
        const o = start(bash, ['-c', wrapper(fake)]);
        o.p.stdin.end('{}');
        await timeout(o, 15000);
        console.log(`        stand-in exit code ${o.code}, stderr ${JSON.stringify(o.err.trim())}`);
        check('an exe that cannot run: not exit 2, nothing on stdout, the line behind it not reached',
            o.code !== 2 && o.out === '', `exit ${o.code}, stdout ${JSON.stringify(o.out)}`);
    }

    // the checkpoint hook's native part, as askplugin writes it (native/SPEC.md 5.5.3), over an
    // armed window under a root of its own and the same marker fallback
    {
        const root = path.join(scratch, 'ck');
        const data = path.join(root, 'data');
        fs.mkdirSync(path.join(data, 'checkpoint'), { recursive: true });
        const now = Math.floor(Date.now() / 1000);
        fs.writeFileSync(path.join(data, 'config.json'), '{"usage":{"checkpoint":90}}');
        fs.writeFileSync(path.join(data, 'checkpoint', 'gate'), '0 -\n');
        fs.writeFileSync(path.join(data, 'overlay.json'), JSON.stringify({
            header: { usage: [{ provider: 'claude', at: now * 1000, windows: [{ label: '5h', percent: 91, resetsAt: (now + 7200) * 1000 }] }] },
        }));
        const env = { ...process.env };
        delete env.CLAUDE_CONFIG_DIR;
        const run = (exePath) => spawnSync(bash, ['-c',
            `[ -x ${sq(fwd(exePath))} ] && /usr/bin/timeout 5 ${sq(fwd(exePath))} checkpoint-hook --root ${sq(fwd(root))} ` +
            `--session 0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0 --sub 0 2>/dev/null && exit 0; exec printf fallback`],
            { env, encoding: 'utf8', windowsHide: true, timeout: 15000 });
        const a = run(exe);
        check('checkpoint-hook through bash, a window over the line: exit 0, one line that tells the chat',
            a.status === 0 && lines(a.stdout).length === 1 && a.stdout.includes('additionalContext'),
            `exit ${a.status}, stdout ${JSON.stringify(a.stdout)}`);
        const b = run(exe);
        check('checkpoint-hook through bash, the same window again: exit 0, stdout empty',
            b.status === 0 && b.stdout === '', `exit ${b.status}, stdout ${JSON.stringify(b.stdout)}`);
        const c = run(path.join(scratch, 'gone', 'chatqd.exe'));
        check('checkpoint-hook, the exe missing: the line behind it runs',
            c.status === 0 && c.stdout === 'fallback', `exit ${c.status}, stdout ${JSON.stringify(c.stdout)}`);
        // the bound ends the real GUI-subsystem exe: ask-hook holds on an open stdin
        const held = path.join(scratch, 'held');
        const o = start(bash, ['-c', `/usr/bin/timeout 2 ${sq(fwd(exe))} ask-hook --root ${sq(fwd(held))}`]);
        await timeout(o, 15000);
        const left = spawnSync('powershell', ['-NoProfile', '-Command',
            `@(Get-CimInstance Win32_Process -Filter "Name='chatqd.exe'" | ? { $_.CommandLine -like '*pipe-check*held*' }).Count`],
            { encoding: 'utf8', windowsHide: true }).stdout.trim();
        check('timeout ends the exe: exit 124 and no chatqd left', o.code === 124 && left === '0',
            `exit ${o.code}, left ${left}`);
        o.p.stdin.end();
    }

    console.log(`${total - failed}/${total} passed`);
    process.exit(failed);
})();
