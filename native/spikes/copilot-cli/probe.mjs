// What GitHub Copilot CLI writes while it runs, seen with no GitHub login:
// the CLI's own "bring your own model" setting points it at a stub model in
// this file. Everything it keeps goes to a COPILOT_HOME made here, never to
// ~/.copilot.
//
//   node probe.mjs <copilot executable> <new empty folder> [case ...]
//
// Prints one JSON line per thing seen: the command's own lines, the files of
// the session's folder as they come and go, and each hook's input. The words
// in a prompt pick what the stub answers (reply(), below).
//
// Windows: the interactive cases start in a hidden console of their own.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { spawn, execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';

const [exe, root, ...only] = process.argv.slice(2);
if (!exe || !root) { console.error('node probe.mjs <copilot> <folder> [case ...]'); process.exit(2); }
const home = path.join(root, 'home');
const work = path.join(root, 'work');
const hookLog = path.join(root, 'hooks.jsonl');
for (const d of [path.join(home, 'hooks'), work]) fs.mkdirSync(d, { recursive: true });

const t0 = Date.now();
const say = (kind, o) => console.log(JSON.stringify({ t: Date.now() - t0, kind, ...o }));
const sleep = ms => new Promise(r => setTimeout(r, ms));

// ---- the stub model ------------------------------------------------------

function reply(messages, tools) {
    const last = messages[messages.length - 1];
    const text = m => typeof m.content === 'string' ? m.content : (m.content || []).map(p => p.text || '').join('');
    const asked = [...messages].reverse().find(m => m.role === 'user');
    const word = (/\b(PLAIN|SLOW|RUN|LOOK|ASK|LIMIT|WRITE)\b/.exec(asked ? text(asked) : '') || [])[1] || 'PLAIN';
    if (last.role === 'tool') return { text: `after the tool: ${text(last).slice(0, 80)}`, wait: 300 };
    const has = n => tools.includes(n);
    const shell = ['powershell', 'bash', 'shell'].find(has);
    if (word === 'RUN') return { tool: shell, args: { command: 'New-Item -ItemType File made-by-tool.txt', description: 'make a file' } };
    if (word === 'LOOK') return { tool: shell, args: { command: 'Get-Location', description: 'look' } };
    if (word === 'WRITE') return { tool: 'create', args: { path: path.join(work, 'written.txt'), file_text: 'hello' } };
    if (word === 'ASK' && has('ask_user')) return { tool: 'ask_user', args: { question: 'Red or blue?', choices: ['Red', 'Blue'] } };
    if (word === 'LIMIT') return { status: 429 };
    return { text: `stub says ${word}`, wait: word === 'SLOW' ? 5000 : 300 };
}

let toolsSaid = false;
const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', d => { body += d; });
    req.on('end', async () => {
        if (req.method !== 'POST') { res.writeHead(200, { 'content-type': 'application/json' }); res.end('{"object":"list","data":[{"id":"stub","object":"model"}]}'); return; }
        const q = JSON.parse(body);
        const tools = (q.tools || []).map(t => t.function?.name || t.name);
        if (!toolsSaid && tools.length) { toolsSaid = true; say('tools', { tools }); }
        const r = reply(q.messages || [], tools);
        if (r.status) {
            res.writeHead(r.status, { 'content-type': 'application/json', 'retry-after': '3600' });
            res.end('{"error":{"message":"You have reached your limit (stub)","type":"rate_limit_exceeded","code":"rate_limited"}}');
            return;
        }
        await sleep(r.wait || 0);
        const base = { id: 'c1', object: 'chat.completion.chunk', created: 1, model: 'stub' };
        const usage = { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 };
        const delta = r.tool
            ? { role: 'assistant', tool_calls: [{ index: 0, id: 'call_' + randomUUID().slice(0, 8), type: 'function', function: { name: r.tool, arguments: JSON.stringify(r.args) } }] }
            : { role: 'assistant', content: r.text };
        const finish = r.tool ? 'tool_calls' : 'stop';
        if (!q.stream) {
            res.writeHead(200, { 'content-type': 'application/json' });
            res.end(JSON.stringify({ ...base, object: 'chat.completion', choices: [{ index: 0, message: delta, finish_reason: finish }], usage }));
            return;
        }
        res.writeHead(200, { 'content-type': 'text/event-stream' });
        for (const c of [{ choices: [{ index: 0, delta, finish_reason: null }] }, { choices: [{ index: 0, delta: {}, finish_reason: finish }] }, { choices: [], usage }]) res.write(`data: ${JSON.stringify({ ...base, ...c })}\n\n`);
        res.end('data: [DONE]\n\n');
    });
});

// ---- the CLI's home ------------------------------------------------------

const hookJs = path.join(root, 'hook.cjs');
fs.writeFileSync(hookJs, `let s='';process.stdin.on('data',d=>s+=d).on('end',()=>require('fs').appendFileSync(${JSON.stringify(hookLog)},JSON.stringify({ev:process.argv[2],ppid:process.ppid,in:JSON.parse(s||'null')})+'\\n'))`);
const events = ['sessionStart', 'sessionEnd', 'userPromptSubmitted', 'agentStop', 'notification', 'permissionRequest', 'preToolUse', 'postToolUse', 'errorOccurred'];
fs.writeFileSync(path.join(home, 'hooks', 'probe.json'), JSON.stringify({ version: 1, hooks: Object.fromEntries(events.map(e => [e, [{ type: 'command', command: `node "${hookJs}" ${e}` }]])) }));
fs.writeFileSync(path.join(home, 'config.json'), JSON.stringify({ trustedFolders: [work] }));

const envOf = port => ({
    ...process.env, COPILOT_HOME: home, COPILOT_CACHE_HOME: path.join(root, 'cache'), COPILOT_OFFLINE: 'true', COPILOT_AUTO_UPDATE: 'false',
    COPILOT_PROVIDER_BASE_URL: `http://127.0.0.1:${port}/v1`, COPILOT_MODEL: 'gpt-4.1', NO_COLOR: '1',
});

// ---- watching ------------------------------------------------------------

const seen = new Map();
let hookAt = 0;
function look() {
    const at = path.join(home, 'session-state');
    let ids = [];
    try { ids = fs.readdirSync(at); } catch { /* none yet */ }
    const now = new Map();
    for (const id of ids) {
        const dir = path.join(at, id);
        let names = [];
        try { names = fs.readdirSync(dir, { recursive: true }); } catch { continue; }
        for (const n of names) {
            const f = path.join(dir, n);
            try { const s = fs.statSync(f); if (s.isFile()) now.set(`${id}/${n}`, s.size); } catch { /* gone */ }
        }
    }
    for (const [f, size] of now) {
        if (!seen.has(f)) {
            let text;
            if (/\.(lock|yaml|json)$/.test(f)) try { text = fs.readFileSync(path.join(at, f), 'utf8').slice(0, 900); } catch (e) { text = `unreadable: ${e.code}`; }
            say('file+', { f, size, text });
        } else if (seen.get(f) !== size && !/session\.db/.test(f)) {
            let text;
            if (/events\.jsonl$/.test(f)) {
                const all = fs.readFileSync(path.join(at, f));
                text = all.subarray(seen.get(f)).toString('utf8').split('\n').filter(Boolean).map(l => l.length > 700 ? l.slice(0, 700) + '...' : l);
            }
            say('file~', { f, size, text });
        }
    }
    for (const f of seen.keys()) if (!now.has(f)) say('file-', { f });
    seen.clear();
    for (const [f, s] of now) seen.set(f, s);
    try {
        const h = fs.readFileSync(hookLog, 'utf8').split('\n').filter(Boolean);
        for (const l of h.slice(hookAt)) say('hook', { l: l.slice(0, 900) });
        hookAt = h.length;
    } catch { /* no hook ran */ }
}

function run(env, name, args, stdin) {
    return new Promise(done => {
        say('run', { name, args, stdin });
        const p = spawn(exe, args, { cwd: work, env, windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
        const lines = [];
        let out = '', err = '';
        p.stdout.on('data', d => { out += d; let i; while ((i = out.indexOf('\n')) >= 0) { lines.push(out.slice(0, i)); say('out', { name, l: out.slice(0, i).slice(0, 900) }); out = out.slice(i + 1); } });
        p.stderr.on('data', d => { err += d; });
        p.stdin.end(stdin || '');
        const limit = setTimeout(() => { say('timeout', { name }); p.kill(); }, 45000);
        p.on('close', code => { clearTimeout(limit); if (out) say('out', { name, l: out.slice(0, 900) }); say('exit', { name, code, pid: p.pid, err: err.slice(0, 900) }); done(lines); });
    });
}

/** An interactive one, in a hidden console of its own; its pid. */
function open(env, name, args) {
    const quoted = args.map(a => `'"${a}"'`).join(',');
    const pid = Number(execFileSync('powershell.exe', ['-NoProfile', '-Command', `(Start-Process -FilePath '${exe}' -ArgumentList ${quoted} -WorkingDirectory '${work}' -WindowStyle Hidden -PassThru).Id`], { env, encoding: 'utf8' }).trim());
    say('open', { name, args, pid });
    return pid;
}
const kill = pid => { try { execFileSync('taskkill', ['/T', '/F', '/PID', String(pid)], { stdio: 'ignore' }); say('killed', { pid }); } catch { say('was gone', { pid }); } };

// ---- the cases -----------------------------------------------------------

const J = ['--output-format', 'json', '--no-ask-user', '--no-color'];
const cases = {
    async print(env) {
        const id = randomUUID();
        await run(env, 'new', ['-p', 'PLAIN hello', '--session-id', id, ...J]);
        look();
        await run(env, 'resume', [`--resume=${id}`, '-p', 'SLOW again', ...J]);
        look();
        await run(env, 'stdin', [`--resume=${id}`, ...J], 'PLAIN from stdin\nline two "quoted"');
        look();
        await run(env, 'list', ['sessions', 'list', '--json']);
    },
    async tools(env) {
        await run(env, 'denied', ['-p', 'RUN it', ...J]);
        look();
        await run(env, 'allowed', ['-p', 'RUN it', '--allow-all-tools', ...J]);
        look();
        await run(env, 'plan', ['-p', 'WRITE it', '--plan', ...J]);
        look();
    },
    async bad(env) {
        await run(env, 'no such chat', [`--resume=${randomUUID()}`, '-p', 'PLAIN', ...J]);
        await run(env, 'limit', ['-p', 'LIMIT', ...J]);
        look();
    },
    async live(env) {
        const id = randomUUID();
        const pid = open(env, 'live', ['--session-id', id, '-i', 'SLOW one']);
        await sleep(14000);
        await run(env, 'resume while open', [`--resume=${id}`, '-p', 'PLAIN beside', ...J]);
        kill(pid);
        await sleep(1500);
    },
    async asks(env) {
        const a = open(env, 'permission', ['--session-id', randomUUID(), '-i', 'RUN it']);
        const b = open(env, 'question', ['--session-id', randomUUID(), '-i', 'ASK me']);
        await sleep(14000);
        kill(a); kill(b);
        await sleep(1500);
    },
};

server.listen(0, '127.0.0.1', async () => {
    const env = envOf(server.address().port);
    const tick = setInterval(look, 150);
    for (const name of only.length ? only : Object.keys(cases)) { say('case', { name }); await cases[name](env); }
    clearInterval(tick);
    look();
    server.close();
    process.exit(0);
});
