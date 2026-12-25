// A small reusable driver for headless Edge over the DevTools protocol, and
// the loopback server docs/ is served from. What tests/live/page-live.js
// stands the phone's browser in with: no pywinauto, no real mouse - the page
// in a headless Edge is driven by Runtime.evaluate, Input.insertText and
// Input.dispatchMouseEvent, none of which touch the PC's own input.
//
//   const edge = require('./edge.js');
//   const srv = await edge.serve(docsDir);                    // http://127.0.0.1:<port>/, a secure context
//   const br = await edge.launch({ profile: dataLiveDir });   // msedge --headless=new, port 0
//   const ctx = await br.newContext();                        // its own storage (IndexedDB, localStorage)
//   const pg = await ctx.newPage({ width: 390, height: 844, scheme: 'dark', ua, scripts: [shim] });
//   await pg.goto(srv.url + 'reply.html#...');
//   await pg.tap('#send'); await pg.insertText('hi'); await pg.screenshot(png);
//   await br.close();
//
// REAL time only. Never --virtual-time-budget: virtual time never lets the
// page's WebCrypto and IndexedDB finish. Node's global WebSocket is the
// protocol's transport; a flat session per page (Target.attachToTarget,
// flatten: true) carries its commands and events.
const fs = require('fs');
const path = require('path');
const http = require('http');
const cp = require('child_process');
const zlib = require('zlib');

const EDGE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- the loopback server --------------------------------------------------
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png' };
// dir served read-only on 127.0.0.1 (a secure context: WebCrypto and
// IndexedDB work, which file:// would not give). log: every request path,
// in order - what the page asked its host for
const serve = (dir) => new Promise((resolve, reject) => {
    const log = [];
    const server = http.createServer((req, res) => {
        const p = decodeURIComponent(req.url.split('?')[0]);
        log.push(p);
        const f = path.join(dir, p === '/' ? 'reply.html' : p);
        if (!f.startsWith(dir) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { res.writeHead(404); res.end('no'); return; }
        res.writeHead(200, { 'Content-Type': TYPES[path.extname(f)] || 'application/octet-stream', 'Cache-Control': 'no-store' });
        res.end(fs.readFileSync(f));
    });
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => resolve({ url: 'http://127.0.0.1:' + server.address().port + '/', log, close: () => new Promise((r) => server.close(r)) }));
});

// --- one page -------------------------------------------------------------
class Page {
    constructor(br, sessionId, targetId) {
        this.br = br; this.sessionId = sessionId; this.targetId = targetId;
        this.handlers = new Map();
        this.errors = [];
        this.bindings = new Map();
    }
    send(method, params) { return this.br.send(method, params, this.sessionId); }
    on(method, fn) {
        const l = this.handlers.get(method) || [];
        l.push(fn);
        this.handlers.set(method, l);
        return () => this.handlers.set(method, (this.handlers.get(method) || []).filter((x) => x !== fn));
    }
    // the next event of this method (that pred accepts), or a timeout
    once(method, pred, ms) {
        return new Promise((resolve, reject) => {
            const t = setTimeout(() => { off(); reject(new Error('timeout waiting for ' + method)); }, ms || 10000);
            const off = this.on(method, (p) => { if (!pred || pred(p)) { clearTimeout(t); off(); resolve(p); } });
        });
    }
    _event(method, params) {
        (this.handlers.get(method) || []).slice().forEach((fn) => { try { fn(params); } catch (e) { /* a handler's own */ } });
    }
    async setup(o) {
        o = o || {};
        await this.send('Page.enable');
        await this.send('Runtime.enable');
        await this.send('Log.enable');
        this.on('Runtime.exceptionThrown', (p) => this.errors.push('exception: ' + ((p.exceptionDetails.exception && p.exceptionDetails.exception.description) || p.exceptionDetails.text)));
        this.on('Runtime.consoleAPICalled', (p) => { if (p.type === 'error') this.errors.push('console.error: ' + p.args.map((a) => a.value !== undefined ? a.value : a.description).join(' ')); });
        this.on('Log.entryAdded', (p) => { if (p.entry.level === 'error') this.errors.push('log: ' + p.entry.text + ' ' + (p.entry.url || '')); });
        this.on('Runtime.bindingCalled', (p) => { const fn = this.bindings.get(p.name); if (fn) fn(p.payload); });
        if (o.ua) await this.send('Emulation.setUserAgentOverride', { userAgent: o.ua });
        if (o.width) await this.viewport(o.width, o.height, o);
        if (o.scheme) await this.scheme(o.scheme);
        for (const s of o.scripts || []) await this.inject(s);
        return this;
    }
    // a phone's viewport: mobile, with a pixel ratio, the layout viewport as wide as the screen
    async viewport(width, height, o) {
        o = o || {};
        this.size = { width, height };
        await this.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: o.dpr || 2, mobile: o.mobile !== false });
    }
    // prefers-color-scheme: 'dark' | 'light'
    async scheme(s) {
        await this.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: s }] });
    }
    // runs in every document, before the page's own script
    async inject(src) { return this.send('Page.addScriptToEvaluateOnNewDocument', { source: src }); }
    // window[name](text) in the page calls fn(text) here
    async bind(name, fn) {
        this.bindings.set(name, fn);
        await this.send('Runtime.addBinding', { name });
    }
    // the value of an expression (awaited when it is a promise), or the exception thrown
    async eval(expr) {
        const r = await this.send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
        if (r.exceptionDetails) throw new Error('page: ' + ((r.exceptionDetails.exception && (r.exceptionDetails.exception.description || r.exceptionDetails.exception.value)) || r.exceptionDetails.text));
        return r.result.value;
    }
    // polls expr every 50 ms until it is truthy; returns that value
    async waitFor(expr, ms, what) {
        const end = Date.now() + (ms || 10000);
        let v, last = '';
        for (;;) {
            try { v = await this.eval(expr); last = ''; } catch (e) { v = false; last = e.message; }
            if (v) return v;
            if (Date.now() > end) throw new Error('timed out waiting for ' + (what || expr) + (last ? ' (' + last + ')' : ''));
            await sleep(50);
        }
    }
    async goto(url) {
        const loaded = this.once('Page.loadEventFired', null, 15000);
        const r = await this.send('Page.navigate', { url });
        if (r.errorText) throw new Error('navigate: ' + r.errorText);
        // a fragment-only change is the same document: no load event comes
        await Promise.race([loaded, sleep(1500)]);
        await this.waitFor('document.readyState === "complete"', 15000, 'the page to load');
    }
    async reload() {
        const loaded = this.once('Page.loadEventFired', null, 15000);
        await this.send('Page.reload');
        await loaded;
    }
    // the first element's rect, or null; {x, y, w, h, right, bottom} in the layout viewport
    rect(sel) {
        return this.eval('(() => { const e = document.querySelector(' + JSON.stringify(sel) + '); if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.left, y: b.top, w: b.width, h: b.height, right: b.right, bottom: b.bottom }; })()');
    }
    // A click as a finger makes it: the element is brought into view, its
    // middle is hit-tested (a button covered by another element fails here,
    // as it would under a thumb), then a mouse press and release go to the
    // page. scroll: false leaves the scroll position alone; hold keeps it
    // pressed that many ms first.
    async tap(sel, o) {
        o = o || {};
        const r = await this.eval('(() => { const e = document.querySelector(' + JSON.stringify(sel) + '); if (!e) return { err: "no element" }; ' +
            (o.scroll === false ? '' : 'e.scrollIntoView({ block: "center" }); ') +
            'const b = e.getBoundingClientRect(), x = b.left + b.width / 2, y = b.top + b.height / 2; const t = document.elementFromPoint(x, y); ' +
            'return { x, y, ok: !!t && (t === e || e.contains(t)), hit: t ? (t.id || t.className || t.tagName) : "nothing" }; })()');
        if (r.err) throw new Error('tap ' + sel + ': ' + r.err);
        if (!r.ok) throw new Error('tap ' + sel + ': covered by ' + r.hit);
        await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r.x, y: r.y });
        await this.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: r.x, y: r.y, button: 'left', buttons: 1, force: 0.5, clickCount: 1 });
        if (o.hold) await sleep(o.hold);
        await this.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: r.x, y: r.y, button: 'left', clickCount: 1 });
    }
    // focus a field and put text in it as typing does (input events fire)
    async type(sel, text) {
        await this.eval('document.querySelector(' + JSON.stringify(sel) + ').focus()');
        await this.send('Input.insertText', { text });
    }
    async key(key, o) {
        o = o || {};
        const base = { key, code: o.code || key, windowsVirtualKeyCode: o.vk || 0, modifiers: o.modifiers || 0 };
        await this.send('Input.dispatchKeyEvent', Object.assign({ type: 'keyDown' }, base));
        await this.send('Input.dispatchKeyEvent', Object.assign({ type: 'keyUp' }, base));
    }
    // a PNG of the viewport at file; the bytes back
    async screenshot(file) {
        const r = await this.send('Page.captureScreenshot', { format: 'png', fromSurface: true });
        const buf = Buffer.from(r.data, 'base64');
        if (file) { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, buf); }
        return buf;
    }
    async close() {
        try { await this.br.send('Target.closeTarget', { targetId: this.targetId }); } catch (e) { /* gone already */ }
    }
}

// a browser context: its own cookies, localStorage and IndexedDB, as a
// fresh phone has; pages opened in it share them, as tabs of one browser do
class Context {
    constructor(br, id) { this.br = br; this.id = id; this.pages = []; }
    async newPage(o) {
        const t = await this.br.send('Target.createTarget', { url: 'about:blank', browserContextId: this.id });
        const a = await this.br.send('Target.attachToTarget', { targetId: t.targetId, flatten: true });
        const pg = new Page(this.br, a.sessionId, t.targetId);
        this.br.pages.set(a.sessionId, pg);
        this.pages.push(pg);
        await pg.setup(o);
        return pg;
    }
    async dispose() {
        try { await this.br.send('Target.disposeBrowserContext', { browserContextId: this.id }); } catch (e) { /* gone */ }
    }
}

class Browser {
    constructor(ws, child) {
        this.ws = ws; this.child = child; this.seq = 0;
        this.pending = new Map();
        this.pages = new Map();
        ws.addEventListener('message', (ev) => {
            const m = JSON.parse(typeof ev.data === 'string' ? ev.data : Buffer.from(ev.data).toString('utf8'));
            if (m.id) {
                const p = this.pending.get(m.id);
                if (!p) return;
                this.pending.delete(m.id);
                if (m.error) p.reject(new Error(p.method + ': ' + m.error.message)); else p.resolve(m.result || {});
            } else if (m.sessionId && this.pages.has(m.sessionId)) {
                this.pages.get(m.sessionId)._event(m.method, m.params);
            }
        });
        ws.addEventListener('close', () => { this.pending.forEach((p) => p.reject(new Error('the browser closed'))); this.pending.clear(); });
    }
    send(method, params, sessionId) {
        const id = ++this.seq;
        return new Promise((resolve, reject) => {
            this.pending.set(id, { resolve, reject, method });
            this.ws.send(JSON.stringify(sessionId ? { id, method, params: params || {}, sessionId } : { id, method, params: params || {} }));
        });
    }
    async newContext() {
        const r = await this.send('Target.createBrowserContext');
        return new Context(this, r.browserContextId);
    }
    // closed by the protocol, then the process tree this run started is
    // made sure of (Edge keeps child processes a plain kill leaves behind)
    async close() {
        try { await Promise.race([this.send('Browser.close'), sleep(3000)]); } catch (e) { /* closing */ }
        try { this.ws.close(); } catch (e) { /* closed */ }
        if (this.child && this.child.pid) {
            try { cp.spawnSync('taskkill', ['/PID', String(this.child.pid), '/T', '/F'], { stdio: 'ignore' }); } catch (e) { /* gone */ }
        }
    }
}

// msedge --headless=new --remote-debugging-port=0 on profile (the caller
// wipes it first); the port is read from DevToolsActivePort
const launch = async (o) => {
    o = o || {};
    const profile = o.profile;
    fs.mkdirSync(profile, { recursive: true });
    const marker = path.join(profile, 'DevToolsActivePort');
    try { fs.unlinkSync(marker); } catch (e) { /* none */ }
    const args = ['--headless=new', '--remote-debugging-port=0', '--remote-allow-origins=*', '--user-data-dir=' + profile, '--no-first-run',
        '--no-default-browser-check', '--disable-extensions', '--disable-sync', '--disable-background-networking', '--disable-component-update',
        '--disable-default-apps', '--disable-features=Translate,msEdgeShopping,EdgeEntraSignIn', '--hide-scrollbars=false', 'about:blank'].concat(o.args || []);
    const child = cp.spawn(o.exe || EDGE, args, { stdio: 'ignore', windowsHide: true });
    let exited = false;
    child.on('exit', () => { exited = true; });
    let port = 0, wsPath = '';
    for (let i = 0; i < 400 && !port; i++) {
        if (exited) throw new Error('Edge exited before it opened a debugging port');
        try {
            const t = fs.readFileSync(marker, 'utf8').split(/\r?\n/);
            if (+t[0] && t[1]) { port = +t[0]; wsPath = t[1]; }
        } catch (e) { /* not written yet, or being written */ }
        if (!port) await sleep(50);
    }
    if (!port) { try { child.kill(); } catch (e) { /* gone */ } throw new Error('no DevToolsActivePort in ' + profile); }
    const ws = new WebSocket('ws://127.0.0.1:' + port + wsPath);
    await new Promise((resolve, reject) => { ws.addEventListener('open', resolve); ws.addEventListener('error', () => reject(new Error('the debugging socket would not open'))); });
    return new Browser(ws, child);
};

// --- a PNG, read back ------------------------------------------------------
// Enough of a decoder for what Page.captureScreenshot writes: 8-bit RGB or
// RGBA, no interlace. { w, h, at(x, y) -> [r, g, b] }.
const decodePng = (buf) => {
    if (buf.readUInt32BE(0) !== 0x89504e47) throw new Error('not a PNG');
    let w = 0, h = 0, type = 0, depth = 0, pos = 8;
    const idat = [];
    while (pos < buf.length) {
        const len = buf.readUInt32BE(pos), kind = buf.toString('ascii', pos + 4, pos + 8);
        const body = buf.subarray(pos + 8, pos + 8 + len);
        if (kind === 'IHDR') { w = body.readUInt32BE(0); h = body.readUInt32BE(4); depth = body[8]; type = body[9]; }
        else if (kind === 'IDAT') idat.push(body);
        pos += 12 + len;
    }
    if (depth !== 8 || (type !== 2 && type !== 6)) throw new Error('PNG kind ' + type + '/' + depth + ' is not read here');
    const bpp = type === 6 ? 4 : 3, stride = w * bpp;
    const raw = zlib.inflateSync(Buffer.concat(idat));
    const out = Buffer.alloc(h * stride);
    for (let y = 0; y < h; y++) {
        const f = raw[y * (stride + 1)];
        for (let x = 0; x < stride; x++) {
            const v = raw[y * (stride + 1) + 1 + x];
            const a = x >= bpp ? out[y * stride + x - bpp] : 0, b = y ? out[(y - 1) * stride + x] : 0, c = x >= bpp && y ? out[(y - 1) * stride + x - bpp] : 0;
            let p = 0;
            if (f === 1) p = a; else if (f === 2) p = b; else if (f === 3) p = (a + b) >> 1;
            else if (f === 4) { const q = a + b - c, pa = Math.abs(q - a), pb = Math.abs(q - b), pc = Math.abs(q - c); p = pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
            out[y * stride + x] = (v + p) & 255;
        }
    }
    return { w, h, at: (x, y) => { const i = y * stride + x * bpp; return [out[i], out[i + 1], out[i + 2]]; } };
};
// mean brightness 0..255 of a rect of a decoded PNG, and how many distinct colours it holds (sampled)
const look = (png, x0, y0, x1, y1) => {
    let sum = 0, n = 0;
    const seen = new Set();
    const step = Math.max(1, Math.floor(Math.min(x1 - x0, y1 - y0) / 80));
    for (let y = y0; y < Math.min(y1, png.h); y += step) {
        for (let x = x0; x < Math.min(x1, png.w); x += step) {
            const p = png.at(x, y);
            sum += (p[0] * 299 + p[1] * 587 + p[2] * 114) / 1000;
            seen.add(p.join());
            n++;
        }
    }
    return { mean: n ? sum / n : 0, colours: seen.size };
};

module.exports = { EDGE, sleep, serve, launch, decodePng, look };
