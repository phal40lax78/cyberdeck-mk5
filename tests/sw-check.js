// Checks docs/sw.js, the reply page's service worker: the whole file is run
// in a context of its own with a fake worker scope, then its parts are called
// and its events fired. No browser, no network.
//     node tests/sw-check.js
'use strict';
const fs = require('fs');
const path = require('path');
const vm = require('vm');

let total = 0, failed = 0;
const check = (name, ok, detail) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (ok || detail === undefined ? '' : '  ' + detail));
};
const src = fs.readFileSync(path.join(__dirname, '..', 'docs', 'sw.js'), 'utf8');
const SCOPE = 'https://someone.github.io/project/';
const PAGE = SCOPE + 'reply.html';

// a worker scope: what was shown, opened, focused, navigated, kept, fetched
const worker = (opt) => {
    opt = opt || {};
    const w = { shown: [], opened: [], did: [], kept: new Map(), fetched: [], on: {}, skipped: false, claimed: false };
    const self = {
        registration: {
            scope: SCOPE,
            showNotification: async (title, options) => { w.shown.push({ title, options }); },
            getNotifications: async (q) => (opt.showing || []).filter((n) => n.tag === q.tag)
        },
        clients: {
            matchAll: async () => (opt.windows || []).map((url) => ({
                url,
                focus: async () => { w.did.push('focus ' + url); },
                navigate: async (to) => { if (opt.noNavigate) throw new Error('not controlled'); w.did.push('navigate ' + to); }
            })),
            openWindow: async (url) => { w.opened.push(url); },
            claim: async () => { w.claimed = true; }
        },
        skipWaiting: () => { w.skipped = true; },
        addEventListener: (t, fn) => { w.on[t] = fn; }
    };
    const caches = {
        match: async (k) => w.kept.get(k),
        open: async () => ({ put: async (k, v) => { w.kept.set(k, v); } })
    };
    const fetch = async (url, o) => {
        w.fetched.push({ url, o });
        if (opt.offline) throw new TypeError('offline');
        const res = { ok: opt.status === undefined || opt.status === 200, status: opt.status || 200, redirected: !!opt.redirected, url: opt.redirected || url, body: 'new' };
        res.clone = () => res;
        return res;
    };
    const Response = { redirect: (to) => ({ status: 302, location: to }) };
    w.ctx = vm.createContext({ self, caches, fetch, URL, Response });
    vm.runInContext(src, w.ctx);
    // fire an event and wait for what it waits for
    w.fire = async (type, ev) => {
        let p = null;
        ev.waitUntil = (x) => { p = x; };
        ev.respondWith = (x) => { p = x; };
        w.on[type](ev);
        return p === null ? undefined : await p;
    };
    w.push = (text) => w.fire('push', { data: text === null ? null : { text: () => text } });
    w.click = (url) => w.fire('notificationclick', { notification: { data: { url }, close: () => { w.did.push('close'); } } });
    return w;
};

const alert = (x) => JSON.stringify(Object.assign({ v: 1, kind: 'alert', title: '#3 Fix', text: 'done', url: PAGE + '#v=2&a=x', tag: 't1', event: 'done', quiet: false }, x));

(async () => {
    const w = worker();
    check('parsePush: an alert and a settled one; anything else is null',
        !!w.ctx.parsePush(alert()) && !!w.ctx.parsePush('{"v":1,"kind":"settled","tag":"t1","text":"Answered at the PC"}') &&
        ['', 'x', '{}', 'null', '{"v":2,"kind":"alert","title":"a","text":"b","tag":""}', alert({ kind: 'other' }), alert({ text: 5 }),
            '{"v":1,"kind":"settled","tag":"","text":"a"}'].every((s) => w.ctx.parsePush(s) === null));
    await w.push(alert());
    let n = w.shown[0];
    check('an alert: its title, text and tag, renotified, its link kept for the tap',
        n.title === '#3 Fix' && n.options.body === 'done' && n.options.tag === 't1' && n.options.renotify === true && n.options.silent === false &&
        n.options.data.url === PAGE + '#v=2&a=x', JSON.stringify(n));
    await w.push(alert({ quiet: true }));
    check('quiet: silent, no renotify', w.shown[1].options.silent === true && w.shown[1].options.renotify === false);
    await w.push(alert({ tag: '' }));
    check('no tag: neither tag nor renotify (renotify without a tag is an error)', !('tag' in w.shown[2].options) && !('renotify' in w.shown[2].options));
    await w.push('not json');
    await w.push(null);
    check('a push that does not parse, or has no data: chatq / Open the page, still shown',
        w.shown.slice(3).length === 2 && w.shown.slice(3).every((s) => s.title === 'chatq' && s.options.body === 'Open the page'));

    const s = worker({ showing: [{ tag: 't1', title: '#3 Fix', data: { url: PAGE + '#v=2&a=x' } }] });
    await s.push('{"v":1,"kind":"settled","tag":"t1","text":"Answered at the PC"}');
    n = s.shown[0];
    check('settled: replaces the tag\'s notification, silent, its title and link kept',
        n.title === '#3 Fix' && n.options.body === 'Answered at the PC' && n.options.tag === 't1' && n.options.silent === true && !n.options.renotify &&
        n.options.data.url === PAGE + '#v=2&a=x', JSON.stringify(n));
    await s.push('{"v":1,"kind":"settled","tag":"gone","text":"Answered at the PC"}');
    check('settled with none showing: still shown, as chatq', s.shown[1].title === 'chatq' && s.shown[1].options.data.url === '');

    const url = (u) => w.ctx.clickUrl(u, SCOPE);
    check('a tap goes to a link of the worker\'s own origin and scope', url(PAGE + '#v=2&a=x') === PAGE + '#v=2&a=x');
    const away = ['', undefined, 'reply.html', 'https://evil.example/project/reply.html', 'http://someone.github.io/project/reply.html',
        'https://someone.github.io/other/reply.html', 'https://someone.github.io/project/../other/x', 'https://someone.github.io/projectx/',
        'https://someone.github.io@evil.example/project/', 'https://u@someone.github.io/project/reply.html', 'javascript:alert(1)', 'data:text/html,x'];
    check('and anything else to the page itself', away.every((u) => url(u) === PAGE), away.filter((u) => url(u) !== PAGE).join(' '));

    let c = worker();
    await c.click('https://evil.example/');
    check('a tap with no window open: the notification closed, the page opened', c.did.join() === 'close' && c.opened.join() === PAGE);
    c = worker({ windows: [SCOPE + 'other.html', PAGE] });
    await c.click(PAGE + '#v=2&a=y');
    check('a window of the page open: focused and taken to the link, no new one', c.did.join() === 'close,focus ' + PAGE + ',navigate ' + PAGE + '#v=2&a=y' && !c.opened.length, c.did.join());
    c = worker({ windows: [PAGE] });
    await c.click('');
    check('no link: the open window is only focused', c.did.join() === 'close,focus ' + PAGE && !c.opened.length, c.did.join());
    c = worker({ windows: [PAGE], noNavigate: true });
    await c.click(PAGE + '#v=2&a=y');
    check('a window that will not be taken there: a new one', c.opened.join() === PAGE + '#v=2&a=y');

    // --- the page kept for offline -------------------------------------------
    const nav = (u) => ({ request: { mode: 'navigate', url: u } });
    let f = worker();
    let res = await f.fire('fetch', nav(PAGE + '?x=1#v=2&a=secret'));
    check('the page\'s load goes to the network, past the HTTP cache', res.body === 'new' && f.fetched[0].o.cache === 'no-cache');
    check('kept under its bare address: nothing after ? or # is kept or fetched', [...f.kept.keys()].join() === PAGE && f.fetched[0].url === PAGE);
    f = worker({ offline: true });
    f.kept.set(PAGE, { body: 'old' });
    res = await f.fire('fetch', nav(PAGE));
    check('offline: the kept copy', res.body === 'old');
    f = worker({ status: 503 });
    f.kept.set(PAGE, { body: 'old' });
    res = await f.fire('fetch', nav(PAGE));
    check('an error page is passed on and never kept over the page', res.status === 503 && f.kept.get(PAGE).body === 'old');
    f = worker({ redirected: SCOPE + 'moved.html' });
    f.kept.set(PAGE, { body: 'old' });
    res = await f.fire('fetch', nav(PAGE));
    check('a redirected answer: handed on as a redirect, never kept', res.status === 302 && res.location === SCOPE + 'moved.html' && f.kept.get(PAGE).body === 'old');
    f = worker({ redirected: 'https://evil.example/reply.html' });
    f.kept.set(PAGE, { body: 'old' });
    res = await f.fire('fetch', nav(PAGE));
    check('redirected to another origin: a failed load, the kept copy', res.body === 'old' && f.kept.get(PAGE).body === 'old');
    f = worker();
    await f.fire('fetch', { request: { mode: 'cors', url: 'https://ntfy.sh/chatq-x/json' } });
    await f.fire('fetch', nav(SCOPE + 'guide.html'));
    await f.fire('fetch', { request: { mode: 'no-cors', url: PAGE } });
    check('nothing but the page\'s own load is answered or kept', !f.fetched.length && !f.kept.size);
    f = worker();
    await f.fire('install', {});
    await f.fire('activate', {});
    check('a new worker takes over at once, the page fetched for it', f.skipped && f.claimed && f.kept.has(PAGE));
    check('it logs nothing and imports nothing', !/console\.|importScripts|\bimport\(/.test(src));

    console.log('');
    console.log('  ' + (total - failed) + ' passed, ' + failed + ' failed');
    process.exit(failed);
})().catch((e) => {
    console.log('  FAIL  threw: ' + (e && e.stack || e));
    process.exit(failed + 1);
});
