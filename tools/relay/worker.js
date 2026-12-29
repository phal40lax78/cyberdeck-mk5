// Cyberdeck Mk.5, tools/relay/worker.js: a Cloudflare Worker that
// carries the reply page's traffic to ntfy.sh. ntfy.sh refuses a publish
// that comes from a browser page on another site (a foreign Origin), so
// the phone's page talks to this relay instead, and the relay - which is
// no browser - talks to ntfy.sh.
//
// It passes on three things to ntfy.sh and nothing else:
//   POST /<topic>        the sealed message, as text/plain and no other header
//   GET  /<topic>/json   the poll, with its query; attachment urls point here
//   GET  /file/<name>    an attachment, streamed
// A topic is "chatq-" and 24 of [a-z2-7], the shape the PC makes, so this
// is not an open proxy for ntfy.sh. No PUT, no /publish.
//
// With a D1 database bound as KEEP it also holds what the PC sends to the
// phone, so that traffic spends none of ntfy.sh's daily messages:
//   POST /<topic>/keep?title=<did>   the PC stores a sealed message
// The poll and /file/ then answer from D1 what is there, and go to ntfy.sh
// for the rest, except a poll with &kept=1: that one is answered from D1
// alone, so the page may ask it every second. Its first line, KEPT_LINE,
// says so; a page that does not get it is talking to an older worker, and
// asks at ntfy.sh's pace. The phone's messages stay here too, while a PC
// reads them:
//   GET  /<topic>/up?since=<id>      what the phone sent, after that one
// A PC that asked within the hour gets the phone's next message from D1 and
// ntfy.sh never sees it; otherwise, or when D1 fails, it goes to ntfy.sh, so
// a PC that does not ask here misses nothing. A row lasts 12 hours, 200 at most a topic, and 200 MB or
// 2,000 rows over all, the oldest out first. The worker makes its own tables:
// there is no SQL to run. With no binding nothing is kept.
//
// One file, no dependencies: paste it into a Worker. It runs under Node 18+
// too, which is how tests/relay-check.js tests it (the store on a Node that
// has node:sqlite).
// Deferred: DEFERRED.md "An ntfy.sh account behind the relay"
// Deferred: DEFERRED.md "A reply relay anywhere but a Cloudflare Worker"
const UPSTREAM = 'https://ntfy.sh';
// the largest sealed message the page posts is about 3970 characters
// (2900 bytes of payload, sealed and in base64); a little above that
const MAX_BODY = 4500;
const TIMEOUT_MS = 12000;
const TOPIC = /^chatq-[a-z2-7]{24}$/;
// ntfy.sh's own attachment url is https://ntfy.sh/file/<12 characters>.bin
const FILE = /^[A-Za-z0-9]{1,32}(\.[A-Za-z0-9]{1,8})?$/;
// the largest sealed message kept: a D1 row holds 2,000,000 bytes
const MAX_KEEP = 1900000;
// a longer one is answered as an attachment, as ntfy.sh does; the page reads both
const MAX_INLINE = 3900;
const KEEP_SECONDS = 43200;
const KEEP_ROWS = 200;
// over all topics: anyone with this address may store, and a free D1 database
// is full at 500 MB. The rows are capped too, as each store reads them all.
const ALL_BYTES = 200000000;
const ALL_ROWS = 2000;
// the answer's id, as the PC titles its message
const TITLE = /^[a-z2-7]{10}$/;
// the title of the phone's messages: no answer's id has its shape
const UP = 'up';
// a PC that asked for them this lately is taken to be reading them here; its
// time is written again only once it is HEARD_AGAIN old
const HEARD_SECONDS = 3600;
const HEARD_AGAIN = 600;
// the most of them in one answer: the PC asks on from the last
const UP_ROWS = 100;
// a kept row's id, 112 random bits: 32 characters, where ntfy.sh's names are 12
const KEPT = /^keep[0-9a-f]{28}$/;
// ahead of the answer to a poll with &kept=1; no message, so parseFeed drops it
const KEPT_LINE = '{"event":"kept"}\n';

const cors = (extra) => Object.assign({ 'Access-Control-Allow-Origin': '*' }, extra);
const fail = (status, error) => new Response(JSON.stringify({ error }), {
    status,
    headers: cors({ 'Content-Type': 'application/json' })
});

// the answer to the page: upstream's status, its type, our CORS header
const answer = (res, body, keep) => {
    const h = cors();
    for (const name of keep) {
        const v = res.headers.get(name);
        if (v) h[name] = v;
    }
    return new Response(body, { status: res.status, headers: h });
};

// The timer covers the whole answer, body included. A streamed file passes
// headOnly: the timer stops once the headers are in, so a slow phone can
// take its time with the body.
const ask = async (path, init, headOnly) => {
    if (!headOnly) return fetch(UPSTREAM + path, Object.assign({ signal: AbortSignal.timeout(TIMEOUT_MS) }, init));
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), TIMEOUT_MS);
    try {
        return await fetch(UPSTREAM + path, Object.assign({ signal: ctl.signal }, init));
    } finally {
        clearTimeout(timer);
    }
};

// each line of the poll is JSON; an attachment url on the upstream origin
// is moved to this relay's, so the page's same-origin rule holds. A line
// that does not parse is left as it is.
const rewrite = (text, origin) => text.split('\n').map((line) => {
    try {
        const m = JSON.parse(line);
        const u = m && m.attachment && m.attachment.url;
        if (typeof u !== 'string' || !u.startsWith(UPSTREAM + '/')) return line;
        m.attachment.url = origin + u.slice(UPSTREAM.length);
        return JSON.stringify(m);
    } catch (e) {
        return line;
    }
}).join('\n');

const now = () => Math.floor(Date.now() / 1000);

const tables = (db) => db.batch([
    db.prepare('DROP TABLE IF EXISTS kept'),
    db.prepare('CREATE TABLE IF NOT EXISTS kept2 (id TEXT PRIMARY KEY, topic TEXT NOT NULL, title TEXT NOT NULL, time INTEGER NOT NULL, size INTEGER NOT NULL, body TEXT NOT NULL)'),
    db.prepare('CREATE INDEX IF NOT EXISTS kept2_topic ON kept2 (topic, title, time)'),
    db.prepare('CREATE TABLE IF NOT EXISTS heard (topic TEXT PRIMARY KEY, time INTEGER NOT NULL)')
]);

// Stores one message and returns its id, once the row is written. What is
// past its time goes with each insert, then a topic's oldest beyond its cap,
// then the oldest of all beyond the caps over all. size stands before body,
// so that summing it reads no body. The table of the first version, kept,
// had no size: it is dropped, its rows 12 hours old at most.
const store = async (db, topic, title, body, size) => {
    await tables(db);
    const id = 'keep' + Array.from(crypto.getRandomValues(new Uint8Array(14)), (b) => b.toString(16).padStart(2, '0')).join('');
    const time = now();
    await db.batch([
        db.prepare('DELETE FROM kept2 WHERE time <= ?').bind(time - KEEP_SECONDS),
        db.prepare('INSERT INTO kept2 (id, topic, title, time, size, body) VALUES (?, ?, ?, ?, ?, ?)').bind(id, topic, title, time, size, body),
        db.prepare('DELETE FROM kept2 WHERE topic = ? AND rowid NOT IN (SELECT rowid FROM kept2 WHERE topic = ? ORDER BY rowid DESC LIMIT ?)').bind(topic, topic, KEEP_ROWS),
        db.prepare('DELETE FROM kept2 WHERE rowid IN (SELECT r FROM (SELECT rowid AS r, SUM(size) OVER w AS bytes, ROW_NUMBER() OVER w AS n FROM kept2 WINDOW w AS (ORDER BY rowid DESC)) WHERE bytes > ? OR n > ?)').bind(ALL_BYTES, ALL_ROWS)
    ]);
    return id;
};

// the kept messages of one title since a unix time, oldest first, as ntfy's
// NDJSON; '' when there are none. A long body is not read here, only sized.
const keptFeed = async (db, topic, title, since, origin) => {
    const { results } = await db.prepare('SELECT id, time, size, CASE WHEN length(body) <= ? THEN body END AS body FROM kept2 WHERE topic = ? AND title = ? AND time >= ? AND time > ? ORDER BY time, rowid')
        .bind(MAX_INLINE, topic, title, since, now() - KEEP_SECONDS).all();
    return results.map((r) => {
        const expires = r.time + KEEP_SECONDS;
        const m = { id: r.id, time: r.time, expires, event: 'message', topic, title, message: r.body };
        if (r.body === null) {
            m.message = 'chatq';
            m.attachment = { name: 'chatq.txt', url: origin + '/file/' + r.id, size: r.size, expires };
        }
        return JSON.stringify(m) + '\n';
    }).join('');
};

// does a PC read this topic here? No table, or D1 failing, is no
const heard = async (db, topic) => {
    const row = await db.prepare('SELECT time FROM heard WHERE topic = ? AND time > ?').bind(topic, now() - HEARD_SECONDS).first().catch(() => null);
    return !!row;
};

// What the phone sent to a topic after the row since, oldest first, as ntfy's
// NDJSON, every body whole; all there is when since names no row. The PC's
// asking is noted first, so what is posted from here on is kept.
const upFeed = async (db, topic, since) => {
    await tables(db);
    const time = now();
    await db.batch([
        db.prepare('INSERT INTO heard (topic, time) VALUES (?, ?) ON CONFLICT (topic) DO UPDATE SET time = excluded.time WHERE time <= excluded.time - ?').bind(topic, time, HEARD_AGAIN),
        db.prepare('DELETE FROM heard WHERE time <= ?').bind(time - HEARD_SECONDS)
    ]);
    const { results } = await db.prepare('SELECT id, time, body FROM kept2 WHERE topic = ? AND title = ? AND time > ? AND rowid > COALESCE((SELECT rowid FROM kept2 WHERE id = ? AND topic = ?), 0) ORDER BY rowid LIMIT ?')
        .bind(topic, UP, time - KEEP_SECONDS, since, topic, UP_ROWS).all();
    return results.map((r) => JSON.stringify({ id: r.id, time: r.time, event: 'message', topic, message: r.body }) + '\n').join('');
};

// A POST with no Content-Length (chunked) is counted as it streams in and
// stopped once it passes the cap, so an oversized body is never held whole.
// Null means over the cap.
const readCapped = async (request, cap) => {
    if (!request.body) return new Uint8Array(0);
    const reader = request.body.getReader();
    const chunks = [];
    let size = 0;
    for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        size += value.byteLength;
        if (size > cap) {
            await reader.cancel().catch(() => {});
            return null;
        }
        chunks.push(value);
    }
    const out = new Uint8Array(size);
    let at = 0;
    for (const c of chunks) { out.set(c, at); at += c.byteLength; }
    return out;
};

export default {
    async fetch(request, env, ctx) {
        const url = new URL(request.url);
        const parts = url.pathname.split('/').slice(1);
        if (request.method === 'OPTIONS') {
            return new Response(null, {
                status: 204,
                headers: cors({
                    'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
                    'Access-Control-Allow-Headers': 'Content-Type',
                    'Access-Control-Max-Age': '86400'
                })
            });
        }
        try {
            if (request.method === 'POST' && parts.length === 1 && TOPIC.test(parts[0])) {
                const declared = Number(request.headers.get('content-length'));
                if (declared > MAX_BODY) return fail(413, 'too large');
                const body = await readCapped(request, MAX_BODY);
                if (!body) return fail(413, 'too large');
                if (env.KEEP && await heard(env.KEEP, parts[0])) {
                    try {
                        const id = await store(env.KEEP, parts[0], UP, new TextDecoder().decode(body), body.byteLength);
                        return new Response(JSON.stringify({ id }), { status: 200, headers: cors({ 'Content-Type': 'application/json' }) });
                    } catch (e) { /* ntfy.sh then */ }
                }
                const res = await ask('/' + parts[0], { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body });
                return answer(res, await res.arrayBuffer(), ['content-type']);
            }
            if (env.KEEP && request.method === 'POST' && parts.length === 2 && TOPIC.test(parts[0]) && parts[1] === 'keep' && TITLE.test(url.searchParams.get('title') || '')) {
                if (Number(request.headers.get('content-length')) > MAX_KEEP) return fail(413, 'too large');
                const body = await readCapped(request, MAX_KEEP);
                if (!body) return fail(413, 'too large');
                try {
                    const id = await store(env.KEEP, parts[0], url.searchParams.get('title'), new TextDecoder().decode(body), body.byteLength);
                    return new Response(JSON.stringify({ id }), { status: 200, headers: cors({ 'Content-Type': 'application/json' }) });
                } catch (e) {
                    return fail(503, 'not stored');
                }
            }
            if (env.KEEP && request.method === 'GET' && parts.length === 2 && TOPIC.test(parts[0]) && parts[1] === 'up') {
                try {
                    const feed = await upFeed(env.KEEP, parts[0], url.searchParams.get('since') || '');
                    return new Response(feed, { status: 200, headers: cors({ 'Content-Type': 'application/x-ndjson; charset=utf-8' }) });
                } catch (e) {
                    return fail(503, 'store unreachable');
                }
            }
            if (request.method === 'GET' && parts.length === 2 && TOPIC.test(parts[0]) && parts[1] === 'json') {
                const title = url.searchParams.get('title'), since = url.searchParams.get('since');
                if (env.KEEP && title && /^[0-9]+$/.test(since || '')) {
                    // nothing here, or the store failing: ntfy.sh is asked as ever
                    const feed = await keptFeed(env.KEEP, parts[0], title, Number(since), url.origin)
                        .then((f) => (url.searchParams.get('kept') === '1' ? KEPT_LINE + f : f), () => '');
                    if (feed) return new Response(feed, { status: 200, headers: cors({ 'Content-Type': 'application/x-ndjson; charset=utf-8' }) });
                }
                const res = await ask('/' + parts[0] + '/json' + url.search, { method: 'GET' });
                return answer(res, rewrite(await res.text(), url.origin), ['content-type']);
            }
            if (request.method === 'GET' && parts.length === 2 && parts[0] === 'file' && FILE.test(parts[1])) {
                if (env.KEEP && KEPT.test(parts[1])) {
                    try {
                        const row = await env.KEEP.prepare('SELECT body FROM kept2 WHERE id = ? AND time > ?').bind(parts[1], now() - KEEP_SECONDS).first();
                        if (!row) return fail(404, 'gone');
                        return new Response(row.body, { status: 200, headers: cors({ 'Content-Type': 'text/plain; charset=utf-8' }) });
                    } catch (e) {
                        return fail(503, 'store unreachable');
                    }
                }
                const res = await ask('/file/' + parts[1], { method: 'GET' }, true);
                return answer(res, res.body, ['content-type', 'content-length']);
            }
        } catch (e) {
            return fail(502, 'upstream unreachable');
        }
        return fail(404, 'not found');
    }
};
