// Checks tools/relay/worker.js, the Cloudflare Worker the phone's reply page
// talks to because ntfy.sh refuses a publish from a foreign Origin. The
// worker's fetch is run here with a stand-in for the global fetch that
// records what goes upstream: the headers kept to Content-Type, the body
// cap, the topic shape, the query, the attachment urls, the streamed file,
// CORS on every answer. Then the store: the worker's D1 binding, stood in
// for by node:sqlite so that its real SQL runs, and what it answers a poll
// with held to the reply page's own parseFeed and attachmentCheck. One live
// block runs only with CHATQ_RELAY_LIVE=1, against the real ntfy.sh and a
// random throwaway topic.
//
//     node tests/relay-check.js
//     CHATQ_RELAY_LIVE=1 node tests/relay-check.js
//
// The exit code is the number of failed checks.
const fs = require('fs');
const path = require('path');
const nodeCrypto = require('crypto');
const { markedBlock } = require(path.join(__dirname, 'page-kit.js'));
let sqlite = null;
try { sqlite = require('node:sqlite'); } catch (e) { }
let failed = 0, total = 0;
const check = (name, ok, detail) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (ok || detail === undefined ? '' : '  ' + detail));
};

// the worker is an ES module; lift it into a plain object
const src = fs.readFileSync(path.join(__dirname, '..', 'tools', 'relay', 'worker.js'), 'utf8');
const mod = { exports: {} };
new Function('module', 'Response', 'fetch', 'URL', 'AbortSignal', src.replace('export default', 'module.exports ='))(mod, Response, (...a) => globalThis.fetch(...a), URL, AbortSignal);
const worker = mod.exports;

const RELAY = 'https://relay.example.workers.dev';
const abc = 'abcdefghijklmnopqrstuvwxyz234567';
const topicOf = () => 'chatq-' + Array.from(nodeCrypto.randomBytes(24), (b) => abc[b % 32]).join('');
const TOPIC = topicOf();
const realFetch = globalThis.fetch;
let sent = [], reply = null;
globalThis.fetch = async (url, init) => {
    sent.push({ url: String(url), init: init || {} });
    if (reply instanceof Error) throw reply;
    return reply();
};
const call = async (method, p, init, rep, env) => {
    sent = [];
    reply = rep || (() => new Response('ok', { status: 200, headers: { 'Content-Type': 'text/plain' } }));
    return worker.fetch(new Request(RELAY + p, Object.assign({ method }, init)), env || {}, {});
};
// D1 as much of it as the worker uses: prepare, bind, run, all, first, and a
// batch that is one transaction. A statement is compiled only when it runs.
const fakeD1 = () => {
    const db = new sqlite.DatabaseSync(':memory:');
    const statement = (sql, args) => ({
        bind: (...a) => statement(sql, a),
        exec: () => db.prepare(sql).run(...args),
        run: async () => { db.prepare(sql).run(...args); return { success: true }; },
        all: async () => ({ success: true, results: db.prepare(sql).all(...args) }),
        first: async () => db.prepare(sql).get(...args) || null
    });
    return {
        db,
        prepare: (sql) => statement(sql, []),
        batch: async (list) => {
            db.exec('BEGIN');
            try {
                for (const s of list) s.exec();
                db.exec('COMMIT');
            } catch (e) {
                db.exec('ROLLBACK');
                throw e;
            }
        }
    };
};
const hasCors = (r) => r.headers.get('access-control-allow-origin') === '*';

(async () => {
    // --- POST --------------------------------------------------------------
    console.log('post');
    let r = await call('POST', '/' + TOPIC, {
        body: 'chatq1.abc',
        headers: { 'Content-Type': 'text/plain', Origin: 'https://example.github.io', 'Sec-Fetch-Site': 'cross-site', Referer: 'https://example.github.io/x', Cookie: 'a=b', Authorization: 'Bearer x', 'X-Forwarded-For': '1.2.3.4' }
    });
    check('a post is forwarded to ntfy.sh at the same topic', sent.length === 1 && sent[0].url === 'https://ntfy.sh/' + TOPIC && sent[0].init.method === 'POST');
    const hk = Object.keys(sent[0].init.headers || {}).map((k) => k.toLowerCase());
    check('only Content-Type goes upstream', hk.length === 1 && hk[0] === 'content-type' && sent[0].init.headers['Content-Type'] === 'text/plain', JSON.stringify(sent[0].init.headers));
    check('the body goes up as it came', Buffer.from(sent[0].init.body).toString() === 'chatq1.abc');
    check('status and CORS come back', r.status === 200 && hasCors(r) && (await r.text()) === 'ok');

    r = await call('POST', '/' + TOPIC, { body: 'x'.repeat(4500) });
    check('a body at the cap is taken', r.status === 200 && sent.length === 1);
    r = await call('POST', '/' + TOPIC, { body: 'x'.repeat(4501) });
    check('a body over the cap is 413 and goes nowhere', r.status === 413 && sent.length === 0 && hasCors(r));

    // no Content-Length: a stream is counted as it arrives
    const streamOf = (sizes) => new ReadableStream({ pull(c) { if (sizes.length) c.enqueue(new Uint8Array(sizes.shift()).fill(120)); else c.close(); } });
    const noLen = (sizes) => ({ body: streamOf(sizes), duplex: 'half' });
    r = await call('POST', '/' + TOPIC, noLen([2000, 2500]));
    check('a stream at the cap is taken whole', r.status === 200 && sent.length === 1 && sent[0].init.body.byteLength === 4500);
    let chunksRead = 0;
    const endless = new ReadableStream({ pull(c) { chunksRead++; c.enqueue(new Uint8Array(1000)); } });
    r = await call('POST', '/' + TOPIC, { body: endless, duplex: 'half' });
    check('a stream over the cap is 413, stopped early, and goes nowhere', r.status === 413 && sent.length === 0 && hasCors(r) && chunksRead < 20, 'read ' + chunksRead);
    r = await call('POST', '/' + TOPIC, noLen([4501]));
    check('one chunk over the cap is 413', r.status === 413 && sent.length === 0);

    r = await call('POST', '/' + TOPIC, { body: 'x' }, () => new Response('{"code":42901}', { status: 429, headers: { 'Content-Type': 'application/json' } }));
    check('upstream 429 passes through with its body and CORS', r.status === 429 && hasCors(r) && (await r.text()) === '{"code":42901}');
    r = await call('POST', '/' + TOPIC, { body: 'x' }, () => new Response('too big', { status: 413 }));
    check('upstream 413 passes through', r.status === 413 && hasCors(r));

    // --- what is refused -----------------------------------------------------
    console.log('refused');
    for (const [m, p] of [
        ['POST', '/mytopic'], ['POST', '/chatq-' + 'a'.repeat(23)], ['POST', '/chatq-' + 'a'.repeat(25)], ['POST', '/chatq-' + 'A'.repeat(24)],
        ['POST', '/chatq-' + '1'.repeat(24)], ['POST', '/'], ['POST', '/' + TOPIC + '/extra'], ['POST', '/' + TOPIC + '/'],
        ['PUT', '/' + TOPIC], ['GET', '/' + TOPIC + '/publish'], ['GET', '/' + TOPIC + '/sse'], ['GET', '/mytopic/json'],
        ['POST', '/' + TOPIC + '/json'], ['GET', '/' + TOPIC], ['GET', '/file/a/b'], ['GET', '/file/..%2Fx'], ['GET', '/file/'], ['DELETE', '/' + TOPIC], ['GET', '/v1/account']
    ]) {
        r = await call(m, p, m === 'GET' || m === 'DELETE' ? {} : { body: 'x' });
        check(m + ' ' + p.replace(TOPIC, '<topic>') + ' is 404, nothing upstream, CORS', r.status === 404 && sent.length === 0 && hasCors(r), r.status + ' sent ' + sent.length);
    }

    // --- poll --------------------------------------------------------------
    console.log('poll');
    const att = (u) => JSON.stringify({ id: 'a', event: 'message', message: 'chatq3d.x', attachment: { name: 'f', url: u, size: 10 } });
    const nd = [att('https://ntfy.sh/file/abc123.txt'), 'not json {', JSON.stringify({ event: 'message', message: 'plain' }), att('https://evil.example/file/abc.txt'), ''].join('\n');
    r = await call('GET', '/' + TOPIC + '/json?poll=1&since=12345&title=did1', {}, () => new Response(nd, { status: 200, headers: { 'Content-Type': 'application/x-ndjson' } }));
    check('the poll goes up with its query as it is', sent.length === 1 && sent[0].url === 'https://ntfy.sh/' + TOPIC + '/json?poll=1&since=12345&title=did1' && sent[0].init.method === 'GET', sent[0] && sent[0].url);
    check('the poll sends no header', !sent[0].init.headers || Object.keys(sent[0].init.headers).length === 0);
    const lines = (await r.text()).split('\n');
    check('NDJSON type and CORS come back', r.status === 200 && hasCors(r) && r.headers.get('content-type') === 'application/x-ndjson');
    check('an upstream attachment url moves to the relay origin', JSON.parse(lines[0]).attachment.url === RELAY + '/file/abc123.txt', lines[0]);
    check('a line that does not parse is untouched', lines[1] === 'not json {');
    check('a line with no attachment is untouched', lines[2] === JSON.stringify({ event: 'message', message: 'plain' }));
    check('a foreign-origin attachment url is left alone', JSON.parse(lines[3]).attachment.url === 'https://evil.example/file/abc.txt');
    r = await call('GET', '/' + TOPIC + '/json?poll=1', {}, () => new Response('', { status: 429 }));
    check('upstream 429 on a poll passes through', r.status === 429 && hasCors(r));

    // --- file --------------------------------------------------------------
    console.log('file');
    let pulled = 0;
    const stream = new ReadableStream({ pull(c) { pulled++; if (pulled > 3) c.close(); else c.enqueue(new TextEncoder().encode('chunk' + pulled)); } });
    r = await call('GET', '/file/abc123.txt', {}, () => new Response(stream, { status: 200, headers: { 'Content-Type': 'text/plain', 'Content-Length': '18' } }));
    check('a file goes to /file/<name> upstream', sent.length === 1 && sent[0].url === 'https://ntfy.sh/file/abc123.txt');
    check('the body is handed on as a stream, not read first', pulled <= 1, 'pulled ' + pulled);
    check('the file comes back whole with CORS', (await r.text()) === 'chunk1chunk2chunk3' && hasCors(r) && r.headers.get('content-type') === 'text/plain');
    // the file's timer stops with the headers: it must not abort a body still streaming
    const realSet = globalThis.setTimeout, realClear = globalThis.clearTimeout, set = [], cleared = [];
    globalThis.setTimeout = (f, ms) => { const t = realSet(f, ms); set.push(t); return t; };
    globalThis.clearTimeout = (t) => { cleared.push(t); realClear(t); };
    r = await call('GET', '/file/abc123.txt', {}, () => new Response('x'));
    const fileSignal = sent[0].init.signal;
    globalThis.setTimeout = realSet;
    globalThis.clearTimeout = realClear;
    check('a file request has an abort signal', fileSignal instanceof AbortSignal && !fileSignal.aborted);
    check('the file timer is cleared once the headers are in', set.length === 1 && cleared.includes(set[0]), set.length + ' set, ' + cleared.length + ' cleared');
    r = await call('GET', '/file/abc123.txt', {}, () => new Response('gone', { status: 404 }));
    check('a file upstream 404 passes through', r.status === 404 && hasCors(r));

    // --- OPTIONS and failures --------------------------------------------------
    console.log('options and failures');
    for (const p of ['/' + TOPIC, '/' + TOPIC + '/json', '/file/abc', '/whatever']) {
        r = await call('OPTIONS', p);
        check('OPTIONS ' + p.replace(TOPIC, '<topic>') + ' is 204 with CORS', r.status === 204 && hasCors(r) && /POST/.test(r.headers.get('access-control-allow-methods')) && /content-type/i.test(r.headers.get('access-control-allow-headers')) && sent.length === 0);
    }
    r = await call('POST', '/' + TOPIC, { body: 'x' }, () => { throw new TypeError('fetch failed'); });
    let j = await r.json();
    check('a post whose upstream throws is 502 JSON with CORS', r.status === 502 && hasCors(r) && typeof j.error === 'string');
    r = await call('GET', '/' + TOPIC + '/json?poll=1', {}, () => { throw new Error('boom'); });
    check('a poll whose upstream throws is 502 with CORS', r.status === 502 && hasCors(r));
    r = await call('GET', '/file/abc', {}, () => { const e = new Error('t'); e.name = 'TimeoutError'; throw e; });
    check('a file that times out is 502 with CORS', r.status === 502 && hasCors(r));
    r = await call('POST', '/' + TOPIC, { body: 'x' });
    check('every upstream request carries a timeout signal', sent[0].init.signal instanceof AbortSignal);

    // --- the store ---------------------------------------------------------
    console.log('store: no binding');
    const DID = 'abcdefghij';
    const keepPath = '/' + TOPIC + '/keep?title=' + DID;
    r = await call('POST', keepPath, { body: 'chatq3d.x' });
    check('with no binding the keep route is 404, nothing upstream, CORS', r.status === 404 && sent.length === 0 && hasCors(r));
    r = await call('GET', '/' + TOPIC + '/json?poll=1&since=1&title=' + DID);
    check('with no binding a titled poll goes to ntfy.sh', sent.length === 1 && sent[0].url === 'https://ntfy.sh/' + TOPIC + '/json?poll=1&since=1&title=' + DID);
    r = await call('GET', '/file/keep' + '0'.repeat(28));
    check('with no binding every file name goes to ntfy.sh', sent.length === 1 && sent[0].url === 'https://ntfy.sh/file/keep' + '0'.repeat(28));

    if (!sqlite) {
        console.log('store block skipped: this Node has no node:sqlite');
    } else {
        const html = fs.readFileSync(path.join(__dirname, '..', 'docs', 'reply.html'), 'utf8');
        const B = new Function('crypto', 'TextEncoder', 'btoa', 'atob', 'URL', markedBlock(html, 'crypto') + '\n' + markedBlock(html, 'logic') + '\n' + markedBlock(html, 'board') + '\nreturn ChatqBoard;')(globalThis.crypto, TextEncoder, btoa, atob, URL);
        const d1 = fakeD1();
        const env = { KEEP: d1 };
        const keep = (body, p, init) => call('POST', p || keepPath, Object.assign({ body }, init), null, env);
        // the poll as the page asks it
        const poll = async (since, did, topic) => {
            const res = await call('GET', B.pollUrl(RELAY, topic || TOPIC, since, did || DID).slice(RELAY.length), {}, () => new Response('', { status: 200 }), env);
            const text = await res.text();
            return { res, text, msgs: B.parseFeed(text), upstream: sent.length };
        };
        const count = (topic) => d1.db.prepare('SELECT COUNT(*) AS n FROM kept2 WHERE topic = ?').get(topic || TOPIC).n;
        const age = (seconds) => d1.db.prepare('UPDATE kept2 SET time = time - ?').run(seconds);
        const start = Math.floor(Date.now() / 1000) - 60;

        console.log('store: keep and poll');
        let p = await poll(start);
        check('a poll before anything was kept (no table) goes to ntfy.sh', p.upstream === 1 && p.res.status === 200);

        r = await keep('chatq3d.first');
        j = await r.json();
        check('a keep is 200 JSON with an id, CORS, nothing to ntfy.sh', r.status === 200 && hasCors(r) && sent.length === 0 && /^keep[0-9a-f]{28}$/.test(j.id), r.status + ' ' + JSON.stringify(j));
        check('the id is a file name the worker takes, and no 12-character one', /^[A-Za-z0-9]{1,32}(\.[A-Za-z0-9]{1,8})?$/.test(j.id) && j.id.length === 32);
        const row = d1.db.prepare('SELECT * FROM kept2').get();
        check('the row is written before the answer', row.id === j.id && row.topic === TOPIC && row.title === DID && row.body === 'chatq3d.first' && row.time >= start);
        const second = (await (await keep('chatq3d.second')).json()).id;
        check('each row has its own id', second !== j.id);

        p = await poll(start);
        check('the poll answers from the store, ntfy.sh not called', p.upstream === 0 && p.res.status === 200 && hasCors(p.res) && /ndjson/.test(p.res.headers.get('content-type')));
        check('the page\'s parseFeed reads them, oldest first', p.msgs.length === 2 && p.msgs[0].message === 'chatq3d.first' && p.msgs[1].message === 'chatq3d.second', p.text);
        const m0 = p.msgs[0] || {};
        check('a line is shaped as ntfy\'s', m0.id === j.id && m0.event === 'message' && m0.topic === TOPIC && m0.title === DID && m0.expires === m0.time + 43200 && !m0.attachment, JSON.stringify(m0));
        p = await poll(start + 3600);
        check('nothing since the time asked for: ntfy.sh', p.upstream === 1 && p.msgs.length === 0);
        p = await poll(start, 'zzzzzzzzzz');
        check('a title with no row: ntfy.sh', p.upstream === 1);
        p = await poll(start, DID, topicOf());
        check('another topic sees none of them: ntfy.sh', p.upstream === 1);
        p = await poll('all');
        check('a since that is not all digits: ntfy.sh', p.upstream === 1);
        r = await call('GET', '/' + TOPIC + '/json?poll=1&since=1', {}, null, env);
        check('a poll with no title: ntfy.sh', sent.length === 1);

        console.log('store: a poll of the store alone');
        const alone = async (since, did, e) => {
            const res = await call('GET', B.pollUrl(RELAY, TOPIC, since, did, true).slice(RELAY.length), {}, () => new Response('', { status: 200 }), e || env);
            const text = await res.text();
            return { res, text, msgs: B.parseFeed(text), upstream: sent.length };
        };
        p = await alone(start, DID);
        check('kept=1 with rows: the page knows it for the store\'s, and reads the same messages', p.upstream === 0 && B.keptAnswer(p.text) && p.msgs.length === 2 && p.msgs.every((m) => B.isKept(m.id)), p.text);
        p = await alone(start, 'zzzzzzzzzz');
        check('kept=1 with none: the store\'s all the same, no message, ntfy.sh not asked', p.upstream === 0 && p.res.status === 200 && hasCors(p.res) && B.keptAnswer(p.text) && p.msgs.length === 0, p.text);
        p = await alone(start, DID, {});
        check('kept=1 with no store bound: ntfy.sh, and the page can tell', p.upstream === 1 && !B.keptAnswer(p.text));
        p = await alone(start, DID, { KEEP: { prepare: () => { throw new Error('down'); } } });
        check('kept=1 with D1 failing: ntfy.sh, and the page can tell', p.upstream === 1 && !B.keptAnswer(p.text));
        p = await poll(start);
        check('a poll without it has no such line', !B.keptAnswer(p.text));

        console.log('store: what is refused');
        for (const bad of ['/' + TOPIC + '/keep', '/' + TOPIC + '/keep?title=', '/' + TOPIC + '/keep?title=abc', '/' + TOPIC + '/keep?title=ABCDEFGHIJ',
            '/' + TOPIC + '/keep?title=abcdefghi1', '/' + TOPIC + '/keep?title=abcdefghijk', '/mytopic/keep?title=' + DID, '/' + TOPIC + '/keep/x?title=' + DID]) {
            const before = count();
            r = await keep('x', bad);
            check('POST ' + bad.replace(TOPIC, '<topic>') + ' is 404, not stored', r.status === 404 && sent.length === 0 && hasCors(r) && count() === before, r.status + ' sent ' + sent.length);
        }
        r = await call('GET', keepPath, {}, null, env);
        check('GET on the keep route is 404', r.status === 404 && sent.length === 0);

        console.log('store: size');
        let n = count();
        r = await keep('x'.repeat(1900000));
        check('a body at the keep cap is taken', r.status === 200 && count() === n + 1);
        r = await keep('x'.repeat(1900001));
        check('a body over the keep cap is 413, not stored', r.status === 413 && hasCors(r) && sent.length === 0 && count() === n + 1);
        r = await keep(streamOf([900000, 900000, 100001]), keepPath, { duplex: 'half' });
        check('a stream over the keep cap is 413, not stored', r.status === 413 && count() === n + 1);
        r = await keep('x', keepPath, { headers: { 'Content-Length': '1900001' } });
        check('a declared length over the cap is 413', r.status === 413 && count() === n + 1);
        r = await call('POST', '/' + TOPIC, { body: 'x'.repeat(4501) }, null, env);
        check('the plain post keeps its own cap of 4500', r.status === 413 && sent.length === 0);
        r = await call('POST', '/' + TOPIC, { body: 'x' }, null, env);
        check('the plain post still goes to ntfy.sh, nothing kept', r.status === 200 && sent.length === 1 && count() === n + 1);

        console.log('store: what the phone sends');
        const upEnv = { KEEP: fakeD1() }, upTopic = topicOf();
        const upRows = () => upEnv.KEEP.db.prepare("SELECT count(*) AS n FROM kept2 WHERE title = 'up'").get().n;
        const send = (body, topic) => call('POST', '/' + (topic || upTopic), { body }, null, upEnv);
        const listen = async (since, topic) => {
            r = await call('GET', '/' + (topic || upTopic) + '/up?since=' + (since || ''), {}, null, upEnv);
            return (await r.text()).split('\n').filter(Boolean).map((l) => JSON.parse(l));
        };
        r = await send('early');
        check('before any PC asked here, a post goes to ntfy.sh', r.status === 200 && sent.length === 1);
        let ups = await listen();
        check('a PC that asks and has nothing gets an empty 200 with CORS, ntfy.sh not asked', r.status === 200 && ups.length === 0 && hasCors(r) && sent.length === 0);
        r = await send('one');
        check('then a post is kept, ntfy.sh not sent to', r.status === 200 && hasCors(r) && sent.length === 0 && upRows() === 1);
        const longUp = 'chatq3c.' + 'z'.repeat(4400);
        await send(longUp);
        ups = await listen();
        check('the PC gets them oldest first, whole, as ntfy\'s lines with ids the PC takes', ups.map((u) => u.message).join() === 'one,' + longUp && ups.every((u) => u.event === 'message' && /^keep[0-9a-f]{28}$/.test(u.id)), JSON.stringify(ups).slice(0, 200));
        check('asked on from the first, only the second', (await listen(ups[0].id)).map((u) => u.id).join() === ups[1].id);
        check('asked on from the last, none', (await listen(ups[1].id)).length === 0);
        check('asked on from a row that is gone, all of them', (await listen('keep' + '0'.repeat(28))).length === 2);
        check('another topic sees none', (await listen('', topicOf())).length === 0);
        r = await send('other', topicOf());
        check('a topic no PC asked for goes to ntfy.sh', sent.length === 1 && upRows() === 2);
        upEnv.KEEP.db.exec('UPDATE heard SET time = time - 3601');
        r = await send('late');
        check('a PC that has not asked for an hour: ntfy.sh', r.status === 200 && sent.length === 1 && upRows() === 2);
        await listen();
        upEnv.KEEP.db.exec("CREATE TRIGGER noup BEFORE INSERT ON kept2 BEGIN SELECT RAISE(ABORT, 'full'); END");
        r = await send('full');
        check('a row that cannot be written: ntfy.sh', r.status === 200 && sent.length === 1 && upRows() === 2);
        upEnv.KEEP.db.exec('DROP TRIGGER noup');
        upEnv.KEEP.db.exec('UPDATE kept2 SET time = time - 43201');
        check('a row 12 hours old is not given', (await listen()).length === 0);
        r = await call('GET', '/' + upTopic + '/up', {}, null, {});
        check('with no binding the route is 404, nothing upstream', r.status === 404 && sent.length === 0 && hasCors(r));
        r = await call('GET', '/' + upTopic + '/up', {}, null, { KEEP: { prepare: () => { throw new Error('down'); }, batch: async () => { throw new Error('down'); } } });
        check('D1 failing is 503 with CORS', r.status === 503 && hasCors(r));

        console.log('store: a large body');
        d1.db.exec('DELETE FROM kept2');
        await keep('a'.repeat(3900));
        const big = 'chatq3d.' + 'b'.repeat(200000);
        const bigId = (await (await keep(big)).json()).id;
        p = await poll(start);
        const inline = p.msgs[0] || {}, m = p.msgs[1] || {}, att2 = m.attachment || {};
        check('3900 characters stay in the line', inline.message === 'a'.repeat(3900) && !inline.attachment);
        check('over 3900 it is an attachment, the line short', m.message === 'chatq' && att2.url === RELAY + '/file/' + bigId && att2.size === big.length && att2.expires === m.time + 43200 && !!att2.name && p.text.length < 10000, JSON.stringify(m));
        check('the page\'s attachmentCheck takes it', B.attachmentCheck(RELAY, att2, Date.now()) === 'ok', B.attachmentCheck(RELAY, att2, Date.now()));
        check('and calls it gone past its expiry', B.attachmentCheck(RELAY, att2, (att2.expires + 1) * 1000) === 'gone');
        r = await call('GET', att2.url.slice(RELAY.length), {}, null, env);
        check('/file/ serves it whole from the store, with CORS', r.status === 200 && hasCors(r) && sent.length === 0 && (await r.text()) === big);
        r = await call('GET', '/file/keep' + '0'.repeat(28), {}, null, env);
        check('a kept id that is not there is 404, ntfy.sh not asked', r.status === 404 && hasCors(r) && sent.length === 0);
        for (const name of ['abc123.txt', 'AbCd1234EfGh.bin', 'keep' + '0'.repeat(27), 'keep' + '0'.repeat(28) + '.txt']) {
            r = await call('GET', '/file/' + name, {}, null, env);
            check('/file/' + name + ' goes to ntfy.sh', sent.length === 1 && sent[0].url === 'https://ntfy.sh/file/' + name);
        }

        console.log('store: expiry');
        age(43200);
        p = await poll(1);
        check('a row 12 hours old is not served to a poll: ntfy.sh', p.upstream === 1);
        r = await call('GET', '/file/' + bigId, {}, null, env);
        check('nor by /file/: 404', r.status === 404 && sent.length === 0);
        const other = topicOf();
        await keep('x', '/' + other + '/keep?title=' + DID);
        check('the next insert, on any topic, deletes it', count() === 0 && count(other) === 1);
        age(43100);
        p = await poll(1, DID, other);
        check('a row short of 12 hours is still served', p.upstream === 0 && p.msgs.length === 1);

        console.log('store: the cap per topic');
        d1.db.exec('DELETE FROM kept2');
        await keep('x', '/' + other + '/keep?title=' + DID);
        for (let i = 0; i < 203; i++) await keep('m' + i);
        const bodies = d1.db.prepare('SELECT body FROM kept2 WHERE topic = ? ORDER BY rowid').all(TOPIC).map((x) => x.body);
        check('a topic keeps its newest 200', bodies.length === 200 && bodies[0] === 'm3' && bodies[199] === 'm202', bodies.length + ' ' + bodies[0]);
        check('another topic\'s rows are not counted or dropped', count(other) === 1);

        console.log('store: the caps over all topics');
        const sizes = () => d1.db.prepare('SELECT COUNT(*) AS n, SUM(size) AS bytes, MIN(rowid) AS low FROM kept2').get();
        const plant = d1.db.prepare('INSERT INTO kept2 (id, topic, title, time, size, body) VALUES (?, ?, ?, ?, ?, ?)');
        // size as given, the body short: the cap goes by size
        const fill = (rows, size) => { d1.db.exec('DELETE FROM kept2'); for (let i = 0; i < rows; i++) plant.run('p' + i, topicOf(), DID, start, size, 'b'); };
        fill(1999, 1);
        await keep('x');
        check('2,000 rows over all are kept', sizes().n === 2000);
        const low = sizes().low;
        await keep('y');
        check('one more puts the oldest out', sizes().n === 2000 && sizes().low === low + 1);
        fill(100, 2000000);
        await keep('0123456789');
        check('over 200 MB the oldest go until it fits, the new one kept', sizes().n === 100 && sizes().bytes === 99 * 2000000 + 10, JSON.stringify(sizes()));
        p = await poll(start);
        check('and it is served', p.upstream === 0 && p.msgs.length === 1 && p.msgs[0].message === '0123456789');
        d1.db.exec('CREATE TABLE kept (id TEXT PRIMARY KEY)');
        r = await keep('z');
        check('the first version\'s table is dropped', r.status === 200 && !d1.db.prepare("SELECT 1 FROM sqlite_master WHERE name = 'kept'").get());

        console.log('store: D1 failing');
        const boom = () => { throw new Error('D1_ERROR'); };
        const broken = { KEEP: { prepare: boom, batch: async () => boom() } };
        r = await call('POST', keepPath, { body: 'x' }, null, broken);
        j = await r.json();
        check('a keep is 503 JSON with CORS, nothing to ntfy.sh', r.status === 503 && hasCors(r) && typeof j.error === 'string' && sent.length === 0);
        r = await call('GET', '/' + TOPIC + '/json?poll=1&since=1&title=' + DID, {}, () => new Response('from ntfy', { status: 200 }), broken);
        check('a poll goes to ntfy.sh', r.status === 200 && sent.length === 1 && (await r.text()) === 'from ntfy');
        r = await call('GET', '/file/' + bigId, {}, null, broken);
        check('a kept file is 503 with CORS', r.status === 503 && hasCors(r) && sent.length === 0);
        // the statements reject, not throw, as D1's do
        const rejecting = { KEEP: { prepare: () => { const s = { bind: () => s, all: async () => boom(), first: async () => boom() }; return s; }, batch: async () => boom() } };
        r = await call('GET', '/' + TOPIC + '/json?poll=1&since=1&title=' + DID, {}, null, rejecting);
        check('a poll whose query rejects goes to ntfy.sh', sent.length === 1);
        // a write that fails part way: no 200, and no half of it left
        plant.run('old', topicOf(), DID, 1, 1, 'b');   // for the insert to delete
        const n0 = count();
        d1.db.exec("CREATE TRIGGER no_trim BEFORE DELETE ON kept2 BEGIN SELECT RAISE(ABORT, 'no'); END");
        r = await keep('after');
        check('a failed write is 503 and leaves no row', r.status === 503 && count() === n0);
        d1.db.exec('DROP TRIGGER no_trim');
    }

    // --- live --------------------------------------------------------------
    globalThis.fetch = realFetch;
    if (process.env.CHATQ_RELAY_LIVE === '1') {
        console.log('live (real ntfy.sh)');
        const topic = topicOf(), msg = 'relay-check ' + nodeCrypto.randomBytes(6).toString('hex');
        const lr = await worker.fetch(new Request(RELAY + '/' + topic, {
            method: 'POST', body: msg, headers: { 'Content-Type': 'text/plain', Origin: 'https://example.github.io', 'Sec-Fetch-Site': 'cross-site' }
        }), {}, {});
        const lt = await lr.text();
        check('a post with a foreign Origin through the relay is taken: 200', lr.status === 200 && hasCors(lr), lr.status + ' ' + lt.slice(0, 120));
        // ntfy.sh lets a message be read a few seconds after it is taken: ask again for up to 30 s
        let pr, pt, got = [];
        for (let i = 0; i < 10 && !got.length; i++) {
            if (i) await new Promise((ok) => setTimeout(ok, 3000));
            pr = await worker.fetch(new Request(RELAY + '/' + topic + '/json?poll=1&since=all', { headers: { Origin: 'https://example.github.io' } }), {}, {});
            pt = await pr.text();
            got = pt.split('\n').map((l) => { try { return JSON.parse(l); } catch (e) { return null; } }).filter((m) => m && m.message === msg);
        }
        check('the poll through the relay returns it', pr.status === 200 && got.length === 1, pr.status + ' ' + pt.slice(0, 160));
    } else {
        console.log('live block skipped: set CHATQ_RELAY_LIVE=1 to run it');
    }
    console.log('\n' + (total - failed) + ' of ' + total + ' checks passed');
    process.exit(failed);
})();
