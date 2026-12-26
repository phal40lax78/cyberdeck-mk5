// The reply page's service worker. It does two things: shows the pushes the
// PC sends (Web Push, encrypted to this browser) and opens the page on a
// tap; and keeps one copy of the page, for opening it offline.
// tests/sw-check.js runs this file under Node.
'use strict';
var CACHE = 'chatq-page';

function pageUrl(scope) { return new URL('reply.html', scope).href; }

// What the PC sent: { v: 1, kind: 'alert' | 'settled', ... }, or null
function parsePush(text) {
    var m;
    try { m = JSON.parse(text); } catch (e) { return null; }
    if (!m || m.v !== 1 || typeof m.text !== 'string' || typeof m.tag !== 'string') return null;
    if (m.kind === 'alert' && typeof m.title === 'string') return m;
    if (m.kind === 'settled' && m.tag) return m;
    return null;
}

// The notification for it. old: the one showing under the same tag, or
// undefined - a settled one keeps its title and its link
function choose(m, old) {
    var title = 'chatq', o = { body: 'Open the page', icon: 'icon-192.png', data: { url: '' } };
    if (m && m.kind === 'settled') {
        if (old) {
            title = old.title;
            if (old.data && old.data.url) o.data.url = old.data.url;
        }
        o.body = m.text;
        o.tag = m.tag;
        o.silent = true;
    } else if (m) {
        title = m.title || title;
        o.body = m.text;
        o.silent = m.quiet === true;
        // renotify without a tag is an error
        if (m.tag) { o.tag = m.tag; o.renotify = !o.silent; }
        if (typeof m.url === 'string') o.data.url = m.url;
    }
    return { title: title, options: o };
}

// Where a tap goes: the push's link only when it is this worker's own origin
// and scope, else the page itself
function clickUrl(url, scope) {
    try {
        var u = new URL(url), s = new URL(scope);
        if (u.origin === s.origin && u.href.indexOf(s.href) === 0) return u.href;
    } catch (e) { }
    return pageUrl(scope);
}

async function show(data) {
    var m = parsePush(data ? data.text() : ''), old;
    if (m && m.kind === 'settled') {
        try { old = (await self.registration.getNotifications({ tag: m.tag }))[0]; } catch (e) { }
    }
    var n = choose(m, old);
    await self.registration.showNotification(n.title, n.options);
}

// the page's window if one is open, else a new one
async function open(url) {
    var base = url.split('#')[0].split('?')[0];
    var list = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
    for (var i = 0; i < list.length; i++) {
        if (list[i].url.split('#')[0].split('?')[0] !== base) continue;
        try {
            await list[i].focus();
            // a link changes only the fragment, which the page reads as a
            // new alert; without one the page is left as it is
            if (url.indexOf('#') >= 0) await list[i].navigate(url);
            return;
        } catch (e) { break; }
    }
    await self.clients.openWindow(url);
}

// The network's page always, revalidated past the HTTP cache, so a new
// deploy is what the next load shows; the kept copy only when there is no
// network. Kept under the page's bare address: no query, no fragment.
// A browser refuses a redirected response for a navigation, so a redirect is
// handed on as one and not kept; one to another origin is a failed load
async function fresh(page) {
    var res;
    try {
        res = await fetch(page, { cache: 'no-cache' });
        if (res.redirected && new URL(res.url).origin !== new URL(page).origin) throw new TypeError('redirected away');
    } catch (e) {
        var kept = await caches.match(page);
        if (kept) return kept;
        throw e;
    }
    if (res.redirected) return Response.redirect(res.url);
    if (res.ok) {
        try { await (await caches.open(CACHE)).put(page, res.clone()); } catch (e) { }
    }
    return res;
}

self.addEventListener('install', function (e) {
    self.skipWaiting();
    e.waitUntil(fresh(pageUrl(self.registration.scope)).catch(function () { }));
});
self.addEventListener('activate', function (e) { e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', function (e) {
    var page = pageUrl(self.registration.scope);
    if (e.request.mode !== 'navigate' || e.request.url.split('#')[0].split('?')[0] !== page) return;
    e.respondWith(fresh(page));
});
self.addEventListener('push', function (e) { e.waitUntil(show(e.data)); });
self.addEventListener('notificationclick', function (e) {
    e.notification.close();
    var data = e.notification.data || {};
    e.waitUntil(open(clickUrl(data.url, self.registration.scope)));
});
