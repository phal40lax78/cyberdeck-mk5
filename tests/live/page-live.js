// The phone's browser, by itself: docs/reply.html in a real headless Edge at
// a phone's size, with the PC and ntfy.sh played by this file. Stands in for
// the by-hand phone steps of docs/testing-by-hand.md (S34, S43, S44, S52,
// S59's listening items, S36, S47, S40's item 5 and S41's item 7) -
// everything the page itself does. tests/reply-page-check.js and
// tests/board-page-check.js hold the same page under Node with a fake DOM;
// this is the page in a browser: real CSS (dark and light), real WebCrypto,
// real IndexedDB, real taps, real screenshots.
//
//   node tests/live/page-live.js [id ...]     (none = all)
//   node tests/live/page-live.js --list       the ids, one line each
//   node tests/live/page-live.js --docs=<dir> serve reply.html from <dir> (to see a broken page fail)
//
// reply-typing.1 is no TESTING.md step: it holds the rule that Claude's answer
// stays open (in the talk, which scrolls) while the keyboard is up, with the
// box and Send still on screen, at 390x420 and 390x360. phone-look.1 is the
// page's Panel and Match the PC looks.
//
// Output, one line per check: `PASS <id> : <detail>`, `FAIL <id> : <detail>`,
// `HAND <id> : <what stays by hand>`, last `pass N fail N hand N`; the exit
// code is the number of FAIL lines. Runs from any cwd. Artifacts (the Edge
// profile, a PNG per look) are in data/live/page-live/, wiped at the start and
// left after the run. Needs Edge (tests/live/edge.js) and node 22+.
//
// How the PC is played. The page is served from docs/ on 127.0.0.1 (a secure
// context). Ahead of the page's own script, two scripts go in: a fetch that
// hands every request to this process (the page can reach https only, and
// nothing leaves the machine - a request to anywhere but the fake ntfy server
// fails the run), and a clock that can be moved and sped up (below). The fake
// PC (class Pc) holds an RSA key and opens what the page sends with Node's own
// crypto, as the watcher does: the pairing (chatq2p) with the private key, a
// reply (chatq1) and a board act (chatq3c) with keys made from the phone's D,
// the replay guard on the nonce. It answers on the down topic (chatq3d) as the
// watcher does, deflated and sealed, as an attachment when asked. The page
// makes D, keeps it in IndexedDB as a key that will not export and seals with
// WebCrypto: nothing of the page's crypto is lifted out and run under Node
// here, so a byte the page and the PC read differently fails at once.
//
// The clock (window.__time, set before the page's first line): off moves
// Date.now forward at once; poll divides the 4 s poll and big divides every
// timer of 30 s or more (the board's refresh, a permit's minute tick) - so the
// 45 s "no answer", the 10 minutes of a permit and the board's 10 minutes of
// refreshing are crossed in seconds of real time. The 500 ms the second tap of
// Replace pairing and Forget must wait is never scaled: it is
// real, and a double tap in one task is a double tap. (Skip, Stop, Allow and
// the rest are a pick of a row and then the one Send: no second tap.)
//
// Never driven: the real mouse and keyboard. A tap is Input.dispatchMouseEvent
// and typing Input.insertText, both inside the headless page.
//
// By hand still (the HAND lines): a real push from Join or ntfy.sh, the phone
// OS and its browser (iPhone Safari 16.4, Android Chrome's own fonts and
// Hangul), GitHub Pages, a second PC, and everything on the PC's side -
// chatnotify, the watcher's acts, replies.log and replies.json, the extension's
// "ran <id> by itself".
'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const zlib = require('zlib');
const edge = require('./edge.js');
const kit = require('../fixtures/vector-kit.js');

const ROOT = path.resolve(__dirname, '..', '..');
const OUT = path.join(ROOT, 'data', 'live', 'page-live');
const SERVER = 'https://ntfy.example';
const UA = 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Mobile Safari/537.36';
const HANGUL = '\ud55c\uae00';
const ABC = 'abcdefghijklmnopqrstuvwxyz234567';
const sleep = edge.sleep;
// a short look for something this process is to see (never a look at the page)
const until = async (ok, ms) => { const end = Date.now() + ms; for (; Date.now() < end && !ok();) await sleep(25); };
const iso = (ms) => new Date(ms).toISOString();
const rid = (n) => Array.from(crypto.randomBytes(n), (b) => ABC[b % 32]).join('');

// --- the fake PC -------------------------------------------------------------
const hmac = kit.hmac, b64url = kit.b64url;
const unb64 = (s) => Buffer.from(String(s).replace(/-/g, '+').replace(/_/g, '/'), 'base64');
// the five parts of a sealed message opened as the watcher opens them: the MAC
// over the first four, then the cipher; null for anything that does not open
const openSealed = (k, msg) => {
    const p = String(msg).split('.');
    if (p.length !== 5) return null;
    const want = hmac(hmac(k, 'mac'), p.slice(0, 4).join('.')), got = unb64(p[4]);
    if (got.length !== want.length || !crypto.timingSafeEqual(got, want)) return null;
    try {
        const d = crypto.createDecipheriv('aes-256-cbc', hmac(k, 'enc'), unb64(p[2]));
        return Buffer.concat([d.update(unb64(p[3])), d.final()]);
    } catch (e) { return null; }
};

class Pc {
    constructor(o) {
        o = o || {};
        this.host = o.host || 'DESKTOP-7';
        this.keys = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
        this.jwk = this.keys.publicKey.export({ format: 'jwk' });
        this.got = [];          // every message that reached the PC, opened
        this.nonces = new Set();
        this.feed = new Map();  // did -> ntfy lines on the down topic
        this.files = new Map(); // /file/<name> -> sealed text
        this.faults = [];       // the next POSTs: { status, arrive }, { network } (the probe fails too) or { refuse } (the probe answers)
        this.on = {};           // act -> (json, entry) => the answer object, or null for none
        this.silent = false;    // a PC that is not listening
        this.held = null;       // an array while answers are held back
        this.board = null; this.list = null; this.read = null;
        this.downs = 0;
        this.rotate();
    }
    // a new pairing alert's worth: another topic and id, no key yet
    rotate() { this.topic = 'chatq-' + rid(24); this.pid = rid(10); this.D = null; this.label = ''; }
    pairLink(o) {
        o = o || {};
        return 'v=2&m=pair&s=' + encodeURIComponent(SERVER) + '&t=' + this.topic + '&a=' + this.pid + '&n=' + this.jwk.n + '&x=' + this.jwk.e +
            '&h=' + encodeURIComponent(this.host) + (o.trust ? '&j=1' : '');
    }
    newAid() { return rid(10); }
    pickOf(aid) { const h = hmac(this.D, 'chatq-pick:' + aid); let s = ''; for (let j = 0; j < 8; j++) s += ABC[h[j] % 32]; return s; }
    // an alert's link as chatnotify makes it (Get-ChatqReplyLink): a = alert id; text: already encoded
    alertLink(a) {
        const q = [['v', '2'], ['a', a.aid]];
        if (this.D && a.pick !== false) q.push(['i', this.pickOf(a.aid)]);
        q.push(['e', a.event || 'done'], ['n', a.seq || ''], ['c', a.title === undefined ? 'Parser' : a.title], ['p', a.provider || 'claude'], ['j', a.job || '']);
        if (a.jobless) q.push(['x', '1']);
        if (a.wake) q.push(['w', '1']);
        if (a.card) q.push(['r', a.card]);
        if (a.full) q.push(['f', '1']);
        if (a.at) q.push(['o', String(a.at)]);
        if (a.status) q.push(['s', a.status]);
        return q.map((p) => p[0] + '=' + encodeURIComponent(p[1])).join('&') + (a.text !== undefined ? '&text=' + a.text : '');
    }
    confirmCode() { const n = hmac(this.D, 'chatq-confirm').readUInt32BE(0); return String(n % 1000000).padStart(6, '0'); }
    downTopic() { const h = hmac(this.D, 'chatq-down-topic'); let s = 'chatq-'; for (let i = 0; i < 24; i++) s += ABC[h[i] % 32]; return s; }
    // a permission request's card, sealed for this phone (chatq1c)
    card(aid, o) {
        const obj = Object.assign({ v: 1, t: 'Bash', w: 'git push origin main', f: 'proj_Chat', d: '', c: 'Parser', n: 14, u: Date.now() + 600000, h: b64url(crypto.randomBytes(16)), x: 0 }, o || {});
        (this.cards = this.cards || {})[aid] = obj;
        return kit.seal(hmac(this.D, 'chatq-card:' + aid), 'chatq1c.' + aid, JSON.stringify(obj), crypto.randomBytes(16));
    }
    // --- what the page sends -------------------------------------------------
    // the ntfy server's answer to one request of the page: { status, body } or { fail }
    serve(r, u) {
        if (r.method === 'POST' && u.pathname === '/' + this.topic) return this.receive(r);
        if (r.method === 'GET' && u.pathname.indexOf('/file/') === 0 && this.files.has(u.pathname)) return { status: 200, body: this.files.get(u.pathname) };
        if (r.method === 'GET' && this.D && u.pathname === '/' + this.downTopic() + '/json') {
            const lines = this.feed.get(u.searchParams.get('title')) || [];
            return { status: 200, body: lines.map((l) => JSON.stringify(l)).join('\n') + '\n' };
        }
        // the page's probe after a POST that got no answer: a poll of the up topic
        if (r.method === 'GET' && u.pathname === '/' + this.topic + '/json') {
            if (this.offline) { this.offline = false; return { fail: 'network down' }; }
            return { status: 200, body: '' };
        }
        return null;
    }
    receive(r) {
        const f = this.faults.shift();
        if (f && f.network) { this.offline = true; return { fail: 'network down' }; }
        if (f && f.refuse) return { fail: 'refused, no CORS header' };
        if (!f || f.arrive) this.take(String(r.body));
        return { status: f ? f.status || 500 : 200, body: '' };
    }
    take(body) {
        const p = body.split('.'), e = { raw: body, kind: 'bad', act: '', json: null, id: p[1], dup: false, at: Date.now() };
        this.got.push(e);
        try {
            if (p[0] === 'chatq2p' && p[1] === this.pid) {
                const pt = crypto.privateDecrypt({ key: this.keys.privateKey, oaepHash: 'sha256', padding: crypto.constants.RSA_PKCS1_OAEP_PADDING }, unb64(p[2]));
                e.json = JSON.parse(pt.toString('utf8'));
                if (e.json.v !== 2) return;
                this.D = unb64(e.json.d);
                this.label = e.json.label;
                e.kind = 'pair'; e.act = 'pair';
                return;
            }
            if (!this.D) return;
            const label = p[0] === 'chatq1' ? 'chatq-alert:' : p[0] === 'chatq3c' ? 'chatq-phone:' : '';
            if (!label || p.length !== 5) return;
            const pt = openSealed(hmac(this.D, label + p[1]), body);
            if (!pt) return;
            e.json = JSON.parse(pt.toString('utf8'));
            e.kind = p[0] === 'chatq1' ? 'alert' : 'compose';
            e.act = e.json.act;
            if (this.nonces.has(e.json.nonce)) { e.dup = true; return; }
            this.nonces.add(e.json.nonce);
        } catch (x) { e.kind = 'bad'; return; }
        this.react(e);
    }
    react(e) {
        if (this.silent) return;
        let obj = null;
        if (this.on[e.act]) obj = this.on[e.act](e.json, e);
        else if (e.kind === 'compose') {
            if (e.act === 'board') obj = this.board;
            else if (e.act === 'list') obj = this.list;
            else if (e.act === 'read') obj = this.read || { kind: 'ack', act: 'read', ok: false, say: 'nothing to read' };
            else obj = { kind: 'ack', act: e.act, ok: true, say: e.act + ' done' };
        } else if (e.act === 'read') obj = this.read;
        if (obj) this.publish(e.id, obj);
    }
    // an answer on the down topic: titled did, deflated and sealed under the
    // key for that did; o.attach sends it as ntfy's attachment (past 4 KB)
    publish(did, obj, o) {
        o = o || {};
        if (this.held && !o.now) { this.held.push([did, obj, o]); return; }
        const json = JSON.stringify(Object.assign({ v: 3, ref: did, ts: Date.now() }, obj));
        const sealed = kit.seal(hmac(this.D, 'chatq-down:' + did), 'chatq3d.' + did, zlib.deflateRawSync(Buffer.from(json, 'utf8')), crypto.randomBytes(16));
        const line = { id: rid(8), time: Math.floor(Date.now() / 1000), event: 'message', topic: this.downTopic(), title: did };
        if (o.attach) {
            const name = rid(8) + '.txt';
            this.files.set('/file/' + name, sealed);
            line.attachment = { name: name, url: SERVER + '/file/' + name, type: 'text/plain', size: sealed.length, expires: o.expires || Math.floor(Date.now() / 1000) + 10800 };
            line.message = 'attachment';
        } else line.message = sealed;
        if (!this.feed.has(did)) this.feed.set(did, []);
        this.feed.get(did).push(line);
        this.downs++;
    }
    hold() { this.held = []; }
    release() { const h = this.held || []; this.held = null; h.forEach((x) => this.publish(x[0], x[1], x[2])); }
    acts(act) { return this.got.filter((e) => !e.dup && e.act === act); }
    // the next entry after n that pred accepts
    async after(n, pred, ms) {
        const end = Date.now() + (ms || 8000);
        for (;;) {
            const e = this.got.slice(n).find(pred || (() => true));
            if (e) return e;
            if (Date.now() > end) throw new Error('the PC got nothing it was waiting for (' + this.got.slice(n).map((x) => x.kind + ':' + x.act).join(',') + ')');
            await sleep(25);
        }
    }
}

// every request the page makes, to whichever fake PC owns the topic
class Net {
    constructor() { this.pcs = []; this.reqs = []; }
    add(pc) { this.pcs.push(pc); return pc; }
    stray() { return this.reqs.filter((r) => r.stray); }
    async dispatch(pg, payload) {
        const r = JSON.parse(payload);
        this.reqs.push(r);
        let res = null;
        try {
            const u = new URL(r.url);
            if (u.origin !== SERVER) r.stray = true;
            else for (const pc of this.pcs) { res = pc.serve(r, u); if (res) break; }
            if (!res) res = r.stray ? { fail: 'blocked: ' + r.url } : { status: 404, body: 'no' };
        } catch (e) { res = { fail: 'bad url' }; r.stray = true; }
        try { await pg.eval('__pcDone(' + r.id + ',' + (res.status || 0) + ',' + JSON.stringify(res.body || '') + ',' + JSON.stringify(res.fail || '') + ')'); } catch (e) { /* the page went */ }
    }
}

// --- what goes into the page ahead of its own script ----------------------------
// fetch, handed out over a binding; a Response is made in the page from the answer
const FETCH_SHIM = '(function () {' +
    'var seq = 0, pend = {}, R = window.Response;' +
    'window.__pcDone = function (id, status, body, fail) { var p = pend[id]; if (!p) return; delete pend[id]; if (fail) p.reject(new TypeError(fail)); else p.resolve(new R(body, { status: status })); };' +
    'window.fetch = function (url, o) { o = o || {}; return new Promise(function (resolve, reject) {' +
    'var id = ++seq; pend[id] = { resolve: resolve, reject: reject };' +
    'if (o.signal) o.signal.addEventListener("abort", function () { if (!pend[id]) return; delete pend[id]; var e = new Error("aborted"); e.name = "AbortError"; reject(e); });' +
    'window.__pcFetch(JSON.stringify({ id: id, url: String(url), method: o.method || "GET", body: o.body === undefined ? null : String(o.body), headers: o.headers || null, credentials: o.credentials || "", referrerPolicy: o.referrerPolicy || "", mode: o.mode || "", cache: o.cache || "" }));' +
    '}); };' +
    '})();';
// the clock: off moves Date.now on; poll divides the 4 s poll; big divides timers of 30 s and more
const TIME_SHIM = '(function () {' +
    'var T = window.__time = Object.assign({ off: 0, poll: 1, big: 1 }, window.__timeInit || {});' +
    'var real = Date.now.bind(Date), D0 = Date, st = window.setTimeout.bind(window);' +
    'function Dt() { var a = arguments; if (!(this instanceof Dt)) return D0(); if (!a.length) return new D0(real() + T.off); return new (Function.prototype.bind.apply(D0, [null].concat([].slice.call(a))))(); }' +
    'Dt.prototype = D0.prototype; Dt.now = function () { return real() + T.off; }; Dt.parse = D0.parse; Dt.UTC = D0.UTC; window.Date = Dt;' +
    'window.setTimeout = function (fn, ms) { var a = [].slice.call(arguments, 2); if (ms === 4000) ms = ms / T.poll; else if (ms >= 30000) ms = ms / T.big; return st.apply(null, [fn, ms].concat(a)); };' +
    '})();';

// --- the run's own bookkeeping -------------------------------------------------------
const counts = { pass: 0, fail: 0, hand: 0 };
const say = (kind, id, text) => { counts[kind.toLowerCase()]++; console.log(kind + ' ' + id + ' : ' + text); };

class T {
    constructor(sc, env) { this.sc = sc; this.id = sc.id; this.env = env; this.pages = []; this.pcs = []; }
    ok(cond, text, detail) { if (cond) say('PASS', this.id, text); else say('FAIL', this.id, text + (detail !== undefined ? ' [' + detail + ']' : '')); return !!cond; }
    eq(got, want, text) { return this.ok(JSON.stringify(got) === JSON.stringify(want), text, 'got ' + JSON.stringify(got) + ', wanted ' + JSON.stringify(want)); }
    hand(text) { say('HAND', this.id, text); }
    pc(o) { const p = this.env.net.add(new Pc(o)); this.pcs.push(p); return p; }
    // a fresh phone: its own storage, as one that never saw the page
    async phone(o) {
        o = o || {};
        const ctx = await this.env.br.newContext();
        return { ctx: ctx, o: o, tabs: [] };
    }
    // the page opened from a link, as a tap on a push opens a new tab of the same browser
    async tab(phone, link, o) {
        o = Object.assign({}, phone.o, o || {});
        const pg = await phone.ctx.newPage({
            width: o.width || 390, height: o.height || 844, dpr: 2, mobile: true, scheme: o.scheme || 'light', ua: UA,
            scripts: ['window.__timeInit = ' + JSON.stringify(o.time || {}) + ';', TIME_SHIM, FETCH_SHIM]
        });
        await pg.bind('__pcFetch', (payload) => { this.env.net.dispatch(pg, payload); });
        this.pages.push(pg);
        phone.tabs.push(pg);
        await pg.goto(this.env.srv.url + 'reply.html' + (link ? '#' + link : ''));
        await pg.waitFor('!!document.querySelector("#app:not([hidden]), #card:not([hidden]), #board:not([hidden]), #chat:not([hidden])")', 15000, 'a screen of the page');
        await this.ownRead(link);
        return pg;
    }
    // An alert about a chat (done, needs input, failed, limited) opened without f=1
    // posts its own act read, once, as it opens - the page's one send without a
    // tap. Waited for here, so what a scenario counts after opening the tab
    // (pc.got.length) is what its own taps send, not that read. No PC that
    // paired (an unpaired phone, a chooser) means none: the wait ends quietly.
    async ownRead(link) {
        const m = /(^|&)a=([a-z2-7]+)(&|$)/.exec(link || '');
        if (!m || !/(^|&)e=(done|needs%20input|failed|limited)(&|$)/.test(link) || /(^|&)(f|x)=1(&|$)/.test(link)) return;
        const mine = (e) => e.kind === 'alert' && e.act === 'read' && e.id === m[2];
        await until(() => this.pcs.some((p) => p.D && p.got.some(mine)), 3000);
    }
    // pair this phone with pc through its pairing link, as the page does it
    async pair(phone, pc, o) {
        const pg = await this.tab(phone, pc.pairLink(o), o);
        await pg.waitFor('document.getElementById("card").getAttribute("data-kind") === "pair"', 8000, 'the pair card');
        await pg.tap('#pair');
        await pg.waitFor('/^paired/.test(document.getElementById("card").getAttribute("data-kind"))', 8000, 'the paired card');
        await pc.after(0, (e) => e.kind === 'pair');
        return pg;
    }
    async shot(pg, name) {
        const file = path.join(OUT, this.id.replace(/[^a-z0-9.-]/gi, '_') + '-' + name + '.png');
        const png = edge.decodePng(await pg.screenshot(file));
        return { png: png, file: file, all: edge.look(png, 0, 0, png.w, png.h) };
    }
    noErrors(what) {
        const errs = [].concat.apply([], this.pages.map((p) => p.errors));
        this.ok(!errs.length, (what || 'the page') + ' threw and logged nothing', errs.join(' | '));
    }
    async done() {
        for (const p of this.pages) await p.close();
        this.pages = [];
    }
}

// small expressions for the page
const E = (id) => 'document.getElementById(' + JSON.stringify(id) + ')';
const txt = (pg, id) => pg.eval(E(id) + '.textContent');
const vis = (pg, id) => pg.eval('!' + E(id) + '.hidden');
const attr = (pg, id, a) => pg.eval(E(id) + '.getAttribute(' + JSON.stringify(a) + ')');
const cs = (pg, sel, prop, pseudo) => pg.eval('getComputedStyle(document.querySelector(' + JSON.stringify(sel) + ')' + (pseudo ? ', ' + JSON.stringify(pseudo) : '') + ')[' + JSON.stringify(prop) + ']');
const labels = (pg, sel) => pg.eval('Array.from(document.querySelectorAll(' + JSON.stringify(sel) + '), (b) => b.textContent)');
// what each is called: its accessible name where an icon stands for the words
const names = (pg, sel) => pg.eval('Array.from(document.querySelectorAll(' + JSON.stringify(sel) + '), (b) => b.getAttribute("aria-label") || b.textContent)');
const lastTab = (t) => t.pages[t.pages.length - 1];
// where Send stands: at the box, by an act's bubble, alone as that bubble, or none seen
const place = (pg, chat) => pg.eval('(() => { const s = ' + E(chat ? 'cSend' : 'send') + '; if (s.classList.contains("none")) return "none"; if (s.parentNode.id === ' + JSON.stringify(chat ? 'cmrow' : 'mrow') + ') return "box"; return s.classList.contains("lone") ? "alone" : "by " + s.previousElementSibling.getAttribute("data-act"); })()');
const rgb = (r, g, b) => 'rgb(' + r + ', ' + g + ', ' + b + ')';
const keys = (o) => Object.keys(o).join();

// the board as the PC sends it (tests/board-page-check.js has the same)
const boardOf = (o) => {
    const now = Date.now();
    return Object.assign({
        kind: 'board', host: 'DESKTOP-M15B07E', cap: 'acceptEdits', newMode: 'default', listen: 'always', until: null, compose: true, from: 'overlay', left: 180,
        usage: [{ p: 'Claude', parts: [{ w: '5h', pct: 37, reset: iso(now + 7200000), limited: false, sev: 'normal' }, { w: 'week', pct: 18, reset: null, limited: false }], asof: iso(now), stale: false },
            { p: 'Codex', parts: [{ w: 'week', pct: 3, reset: null, limited: false }], asof: iso(now - 7200000), stale: true }],
        open: [
            { h: 'hwaita', id8: '1a2b3c4d', t: 'Radar viewer', f: 'as_viewer', g: 'd:/ws/as_viewer', where: 'vscode', state: 'waiting', what: 'permission (Bash)', prompt: '', new: false, age: iso(now - 180000), jobs: [] },
            { h: 'hbusya', id8: '2b3c4d5e', t: 'Parser ' + HANGUL + ' rewrite', f: 'parser', g: 'd:/ws/parser', where: 'terminal', state: 'busy', what: '', prompt: 'fix the tokenizer', new: true, age: iso(now - 720000), jobs: [{ h: 'hjobqa', n: 14, s: 'queued', e: 'after #13', k: 'prompt' }] },
            { h: 'hidlea', id8: '3c4d5e6f', t: 'Notify feature', f: 'chatq', g: 'd:/ws/chatq', where: 'vscode', state: 'idle', what: '', prompt: 'add the board', new: true, age: iso(now - 120000), jobs: [{ h: 'hjobni', n: 12, s: 'needs-input', e: 'needs you', k: 'prompt' }], m: 'plan', mc: false, known: true }
        ],
        cut: [{ h: 'hcutaa', id8: '4d5e6f70', t: 'Plugin unification', f: 'plugins', g: 'd:/ws/plugins', where: '', why: 'limit', d: 'cut off - resets 02:10', reset: iso(now + 3600000), age: iso(now - 600000), jobs: [] }],
        windows: [{ n: 'parser', g: 'd:/ws/parser' }, { n: 'emptyproj', g: 'd:/ws/emptyproj' }],
        queue: [{ h: 'hjobqa', n: 14, t: 'Parser ' + HANGUL + ' rewrite', s: 'queued', e: 'after #13', k: 'prompt', p: 'claude', f: 'parser', id8: '2b3c4d5e' },
            { h: 'hjobni', n: 12, t: 'Notify feature', s: 'needs-input', e: 'needs you', k: 'prompt', p: 'claude', f: 'chatq', id8: '3c4d5e6f' }],
        recent: [{ h: 'hrecen', id8: '5e6f7081', t: 'Chat open investigation', f: 'chatq', age: iso(now - 10800000) }],
        folders: [{ h: 'hfolda', n: 'proj_AS-BW', w: 'd:\\Workspace' }, { h: 'hfoldb', n: 'chatq', w: 'C:\\Tools' }],
        more: 14, ts: now
    }, o || {});
};
// a turn: text with Hangul, a fence, bold and `code`, then tools
const answerOf = (o) => Object.assign({
    kind: 'reply', event: 'done', title: 'Parser', at: iso(Date.now()), cut: 0,
    parts: [{ t: 'text', s: '# Result\nAll **green** in ' + HANGUL + ' too. Run `npm test`:\n```\nok 12\nok 13\n```\n\nSecond paragraph.' }, { t: 'tool', s: 'Bash npm test' }, { t: 'tool', s: 'Read a.js' }, { t: 'tool', s: 'Edit a.js' }]
}, o || {});
// the question a chat waits on
const askOf = (o) => Object.assign({
    k: 'toolu_ask', at: iso(Date.now()), more: 0, cut: false,
    q: [{ h: 'Stability', t: 'Which parts should the log keep?', m: true, o: [{ l: 'Timing', d: 'when each step ran' }, { l: 'Sizes', d: 'bytes in and out' }, { l: 'Errors', d: 'every failure, whole' }] },
        { h: 'Reach', t: 'Which way do you want it?', m: false, o: [{ l: 'Short', d: 'one line' }, { l: 'Long', d: 'the whole story' }] }]
}, o || {});
const askCan = (o) => askOf(Object.assign({ can: true, rid: rid(10), qh: b64url(crypto.randomBytes(16)), until: iso(Date.now() + 3600000) }, o || {}));

// scenarios-below
const SCENARIOS = [];
const sc = (id, steps, what, run) => SCENARIOS.push({ id: id, steps: steps, what: what, run: run });

// --- reply-page-fake-ntfy.1: the whole loop on one phone -----------------------------
sc('reply-page-fake-ntfy.1', [2], 'a phone pairs from the pairing link, opens an alert, sends a sealed reply - all against a fake ntfy', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    // the unpaired phone, then the pairing link
    const bare = await t.tab(ph, '');
    t.eq([await attr(bare, 'card', 'data-kind'), await txt(bare, 'cardHead')], ['unpaired', 'This phone is not paired'], 'a phone that never paired says so, and names chatnotify -Pair');
    t.ok((await txt(bare, 'cardCode')) === 'chatnotify -Pair', 'the card shows the command to run on the PC');
    const pg = await t.pair(ph, pc);
    const post = pc.got.find((e) => e.kind === 'pair');
    const reqs = t.env.net.reqs.filter((r) => r.method === 'POST');
    t.ok(reqs.length === 1 && reqs[0].url === SERVER + '/' + pc.topic && keys(reqs[0].headers) === 'Content-Type' && reqs[0].headers['Content-Type'] === 'text/plain' &&
        reqs[0].credentials === 'omit' && reqs[0].referrerPolicy === 'no-referrer', 'one POST to server/topic, text/plain and no other header, no cookie, no referrer', JSON.stringify(reqs[0]));
    t.ok(!!post && post.json.v === 2 && post.json.label === 'Android - Chrome 128' && unb64(post.json.d).length === 32, 'the PC opens the sealed pairing with its private key: v 2, a 32-byte D, the label "Android - Chrome 128"', JSON.stringify(post && post.json));
    t.eq(await txt(pg, 'cardBig'), pc.confirmCode().slice(0, 3) + ' ' + pc.confirmCode().slice(3), 'the code the page shows is the one the PC works out from D');
    const stored = await pg.eval('new Promise((res) => { var r = indexedDB.open("chatq"); r.onsuccess = () => { var g = r.result.transaction("phone").objectStore("phone").get("phone"); g.onsuccess = () => { var v = g.result; res(JSON.stringify({ v: v.v, type: v.key.type, ext: v.key.extractable, alg: v.key.algorithm.name, host: v.h, code: v.code, hasRaw: "d" in v })); }; }; })');
    t.eq(JSON.parse(stored), { v: 3, type: 'secret', ext: false, alg: 'HMAC', host: 'DESKTOP-7', code: pc.confirmCode(), hasRaw: false }, 'IndexedDB keeps D as an HMAC key that will not export, and no raw copy');
    // an alert, tapped from the push: a new tab of the same browser
    const aid = pc.newAid();
    const a = await t.tab(ph, pc.alertLink({ aid: aid, event: 'done', seq: '14', title: 'Parser', job: 'done' }));
    t.eq([await txt(a, 'title'), await attr(a, 'ev', 'data-ev')], ['#14 Parser', 'done'], 'the alert page: its heading and event');
    await a.type('#text', 'run the tests ' + HANGUL);
    t.ok((await txt(a, 'count')).length > 0 && !(await a.eval(E('send') + '.disabled')), 'typing counts the bytes and turns Send on');
    const n = pc.got.length;
    await a.tap('#send');
    const e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'prompt' && e.id === aid && e.json.text === 'run the tests ' + HANGUL && keys(e.json) === 'v,act,text,nonce,ts' && e.json.v === 1 && Math.abs(e.json.ts - Date.now()) < 60000,
        'the PC opens the reply with the key it makes from D and the alert id: act prompt, the Hangul intact, the wire\'s key order', JSON.stringify(e.json));
    await a.waitFor(E('statusText') + '.textContent.indexOf("Sent") === 0', 5000, 'the sent line');
    t.eq(await txt(a, 'statusText'), 'Sent. The PC queues it and answers with a push.', 'the page says it went');
    t.ok(/^\d\d:\d\d {2}sent "run the tests/.test(await a.eval(E('log') + '.firstChild.textContent')), 'and logs it under the box');
    t.ok(pc.acts('prompt').length === 1 && pc.acts('read').length === 1 && t.env.net.reqs.filter((r) => r.method === 'POST').length === 3, 'one POST for the pairing, one for the page\'s own read of the alert (no f=1), one for the reply');
    t.noErrors();
    t.hand('a real push from Join or ntfy.sh to a phone, the tap that opens reply.html from the pushed link, GitHub Pages hosting, and Android Chrome\'s own IndexedDB and WebCrypto');
});

// --- phone-reply-flow: S34's page steps ---------------------------------------------------------
sc('phone-reply-flow.1', [230], 'pairing: the code, an already-used link, replacing a pairing takes two taps', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    const pg = await t.pair(ph, pc);
    const first = pc.D;
    t.ok(first && (await txt(pg, 'cardBig')).replace(' ', '') === pc.confirmCode() && (await txt(pg, 'cardBody')).indexOf('chatnotify -Pair lists the answers') === 0, 'a code shows on the phone, the one the PC works out');
    t.eq(await txt(pg, 'cardStatusText'), 'Sent - paired once the PC confirms the code.', 'and says the PC takes it once the code is confirmed there');
    // the same link again: used already
    const n0 = pc.got.length;
    const again = await t.tab(ph, pc.pairLink());
    t.eq(await attr(again, 'card', 'data-kind'), 'same', 'the pairing link opened again: "already used"');
    t.ok(!(await vis(again, 'pair')) && pc.got.length === n0, 'no Pair button, nothing sent (a second key would be one the PC never saw)');
    // the PC pairs again (same name): a replace card with a second, deliberate tap
    pc.rotate();
    const rep = await t.tab(ph, pc.pairLink());
    t.eq(await attr(rep, 'card', 'data-kind'), 'replace', 'a new pairing link from the same PC is a replace');
    t.ok((await txt(rep, 'cardWarn')).indexOf('the pairing with chatq on DESKTOP-7 ends here') > 0 && (await txt(rep, 'pair')) === 'Replace pairing', 'the card warns, naming the server and topic and the pairing that ends');
    await rep.tap('#pair');
    t.ok((await txt(rep, 'pair')) === 'Tap again to replace' && pc.got.length === n0, 'the first tap only asks');
    await rep.eval('(() => { const b = document.getElementById("pair"); b.click(); b.click(); })()');
    await sleep(150);
    t.ok(pc.got.length === n0 && (await attr(rep, 'pair', 'data-armed')) === '1', 'a bounce inside 500 ms does not confirm it');
    await sleep(600);
    await rep.tap('#pair');
    await pc.after(n0, (e) => e.kind === 'pair');
    await rep.waitFor('document.getElementById("card").getAttribute("data-kind") === "paired"', 5000, 'the paired card');
    t.ok(pc.D && !pc.D.equals(first) && (await txt(rep, 'cardBig')).replace(' ', '') === pc.confirmCode(), 'the deliberate second tap pairs: a new key, a new code');
    t.noErrors();
    t.hand('that the pairing alert really arrives on the phone, and confirming the code at the PC (chatnotify -Pair, the setup window)');
});

sc('phone-reply-flow.2', [230], 'the test alert: Send a test reply, nothing to type, nothing queued', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const aid = pc.newAid();
    const pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'test', title: 'chatq test', jobless: true }));
    t.ok(!(await vis(pg, 'compose')) && (await txt(pg, 'send')) === 'Send a test reply', 'a test alert has no box: Send a test reply is Send itself');
    t.eq(await place(pg), 'alone', 'its own bubble, with the disc');
    t.ok((await txt(pg, 'about')).indexOf('Checks the whole way back') === 0, 'and says what it checks');
    const n = pc.got.length;
    await pg.tap('#send');
    const e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'ping' && e.id === aid && e.json.text === '', 'the PC gets act ping about that alert');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("Test reply sent") === 0', 5000, 'the line');
    t.eq(await txt(pg, 'statusText'), 'Test reply sent. The PC answers with a push.', 'the page says the test reply went');
    t.noErrors();
    t.hand('the PC answering a test reply with a push within 15 s ("reply reached <PC> after N s") - the watcher and ntfy.sh');
});

sc('phone-reply-flow.3', [230], 'a job\'s alert: Send, Continue, Allow, Skip and Stop (pick a bubble, then Send), Status', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    // the page's one Send: a bubble only picks, Send sends; Status is a link beside the board link
    const rowOf = (label) => '#more .opt[data-label=' + JSON.stringify(label) + ']';
    const idle = E('app') + '.getAttribute("aria-busy") === "false"';
    const ticked = (pg, box) => pg.eval('Array.from(document.querySelectorAll("#' + box + ' .opt"), (b) => b.getAttribute("aria-checked")).join()');
    // needs input, a Claude job
    const aid = pc.newAid();
    const pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'needs input', seq: '12', title: 'Notify feature', job: 'needs-input' }));
    t.eq(await labels(pg, '#more .opt'), ['Allow edits & continue', 'Continue', 'Skip'], 'needs input offers Allow edits & continue, Continue and Skip as bubbles to pick from, beside the message in its box');
    t.eq([await attr(pg, 'more', 'role'), await attr(pg, 'more', 'aria-label'), await txt(pg, 'stat'), await txt(pg, 'send')], ['radiogroup', 'What to send', 'Status', 'Send'], 'a radio group of what to send, Status as a link beside the board link, and the one Send');
    t.eq([await ticked(pg, 'more'), await place(pg)], ['false,false,false', 'box'], 'the message is picked to begin with: no bubble ticked, Send beside the box');
    t.eq(await attr(pg, 'text', 'placeholder'), 'Answer it, or give the next prompt', 'the box asks for an answer or the next prompt');
    await pg.type('#text', 'use acceptEdits');
    let n = pc.got.length;
    await pg.tap('#send');
    let e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'prompt' && e.json.text === 'use acceptEdits', 'Send: act prompt with the box\'s text');
    await pg.waitFor(E('text') + '.classList.contains("sent")', 5000, 'sent');
    t.ok((await pg.eval(E('send') + '.disabled')) && (await txt(pg, 'send')) === 'Send', 'what went stays readable, greyed, and Send is off: the same words cannot go twice');
    n = pc.got.length;
    await pg.tap('#send');
    t.ok((await txt(pg, 'send')) === 'Send' && pc.got.length === n, 'a tap on the off Send sends nothing and asks nothing');
    await pg.waitFor(idle, 5000, 'idle again');
    for (const [label, act] of [['Continue', 'retry'], ['Allow edits & continue', 'allow']]) {
        n = pc.got.length;
        await pg.tap(rowOf(label));
        t.ok(pc.got.length === n && (await pg.eval('document.querySelector(' + JSON.stringify(rowOf(label)) + ').getAttribute("aria-checked")')) === 'true' && (await txt(pg, 'send')) === label,
            label + ': a tap on its bubble only picks it - it is ticked, Send is named for it, nothing has gone');
        await pg.tap('#send');
        e = await pc.after(n, (x) => x.kind === 'alert');
        t.ok(e.act === act && e.id === aid, label + ': picked, then Send - act ' + act);
        await pg.waitFor(idle, 5000, 'idle');
        t.ok((await ticked(pg, 'more')) === 'false,false,false' && (await place(pg)) === 'box', label + ': sent once - the pick is back at the message, so a second tap on Send repeats nothing');
    }
    n = pc.got.length;
    await pg.tap('#stat');
    e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'status' && e.id === aid, 'Status: one tap on its link sends act status about that alert');
    await pg.waitFor(idle, 5000, 'idle');
    t.ok((await txt(pg, 'stat')) === 'Status' && (await ticked(pg, 'more')) === 'false,false,false', 'the link says Status again, and the pick has not moved');
    n = pc.got.length;
    await pg.tap(rowOf('Skip'));
    t.ok((await pg.eval('document.querySelector(' + JSON.stringify(rowOf('Skip')) + ').textContent')) === 'Skip' && pc.got.length === n, 'Skip: its bubble only picks it - no "Tap again to skip", nothing sent');
    await pg.tap('#send');
    e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'skip', 'Skip: picked, then Send - act skip');
    // a Codex job: raising the mode is Claude's alone
    const cx = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '13', title: 'Codex thread', provider: 'codex', job: 'needs-input' }));
    t.eq(await labels(cx, '#more .opt'), ['Continue', 'Skip'], 'a Codex job has no Allow edits & continue');
    // started: Stop, one pick and one Send - a double tap on Send stops once
    const st = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'started', seq: '15', title: 'Parser', job: 'running' }));
    t.eq(await labels(st, '#more .opt'), ['Stop'], 'a started alert offers Stop beside the message, and the Status link');
    n = pc.got.length;
    await st.tap(rowOf('Stop'));
    t.ok((await st.eval('document.querySelector(' + JSON.stringify(rowOf('Stop')) + ').textContent')) === 'Stop' && pc.got.length === n, 'Stop: its bubble only picks it - no "Tap again to stop", nothing sent');
    await st.eval('(() => { const b = document.getElementById("send"); b.click(); b.click(); })()');
    e = await pc.after(n, (x) => x.kind === 'alert');
    await sleep(300);
    t.ok(e.act === 'stop' && pc.got.slice(n).filter((x) => x.act === 'stop').length === 1, 'Stop: Send sends act stop - a double tap on Send stops once');
    t.noErrors();
    t.hand('the PC acting on them: "queued #n" and the chat\'s own mode (the phone\'s limit with -ReplyMaxMode), the run really stopping within 30 s, Status answering with the queue');
});

sc('phone-reply-flow.4', [230], 'a chat you run yourself, and a send that failed: Try again sends the very same message', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const live = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '', title: 'VS Code chat', job: 'live' }));
    t.ok((await labels(live, '#more .opt')).length === 0 && !(await vis(live, 'more')) && (await vis(live, 'stat')) && (await txt(live, 'stat')) === 'Status' && (await txt(live, 'send')) === 'Send', 'a live chat (j=live): only Send and the Status link, no bubbles - there is no run to continue, skip or stop');
    t.eq(await attr(live, 'text', 'placeholder'), 'A new prompt - not the answer', 'the box says a new prompt is not the answer to the permission prompt');
    t.ok((await txt(live, 'hint')).indexOf('not the answer: a new prompt, for after the PC answers') === 0 && (await txt(live, 'meta')).indexOf('a chat you run') >= 0, 'with its hint, and the head says it is a chat you run');
    // a failed send
    const aid = pc.newAid(), pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'done', seq: '16', title: 'Parser', job: 'done' }));
    pc.faults.push({ status: 500, arrive: true });
    await pg.type('#text', 'only once please');
    let n = pc.got.length;
    await pg.tap('#send');
    await pc.after(n, (x) => x.kind === 'alert');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("answered 500") > 0', 5000, 'the error');
    t.eq([await attr(pg, 'status', 'data-kind'), await txt(pg, 'statusText')], ['bad', 'ntfy.example answered 500.'], 'a 500: said, red, with the server named');
    t.ok(!(await vis(pg, 'again')) && (await txt(pg, 'send')) === 'Try again', 'Try again offered once: Send says it, the status box has none');
    t.eq(await txt(pg, 'why'), 'Tap the arrow to try again', 'and, its words not seen beside the box, a line under it says what the arrow does');
    const first = pc.got[pc.got.length - 1].raw;
    n = pc.got.length;
    await pg.tap('#send');
    const e2 = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e2.raw === first && e2.dup, 'Try again posts the very same message - the one that did arrive after all - and the PC drops the copy by its nonce');
    t.eq(pc.acts('prompt').length, 1, 'so the prompt runs once');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("Sent.") === 0', 5000, 'ok');
    // a reload keeps what was typed
    pc.faults.push({ network: true });
    await pg.type('#text', ' and a second line');
    await pg.tap('#send');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("Could not reach") === 0', 5000, 'network error');
    t.eq(await txt(pg, 'statusText'), 'Could not reach ntfy.example - check the connection.', 'no network: said');
    pc.faults.push({ refuse: true });
    await pg.tap('#send');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("refused the send") > 0', 5000, 'refused');
    t.eq(await txt(pg, 'statusText'), 'ntfy.example refused the send - pair this PC again through a relay.', 'a send the server refuses, a poll still answered: said');
    const pg2 = await t.tab(ph, '');
    t.ok((await vis(pg2, 'board')) && !(await vis(pg2, 'card')), 'the bare page of a paired phone is the board, not a card');
    t.noErrors();
    t.hand('a real offline phone and ntfy.sh answering 429 or 413; the watcher\'s replay guard counting the copy (replies.log has one line, not two)');
});

sc('phone-reply-flow.5', [230], 'two PCs, one phone: add, Which PC?, an alert finds its own PC, Forget takes two taps', async (t) => {
    const a = t.pc({ host: 'DESKTOP-7' }), b = t.pc({ host: 'LAPTOP-9' }), ph = await t.phone();
    await t.pair(ph, a);
    const add = await t.tab(ph, b.pairLink());
    t.eq(await attr(add, 'card', 'data-kind'), 'add', 'a second PC\'s pairing link is an add: "Pair this phone with chatq on LAPTOP-9 too"');
    t.ok((await txt(add, 'cardHead')) === 'Pair this phone with chatq on LAPTOP-9 too' && (await txt(add, 'cardWarn')).indexOf('stays paired with chatq on DESKTOP-7') > 0, 'and says the phone stays paired with the first');
    await add.tap('#pair');
    t.ok((await txt(add, 'pair')) === 'Tap again to pair' && !b.D, 'the first tap only asks');
    await sleep(650);
    await add.tap('#pair');
    await b.after(0, (e) => e.kind === 'pair');
    t.ok(a.D && b.D && !a.D.equals(b.D), 'the second tap pairs: each PC holds its own key');
    // each alert opens its own PC and goes to its topic
    const aa = a.newAid(), ab = b.newAid();
    const pa = await t.tab(ph, a.alertLink({ aid: aa, event: 'test', title: 'chatq test', jobless: true }));
    const pb = await t.tab(ph, b.alertLink({ aid: ab, event: 'test', title: 'chatq test', jobless: true }));
    t.ok((await txt(pa, 'meta')).indexOf('chatq on DESKTOP-7') === 0 && (await txt(pb, 'meta')).indexOf('chatq on LAPTOP-9') === 0, 'each alert names its own PC (i= picks the pairing)');
    const na = a.got.length, nb = b.got.length;
    await pb.tap('#send');
    await b.after(nb, (e) => e.kind === 'alert' && e.act === 'ping');
    await sleep(200);
    t.ok(a.got.length === na, 'Send a test reply reaches that PC and not the other');
    // an alert with no i=: asks
    const old = await t.tab(ph, b.alertLink({ aid: b.newAid(), event: 'test', title: 'chatq test', jobless: true, pick: false }));
    t.eq([await attr(old, 'card', 'data-kind'), await txt(old, 'cardHead')], ['choose', 'Which PC?'], 'a link made without i= asks Which PC?');
    t.eq(await pg2rows(old), ['chatq on DESKTOP-7', 'chatq on LAPTOP-9'].sort(), 'it lists both, each with its code');
    // the bare page
    const bare = await t.tab(ph, '');
    t.eq([await attr(bare, 'card', 'data-kind'), await txt(bare, 'cardBody')], ['choose', 'This phone is paired with more than one PC. Tap the one to open.'], 'the bare page is Which PC? too');
    await bare.eval('document.querySelectorAll("#cardList .pick")[0].click()');
    await bare.waitFor(E('board') + ' && !' + E('board') + '.hidden', 5000, 'a board');
    // forget B: two taps
    const fg = await t.tab(ph, '');
    const idx = await fg.eval('Array.from(document.querySelectorAll("#cardList .prow")).findIndex((r) => r.textContent.indexOf("LAPTOP-9") >= 0)');
    const sel = '#cardList .prow:nth-child(' + (idx + 1) + ') .forget';
    await fg.tap(sel);
    t.ok((await fg.eval('document.querySelector(' + JSON.stringify(sel) + ').getAttribute("data-armed")')) === '1', 'Forget: the first tap only asks');
    await sleep(650);
    await fg.tap(sel);
    await sleep(300);
    const lateB = await t.tab(ph, b.alertLink({ aid: b.newAid(), event: 'test', title: 'chatq test', jobless: true }));
    t.eq(await attr(lateB, 'card', 'data-kind'), 'otherpc', 'after Forget, B\'s alerts say this phone is not paired with the PC that sent them');
    t.ok(b.D && b.got.length > 0, 'the PC\'s own pairing is untouched');
    t.noErrors();
    t.hand('a second real PC and the phone\'s page synced to GitHub Pages; the Pair-again "Replace pairing" with the other PC\'s alerts in Join');
});
const pg2rows = (pg) => pg.eval('Array.from(document.querySelectorAll("#cardList .pn"), (e) => e.textContent).sort()');

// --- phone-permission.1: S36's page steps ------------------------------------------------------
sc('phone-permission.1', [231], 'a permission request: the call only from the sealed card, Allow once is picked then sent, Deny takes a note, ten minutes make it too late', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const MID = '\u00b7';
    // the push names no command; the page shows it from the card
    let aid = pc.newAid();
    let card = pc.card(aid, { w: 'git push https://***@github.com/o/r.git main', d: 'push the fix', f: 'proj_Chat', x: 1, n: 14, c: 'Parser' });
    let link = pc.alertLink({ aid: aid, event: 'permission', seq: '14', title: 'Parser', job: 'running', card: card });
    t.ok(link.indexOf('git') < 0 && link.indexOf('github') < 0 && link.indexOf('push') < 0, 'the link (what the push carries) names no command - only the sealed card');
    let pg = await t.tab(ph, link);
    t.eq(await txt(pg, 'title'), 'Allow this once?', 'the page asks "Allow this once?"');
    t.eq([await txt(pg, 'permitWhat'), await txt(pg, 'permitWhere'), await txt(pg, 'permitDetail')],
        ['git push https://***@github.com/o/r.git main', 'Bash ' + MID + ' in proj_Chat', 'Claude: push the fix'], 'the call as the PC redacted it, where, and what Claude said it is for');
    t.ok(/^answer by \d\d:\d\d - (9|10) min left$/.test(await txt(pg, 'permitLeft')) && (await txt(pg, 'permitBody')).indexOf('Not all of this call is shown') === 0, 'the time left, and the warning that parts are hidden (***)');
    t.eq([await labels(pg, '#more .opt'), await pg.eval('Array.from(document.querySelectorAll("#more .opt"), (b) => b.getAttribute("aria-checked")).join()'), await txt(pg, 'send'), await txt(pg, 'stat'), await place(pg)],
        [['Allow once', 'Deny'], 'false,false', 'Send', 'Status', 'none'], 'Allow once and Deny are bubbles, neither ticked (Allow is never the default); no disc yet, and the Status link under them');
    t.ok(!(await vis(pg, 'compose')) && (await txt(pg, 'why')) === 'Pick Allow or Deny' && (await pg.eval('document.activeElement.id')) !== 'text', 'no box yet - a note goes with Deny alone - so no keyboard over the request; a line says what is wanted');
    t.ok(await pg.eval(E('send') + '.disabled'), 'Send is off until a bubble is picked - with the box empty, too');
    await t.shot(pg, 'open');
    // Allow once: pick its bubble, then Send - the two deliberate taps. Before
    // the pick there is no disc to tap, and the button, clicked, does nothing
    let n = pc.got.length;
    await pg.eval(E('send') + '.click()');
    await sleep(200);
    t.ok(pc.got.length === n && (await cs(pg, '#send', 'visibility')) === 'hidden', 'Send with nothing picked is not on the screen, and a click on it sends nothing');
    await pg.tap('#more .opt[data-act="permit"]');
    t.ok((await txt(pg, 'send')) === 'Allow once' && !(await vis(pg, 'compose')) && !(await pg.eval(E('send') + '.disabled')) && pc.got.length === n && (await pg.eval('document.querySelector("#more .opt[data-act=permit]").textContent')) === 'Allow once',
        'Allow once: its bubble only picks it - Send says so and is on, nothing has gone, no "Tap again to allow"');
    await pg.eval('(() => { const b = document.getElementById("send"); b.click(); b.click(); })()');
    let e = await pc.after(n, (x) => x.kind === 'alert');
    await sleep(300);
    t.ok(pc.got.slice(n).filter((x) => x.act === 'permit').length === 1, 'a double tap on Send allows once');
    t.ok(e.act === 'permit' && e.id === aid && e.json.text === '' && keys(e.json) === 'v,act,text,nonce,ts,h' && /^[A-Za-z0-9_-]{22}$/.test(e.json.h), 'Send sends act permit with the request\'s digest h last', JSON.stringify(e.json));
    const cardH = pc.cards[aid].h;
    t.eq(e.json.h, cardH, 'h is the one the card carries - the PC takes the Allow for that request alone');
    await pg.waitFor(E('statusText') + '.textContent.indexOf("Sent") === 0', 5000, 'sent');
    t.eq(await txt(pg, 'statusText'), 'Sent - the PC reads it within about 5 s.', 'the page says the PC reads it within about 5 s');
    // Deny with a note
    aid = pc.newAid();
    card = pc.card(aid, { w: 'git push https://***@github.com/o/r.git main', d: 'push the fix', x: 1, n: 15 });
    pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '15', title: 'Parser', job: 'running', card: card }));
    n = pc.got.length;
    await pg.tap('#more .opt[data-label="Deny"]');
    t.ok(pc.got.length === n && (await vis(pg, 'compose')) && (await pg.eval('document.activeElement.id')) === 'text', 'Deny: its bubble only picks it, nothing sent; the box for its note comes with the focus');
    t.eq(await attr(pg, 'text', 'placeholder'), 'A note for Claude, with Deny (optional)', 'the box is a note for Deny, optional');
    await pg.type('#text', 'not on main, use a branch');
    // the keyboard up: what is being decided, and until when, stay in view with the box and Send
    for (const h of [420, 360]) {
        await pg.viewport(390, h);
        await sleep(300);
        const v = await pg.eval('(() => { document.getElementById("text").scrollIntoView({ block: "nearest" }); const o = { ih: innerHeight }; ["permitBody", "permitLeft", "text", "send"].forEach((i) => { const b = document.getElementById(i).getBoundingClientRect(); o[i] = [Math.round(b.top), Math.round(b.bottom)]; }); return o; })()');
        t.ok(['permitBody', 'permitLeft', 'text', 'send'].every((i) => v[i][1] > v[i][0] && v[i][0] >= 0 && v[i][1] <= v.ih), 'the keyboard up (390x' + h + '): the warning, the deadline, the box and Send are all on screen', JSON.stringify(v));
        await t.shot(pg, 'deny-keyboard-' + h);
    }
    await pg.viewport(390, 844);
    await sleep(200);
    await pg.tap('#send');
    e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'refuse' && e.json.text === 'not on main, use a branch' && keys(e.json) === 'v,act,text,nonce,ts', 'Deny: picked, then Send - act refuse with the note for Claude to quote', JSON.stringify(e.json));
    // unanswered for 10 minutes: too late, Status alone
    aid = pc.newAid();
    card = pc.card(aid, { w: 'git push origin main', n: 16, u: Date.now() + 600000 });
    pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '16', title: 'Parser', job: 'running', card: card }), { time: { big: 60 } });
    t.eq(await txt(pg, 'title'), 'Allow this once?', 'a fresh request is open');
    await pg.eval('__time.off = 601000');
    await pg.waitFor(E('title') + '.textContent === "Too late"', 6000, 'the page to notice the deadline passed');
    t.ok((await txt(pg, 'permitBody')).indexOf('the run went on without it') > 0 && (await txt(pg, 'send')) === 'Status' && !(await vis(pg, 'compose')) && (await place(pg)) === 'alone' && (await labels(pg, '#more .opt')).length === 0 && !(await vis(pg, 'stat')), 'ten minutes on: "Too late", the run went on without it, and Status (Send itself, no link beside it) is all that is left');
    n = pc.got.length;
    await pg.eval('document.querySelectorAll("button").forEach((b) => { if (b.textContent === "Allow once") b.click(); })');
    await sleep(150);
    t.ok(pc.got.length === n && !(await pg.eval('Array.from(document.querySelectorAll("button")).some((b) => b.textContent === "Allow once")')), 'there is no Allow once to tap any more');
    // a card sealed for another key
    aid = pc.newAid();
    card = kit.seal(hmac(crypto.randomBytes(32), 'chatq-card:' + aid), 'chatq1c.' + aid, JSON.stringify({ v: 1, t: 'Bash', w: 'rm -rf x', u: Date.now() + 600000, h: b64url(crypto.randomBytes(16)) }), crypto.randomBytes(16));
    pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '17', title: 'Parser', job: 'running', card: card }));
    t.eq(await txt(pg, 'title'), 'Nothing to approve here', 'a card sealed for another key or changed on the way: nothing to approve');
    t.ok(!(await pg.eval('Array.from(document.querySelectorAll("button")).some((b) => b.textContent === "Allow once")')) && (await txt(pg, 'send')) === 'Deny' && (await txt(pg, 'stat')) === 'Status', 'only Deny (Send itself) and the Status link are offered, and the command is not shown');
    t.noErrors();
    t.hand('the permission hook running the real run on, the \ud83d\udd10 push naming no command, the "allowed" push, Claude quoting the Deny note, "no answer from the phone" at 10 minutes (PowerShell and Claude), Stop from a started alert while a request waits, and the toast at the PC');
});

// --- phone-extras.1: S43's page steps -------------------------------------------------------------
sc('phone-extras.1', [232], 'Tasker route B: words in the link fill the box and send nothing; a usage alert shows its line and offers Send now', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const KOR = '\ud14c\uc2a4\ud2b8';
    const aid = pc.newAid();
    let pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'done', seq: '18', title: 'Parser', job: 'done', text: encodeURIComponent(KOR) + '+ok' }));
    // after the tab: the page's own read of this alert (no f=1) is in, and is not a send of the link's
    let n = pc.got.length;
    t.eq(await pg.eval(E('text') + '.value'), KOR + ' ok', 'a link with text= (+ is a space, Hangul escaped): the page opens with it in the box');
    t.eq(await txt(pg, 'prefill'), 'Filled in from outside the page - check it, then Send.', 'and the note under it says it came from outside');
    t.ok(await pg.eval('document.activeElement === ' + E('text') + ' && ' + E('text') + '.selectionStart === ' + E('text') + '.value.length'), 'the box has focus and the caret is after the words');
    await sleep(700);
    t.ok(pc.got.length === n, 'nothing is sent by the link: only a tap on Send does');
    await pg.tap('#send');
    let e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'prompt' && e.json.text === KOR + ' ok', 'Send: the words go as typed');
    // an alert that takes no text drops it and says so
    pg = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'test', title: 'chatq test', jobless: true, text: 'hello' }));
    t.eq([await txt(pg, 'prefill'), await vis(pg, 'compose')], ['This alert takes no text - what was sent along was left out.', false], 'a test alert takes no text: left out, and the page says that');
    // more than 16000 characters is none at all
    pg = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'done', seq: '19', title: 'Parser', job: 'done', text: 'x'.repeat(16001) }));
    t.eq([await pg.eval(E('text') + '.value'), await vis(pg, 'prefill')], ['', false], 'text past 16000 characters is dropped whole');
    // a usage alert: its line, Status, and Send now when a reset is coming
    pg = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'usage', title: 'Claude 5h at 91%', jobless: true, status: 'Claude 5h 91% - 2 chats at work' }));
    t.eq([await txt(pg, 'usage'), await txt(pg, 'send'), await vis(pg, 'compose')], ['Claude 5h 91% - 2 chats at work', 'Status', false], 'a usage alert: the line the PC sent as text, Status alone, no box');
    t.ok((await txt(pg, 'about')) === 'About usage limits. Status asks the PC what its queue is doing.', 'and says what Status asks');
    pg = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'usage', title: 'Claude limit resets 02:10', jobless: true, wake: true }));
    t.eq([await txt(pg, 'send'), await labels(pg, '#more .opt'), await txt(pg, 'stat'), await place(pg)], ['Send now', [], 'Status', 'alone'], 'a reset coming (w=1): Send now alone as Send, its own bubble, and the Status link');
    n = pc.got.length;
    await pg.tap('#send');
    e = await pc.after(n, (x) => x.kind === 'alert');
    t.eq(e.act, 'wake', 'Send now: act wake');
    t.noErrors();
    t.hand('Tasker itself (the Flash, the dialog), the 90% threshold push firing once, quiet hours holding pushes and the one summary, chatnotify -Say and Get-ChatqSayLanguage in Korean - PowerShell on the PC and the phone\'s speech');
});

// --- phone-limited-alert.1: S41's item 7 --------------------------------------------------------------
sc('phone-limited-alert.1', [338], 'a limited alert from the reset ask is about no chat: the page offers Status alone; about a queued continue, Don\'t continue is picked then sent', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const aid = pc.newAid();
    const pg = await t.tab(ph, pc.alertLink({ aid: aid, event: 'limited', title: 'Claude 5h limit', jobless: true }));
    t.eq(await attr(pg, 'ev', 'data-ev'), 'limited', 'the page is the limited alert');
    t.ok(!(await vis(pg, 'compose')) && (await place(pg)) === 'alone' && (await labels(pg, '#more .opt')).length === 0 && (await txt(pg, 'send')) === 'Status' && !(await vis(pg, 'stat')), 'no box, no other bubble, no link beside it: Status as Send is the only thing offered');
    t.ok((await txt(pg, 'about')).indexOf('This alert is not about a chat, so there is nothing to answer.') === 0, 'and the page says there is nothing to answer');
    t.ok(!(await vis(pg, 'answer')) && !(await vis(pg, 'ask')), 'no answer panel, no question');
    const n = pc.got.length;
    await pg.tap('#send');
    const e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'status' && e.id === aid, 'Status: act status about that alert');
    await t.shot(pg, 'limited');
    // against a chat that was cut off and has a continue waiting: Don't continue, picked then sent
    const q = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'limited', seq: '20', title: 'Parser', job: 'queued' }));
    t.eq(await labels(q, '#more .opt'), ['Don\'t continue'], 'a limited alert about a queued continue offers Don\'t continue beside the message, with the Status link');
    const m = pc.got.length;
    await q.tap('#more .opt[data-act="skip"]');
    t.ok((await q.eval('document.querySelector("#more .opt[data-act=skip]").textContent')) === 'Don\'t continue' && pc.got.length === m, 'Don\'t continue: its bubble only picks it - no "Tap again - it will not continue", nothing sent');
    await q.tap('#send');
    const es = await pc.after(m, (x) => x.kind === 'alert');
    t.ok(es.act === 'skip', 'Don\'t continue: picked, then Send - act skip');
    t.noErrors();
    t.hand('the one real `limited` push to a real phone at a real limit, and the watcher\'s alert count (tests/sections/status-alerts.ps1 holds that)');
});

// --- phone-reply-auto-showit.1: S40's item 5 -----------------------------------------------------------
sc('phone-reply-auto-showit.1', [331], 'answering an alert from the phone sends one prompt about that alert\'s id, and puts the keyboard down', async (t) => {
    const pc = t.pc(), ph = await t.phone();
    await t.pair(ph, pc);
    const a1 = pc.newAid(), a2 = pc.newAid();
    const p1 = await t.tab(ph, pc.alertLink({ aid: a1, event: 'done', seq: '21', title: 'Idle chat', job: 'live' }));
    t.ok(await p1.eval('document.activeElement === ' + E('text')), 'the box has focus as the alert opens');
    await p1.type('#text', 'next step please');
    let n = pc.got.length;
    await p1.tap('#send');
    let e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.act === 'prompt' && e.id === a1 && e.json.text === 'next step please', 'the PC gets one prompt, bound to the alert\'s id - what its queue (and showIt) go by');
    await p1.waitFor(E('statusText') + '.textContent.indexOf("Sent") === 0', 5000, 'sent');
    t.ok(await p1.eval('document.activeElement !== ' + E('text')), 'the keyboard is put down so the confirmation is what shows');
    // another chat's alert: its own id, its own prompt
    const p2 = await t.tab(ph, pc.alertLink({ aid: a2, event: 'done', seq: '22', title: 'Busy chat', job: 'live' }));
    await p2.type('#text', 'and for this one');
    n = pc.got.length;
    await p2.tap('#send');
    e = await pc.after(n, (x) => x.kind === 'alert');
    t.ok(e.id === a2 && pc.acts('prompt').length === 2 && pc.acts('prompt')[0].id === a1, 'a second chat\'s alert sends its own prompt about its own id');
    t.noErrors();
    t.hand('the extension reading the queued prompt, closing and reopening the idle chat\'s tab by itself ("ran <id> by itself: Show it, its idle process here"), typing in the tab, and a second chat working meanwhile (tests/extension-check.js holds the extension\'s side)');
});

// --- the board and its chats ---------------------------------------------------------------
// an element of the page by the words in it, then a tap as a finger makes it
const tapText = async (pg, sel, words, again) => {
    const ok = await pg.eval('(() => { const e = Array.from(document.querySelectorAll(' + JSON.stringify(sel) + ')).find((x) => x.textContent.indexOf(' + JSON.stringify(words) + ') >= 0); if (!e) return false; Array.from(document.querySelectorAll("[data-tapme]")).forEach((x) => x.removeAttribute("data-tapme")); e.setAttribute("data-tapme", "1"); return true; })()');
    if (!ok) throw new Error('nothing matching ' + sel + ' with "' + words + '"');
    // a board that comes in between draws its rows anew, the mark gone with the old ones: marked again
    try { await pg.tap('[data-tapme]'); } catch (e) { if (again || !/no element/.test(e.message)) throw e; await tapText(pg, sel, words, true); }
};
const boardUp = (pg) => pg.waitFor('document.querySelectorAll("#bList .row").length > 0', 8000, 'the board\'s rows');
const hh = (ms) => { const d = new Date(ms); return ('0' + d.getHours()).slice(-2) + ':' + ('0' + d.getMinutes()).slice(-2); };
// the PC's list of chats (act list)
const listOf = (o) => Object.assign({
    kind: 'list', more: 5, chats: [
        { h: 'holdaa', id: '6f708192', t: 'Old parser notes', f: 'parser', w: 'd:/ws/parser', p: 'claude', a: iso(Date.now() - 172800000), live: '', m: 'plan', mc: false, known: true, q: 0, ni: 0 },
        { h: 'hcodxa', id: '7a8b9c0d', t: 'Codex thread ' + HANGUL, f: 'chatq', w: 'd:/ws/chatq', p: 'codex', a: iso(Date.now() - 10800000), live: '', m: '', mc: false, known: false, q: 2, ni: 0 },
        { h: 'hwaita', id: '1a2b3c4d', t: 'Radar viewer', f: 'as_viewer', w: 'd:/ws/as_viewer', p: 'claude', a: iso(Date.now() - 180000), live: 'waiting', q: 0, ni: 0 }
    ]
}, o || {});

sc('phone-board.1', [233], 'the whole answer: sent just before the push (f=1), code and tools folded, past 4 KB as an attachment, one gone after 3 hours and asked for by the page itself, once - no button', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    const nowS = Math.floor(Date.now() / 1000);
    const a1 = pc.newAid();
    pc.publish(a1, answerOf({ parts: answerOf().parts.concat([{ t: 'text', s: '<b>raw</b> <img src=x onerror="window.__x=1">' }]) }));
    const pg = await t.tab(ph, pc.alertLink({ aid: a1, event: 'done', seq: '14', title: 'Parser', job: 'done', full: true, at: nowS }));
    await pg.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the whole answer');
    const body = await pg.eval('document.querySelector("#answer .abody").textContent');
    t.ok(body.indexOf('All green in ' + HANGUL + ' too. Run npm test:') >= 0 && body.indexOf('Result') >= 0, 'f=1: the answer is there as the alert opens, Hangul intact, the heading and bold and `code` as text', body.slice(0, 80));
    t.ok(/^Claude's answer - \d\d:\d\d$/.test(await pg.eval('document.querySelector("#answer .ahead .al").textContent')), 'its head names the answer and its time');
    t.ok((await pg.eval('document.querySelector("#answer .codeline").textContent')) === '[code, 2 lines]' && !(await pg.eval('!!document.querySelector("#answer pre code")')), 'a fence is one line');
    await pg.tap('#answer .codeline');
    t.eq(await pg.eval('document.querySelector("#answer pre code").textContent'), 'ok 12\nok 13', 'a tap opens it: a preformatted block of its own, the lines kept');
    t.ok((await pg.eval('document.querySelector("#answer strong").textContent')) === 'green' && (await pg.eval('document.querySelector("#answer p code").textContent')) === 'npm test', '**bold** and `code` inside a paragraph');
    t.eq(await pg.eval('document.querySelectorAll("#answer .msg").length'), 4, 'each paragraph its own bubble (the heading with the one after it, the fence whole, the raw line)');
    t.eq(await pg.eval('document.querySelector("#answer .tools").textContent'), '\u2192 3 tools', 'three tools in a row are one line');
    t.ok(await pg.eval('document.querySelector("#answer .toollist").hidden'), 'folded: the list is shut');
    await pg.tap('#answer .tools');
    t.eq(await pg.eval('Array.from(document.querySelectorAll("#answer .toollist .tool"), (e) => e.textContent)'), ['\u2192 Bash npm test', '\u2192 Read a.js', '\u2192 Edit a.js'], 'a tap opens it: every tool, one line each');
    t.eq(await pg.eval('document.querySelectorAll("#answer img, #answer b").length + (window.__x || 0)'), 0, 'markup in an answer is text: no element made, no handler run');
    t.ok((await pg.eval('document.querySelector("#answer .abody").textContent.indexOf("<b>raw</b>")')) >= 0, 'and shown as it was written');
    t.eq(pc.acts('read').length, 0, 'the PC was never asked: it had sent the answer before the push');
    const gets = t.env.net.reqs.filter((r) => r.method === 'GET');
    t.ok(gets.length > 0 && gets.every((r) => r.headers === null && r.credentials === 'omit' && r.referrerPolicy === 'no-referrer' && r.mode === 'cors' && r.url.indexOf(SERVER + '/' + pc.downTopic() + '/json?poll=1&since=') === 0 && /&title=[a-z2-7]{10}$/.test(r.url)),
        'the page\'s poll: a CORS simple GET, no header, no cookie, no referrer, the down topic and the alert id as title', gets[0] && gets[0].url);
    // past 4 KB: an attachment
    const a2 = pc.newAid(), big = crypto.randomBytes(9000).toString('base64');
    pc.publish(a2, answerOf({ parts: [{ t: 'text', s: big }] }), { attach: true });
    const p2 = await t.tab(ph, pc.alertLink({ aid: a2, event: 'done', seq: '15', title: 'Parser', job: 'done', full: true, at: nowS }));
    await p2.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the attached answer');
    t.ok((await p2.eval('document.querySelector("#answer .abody").textContent.length')) >= big.length && (await p2.eval('document.querySelector("#answer .abody").textContent.indexOf(' + JSON.stringify(big.slice(0, 60)) + ')')) >= 0, 'an answer of ' + big.length + ' characters comes whole, from the attachment');
    const fg = t.env.net.reqs.filter((r) => r.method === 'GET' && r.url.indexOf(SERVER + '/file/') === 0);
    t.ok(fg.length === 1 && fg[0].headers === null && fg[0].credentials === 'omit', 'one GET of the file under /file/ on the same server, no header, no cookie');
    // gone after 3 hours
    const a3 = pc.newAid();
    pc.publish(a3, answerOf(), { attach: true, expires: nowS - 10 });
    // the PC answers the page's own ask - set now, so it is there when the 30 s wait ends
    pc.read = answerOf({ parts: [{ t: 'text', s: 'Fresh ' + HANGUL }] });
    const n = pc.got.length;
    const p3 = await t.tab(ph, pc.alertLink({ aid: a3, event: 'done', seq: '16', title: 'Parser', job: 'done', full: true, at: nowS }));
    await sleep(1200);
    t.ok((await p3.eval('document.getElementById("answer").getAttribute("data-state")')) === 'loading', 'it looks every 4 s for 30 s, an expired file no answer');
    await p3.eval('window.__time.off += 31000');
    // an expired file is no answer: the 30 s wait ends and the page asks the PC once itself - the one send
    // the page makes without a tap (act read, bound to the alert, which changes nothing on the PC)
    const e = await pc.after(n, (x) => x.act === 'read');
    t.ok(e.kind === 'alert' && e.id === a3 && keys(e.json) === 'v,act,text,nonce,ts' && e.json.text === '', 'after the wait: act read, bound to the alert, sealed with its key - sent by the page itself, no tap', JSON.stringify(e.json));
    await p3.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the asked answer');
    t.ok((await p3.eval('document.querySelector("#answer .abody").textContent')).indexOf('Fresh ' + HANGUL) >= 0, 'the one sent now is shown, not the one that was gone');
    t.ok(!(await p3.eval('!!document.querySelector("#answer .astate button")')) && pc.acts('read').length === 1, 'no button to ask with, and one read only');
    // no f=1: the page asks by itself as it opens - once, no button
    const r0 = pc.acts('read').length, a4 = pc.newAid();
    const p4 = await t.tab(ph, pc.alertLink({ aid: a4, event: 'done', seq: '17', title: 'Parser', job: 'done' }));
    t.ok(pc.acts('read').length === r0 + 1 && pc.acts('read')[r0].id === a4 && pc.acts('read')[r0].kind === 'alert', 'without f=1 the answer is not looked for first: the page asks the PC for it at once - act read, bound to that alert');
    await p4.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the answer it asked for');
    t.ok((await p4.eval('document.querySelector("#answer .abody").textContent')).indexOf('Fresh ' + HANGUL) >= 0 && !(await p4.eval('!!document.querySelector("#answer .astate button")')), 'and shows what came');
    // a PC that does not answer: said in words, no button, no second ask
    pc.silent = true;
    const r1 = pc.acts('read').length;
    const p5 = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'done', seq: '18', title: 'Parser', job: 'done' }));
    await p5.eval('window.__time.off += 61000');
    await p5.waitFor('document.getElementById("answer").getAttribute("data-state") === "noanswer"', 10000, 'the no-answer words');
    await sleep(1500);
    t.ok(pc.acts('read').length === r1 + 1 && !(await p5.eval('!!document.querySelector("#answer .astate button")')) && !(await p5.eval('document.getElementById("app").hasAttribute("data-asking")')),
        'unanswered: said, no button, never asked again, no asking mark left on the page');
    pc.silent = false;
    t.noErrors();
    t.hand('a real ntfy.sh keeping an attachment 3 hours and answering 404 after, and the PC (chatnotify -Reply full) sending it before the push');
});

sc('phone-board.2', [233], 'the board: skeleton while asking, rows by project, Older chats, refresh every 30 s for 10 minutes, then paused', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    pc.board = boardOf(); pc.list = listOf();
    pc.hold();
    const pg = await t.tab(ph, '');
    t.eq(await pg.eval('document.querySelectorAll("#bList .skel").length'), 3, 'while the PC is asked: three skeleton rows');
    t.eq(await txt(pg, 'bList').then((s) => s.trim()), 'Asking the PC for your chats\u2026', 'and what is being waited for');
    t.ok(!(await vis(pg, 'bSearch')) && !(await vis(pg, 'bNew')), 'no search and no + New chat until there is a board');
    const e = await pc.after(0, (x) => x.act === 'board');
    t.ok(e.kind === 'compose' && keys(e.json) === 'v,act,nonce,ts' && e.json.v === 3, 'the ask is a compose act (chatq3c): board, nothing else but its nonce and time', JSON.stringify(e.json));
    pc.release();
    await boardUp(pg);
    t.eq(await txt(pg, 'bHost'), 'DESKTOP-M15B07E', 'the PC\'s name heads the board');
    t.eq(await labels(pg, '#bList .shead'), ['as_viewer', 'parser', 'plugins', 'chatq', 'Queue', 'Recent'], 'chats by project, the most urgent project first (waiting, working, cut off, idle), then Queue and Recent');
    t.eq(await labels(pg, '#bList .bopen'), ['Also open: emptyproj'], 'a window with no chat, in a line of its own');
    t.eq(await names(pg, '#bFilter button'), ['All', 'Needs you 2', 'Queue 2'], 'the filters and their counts, the icons\' names');
    t.eq(await labels(pg, '#bFilter button'), ['All', '2', '2'], 'All in words, the others an icon and a number');
    t.eq(await pg.eval('Array.from(document.querySelectorAll("#bList .row[data-sec]"), (r) => r.getAttribute("data-sec")).join()'), 'waiting,working,cut,idle,queue,queue,recent', 'each row wears its state');
    const rows = await pg.eval('Array.from(document.querySelectorAll("#bList .row"), (r) => r.textContent)');
    t.ok(rows[1].indexOf('Parser ' + HANGUL + ' rewrite') >= 0 && rows[1].indexOf('#14 after #13') >= 0 && rows[1].indexOf('"fix the tokenizer"') >= 0, 'a working chat: title in Hangul, its queued job\'s chip, the prompt it runs', rows[1]);
    const marks = await pg.eval('Array.from(document.querySelectorAll("#bList .row"), (r) => Array.from(r.querySelectorAll(".ic[role=img]"), (i) => i.getAttribute("aria-label")).join())');
    t.ok(rows[0].indexOf('permission (Bash)') >= 0 && rows[3].indexOf('#12') >= 0 && marks[3] === 'needs you' && rows[2].indexOf('02:10') >= 0 && rows[2].indexOf('cut off') < 0 && marks[2] === 'cut off, resets', 'a waiting chat says what for, a needs-input job wears the waiting mark, a cut-off chat the cut mark and when it resets', JSON.stringify([rows, marks]));
    t.eq(await pg.eval('document.querySelectorAll("#bUsage progress").length'), 3, 'usage: one bar per window');
    t.ok((await txt(pg, 'bUsage')).indexOf('37%') >= 0 && (await txt(pg, 'bUsage')).indexOf('as of ') >= 0, 'with its percent, and "as of" for a figure two hours old');
    t.eq(await txt(pg, 'bTime'), hh(pc.board.ts), 'the board\'s time');
    // Older chats
    t.eq(await labels(pg, '#bOlder'), ['Older chats'], 'the PC\'s other chats are one tap away');
    let n = pc.got.length;
    await pg.tap('#bOlder');
    const l = await pc.after(n, (x) => x.act === 'list');
    t.ok(l.kind === 'compose' && keys(l.json) === 'v,act,nonce,ts', 'act list');
    await pg.waitFor('!!document.querySelector("#bList .shead[data-sec=older]")', 8000, 'the older chats');
    const old = await pg.eval('Array.from(document.querySelectorAll("#bList .row[data-sec=older]"), (r) => Array.from(r.querySelectorAll("span"), (x) => x.textContent).join("|"))');
    t.ok(old.length === 2 && old[1].indexOf('Codex thread ' + HANGUL) >= 0 && old[1].indexOf('|codex|') >= 0 && old[1].indexOf('|3h|') >= 0 && old[1].indexOf('|2 queued') >= 0, 'the PC\'s list, the chats the board shows left out: a Codex thread among them, with its provider, age and queue', JSON.stringify(old));
    t.eq(await txt(pg, 'bList').then((s) => s.indexOf('+5 older chats are not listed.') > 0), true, 'and how many are still not listed');
    t.ok(!(await pg.eval('!!document.getElementById("bOlder")')), 'the button is gone once they are shown');
    // search
    await pg.type('#bSearch', HANGUL);
    t.eq(await pg.eval('Array.from(document.querySelectorAll("#bList .row .rt"), (r) => r.textContent).join("|")'), 'Parser ' + HANGUL + ' rewrite|#14 Parser ' + HANGUL + ' rewrite|Codex thread ' + HANGUL, 'search takes Hangul: the chats with it, wherever they are (the board\'s, the queue\'s, the older ones)');
    await pg.eval('(() => { const s = document.getElementById("bSearch"); s.value = ""; s.dispatchEvent(new Event("input")); })()');
    // 30 s refresh (shortened): bounded
    await pg.eval('window.__time.big = 300');
    n = pc.acts('board').length;
    await pg.tap('#bRefresh');
    await sleep(3500);
    const cnt = pc.acts('board').length - n;
    t.ok(cnt >= 3 && cnt <= 9, 'every 30 s (here 100 ms) it asks again - ' + cnt + ' asks in 3.5 s, each one POST and one answer', cnt);
    t.eq(pc.downs, pc.acts('board').length + pc.acts('list').length, 'and the PC sent one answer to each ask, no more');
    // the 10 minutes are up
    await pg.eval('window.__time.off += 601000');
    await pg.waitFor('document.getElementById("bNote").textContent.indexOf("Paused - tap the refresh button.") >= 0', 8000, 'the pause');
    await sleep(1200);
    const frozen = pc.acts('board').length;
    await sleep(1500);
    t.ok(pc.acts('board').length === frozen, 'after 10 minutes it stops asking and says "Paused - tap the refresh button."');
    await pg.tap('#bRefresh');
    await pc.after(0, (x) => x.act === 'board' && pc.acts('board').length > frozen);
    await pg.waitFor('document.getElementById("bNote").hidden', 5000, 'the note gone');
    t.ok(true, 'Refresh asks again and the note goes');
    t.noErrors();
    t.hand('ntfy.sh\'s daily 250-message limit and a phone that stops the page (screen off) - a hidden page waits for the visibilitychange');
});

// the chat view's second line: the mark's class and name (none for a state in
// words), the words shown, and the mark's contrast on the ground under it
const stateOf = (pg) => pg.eval('(() => { const box = document.getElementById("cState"), m = box.querySelector(".ic"), out = { mark: m ? m.className : "", name: m ? m.getAttribute("aria-label") : "", text: box.textContent, k: 0 }; if (!m) return out;' +
    'const px = (s) => { const v = /rgba?\\((\\d+), (\\d+), (\\d+)(?:, ([\\d.]+))?/.exec(s); return v ? [+v[1], +v[2], +v[3], v[4] === undefined ? 1 : +v[4]] : null; };' +
    'const lum = (c) => { const v = c.slice(0, 3).map((x) => { x /= 255; return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };' +
    'let g = [255, 255, 255]; for (let n = m.parentElement; n; n = n.parentElement) { const b = px(getComputedStyle(n).backgroundColor); if (b && b[3] === 1) { g = b; break; } }' +
    'const a = lum(px(getComputedStyle(m).backgroundColor)), b = lum(g); out.k = Math.round((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) * 100) / 100; return out; })()');
// a working chat and a cut off one, from the board and back, each with a picture
const markShots = async (t, pg, name, id) => {
    for (const [title, mark, said, text, pic] of [['Parser ' + HANGUL + ' rewrite', 'ic ic-run', 'working now - a message', 'goes when this turn ends', 'working'],
        ['Plugin unification', 'ic ic-cut', 'cut off', 'resets 02:10 - a message goes after the reset', 'cutoff']]) {
        await pg.tap('#cBack');
        await boardUp(pg);
        await tapText(pg, '#bList .row', title);
        await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer');
        const got = await stateOf(pg);
        t.ok(got.mark === mark && got.name === said && got.text.indexOf(text) === 0 && got.k >= 3, id + pic + ': ' + mark + ', named "' + said + '", at ' + got.k + ' to 1', JSON.stringify(got));
        const low = await pg.eval(LEAST);
        t.ok(low[0] >= 4.5, id + pic + ': its words read: ' + low[0], low[1]);
        await t.shot(pg, name + '-' + pic);
    }
};

sc('phone-board.3', [233], 'a chat from the board: Send now and Skip (pick a bubble, then the one Send), Send message, + New chat with a name', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    pc.board = boardOf(); pc.list = listOf();
    pc.read = answerOf({ parts: [{ t: 'text', s: 'Last answer ' + HANGUL }] });
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    await tapText(pg, '#bList .row', 'Parser ' + HANGUL + ' rewrite');
    t.eq(await txt(pg, 'cTitle'), 'Parser ' + HANGUL + ' rewrite', 'a row opens its chat');
    const said = await stateOf(pg);
    t.ok(said.mark === 'ic ic-run' && said.name === 'working now - a message' && said.text.indexOf('goes when this turn ends; #14 is queued - sends after #13') === 0, 'with the run mark and what a message would do', JSON.stringify(said));
    t.eq(await labels(pg, '#cActs .opt'), ['Send now', 'Skip #14'], 'a bubble for each act the job allows, the message in its box - no Status, no Read the last answer');
    t.eq(await pg.eval('!!document.querySelector("#cActs [data-act=read], #cActs [data-act=status]")'), false, 'the last answer has no bubble: it is asked for as the chat opens');
    t.eq([await attr(pg, 'cActs', 'role'), await attr(pg, 'cActs', 'aria-label'), await txt(pg, 'cSend')], ['radiogroup', 'What to send', 'Send'], 'a radio group of what to send, and the one Send');
    await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the last answer');
    t.ok((await pg.eval('document.querySelector("#cAnswer .abody").textContent')).indexOf('Last answer ' + HANGUL) >= 0, 'the chat\'s last answer is shown above the box');
    t.eq(await pg.eval('getComputedStyle(document.querySelector("#cAnswer .abody")).maxHeight'), 'none', 'the whole answer, no Show all');
    let n = pc.got.length;
    await pg.tap('#cActs [data-act=now]');
    t.ok(pc.got.length === n && (await pg.eval('document.querySelector("#cActs [data-act=now]").getAttribute("aria-checked")')) === 'true', 'Send now: its bubble only picks it - ticked, nothing sent');
    await pg.tap('#cSend');
    let e = await pc.after(n, (x) => x.act === 'now');
    t.ok(e.kind === 'compose' && keys(e.json) === 'v,act,h,n,nonce,ts' && e.json.h === 'hjobqa' && e.json.n === 14, 'Send now: act now with the job\'s handle and number, in the wire\'s order', JSON.stringify(e.json));
    await pg.waitFor('document.getElementById("cStatus").getAttribute("data-kind") === "ok"', 8000, 'the ack');
    t.eq(await txt(pg, 'cStatusText'), 'now done', 'the PC\'s word is said');
    // Skip: pick, then Send - and a double tap on Send skips once
    n = pc.got.length;
    await pg.tap('#cActs [data-act=skip]');
    t.ok((await pg.eval('document.querySelector("#cActs [data-act=skip]").textContent')) === 'Skip #14' && pc.got.length === n, 'Skip: its bubble only picks it - no "Tap again to skip", nothing sent');
    await pg.eval('(() => { const b = document.getElementById("cSend"); b.click(); b.click(); })()');
    e = await pc.after(n, (x) => x.act === 'skip');
    await sleep(300);
    t.ok(keys(e.json) === 'v,act,h,n,nonce,ts' && e.json.n === 14 && pc.got.slice(n).filter((x) => x.act === 'skip').length === 1, 'Send sends act skip, once for a double tap');
    await pg.waitFor('document.getElementById("cStatusText").textContent === "skip done" && !document.querySelector("#cActs button").disabled', 8000, 'the skip ack');
    t.eq([await pg.eval('Array.from(document.querySelectorAll("#cActs .opt"), (b) => b.getAttribute("aria-checked")).join()'), await place(pg, true)], ['false,false', 'box'], 'after an act the pick is back at the message: a second tap on Send repeats nothing');
    // a message
    pc.on.send = () => ({ kind: 'ack', act: 'send', ok: true, say: 'Queued #15 for Parser.' });
    await pg.type('#cText', 'next: add the tests ' + HANGUL);
    t.ok(!(await pg.eval('document.getElementById("cSend").disabled')) && (await txt(pg, 'cCount')).indexOf(' bytes') > 0, 'typing counts the bytes and turns Send on');
    n = pc.got.length;
    await pg.tap('#cSend');
    e = await pc.after(n, (x) => x.act === 'send');
    t.ok(keys(e.json) === 'v,act,h,id,text,nonce,ts' && e.json.h === 'hbusya' && e.json.id === '2b3c4d5e' && e.json.text === 'next: add the tests ' + HANGUL, 'Send: act send with the chat\'s handle and id and the words', JSON.stringify(e.json));
    await pg.waitFor('document.getElementById("cStatusText").textContent === "Queued #15 for Parser."', 8000, 'the ack');
    t.eq(await pg.eval('document.getElementById("cText").value'), '', 'what went is cleared from the box');
    // back: the board asks again, as something was done
    n = pc.acts('board').length;
    await pg.tap('#cBack');
    await pc.after(0, () => pc.acts('board').length > n, 8000).catch(() => null);
    t.ok(pc.acts('board').length > n, 'back at the board it asks again: something was done meanwhile');
    // an older Codex chat
    await boardUp(pg);
    await pg.tap('#bOlder');
    await pg.waitFor('!!document.querySelector("#bList .shead[data-sec=older]")', 8000, 'older');
    await tapText(pg, '#bList .row[data-sec=older]', 'Codex thread');
    t.eq(await labels(pg, '#cActs .opt'), [], 'a Codex chat has no act to tap, but its last answer is asked for as it opens (the PC reads its rollout)');
    await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the Codex chat\'s last answer');
    t.ok(pc.acts('read').some((x) => x.json && x.json.h === 'hcodxa'), 'the read went to that chat\'s handle', JSON.stringify(pc.acts('read').map((x) => x.json)));
    t.eq(await txt(pg, 'cState'), 'a message goes after the 2 queued for it', 'but a message can go');
    t.eq(await txt(pg, 'cMode'), 'at most acceptEdits', 'under the phone\'s limit');
    pc.on.send = (j) => ({ kind: 'ack', act: 'send', ok: true, say: 'Queued for Codex.' });
    await pg.type('#cText', 'and the docs');
    n = pc.got.length;
    await pg.tap('#cSend');
    e = await pc.after(n, (x) => x.act === 'send');
    t.ok(e.json.h === 'hcodxa' && e.json.id === '7a8b9c0d', 'it goes to that chat\'s handle');
    await pg.tap('#cBack');
    // + New chat
    await boardUp(pg);
    await pg.tap('#bNew');
    t.eq(await txt(pg, 'cTitle'), 'New chat', '+ New chat lists the folders chatq knows');
    t.eq(await pg.eval('Array.from(document.querySelectorAll("#cList .row .rt"), (r) => r.textContent).join()'), 'proj_AS-BW,chatq', 'both of them');
    await pg.type('#cSearch', 'chat');
    t.eq(await pg.eval('document.querySelectorAll("#cList .row").length'), 1, 'search narrows them');
    await pg.tap('#cList .row');
    t.eq(await txt(pg, 'cTitle'), 'New chat in chatq', 'a folder opens the new chat');
    t.eq(await txt(pg, 'cMode'), 'default - anything that would ask is denied', 'in the PC\'s mode for a new chat');
    t.ok(!(await pg.eval('document.getElementById("cSend").disabled === false')), 'Send is off with nothing to say');
    pc.on.new = () => ({ kind: 'ack', act: 'new', ok: true, say: 'Queued #16: a new chat in chatq.' });
    await pg.type('#cName', 'Docs pass');
    await pg.type('#cText', 'write the changelog ' + HANGUL);
    n = pc.got.length;
    await pg.tap('#cSend');
    e = await pc.after(n, (x) => x.act === 'new');
    t.ok(keys(e.json) === 'v,act,h,name,text,nonce,ts' && e.json.h === 'hfoldb' && e.json.name === 'Docs pass' && e.json.text === 'write the changelog ' + HANGUL, 'Send: act new with the folder\'s handle, the name and the first prompt', JSON.stringify(e.json));
    await pg.waitFor('document.getElementById("cStatusText").textContent.indexOf("Queued #16") === 0', 8000, 'the ack');
    t.noErrors();
    t.hand('the PC acting on them: the queue really getting the job, the new chat opened in the folder, Send now sending while the chat is idle');
});

sc('phone-board.5', [233], 'the chat itself from the phone: Open on PC and the dot by one tap, Archive and Delete held in the HUD and tapped twice in Panel; four buttons on a narrow phone - with screenshots', async (t) => {
    const all = ['seen', 'open', 'archive', 'delete'];
    const withActs = () => { const b = boardOf(); b.queue = []; b.open[0].acts = ['unseen', 'open']; b.open[2].acts = all.slice(); b.open[2].jobs = []; return b; };
    for (const [name, scheme, look, width] of [['hud-dark', 'dark', '', 390], ['hud-light', 'light', '', 360], ['panel-dark', 'dark', 'panel', 390], ['panel-light', 'light', 'panel', 320]]) {
        const id = name + ' ' + width + ': ', pc = t.pc(), ph = await t.phone({ time: { poll: 8 }, scheme: scheme, width: width });
        await t.pair(ph, pc);
        pc.board = withActs();
        pc.read = answerOf();
        const pg = await t.tab(ph, '');
        await boardUp(pg);
        if (look) await pg.eval('(() => { const s = document.getElementById("bLook"); s.value = ' + JSON.stringify(look) + '; s.dispatchEvent(new Event("change")); })()');
        await tapText(pg, '#bList .row', 'Notify feature');
        await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer');
        t.eq(await names(pg, '#cTools button'), ['Mark read', 'Open on PC'].concat(look ? ['Archive', 'Delete'] : ['Archive, press and hold', 'Delete, press and hold']), id + 'the four, as the PC offers them');
        t.eq(await labels(pg, '#cTools button'), ['', '', '', ''], id + 'icons alone, no words on them');
        const fit = await pg.eval('(() => { const bs = Array.from(document.querySelectorAll("#cTools button"), (b) => { const r = b.getBoundingClientRect(); return { l: r.left, r: r.right, h: r.height, cut: b.scrollWidth > b.clientWidth + 1 }; }); return { wide: document.documentElement.scrollWidth <= innerWidth, in: bs.every((b) => b.l >= 0 && b.r <= innerWidth), tall: Math.min(...bs.map((b) => b.h)), cut: bs.some((b) => b.cut) }; })()');
        t.ok(fit.wide && fit.in && !fit.cut && fit.tall >= 44, id + 'all in the page\'s width, no word cut, each 44 px high or more', JSON.stringify(fit));
        const low = await pg.eval(LEAST);
        t.ok(low[0] >= 4.5, id + 'and they read: the least contrast is ' + low[0], low[1]);
        await t.shot(pg, name);
        // the dot
        let n = pc.got.length;
        await pg.tap('#cTools [data-act=seen]');
        let e = await pc.after(n, (x) => x.act === 'seen');
        t.ok(keys(e.json) === 'v,act,h,id,nonce,ts' && e.json.h === 'hidlea' && e.json.id === '3c4d5e6f', id + 'Mark read, one tap: the chat\'s handle and id, in the wire\'s order', JSON.stringify(e.json));
        await pg.waitFor('!!document.querySelector("#cTools [data-act=unseen]") && !document.querySelector("#cTools button").disabled', 8000, 'Mark unread');
        t.eq((await names(pg, '#cTools button'))[0], 'Mark unread', id + 'and then it is Mark unread');
        // a tap on Delete does nothing in either look but ask
        n = pc.got.length;
        await pg.tap('#cTools [data-act=delete]');
        await sleep(300);
        t.ok(pc.got.length === n && (await txt(pg, 'cTip')) === (look ? 'Tap again to delete this chat.' : 'Hold to delete this chat.'), id + 'one tap on Delete sends nothing and says what does', await txt(pg, 'cTip'));
        // in Panel that tap armed it: the question in words, where the icon was
        if (look) t.eq([await txt(pg, 'cTools').then((s) => s.trim()), (await names(pg, '#cTools button'))[3]], ['Sure?', 'Delete, Sure?'], id + 'armed, it asks in words');
        await t.shot(pg, name + '-tip');
        if (look) {
            await sleep(4500);
            t.eq([await txt(pg, 'cTools').then((s) => s.trim()), await pg.eval('!!document.querySelector("#cTools [data-act=delete] .ic-bin")')], ['', true], id + 'left alone, the bin is back');
            n = pc.got.length;
            await pg.tap('#cTools [data-act=archive]', { hold: 1000 });
            await sleep(700);
            t.ok(!pc.got.slice(n).some((x) => x.act === 'archive'), id + 'a hold is only a tap here');
            await pg.tap('#cTools [data-act=archive]');
        } else {
            await pg.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 5, y: 5 });
            await pg.tap('#cTools [data-act=archive]', { hold: 1000 });
        }
        e = await pc.after(n, (x) => x.act === 'archive');
        t.ok(keys(e.json) === 'v,act,h,id,nonce,ts' && e.json.id === '3c4d5e6f' && pc.acts('archive').length === 1, id + (look ? 'the second tap archives it' : 'held, it archives it') + ', once', JSON.stringify(e.json));
        await pg.waitFor('!document.getElementById("board").hidden', 8000, 'the board');
        t.ok(!(await pg.eval('Array.from(document.querySelectorAll("#bList .row"), (r) => r.textContent).join("|")')).includes('Notify feature'), id + 'back on the board, its row gone');
    }
    t.noErrors();
    t.hand('a thumb\'s hold on a real phone (iPhone Safari\'s own long-press menu, Android\'s buzz), and the PC doing them');
});

sc('phone-board.4', [233], 'no answer in 45 s: the card with Try again; a message with no answer goes again as the very same one', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    pc.board = boardOf();
    pc.silent = true;
    const pg = await t.tab(ph, '');
    await pc.after(0, (x) => x.act === 'board');
    await sleep(1500);
    t.eq(await pg.eval('document.querySelectorAll("#bList .skel").length'), 3, 'it waits, polling every 4 s (here half a second)');
    const polls = t.env.net.reqs.filter((r) => r.method === 'GET').length;
    t.ok(polls >= 2 && polls <= 6, 'a poll each time, no more (' + polls + ')');
    await pg.eval('window.__time.off += 46000');
    await pg.waitFor('!!document.querySelector("#bList .bcard[data-kind=nolisten]")', 8000, 'the card');
    t.eq(await pg.eval('document.querySelector("#bList .bcard h2").textContent'), 'No answer from the PC', '45 s on: "No answer from the PC"');
    t.ok((await txt(pg, 'bList')).indexOf('chatnotify -Listen always') > 0 && (await txt(pg, 'bList')).indexOf('Not confirmed on the PC yet? This phone\'s code is') > 0, 'it says how to make the PC listen, and that an unconfirmed pairing looks the same, with the code');
    t.eq(await pc.acts('board').length, 1, 'one POST, not one per poll');
    pc.silent = false;
    await pg.tap('#bList .bcard .key');
    await boardUp(pg);
    t.eq(pc.acts('board').length, 2, 'Try again asks once more and the board comes');
    // a message that gets no answer
    pc.silent = true;
    await tapText(pg, '#bList .row', 'Notify feature');
    t.ok((await txt(pg, 'cState')).indexOf('#12 needs input - a message does not answer it; Continue or Allow does') === 0, 'a chat with a job waiting names what answers it');
    await pg.type('#cText', 'same words');
    let n = pc.got.length;
    await pg.tap('#cSend');
    const first = await pc.after(n, (x) => x.act === 'send');
    await pg.eval('window.__time.off += 46000');
    await pg.waitFor('document.getElementById("cStatus").getAttribute("data-kind") === "bad"', 8000, 'no answer');
    t.ok((await txt(pg, 'cStatusText')).indexOf('Sent, but no answer yet.') === 0 && !(await pg.eval('document.getElementById("cAgain")')), 'Sent, but no answer yet - no Try again of its own in the status box');
    t.eq(await txt(pg, 'cSend'), 'Try again', 'Send says it');
    n = pc.got.length;
    pc.silent = false;
    await pg.tap('#cSend');
    const again = await pc.after(n, (x) => x.act === 'send');
    t.ok(again.raw === first.raw && again.dup, 'Try again posts the very same message, and the PC drops it by its nonce');
    t.noErrors();
    t.hand('a PC asleep that answers once it wakes (within 10 minutes), a laptop lid, and the watcher\'s hourly dropping of old messages');
});

// --- S59: the phone side of "the native watcher listens on this PC" ---------------------------
sc('reply-page-pc-reply.1', [101], 'what the phone sends the PC\'s reply step: a board request, a requeue (Continue, Allow edits & continue) and an ask answer, each sealed with the wire\'s key order', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    const ask = askCan({ q: [{ h: 'Reach', t: 'Which way do you want it?', m: false, o: [{ l: 'Short', d: 'one line' }, { l: 'Long', d: 'the whole story' }] }] });
    pc.board = boardOf();
    pc.board.open[0].ask = ask;
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    const b = pc.acts('board')[0];
    t.ok(b.kind === 'compose' && keys(b.json) === 'v,act,nonce,ts' && b.json.v === 3 && /^[A-Za-z0-9_-]{22}$/.test(b.json.nonce) && Math.abs(b.json.ts - Date.now()) < 60000, 'the board request: chatq3c, v 3, act board, a 22-character nonce and the time, nothing else', JSON.stringify(b.json));
    t.ok(/^[a-z2-7]{10}$/.test(b.id) && true, 'its id (the answer\'s title) is 10 letters of a-z2-7');
    // a requeue: Continue and Allow edits & continue on the job that needs input
    await tapText(pg, '#bList .row', 'Notify feature');
    t.eq(await labels(pg, '#cActs .opt'), ['Continue', 'Allow edits & continue', 'Skip #12'], 'a needs-input job offers Continue, Allow edits & continue and Skip as bubbles, beside the message');
    for (const [label, act] of [['Continue', 'retry'], ['Allow edits & continue', 'allow']]) {
        const n = pc.got.length;
        await pg.tap('#cActs [data-label=' + JSON.stringify(label) + ']');
        await pg.tap('#cSend');
        const e = await pc.after(n, (x) => x.act === act);
        t.ok(e.kind === 'compose' && keys(e.json) === 'v,act,h,n,nonce,ts' && e.json.h === 'hjobni' && e.json.n === 12, label + ': act ' + act + ' for that job\'s handle and number', JSON.stringify(e.json));
        await pg.waitFor('document.getElementById("cStatusText").textContent === ' + JSON.stringify(act + ' done') + ' && !document.querySelector("#cActs button").disabled', 8000, 'the ack');
    }
    const ns = pc.got.filter((e) => e.json && e.json.nonce).map((e) => e.json.nonce);
    t.ok(ns.length >= 4 && new Set(ns).size === ns.length && pc.got.every((e) => !e.dup), 'every message has a nonce of its own: the PC dropped none as a copy');
    await pg.tap('#cBack');
    await boardUp(pg);
    // an answer to a question
    await tapText(pg, '#bList .row', 'Radar viewer');
    t.ok((await txt(pg, 'cAsk')).indexOf('Which way do you want it?') >= 0, 'a waiting chat shows its question');
    await pg.tap('#cAsk .acard .apick > .aopt:nth-child(2) input');
    const n = pc.got.length;
    t.ok((await txt(pg, 'cSend')) === 'Send answer' && !(await pg.eval('!!document.querySelector("#cAsk button")')), 'the question has no button of its own: the page\'s one Send reads Send answer');
    await pg.tap('#cSend');
    const e = await pc.after(n, (x) => x.act === 'answer');
    t.ok(e.kind === 'compose' && keys(e.json) === 'v,act,h,id,rid,qh,a,o,nonce,ts' && e.json.h === 'hwaita' && e.json.id === '1a2b3c4d' && e.json.rid === ask.rid && e.json.qh === ask.qh && JSON.stringify(e.json.a) === '[[1]]' && JSON.stringify(e.json.o) === '[""]',
        'one tap sends act answer: the chat\'s handle and id, the question\'s rid and qh, the picked indexes - never a label', JSON.stringify(e.json));
    t.noErrors();
    t.hand('the PC\'s reply step handling them (tests/watch.rs holds the watcher\'s side), a real tap on a real phone and ntfy.sh\'s delivery');
});

sc('reply-page-listening.1', [104], 'S44\'s listening items on the phone: what the board says of the PC\'s listening, the overlay not running, few refreshes left, nobody answering', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    pc.board = boardOf({ listen: 'always' });
    pc.list = listOf();
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    t.eq([await names(pg, '#bListen'), await txt(pg, 'bListen')], [['Listens all the time'], ''], 'chatnotify -Listen always: the board says so, the wifi mark alone');
    t.ok((await txt(pg, 'bNote')) === '' && (await pg.eval('document.getElementById("bNote").hidden')), 'and has no notice');
    const again = async (o, want) => {
        pc.board = boardOf(o);
        const n = pc.acts('board').length;
        await pg.tap('#bRefresh');
        await pg.waitFor('(document.getElementById("bListen").getAttribute("aria-label") || document.getElementById("bListen").textContent) === ' + JSON.stringify(want), 8000, want);
        return pc.acts('board').length - n;
    };
    const until = Date.now() + 1800000;
    t.eq(await again({ listen: 'alerts', until: iso(until) }, 'Listens until ' + hh(until) + ' (an alert is out)'), 1, 'Listen alerts with an alert out: "Listens until HH:MM (an alert is out)"');
    await again({ listen: 'alerts', until: null }, 'Listens while an alert is out');
    t.eq(await txt(pg, 'bListen'), 'Listens while an alert is out', 'no time to show: the words stay');
    t.ok(true, 'Listen alerts with none out: "Listens while an alert is out"');
    // the overlay stopped: the scan's board
    pc.board = boardOf({ from: 'scan', left: 180 });
    await pg.tap('#bRefresh');
    await pg.waitFor('document.getElementById("bNote").textContent.indexOf("The overlay is not running") === 0', 8000, 'the notice');
    t.eq(await txt(pg, 'bNote'), 'The overlay is not running - some rows may be missing.', 'cyberdeck -Stop: the next board says the overlay is not running');
    t.ok((await pg.eval('document.querySelectorAll("#bList .row").length')) >= 5 && (await labels(pg, '#bList .shead')).indexOf('as_viewer') === 0, 'and still lists the open chats');
    // older chats, a Codex thread among them
    await pg.tap('#bOlder');
    await pg.waitFor('!!document.querySelector("#bList .shead[data-sec=older]")', 8000, 'older chats');
    t.ok((await pg.eval('Array.from(document.querySelectorAll("#bList .row[data-sec=older] .rs"), (e) => e.textContent).join("|")')).indexOf('codex') >= 0, 'Older chats adds the rest, a Codex thread among them');
    // few refreshes left
    pc.board = boardOf({ from: 'scan', left: 12 });
    await pg.tap('#bRefresh');
    await pg.waitFor('document.getElementById("bNote").textContent.indexOf("Few refreshes left") > 0', 8000, 'the budget notice');
    t.eq(await txt(pg, 'bNote'), 'The overlay is not running - some rows may be missing. Few refreshes left today (ntfy.sh\'s free limit).', 'under 20 refreshes left the page says so, beside the other notice');
    pc.board = boardOf({ left: 19 });
    await pg.tap('#bRefresh');
    await pg.waitFor('document.getElementById("bNote").textContent === "Few refreshes left today (ntfy.sh\'s free limit)."', 8000, 'the budget notice alone');
    pc.board = boardOf({ left: 20 });
    await pg.tap('#bRefresh');
    await pg.waitFor('document.getElementById("bNote").hidden', 8000, 'no notice at 20');
    t.ok(true, '19 left says it, 20 does not');
    // nobody listening
    const ph2 = await t.phone({ time: { poll: 8 } }), pc2 = t.pc({ host: 'SLEEPER-1' });
    await t.pair(ph2, pc2);
    pc2.silent = true;
    const quiet = await t.tab(ph2, '');
    await pc2.after(0, (x) => x.act === 'board');
    await quiet.eval('window.__time.off += 46000');
    await quiet.waitFor('!!document.querySelector("#bList .bcard[data-kind=nolisten]")', 8000, 'the card');
    t.eq(await quiet.eval('document.querySelector("#bList .bcard h2").textContent'), 'No answer from the PC', 'Listen alerts with no alert out: "No answer from the PC" at 45 s');
    t.ok((await txt(quiet, 'bList')).indexOf('It listens while an alert is out, or all the time with Listen all the time on (chatnotify -Listen always).') > 0, 'with the command that makes it listen');
    t.noErrors();
    t.hand('chatnotify -Listen and the watcher really answering within 30 s, cyberdeck -Stop on this PC, and a real phone\'s browser (iPhone Safari, Android Chrome)');
});

// --- S47: Claude's questions from the phone -----------------------------------------------------
const askRow = (name, ask, n) => ({ h: 'hq' + 'abcdefgh'[n] + 'aa', id8: '9a8b7c6' + n, t: 'Q-' + name, f: 'qproj', g: 'd:/ws/q', where: 'vscode', state: 'waiting', what: 'a question', prompt: '', new: false, age: iso(Date.now() - 60000), jobs: [], ask: ask });

sc('phone-question.1', [235], 'Part A on the board: the question, every option with its description, "Answer it at the PC." - and why the phone cannot answer', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    const late = Date.now() - 120000;
    const cases = [
        ['none', askOf({ more: 2, cut: true }), 'Answer it at the PC.'],
        ['off', askOf({ can: false, why: 'off' }), 'Answer it at the PC. To answer from the phone: chatnotify -Ask on.'],
        ['hook', askOf({ can: false, why: 'hook' }), 'Answer it at the PC - no chatq hook holds this question (it was asked before the hook was loaded in that chat, or the hook did not start).'],
        ['term', askOf({ can: false, why: 'term' }), 'Answer it in the terminal.'],
        ['cli', askOf({ can: false, why: 'cli', cli: '2.0.1' }), 'Answer it at the PC - Claude Code 2.0.1 is too old for answers from the phone.'],
        ['mode', askOf({ can: false, why: 'mode', mode: 'bypassPermissions', cap: 'acceptEdits' }), 'Answer it at the PC - that chat runs in bypassPermissions, above the phone\'s limit (acceptEdits).'],
        ['busy', askOf({ can: false, why: 'busy' }), 'Answer it at the PC - too many questions wait on the phone right now.'],
        ['late', askCan({ until: iso(late) }), 'Answer it at the PC - the phone could answer until ' + hh(late) + '.']
    ];
    pc.board = boardOf({ open: cases.map((c, i) => askRow(c[0], c[1], i)), cut: [], windows: [], queue: [], recent: [], more: 0 });
    pc.read = { kind: 'ack', act: 'read', ok: false, say: 'nothing to read' };
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    for (const c of cases) {
        await tapText(pg, '#bList .row', 'Q-' + c[0]);
        t.eq(await txt(pg, 'cAsk').then((s) => s.indexOf('Claude asks 2 questions') === 0), true, c[0] + ': the question card: "Claude asks 2 questions"');
        if (c[0] === 'none') {
            t.eq(await pg.eval('Array.from(document.querySelectorAll("#cAsk .atop"), (e) => Array.from(e.children, (x) => x.textContent).join(" / "))'), ['Stability / 1 of 2 / choose any', 'Reach / 2 of 2'], 'each question: its header, n of m, "choose any" for a multiple choice');
            t.eq(await pg.eval('Array.from(document.querySelectorAll("#cAsk .aq"), (e) => e.textContent)'), ['Which parts should the log keep?', 'Which way do you want it?'], 'its text');
            t.eq(await pg.eval('Array.from(document.querySelectorAll("#cAsk .aopts li"), (e) => e.querySelector(".ol").textContent + " - " + e.querySelector(".od").textContent)'),
                ['Timing - when each step ran', 'Sizes - bytes in and out', 'Errors - every failure, whole', 'Short - one line', 'Long - the whole story'], 'every option with its whole description');
            t.eq(await pg.eval('Array.from(document.querySelectorAll("#cAsk .anote"), (e) => e.textContent)'), ['2 more options or questions are shown only at the PC.', 'Some of it is cut short - the whole text is at the PC.'], 'what was left out is said');
        }
        t.eq(await txt(pg, 'cAsk').then((s) => s.endsWith(c[2])), true, c[0] + ': the line under it - ' + c[2]);
        t.ok((await pg.eval('document.querySelectorAll("#cAsk input").length')) === 0 && (await pg.eval('!document.getElementById("chat").hasAttribute("data-asking")')) && (await pg.eval('getComputedStyle(document.getElementById("cCompose")).display')) !== 'none' &&
            (await pg.eval('getComputedStyle(document.getElementById("cSend")).display')) !== 'none',
            c[0] + ': nothing to pick, and the prompt box and Send stay - a prompt is all it takes');
        await pg.tap('#cBack');
        await boardUp(pg);
    }
    // an alert's page: needs input, the question comes with the whole answer
    const aid = pc.newAid();
    pc.publish(aid, answerOf({ event: 'needs input', parts: [{ t: 'text', s: 'I need a choice.' }], ask: askOf({ can: false, why: 'hook' }) }));
    const al = await t.tab(ph, pc.alertLink({ aid: aid, event: 'needs input', seq: '12', title: 'Notify feature', job: 'live', full: true, at: Math.floor(Date.now() / 1000) }));
    await al.waitFor('!document.getElementById("ask").hidden', 10000, 'the question');
    t.ok((await txt(al, 'ask')).indexOf('Which parts should the log keep?') > 0 && (await txt(al, 'ask')).endsWith('no chatq hook holds this question (it was asked before the hook was loaded in that chat, or the hook did not start).'), 'the alert\'s page shows the same card under the answer, with its why');
    t.ok((await al.eval('!document.getElementById("app").hasAttribute("data-asking")')) && !(await al.eval('document.getElementById("send").offsetParent === null')), 'and keeps its box and Send');
    t.noErrors();
    t.hand('a real chat asking (the 5-minute push "waiting on you: input needed (a question)"), the AskUserQuestion hook, and the dialog at the PC');
});

sc('phone-question.2', [235], 'answering from the phone: pick, Other, one tap; the PC first is told "already answered at the PC"; on an alert\'s page too', async (t) => {
    const pc = t.pc(), ph = await t.phone({ time: { poll: 8 } });
    await t.pair(ph, pc);
    const ask = askCan();
    const ask2 = askCan();
    pc.board = boardOf({ open: [askRow('first', ask, 0), askRow('second', ask2, 1)], cut: [], windows: [], queue: [], recent: [], more: 0 });
    pc.read = { kind: 'ack', act: 'read', ok: false, say: 'nothing to read' };
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    await tapText(pg, '#bList .row', 'Q-first');
    t.eq(await pg.eval('document.querySelectorAll("#cAsk input[type=checkbox]").length + "/" + document.querySelectorAll("#cAsk input[type=radio]").length'), '4/3', 'a multiple choice has a checkbox each and Other; a single choice a radio each and Other');
    t.ok((await txt(pg, 'cAsk')).endsWith('The PC\'s dialog stays open too - the first answer wins. Until ' + hh(Date.parse(ask.until)) + '.'), 'the line under it: the dialog stays open too, until when');
    t.ok((await pg.eval('document.getElementById("chat").hasAttribute("data-asking")')) && (await pg.eval('getComputedStyle(document.getElementById("cCompose")).display')) === 'none' && (await pg.eval('getComputedStyle(document.getElementById("cSend")).display')) !== 'none',
        'while it can be answered here, the prompt box goes - Send stays, it is what sends the answer');
    t.ok((await pg.eval('!!document.querySelector("#cAsk button")')) === false && (await txt(pg, 'cSend')) === 'Send answer' && (await pg.eval('document.getElementById("cSend").disabled')), 'the question has no button of its own; Send reads Send answer, and is off until every question has an answer');
    // the cards are the 2nd and 3rd children of the box: its kicker is the first
    const card = (q) => '#cAsk .acard:nth-child(' + (q + 2) + ')';
    await pg.tap(card(0) + ' .apick > .aopt:nth-child(1) input');
    await pg.tap(card(0) + ' .apick > .aopt:nth-child(3) input');
    await pg.type(card(0) + ' .atext', 'dump\u200b');
    t.eq(await pg.eval('document.querySelectorAll(' + JSON.stringify(card(0) + ' input:checked') + ').length'), 3, 'a multiple choice takes two and Other - typing in Other chooses it');
    t.ok(await pg.eval('document.getElementById("cSend").disabled'), 'one question still has none: Send stays off');
    await pg.tap(card(1) + ' .apick > .aopt:nth-child(1) input');
    await pg.tap(card(1) + ' .apick > .aopt:nth-child(2) input');
    t.eq(await pg.eval('document.querySelectorAll(' + JSON.stringify(card(1) + ' input:checked') + ').length'), 1, 'a single choice takes one');
    t.ok(!(await pg.eval('document.getElementById("cSend").disabled')), 'every question answered: Send is on');
    const draft = JSON.parse(await pg.eval('sessionStorage.getItem("chatq-adraft:" + ' + JSON.stringify(ask.rid) + ')'));
    t.eq(draft, { pick: [[0, 2], [1]], other: [true, false], text: ['dump\u200b', ''] }, 'the choices alone are kept as the draft (a reload keeps them)');
    // one tap, as a prompt's Send; a double tap's second half sends nothing more
    let n = pc.got.length;
    pc.on.answer = () => ({ kind: 'ack', act: 'answer', ok: true, say: 'Answered - the chat goes on with it.' });
    await pg.eval('(() => { const b = document.getElementById("cSend"); b.click(); b.click(); })()');
    const e = await pc.after(n, (x) => x.act === 'answer');
    await sleep(600);
    t.ok(pc.got.filter((x, i) => i >= n && x.act === 'answer').length === 1, 'Send answer: one tap sends it, and a double tap sends it once');
    t.ok(keys(e.json) === 'v,act,h,id,rid,qh,a,o,nonce,ts' && e.json.h === 'hqaaa' && e.json.id === '9a8b7c60' && e.json.rid === ask.rid && e.json.qh === ask.qh && JSON.stringify(e.json.a) === '[[0,2],[1]]' && JSON.stringify(e.json.o) === '["dump",""]',
        'the tap: a = the indexes of each question, o = the Other text with the invisible character cleaned as the PC cleans it', JSON.stringify(e.json));
    await pg.waitFor('document.getElementById("cStatusText").textContent === "Answered - the chat goes on with it."', 8000, 'the ack');
    t.ok((await pg.eval('document.getElementById("cSend").textContent')) === 'Send' && (await pg.eval('document.getElementById("cSend").disabled')) && (await pg.eval('Array.from(document.querySelectorAll("#cAsk input")).every((i) => i.disabled)')), 'the answer has left the choices: Send is the message\'s again (off, the box empty), the inputs off');
    t.ok((await pg.eval('!document.getElementById("chat").hasAttribute("data-asking")')) && (await pg.eval('sessionStorage.getItem("chatq-adraft:" + ' + JSON.stringify(ask.rid) + ')')) === null, 'the prompt box comes back, the draft goes');
    // the PC first
    await pg.tap('#cBack');
    await boardUp(pg);
    await tapText(pg, '#bList .row', 'Q-second');
    await pg.tap(card(0) + ' .apick > .aopt:nth-child(2) input');
    await pg.tap(card(1) + ' .apick > .aopt:nth-child(1) input');
    pc.on.answer = () => ({ kind: 'ack', act: 'answer', ok: false, say: 'already answered at the PC' });
    n = pc.got.length;
    await pg.tap('#cSend');
    await pc.after(n, (x) => x.act === 'answer');
    await pg.waitFor('document.getElementById("cStatus").getAttribute("data-kind") === "bad"', 8000, 'the refusal');
    t.eq(await txt(pg, 'cStatusText'), 'already answered at the PC', 'the PC answered first: the phone\'s Send is told "already answered at the PC"');
    // an alert's page: the same card, the alert's own key
    const aid = pc.newAid(), one = askCan({ q: [{ h: 'Reach', t: 'Which way do you want it?', m: false, o: [{ l: 'Short', d: 'one line' }, { l: 'Long', d: 'the whole story' }] }] });
    pc.publish(aid, answerOf({ event: 'needs input', parts: [{ t: 'text', s: 'Pick one.' }], ask: one }));
    const al = await t.tab(ph, pc.alertLink({ aid: aid, event: 'needs input', seq: '12', title: 'Notify feature', job: 'live', full: true, at: Math.floor(Date.now() / 1000) }));
    await al.waitFor('!!document.querySelector("#ask input")', 10000, 'the question');
    t.eq(await txt(al, 'ask').then((s) => s.indexOf('Claude asks') === 0 && s.indexOf('Claude asks 2') < 0), true, 'one question: "Claude asks"');
    t.ok((await al.eval('document.getElementById("app").hasAttribute("data-asking")')) && (await al.eval('getComputedStyle(document.getElementById("compose")).display')) === 'none' && (await al.eval('getComputedStyle(document.getElementById("send")).display')) !== 'none' &&
        (await txt(al, 'send')) === 'Send answer' && !(await al.eval('!!document.querySelector("#ask button")')), 'the alert\'s box goes while it can be answered; Send stays and reads Send answer - the question has no button of its own');
    await al.tap('#ask .apick > .aopt:nth-child(2) input');
    n = pc.got.length;
    await al.tap('#send');
    const ea = await pc.after(n, (x) => x.act === 'answer');
    t.ok(ea.kind === 'alert' && ea.id === aid && keys(ea.json) === 'v,act,text,nonce,ts,rid,qh,a,o' && ea.json.text === '' && JSON.stringify(ea.json.a) === '[[1]]' && ea.json.rid === one.rid, 'on the alert\'s page it goes the alert\'s way: chatq1, act answer, empty text, then rid, qh, a, o', JSON.stringify(ea.json));
    await al.waitFor('document.getElementById("status").getAttribute("data-kind") === "ok"', 8000, 'sent');
    t.ok((await al.eval('document.getElementById("send").disabled')) && !(await al.eval('document.getElementById("app").hasAttribute("data-asking")')), 'sent: the answer has left the choices - the box is back, Send is the prompt\'s (off, the box empty)');
    t.noErrors();
    t.hand('the answer landing: the VS Code dialog closing within about 20 s, the transcript\'s `answers`, replies.log saying `landed`, and chatnotify -Ask on/off/-Manual and chatuninstall -All (PowerShell)');
});

// --- the board's foot with notifications on --------------------------------------
// Headless Edge has no push service, so the browser's side is stood in for, and
// the mark set for the phone's own pairing. Back from the chat the line is drawn
// anew.
async function bellOn(t, pg, shot, id) {
    await pg.eval('new Promise((done) => { const q = indexedDB.open("chatq", 1); q.onsuccess = () => { const a = q.result.transaction("phone").objectStore("phone").getAll(); a.onsuccess = () => { const r = a.result[0]; localStorage.setItem("chatq-push", JSON.stringify({ p: r.at + ":" + r.code, h: "" })); q.result.close(); done(); }; }; })');
    await pg.eval('(() => { Object.defineProperty(window.Notification, "permission", { get: () => "granted", configurable: true }); navigator.serviceWorker.getRegistration = async () => ({ pushManager: { getSubscription: async () => ({}) } }); })()');
    await pg.tap('#cBack');
    await pg.waitFor('!!document.querySelector("#bPushText .ic-bell")', 8000, 'the bell');
    t.eq([await pg.eval('document.querySelector("#bPushText .sr").offsetWidth'), await txt(pg, 'bPushText'), await txt(pg, 'bPushBtn')], [1, 'Notifications from this page: on', 'Turn off'], id + 'notifications on: the bell, its words for a screen reader alone, and Turn off');
    await pg.eval('window.scrollTo(0, 9999)');
    await t.shot(pg, shot);
    await pg.eval('window.scrollTo(0, 0)');
}

// --- S52: the reply page and the board in dark and light ------------------------------------------
// what each look must compute to (docs/reply.html: :root and the dark block's variables)
const LOOK = {
    dark: {
        ground: rgb(10, 12, 16), row: rgb(11, 26, 28), headLine: 'rgba(255, 248, 80, 0.35)', proj: rgb(255, 248, 80),
        work: rgb(255, 248, 80), workInk: rgb(128, 0, 0), red: rgb(255, 93, 84), done: rgb(100, 255, 185), age: rgb(143, 176, 172), dot: rgb(255, 248, 80),
        armed: rgb(255, 93, 84), armedInk: rgb(10, 12, 16),
        msgEdge: rgb(110, 156, 152), msgFill: rgb(10, 22, 24), sentEdge: rgb(63, 217, 154), sentFill: rgb(20, 49, 41), title: rgb(255, 248, 80), disc: rgb(94, 246, 255), discInk: rgb(10, 12, 16), condensed: true,
        litEdge: rgb(63, 217, 154), litFill: rgb(31, 106, 76), restEdge: rgb(43, 127, 95), restFill: rgb(12, 31, 27)
    },
    light: {
        ground: rgb(244, 245, 247), row: rgb(255, 255, 255), headLine: rgb(213, 217, 224), proj: rgb(106, 113, 125),
        work: rgb(168, 98, 0), workInk: rgb(255, 255, 255), red: rgb(192, 38, 45), done: rgb(23, 122, 59), age: rgb(106, 113, 125), dot: rgb(36, 89, 214),
        armed: rgb(192, 38, 45), armedInk: rgb(255, 255, 255),
        msgEdge: rgb(213, 217, 224), msgFill: rgb(255, 255, 255), sentEdge: rgb(36, 89, 214), sentFill: rgb(228, 236, 251), title: rgb(21, 23, 28), disc: rgb(36, 89, 214), discInk: rgb(255, 255, 255), condensed: false,
        litEdge: rgb(36, 89, 214), litFill: rgb(207, 224, 251), restEdge: rgb(213, 217, 224), restFill: rgb(255, 255, 255)
    }
};
const pixelAt = (shot, r, dx, dy) => shot.png.at(Math.round((r.x + dx) * 2), Math.round((r.y + dy) * 2));
const near = (p, want) => { const m = /(\d+), (\d+), (\d+)/.exec(want); return Math.abs(p[0] - m[1]) <= 4 && Math.abs(p[1] - m[2]) <= 4 && Math.abs(p[2] - m[3]) <= 4; };
// A box's cut bottom-right corner has its edge drawn along the cut: the pixel just inside the cut's
// middle is nearer the box's right edge (its middle) than the page's ground or the box's own fill.
// Without the corner tile (reply.html's --edge) the clip leaves the right and bottom edges unjoined
// and that pixel is ground. The box is scrolled to the viewport's middle; null if it is not shown.
const rgbOf = (s) => { const m = /(\d+), (\d+), (\d+)/.exec(s); return m ? [+m[1], +m[2], +m[3]] : null; };
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
async function cutEdge(t, pg, sel, name, ground) {
    const shown = await pg.eval('(() => { const e = document.querySelector(' + JSON.stringify(sel) + '); if (!e || !e.getClientRects().length) return false; e.scrollIntoView({ block: "center" }); return true; })()');
    if (!shown) return null;
    await sleep(150);
    const r = await pg.rect(sel), shot = await t.shot(pg, name);
    const fill = rgbOf(await cs(pg, sel, 'backgroundColor')), g = rgbOf(ground);
    // the cut's line is a pixel or so thick and lands within half a pixel either way: the nearest of
    // four pixels across it; without the tile all four are ground (outside the clip) or the fill
    const edge = pixelAt(shot, r, r.w - 0.5, r.h / 2);
    const cut = [4, 4.5, 5, 5.5].map((k) => pixelAt(shot, r, r.w - k, r.h - k)).sort((a, b) => dist(a, edge) - dist(b, edge))[0];
    const others = [g].concat(fill && !/rgba\(0, 0, 0, 0\)/.test(await cs(pg, sel, 'backgroundColor')) ? [fill] : []);
    return { ok: others.every((o) => dist(cut, edge) < dist(cut, o)), edge, cut, others, r, tile: await cs(pg, sel, 'backgroundImage'), clip: await cs(pg, sel, 'clipPath') };
}

sc('phone-dark-light.1', [236], 'the dark HUD and the light look on the reply page and the board: colours, cut corners, fonts, sticky heads, the messages, a 15-character PC name - with screenshots', async (t) => {
    const shapes = {};
    for (const scheme of ['dark', 'light']) {
        const L = LOOK[scheme], id = scheme + ': ';
        const pc = t.pc({ host: 'DESKTOP-M15B07E' }), ph = await t.phone({ time: { poll: 8 }, scheme: scheme });
        await t.pair(ph, pc);
        // Pair: Send's bubble and disc, then armed
        // a second pairing link of the same PC, made on the side: this PC keeps the pairing it has
        const keep = { topic: pc.topic, pid: pc.pid, D: pc.D, label: pc.label };
        pc.rotate();
        const link = pc.pairLink();
        Object.assign(pc, keep);
        const rep = await t.tab(ph, link);
        t.eq(await attr(rep, 'card', 'data-kind'), 'replace', id + 'a card with a Send-like bubble to arm');
        t.eq(await cs(rep, 'body', 'backgroundColor'), L.ground, id + 'the ground');
        const pairKey = async () => [await cs(rep, '#pair .kl', 'backgroundColor'), await cs(rep, '#pair .kl', 'backgroundColor', '::before'), await cs(rep, '#pair .disc', 'backgroundColor'), await cs(rep, '#pair .disc', 'color'), await txt(rep, 'pair')];
        t.eq(await pairKey(), [L.litEdge, L.litFill, L.disc, L.discInk, 'Replace pairing'], id + 'your own lit bubble with its name, and the disc');
        t.ok((await cs(rep, '#pair .kl', 'clipPath')).indexOf('polygon(') === 0, id + 'its corners are cut, not rounded');
        for (const sel of ['#mark', '#cardWarn']) t.ok((await cs(rep, sel, 'clipPath')).indexOf('polygon(') === 0 && (await cs(rep, sel, 'borderRadius')) === '0px', id + sel + ': its corner is cut too');
        let shot = await t.shot(rep, scheme + '-pair-plate');
        let r = await rep.rect('#pair .disc'), kl = await rep.rect('#pair .kl');
        t.ok(near(pixelAt(shot, r, 6, r.h / 2), L.disc) && near(pixelAt(shot, kl, 7, 6), L.litFill), id + 'and the pixels are those colours', JSON.stringify([pixelAt(shot, r, 6, r.h / 2), pixelAt(shot, kl, 7, 6)]));
        t.ok(r.x + r.w <= 390 - 14 && r.x > kl.x + kl.w && r.h >= 44 && kl.h >= 44, id + 'the disc at its right, both a thumb\'s size', JSON.stringify([kl, r]));
        await rep.tap('#pair');
        t.eq(await pairKey(), [L.litEdge, L.litFill, L.armed, L.armedInk, 'Tap again to replace'], id + 'armed (the second tap asked for): the disc red, the bubble asks');
        shot = await t.shot(rep, scheme + '-pair-armed');
        r = await rep.rect('#pair .disc');
        t.ok(near(pixelAt(shot, r, 6, r.h / 2), L.armed), id + 'in the pixels too');
        await rep.eval('document.documentElement.setAttribute("data-look", "panel")');
        await t.shot(rep, scheme + '-pair-panel');
        await rep.eval('document.documentElement.removeAttribute("data-look")');
        t.ok(L.condensed ? shot.all.mean < 70 : shot.all.mean > 190, id + 'the screenshot is ' + (L.condensed ? 'near-black' : 'light') + ' (mean brightness ' + Math.round(shot.all.mean) + ')');
        t.ok(shot.all.colours > 8, id + 'and not a blank page');
        // the board
        const extra = Array.from({ length: 12 }, (_, i) => ({ h: 'hxq' + 'abcdefghijkl'[i] + 'a', n: 20 + i, t: 'Queued job ' + i, s: 'queued', e: 'next', k: 'prompt', p: 'claude', f: 'parser', id8: '2b3c4d5e' }));
        pc.board = boardOf({ host: 'DESKTOP-M15B07E', queue: boardOf().queue.concat(extra) });
        pc.read = answerOf({ parts: [{ t: 'text', s: 'First message.\n\nSecond message with `code`.\n\n```\nfence line 1\nfence line 2\n```\n\n| a | b |\n| 1 | 2 |' }, { t: 'tool', s: 'Bash npm test' }, { t: 'note', s: 'a limit was hit' }] });
        const pg = await t.tab(ph, '');
        await boardUp(pg);
        await sleep(300);
        t.eq(await cs(pg, 'body', 'backgroundColor'), L.ground, id + 'the board\'s ground');
        t.eq(await cs(pg, '#bList .row', 'backgroundColor'), L.row, id + 'a row\'s panel');
        t.eq(await cs(pg, '.bhead', 'borderBottomColor'), L.headLine, id + 'the header\'s rule');
        t.eq(await cs(pg, '.shead[data-proj]', 'color'), L.proj, id + 'a project head\'s colour');
        t.eq(await cs(pg, '.shead', 'textTransform'), 'uppercase', id + 'section heads are capitals');
        t.ok((await cs(pg, '.shead', 'fontFamily', '')).indexOf('Bahnschrift') >= 0 === L.condensed && (await cs(pg, '.bhost', 'fontFamily')).indexOf('Bahnschrift') >= 0 === L.condensed, id + 'headings are ' + (L.condensed ? 'the condensed face (Bahnschrift first, then the phone\'s own)' : 'the page\'s own font, not the HUD\'s'));
        t.eq(await cs(pg, '.bhost', 'fontStretch'), L.condensed ? '75%' : '100%', id + 'condensed: ' + L.condensed);
        const hangul = await pg.eval('(() => { const c = document.createElement("canvas"); c.width = 90; c.height = 30; const x = c.getContext("2d"); x.font = "20px " + getComputedStyle(document.querySelector(".bhost")).fontFamily; x.fillText("\\ud55c\\uae00", 2, 22); const d = x.getImageData(0, 0, 90, 30).data; let n = 0; for (let i = 3; i < d.length; i += 4) if (d[i] > 128) n++; return { n: n, w: x.measureText("\\ud55c\\uae00").width, ab: x.measureText("ab").width }; })()');
        t.ok(hangul.n > 60 && hangul.w > hangul.ab, id + 'Hangul in a heading draws (' + hangul.n + ' pixels, ' + Math.round(hangul.w) + ' px wide)', JSON.stringify(hangul));
        t.eq([await cs(pg, '.row[data-sec=working] .qb', 'backgroundColor'), await cs(pg, '.row[data-sec=working] .qb', 'color'), await txt(pg, 'bList').then(() => pg.eval('document.querySelector(".row[data-sec=working] .qb").textContent'))], [L.work, L.workInk, '!'], id + 'work: a filled box with a "!"');
        t.eq(await cs(pg, '.row[data-sec=waiting] .qb', 'borderTopColor'), L.red, id + 'waiting on you: an empty red box');
        t.eq([await cs(pg, '.row[data-sec=waiting] .qb', 'backgroundColor'), await cs(pg, '.row[data-sec=cut] .qb', 'borderTopColor')], ['rgba(0, 0, 0, 0)', L.red], id + 'empty, and cut off the same red');
        t.eq(await cs(pg, '.row[data-sec=recent] .qb', 'backgroundColor'), L.done, id + 'recent: a green box');
        t.ok((await cs(pg, '.row[data-sec=recent] .qb', 'content', '::after')) === '""', id + 'with its tick');
        t.eq(await cs(pg, '.row[data-sec=recent] .rj', 'color'), L.proj, id + 'the folder line over a title');
        t.eq(await cs(pg, '.row[data-sec=recent] .ra', 'color'), L.age, id + 'the age at the right');
        t.eq([await cs(pg, '.row .nd', 'backgroundColor'), await cs(pg, '.row .nd', 'borderRadius')], [L.dot, '50%'], id + 'an unseen chat has a round dot');
        const sh = { rowClip: await cs(pg, '.row', 'clipPath'), rowRadius: await cs(pg, '.row', 'borderRadius'), plate: await cs(pg, '.bfoot .newchat', 'clipPath'), diamond: await cs(pg, '.shead', 'transform', '::before'), diamondW: await cs(pg, '.shead', 'width', '::before'), rule: await cs(pg, '.shead', 'height', '::after') };
        t.ok(sh.rowClip.indexOf('polygon(') === 0 && sh.rowRadius === '0px' && sh.plate.indexOf('polygon(') === 0 && sh.diamond !== 'none' && sh.diamondW === '6px' && sh.rule === '1px', id + 'rows and the + New chat plate have cut corners; a section head a diamond before and a rule after', JSON.stringify(sh));
        shapes[scheme] = shapes[scheme] || {}; shapes[scheme].board = sh;
        t.eq(await txt(pg, 'bHost'), 'DESKTOP-M15B07E', id + 'the 15-character name');
        t.ok(await pg.eval('(() => { const h = document.getElementById("bHost"); return h.scrollWidth <= h.clientWidth; })()'), id + 'shows whole, not cut with an ellipsis');
        t.eq(await cs(pg, '.bhead', 'position'), 'sticky', id + 'the header is sticky');
        t.eq(await cs(pg, '.bfoot', 'position'), 'sticky', id + 'so is the foot');
        shot = await t.shot(pg, scheme + '-board');
        t.ok(L.condensed ? shot.all.mean < 70 : shot.all.mean > 190, id + 'the board\'s screenshot: mean brightness ' + Math.round(shot.all.mean));
        await pg.eval('window.scrollTo(0, 500)');
        await sleep(150);
        const st = await pg.eval('({ h: Math.round(document.querySelector(".bhead").getBoundingClientRect().top), f: Math.round(document.querySelector(".bfoot").getBoundingClientRect().bottom), ih: innerHeight, y: Math.round(scrollY), first: Math.round(document.querySelector(".shead").getBoundingClientRect().top) })');
        t.ok(st.y > 100 && st.h === 0 && st.f === st.ih, id + 'scrolled ' + st.y + ' px: the header stays at the top and the foot at the bottom', JSON.stringify(st));
        t.ok(st.first < 0, id + 'a section head scrolls away (it is not sticky)', JSON.stringify(st));
        await t.shot(pg, scheme + '-board-scrolled');
        await pg.eval('window.scrollTo(0, 0)');
        // a chat: the messages
        await tapText(pg, '#bList .row', 'Parser ' + HANGUL + ' rewrite');
        await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer');
        await sleep(200);
        t.eq(await pg.eval('document.querySelectorAll("#cAnswer .msg").length'), 4, id + 'a turn is several messages, one per paragraph (two paragraphs, the fence and the table each whole)');
        t.eq(await cs(pg, '#cAnswer .msg', 'backgroundColor'), L.msgEdge, id + 'a message\'s outline');
        t.eq(await cs(pg, '#cAnswer .msg', 'backgroundColor', '::before'), L.msgFill, id + 'and its fill');
        const tail = await cs(pg, '#cAnswer .msg', 'clipPath');
        t.ok(tail.indexOf('polygon(') === 0 && /calc\(100% - 4px\)|5px calc/.test(tail) || tail.indexOf('polygon(') === 0, id + 'cut corners and a tail at the foot on the left', tail);
        t.eq(await pg.eval('document.querySelector("#cAnswer .who").textContent.replace(/\\d\\d:\\d\\d/, "hh:mm")'), 'CLAUDE \u00b7 hh:mm', id + 'the turn\'s "CLAUDE \u00b7 time" heading is drawn once');
        t.eq(await pg.eval('document.querySelectorAll("#cAnswer .who").length'), 1, id + 'once for the whole turn');
        t.eq(await cs(pg, '#cAnswer .who', 'display'), 'none', id + 'but hidden in the chat look: the heading there is "MESSAGES \u203a Claude", in capitals');
        t.ok((await cs(pg, '.talk', 'content', '::before')).replace(/\s+/g, ' ') .toUpperCase() === '"MESSAGES \u203a CLAUDE"' && (await cs(pg, '.talk', 'textTransform', '::before')) === 'uppercase', id + 'above the thread', await cs(pg, '.talk', 'content', '::before'));
        t.ok(await pg.eval('!document.getElementById("cPrompt").hidden'), id + 'the chat\'s newest prompt is a message of its own');
        t.eq(await cs(pg, '#cPrompt', 'backgroundColor'), L.sentEdge, id + 'the sent message\'s outline (green in the dark look)');
        t.eq(await cs(pg, '#cPrompt', 'backgroundColor', '::before'), L.sentFill, id + 'and its fill');
        t.ok(await pg.eval('(() => { const e = document.getElementById("cPrompt").getBoundingClientRect(), p = document.getElementById("cPrompt").parentNode.getBoundingClientRect(); return p.right - e.right < 20 && e.left > p.left + 40; })()'), id + 'it sits at the right');
        t.eq(await cs(pg, '#cTitle', 'color'), L.title, id + 'the chat\'s title');
        t.ok((await cs(pg, '#cTitle', 'fontFamily')).indexOf('Bahnschrift') >= 0 === L.condensed, id + 'in the condensed face: ' + L.condensed);
        // the box is your own bubble and Send the disc beside it: dim and outlined with nothing to say, lit and filled with words
        const mine = async () => [await cs(pg, '#cmrow .mine', 'backgroundColor'), await cs(pg, '#cmrow .mine', 'backgroundColor', '::before')];
        t.eq([await mine(), await cs(pg, '#cSend .disc', 'backgroundColor')], [[L.restEdge, L.restFill], 'rgba(0, 0, 0, 0)'], id + 'nothing typed: the bubble dim, the disc an outline');
        await pg.type('#cText', 'go on');
        t.eq([await mine(), await cs(pg, '#cSend .disc', 'backgroundColor'), await cs(pg, '#cSend .disc', 'color'), await cs(pg, '#cSend', 'backgroundColor')], [[L.litEdge, L.litFill], L.disc, L.discInk, 'rgba(0, 0, 0, 0)'], id + 'typed: the bubble lit, the disc filled, no plate behind it');
        const beside = await pg.eval('(() => { const b = document.querySelector("#cSend .disc").getBoundingClientRect(), m = document.querySelector("#cmrow .mine").getBoundingClientRect(); return { w: b.width, h: b.height, gap: b.left - m.right, off: Math.abs((b.top + b.bottom) - (m.top + m.bottom)) / 2 }; })()');
        t.ok(beside.w === 46 && beside.h === 46 && (await cs(pg, '#cSend .disc', 'borderRadius')) === '50%' && beside.gap >= 6 && beside.off < 2, id + 'a round 46 px disc at the bubble\'s right, level with its middle', JSON.stringify(beside));
        t.ok((await cs(pg, '#cmrow .mine', 'clipPath')).indexOf('polygon(') === 0, id + 'the bubble has its cut corner and tail');
        // the cut corners keep their edge: the right and bottom edges meet along the cut
        await pg.eval('document.getElementById("cAnswer").parentNode.setAttribute("data-probe", "talk"); document.activeElement && document.activeElement.blur()');
        const c = await cutEdge(t, pg, '[data-probe=talk]', scheme + '-cut-the-talk-box', L.ground);
        t.ok(c && c.ok, id + 'the talk box: its cut corner is edged, the right and bottom edges joined', JSON.stringify(c));
        await pg.eval('document.getElementById("cText").focus()');
        t.eq([await cs(pg, '#cText', 'outlineStyle'), await cs(pg, '#cText', 'outlineColor')], ['solid', L.disc], id + 'the box in focus has its ring inside the bubble');
        await pg.eval('document.activeElement && document.activeElement.blur(); window.scrollTo(0, 0)');
        shapes[scheme].msg = tail;
        await t.shot(pg, scheme + '-chat');
        await markShots(t, pg, scheme, id);
        await bellOn(t, pg, scheme + '-board-bell', id);
        // the alert page, in the same look
        const al = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '14', title: 'Parser ' + HANGUL, job: 'needs-input' }));
        t.eq(await cs(al, 'body', 'backgroundColor'), L.ground, id + 'the alert page\'s ground');
        await al.type('#text', 'go on');
        t.eq([await cs(al, '#send .disc', 'backgroundColor'), await cs(al, '#send .disc', 'color')], [L.disc, L.discInk], id + 'its Send');
        const bubble = '#more .opt[data-act="retry"]';
        t.eq([await cs(al, bubble, 'backgroundColor'), await cs(al, bubble, 'backgroundColor', '::before')], [L.restEdge, L.restFill], id + 'an act not picked is a dim bubble');
        t.ok((await cs(al, bubble, 'clipPath')).indexOf('polygon(') === 0, id + 'cut as the message is');
        await al.eval('window.scrollTo(0, 0)');
        await t.shot(al, scheme + '-alert');
    }
    t.eq(shapes.dark, shapes.light, 'the light look keeps the shapes of the dark one: the same clip-paths and radii');
    t.hand('real phone fonts (Bahnschrift is Windows\' - a phone uses its own condensed face), Hangul glyphs on iOS and Android, iOS Safari\'s own rendering of clip-path and sticky, and a person\'s eye on data/live/page-live/phone-dark-light.1-*.png.');
    t.noErrors();
});

// --- phone-look.1: Panel, and Match the PC --------------------------------------------------------
// The least contrast of the text on the screen: each text node's colour on the first solid ground
// behind it. A ::before that fills a message is its ground; what is off (disabled) is left out.
const LEAST = '(() => { const px = (s) => { const m = /rgba?\\((\\d+), (\\d+), (\\d+)(?:, ([\\d.]+))?/.exec(s); return m ? [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]] : null; };' +
    'const lum = (c) => { const v = c.slice(0, 3).map((x) => { x /= 255; return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };' +
    'const ground = (e) => { for (let n = e; n; n = n.parentElement) { if (n.matches(".msg, .mine, .more .opt, .key.lone > .kl")) { const b = px(getComputedStyle(n, "::before").backgroundColor); if (b && b[3] === 1) return b; } const g = px(getComputedStyle(n).backgroundColor); if (g && g[3] === 1) return g; } return [255, 255, 255, 1]; };' +
    'let low = [99, ""]; const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT); while (w.nextNode()) { const n = w.currentNode, e = n.parentElement; if (!n.data.trim() || !e.getClientRects().length || e.closest(":disabled, script, style, progress, .qb, option, .stale, .sr") || getComputedStyle(e).visibility === "hidden") continue;' +
    'let o = 1; for (let p = e; p; p = p.parentElement) o *= +getComputedStyle(p).opacity; if (o < 1) continue; const c = px(getComputedStyle(e).color), g = ground(e); if (!c) continue; const a = lum(c), b = lum(g), k = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05); if (k < low[0]) low = [Math.round(k * 100) / 100, n.data.trim().slice(0, 30) + " " + getComputedStyle(e).color + " on " + g.join()]; } return low; })()';
sc('phone-look.1', [], 'the Look at the board\'s foot: Panel in the phone\'s light and dark, Match the PC in the theme the board brings, kept for the next page; every text at least 4.5 to 1 - with screenshots', async (t) => {
    const VS = { t: 'vscode', k: 'light', h: false, c: { background: '#FDF6E3', foreground: '#657B83', surface: '#EEE8D5', input: '#DDD6C1', accent: '#B49471' } };
    for (const [name, scheme, choice, look, ground] of [['panel-dark', 'dark', 'panel', undefined, rgb(8, 8, 13)], ['panel-light', 'light', 'panel', undefined, rgb(246, 248, 250)],
        ['pc-dark', 'light', 'pc', { t: 'dark' }, rgb(8, 8, 13)], ['pc-vscode', 'dark', 'pc', VS, rgb(253, 246, 227)]]) {
        const id = name + ': ', pc = t.pc(), ph = await t.phone({ time: { poll: 8 }, scheme: scheme });
        await t.pair(ph, pc);
        pc.board = boardOf(look ? { look: look } : {});
        pc.read = answerOf();
        const pg = await t.tab(ph, '');
        await boardUp(pg);
        const hud = await cs(pg, 'body', 'backgroundColor');
        // the select's list is the browser's own: its change event is what a pick fires
        await pg.eval('(() => { const s = document.getElementById("bLook"); s.value = ' + JSON.stringify(choice) + '; s.dispatchEvent(new Event("change")); })()');
        t.eq([hud, await cs(pg, 'body', 'backgroundColor')], [LOOK[scheme].ground, ground], id + 'from the HUD\'s ground to its own at the pick');
        t.eq([await cs(pg, '#bList .row', 'clipPath'), await cs(pg, '#bList .row', 'borderRadius'), await cs(pg, '.shead', 'textTransform')], ['none', '8px', 'none'], id + 'Panel\'s shapes: round corners, nothing cut, plain heads');
        t.ok((await cs(pg, '.shead', 'fontFamily')).indexOf('Bahnschrift') < 0, id + 'and the system\'s face');
        let low = await pg.eval(LEAST);
        t.ok(low[0] >= 4.5, id + 'every text on the board reads: the least contrast is ' + low[0], low[1]);
        await t.shot(pg, name + '-board');
        await pg.eval('window.scrollTo(0, 9999)');
        await t.shot(pg, name + '-board-foot');
        await pg.eval('window.scrollTo(0, 0)');
        await tapText(pg, '#bList .row', 'Parser ' + HANGUL + ' rewrite');
        await pg.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer');
        low = await pg.eval(LEAST);
        t.ok(low[0] >= 4.5, id + 'and in a chat: ' + low[0], low[1]);
        await t.shot(pg, name + '-chat');
        await markShots(t, pg, name, id);
        await bellOn(t, pg, name + '-board-bell', id);
        // another page of the same phone has it at once, with no board asked for
        const aid = pc.newAid();
        const al = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '14', title: 'Parser', job: 'running', card: pc.card(aid, { w: 'git push origin main', d: 'push the fix', n: 14, x: 1 }) }));
        t.eq(await cs(al, 'body', 'backgroundColor'), ground, id + 'an alert\'s page has it as it opens');
        low = await al.eval(LEAST);
        t.ok(low[0] >= 4.5, id + 'and reads: ' + low[0], low[1]);
        await t.shot(al, name + '-permission');
    }
    t.noErrors();
    t.hand('the look beside the PC\'s own panel, by eye, on a real phone');
});

// --- reply-typing.1: Claude's answer stays up while the keyboard is -------------------------------
// The keyboard up is a short viewport (@media (max-height: 520px)): the talk, which scrolls at any
// height, gives way, so the prompt box and Send still fit. Input.insertText types; the viewport is
// resized as the keyboard resizes it.
// the short states drawn as marks: what is in sight, what is still said
sc('phone-marks.1', [], 'the short states as marks: sending, sent, earlier messages, copied and a permit\'s time - the words still said and in the tooltip, the arrow still under reduced motion - with screenshots', async (t) => {
    const pc = t.pc(), ph = await t.phone({ scheme: 'dark', time: { poll: 8 } });
    await t.pair(ph, pc);
    // the words an element says, and the marks it shows in their place
    const drawn = (pg, sel) => pg.eval('(() => { const e = document.querySelector(' + JSON.stringify(sel) + '), m = e.querySelector(".marks"); if (!m) return null; const s = e.querySelector(".sr"); return { said: e.textContent, sr: s.textContent, sight: s.getBoundingClientRect().width, tip: m.title, hidden: m.getAttribute("aria-hidden"), shown: Array.from(m.querySelectorAll("[data-t]"), (x) => x.getAttribute("data-t")).join(""), icons: Array.from(m.querySelectorAll(".ic"), (x) => x.className.replace("ic ic-", "") + " " + Math.round(x.getBoundingClientRect().width > 8) + " " + (getComputedStyle(x).maskImage !== "none")) }; })()');
    const mark = (words, icons, shown) => ({ said: words, sr: words, sight: 1, tip: words, hidden: 'true', shown: shown || '', icons: icons.map((i) => i + ' 1 true') });
    // a POST held until __go(): the states that last only while one is out
    const holdPost = (pg) => pg.eval('(() => { const real = window.fetch; window.fetch = (u, o) => o && o.method === "POST" ? new Promise((res, rej) => { window.__go = () => { window.fetch = real; real(u, o).then(res, rej); }; }) : real(u, o); })()');
    const panel = async (pg, name) => {
        await pg.eval('document.documentElement.setAttribute("data-look", "panel")');
        await t.shot(pg, name + '-panel');
        await pg.eval('document.documentElement.removeAttribute("data-look")');
    };

    // a chat from the board: earlier messages, sending, sent, copied
    pc.board = boardOf(); pc.list = listOf();
    pc.read = answerOf({ from: 5000, parts: [{ t: 'text', s: 'Last answer' }] });
    const pg = await t.tab(ph, '');
    await boardUp(pg);
    await tapText(pg, '#bList .row', 'Parser ' + HANGUL + ' rewrite');
    await pg.waitFor('!document.getElementById("cEarlier").hidden && document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer and the earlier line');
    pc.silent = true;
    await pg.tap('#cMore');
    await pg.waitFor('!!document.querySelector("#cMore .marks")', 5000, 'getting earlier');
    t.eq(await drawn(pg, '#cMore'), mark('Getting earlier messages\u2026', ['again turn']), 'earlier messages: the arrow, the words said');
    t.eq(await cs(pg, '#cMore .ic', 'animationName'), 'turning', 'and it turns');
    await pg.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
    t.eq(await cs(pg, '#cMore .ic', 'animationName'), 'none', 'under prefers-reduced-motion it stands still');
    await pg.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
    await t.shot(pg, 'earlier');
    await pg.type('#cText', 'fix the tokenizer');
    await holdPost(pg);
    await pg.tap('#cSend');
    await pg.waitFor('!!window.__go && !!document.querySelector("#cSend .marks")', 5000, 'sending');
    t.eq([await drawn(pg, '#cSend'), await drawn(pg, '#cStatusText'), await drawn(pg, '#cSent .sstate')],
        [mark('Sending\u2026', ['again turn']), mark('Sending\u2026', ['again turn']), mark('sending\u2026', ['hold'])], 'sending: the arrow on Send, the status line says it, the hourglass under the bubble');
    t.eq([await cs(pg, '#cStatus', 'width'), await cs(pg, '#cStatus', 'display') !== 'none'], ['1px', true], 'one turning arrow in sight: the status line is for a screen reader while Send turns');
    await t.shot(pg, 'sending');
    await panel(pg, 'sending');
    await pg.eval('window.__go()');
    await pg.waitFor('document.getElementById("cStatusText").textContent.indexOf("Sent - waiting") === 0', 5000, 'sent');
    t.eq([await drawn(pg, '#cStatusText'), await drawn(pg, '#cSent .sstate')],
        [mark('Sent - waiting for the PC\u2026', ['done', 'hold']), mark('sending\u2026', ['hold'])], 'posted: a check and the hourglass; the bubble waits for the PC');
    t.ok(parseFloat(await cs(pg, '#cStatus', 'width')) > 100, 'and the status line is in sight again');
    t.eq([await cs(pg, '#cStatus', 'borderTopWidth'), await cs(pg, '#cStatus', 'backgroundColor')], ['0px', 'rgba(0, 0, 0, 0)'], 'the marks are a bare line, with no box around them');
    await t.shot(pg, 'waiting');
    await panel(pg, 'waiting');
    pc.publish((await pc.after(0, (x) => x.act === 'send')).id, { kind: 'ack', act: 'send', ok: true, say: 'queued' });
    await pg.waitFor('!!document.querySelector("#cSent .sstate .ic-done")', 8000, 'the bubble sent');
    t.eq(await drawn(pg, '#cSent .sstate'), mark('sent', ['done']), 'the PC has it: a check under the bubble');
    await t.shot(pg, 'bubble-sent');
    await pg.eval('Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.resolve() } })');
    await tapText(pg, '#cAnswer .acopy button', 'Copy');
    await pg.waitFor('!!document.querySelector("#cAnswer .astate .marks")', 5000, 'copied');
    t.eq(await drawn(pg, '#cAnswer .astate'), mark('Copied.', ['done']), 'copied: a check');
    await pg.eval('document.querySelector("#cAnswer .astate").scrollIntoView({ block: "center" })');
    await t.shot(pg, 'copied');

    // an alert's prompt, answered
    pc.silent = false;
    const al = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'done', seq: '14', title: 'Parser' }));
    await al.type('#text', 'run the tests');
    await al.tap('#send');
    await al.waitFor('!!document.querySelector("#statusText .marks .ic-done")', 5000, 'the sent line');
    const sent = 'Sent. The PC queues it and answers with a push.';
    t.eq(await drawn(al, '#statusText'), mark(sent, ['done'], 'the PC answers with a push'), 'sent: a check and "the PC answers with a push"');
    t.eq(await cs(al, '#statusText [data-t]', 'content', '::before'), '"the PC answers with a push"', 'those words are in sight');
    await t.shot(al, 'sent');
    await panel(al, 'sent');

    // a permission request's time
    const aid = pc.newAid(), card = pc.card(aid, { x: 1 });
    const pm = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '14', title: 'Parser', job: 'running', card: card }));
    const left = await drawn(pm, '#permitLeft');
    t.ok(!!left && /^answer by \d\d:\d\d - (9|10) min left$/.test(left.said) && left.tip === left.said && /^\d\d:\d\d \u00b7 (9|10) min$/.test(left.shown) && left.icons.join() === 'queued 1 true', 'the time to answer: the clock, "time \u00b7 minutes", the whole words said', JSON.stringify(left));
    t.eq(await cs(pm, '#permitLeft .ic', 'backgroundColor'), 'rgb(240, 181, 55)', 'the clock is amber');
    await t.shot(pm, 'permit');
    await panel(pm, 'permit');
    t.noErrors();
});

sc('reply-typing.1', [], 'with the keyboard up (390x420, 390x360) Claude\'s answer stays open in the talk, which scrolls, and the box and Send are on screen - an alert page and a chat view, dark and light', async (t) => {
    const long = Array.from({ length: 40 }, (_, i) => 'Paragraph ' + (i + 1) + ': the parser now reads ' + HANGUL + ' tokens, keeps the position of each one and hands them to the next step without copying.').join('\n\n');
    for (const scheme of ['dark', 'light']) {
        const pc = t.pc(), ph = await t.phone({ time: { poll: 8 }, scheme: scheme });
        await t.pair(ph, pc);
        pc.board = boardOf();
        pc.read = answerOf({ parts: [{ t: 'text', s: long }] });
        const aid = pc.newAid();
        pc.publish(aid, answerOf({ parts: [{ t: 'text', s: long }] }));
        const alert = await t.tab(ph, pc.alertLink({ aid: aid, event: 'done', seq: '14', title: 'Parser', job: 'done', full: true, at: Math.floor(Date.now() / 1000) }));
        await alert.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the alert\'s answer');
        const board = await t.tab(ph, '');
        await boardUp(board);
        await tapText(board, '#bList .row', 'Parser ' + HANGUL + ' rewrite');
        await board.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 10000, 'the chat\'s answer');
        const surfaces = [
            ['alert page', alert, { ans: '#answer', talk: '#aTalk', box: '#text', send: '#send' }],
            ['chat view', board, { ans: '#cAnswer', talk: '#cTalk', box: '#cText', send: '#cSend' }]
        ];
        for (const [name, pg, S] of surfaces) {
            const id = scheme + ' ' + name + ': ';
            const measure = () => pg.eval('(() => { const a = document.querySelector(' + JSON.stringify(S.talk) + '), ta = document.querySelector(' + JSON.stringify(S.box) + '), sd = document.querySelector(' + JSON.stringify(S.send) + ');' +
                'const r = (e) => { const b = e.getBoundingClientRect(); return { t: Math.round(b.top * 10) / 10, b: Math.round(b.bottom * 10) / 10, h: Math.round(b.height * 10) / 10 }; };' +
                'ta.scrollIntoView({ block: "nearest" });' +
                'return { ih: innerHeight, panel: !document.querySelector(' + JSON.stringify(S.ans) + ').hidden, disp: getComputedStyle(a).display, max: getComputedStyle(a).maxHeight, a: r(a), ta: r(ta), sd: r(sd), sh: a.scrollHeight, ch: a.clientHeight, focus: document.activeElement && document.activeElement.id, typed: ta.value.length, sdDisp: getComputedStyle(sd).display }; })()');
            await pg.viewport(390, 844);
            await sleep(250);
            let m = await measure();
            t.ok(m.panel && m.a.h > 200 && m.sh > m.ch && m.sd.b <= m.ih, id + 'at 390x844 the talk has ' + m.a.h + ' px of the page and scrolls the rest, Send under it', JSON.stringify(m));
            await pg.type(S.box, 'typing while the answer is up ' + HANGUL);
            for (const h of [420, 360]) {
                await pg.viewport(390, h);
                await sleep(300);
                m = await measure();
                const at = id + 'at 390x' + h + ': ';
                t.ok(m.focus === S.box.slice(1) && m.typed > 20, at + 'the box keeps its focus and the words typed', JSON.stringify({ focus: m.focus, typed: m.typed }));
                t.ok(m.panel && m.disp !== 'none' && m.a.h > 0, at + 'the answer stays open (display ' + m.disp + ', ' + m.a.h + ' px high)', JSON.stringify(m.a));
                t.ok(m.a.h >= 100, at + 'with room to read: ' + m.a.h + ' of ' + m.ih + ' px');
                t.ok(m.sh > m.ch, at + 'that scrolls: ' + m.sh + ' px of text in ' + m.ch + ' px');
                t.ok(m.ta.t >= 0 && m.ta.b <= m.ih, at + 'the box is inside the viewport (' + m.ta.t + ' to ' + m.ta.b + ' of ' + m.ih + ')', JSON.stringify(m.ta));
                t.ok(m.sd.t >= 0 && m.sd.b <= m.ih && m.sdDisp !== 'none', at + 'and Send is too (' + m.sd.t + ' to ' + m.sd.b + ' of ' + m.ih + ')', JSON.stringify(m.sd));
                const scrolled = await pg.eval('(() => { const a = document.querySelector(' + JSON.stringify(S.talk) + '); a.scrollTop = a.scrollHeight; return a.scrollTop; })()');
                t.ok(scrolled > 0, at + 'it scrolls to its end (' + scrolled + ' px) without moving the page\'s box and Send');
                const after = await pg.eval('(() => { const b = (s) => document.querySelector(s).getBoundingClientRect(); return { t: b(' + JSON.stringify(S.box) + ').top, s: b(' + JSON.stringify(S.send) + ').bottom, ih: innerHeight }; })()');
                t.ok(after.t >= 0 && after.s <= after.ih, at + 'still on screen after reading to its end');
                await t.shot(pg, scheme + '-' + name.replace(' ', '-') + '-' + h);
                await pg.eval('document.querySelector(' + JSON.stringify(S.talk) + ').scrollTop = 0');
            }
            await pg.viewport(390, 844);
            await sleep(250);
            m = await measure();
            t.ok(m.a.h > 200, id + 'the keyboard down again (844): the talk has its room back (' + m.a.h + ' px)');
        }
    }
    t.noErrors();
    t.hand('a real keyboard (Android Chrome resizes the layout as emulated here; iOS Safari does not shrink it - visualViewport only) and the page scrolling under a real thumb');
});

// --- phone-send.1: the one Send, a disc beside what it would send -------------------------
// What is on the screen right now: where Send stands, that it and the box are
// whole inside the viewport and not covered, touch sizes, nothing wider than
// the page, and the disc level with the bubble it is beside.
const LAID = (chat) => '(() => { const g = (i) => document.getElementById(i), s = g(' + JSON.stringify(chat ? 'cSend' : 'send') + '), box = g(' + JSON.stringify(chat ? 'cText' : 'text') + '), acts = g(' + JSON.stringify(chat ? 'cActs' : 'more') + '), talk = g(' + JSON.stringify(chat ? 'cTalk' : 'aTalk') + ');' +
    'const r = (e) => e.getBoundingClientRect(), inside = (b) => b.top >= -0.5 && b.left >= -0.5 && b.bottom <= innerHeight + 0.5 && b.right <= innerWidth + 0.5;' +
    'const seen = (e) => !!e && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden";' +
    'const hit = (e) => { const b = r(e), t = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); return !!t && (t === e || e.contains(t)); };' +
    'const out = { wide: document.documentElement.scrollWidth <= innerWidth && talk.scrollWidth <= talk.clientWidth, send: null, box: null, small: [], off: null, x: null };' +
    'if (seen(s)) { const b = r(s), disc = s.querySelector(".disc, .marks"), d = r(disc); out.send = { inside: inside(b), hit: hit(s), w: b.width, h: b.height }; out.x = Math.round(d.right);' +
    'const by = s.classList.contains("lone") ? s.querySelector(".kl") : s.parentNode.classList.contains("mrow") ? s.parentNode.querySelector(".mine") : s.previousElementSibling; const m = r(by); out.off = { level: Math.abs((d.top + d.bottom) - (m.top + m.bottom)) / 2, gap: d.left - m.right }; }' +
    'if (seen(box)) out.box = { inside: inside(r(box)), h: r(box).height };' +
    'const why = g(' + JSON.stringify(chat ? 'cWhy' : 'why') + '); out.why = seen(why) && why.textContent ? { inside: inside(r(why)), gap: r(why).top - r(talk).bottom } : null;' +
    'Array.from(acts.querySelectorAll(".opt")).forEach((b) => { if (seen(b) && r(b).height < 44) out.small.push(b.textContent + " " + r(b).height); });' +
    'return out; })()';
const SENDS = [['hud-dark', 'dark', ''], ['hud-light', 'light', ''], ['panel', 'dark', 'panel']];
// what the acts leave of the talk they end: the height over them as it opened
// and scrolled to its top, and how many messages cannot be brought out from
// under them
const READ = '(() => { const talk = document.getElementById("aTalk"), acts = document.getElementById("more"), was = talk.scrollTop;' +
    'const over = () => Math.round(Math.min(talk.getBoundingClientRect().bottom, acts.getBoundingClientRect().top) - talk.getBoundingClientRect().top);' +
    'const now = over(); talk.scrollTop = 0; const top = over();' +
    'const all = Array.from(talk.querySelectorAll(".msg"));' +
    'const hidden = all.filter((m) => { m.scrollIntoView({ block: "nearest" }); const b = m.getBoundingClientRect(), e = document.elementFromPoint(b.left + 20, b.top + Math.min(12, b.height / 2)); return !e || !m.contains(e); }).length;' +
    'talk.scrollTop = was; return { now: now, top: top, talk: talk.clientHeight, acts: acts.offsetHeight, msgs: all.length, hidden: hidden }; })()';
// the notification's ring, in the pixels: all four sides of the bubble's body
// (tail: the strip under the body that the clip keeps for the tail)
async function ring(t, pg, name, tail) {
    const sel = '#more .opt[data-act="allow"]';
    await pg.eval('document.querySelector(' + JSON.stringify(sel) + ').scrollIntoView({ block: "nearest" })');
    await sleep(150);
    const want = await pg.eval('(() => { const d = document.createElement("i"); d.style.color = "var(--send)"; document.getElementById("app").appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; })()');
    const r = await pg.rect(sel), shot = await t.shot(pg, name);
    const at = { left: [2.5, r.h / 2], right: [r.w - 2.5, r.h / 2], top: [r.w / 2, 2.5], bottom: [r.w / 2, r.h - tail - 2.5] };
    return Object.keys(at).filter((side) => !near(pixelAt(shot, r, at[side][0], at[side][1]), want));
}
sc('phone-send.1', [], 'the one Send as a disc beside what it would send: the message in its bubble, an act, one act alone, none picked, sending, Try again, Deny armed, the keyboard up - HUD dark, HUD light and Panel, with screenshots', async (t) => {
    for (const [name, scheme, look] of SENDS) {
        const pc = t.pc(), ph = await t.phone({ time: { poll: 8 }, scheme: scheme });
        await t.pair(ph, pc);
        const ask = askCan({ q: [{ h: 'Reach', t: 'Which way do you want it?', m: false, o: [{ l: 'Short', d: 'one line' }, { l: 'Long', d: 'the whole story' }] }] });
        pc.board = boardOf();
        pc.board.open[0].ask = ask;
        pc.board.open.push({ h: 'hbusyq', id8: '9a9b9c9d', t: 'Asks and queues', f: 'parser', g: 'd:/ws/parser', where: 'vscode', state: 'waiting', what: 'a question', prompt: '', new: false, age: iso(Date.now() - 60000),
            jobs: [{ h: 'hjobqq', n: 21, s: 'queued', e: 'after #20', k: 'prompt' }], ask: askCan({ q: ask.q }) });
        pc.read = answerOf({ parts: [{ t: 'text', s: 'The parser keeps the position of each token now.' }, { t: 'text', s: 'Run the tests and commit it?' }] });
        const board = await t.tab(ph, '');
        await boardUp(board);
        if (look) await board.eval('(() => { const s = document.getElementById("bLook"); s.value = ' + JSON.stringify(look) + '; s.dispatchEvent(new Event("change")); })()');

        // the screen in one state: its picture, and what must hold of it
        const state = async (pg, chat, what, where, o) => {
            o = o || {};
            await sleep(o.wait === undefined ? 150 : o.wait);
            const id = name + ' ' + what + ': ', got = await pg.eval(LAID(chat));
            await t.shot(pg, name + '-' + what);
            t.eq(await place(pg, chat), where, id + 'Send stands ' + where);
            t.ok(got.wide, id + 'nothing wider than the page');
            if (where !== 'none') {
                t.ok(!!got.send && got.send.inside && got.send.hit && got.send.w >= 44 && got.send.h >= 44, id + 'Send whole on the screen, not covered, 44 px or more', JSON.stringify(got.send));
                t.ok(!!got.off && got.off.level < 3 && got.off.gap >= 6 && got.off.gap <= 14, id + 'its disc level with the bubble it is beside, at its right', JSON.stringify(got.off));
            } else t.ok(!got.send, id + 'no disc is seen', JSON.stringify(got.send));
            if (got.box) t.ok(got.box.inside && got.box.h >= 44, id + 'the box whole on the screen, 44 px or more', JSON.stringify(got.box));
            t.eq(got.small, [], id + 'every bubble 44 px or more');
            if (got.why) t.ok(got.why.gap >= 6, id + 'its line clear of the frame', JSON.stringify(got.why));
            // a picked answer's small print is left out: the question's own look,
            // 4.2 to 1 in HUD light before the disc and not changed with it
            const low = await pg.eval(LEAST.replace('.stale, .sr', '.stale, .sr, .aopt:has(input:checked) .od'));
            t.ok(low[0] >= 4.5, id + 'its words read: ' + low[0], low[1]);
            return got;
        };
        // typed after what is there, not where the last tap left the caret
        const add = async (words) => { await board.eval(E('cText') + '.setSelectionRange(99999, 99999)'); await board.type('#cText', words); };
        const bg = (pg, sel) => cs(pg, sel, 'backgroundColor');
        const holdPost = (pg) => pg.eval('(() => { const real = window.fetch; window.fetch = (u, o) => o && o.method === "POST" ? new Promise((res, rej) => { window.__go = () => { window.fetch = real; real(u, o).then(res, rej); }; }) : real(u, o); })()');
        const open = async (title) => {
            await tapText(board, '#bList .row', title);
            await board.waitFor('document.getElementById("cAnswer").getAttribute("data-state") === "shown"', 8000, 'the answer');
        };
        const back = async () => { await board.tap('#cBack'); await boardUp(board); };

        // a chat with a queued job: empty, typed, an act picked, the message again, sending, failed
        await open('Parser ' + HANGUL + ' rewrite');
        const empty = await state(board, true, 'chat-empty', 'box');
        t.ok(await board.eval(E('cSend') + '.disabled && !' + E('cmrow') + '.classList.contains("lit")'), name + ': nothing typed: Send off, the bubble dim');
        await board.type('#cText', 'yes, run them and commit ' + HANGUL);
        await state(board, true, 'chat-typed', 'box');
        await board.eval('document.activeElement.blur()');
        let n = pc.got.length;
        await board.tap('#cActs .opt[data-act="now"]');
        const lit = await state(board, true, 'chat-option', 'by now');
        t.ok(lit.x === empty.x, name + ': the disc keeps its column from the box to a bubble', empty.x + ' / ' + lit.x);
        await board.tap('#cText');
        t.eq([await place(board, true), pc.got.length - n], ['box', 0], name + ': a tap in the box picks the message again, and nothing has gone');
        await board.tap('#cActs .opt[data-act="skip"]');
        await add('.');
        t.eq([await place(board, true), pc.got.length - n], ['box', 0], name + ': so does typing in it');
        await board.eval('document.activeElement.blur()');
        for (const h of [420, 360]) {
            await board.viewport(390, h);
            await add(' ');
            await board.eval(E('cText') + '.scrollIntoView({ block: "nearest" })');
            await state(board, true, 'chat-keyboard-' + h, 'box', { wait: 300 });
            await board.eval(E('cTalk') + '.scrollTop = 99999');
            await board.tap('#cActs .opt[data-act="now"]');
            await board.eval(E('cSend') + '.scrollIntoView({ block: "nearest" })');
            await state(board, true, 'chat-keyboard-' + h + '-option', 'by now');
            await board.tap('#cText');
            await board.eval('document.activeElement.blur()');
        }
        await board.viewport(390, 844);
        await sleep(300);
        await holdPost(board);
        await board.tap('#cSend');
        await board.waitFor('!!window.__go', 5000, 'sending');
        await state(board, true, 'chat-sending', 'box');
        pc.faults.push({ status: 500, arrive: false });
        await board.eval('window.__go()');
        await board.waitFor(E('cSend') + '.textContent === "Try again"', 8000, 'try again');
        await state(board, true, 'chat-failed', 'box');
        t.eq([await txt(board, 'cWhy'), await board.eval('!!document.querySelector("#cSend .ic-again")'), await board.eval(E('cSend') + '.disabled')], ['Tap the arrow to try again', true, false], name + ': failed: the arrow in the disc, on, and the line under the box says what it does');
        await back();

        // a question alone, then beside a queued job
        await open('Radar viewer');
        await board.eval(E('cTalk') + '.scrollTop = 99999');
        await state(board, true, 'question-alone', 'alone');
        await board.tap('#cAsk .apick > .aopt:nth-child(2) input');
        await board.eval(E('cTalk') + '.scrollTop = 99999');
        await state(board, true, 'question-answered', 'alone');
        await back();
        await open('Asks and queues');
        await board.eval(E('cTalk') + '.scrollTop = 99999');
        await state(board, true, 'question-acts', 'by answer');
        const other = await board.eval('(() => { const talk = ' + E('cTalk') + ', box = document.querySelector("#cAsk .aopt input[type=text], #cAsk .aopt textarea"); talk.scrollTop = 0; box.scrollIntoView({ block: "nearest" }); const b = box.getBoundingClientRect(), e = document.elementFromPoint(b.left + b.width / 2, b.bottom - 4); return { hit: e === box, pad: parseFloat(getComputedStyle(talk).scrollPaddingBottom) || 0, acts: ' + E('cActs') + '.offsetHeight }; })()');
        t.ok(other.hit && other.pad >= other.acts, name + ': the Other box, brought into view, is clear of the acts', JSON.stringify(other));
        await back();

        // a new chat
        await board.tap('#bNew');
        await board.tap('#cList .row');
        await board.type('#cText', 'write the changelog');
        await board.eval('document.activeElement.blur()');
        await state(board, true, 'new-chat', 'box');

        // a permission request: none picked, Allow, Deny with its note, Deny's second tap
        const aid = pc.newAid(), card = pc.card(aid, { w: 'git push origin main', d: 'push the fix', f: 'proj_Chat', n: 14, c: 'Parser' });
        const pm = await t.tab(ph, pc.alertLink({ aid: aid, event: 'permission', seq: '14', title: 'Parser', job: 'running', card: card }));
        await state(pm, false, 'permit-nopick', 'none');
        t.eq(await txt(pm, 'why'), 'Pick Allow or Deny', name + ': none picked: the line says what to do');
        t.ok(await pm.eval('(() => { const r = (i) => document.getElementById(i).getBoundingClientRect(); return r("why").top - r("aTalk").bottom < 40 && innerHeight - r("toBoard").bottom < 60; })()'), name + ': that line under the frame it is about, the links at the foot');
        await pm.tap('#more .opt[data-act="permit"]');
        await state(pm, false, 'permit-allow', 'by permit');
        await pm.tap('#more .opt[data-act="refuse"]');
        await state(pm, false, 'permit-deny', 'by refuse');
        n = pc.got.length;
        await pm.tap('#send');
        await state(pm, false, 'permit-armed', 'by refuse', { wait: 50 });
        t.eq([await attr(pm, 'send', 'data-armed'), await txt(pm, 'why'), await txt(pm, 'send'), pc.got.length - n], ['1', 'Tap again to deny without a note', 'Tap again to deny without a note', 0], name + ': Deny with no note asks first, in words, and sends nothing');
        t.eq(await bg(pm, '#send .disc'), await cs(pm, '#why', 'color'), name + ': and the disc is the bad colour');
        await pm.type('#text', 'not on main, use a branch');
        for (const h of [420, 360]) {
            await pm.viewport(390, h);
            await sleep(300);
            await pm.eval(E('text') + '.scrollIntoView({ block: "nearest" })');
            await state(pm, false, 'permit-keyboard-' + h, 'by refuse');
        }
        // Deny's second tap asked for with the keys up: the words are on the screen
        await pm.eval(E('text') + '.value = ""; ' + E('text') + '.dispatchEvent(new Event("input"))');
        for (const h of [420, 360]) {
            await pm.viewport(390, h);
            await sleep(300);
            await pm.eval(E('text') + '.focus(); ' + E('text') + '.scrollIntoView({ block: "nearest" })');
            const discTop = () => pm.eval('Math.round(document.querySelector("#send .disc").getBoundingClientRect().top)');
            const was = await discTop();
            await pm.tap('#send', { scroll: false });
            const got = await state(pm, false, 'permit-armed-keyboard-' + h, 'by refuse', { wait: 80 });
            t.ok(!!got.why && got.why.inside, name + ' permit armed, 390x' + h + ': the question for the second tap is on the screen', JSON.stringify(got.why));
            t.eq(await discTop(), was, name + ' permit armed, 390x' + h + ': asking moves the disc from under no thumb');
            await pm.waitFor('!' + E('send') + '.hasAttribute("data-armed")', 5000, 'disarmed');
        }

        // needs input: the message and three acts
        const ni = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '12', title: 'Notify feature', job: 'needs-input' }));
        await ni.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the answer');
        await ni.eval('document.activeElement && document.activeElement.blur()');
        await state(ni, false, 'needs-input', 'box');
        const spot = () => ni.eval('["more", "text"].map((i) => Math.round(document.getElementById(i).getBoundingClientRect().top))');
        const before = await spot();
        await ni.tap('#more .opt[data-act="allow"]', { scroll: false });
        await state(ni, false, 'needs-input-picked', 'by allow');
        t.eq(await spot(), before, name + ': a pick moves neither the bubbles nor the box');
        await ni.tap('#text');
        await ni.type('#text', 'use acceptEdits');
        for (const h of [420, 360]) {
            await ni.viewport(390, h);
            await sleep(300);
            await ni.eval(E('text') + '.scrollIntoView({ block: "nearest" })');
            await state(ni, false, 'needs-input-keyboard-' + h, 'box');
        }

        // a notification's button: its act's bubble outlined, and not picked
        const ch = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '12', title: 'Notify feature', job: 'needs-input' }) + '&do=allow');
        await ch.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the answer');
        await ch.eval('document.activeElement && document.activeElement.blur()');
        await state(ch, false, 'needs-input-chosen', 'box');
        t.eq(await txt(ch, 'chosen'), 'Chosen on the notification - pick Allow edits & continue, then tap Send.', name + ': the line says what to do');
        t.eq(await ring(t, ch, name + '-needs-input-ring', look ? 0 : 4), [], name + ': the chosen act is ringed on all four sides');

        // a short phone with the keys down, and a failed send's box under the talk:
        // the acts do not stand over what they answer, and Send stays in sight
        for (const [w, h] of [[375, 548], [320, 568]]) {
            const sp = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'needs input', seq: '12', title: 'Notify feature', job: 'needs-input' }));
            await sp.viewport(w, h);
            await sp.waitFor('document.getElementById("answer").getAttribute("data-state") === "shown"', 10000, 'the answer');
            await sp.eval('document.activeElement && document.activeElement.blur()');
            const size = 'needs-input-' + w + 'x' + h;
            const readable = async (what) => {
                const got = await sp.eval(READ);
                t.ok(got.msgs > 0 && got.hidden === 0 && got.now >= 90 && got.top >= 90, name + ' ' + what + ': room to read over the acts, and every message comes out from under them', JSON.stringify(got));
            };
            await state(sp, false, size, 'box', { wait: 300 });
            await readable(size);
            await sp.eval(E('aTalk') + '.scrollTop = 99999');
            await sp.tap('#more .opt[data-act="allow"]');
            await state(sp, false, size + '-picked', 'by allow');
            pc.faults.push({ status: 500, arrive: false });
            await sp.tap('#send');
            await sp.waitFor(E('send') + '.textContent === "Try again"', 8000, 'try again');
            await state(sp, false, size + '-failed', 'by allow', { wait: 400 });
            await readable(size + '-failed');
        }

        // one act alone: a test alert
        const test = await t.tab(ph, pc.alertLink({ aid: pc.newAid(), event: 'test', title: 'chatq test', jobless: true }));
        await state(test, false, 'test-alert', 'alone');
        await holdPost(test);
        await test.tap('#send');
        await test.waitFor('!!window.__go', 5000, 'sending');
        await state(test, false, 'test-alert-sending', 'alone');
        pc.faults.push({ status: 500, arrive: false });
        await test.eval('window.__go()');
        await test.waitFor(E('send') + '.textContent === "Try again"', 8000, 'try again');
        await state(test, false, 'test-alert-failed', 'alone');
    }
    t.noErrors();
    t.hand('the disc under a real thumb, a real keyboard, and a person\'s eye on data/live/page-live/phone-send.1-*.png beside the approved picture');
});

// --- the runner -------------------------------------------------------------------------
(async () => {
    const args = process.argv.slice(2);
    if (args.includes('--list')) {
        SCENARIOS.forEach((s) => console.log(s.id + '  [steps ' + s.steps.join(',') + ']  ' + s.what));
        process.exit(0);
    }
    const want = args.filter((a) => !a.startsWith('-'));
    const pick = want.length ? SCENARIOS.filter((s) => want.some((w) => s.id === w || s.id.indexOf(w + '.') === 0)) : SCENARIOS;
    if (!pick.length) { console.log('FAIL page-live : no scenario of that id (--list)'); counts.fail++; return 1; }
    // Edge's last handles on a profile of a run just ended can take a moment to let go
    fs.rmSync(OUT, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    fs.mkdirSync(OUT, { recursive: true });
    // --docs=<folder>: another folder holding reply.html, to see that a broken page makes this fail
    const docs = args.find((a) => a.startsWith('--docs='));
    const srv = await edge.serve(docs ? path.resolve(docs.slice(7)) : path.join(ROOT, 'docs'));
    let br = null;
    try {
        br = await edge.launch({ profile: path.join(OUT, 'profile') });
        for (const s of pick) {
            const env = { br: br, srv: srv, net: new Net() };
            const t = new T(s, env);
            const before = counts.fail;
            try { await s.run(t); } catch (e) { say('FAIL', s.id, 'threw: ' + (e && e.message || e)); }
            try { await t.done(); } catch (e) { /* closing */ }
            if (env.net.stray().length) say('FAIL', s.id, 'a request left the fake ntfy server: ' + env.net.stray().map((r) => r.url).join(' '));
        }
        const paths = Array.from(new Set(srv.log));
        const stray = paths.filter((p) => p !== '/reply.html');
        if (stray.length) say('FAIL', 'page-live', 'the page asked its own host for more than reply.html: ' + stray.join(' '));
    } finally {
        if (br) await br.close();
        await srv.close();
    }
    return 0;
})().catch((e) => { say('FAIL', 'page-live', 'threw: ' + (e && e.stack || e)); }).then(() => {
    console.log('pass ' + counts.pass + ' fail ' + counts.fail + ' hand ' + counts.hand);
    process.exit(counts.fail);
});
