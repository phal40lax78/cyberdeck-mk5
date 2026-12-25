// The VS Code half of real-tasks.ps1: runs inside a real VS Code's extension
// host (--extensionTestsPath). It loads this repo's extension without its
// `activate`, so no other part of it acts, points its data folder at the
// rig's, and does what the rig's files ask: io/ask-<n>.json in, io/ans-<n>.json
// out. What the extension logs and says is kept and handed back by `look`.
const vscode = require('vscode'), fs = require('fs'), path = require('path'), M = require('module');
const cfg = JSON.parse(fs.readFileSync(path.join(__dirname, 'cfg.json'), 'utf8'));
const wait = ms => new Promise(r => setTimeout(r, ms));
const logs = [], warned = [];
let qp = null, open = false;
const over = (base, o) => new Proxy({}, { get: (_, k) => k in o ? o[k] : base[k], has: (_, k) => k in o || k in base });
const say = kind => (msg, ...rest) => { warned.push(kind + ': ' + msg); return vscode.window[kind](msg, ...rest); };
const channel = (...a) => {
    const c = vscode.window.createOutputChannel(...a);
    const keep = s => { logs.push(String(s)); };
    return over(c, { appendLine: s => { keep(s); c.appendLine(s); }, append: s => c.append(s), show: () => c.show(), dispose: () => c.dispose(), info: keep, warn: keep, error: keep });
};
const pick = () => {
    qp = vscode.window.createQuickPick();
    open = true;
    const mine = qp;
    mine.onDidHide(() => { if (qp === mine) open = false; });
    return mine;
};
const api = over(vscode, { window: over(vscode.window, { createQuickPick: pick, createOutputChannel: channel,
    showWarningMessage: say('showWarningMessage'), showInformationMessage: say('showInformationMessage') }) });
const load = M._load;
M._load = function (r, p) {
    if (r === 'vscode' && p && p.filename && p.filename.toLowerCase().startsWith(cfg.ext.toLowerCase())) return api;
    return load.apply(this, arguments);
};

exports.run = async () => {
    try {
        const ext = require(path.join(cfg.ext, 'extension.js'));
        ext._reloadIo.dir = cfg.data;
        const ctx = { subscriptions: [] };
        ext._watchTasks(ctx);
        // entries of the open list, each taken by VS Code's own accept command
        const take = async names => {
            const asks = names[0].includes('Ask');
            for (const n of asks ? names.slice(0, 1) : names) {
                let it = null;
                for (let i = 0; i < 100 && !it; i++) { it = (qp.items || []).find(x => x.label === n); if (!it) await wait(100); }
                if (!it) throw new Error('not in the list: ' + n + ' of ' + (qp.items || []).map(x => x.label));
                qp.activeItems = [it];
                await wait(250);
                await vscode.commands.executeCommand('workbench.action.acceptSelectedQuickOpenItem');
                await wait(500);
            }
            // a question the task asks takes the list's place: not closed under it
            if (!asks) qp.hide();
            return 'ok';
        };
        const acts = {
            queue: async names => { await vscode.commands.executeCommand('chatManager.queueTask'); return take(names); },
            take,
            hide: async () => { if (qp) qp.hide(); await wait(200); return open; },
            list: async () => ({ open, items: open ? (qp.items || []).map(x => x.label) : [] }),
            // the open-tabs file, by which the overlay knows the window's folder
            tabs: async () => ext._writeTabs([]),
            // the question a task asks before it starts: its first answer, or Esc
            accept: async () => { await vscode.commands.executeCommand('workbench.action.acceptSelectedQuickOpenItem'); return 'ok'; },
            dismiss: async () => { await vscode.commands.executeCommand('workbench.action.closeQuickOpen'); return 'ok'; },
            other: async () => { const t = vscode.window.createTerminal({ name: 'other' }); t.show(); await wait(800); return (vscode.window.activeTerminal || {}).name; },
            look: async () => ({ runs: [...ext._taskRuns.values()].map(r => ({ id: r.id, name: r.name, pid: r.pid })), busy: ext._taskQueueBusy(),
                active: (vscode.window.activeTerminal || {}).name, focused: vscode.window.state.focused, logs: logs.splice(0), warned: warned.splice(0) }),
        };
        const put = (n, o) => { const f = path.join(cfg.io, n); fs.writeFileSync(f + '.tmp', JSON.stringify(o)); fs.renameSync(f + '.tmp', f); };
        put('ready.json', { version: vscode.version, pid: process.pid });
        for (let n = 1; ; n++) {
            const f = path.join(cfg.io, 'ask-' + n + '.json');
            while (!fs.existsSync(f)) await wait(100);
            const q = JSON.parse(fs.readFileSync(f, 'utf8'));
            let a = { ok: 'bye' };
            if (q.do !== 'quit') try { a = { ok: await acts[q.do](q.arg) }; } catch (e) { a = { error: String(e && e.stack || e) }; }
            put('ans-' + n + '.json', a);
            if (q.do === 'quit') { for (const d of ctx.subscriptions) try { d.dispose(); } catch (e) { } await wait(500); return; }
        }
    } catch (e) { fs.writeFileSync(path.join(cfg.io, 'fatal.txt'), String(e && e.stack || e)); }
};
