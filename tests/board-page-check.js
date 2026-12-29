// Checks docs/reply.html's side of the PC -> phone channel and the phone's
// board: lifts the page's crypto and board blocks
// out and holds them to tests/fixtures/down-vector.json and
// compose-vector.json - made by Node's own crypto and zlib, as the watcher is
// held to them in native/crates/chatq-send - then drives what the board
// block decides (the answer's blocks, the search, each chat's acts), and last
// the whole page under a small fake DOM, a clock and timers it moves by
// hand, and a fake ntfy server: the board drawn from a sealed answer, a tap,
// an act sealed with the row's handle, the refresh budget, the whole answer
// on an alert's page, and that nothing opened or the raw key is ever kept.
//
//     node tests/board-page-check.js
//
// The exit code is the number of failed checks.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const nodeCrypto = require('crypto');
const { markedBlock, codeOnly, fakeElement, fakeIndexedDb, marksOn } = require(path.join(__dirname, 'page-kit.js'));
const webcrypto = globalThis.crypto || nodeCrypto.webcrypto;
let failed = 0, total = 0;
const check = (name, ok, detail) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (ok || detail === undefined ? '' : '  ' + detail));
};
const root = path.join(__dirname, '..');
// \r\n read as \n: a checkout may give either, and checks below match lines
const html = fs.readFileSync(path.join(root, 'docs', 'reply.html'), 'utf8').replace(/\r\n/g, '\n');
const dv = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'down-vector.json'), 'utf8'));
const cv = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'compose-vector.json'), 'utf8'));
const HANGUL = String.fromCharCode(0xD55C, 0xAE00);

const b64url = (buf) => Buffer.from(buf).toString('base64').replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const unb64 = (s) => Buffer.from(String(s).replace(/-/g, '+').replace(/_/g, '/'), 'base64');
const hmac = (key, msg) => nodeCrypto.createHmac('sha256', key).update(typeof msg === 'string' ? Buffer.from(msg, 'utf8') : msg).digest();
const ABC = 'abcdefghijklmnopqrstuvwxyz234567';
const topicOf = (d) => 'chatq-' + Array.from(hmac(Buffer.from(d), 'chatq-down-topic').subarray(0, 24), (b) => ABC[b % 32]).join('');
// what the PC sends: "chatq3d." + did, the JSON raw-deflated then sealed
// under HMAC(D, "chatq-down:" + did). opt.raw: the bytes as given, no deflate
const sealDown = (d, did, obj, opt) => {
    opt = opt || {};
    const text = typeof obj === 'string' ? obj : JSON.stringify(obj);
    const z = opt.bytes || (opt.raw ? Buffer.from(text, 'utf8') : zlib.deflateRawSync(Buffer.from(text, 'utf8')));
    const k = hmac(Buffer.from(d), 'chatq-down:' + did);
    const iv = nodeCrypto.randomBytes(16);
    const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(k, 'enc'), iv);
    const head = (opt.prefix || 'chatq3d') + '.' + did + '.' + b64url(iv) + '.' + b64url(Buffer.concat([c.update(z), c.final()]));
    return head + '.' + b64url(hmac(hmac(k, 'mac'), head));
};
// what the watcher does with a "chatq3c." message: null for what it drops
const openCompose = (message, d) => {
    const p = String(message).split('.');
    if (p.length !== 5 || p[0] !== 'chatq3c' || !/^[a-z2-7]{10}$/.test(p[1])) return null;
    const k = hmac(Buffer.from(d), 'chatq-phone:' + p[1]);
    const want = hmac(hmac(k, 'mac'), p.slice(0, 4).join('.'));
    const got = unb64(p[4]);
    if (got.length !== want.length || !nodeCrypto.timingSafeEqual(got, want)) return null;
    try {
        const dc = nodeCrypto.createDecipheriv('aes-256-cbc', hmac(k, 'enc'), unb64(p[2]));
        const text = Buffer.concat([dc.update(unb64(p[3])), dc.final()]).toString('utf8');
        return { cid: p[1], text, json: JSON.parse(text) };
    } catch (e) {
        return null;
    }
};
const openAlert = (message, d) => {
    const p = String(message).split('.');
    if (p.length !== 5 || p[0] !== 'chatq1') return null;
    const k = hmac(Buffer.from(d), 'chatq-alert:' + p[1]);
    if (!hmac(hmac(k, 'mac'), p.slice(0, 4).join('.')).equals(unb64(p[4]))) return null;
    const dc = nodeCrypto.createDecipheriv('aes-256-cbc', hmac(k, 'enc'), unb64(p[2]));
    return { aid: p[1], json: JSON.parse(Buffer.concat([dc.update(unb64(p[3])), dc.final()]).toString('utf8')) };
};

// --- the fixtures: still what Node's crypto and zlib make --------------------------
{
    const master = unb64(dv.master);
    check('the down fixture: its topic is Node\'s HMAC of D, and its deflate is zlib\'s of the payload', topicOf(master) === dv.downTopic &&
        zlib.inflateRawSync(unb64(dv.deflated)).toString('utf8') === dv.payload && dv.payload.indexOf(HANGUL) > 0);
    const k = hmac(master, 'chatq-down:' + dv.did);
    const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(k, 'enc'), unb64(dv.iv));
    const head = 'chatq3d.' + dv.did + '.' + dv.iv + '.' + b64url(Buffer.concat([c.update(unb64(dv.deflated)), c.final()]));
    check('the down fixture: k and the message are Node\'s', dv.k === b64url(k) && dv.message === head + '.' + b64url(hmac(hmac(k, 'mac'), head)));
    const o = openCompose(cv.message, master);
    check('the compose fixture opens as the watcher opens it, to the payload exactly', !!o && o.cid === cv.cid && o.text === cv.payload && cv.k === b64url(hmac(master, 'chatq-phone:' + cv.cid)));
}

// --- the page's blocks -----------------------------------------------------------------
const cryptoJs = markedBlock(html, 'crypto'), logicJs = markedBlock(html, 'logic'), boardJs = markedBlock(html, 'board');
check('the board block is marked, once, after the logic block', boardJs !== null && html.indexOf('chatq-board-begin') > html.indexOf('chatq-logic-end'));
check('the board block touches no page: no document, window, location, storage, navigator or fetch',
    boardJs !== null && !/\b(document|window|location|sessionStorage|localStorage|indexedDB|navigator|fetch|XMLHttpRequest)\b/.test(codeOnly(boardJs)));
{
    // the Recent and Older heads: muted in the light look only, the dark look's HUD yellow untouched
    const css = html.replace(/\r\n/g, '\n');
    const lightRule = /@media not all and \(prefers-color-scheme: dark\) \{\s*\.shead\[data-sec="recent"\], \.shead\[data-sec="older"\] \{ color: var\(--muted\); \}\s*\}/.exec(css);
    const darkAt = css.indexOf('@media (prefers-color-scheme: dark) {\n    .title, .card h1, .bhost');
    const outside = lightRule ? css.replace(lightRule[0], '') : css;
    check('the Recent and Older heads are muted in the light look alone: the rule sits in a not-dark media block, nowhere else, before the dark look\'s',
        !!lightRule && darkAt > lightRule.index && !/\.shead\[data-sec="(recent|older)"\][^{]*\{[^}]*color/.test(outside));
    check('and the dark look still sets every head to the HUD yellow', /@media \(prefers-color-scheme: dark\) \{[^@]*?\.shead \{ color: var\(--q-proj\); \}/.test(css.slice(darkAt)));
}
const GLOBALS = ['crypto', 'TextEncoder', 'btoa', 'atob', 'URL'];
const globalsArgs = [webcrypto, TextEncoder, btoa, atob, URL];
let B = null, P = null, C = null;
try {
    const all = new Function(...GLOBALS, (cryptoJs || '') + '\n' + (logicJs || '') + '\n' + (boardJs || '') + '\nreturn { C: ChatqCrypto, P: ChatqPage, B: ChatqBoard };')(...globalsArgs);
    B = all.B; P = all.P; C = all.C;
} catch (e) {
    console.log('  ' + e.message);
}
check('the board block runs on top of the other two, under Node\'s webcrypto', !!B && typeof B.openDown === 'function');

// the watcher's own lists, read from its source: every act the page sends is
// one it takes, and every one it takes is one the page can send
const rs = (...p) => fs.readFileSync(path.join(root, 'native', 'crates', ...p), 'utf8');
const rsState = rs('chatq-core', 'src', 'replystate.rs');
const actsBlock = (/const COMPOSE_ACTS[\s\S]*?\n\};/.exec(rsState) || [''])[0];
const watcherActs = [...actsBlock.matchAll(/^\s+row\("(\w+)"/gm)].map((m) => m[1]).sort();
const rsDown = rs('chatq-send', 'src', 'down.rs');

(async () => {
    if (!B) { finish(); return; }
    const master = new Uint8Array(unb64(dv.master));
    check('the down topic: the fixture\'s, from the raw D and from a key that will not export', (await B.downTopic(master)) === dv.downTopic &&
        (await B.downTopic(await C.phoneKey(new Uint8Array(master)))) === dv.downTopic);
    const od = await B.openDown(master, dv.message, dv.did);
    check('openDown: Node\'s message opens - MAC, AES, the browser\'s own raw inflate, JSON - to the payload exactly', od.ok && JSON.stringify(od.payload) === JSON.stringify(JSON.parse(dv.payload)) &&
        od.payload.parts[0].s === 'yes, commit it ' + HANGUL, JSON.stringify(od));
    const pk = await C.phoneKey(new Uint8Array(master));
    check('and with the kept key, which will not export', (await B.openDown(pk, dv.message, dv.did)).ok);
    const x = { h: 'k3m2qa', id: '1a2b3c4d', text: 'yes, commit it ' + HANGUL };
    check('the compose payload: the spec\'s key order, byte for byte the fixture\'s', B.buildComposePayload('send', B.fieldsFor('send', x), 'AAAAAAAAAAAAAAAAAAAAAA', 1790000000000) === cv.payload);
    const sealed = await B.compose(pk, 'send', x, { cid: cv.cid, iv: new Uint8Array(unb64(cv.iv)), nonce: 'AAAAAAAAAAAAAAAAAAAAAA', ts: 1790000000000 });
    check('compose(): the fixture\'s message, byte for byte, sealed with the kept key', sealed.message === cv.message, sealed.message);
    const fresh = await B.compose(pk, 'board', {});
    const fo = openCompose(fresh.message, master);
    check('a fresh one: a new cid, nonce and time each time, and the watcher opens it', !!fo && fo.cid === fresh.cid && B.idOk(fresh.cid) && fo.json.act === 'board' &&
        Object.keys(fo.json).join() === 'v,act,nonce,ts' && fresh.cid !== (await B.compose(pk, 'board', {})).cid);
    const orders = { send: 'v,act,h,id,text,nonce,ts', new: 'v,act,h,name,text,nonce,ts', now: 'v,act,h,n,nonce,ts', skip: 'v,act,h,n,nonce,ts', read: 'v,act,h,nonce,ts', earlier: 'v,act,h,from,nonce,ts', continue: 'v,act,h,nonce,ts', list: 'v,act,nonce,ts', status: 'v,act,nonce,ts',
        open: 'v,act,h,id,nonce,ts', seen: 'v,act,h,id,nonce,ts', unseen: 'v,act,h,id,nonce,ts', archive: 'v,act,h,id,nonce,ts', delete: 'v,act,h,id,nonce,ts' };
    const wrongOrder = Object.keys(orders).filter((a) => Object.keys(JSON.parse(B.buildComposePayload(a, B.fieldsFor(a, { h: 'abcdef', id: 'x', text: 't', n: 3, name: 'n', from: 1048576 }), 'n', 1))).join() !== orders[a]);
    check('every act\'s fields in the order the watcher reads them', wrongOrder.length === 0, wrongOrder.join());
    // push (notifications) is in the page whether or not the PC's side lists it
    // among the compose acts
    const wantActs = [...new Set(watcherActs.concat('push'))].sort().join();
    check('the page\'s acts are the watcher\'s (COMPOSE_ACTS) and push, both ways', watcherActs.length > 0 && B.ACTS.slice().sort().join() === wantActs, B.ACTS.slice().sort().join() + ' vs ' + wantActs);
    const rsFull = (/if !\[([^\]]*)\]\s*\.iter\(\)\s*\.any\(\|e\| ieq\(event, e\)\)\s*\{\s*return refused\(format!\("a \{event\} alert has no answer to send"/.exec(rsDown) || [])[1] || '';
    check('the events whose alert page asks for the whole answer (FULL_EVENTS) are the ones send_reply_text sends it for - done, needs input, failed and limited, a turn the limit ended',
        B.FULL_EVENTS.join() === 'done,needs input,failed,limited' && rsFull.split(',').map((e) => e.trim().replace(/"/g, '')).join() === B.FULL_EVENTS.join(), B.FULL_EVENTS.join() + ' vs ' + rsFull);
    check('and read, the alert act the page adds, is one the watcher takes', B.ALERT_ACTS.join() === 'read' && actsBlock.includes('row("read"'));
    check('answer is in both ACTS - the board\'s and the alert page\'s', B.ACTS.indexOf('answer') >= 0 && P.ACTS.indexOf('answer') >= 0);
    check('earlier is a board act only, and a pull is a number in the payload, not text', B.ACTS.indexOf('earlier') >= 0 && P.ACTS.indexOf('earlier') < 0 &&
        JSON.parse(B.buildComposePayload('earlier', B.fieldsFor('earlier', { h: 'abcdef', from: 1048576 }), 'n', 1)).from === 1048576);
    // earlier messages: the words, the model of a page, the gesture
    check('earlier: the line under the talk says each state in the spec\'s words', B.EARLIER.idle === 'Earlier messages - pull down, or tap' && B.EARLIER.loading === 'Getting earlier messages\u2026' &&
        B.EARLIER.top === 'Start of the chat.' && B.EARLIER.noanswer === 'No answer from the PC - pull down to try again.' && B.EARLIER.empty === 'Nothing to show in that stretch - pull down for earlier.' &&
        B.EARLIER.nodecomp === B.PANEL.nodecomp && B.EARLIER.refused('that chat is gone') === 'that chat is gone - pull down to try again.');
    const em = B.earlierModel([{ t: 'you', s: 'q' }, { t: 'text', s: 'a' }, { t: 'tool', s: 'Bash ls' }, { t: 'cmp', s: 'Conversation compacted' }, { t: 'note', s: 'n' }, { t: 'text', s: 'b' },
        { t: 'bogus', s: 'x' }, { t: 'text', s: '' }, { t: 'you' }, null, { t: 'you', s: 'r' }]);
    check('earlierModel: a you and a cmp each alone, a run of text, tools and notes one body; a cmp ends a run; what is no part is dropped',
        em.map((k) => k.t + (k.parts ? '(' + k.parts.map((p) => p.t).join('') + ')' : ':' + k.s)).join() === 'you:q,abody(texttool),cmp:Conversation compacted,abody(notetext),you:r' && B.earlierModel(null).length === 0);
    const pw = (o) => B.pullWanted(Object.assign({ dy: 64, atTop: true, keyboard: false, inField: false }, o));
    check('pullWanted: 64 px down at the top, keyboard down, outside a field - and each input false in turn is none',
        pw({}) === true && pw({ dy: 200 }) === true && pw({ dy: 63 }) === false && pw({ dy: -80 }) === false && pw({ atTop: false }) === false && pw({ keyboard: true }) === false && pw({ inField: true }) === false && B.pullWanted(null) === false);

    // --- what openDown refuses -------------------------------------------------------------
    const D = new Uint8Array(nodeCrypto.randomBytes(32)), did = 'klmnopqrst';
    const good = { v: 3, kind: 'ack', ref: did, ok: true, say: 'ok' };
    const why = async (m, d) => (await B.openDown(D, m, d === undefined ? did : d)).why;
    const flip = (m, i) => { const p = m.split('.'); p[i] = (p[i][0] === 'A' ? 'B' : 'A') + p[i].slice(1); return p.join('.'); };
    const ok1 = sealDown(D, did, good);
    check('openDown refuses: another prefix, another did, ref not its did, a changed byte, a key not the phone\'s', (await B.openDown(D, ok1, did)).ok &&
        (await why(sealDown(D, did, good, { prefix: 'chatq3c' }))) === 'format' && (await why(ok1, 'zzzzzzzzzz')) === 'did' &&
        (await why(sealDown(D, did, Object.assign({}, good, { ref: 'abcdefghij' })))) === 'json' && (await why(flip(ok1, 3))) === 'mac' && (await why(flip(ok1, 4))) === 'mac' &&
        (await B.openDown(new Uint8Array(32), ok1, did)).why === 'mac');
    check('openDown refuses: a payload that is not v 3, JSON that is not, bytes that are not raw deflate',
        (await why(sealDown(D, did, Object.assign({}, good, { v: 2 })))) === 'json' && (await why(sealDown(D, did, 'not json'))) === 'json' &&
        (await why(sealDown(D, did, good, { raw: true }))) === 'inflate');
    const bomb = zlib.deflateRawSync(Buffer.alloc(5 * 1024 * 1024, 0x61));
    check('openDown stops a deflate bomb: 5 MB from ' + bomb.length + ' bytes, refused past 4 MB', (await why(sealDown(D, did, null, { bytes: bomb }))) === 'inflate' &&
        (await B.inflateRaw(new Uint8Array(zlib.deflateRawSync(Buffer.from('x'.repeat(1000)))), 100)) === null);
    check('parseFeed: the messages only, oldest first; junk lines dropped', B.parseFeed('{"event":"open"}\nnot json\n{"event":"message","id":"a","message":"m1"}\n\n{"event":"message","id":"b"}').map((m) => m.id).join() === 'a,b');
    check('pollUrl: the down topic, since, and exactly its did as the title', B.pollUrl('https://ntfy.sh', 'chatq-x', 1790000000, 'abcdefghij') === 'https://ntfy.sh/chatq-x/json?poll=1&since=1790000000&title=abcdefghij');
    const att = (x) => Object.assign({ url: 'https://ntfy.sh/file/abc.txt', size: 5000, expires: 1790003600 }, x);
    check('an attachment: only the server\'s own /file/, 2 MB at most, and gone past its expiry',
        B.attachmentCheck('https://ntfy.sh', att(), 1790000000000) === 'ok' && B.attachmentCheck('https://ntfy.sh', att({ url: 'https://evil.example/file/abc.txt' }), 1790000000000) === 'bad' &&
        B.attachmentCheck('https://ntfy.sh', att({ url: 'https://ntfy.sh/other/abc.txt' }), 1790000000000) === 'bad' &&
        B.attachmentCheck('https://ntfy.sh', att({ url: 'http://ntfy.sh/file/abc.txt' }), 1790000000000) === 'bad' &&
        B.attachmentCheck('https://ntfy.sh', att({ size: 3 * 1024 * 1024 }), 1790000000000) === 'bad' && B.attachmentCheck('https://ntfy.sh', att(), 1790009999000) === 'gone');

    // --- the link, the answer's blocks, the search, the acts --------------------------------
    const fr = P.parseFragment('#v=2&a=abcdefgh23&e=done&n=3&c=x&p=claude&j=done&f=1&o=1790000000');
    check('parseFragment: f=1 and o= read; alertFragment keeps them', fr.ok && fr.f.full === true && fr.f.at === 1790000000 &&
        /&f=1&o=1790000000$/.test(P.alertFragment(fr.f)) && P.parseFragment('#v=2&a=abcdefgh23&e=done&o=x').f.at === 0 && P.parseFragment('#v=2&a=abcdefgh23&e=done').f.full === false);
    const md = B.mdBlocks('# Result\nIt is `x = 1` and **bold** here.\n\n```js\nconst a = 1;\n```\n| a | b |\n|---|---|\n- one\n- two');
    check('the answer as blocks: a heading, inline code and bold, a fence (its language word dropped), a table in one block, a list kept as written',
        md.map((b) => b.t).join() === 'h,p,pre,pre,p' && md[0].s === 'Result' && md[1].spans.map((s) => s.t).join() === 'text,code,text,b,text' &&
        md[2].s === 'const a = 1;' && md[3].table === true && md[3].s.split('\n').length === 2 && md[4].spans[0].s === '- one\n- two', JSON.stringify(md));
    const am = B.answerModel([{ t: 'text', s: 'a' }, { t: 'tool', s: 'Bash ls' }, { t: 'tool', s: 'Read x' }, { t: 'text', s: 'b' }, { t: 'tool', s: '1' }, { t: 'tool', s: '2' }, { t: 'tool', s: '3' }, { t: 'note', s: 'limit' }]);
    check('tools: two in a row as lines, three or more folded into one; a note on its own', am.map((b) => b.t).join() === 'p,tool,tool,p,tools,note' && am[4].items.join() === '1,2,3');
    const bk = (parts) => B.bubbleModel(parts).map((b) => b.t === 'msg' ? 'msg(' + b.blocks.map((k) => k.t).join('+') + ')' : b.t).join();
    check('bubbleModel: each paragraph its own bubble, in order', bk([{ t: 'text', s: 'one\n\ntwo\nstill two\n\nthree' }]) === 'msg(p),msg(p),msg(p)' &&
        B.bubbleModel([{ t: 'text', s: 'one\n\ntwo\nstill two' }])[1].blocks[0].spans[0].s === 'two\nstill two', bk([{ t: 'text', s: 'one\n\ntwo\nstill two\n\nthree' }]));
    check('bubbleModel: a heading joins the block right after it; a trailing heading is a bubble of its own',
        bk([{ t: 'text', s: '# Head\nbody\n\nnext' }]) === 'msg(h+p),msg(p)' && bk([{ t: 'text', s: 'text\n\n## End' }]) === 'msg(p),msg(h)' &&
        bk([{ t: 'text', s: '# A\n## B\nbody' }]) === 'msg(h+h+p)' && bk([{ t: 'text', s: '## Code\n```\nx\n```' }]) === 'msg(h+pre)');
    check('bubbleModel: a fence or a table stays whole in one bubble, never split at its blank lines',
        bk([{ t: 'text', s: 'intro\n\n```js\na\n\nb\n```\n\nafter' }]) === 'msg(p),msg(pre),msg(p)' &&
        B.bubbleModel([{ t: 'text', s: '```\na\n\nb\n```' }])[0].blocks[0].s === 'a\n\nb' &&
        bk([{ t: 'text', s: '| a | b |\n|---|---|\n| 1 | 2 |\n\nafter' }]) === 'msg(pre),msg(p)');
    check('bubbleModel: tools and notes sit between the bubbles, three or more tools folded into one',
        bk([{ t: 'text', s: 'a\n\nb' }, { t: 'tool', s: 'Bash ls' }, { t: 'tool', s: 'Read x' }, { t: 'text', s: 'c' }, { t: 'tool', s: '1' }, { t: 'tool', s: '2' }, { t: 'tool', s: '3' }, { t: 'note', s: 'limit' }]) ===
        'msg(p),msg(p),tool,tool,msg(p),tools,note' && B.bubbleModel([{ t: 'tool', s: '1' }, { t: 'tool', s: '2' }, { t: 'tool', s: '3' }, { t: 'text', s: 'z' }])[0].items.join() === '1,2,3' &&
        B.bubbleModel([{ t: 'note', s: 'limit' }])[0].s === 'limit');
    check('bubbleModel: a part with no blocks makes nothing; the split is per part, so a heading never joins the next part\'s paragraph',
        bk([{ t: 'text', s: '' }, { t: 'text', s: ' \n\n  ' }, { t: 'text' }, null]) === '' && bk([{ t: 'text', s: '# H' }, { t: 'text', s: 'para' }]) === 'msg(h),msg(p)' &&
        bk(undefined) === '');
    check('bubbleModel and answerModel: the same tools and notes, answerModel unchanged',
        B.answerModel([{ t: 'text', s: 'a\n\nb' }]).map((b) => b.t).join() === 'p,p' && B.answerModel([{ t: 'tool', s: '1' }, { t: 'tool', s: '2' }, { t: 'tool', s: '3' }])[0].t === 'tools');
    check('Copy copies the text, a tool as "-> ..."', B.answerText([{ t: 'text', s: 'a' }, { t: 'tool', s: 'Bash ls' }]) === 'a\n\n-> Bash ls');
    check('bubbleModel: what the user answered Claude\'s question is one "you" item with its lines whole, between the bubbles; an empty one makes nothing',
        bk([{ t: 'text', s: 'a' }, { t: 'you', s: 'x, y\nmy own words' }, { t: 'text', s: 'b' }, { t: 'you', s: '' }]) === 'msg(p),you,msg(p)' &&
        B.bubbleModel([{ t: 'you', s: 'x, y\nmy own words' }])[0].s === 'x, y\nmy own words' && B.answerModel([{ t: 'you', s: 'x' }])[0].t === 'you');
    const rows = [{ t: 'Parser ' + HANGUL + ' rewrite', f: 'parser' }, { t: 'Radar viewer', f: 'as_viewer' }, { t: 'Docs', f: 'proj_AS-BW' }];
    const nfd = HANGUL.normalize('NFD');
    check('search: every word in any order, over title and folder, Hangul NFC or NFD, case aside',
        B.filterRows(rows, 'rewrite parser').length === 1 && B.filterRows(rows, nfd).length === 1 && B.filterRows(rows, 'RADAR').length === 1 &&
        B.filterRows(rows, 'as-bw').length === 1 && B.filterRows(rows, 'radar docs').length === 0 && B.filterRows(rows, '  ').length === 3);
    const acts = (type, row, b) => B.chatActions(type, row, b || {}).map((a) => a.act).join();
    check('a chat\'s acts: a queued job Send now and Skip, running Stop, needs input Continue, Allow, Skip, failed Retry, Skip; the last answer',
        acts('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s: 'queued' }] }) === 'now,skip,read' && acts('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s: 'running' }] }) === 'stop,read' &&
        acts('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s: 'needs-input', p: 'claude' }] }) === 'retry,allow,skip,read' &&
        acts('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s: 'needs-input', p: 'codex' }] }) === 'retry,skip,read' &&
        acts('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s: 'failed' }] }) === 'retry,skip,read');
    check('no chat act asks for a second tap any more: none has a confirm field - a pick, then the one Send, are the two taps',
        ['queued', 'running', 'needs-input', 'failed'].every((s) => B.chatActions('open', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 1, s, p: 'claude' }] }, {}).every((a) => !('confirm' in a))) &&
        B.chatActions('cut', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 4, s: 'queued', k: 'continue' }] }, {}).every((a) => !('confirm' in a)));
    check('cut off: Continue at reset with nothing queued; Don\'t continue for its continue', acts('cut', { h: 'aaaaaa', jobs: [] }) === 'continue,read' &&
        B.chatActions('cut', { h: 'aaaaaa', jobs: [{ h: 'jjjjjj', n: 4, s: 'queued', k: 'continue' }] }).map((a) => a.label).join('|') === 'Send now|Don\'t continue|Read the last answer');
    const bb = { open: [{ h: 'cccccc', id8: '1a2b3c4d', t: 'Parser' }] };
    check('a queue row: its job\'s acts, and its chat\'s last answer when the board shows the chat', acts('queue', { h: 'jjjjjj', n: 7, s: 'queued', id8: '1a2b3c4d' }, bb) === 'now,skip,read' &&
        acts('queue', { h: 'jjjjjj', n: 7, s: 'queued', id8: 'ffffffff' }, bb) === 'now,skip');
    const secs = B.sections({ open: [{ state: 'idle' }, { state: 'waiting' }, { state: 'busy' }], cut: [{}], queue: [{ n: 1 }], recent: [{}] });
    check('the sections after the projects: the queue and recent, an empty one left out - open and cut-off chats are no sections', secs.map((s) => s.key).join() === 'queue,recent' &&
        B.sections({ open: [{ state: 'idle' }], cut: [{}] }).length === 0);
    // the open and cut-off chats by project (g, else f, else none), the
    // groups by their most urgent chat, the chats waiting, working, cut, idle
    const pj = (b, q) => B.projects(b, q).map((g) => (g.only ? '+' : '') + g.name + '[' + g.rows.map((c) => c.sec + ':' + (c.row.t || '')).join(',') + ']').join(' ');
    const pb = {
        open: [{ t: 'i1', f: 'alpha', g: 'd:/w/alpha', state: 'idle' }, { t: 'b1', f: 'beta', g: 'd:/w/beta', state: 'busy' }, { t: 'w1', f: 'alpha', g: 'd:/w/alpha', state: 'waiting' },
            { t: 'b2', f: 'alpha', g: 'd:/w/alpha', state: 'busy' }, { t: 'n1', state: 'idle' }, { t: 'f1', f: 'fold', state: 'idle' }, { t: 'f2', f: 'fold', state: 'waiting' }],
        cut: [{ t: 'c1', f: 'beta', g: 'd:/w/beta' }, { t: 'c2', f: 'alpha', g: 'd:/w/alpha' }],
        windows: [{ n: 'empty', g: 'd:/w/empty' }, { n: 'alpha', g: 'd:/w/alpha' }, { n: 'empty', g: 'd:/w/empty' }, { n: 'other', g: 'd:/w/other' }]
    };
    check('projects: one group per folder, headed by the project\'s name; its chats waiting, working, cut, idle (stable within a state); the groups by their most urgent chat',
        pj(pb, '') === 'alpha[waiting:w1,working:b2,cut:c2,idle:i1] fold[waiting:f2,idle:f1] beta[working:b1,cut:c1] OTHER[idle:n1] +empty[] +other[]', pj(pb, ''));
    check('projects: a window on a folder with chats is no header of its own; one with none a header with no rows, once; no sections for a board with neither',
        B.projects(pb, '').filter((g) => g.only).map((g) => g.key).join() === 'd:/w/empty,d:/w/other' && B.projects({}, '').length === 0 && B.projects({ open: [], cut: [] }, '').length === 0 &&
        pj({ windows: [{ n: 'solo', g: 'k' }] }, '') === '+solo[]');
    check('projects: a chat with no g falls back to its f, with neither to OTHER; a cut-off chat of the same folder joins its group; an unknown state is dropped',
        B.projects({ open: [{ t: 'x', f: 'p', state: 'idle' }, { t: 'y', f: 'p', g: '', state: 'busy' }, { t: 'z', state: 'weird' }] }, '').length === 1 &&
        pj({ open: [{ t: 'x', f: 'p', state: 'idle' }, { t: 'y', f: 'p', g: '', state: 'busy' }, { t: 'z', state: 'weird' }] }, '') === 'p[working:y,idle:x]');
    check('projects: search keeps a group for the chats that match, only those; a window by its name; a window whose folder has chats stays out whatever the search says',
        pj(pb, 'b1') === 'beta[working:b1]' && pj(pb, 'empty') === '+empty[]' && pj(pb, 'alpha') === 'alpha[waiting:w1,working:b2,cut:c2,idle:i1]' &&
        pj(pb, 'nothing like it') === '' && pj(pb, 'c1 beta') === 'beta[cut:c1]');
    check('a row\'s quest sign by section: working a yellow !, waiting and cut off red, recent done, the rest dim',
        ['working', 'waiting', 'cut', 'recent', 'queue', 'idle', 'older', 'folder'].map((k) => B.rowSign(k)).join() === 'work,red,red,done,dim,dim,dim,dim');
    check('rowView: the folder is the project line, apart from the place and the rest of the sub',
        B.rowView('open', { t: 'T', f: 'parser', where: 'terminal', state: 'waiting', what: 'permission (Bash)' }, Date.now()).proj === 'parser' &&
        B.rowView('open', { t: 'T', f: 'parser', where: 'terminal', state: 'waiting', what: 'permission (Bash)' }, Date.now()).sub === 'terminal \u00b7 permission (Bash)' &&
        B.rowView('queue', { n: 3, t: 'T', f: 'qf', p: 'codex', k: 'continue', s: 'queued' }, Date.now()).proj === 'qf' &&
        B.rowView('queue', { n: 3, t: 'T', f: 'qf', p: 'codex', k: 'continue', s: 'queued' }, Date.now()).sub === 'codex \u00b7 continue' &&
        B.rowView('open', { t: 'T' }, Date.now()).proj === '');
    const quietNow = Date.parse('2026-01-02T12:00:00Z');
    const quietView = B.rowView('open', { t: 'T', state: 'busy', quiet: '2026-01-02T11:46:00Z', jobs: [] }, quietNow);
    check('rowView: a chat gone quiet takes a chip saying for how long, any other none',
        quietView.chips.length === 1 && quietView.chips[0].text === 'quiet 14m' && quietView.chips[0].tone === 'waiting' &&
        B.rowView('open', { t: 'T', state: 'busy' }, quietNow).chips.length === 0,
        JSON.stringify(quietView.chips));
    const quietRun = B.rowView('queue', { n: 3, t: 'T', s: 'running', e: 'running now', quiet: '2026-01-02T11:46:00Z' }, quietNow);
    check('rowView: a run gone quiet takes the same chip in the queue, before what it is doing; one that has not, none',
        quietRun.chips.map((c) => c.text + ':' + c.tone).join() === 'quiet 14m:waiting,running now:' + B.rowView('queue', { n: 3, s: 'running' }, quietNow).chips[0].tone &&
        B.rowView('queue', { n: 3, t: 'T', s: 'running', e: 'running now' }, quietNow).chips.length === 1,
        JSON.stringify(quietRun.chips));
    // the PC's list (act list) under the board, as Older chats
    const lst = { chats: [{ h: 'aaaaaa', id: '1a2b3c4d', p: 'claude', t: 'on the board' }, { h: 'bbbbbb', id: '5e6f7a8b', p: 'codex', t: 'Codex thread', f: 'svc', m: 'workspace-write', mc: true, known: true, live: '', q: 2, ni: 0 },
        { h: 'cccccc', id: '9a8b7c6d', p: 'claude', t: 'Old', m: 'acceptEdits', known: false, live: 'busy', ni: 12 }, { id: 'nohandle' }], more: 40 };
    const ol = B.olderRows(bb, lst);
    const olSecs = B.sections(bb, lst).map((s) => s.key).join();
    check('older chats: the list\'s, after Recent - none the board shows, none without a handle', olSecs === 'older' && ol.map((r) => r.h).join() === 'bbbbbb,cccccc' && ol[0].id8 === '5e6f7a8b' &&
        B.sections(bb, null).length === 0, olSecs + ' / ' + ol.map((r) => r.h).join());
    const cxv = B.rowView('older', ol[0], Date.now());
    check('an older chat: its folder and provider, its jobs as chips; its own mode once capped, else the cap; where a message goes',
        cxv.sub === 'codex' && cxv.proj === 'svc' && cxv.chips.map((c) => c.text).join() === '2 queued' && B.modeText({ cap: 'acceptEdits' }, false, ol[0]) === 'workspace-write (phone\'s limit)' &&
        B.modeText({ cap: 'acceptEdits' }, false, ol[1]) === 'at most acceptEdits' && B.stateLine('older', ol[0]) === 'a message goes after the 2 queued for it' &&
        /^#12 needs input - a message does not answer it/.test(B.stateLine('older', ol[1])) && B.rowView('older', ol[1], Date.now()).sub === 'working',
        cxv.sub + ' / ' + B.modeText({ cap: 'acceptEdits' }, false, ol[0]) + ' / ' + B.stateLine('older', ol[0]));
    // a queue row whose chat the board has no row of - a Codex job's - says
    // what the job runs in, its m; a chat row found still wins
    const cxq = { h: 'qqqqqq', n: 9, s: 'queued', p: 'codex', id8: 'ffffffff', m: 'read-only' };
    check('a queue row with no chat row: the job\'s own sandbox, not "at most <cap>"; with no m, the cap as before; a chat row found still says its own',
        B.modeText({ cap: 'acceptEdits' }, false, B.chatOfJob(bb, cxq), cxq) === 'read-only' &&
        B.modeText({ cap: 'acceptEdits' }, false, null, { n: 9 }) === 'at most acceptEdits' &&
        B.modeText({ cap: 'acceptEdits' }, false, { m: 'plan', known: true }, cxq) === 'plan',
        B.modeText({ cap: 'acceptEdits' }, false, B.chatOfJob(bb, cxq), cxq));
    // one the PC brought down to the cap (mc) says so, as a chat row does:
    // the view's Retry runs that, not what the job holds
    const cxqc = { h: 'qqqqqr', n: 10, s: 'failed', p: 'codex', id8: 'fffffffe', m: 'workspace-write', mc: true };
    check('a queue row brought down to the cap says the phone\'s limit',
        B.modeText({ cap: 'acceptEdits' }, false, B.chatOfJob(bb, cxqc), cxqc) === 'workspace-write (phone\'s limit)',
        B.modeText({ cap: 'acceptEdits' }, false, B.chatOfJob(bb, cxqc), cxqc));
    check('no cap (keep), or none sent: an unknown mode reads as the chat\'s own',
        B.modeText({ cap: 'keep' }, false, ol[1]) === 'the chat\'s own mode' && B.modeText({}, false, ol[1]) === 'the chat\'s own mode',
        B.modeText({ cap: 'keep' }, false, ol[1]) + ' / ' + B.modeText({}, false, ol[1]));
    check('its acts: the last answer for a Claude, Codex or Antigravity chat - the PC reads it from the transcript of each; none for a provider it has no reader for',
        acts('older', ol[0]) === 'read' && acts('older', ol[1]) === 'read' && acts('older', { h: 'aaaaaa', p: 'Antigravity' }) === 'read' && acts('older', { h: 'aaaaaa', p: 'CODEX' }) === 'read' &&
        acts('older', { h: 'aaaaaa', p: 'gemini' }) === '' && B.hasTalk('') && B.hasTalk(null) && B.hasTalk(' Codex ') && !B.hasTalk('other'));
    // where 'run': a print-mode run - a queued prompt - is no terminal
    const runRow = { h: 'rrrrrr', id8: '7a7a7a7a', t: 'Run', f: 'proj', where: 'run', state: 'busy', jobs: [] };
    check('a chat a queued prompt runs in: "a queued prompt" where a terminal would say terminal, and a message goes after it',
        B.whereText('run') === 'a queued prompt' && B.whereText('terminal') === 'terminal' && B.whereText('bogus') === '' &&
        B.rowView('open', runRow, Date.now()).sub === 'a queued prompt' && B.rowView('open', runRow, Date.now()).proj === 'proj' &&
        B.stateLine('open', runRow) === 'a queued prompt is running in it - a message goes after it' &&
        B.stateLine('open', Object.assign({}, runRow, { jobs: [{ n: 9, s: 'running' }] })) === '#9 is running now - a message goes after it',
        B.rowView('open', runRow, Date.now()).sub + ' / ' + B.stateLine('open', runRow));
    // what the watcher holds a job back for reads as it is, not after "sends"
    const heldBg = { h: 'hhhhhh', id8: '8b8b8b8b', t: 'Held', f: 'proj', where: 'vscode', state: 'idle', jobs: [{ n: 5, s: 'queued', e: 'waits for a background command (since 14:02)', k: 'prompt' }] };
    const heldTab = Object.assign({}, heldBg, { jobs: [{ n: 6, s: 'queued', e: 'waits for you to leave its tab', k: 'continue' }] });
    check('a job held for a background command, or for you to leave its tab: its chip and the chat view say so as they are; a time still "sends"',
        B.rowView('open', heldBg, Date.now()).chips[0].text === '#5 waits for a background command (since 14:02)' &&
        B.stateLine('open', heldBg) === '#5 is queued - waits for a background command (since 14:02)' &&
        B.rowView('open', heldTab, Date.now()).chips[0].text === '#6 waits for you to leave its tab' &&
        B.rowView('open', Object.assign({}, heldBg, { jobs: [{ n: 7, s: 'queued', e: '14:05', k: 'prompt' }] }), Date.now()).chips[0].text === '#7 sends 14:05',
        B.rowView('open', heldBg, Date.now()).chips[0].text + ' / ' + B.stateLine('open', heldBg));
    // a board chat whose own mode the overlay read says it, as the list does;
    // a cut-off says what auto-continue does with it in full (al), its row
    // the overlay's short words (d)
    const cap = { cap: 'acceptEdits' };
    const cutAuto = { h: 'cuauto', id8: '6c6c6c6c', t: 'Cut', f: 'proj', d: 'resets 13:00 \u00b7 by hand', al: 'cut off - resets 13:00 \u00b7 by hand', jobs: [] };
    check('a board chat: its own mode once capped when the PC read it, else the cap; a cut-off\'s auto-continue words in full, its row the reset time',
        B.modeText(cap, false, { m: 'plan', mc: false, known: true }) === 'plan' && B.modeText(cap, false, { m: 'acceptEdits', mc: true, known: true }) === 'acceptEdits (phone\'s limit)' &&
        B.modeText(cap, false, { state: 'idle' }) === 'at most acceptEdits' &&
        B.stateLine('cut', cutAuto) === 'cut off - resets 13:00 \u00b7 by hand - a message goes after the reset' &&
        B.stateLine('cut', { d: 'cut off - resets 13:00', jobs: [] }) === 'cut off - resets 13:00 - a message goes after the reset' &&
        B.rowView('cut', cutAuto, Date.now()).sub === '' && B.rowView('cut', cutAuto, Date.now()).cut === '13:00 \u00b7 by hand' && B.rowView('cut', cutAuto, Date.now()).proj === 'proj' && acts('cut', cutAuto) === 'continue,read',
        B.stateLine('cut', cutAuto) + ' / ' + B.rowView('cut', cutAuto, Date.now()).cut);
    // the mark is for a chat that works or was cut off, and no other state
    const said = (type, row) => { const m = B.stateMark(type, Object.assign({ jobs: [] }, row)); return [m.mark, m.words, m.text].join('|'); };
    const marks = [said('open', { state: 'busy' }), said('older', { live: 'busy' }), said('cut', {}), said('cut', { d: 'cut off - resets 13:00' }), said('cut', cutAuto),
        said('cut', { d: '529 - waits for Claude' }), said('open', { state: 'waiting' }), said('open', { where: 'run' }), said('open', { state: 'idle' }), said('cut', { jobs: [{ n: 9, s: 'running' }] })];
    check('the line\'s mark: run for a chat that works, cut for a cut off one, named with the words it replaces, what auto-continue does after it; every other state stays words',
        marks.join('\n') === ['run|working now - a message|goes when this turn ends', 'run|working now - a message|goes when this turn ends',
            'cut|cut off - a message|goes after the reset', 'cut|cut off|resets 13:00 - a message goes after the reset',
            'cut|cut off|resets 13:00 \u00b7 by hand - a message goes after the reset', '||529 - waits for Claude - a message goes after the reset',
            '||waits on you at the PC - a message goes once that is answered there', '||a queued prompt is running in it - a message goes after it',
            '||goes in now, closes its tab', '||#9 is running now - a message goes after it'].join('\n'), marks.join(' / '));
    const cutOf = (d) => { const v = B.rowView('cut', { d, where: 'vscode', jobs: [] }, Date.now()); return v.sub + '|' + v.cut; };
    const cuts = ['cut off - resets 02:10', 'resets Mon 13:00', 'cut off - limit over', '529 - waits for Claude', 'cut off - VS Code ran out of memory', 'limit over \u00b7 never'].map(cutOf);
    check('a cut off row: a reset\'s time stands apart, for the cut icon; what has no time stays in words',
        cuts.join(' / ') === 'VS Code|02:10 / VS Code|Mon 13:00 / VS Code \u00b7 cut off - limit over| / VS Code \u00b7 529 - waits for Claude| / VS Code \u00b7 cut off - VS Code ran out of memory| / VS Code \u00b7 limit over \u00b7 never|', cuts.join(' / '));
    const chipOf = (c) => [c.text, c.icon || '', c.label || '', c.tone].join(':');
    const waits = [B.rowView('open', { jobs: [{ n: 12, s: 'needs-input' }] }, 0).chips[0], B.rowView('older', { t: 'O', ni: 12 }, 0).chips[0], B.rowView('queue', { n: 12, s: 'needs-input', e: 'needs you' }, 0).chips[0]].map(chipOf);
    const behind = ['prompt', 'continue'].map((k) => B.rowView('open', { jobs: [{ n: 14, s: 'queued', e: 'after #13', k }] }, 0).chips[0].text);
    check('a job that needs you: its number and the waiting icon, named "needs you" - on a queue row, whose title has the number, the icon alone; one behind another is "after #13"',
        waits.join(' / ') === '#12:waiting:needs you:waiting / #12:waiting:needs you:waiting / :waiting:needs you:waiting' && behind.join(' / ') === '#14 after #13 / #14 continues after #13', waits.join(' / ') + ' / ' + behind.join(' / '));
    check('the chat view\'s second line says what a message does, not where the chat is: that is the first line\'s',
        B.stateLine('open', { where: 'vscode', state: 'idle', jobs: [] }) === 'goes in now, closes its tab' && B.stateLine('older', { live: 'open' }) === 'goes in now, closes its tab');
    check('the usage lines: the provider on its first window, its tone, "as of" when stale', JSON.stringify(B.usageLines([{ p: 'Claude', stale: true, asof: '2026-09-26T01:00:00Z', parts: [{ w: '5h', pct: 100, limited: true, reset: '2026-09-26T02:10:00Z' }, { w: 'week', pct: 18 }] }]).map((l) => [l.name, l.w, l.pct, l.tone, !!l.right])) ===
        JSON.stringify([['Claude', '5h', 100, 'bad', true], ['', 'week', 18, 'ok', false]]));
    const ulNow = new Date(2026, 8, 26, 12, 0).getTime();
    const ulIso = (min) => new Date(ulNow + min * 60000).toISOString();
    const ulRight = (parts, asof) => B.usageLines([{ p: 'Claude', stale: !!asof, asof: asof || '', parts }], ulNow).map((l) => l.right).join('|');
    check('the usage lines: the time left until each reset - minutes, hours, days, none once passed; limited where the percent is lower; "as of" with the day when not today\'s',
        ulRight([{ w: '5h', pct: 100, limited: true, reset: ulIso(24.5) }, { w: 'week', pct: 18, reset: ulIso(4560) }, { w: 'month', pct: 0, reset: ulIso(-1) }]) === '(25m)|(3d4h)|' &&
        ulRight([{ w: '5h', pct: 40, limited: true, reset: ulIso(130) }, { w: 'week', pct: 18 }], ulIso(-180)) === 'limited (2h10m) as of 09:00|' &&
        ulRight([{ w: '5h', pct: 40 }], ulIso(-1440)) === 'as of Fri 12:00',
        ulRight([{ w: '5h', pct: 40, limited: true, reset: ulIso(130) }], ulIso(-1440)));
    check('the footer: listens all the time, or until when', B.listenText({ listen: 'always' }) === 'Listens all the time' && /^Listens until \d\d:\d\d \(an alert is out\)$/.test(B.listenText({ listen: 'alerts', until: '2026-09-26T02:10:00Z' })));
    check('beside the wifi icon: nothing for all the time, the time for until one; null, the words stay, with no time to give',
        B.listenShort({ listen: 'always' }) === '' && /^until \d\d:\d\d$/.test(B.listenShort({ listen: 'alerts', until: '2026-09-26T02:10:00Z' })) && B.listenShort({ listen: 'alerts' }) === null && B.listenShort(null) === null);
    const tun = 'https://vscode.dev/tunnel/';
    check('the footer\'s Open in VS Code: the board\'s address when it is vscode.dev\'s tunnel page of one name, over TLS; none with no address, or any other',
        B.tunnelUrl({ tunnel: tun + 'my-pc_2' }) === tun + 'my-pc_2' && B.tunnelUrl({}) === '' && B.tunnelUrl(null) === '' && B.tunnelUrl({ tunnel: 7 }) === '' &&
        ['', 'my-pc', tun, tun + '-pc', tun + 'a/b', tun + 'a%20b', tun + 'pc?x=1', tun + 'pc#f', tun + 'a.b', tun + 'pc/', tun + 'x'.repeat(61),
            'http://vscode.dev/tunnel/pc', 'https://vscode.dev.evil.example/tunnel/pc', 'https://evil.example/tunnel/pc', 'https://u@vscode.dev/tunnel/pc',
            'https://vscode.dev:8443/tunnel/pc', 'https://vscode.dev/x/tunnel/pc', 'javascript:alert(1)', 'vscode://tunnel/pc'].every((s) => B.tunnelUrl({ tunnel: s }) === '') &&
        /<a id="bTunnel" class="linkish" target="_blank" rel="noopener noreferrer" hidden>/.test(html));
    const tb = { tunnel: tun + 'my-pc', dirs: { 'c:/ws/my proj': 'C:/ws/My Proj', 'd:/x': 7 } };
    check('a folder\'s Open in VS Code: the tunnel\'s address, then /c:/ and the path, each part escaped; a path from / as it is; none with no tunnel, no folder, a share, a bare drive, a path with no root, or one with .. or an empty part',
        B.tunnelFolderUrl(tb, 'C:\\ws\\My Proj\\') === tun + 'my-pc/C:/ws/My%20Proj' && B.tunnelFolderUrl(tb, 'c:/a/b?x#y') === tun + 'my-pc/c:/a/b%3Fx%23y' &&
        B.tunnelFolderUrl(tb, '/home/me/' + HANGUL) === tun + 'my-pc/home/me/' + encodeURIComponent(HANGUL) && B.tunnelFolderUrl({}, 'C:/ws') === '' &&
        ['', null, 7, '\\\\pc\\share\\x', 'C:', 'C:\\', 'ws/proj', 'C:/ws/../etc', 'C:/ws//x', '/a/./b', 'https://evil.example/x'].every((d) => B.tunnelFolderUrl(tb, d) === ''));
    check('a row\'s folder: its project\'s from the board\'s dirs by the row\'s key, in the path\'s own case; an older chat\'s from its parent and name; none for a key the board has no path for, or a path that is no text',
        B.rowDir(tb, { g: 'c:/ws/my proj', f: 'my proj' }) === 'C:/ws/My Proj' && B.rowDir(tb, { g: 'c:/other', f: 'other' }) === '' && B.rowDir(tb, { g: 'd:/x' }) === '' &&
        B.rowDir(tb, { g: 'constructor' }) === '' && B.rowDir(tb, { f: 'proj', w: 'D:\\ws\\' }) === 'D:\\ws/proj' && B.rowDir(tb, { f: 'proj' }) === '' && B.rowDir(tb, null) === '' && B.rowDir(null, { g: 'x' }) === '' &&
        B.tunnelFolderUrl(tb, B.rowDir(tb, { f: 'proj', w: 'D:\\ws' })) === tun + 'my-pc/D:/ws/proj' &&
        /<a id="cTunnel" class="linkish" target="_blank" rel="noopener noreferrer" hidden>/.test(html));
    const av = B.askView({ k: 'x', more: 2, cut: true, q: [{ h: 'Log', t: 'Which way? ' + HANGUL, m: false, o: [{ l: 'Integrate', d: 'one file' }, { l: 'Delete', x: 1 }] }, { h: '', t: 'Where?', m: true, o: [{ l: 'Bench', d: 'here' }] }] });
    check('askView: a card per question - n of m, its header, its text, every option and its description, a multiple choice said - the extra and the cut said, and answered at the PC',
        av.kicker === 'Claude asks 2 questions' && av.cards[0].n === '1 of 2' && av.cards[0].head === 'Log' && av.cards[0].text === 'Which way? ' + HANGUL && !av.cards[0].multi &&
        av.cards[0].options.map((o) => o.label + ':' + o.desc + ':' + o.cut).join('|') === 'Integrate:one file:false|Delete::true' && av.cards[1].multi && av.cards[1].head === '' &&
        av.notes.length === 2 && /2 more options or questions/.test(av.notes[0]) && /cut short/.test(av.notes[1]) && av.foot === 'Answer it at the PC.', JSON.stringify(av));
    check('askView: one question has no "1 of 1"; nothing to show is null', B.askView({ q: [{ t: 'Sure?', o: [] }] }).cards[0].n === '' && B.askView({ q: [{ t: 'Sure?' }] }).kicker === 'Claude asks' &&
        B.askView(null) === null && B.askView({ q: [] }) === null && B.askView({}) === null);
    check('askView, Part A (no can): no controls, no Send, answered at the PC', !av.open && av.send === null && av.cards.every((c) => c.input === '') && av.rid === '');

    // --- Part B: answering it from the phone ---
    const now0 = 1790000000000, untilIso = new Date(now0 + 3600000).toISOString(), hm = B.hhmm(untilIso);
    const q2 = [{ h: 'Log', t: 'Which way?', m: false, o: [{ l: 'Integrate', d: 'one file' }, { l: 'Delete' }] }, { h: 'Reach', t: 'Where?', m: true, o: [{ l: 'Bench' }, { l: 'Site' }, { l: 'Lab' }] }];
    const canAsk = { k: 'toolu_x', at: new Date(now0).toISOString(), more: 0, cut: false, q: q2, can: true, rid: 'mnopqrstuv', qh: 'QUJDREVGR0hJSktMTU5PUA', until: untilIso };
    const ov = B.askView(canAsk, now0);
    check('askView, can true before until: open - a radio group, checkboxes for a multiple choice, Send answer in one tap, the footer with the time',
        ov.open && ov.cards[0].input === 'radio' && ov.cards[1].input === 'checkbox' && ov.send.act === 'answer' && ov.send.label === 'Send answer' &&
        !ov.send.confirm && ov.rid === 'mnopqrstuv' && ov.qh === canAsk.qh && ov.until === now0 + 3600000 &&
        ov.foot === 'The PC\'s dialog stays open too - the first answer wins. Until ' + hm + '.', JSON.stringify(ov));
    const lv = B.askView(canAsk, now0 + 3600000);
    check('askView, can true at or past until: read-only, the late words', !lv.open && lv.send === null && lv.cards.every((c) => c.input === '') &&
        lv.foot === 'Answer it at the PC - the phone could answer until ' + hm + '.', lv.foot);
    check('askView, can true with a rid or qh not in its shape, or no until: never answerable', [{ rid: 'ABC' }, { qh: 'short' }, { until: undefined }].every((x) => !B.askView(Object.assign({}, canAsk, x), now0).open));
    const whyOf = (x) => B.askView(Object.assign({ q: q2, can: false }, x), now0).foot;
    const whys = {
        off: 'Answer it at the PC. To answer from the phone: chatnotify -Ask on.',
        hook: 'Answer it at the PC - no chatq hook holds this question (it was asked before the hook was loaded in that chat, or the hook did not start).',
        term: 'Answer it in the terminal.',
        busy: 'Answer it at the PC - too many questions wait on the phone right now.',
        weird: 'Answer it at the PC.'
    };
    const whyWrong = Object.keys(whys).filter((w) => whyOf({ why: w }) !== whys[w]);
    check('askView, can false: each why in the page\'s words, in place of the footer - and no controls', whyWrong.length === 0 &&
        whyOf({ why: 'cli', cli: '2.1.201' }) === 'Answer it at the PC - Claude Code 2.1.201 is too old for answers from the phone.' &&
        whyOf({ why: 'cli' }) === 'Answer it at the PC - Claude Code is too old for answers from the phone.' &&
        whyOf({ why: 'mode', mode: 'bypassPermissions', cap: 'acceptEdits' }) === 'Answer it at the PC - that chat runs in bypassPermissions, above the phone\'s limit (acceptEdits).' &&
        whyOf({ why: 'late', until: untilIso }) === 'Answer it at the PC - the phone could answer until ' + hm + '.' && whyOf({ why: 'late' }) === 'Answer it at the PC.' &&
        !B.askView({ q: q2, can: false, why: 'off' }, now0).open, whyWrong.join() + ' / ' + whyOf({ why: 'mode', mode: 'bypassPermissions', cap: 'acceptEdits' }));
    // the choices, the wire, Send off until every question has an answer
    const st = B.answerState(ov, null);
    const form = (s, wire) => B.answerForm(ov, s, wire || 'alert', { h: 'k3m2qa', id: '1a2b3c4d' }, P.MAX_PAYLOAD);
    const off0 = !form(st).ok && !form(st).done;
    B.pickOption(st, ov, 0, 1, true);
    const off1 = !form(st).ok;
    B.pickOption(st, ov, 1, 2, true);
    B.pickOption(st, ov, 1, 0, true);
    const on2 = form(st);
    check('Send off until every question has an answer; a is the indexes ascending, o empty', off0 && off1 && on2.ok && JSON.stringify(on2.x.a) === '[[1],[0,2]]' &&
        JSON.stringify(on2.x.o) === '["",""]' && Object.keys(on2.x).join() === 'rid,qh,a,o', JSON.stringify(on2));
    B.pickOption(st, ov, 0, 0, true);
    B.pickOption(st, ov, 1, 2, false);
    B.typeOther(st, ov, 1, '  free text ' + HANGUL + ' ');
    const w3 = form(st);
    check('a single choice takes one option; a checkbox off drops it; typing in Other chooses it, trimmed on the wire', JSON.stringify(w3.x.a) === '[[0],[0]]' &&
        JSON.stringify(w3.x.o) === JSON.stringify(['', 'free text ' + HANGUL]) && st.other[1] === true, JSON.stringify(w3.x));
    B.typeOther(st, ov, 0, 'mine');
    const w4 = form(st);
    B.pickOption(st, ov, 0, 1, true);
    const w5 = form(st);
    check('Other in a single choice drops its option, and an option drops Other - one answer each way', JSON.stringify(w4.x.a[0]) === '[]' && w4.x.o[0] === 'mine' && w4.ok &&
        JSON.stringify(w5.x.a[0]) === '[1]' && w5.x.o[0] === '' && w5.ok);
    const blankOther = B.answerState(ov, null);
    B.pickOption(blankOther, ov, 0, 0, true);
    B.pickOther(blankOther, ov, 1, true);
    check('Other chosen with no text is no answer', !form(blankOther).done);
    // the PC's cleaning, done before the page calls it an answer
    const unseen = B.answerState(ov, null);
    B.pickOption(unseen, ov, 0, 0, true);
    B.typeOther(unseen, ov, 1, '\u200b\u200d\ufeff');
    const unseenOff = !form(unseen).done && !form(unseen).ok;
    B.typeOther(unseen, ov, 1, '\u00ad a\u200bb\u0007' + String.fromCodePoint(0xE0001) + ' ');
    check('Other is cleaned as the PC cleans it - control and format characters made spaces, then trimmed: a zero-width space alone keeps Send off, and o is the cleaned text',
        unseenOff && form(unseen).ok && form(unseen).x.o[1] === 'a b' && B.cleanOther('\u0600x\u202e\u2066y\u0085') === 'x  y' && B.cleanOther('\u2028') === '' &&
        B.cleanOther('\u00ad') === '' && B.cleanOther(HANGUL) === HANGUL, JSON.stringify(form(unseen).x.o));
    const back = B.answerState(ov, B.answerDraft(st));
    check('the draft: the choices and the Other texts only, and it reads back; one not in the questions\' shape is dropped',
        JSON.stringify(Object.keys(JSON.parse(B.answerDraft(st)))) === '["pick","other","text"]' && JSON.stringify(back) === JSON.stringify(st) &&
        JSON.stringify(B.answerState(ov, '{"pick":[[5],[]],"other":[false,false],"text":["",""]}').pick) === '[[],[]]' &&
        JSON.stringify(B.answerState(ov, '{"pick":[[0,1],[]],"other":[false,false],"text":["",""]}').pick) === '[[],[]]' &&
        JSON.stringify(B.answerState(ov, 'junk').pick) === '[[],[]]');
    const cf = form(st, 'compose');
    check('the byte count: the whole payload, the answer\'s own on each wire', form(st).bytes === Buffer.byteLength(C.buildAnswerPayload('AAAAAAAAAAAAAAAAAAAAAA', 1790000000000, form(st).x)) &&
        cf.bytes === B.composeBytes('answer', cf.x) && Object.keys(cf.x).join() === 'h,id,rid,qh,a,o');
    const long = B.answerState(ov, null);
    B.pickOption(long, ov, 0, 0, true);
    B.typeOther(long, ov, 1, HANGUL.repeat(500));
    const lf = form(long);
    check('Other text past the limit: Send off, "N bytes too long"', lf.done && lf.over && !lf.ok && lf.label === (lf.bytes - P.MAX_PAYLOAD) + ' bytes too long', lf.label);
    // the ask fixture, the board-bound answer: Node's seal, and the page's
    let avx = null;
    try { avx = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'ask-vector.json'), 'utf8')); } catch (e) { }
    check('the ask fixture: its compose message opens as the watcher opens it, to the payload exactly', !!avx && (openCompose(avx.composeMessage, master) || {}).text === avx.composePayload &&
        avx.kPhone === b64url(hmac(master, 'chatq-phone:' + avx.cid)) && (openAlert(avx.alertMessage, master) || {}).aid === avx.aid);
    if (avx) {
        const ax = { h: avx.h, id: avx.id, rid: avx.rid, qh: avx.qh, a: avx.a, o: avx.o };
        const ap = B.buildComposePayload('answer', B.fieldsFor('answer', ax), avx.nonce, avx.ts);
        check('fieldsFor answer: h, id, rid, qh, a, o - the ask fixture\'s compose payload byte for byte', ap === avx.composePayload &&
            Object.keys(JSON.parse(ap)).join() === 'v,act,h,id,rid,qh,a,o,nonce,ts', ap);
        const as = await B.compose(pk, 'answer', ax, { cid: avx.cid, iv: new Uint8Array(unb64(avx.iv)), nonce: avx.nonce, ts: avx.ts });
        check('compose(): the ask fixture\'s message byte for byte, sealed with the kept key', as.message === avx.composeMessage, as.message);
        check('and the alert-bound one from the crypto block, byte for byte', (await C.sealAnswer(await C.alertKey(pk, avx.aid), avx.aid, { rid: avx.rid, qh: avx.qh, a: avx.a, o: avx.o },
            { iv: new Uint8Array(unb64(avx.iv)), nonce: avx.nonce, ts: avx.ts })).message === avx.alertMessage);
    }

    // --- whose turn it is, and how many ---
    const turn = (type, r) => B.turnOf(type, r);
    check('turnOf: ANSWER for a question or a permission, REPLY for any other wait and a job that needs input, nothing for a chat that wants nothing',
        turn('open', { state: 'waiting', what: 'permission (Bash)' }) === 'ANSWER' && turn('open', { state: 'waiting', what: 'your answer', ask: { q: [] } }) === 'ANSWER' && turn('open', { state: 'waiting', what: 'your next message' }) === 'REPLY' &&
        turn('open', { state: 'working' }) === '' && turn('open', { state: 'idle', jobs: [{ s: 'needs-input' }] }) === 'REPLY' && turn('open', { state: 'idle', jobs: [{ s: 'queued' }] }) === '' &&
        turn('cut', { jobs: [] }) === '' && turn('queue', { s: 'needs-input' }) === 'REPLY' && turn('queue', { s: 'queued' }) === '' && turn('older', { ni: true }) === 'REPLY' && turn('older', { live: 'waiting' }) === 'REPLY' && turn('older', {}) === '');
    check('needCount: a chat once, its job in the queue not again; a job whose chat is not on the board by itself; no board, none',
        B.needCount({ open: [{ id8: '1a2b3c4d', state: 'waiting', jobs: [] }, { id8: '2a2b3c4d', p: 'claude', state: 'idle', jobs: [{ s: 'needs-input' }] }], queue: [{ s: 'needs-input', id8: '2a2b3c4d', p: 'claude' }, { s: 'needs-input', id8: '9a2b3c4d', p: 'claude' }, { s: 'queued' }] }) === 3 && B.needCount({}) === 0);

    // --- the page's look: Panel, dark and light, and the PC's own ---
    const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
    const lum = (h) => { const v = rgb(h).map((x) => { x /= 255; return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
    const con = (a, b) => (Math.max(lum(a), lum(b)) + 0.05) / (Math.min(lum(a), lum(b)) + 0.05);
    // every text the page draws, on every ground it draws it on
    const PAIRS = [['fg', 'bg card row soft s-fill t-waiting t-cut t-working t-queued'], ['muted', 'bg card row soft t-waiting t-cut t-working t-queued'], ['q-age', 'row t-waiting t-cut t-working'], ['accent', 'bg card row'], ['accent-fg', 'accent'], ['send-ink', 'send'], ['armed-ink', 'bad'],
        ['ok', 'bg card row'], ['warn', 'bg card row'], ['bad', 'bg card row'], ['need', 'row card t-waiting t-cut'], ['amber-ink', 'bg card row soft t-waiting'], ['green-ink', 'bg card row soft t-working'], ['purple-ink', 'bg card row soft t-queued t-working t-waiting'], ['title-ink', 'bg card'], ['opt-ink', 'opt'], ['m-ink', 'm-fill'], ['s-ink', 's-fill'], ['mine-ink', 'mine-fill'], ['rest-ink', 'rest-fill']];
    const faint = (v) => { const out = []; PAIRS.forEach(([ink, on]) => on.split(' ').forEach((g) => { const c = con(v.vars['--' + ink], v.vars['--' + g]); if (!(c >= 4.5)) out.push(ink + ' on ' + g + ' ' + c.toFixed(2)); })); return out; };
    const VS = (k, c, h) => ({ t: 'vscode', k, h: !!h, c });
    const looks = {
        dark: B.pageLook('panel', null, true), light: B.pageLook('panel', null, false),
        darkplus: B.pageLook('pc', VS('dark', { background: '#1E1E1E', foreground: '#CCCCCC', surface: '#252526', input: '#3C3C3C', border: '#80808059', accent: '#007FD4' }), false),
        lightplus: B.pageLook('pc', VS('light', { background: '#FFFFFF', foreground: '#616161', surface: '#F3F3F3', input: '#FFFFFF', accent: '#0090F1' }), true),
        solarized: B.pageLook('pc', VS('light', { background: '#FDF6E3', foreground: '#657B83', surface: '#EEE8D5', input: '#DDD6C1', accent: '#B49471' }), true),
        monokai: B.pageLook('pc', VS('dark', { background: '#272822', foreground: '#F8F8F2', surface: '#1E1F1C', input: '#414339', accent: '#99947C' }), false),
        hc: B.pageLook('pc', VS('dark', { background: '#000000', foreground: '#FFFFFF', contrastBorder: '#6FC3DF', accent: '#F38518' }, true), false)
    };
    const bad = Object.keys(looks).map((n) => { const f = faint(looks[n]); return f.length ? n + ': ' + f.join(', ') : ''; }).filter(Boolean);
    check('the looks: every text at least 4.5 to 1 on every ground it is drawn on - Panel dark and light, and VS Code themes', bad.length === 0, bad.join(' | '));
    const names = Object.keys(looks.dark.vars).sort().join();
    check('each look sets the same variables, plain #rrggbb but the font, and every one is a variable the page\'s CSS uses',
        Object.keys(looks).every((n) => Object.keys(looks[n].vars).sort().join() === names && Object.keys(looks[n].vars).every((k) => k === '--hud' || /^#[0-9a-f]{6}$/.test(looks[n].vars[k]))) &&
        names.split(',').every((k) => html.indexOf('var(' + k + ')') >= 0), names.split(',').filter((k) => html.indexOf('var(' + k + ')') < 0).join());
    // and no colour of the HUD is left out of a look: every colour the page's :root names is set
    const rootNames = [...new Set([...(html.match(/<style>([\s\S]*?)<\/style>/) || ['', ''])[1].matchAll(/^\s*(?::root\s*\{)?[^\n]*$/gm)].flatMap((m) => [...m[0].matchAll(/(--[\w-]+):\s*#[0-9a-fA-F]{3,8}\b/g)].map((x) => x[1])))];
    check('and every colour variable the page defines is set by a look - none of the HUD\'s shows through - but --chip, an event\'s own solid chip', rootNames.length > 20 && rootNames.every((k) => k === '--chip' || k in looks.dark.vars), rootNames.filter((k) => !(k in looks.dark.vars)).join());
    check('pageLook: null for the HUD, and for a word it does not know; Panel follows the phone; Match the PC the PC\'s dark or light, the phone\'s while the PC has said nothing or follows its own system',
        B.pageLook('hud', null, true) === null && B.pageLook(null, { t: 'dark' }, true) === null && B.pageLook('bogus', null, true) === null && looks.dark.dark && !looks.light.dark &&
        looks.dark.vars['--bg'] === '#08080d' && looks.light.vars['--bg'] === '#f6f8fa' && B.pageLook('pc', { t: 'light' }, true).vars['--bg'] === '#f6f8fa' && B.pageLook('pc', { t: 'dark' }, false).vars['--bg'] === '#08080d' &&
        B.pageLook('pc', null, true).dark && !B.pageLook('pc', { t: 'system' }, false).dark && !B.pageLook('pc', 'dark', false).dark);
    check('pageLook, VS Code: the theme\'s own ground whatever the phone is in; a colour that is none, or no colours at all, is Panel of the theme\'s kind',
        looks.darkplus.dark && looks.darkplus.vars['--bg'] === '#1e1e1e' && !looks.lightplus.dark && looks.lightplus.vars['--bg'] === '#ffffff' && looks.solarized.vars['--bg'] === '#fdf6e3' && looks.hc.vars['--line'] === looks.hc.vars['--accent'] &&
        B.pageLook('pc', VS('dark', undefined), false).vars['--bg'] === '#08080d' && B.pageLook('pc', VS('light', { background: 'red;}', foreground: '#111' }), true).vars['--bg'] === '#f6f8fa' &&
        B.pageLook('pc', VS('dark', { background: '#1e1e1e', foreground: '#ccc', accent: 'url(//x)' }), false).vars['--accent'] === B.pageLook('pc', VS('dark', { background: '#1e1e1e', foreground: '#ccc' }), false).vars['--accent']);

    // --- the page itself -----------------------------------------------------------------------
    check('the page sets no markup from anything: no innerHTML, outerHTML, insertAdjacentHTML or document.write', !/innerHTML|outerHTML|insertAdjacentHTML|document\.write/.test(html));
    const csp = (html.match(/<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]*)"/i) || [])[1];
    check('the CSP is 0.8.0\'s, plus the app\'s own manifest, icons and worker', csp === "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src https:; img-src data: 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'", csp);
    check('the page is ASCII still', /^[\x00-\x7f]*$/.test(html));
    await drive();
    finish();
})().catch((e) => {
    console.log('  FAIL  threw: ' + (e && e.stack || e));
    failed++;
    finish();
});

function finish() {
    console.log('');
    console.log('  ' + (total - failed) + ' passed, ' + failed + ' failed');
    process.exit(failed);
}

// --- the page under a fake DOM ---------------------------------------------------------------
async function drive() {
    const script = (html.match(/<script>([\s\S]*?)<\/script>/) || [])[1];
    const tags = [...html.matchAll(/<(\w+)\b([^>]*?)\bid="([^"]+)"([^>]*)>/g)];
    const SERVER = 'https://ntfy.sh', TOPIC = 'chatq-topictopictopictopic12';
    const D = nodeCrypto.randomBytes(32);
    const DOWN = topicOf(D);
    let clock = 1790000000000;
    class FakeDate extends Date {
        constructor(...a) { if (a.length) super(...a); else super(clock); }
        static now() { return clock; }
    }
    const realSetTimeout = setTimeout;
    const settle = () => new Promise((r) => realSetTimeout(r, 15));
    const waitFor = async (ok) => { for (let i = 0; i < 300 && !ok(); i++) await settle(); return ok(); };
    // a Claude chat's view posts its own read as it opens, sealed in the
    // background: a send counted before it lands would take its place
    const readOf = async (page, from) => { await waitFor(() => page.posts.slice(from).some((p, i) => page.opened(from + i).json.act === 'read')); };
    const type = (e, v) => { e.value = v; e.fire('input'); };
    const dbs = new Map();
    const key = await webcrypto.subtle.importKey('raw', D, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
    const code = String(hmac(D, 'chatq-confirm').readUInt32BE(0) % 1000000).padStart(6, '0');
    // the phone, paired: its record in IndexedDB, the key a CryptoKey that will not export
    dbs.set('chatq', { version: 1, stores: new Map([['phone', new Map([['phone', { v: 3, s: SERVER, t: TOPIC, key, at: 1789990000000, h: 'DESKTOP-7', code }]])]]) });
    const idb = fakeIndexedDb(dbs);
    const store = new Map(), local = new Map();
    const storage = (m) => ({ setItem: (k, v) => m.set(k, String(v)), getItem: (k) => (m.has(k) ? m.get(k) : null), removeItem: (k) => m.delete(k) });
    const load = async (hash, opts) => {
        const doc = { activeElement: null, title: '', els: {}, visibilityState: 'visible', on: {} };
        // opts.root, opts.metas: the html element and the theme-color metas, for the page's look
        if (opts && opts.root) { doc.documentElement = opts.root; doc.querySelectorAll = () => opts.metas; }
        doc.addEventListener = (t, fn) => { (doc.on[t] = doc.on[t] || []).push(fn); };
        const el = fakeElement(doc);
        tags.forEach((m) => { doc.els[m[3]] = el(m[3], m[1]); doc.els[m[3]].hidden = /\shidden(\s|=|$)/.test(m[2] + ' ' + m[4]); });
        doc.getElementById = (id) => doc.els[id] || null;
        doc.createElement = (tag) => el('', tag);
        const loc = { hash, pathname: '/cyberdeck-mk5/reply.html', search: '' };
        const hist = { replaceState: (s, t, url) => { loc.hash = url.indexOf('#') >= 0 ? url.slice(url.indexOf('#')) : ''; } };
        const winOn = {};
        const win = { crypto: webcrypto, TextEncoder, addEventListener(t, fn) { (winOn[t] = winOn[t] || []).push(fn); } };
        const page = { doc, posts: [], gets: [], feed: new Map(), files: new Map(), timers: [] };
        page.win = win;
        // another link opened in this tab: only the fragment changes
        page.go = (h) => { loc.hash = h; (winOn.hashchange || []).forEach((fn) => fn()); };
        // opts.postAnswer: what the server says to a POST from the first one on (a page that posts by itself as it loads)
        if (opts && opts.postAnswer) page.postAnswer = opts.postAnswer;
        // the ntfy server: a POST recorded, a GET of the down topic answered
        // with what page.feed holds for that title, a GET of a file with page.files
        const fakeFetch = (url, o) => {
            // page.postAnswer: what the server says to a POST, 200 unless set
            if (o && o.method === 'POST') { page.posts.push({ url, o }); return Promise.resolve(page.postAnswer || { ok: true, status: 200 }); }
            page.gets.push({ url, o });
            const u = new URL(url);
            if (u.pathname.indexOf('/file/') === 0) {
                const f = page.files.get(u.pathname);
                return Promise.resolve(f ? { ok: true, status: 200, text: async () => f } : { ok: false, status: 404 });
            }
            // page.store: the server is a relay whose store holds the feed
            const lines = (page.feed.get(u.searchParams.get('title')) || []).map((m, i) => JSON.stringify(Object.assign({ id: page.store ? 'keep' + String(i).padStart(28, '0') : 'm' + i, time: 1, event: 'message', topic: DOWN, title: u.searchParams.get('title') }, m)));
            if (page.store && u.searchParams.get('kept') === '1') lines.unshift('{"event":"kept"}');
            return Promise.resolve({ ok: true, status: 200, text: async () => lines.join('\n') + '\n' });
        };
        const fakeSetTimeout = (fn, ms) => { page.timers.push({ fn, ms, at: clock + (ms || 0) }); return page.timers.length; };
        const nav = { userAgent: 'Mozilla/5.0 (Linux; Android 14) Chrome/128.0.0.0 Mobile' };
        const names = ['document', 'window', 'location', 'history', 'sessionStorage', 'localStorage', 'indexedDB', 'navigator', 'fetch', 'crypto', 'TextEncoder',
            'btoa', 'atob', 'URL', 'Date', 'setTimeout', 'clearTimeout', 'AbortController'];
        new Function(...names, script)(doc, win, loc, hist, storage(store), storage(local), idb, nav, fakeFetch, webcrypto, TextEncoder, btoa, atob, URL, FakeDate,
            fakeSetTimeout, (id) => { if (page.timers[id - 1]) page.timers[id - 1].done = true; }, AbortController);
        page.$ = (id) => doc.els[id];
        // every timer due by now, run - and the ones they set, up to ms ahead
        page.run = async (ms) => {
            const until = clock + (ms || 0);
            for (let n = 0; n < 1000; n++) {
                await settle();
                const due = page.timers.filter((t) => !t.done && t.at <= until);
                if (!due.length) break;
                due.sort((a, b) => a.at - b.at);
                const t = due[0];
                t.done = true;
                if (t.at > clock) clock = t.at;
                await t.fn();
            }
            if (clock < until) clock = until;
            await settle();
        };
        page.opened = (i) => openCompose(page.posts[i].o.body, D);
        page.answer = (i, obj) => {
            const cid = page.opened(i).cid;
            page.feed.set(cid, (page.feed.get(cid) || []).concat([{ message: sealDown(D, cid, Object.assign({ v: 3, ref: cid, ts: clock }, obj)) }]));
            return cid;
        };
        const walk = (e, out) => { out.push(e); e.kids.forEach((k) => walk(k, out)); return out; };
        page.all = (id) => walk(doc.els[id], []);
        page.text = (e) => walk(e, []).map((x) => x._text).join(' ');
        page.rows = () => page.all('bList').filter((e) => e.className === 'row');
        page.row = (t) => page.rows().find((r) => page.text(r).indexOf(t) >= 0);
        // a section's head by its key; a project's head (data-proj) as "proj:" and its name
        page.heads = () => page.all('bList').filter((e) => e.className === 'shead').map((e) => e.getAttribute('data-proj') !== null && e.getAttribute('data-proj') !== undefined ? 'proj:' + e._text : e.getAttribute('data-sec'));
        // the act bubbles: Send stands among them, so it is left out
        page.acts = (id) => doc.els[id].kids.filter((b) => b !== doc.els[id === 'cActs' ? 'cSend' : 'send']);
        page.btn = (label) => page.acts('cActs').find((b) => b._text === label || b.getAttribute('data-label') === label);
        // where Send stands: at the box, by an act's bubble, alone as that bubble, or none seen
        page.place = (id) => {
            const chat = id === 'cActs', send = doc.els[chat ? 'cSend' : 'send'], box = doc.els[id];
            if (send.cls.has('none')) return 'none';
            if (send.parentNode === doc.els[chat ? 'cmrow' : 'mrow']) return 'box';
            if (send.parentNode !== box) return 'gone';
            return send.cls.has('lone') ? 'alone' : 'by ' + box.kids[box.kids.indexOf(send) - 1].getAttribute('data-act');
        };
        await waitFor(() => !doc.els.board.hidden || !doc.els.app.hidden || !doc.els.card.hidden);
        return page;
    };

    // the board: asked for at once, drawn from the PC's sealed answer
    const pg = await load('');
    await waitFor(() => pg.posts.length === 1);
    const q0 = pg.opened(0);
    check('the marks: the hourglass in both looks, and the arrow stands still under prefers-reduced-motion',
        /\n\.ic-hold \{ --m: url\(/.test(html) && /html\[data-look="panel"\] \.ic-hold \{ --m: url\(/.test(html) &&
        /@media \(prefers-reduced-motion: reduce\) \{ \.ic\.turn \{ animation: none; \} \}/.test(html));
    check('Refresh is an icon button, its word the name and title',
        /<button id="bRefresh" class="ghost ibtn" type="button" aria-label="Refresh" title="Refresh"><span class="ic ic-again" aria-hidden="true"><\/span><\/button>/.test(html));
    check('the bare page: the board, headed by the PC\'s name, three grey rows while it asks, and one board act posted to the reply topic',
        !pg.$('board').hidden && pg.$('app').hidden && pg.$('card').hidden && pg.$('bHost')._text === 'DESKTOP-7' && !!q0 && q0.json.act === 'board' &&
        pg.posts[0].url === SERVER + '/' + TOPIC && pg.all('bList').filter((e) => e.className === 'skel').length === 3 && /Asking the PC for your chats/.test(pg.text(pg.$('bList'))));
    const iso = (ms) => new Date(ms).toISOString();
    const board = {
        kind: 'board', host: 'DESKTOP-M15B07E', cap: 'acceptEdits', newMode: 'default', listen: 'always', until: null, compose: true, from: 'overlay', left: 180,
        usage: [{ p: 'Claude', parts: [{ w: '5h', pct: 37, reset: iso(clock + 7200000), limited: false, sev: 'normal' }, { w: 'week', pct: 18, reset: null, limited: false }], asof: iso(clock), stale: false },
            { p: 'Codex', parts: [{ w: 'week', pct: 3, reset: null, limited: false }], asof: iso(clock - 7200000), stale: true }],
        open: [
            { h: 'hwaita', id8: '1a2b3c4d', t: 'Radar viewer', f: 'as_viewer', g: 'd:/ws/as_viewer', where: 'vscode', state: 'waiting', what: 'permission (Bash)', prompt: '', new: false, age: iso(clock - 180000), jobs: [] },
            { h: 'hbusya', id8: '2b3c4d5e', t: 'Parser ' + HANGUL + ' rewrite', f: 'parser', g: 'd:/ws/parser', where: 'terminal', state: 'busy', what: '', prompt: 'fix the tokenizer', new: true, age: iso(clock - 720000), jobs: [{ h: 'hjobqa', n: 14, s: 'queued', e: 'after #13', k: 'prompt' }] },
            { h: 'hidlea', id8: '3c4d5e6f', t: 'Notify feature', f: 'chatq', g: 'd:/ws/chatq', where: 'vscode', state: 'idle', what: '', prompt: 'add the board', new: true, age: iso(clock - 120000), jobs: [{ h: 'hjobni', n: 12, s: 'needs-input', e: 'needs you', k: 'prompt' }],
                m: 'plan', mc: false, known: true }
        ],
        cut: [{ h: 'hcutaa', id8: '4d5e6f70', t: 'Plugin unification', f: 'plugins', g: 'd:/ws/plugins', where: '', why: 'limit', d: 'cut off - resets 02:10', reset: iso(clock + 3600000), age: iso(clock - 600000), jobs: [] }],
        // a window on a folder with a chat (parser) and one with none (emptyproj)
        windows: [{ n: 'parser', g: 'd:/ws/parser' }, { n: 'emptyproj', g: 'd:/ws/emptyproj' }],
        // a tunnel, and the folder of two of the five projects
        tunnel: 'https://vscode.dev/tunnel/my-pc', dirs: { 'd:/ws/parser': 'D:/ws/Parser', 'd:/ws/emptyproj': 'D:/ws/empty proj' },
        queue: [{ h: 'hjobqa', n: 14, t: 'Parser ' + HANGUL + ' rewrite', s: 'queued', e: 'after #13', k: 'prompt', p: 'claude', f: 'parser', id8: '2b3c4d5e' },
            { h: 'hjobni', n: 12, t: 'Notify feature', s: 'needs-input', e: 'needs you', k: 'prompt', p: 'claude', f: 'chatq', id8: '3c4d5e6f' }],
        recent: [{ h: 'hrecen', id8: '5e6f7081', t: 'Chat open investigation', f: 'chatq', age: iso(clock - 10800000) }],
        folders: [{ h: 'hfolda', n: 'proj_AS-BW', w: 'd:\\Workspace' }, { h: 'hfoldb', n: 'chatq', w: 'C:\\Tools' }],
        more: 14
    };
    pg.answer(0, board);
    await pg.run(4000);
    const heads = pg.heads().join();
    check('the answer on the down topic, found by its title, opened and drawn: the projects most urgent first - a header each, its chats under it - then the queue and recent; a row each',
        heads === 'proj:as_viewer,proj:parser,proj:plugins,proj:chatq,queue,recent' && pg.rows().length === 7 && pg.gets.length >= 1 && pg.gets[0].url.indexOf(SERVER + '/' + DOWN + '/json?poll=1&since=') === 0 &&
        pg.gets[0].url.indexOf('&title=' + q0.cid) > 0, heads + ' / ' + pg.rows().length + ' rows / ' + (pg.gets[0] || {}).url);
    check('the GET sends no header, no cookie, no referrer', pg.gets.every((g) => !g.o.headers && g.o.credentials === 'omit' && g.o.referrerPolicy === 'no-referrer' && g.o.method === 'GET'));
    let busyRow = pg.row('Parser');
    check('a row: the title with its Hangul, where it runs, the newest prompt, its age, its job, the blue new-turn dot',
        !!busyRow && busyRow.getAttribute('data-sec') === 'working' && /Parser .* rewrite/.test(pg.text(busyRow)) && pg.text(busyRow).indexOf(HANGUL) > 0 &&
        /terminal/.test(pg.text(busyRow)) && /"fix the tokenizer"/.test(pg.text(busyRow)) && /12m/.test(pg.text(busyRow)) && /#14 after #13/.test(pg.text(busyRow)) &&
        pg.all('bList').some((e) => e.className === 'nd'), pg.text(busyRow || { kids: [], _text: '' }));
    const signOf = (r) => r.kids[0].className === 'qb' ? r.kids[0].getAttribute('data-sign') + (r.kids[0]._text ? ':' + r.kids[0]._text : '') : '?';
    const projOf = (r) => r.kids[1].kids[0].className === 'rj' ? r.kids[1].kids[0]._text : '';
    const subOf = (r) => { const k = r.kids[1].kids.find((x) => x.className === 'rs'); return k ? pg.text(k).trim() : ''; };
    // an icon that stands for words: its class, its role and both its names
    const iconOf = (e) => [e.className, e.getAttribute('role'), e.getAttribute('aria-label'), e.title].join(':');
    check('a quest row: the badge first - ! for work, red for waiting and cut off, done for recent, dim for the queue and idle - no project line under a header that says it, nor on a job whose chat has a row above, still a button',
        signOf(busyRow) === 'work:!' && signOf(pg.row('Radar viewer')) === 'red' && signOf(pg.row('Plugin unification')) === 'red' && signOf(pg.row('Chat open investigation')) === 'done' &&
        signOf(pg.row('Notify feature')) === 'dim' && signOf(pg.rows().find((r) => r.getAttribute('data-sec') === 'queue')) === 'dim' && busyRow.tagName === 'BUTTON' && busyRow.className === 'row' &&
        projOf(busyRow) === '' && subOf(busyRow) === 'terminal' && projOf(pg.row('Radar viewer')) === '' && projOf(pg.row('Plugin unification')) === '' &&
        projOf(pg.rows().find((r) => r.getAttribute('data-sec') === 'queue')) === '' && pg.rows().filter((r) => r.getAttribute('data-merged') !== null).length === 2,
        [signOf(busyRow), projOf(busyRow), subOf(busyRow)].join(' / '));
    const cutLine = pg.row('Plugin unification').kids[1].kids.find((k) => k.className === 'rs').kids;
    const niChip = pg.row('Notify feature').kids[2].kids.find((k) => k.className === 'tag').kids;
    check('a cut off row: the cut icon and the reset time; a job that needs you: #12 and the waiting icon - each icon named with the words it stands for',
        cutLine.length === 2 && iconOf(cutLine[0]) === 'ic ic-cut:img:cut off, resets:cut off, resets' && cutLine[1]._text === '02:10' &&
        niChip.length === 2 && niChip[0]._text === '#12' && iconOf(niChip[1]) === 'ic ic-waiting:img:needs you:needs you', cutLine.map(iconOf).concat(niChip.map(iconOf)).join(' / '));
    // a project's header says the project, so its chats drop their own project line; each state's colour stays on the row
    const listKids = pg.all('bList').filter((e) => e.className === 'shead' || e.className === 'row');
    const under = (name) => { const i = listKids.findIndex((e) => e.className === 'shead' && e._text === name); const out = []; for (let j = i + 1; j < listKids.length && listKids[j].className === 'row'; j++) out.push(listKids[j]); return out; };
    check('project headers carry data-proj; each chat sits under its project\'s header with its state\'s data-sec; a folder with a window and no chat has no header',
        pg.all('bList').filter((e) => e.className === 'shead' && e.getAttribute('data-proj') !== null).length === 4 && under('as_viewer').map((r) => r.getAttribute('data-sec')).join() === 'waiting' &&
        under('parser').map((r) => r.getAttribute('data-sec')).join() === 'working' && under('plugins').map((r) => r.getAttribute('data-sec')).join() === 'cut' &&
        under('chatq').map((r) => r.getAttribute('data-sec')).join() === 'idle' && !listKids.some((e) => e._text === 'emptyproj') && pg.all('bList').filter((e) => e.className === 'shead' && e._text === 'parser').length === 1);
    const headLink = (name) => { const h = listKids.find((e) => e.className === 'shead' && e._text === name); const a = h && h.kids.find((k) => k.tagName === 'A'); return a ? [a.className, a._text, a.href, a.target, a.rel].join(' ') : ''; };
    const alsoOpen = () => { const p = pg.$('bList').kids.find((e) => e.className === 'bopen'); return p ? p.kids.map((k) => [k.tagName, k._text, k.href || ''].join(' ').trim()).join('|') : ''; };
    check('a project\'s header links to its folder through the tunnel where the board says the folder - in a new tab - and so does a window with no chat, in the one Also open line; a project with no folder said has no link',
        headLink('parser') === 'linkish VS Code https://vscode.dev/tunnel/my-pc/D:/ws/Parser _blank noopener noreferrer' &&
        alsoOpen() === 'SPAN Also open:|A emptyproj https://vscode.dev/tunnel/my-pc/D:/ws/empty%20proj' && headLink('as_viewer') === '' && headLink('chatq') === '' &&
        !pg.$('bTunnel').hidden && pg.$('bTunnel').href === 'https://vscode.dev/tunnel/my-pc', headLink('parser') + ' / ' + alsoOpen() + ' / ' + headLink('as_viewer'));
    check('usage: a line per window, a bar each, the stale one "as of"', pg.$('bUsage').hidden === false && pg.all('bUsage').filter((e) => e.tagName === 'PROGRESS').length === 3 &&
        /as of (\w{3} )?\d\d:\d\d/.test(pg.text(pg.$('bUsage'))) && /^Claude/.test(pg.$('bUsage').kids[0]._text));
    const lis = pg.$('bListen');
    check('the footer: + New chat, the wifi icon alone for listening all the time, Status; "+14 older chats"', !pg.$('bNew').hidden && lis.getAttribute('aria-label') === 'Listens all the time' &&
        lis.title === 'Listens all the time' && lis.getAttribute('role') === 'img' && lis._text === '' && lis.kids.map((k) => k.className).join() === 'ic ic-wifi' &&
        /\+14 older chats are not listed\./.test(pg.text(pg.$('bList'))) && pg.$('bNote').hidden);
    type(pg.$('bSearch'), 'plugin');
    const afterSearch = pg.rows().length;
    type(pg.$('bSearch'), 'nothing like it');
    const none = pg.text(pg.$('bList'));
    const plugHeads = (type(pg.$('bSearch'), 'plugin'), pg.heads().join());
    type(pg.$('bSearch'), 'emptyproj');
    const emptyHeads = pg.heads().join() + alsoOpen(), emptyRows = pg.rows().length, emptyNone = /No chat matches/.test(pg.text(pg.$('bList')));
    type(pg.$('bSearch'), '');
    check('search as you type: one row for "plugin", and "No chat matches" for nothing', afterSearch === 1 && /No chat matches "nothing like it"\./.test(none) && pg.rows().length === 7);
    check('search: a project shows for the chats that match - its header and those alone; a window with no chat for its name',
        plugHeads === 'proj:plugins' && /^SPAN Also open:\|A emptyproj /.test(emptyHeads) && emptyRows === 0 && !emptyNone, plugHeads + ' / ' + emptyHeads);

    // whose turn it is, at the row's end where its age was; the count in the tab's title
    const sideOf = (r) => r.kids[2].kids.map((k) => k.className + ':' + k._text).join();
    check('a row that waits on you says ANSWER or REPLY where the age is; the others keep the age; the tab\'s title counts them, the queued job\'s chat once',
        sideOf(pg.row('Radar viewer')) === 'ra turn:ANSWER' && /^ra turn:REPLY,/.test(sideOf(pg.row('Notify feature'))) && /^ra:12m,/.test(sideOf(busyRow)) && pg.doc.title === '(2) chatq board', sideOf(pg.row('Radar viewer')) + ' / ' + sideOf(busyRow) + ' / ' + pg.doc.title);
    pg.doc.activeElement = null;
    const chips = () => pg.$('bFilter').kids.map((b) => (b.getAttribute('aria-label') || b._text) + (b.getAttribute('aria-pressed') === 'true' ? '*' : '')).join('|');
    const chip = (k) => pg.$('bFilter').kids.find((b) => b.getAttribute('data-filter') === k);
    const all0 = chips();
    check('the filters: All in words; the others an icon and the count, the words their name and title',
        chip('all')._text === 'All' && ['need', 'queue'].map((k) => { const b = chip(k); return b.title + ':' + b.kids.map((x) => x.className + x._text + (x.getAttribute('aria-hidden') === 'true' ? ' (hidden)' : '')).join(); }).join('|') ===
        'Needs you 2:ic ic-waiting (hidden),2|Queue 2:ic ic-queued (hidden),2');
    chip('need').fire('click');
    const need1 = chips() + ' ' + pg.heads().join() + ' ' + pg.rows().length + ' ' + /older chats/.test(pg.text(pg.$('bList'))) + alsoOpen();
    chip('queue').fire('click');
    const queue1 = chips() + ' ' + pg.heads().join() + ' ' + pg.rows().length;
    // no chat is drawn there: a job's row says its folder and whose turn it is itself
    const aloneRows = pg.rows().map((r) => (r.getAttribute('data-merged') === null ? 'full' : 'merged') + ':' + projOf(r)).join();
    pg.doc.activeElement = chip('queue');
    const wasBtn = chip('queue');
    chip('all').fire('click');
    const focus1 = pg.doc.activeElement === chip('queue') && chip('queue') !== wasBtn;
    pg.doc.activeElement = null;
    check('the filter buttons are drawn anew with the list, and the one in focus has the focus again', focus1);
    check('the Queue filter: a job whose chat is not drawn above keeps its folder', /^full:\S.*,full:\S/.test(aloneRows), aloneRows);
    check('the filter: All, Needs you and Queue with their counts, All first; Needs you shows those chats alone, Queue its jobs, All everything again',
        !pg.$('bFilter').hidden && all0 === 'All*|Needs you 2|Queue 2' && need1 === 'All|Needs you 2*|Queue 2 proj:as_viewer,proj:chatq 2 false' && queue1 === 'All|Needs you 2|Queue 2* queue 2' && chips() === all0 && pg.rows().length === 7,
        [all0, need1, queue1].join(' / '));

    // a tap: the chat view, and each act sealed with the row's own handle
    busyRow = pg.row('Parser');
    busyRow.fire('click');
    // the chat view's second line: its mark, then the words left
    const stateOf = (p) => p.$('cState').kids.length ? iconOf(p.$('cState').kids[0]) + '|' + p.$('cState').kids.slice(1).map((k) => k._text).join('') : p.$('cState')._text;
    check('a tap: the chat view - its title, folder, where it runs, the cap, what a message waits on, the newest prompt, a bubble for each act but the message, the one Send at the box',
        !pg.$('chat').hidden && pg.$('board').hidden && pg.$('cTitle')._text === 'Parser ' + HANGUL + ' rewrite' && pg.$('cProj')._text === 'parser' && pg.$('cMeta')._text === 'terminal' &&
        pg.$('cMode')._text === 'at most acceptEdits' && stateOf(pg) === 'ic ic-run:img:working now - a message:working now - a message|goes when this turn ends; #14 is queued - sends after #13' && pg.$('cPrompt')._text === 'fix the tokenizer' &&
        pg.acts('cActs').map((b) => b.getAttribute('data-act')).join() === 'now,skip' && pg.acts('cActs').map((b) => b._text).join('|') === 'Send now|Skip #14' &&
        !pg.$('cActs').hidden && pg.$('cActs').getAttribute('role') === 'radiogroup' && pg.$('cActs').getAttribute('aria-label') === 'What to send' &&
        pg.acts('cActs').every((b) => b.getAttribute('role') === 'radio') && pg.acts('cActs').map((b) => b.getAttribute('aria-checked')).join() === 'false,false' &&
        !pg.$('cSend').hidden && pg.$('cSend').textContent === 'Send' && pg.place('cActs') === 'box' && !pg.$('cCompose').hidden, stateOf(pg) + ' / ' + pg.acts('cActs').map((b) => b._text).join('|'));
    check('the chat\'s sentence is two lines: where and the mode, then what a message does',
        /<p id="cLine" class="cline"><span id="cMeta"><\/span><span id="cMode" class="mchip"><\/span><span id="cState"><\/span><\/p>/.test(html) && /\.cline #cState \{ display: block; \}/.test(html));
    check('the chat view links to the chat\'s folder through the tunnel', !pg.$('cTunnel').hidden && pg.$('cTunnel').href === 'https://vscode.dev/tunnel/my-pc/D:/ws/Parser', pg.$('cTunnel').hidden + ' ' + pg.$('cTunnel').href);
    check('the chat view has one send button: no act button of its own, no status or read row - the last answer is read as the view opens',
        pg.acts('cActs').every((b) => b.tagName === 'BUTTON' && ['now', 'skip'].indexOf(b.getAttribute('data-act')) >= 0) &&
        !/#cActs \[data-act="(status|read)"\]/.test(html) && !/Tap again to (skip|stop|allow)/.test(html));
    check('the chat view: the newest prompt is a sent bubble with YOU above it, before Claude\'s answer', !pg.$('cWho').hidden && /<p id="cWho" class="who you" hidden>YOU<[/]p>/.test(html) && /<p id="cPrompt" class="[^"]*msg[^"]*sent/.test(html) &&
        html.indexOf('id="cWho"') < html.indexOf('id="cPrompt"') && html.indexOf('id="cPrompt"') < html.indexOf('id="cAnswer"'));
    // the chat view asks for the last answer as it opens; left unanswered here
    await waitFor(() => pg.posts.length > 0 && pg.opened(pg.posts.length - 1).json.act === 'read');
    const n0 = pg.posts.length;
    pg.btn('Send now').fire('click');
    await pg.run(200);
    check('a bubble only picks: Send now ticked, nothing sent, Send by it, on and saying Send now',
        pg.posts.length === n0 && pg.btn('Send now').getAttribute('aria-checked') === 'true' && pg.place('cActs') === 'by now' &&
        pg.$('cSend').textContent === 'Send now' && !pg.$('cSend').disabled);
    pg.$('cSend').fire('click');
    clock += 120;
    pg.$('cSend').fire('click');
    await waitFor(() => pg.posts.length === n0 + 1);
    await new Promise((r) => realSetTimeout(r, 30));
    const nowMsg = pg.opened(n0);
    check('Send now: one tap on Send sends the act now (a double tap sends once), the job\'s handle and number', pg.posts.length === n0 + 1 && !!nowMsg && nowMsg.json.act === 'now' && nowMsg.json.h === 'hjobqa' && nowMsg.json.n === 14 && /Sent - waiting for the PC/.test(pg.$('cStatusText').textContent));
    check('waiting for the PC: a check and the hourglass, the words read out',
        marksOn(pg.$('cStatusText')) === 'done+hold||true|Sent - waiting for the PC\u2026|Sent - waiting for the PC\u2026', marksOn(pg.$('cStatusText')));
    pg.answer(n0, { kind: 'ack', act: 'now', ok: true, say: '#14 goes next' });
    await pg.run(4000);
    check('its ack: said, in green', pg.$('cStatus').getAttribute('data-kind') === 'ok' && pg.$('cStatusText')._text === '#14 goes next');
    check('after an act: the pick is back at the default, the message - a second tap on Send repeats nothing (off with the box empty)',
        pg.place('cActs') === 'box' && pg.btn('Send now').getAttribute('aria-checked') === 'false' && pg.$('cSend').disabled && pg.$('cSend').textContent === 'Send');
    pg.btn('Send now').fire('click');
    const picked1 = pg.place('cActs');
    pg.$('cText').fire('click');
    const back1 = pg.place('cActs') + ' ' + pg.btn('Send now').getAttribute('aria-checked');
    pg.btn('Skip #14').fire('click');
    type(pg.$('cText'), '');
    check('the chat view: a tap in the box, or typing in it, picks the message again - Send back at the box, and nothing sent by any of the taps',
        picked1 === 'by now' && back1 === 'box false' && pg.place('cActs') === 'box' && pg.btn('Skip #14').getAttribute('aria-checked') === 'false' && pg.posts.length === n0 + 1, [picked1, back1, pg.place('cActs')].join(' / '));
    const skip = pg.btn('Skip #14');
    skip.fire('click');
    await pg.run(200);
    check('Skip: picked, not armed - its label stays, nothing is sent until Send', skip._text === 'Skip #14' && skip.getAttribute('aria-checked') === 'true' && pg.posts.length === n0 + 1 && !pg.$('cSend').disabled);
    pg.$('cSend').fire('click');
    await waitFor(() => pg.posts.length === n0 + 2);
    check('Skip: Send sends skip for that job, in one tap', pg.opened(n0 + 1).json.act === 'skip' && pg.opened(n0 + 1).json.h === 'hjobqa');
    pg.answer(n0 + 1, { kind: 'ack', act: 'skip', ok: true, say: '#14 skipped' });
    await pg.run(4000);
    type(pg.$('cText'), 'yes, commit it ' + HANGUL);
    check('the box counts bytes as the alert form does, and keeps a draft for this chat', /bytes$/.test(pg.$('cCount')._text) && !pg.$('cSend').disabled &&
        store.get('chatq-cdraft:claude:2b3c4d5e') === 'yes, commit it ' + HANGUL);
    pg.$('cSend').fire('click');
    await waitFor(() => pg.posts.length === n0 + 3);
    const sendMsg = pg.opened(n0 + 2);
    check('Send: the act send, the chat\'s handle, the first 8 of its id, the text', sendMsg.json.act === 'send' && sendMsg.json.h === 'hbusya' && sendMsg.json.id === '2b3c4d5e' &&
        sendMsg.json.text === 'yes, commit it ' + HANGUL && Object.keys(sendMsg.json).join() === 'v,act,h,id,text,nonce,ts');
    await pg.run(50000);
    check('no ack in 45 s: said, and Send says Try again - the one button, none in the status box - the draft kept', /Sent, but no answer yet/.test(pg.$('cStatusText')._text) && !pg.$('cAgain') &&
        store.get('chatq-cdraft:claude:2b3c4d5e') === 'yes, commit it ' + HANGUL && pg.$('cSend').textContent === 'Try again',
        pg.$('cStatusText')._text + ' | ' + pg.$('cSend').textContent + ' | ' + store.get('chatq-cdraft:claude:2b3c4d5e'));
    pg.$('cSend').fire('click');
    await waitFor(() => pg.posts.length === n0 + 4);
    check('Send, saying Try again, posts the very same message, so the PC drops a copy', pg.posts[n0 + 3].o.body === pg.posts[n0 + 2].o.body);
    pg.answer(n0 + 3, { kind: 'ack', act: 'send', ok: false, say: 'that chat moved on at the PC - the list is out of date, refresh it' });
    await pg.run(4000);
    await waitFor(() => pg.posts.length === n0 + 5);
    check('an ack "out of date": back to the board, asked for afresh, the refusal said there - the draft kept for the chat', !pg.$('board').hidden && pg.$('chat').hidden &&
        pg.opened(n0 + 4).json.act === 'board' && /that chat moved on at the PC - the list is out of date, refresh it\./.test(pg.$('bNote')._text) &&
        store.get('chatq-cdraft:claude:2b3c4d5e') === 'yes, commit it ' + HANGUL, pg.$('bNote')._text + ' / board hidden ' + pg.$('board').hidden);
    pg.answer(n0 + 4, board);
    await pg.run(4000);
    check('the new board keeps saying it until a chat is opened', /moved on at the PC/.test(pg.$('bNote')._text), pg.$('bNote')._text);
    pg.row('Parser').fire('click');
    check('the chat opened again, as the new board has it: the text back from its draft', !pg.$('chat').hidden && pg.$('cText').value === 'yes, commit it ' + HANGUL &&
        pg.$('cStatus').hidden, pg.$('cText').value);
    await waitFor(() => pg.posts.length === n0 + 6);
    const readMsg = pg.opened(n0 + 5);
    pg.answer(n0 + 5, { kind: 'reply', event: '', title: 'Parser', at: iso(clock), cut: 1234, parts: [{ t: 'text', s: 'Done. Run `npm test`:\n```\nok 12\n```' }, { t: 'tool', s: 'Bash npm test' }] });
    await pg.run(4000);
    const panel = pg.all('cAnswer');
    check('Read the last answer: act read with the chat\'s handle, and the turn drawn - code, a fence as one line, the tool, what was cut', readMsg.json.act === 'read' && readMsg.json.h === 'hbusya' &&
        !pg.$('cAnswer').hidden && pg.$('cAnswer').getAttribute('data-state') === 'shown' && panel.some((e) => e.className === 'codeline' && e._text === '[code, 1 line]') && !panel.some((e) => e.tagName === 'PRE') && panel.some((e) => e.tagName === 'CODE' && e._text === 'npm test') &&
        panel.some((e) => e.className === 'tool' && /Bash npm test/.test(e._text)) && /The first 1,234 characters are left out\./.test(pg.text(pg.$('cAnswer'))), pg.text(pg.$('cAnswer')));

    check('Read the last answer: a paragraph and a fence are two Claude bubbles, one CLAUDE header heading the turn, the tool line after them', panel.filter((e) => e.className === 'msg').length === 2 &&
        panel.filter((e) => e.className === 'who').length === 1 && /^CLAUDE \u00b7 \d\d:\d\d$/.test(panel.find((e) => e.className === 'who')._text) &&
        panel.findIndex((e) => e.className === 'who') < panel.findIndex((e) => e.className === 'msg') && panel.findIndex((e) => e.className === 'msg') < panel.findIndex((e) => e.className === 'tool'));
    // C2: the talk is the one scroller, opened at the foot, kept there only if you were
    const cssHas = (re) => re.test(html);
    check('the chat view is the screen\'s height with the talk the one scroller; the 40vh answer box is gone',
        cssHas(/#chat:has\(\.talk > :not\(\.more\):not\(\[hidden\]\)\) \{ height: 100vh; height: 100dvh; \}/) &&
        cssHas(/#chat \.talk \{ flex: 1 1 auto; min-height: 9rem; overflow-y: auto;/) && cssHas(/#chat > :not\(\.talk\) \{ flex-shrink: 0; \}/) &&
        !/\.chat \.answer \.abody \{ max-height: 40vh/.test(html) && /id="cTalk" class="talk"/.test(html));
    check('the talk keeps a box worth reading (9rem) with the keyboard down too, so a tall head and compose area cannot squeeze it to nothing',
        !/#chat \.talk \{[^}]*min-height: 0/.test(html) && !/@media \(max-height: 520px\) \{[^}]*#chat \.talk \{ min-height/.test(html));
    // D1: the alert page (#app) the same, in rules of its own - #chat's above stay as pinned
    check('the alert page is the screen\'s height with its talk the one scroller: four rules of #app\'s own, its talk "aTalk"',
        cssHas(/#app:has\(\.talk > :not\(\.more\):not\(\[hidden\]\)\) \{ height: 100vh; height: 100dvh; \}/) && cssHas(/#app > :not\(\.talk\) \{ flex-shrink: 0; \}/) &&
        cssHas(/#app \.talk \{ flex: 1 1 auto; min-height: 9rem; overflow-y: auto; overflow-anchor: none; overscroll-behavior-y: contain; scrollbar-width: thin; padding-bottom: 8px; \}/) &&
        cssHas(/#app \.talk > \* \{ flex-shrink: 0; \}/) && /id="aTalk" class="talk"/.test(html) && !/<div class="talk">/.test(html));
    check('the alert\'s talk keeps its 9rem with the keyboard up too: no min-height 0, no #app .talk rule in a 520 px block; its scrollbar red in the dark look',
        !/#app \.talk \{[^}]*min-height: 0/.test(html) && !/@media \(max-height: 520px\) \{[^@]*#app \.talk/.test(html) && cssHas(/#chat \.talk, #app \.talk \{ scrollbar-color: var\(--hud-red\) transparent; \}/));
    check('earlier messages on the alert page: its pages as the chat view\'s, its last answer\'s "left out" line hidden once a page is drawn, the pull kept from the page reload only while its line is up',
        cssHas(/\.chat \.earlier #aPages \{ display: flex; flex-direction: column; \}/) && cssHas(/#app\[data-earlier\] #answer \.acut \{ display: none; \}/) &&
        cssHas(/html:has\(#app:not\(\[hidden\]\) #aEarlier:not\(\[hidden\]\)\) \{ overscroll-behavior-y: contain; \}/) && /<div id="aEarlier" class="earlier" hidden>/.test(html));
    const talk = pg.$('cTalk');
    pg.$('cBack').fire('click');
    pg.row('Parser').fire('click');
    talk.scrollHeight = 1000; talk.clientHeight = 400;
    const pf = pg.posts.length;
    await readOf(pg, pf);
    const rdIdx = pg.posts.map((x, i) => i).filter((i) => i >= pf && pg.opened(i).json.act === 'read')[0];
    pg.answer(rdIdx, { kind: 'reply', event: '', title: 'Parser', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'Run it:\n```\none\ntwo\nthree\n```\n```\n```\n| a | b |\n|---|---|\n| 1 | 2 |' }] });
    await pg.run(4000);
    const p2 = pg.all('cAnswer');
    check('an answer drawn at the foot keeps the talk at the foot', talk.scrollTop === 1000, String(talk.scrollTop));
    // C3: a fence is one muted line - its line count, 1 line singular, an empty one 0 lines; a table stays a table
    check('the chat view: a fence is one line "[code, N lines]", an empty one 0, a table still a table', p2.filter((e) => e.className === 'codeline').map((e) => e._text).join('|') === '[code, 3 lines]|[code, 0 lines]' &&
        !p2.some((e) => e.tagName === 'PRE' && e.className !== 'tbl') && p2.some((e) => e.tagName === 'PRE' && e.className === 'tbl'), p2.filter((e) => e.className === 'codeline').map((e) => e._text).join('|'));
    check('Copy still has the fence: the text is the part\'s own', B.answerText([{ t: 'text', s: 'Run it:\n```\none\n```' }]).indexOf('```\none\n```') > 0);
    // read above the foot: a redraw does not pull you down; back at the foot it does
    talk.scrollTop = 100; talk.fire('scroll');
    p2.find((e) => e._text === 'Copy').fire('click');
    check('scrolled up: a redraw of the answer leaves the talk where it was', talk.scrollTop === 100, String(talk.scrollTop));
    talk.scrollTop = 598; talk.fire('scroll');
    pg.all('cAnswer').find((e) => e._text === 'Copy').fire('click');
    check('within a few px of the foot counts as the foot: a redraw takes it to the end', talk.scrollTop === 1000, String(talk.scrollTop));
    // back, the refresh budget, a hidden page
    pg.$('cBack').fire('click');
    check('back: the board again', !pg.$('board').hidden && pg.$('chat').hidden);
    // an open chat whose own mode the overlay read: the chip says it
    pg.row('Notify feature').fire('click');
    const notifyMode = pg.$('cMode')._text;
    pg.$('cBack').fire('click');
    check('a board chat whose mode the PC read: the chat view says its own, not the cap', notifyMode === 'plan' && !pg.$('board').hidden, notifyMode);
    let p0 = pg.posts.length;
    await pg.run(31000);
    // the refresh's timer does not hand run() its sealing: waited for
    await waitFor(() => pg.posts.length > p0);
    const refreshed = pg.posts.length > p0 && pg.opened(pg.posts.length - 1).json.act === 'board';
    pg.answer(pg.posts.length - 1, board);
    await pg.run(4000);
    check('in view, the board asks again every 30 s', refreshed);
    pg.doc.visibilityState = 'hidden';
    p0 = pg.posts.length;
    await pg.run(31000);
    // an ask still sealing has no post yet, but has greyed Refresh: askBoard
    // does that before its first await
    const whileHidden = pg.posts.length - p0 + (pg.$('bRefresh').disabled ? 1 : 0);
    pg.doc.visibilityState = 'visible';
    (pg.doc.on.visibilitychange || []).forEach((fn) => fn());
    await waitFor(() => pg.posts.length > p0);
    check('hidden, it asks nothing; seen again, it asks at once', whileHidden === 0 && pg.posts.length === p0 + 1);
    pg.answer(pg.posts.length - 1, board);
    await pg.run(4000);
    clock += 11 * 60000;
    p0 = pg.posts.length;
    await pg.run(31000);
    check('after 10 minutes it stops, and says Paused - tap the refresh button', pg.posts.length === p0 && !pg.$('bRefresh').disabled && /Paused - tap the refresh button\./.test(pg.$('bNote')._text));
    pg.$('bRefresh').fire('click');
    await waitFor(() => pg.posts.length === p0 + 1);
    check('Refresh asks again, and the budget starts over', pg.opened(p0).json.act === 'board');
    pg.answer(p0, Object.assign({}, board, { left: 12, from: 'scan' }));
    await pg.run(4000);
    check('the board\'s notices: from a scan, and few refreshes left today', /overlay is not running/.test(pg.$('bNote')._text) && /Few refreshes left today/.test(pg.$('bNote')._text));

    // Older chats: the PC's list, asked for once, drawn under the board's
    const olderBtn = pg.all('bList').find((e) => e.id === 'bOlder');
    p0 = pg.posts.length;
    olderBtn.fire('click');
    await waitFor(() => pg.posts.length === p0 + 1);
    const lq = pg.opened(p0);
    const listAnswer = { kind: 'list', host: 'DESKTOP-M15B07E', cap: 'acceptEdits', compose: true, more: 40, folders: [],
        chats: [{ h: 'hlista', id: '2b3c4d5e', p: 'claude', t: 'Parser (the board has it)', f: 'parser', m: 'acceptEdits', mc: true, known: true, a: iso(clock), live: 'busy', q: 1, ni: 0 },
            { h: 'hlistb', id: '7a8b9c0d', p: 'codex', t: 'Codex thread', f: 'svc', w: 'D:\\src', m: 'workspace-write', mc: true, known: true, a: iso(clock - 3 * 86400000), live: '', q: 0, ni: 0 },
            { h: 'hlistc', id: '8b9c0d1e', p: 'claude', t: 'Old chat ' + HANGUL, f: 'docs', m: 'default', mc: false, known: true, a: iso(clock - 5 * 86400000), live: '', q: 0, ni: 0 }] };
    pg.answer(p0, listAnswer);
    await pg.run(4000);
    const olderRowsDrawn = pg.rows().filter((r) => r.getAttribute('data-sec') === 'older');
    check('Older chats: one list act; its chats the board does not show drawn under the board\'s, "+40 older chats"', lq.json.act === 'list' &&
        pg.heads().slice(-1)[0] === 'older' && olderRowsDrawn.length === 2 && /\+40 older chats are not listed\./.test(pg.text(pg.$('bList'))) &&
        !pg.all('bList').some((e) => e.id === 'bOlder'), pg.heads().join() + ' / ' + olderRowsDrawn.length);
    const fromCx = pg.posts.length;
    pg.row('Codex thread').fire('click');
    check('an older Codex chat: its folder and provider, its own mode brought down, no act to tap (its last answer is read as it opens), the box',
        pg.$('cTitle')._text === 'Codex thread' && pg.$('cProj')._text === 'svc' && pg.$('cMeta')._text === 'codex' && pg.$('cMode')._text === 'workspace-write (phone\'s limit)' &&
        pg.$('cActs').hidden && !pg.$('cCompose').hidden && pg.$('cState')._text === 'a message goes next', pg.$('cMeta')._text + ' / ' + pg.$('cMode')._text);
    await readOf(pg, fromCx);
    check('and opening it asks for its last answer: one read act, h the list\'s handle for it',
        pg.posts.slice(fromCx).some((p, i) => { const j = pg.opened(fromCx + i).json; return j.act === 'read' && j.h === 'hlistb'; }));
    // typed into the chat view's box and sent: the count of posts before it
    // (after the last-answer read a chat's view posts as it opens)
    const sendText = async (v) => { await pg.run(1000); type(pg.$('cText'), v); const n = pg.posts.length; pg.$('cSend').fire('click'); await waitFor(() => pg.posts.length === n + 1); return n; };
    p0 = await sendText('rerun the tests');
    const ls = pg.opened(p0);
    check('Send to it: the act send with the list\'s handle and the first 8 of its id; its draft kept under codex', ls.json.act === 'send' && ls.json.h === 'hlistb' &&
        ls.json.id === '7a8b9c0d' && ls.json.text === 'rerun the tests' && store.get('chatq-cdraft:codex:7a8b9c0d') === 'rerun the tests');
    pg.answer(p0, { kind: 'ack', act: 'send', ok: true, say: 'queued #16 for Codex thread' });
    await pg.run(4000);
    pg.$('cBack').fire('click');
    // a board asked for again greys Refresh at once, its post only once
    // sealed: whether it asked read now, the post waited for
    let asking = pg.$('bRefresh').disabled;
    await pg.run(4000);
    if (asking) { await waitFor(() => pg.posts.length > p0 + 1); pg.answer(pg.posts.length - 1, board); await pg.run(4000); }
    // an older chat that moved on: its handle comes only from the list, so the
    // list is asked for again with the board - a board alone would leave it
    let fromP = pg.posts.length;
    pg.row('Old chat').fire('click');
    await readOf(pg, fromP);
    p0 = await sendText('and the docs');
    pg.answer(p0, { kind: 'ack', act: 'send', ok: false, say: 'that chat moved on at the PC - the list is out of date, refresh it' });
    await pg.run(4000);
    await waitFor(() => pg.posts.length === p0 + 3);
    const reAsked = [pg.opened(p0 + 1).json.act, pg.opened(p0 + 2).json.act].sort().join();
    check('an older chat moved on: back to the board, and the older chats asked for again with it, the draft kept', !pg.$('board').hidden && reAsked === 'board,list' &&
        store.get('chatq-cdraft:claude:8b9c0d1e') === 'and the docs', reAsked);
    const listAgain = Object.assign({}, listAnswer, { chats: listAnswer.chats.map((c) => Object.assign({}, c, c.id === '8b9c0d1e' ? { h: 'hlistx' } : {})) });
    for (const i of [p0 + 1, p0 + 2]) pg.answer(i, pg.opened(i).json.act === 'list' ? listAgain : board);
    await pg.run(4000);
    fromP = pg.posts.length;
    pg.row('Old chat').fire('click');
    check('opened again from the list asked for afresh: its draft back', pg.$('cText').value === 'and the docs', pg.$('cText').value);
    await pg.run(1000);
    await readOf(pg, fromP);
    p0 = pg.posts.length;
    pg.$('cSend').fire('click');
    await waitFor(() => pg.posts.length === p0 + 1);
    check('and its send goes with the list\'s fresh handle', pg.opened(p0).json.h === 'hlistx', pg.opened(p0).json.h);
    // left before the answer came: it lands in no other chat's view
    pg.$('cBack').fire('click');
    pg.row('Codex thread').fire('click');
    type(pg.$('cText'), 'for the codex one');
    pg.answer(p0, { kind: 'ack', act: 'send', ok: true, say: 'queued #17 for Old chat' });
    await pg.run(4000);
    check('an answer to a view left since changes nothing in the one opened after it: its text, its draft, its status', pg.$('cTitle')._text === 'Codex thread' &&
        pg.$('cText').value === 'for the codex one' && store.get('chatq-cdraft:codex:7a8b9c0d') === 'for the codex one' && pg.$('cStatus').hidden,
        pg.$('cText').value + ' / ' + pg.$('cStatusText')._text);
    type(pg.$('cText'), '');
    pg.$('cBack').fire('click');
    asking = pg.$('bRefresh').disabled;
    await pg.run(4000);
    if (asking) { await waitFor(() => pg.posts.length > p0 + 1); pg.answer(pg.posts.length - 1, board); await pg.run(4000); }

    // + New chat: the folders, then the new chat's view
    pg.$('bNew').fire('click');
    const folders = pg.all('cList').filter((e) => e.className === 'row');
    check('+ New chat: the folders chatq knows, as rows', !pg.$('chat').hidden && folders.length === 2 && pg.$('cTitle')._text === 'New chat' && pg.$('cCompose').hidden);
    folders[0].fire('click');
    check('a folder: "New chat in proj_AS-BW", a name, the mode it runs in', pg.$('cTitle')._text === 'New chat in proj_AS-BW' && !pg.$('cName').hidden &&
        pg.$('cMode')._text === 'default - anything that would ask is denied' && !pg.$('cCompose').hidden);
    pg.$('cName').value = 'Docs pass';
    p0 = await sendText('write the docs');
    const nw = pg.opened(p0);
    check('Send: the act new with the folder\'s handle, the name and the text', nw.json.act === 'new' && nw.json.h === 'hfolda' && nw.json.name === 'Docs pass' && nw.json.text === 'write the docs');
    pg.answer(p0, { kind: 'ack', act: 'new', ok: true, say: 'new chat "Docs pass" queued as #15 in proj_AS-BW - runs in default' });
    await pg.run(4000);
    check('an ack ok: the draft cleared', pg.$('cStatus').getAttribute('data-kind') === 'ok' && !store.has('chatq-cdraft:new:proj_AS-BW') && pg.$('cText').value === '');

    // nobody listening: the card, after 45 s
    const quiet = await load('');
    await waitFor(() => quiet.posts.length === 1);
    await quiet.run(50000);
    const card = quiet.all('bList').find((e) => e.getAttribute && e.getAttribute('data-kind') === 'nolisten');
    check('no answer in 45 s: "No answer from the PC", how to have it listen, the older-PC line, the phone\'s code, Try again', !!card && /No answer from the PC/.test(quiet.text(card)) &&
        /chatnotify -Listen always/.test(quiet.text(card)) && /older than 0\.9\.0/.test(quiet.text(card)) && quiet.text(card).indexOf(code.slice(0, 3) + ' ' + code.slice(3)) >= 0);

    // ntfy.sh's 429 on the board's ask: a minute's wait, then the very same
    // message again; the count rides on the next ask (rl, after ts) and is
    // taken off once that one went
    local.delete('chatq-limited');
    const lim = await load('', { postAnswer: { ok: false, status: 429 } });
    await waitFor(() => lim.posts.length === 1 && lim.$('bStatusText').textContent === 'ntfy.sh is rate limiting - sending again in 60 s (2 of 3)…');
    check('the board\'s ask refused with 429: counted, said, no rl on that one', local.get('chatq-limited') === '1' && lim.opened(0).json.rl === undefined);
    lim.postAnswer = null;
    await lim.run(60000);
    await waitFor(() => lim.posts.length === 2);
    check('a minute on: the very same message again', lim.posts[1].o.body === lim.posts[0].o.body && local.get('chatq-limited') === '1');
    const lim2 = await load('');
    await waitFor(() => lim2.posts.length === 1);
    const lj = lim2.opened(0).json;
    check('the next ask carries the count after ts, and once it went the count is gone',
        lj.rl === 1 && Object.keys(lj).slice(-3).join() === 'nonce,ts,rl' && !local.has('chatq-limited'), JSON.stringify(lj));

    // a waiting chat's question on the board - before
    // any alert's page, which the bare page would go back to
    const askObj = { k: 'toolu_askone', at: iso(clock), more: 0, cut: false, q: [
        { h: 'Stability log', t: 'Which way? ' + HANGUL, m: false, o: [{ l: 'Integrate (recommended)', d: 'One rolling file' }, { l: 'Just delete it', d: 'Less code' }] },
        { h: 'Reach', t: 'Where are the gateways?', m: true, o: [{ l: 'Bench', d: '' }, { l: 'Site fleet', d: 'behind the relay' }] }] };
    const qBoard = await load('');
    await waitFor(() => qBoard.posts.length === 1);
    const qbWait = Object.assign({}, board.open[0], { what: '2 questions: Stability log, Reach', ask: askObj });
    qBoard.answer(0, Object.assign({}, board, { open: [qbWait, board.open[1]] }));
    await qBoard.run(4000);
    const qRow = qBoard.row('Radar');
    check('the board: the waiting row says what it asks', !!qRow && /2 questions: Stability log, Reach/.test(qBoard.text(qRow)), qRow ? qBoard.text(qRow) : 'no row');
    qRow.fire('click');
    check('its chat view: the question drawn, every option with its description', !qBoard.$('cAsk').hidden && /Site fleet/.test(qBoard.text(qBoard.$('cAsk'))) &&
        /behind the relay/.test(qBoard.text(qBoard.$('cAsk'))) && /Answer it at the PC\./.test(qBoard.text(qBoard.$('cAsk'))));
    qBoard.$('cBack').fire('click');
    qBoard.row('Parser').fire('click');
    check('another chat\'s view: no question left over from the last', qBoard.$('cAsk').hidden);

    // the chat view's box as the alert page's: the count near the limit,
    // Ctrl+Enter, and an alert's link that comes while a send is out
    // what the alert's page leaves in storage is taken out again below
    const kStore = new Map(store), kLocal = new Map(local);
    const kB = await load('');
    await waitFor(() => kB.posts.length === 1);
    kB.answer(0, board);
    await kB.run(4000);
    kB.row('Parser').fire('click');
    await readOf(kB, 1);
    const ctrlEnter = { key: 'Enter', ctrlKey: true, preventDefault() { } };
    type(kB.$('cText'), 'x'.repeat(P.WARN_AT));
    check('the chat box near the limit: "N bytes left", as the alert form counts', /^\d+ bytes left$/.test(kB.$('cCount')._text) && kB.$('cCount').getAttribute('data-state') === 'warn' && !kB.$('cSend').disabled, kB.$('cCount')._text);
    type(kB.$('cText'), '');
    const kn = kB.posts.length;
    kB.$('cText').fire('keydown', ctrlEnter);
    await new Promise((r) => realSetTimeout(r, 20));
    check('Ctrl+Enter in an empty chat box sends nothing', kB.posts.length === kn && kB.$('cSend').disabled);
    type(kB.$('cText'), 'go on');
    check('the chat box far from the limit counts up', /^\d+ \/ \d+ bytes$/.test(kB.$('cCount')._text) && kB.$('cCount').getAttribute('data-state') === 'ok', kB.$('cCount')._text);
    // a send this browser's crypto cannot seal: said, and the view not left busy
    const realEncrypt = webcrypto.subtle.encrypt;
    webcrypto.subtle.encrypt = () => Promise.reject(new Error('no crypto'));
    kB.$('cText').fire('keydown', ctrlEnter);
    await new Promise((r) => realSetTimeout(r, 50));
    webcrypto.subtle.encrypt = realEncrypt;
    check('a send that cannot be sealed: nothing posted, Send free again', kB.posts.length === kn && !kB.$('cSend').disabled && !kB.$('cStatus').hidden, kB.text(kB.$('cStatus')));
    kB.$('cText').fire('keydown', ctrlEnter);
    await waitFor(() => kB.posts.length === kn + 1);
    check('Ctrl+Enter in the chat box sends as Send does', kB.posts.length === kn + 1 && kB.opened(kn).json.act === 'send' && kB.opened(kn).json.text === 'go on');
    kB.go('#v=2&a=wxyz234567&e=done&n=0&c=Feed&p=claude&j=live');
    await new Promise((r) => realSetTimeout(r, 20));
    check('an alert\'s link while the chat view\'s send is out: the chat view stays until the PC answers', !kB.$('chat').hidden && kB.$('app').hidden);
    kB.answer(kn, { kind: 'ack', act: 'send', ok: true, say: 'queued as #15' });
    await kB.run(4000);
    await waitFor(() => !kB.$('app').hidden);
    check('the answer in: the alert\'s page opens', !kB.$('app').hidden && kB.$('chat').hidden && !store.has('chatq-cdraft:claude:2b3c4d5e'));
    store.clear(); kStore.forEach((v, k) => store.set(k, v));
    local.clear(); kLocal.forEach((v, k) => local.set(k, v));
    // the held link opens on the way out by Board too, and the send left
    // behind does not hold the link after it
    const kC = await load('');
    const kHead = () => (kC.$('title')._text || '') + ' | ' + (kC.$('meta')._text || '');
    await waitFor(() => kC.posts.length === 1);
    kC.answer(0, board);
    await kC.run(4000);
    kC.row('Parser').fire('click');
    await readOf(kC, 1);
    type(kC.$('cText'), 'go on');
    const kc = kC.posts.length;
    kC.$('cSend').fire('click');
    await waitFor(() => kC.posts.length === kc + 1);
    kC.go('#v=2&a=wxyz234567&e=done&n=0&c=Feed&p=claude&j=live');
    await new Promise((r) => realSetTimeout(r, 20));
    kC.$('cBack').fire('click');
    await waitFor(() => !kC.$('app').hidden);
    check('Board while a link is held: the alert\'s page opens',!kC.$('app').hidden && kC.$('chat').hidden && /Feed/.test(kHead()), kHead().slice(0, 80));
    kC.go('#v=2&a=abcd234567&e=done&n=0&c=Other&p=claude&j=live');
    await new Promise((r) => realSetTimeout(r, 50));
    check('and the next link is not held by the send left behind', /Other/.test(kHead()), kHead().slice(0, 80));
    store.clear(); kStore.forEach((v, k) => store.set(k, v));
    local.clear(); kLocal.forEach((v, k) => local.set(k, v));

    // Part B: the question answered from the board's chat view - act answer
    // on the compose wire, its ack in the chat's status line
    const RID = 'mnopqrstuv', QH = 'QUJDREVGR0hJSktMTU5PUA';
    const askCan = (x) => Object.assign({}, askObj, { can: true, rid: RID, qh: QH, until: iso(clock + 3600000) }, x);
    const aBoard = await load('');
    await waitFor(() => aBoard.posts.length === 1);
    const soonRow = Object.assign({}, board.open[0], { h: 'hsoona', id8: '6a6b6c6d', t: 'Soon over', ask: askCan({ rid: 'soonsoonso', until: iso(clock + 90000) }) });
    const lateRow = Object.assign({}, board.open[0], { h: 'hlatea', id8: '7a7b7c7d', t: 'Late one', ask: askCan({ rid: 'latelatela', until: iso(clock - 60000) }) });
    const hookRow = Object.assign({}, board.open[0], { h: 'hhooka', id8: '8a8b8c8d', t: 'Hookless', ask: Object.assign({}, askObj, { can: false, why: 'hook' }) });
    const aBoardAnswer = Object.assign({}, board, { open: [Object.assign({}, board.open[0], { ask: askCan() }), soonRow, lateRow, hookRow, board.open[1]] });
    aBoard.answer(0, aBoardAnswer);
    await aBoard.run(4000);
    const inputs = (pg, id, type) => pg.all(id).filter((e) => e.tagName === 'INPUT' && (!type || e.type === type));
    const pick = (e, on) => { e.checked = on !== false; e.fire('change'); };
    // marked while answerable from here: CSS hides the prompt box and the
    // prefill, never Send
    const askMarked = (pg, id) => pg.$(id).getAttribute('data-asking') !== null;
    // the question has no button of its own: the page's one Send sends the
    // answer when it is the choice picked - the only choice (no rows) or
    // the ticked row. null when the answer is not a choice (no card, read-only,
    // late, sent).
    const sendOf = (pg, id) => {
        const chat = id === 'cAsk', foot = pg.$(chat ? 'cSend' : 'send'), rows = pg.acts(chat ? 'cActs' : 'more');
        if (foot.hidden || !askMarked(pg, chat ? 'chat' : 'app')) return null;
        const ans = rows.find((b) => b.getAttribute('data-act') === 'answer');
        return rows.length ? (ans && ans.getAttribute('aria-checked') === 'true' ? foot : null) : foot;
    };
    // the answer's row in the list, when it is listed beside others
    const ansRow = (pg, id) => pg.acts(id === 'cAsk' ? 'cActs' : 'more').find((b) => b.getAttribute('data-act') === 'answer');
    // until passes while the card is shown: read-only on the minute's tick
    aBoard.row('Soon over').fire('click');
    const soonHad = !!sendOf(aBoard, 'cAsk') && askMarked(aBoard, 'chat');
    await aBoard.run(125000);
    check('an answerable card whose until passes while shown: on the one-minute tick, read-only with the late words, no Send, the asking mark off',
        soonHad && !askMarked(aBoard, 'chat') && !sendOf(aBoard, 'cAsk') && inputs(aBoard, 'cAsk').length === 0 && /the phone could answer until \d\d:\d\d\./.test(aBoard.text(aBoard.$('cAsk'))), aBoard.text(aBoard.$('cAsk')));
    let n1 = aBoard.posts.length;
    aBoard.$('cBack').fire('click');
    await waitFor(() => aBoard.posts.length === n1 + 1);
    aBoard.answer(n1, Object.assign({}, aBoardAnswer, { open: [Object.assign({}, board.open[0], { ask: askCan() }), lateRow, hookRow, board.open[1]] }));
    await aBoard.run(4000);
    aBoard.row('Late one').fire('click');
    check('a card already past until: no controls, no Send, the late words', !aBoard.$('cAsk').hidden && !sendOf(aBoard, 'cAsk') && inputs(aBoard, 'cAsk').length === 0 &&
        /Answer it at the PC - the phone could answer until \d\d:\d\d\./.test(aBoard.text(aBoard.$('cAsk'))));
    aBoard.$('cBack').fire('click');
    aBoard.row('Hookless').fire('click');
    check('can false: the Part A card, its why in place of the footer, the prompt box kept', !sendOf(aBoard, 'cAsk') && !askMarked(aBoard, 'chat') && /no chatq hook holds this question/.test(aBoard.text(aBoard.$('cAsk'))) &&
        !/Answer it at the PC\.$/.test(aBoard.text(aBoard.$('cAsk'))));
    aBoard.$('cBack').fire('click');
    aBoard.row('Radar').fire('click');
    const radios = inputs(aBoard, 'cAsk', 'radio'), boxes = inputs(aBoard, 'cAsk', 'checkbox'), texts = inputs(aBoard, 'cAsk', 'text');
    const aSend = sendOf(aBoard, 'cAsk');
    check('answerable in the chat view: a radio group and Other for the single choice, checkboxes and Other for the multiple, Send answer off, the footer with the time',
        radios.length === 3 && boxes.length === 3 && texts.length === 2 && radios[0].name === radios[2].name && radios[0].name !== boxes[0].name && !!aSend && aSend.disabled &&
        aSend.textContent === 'Send answer' && /The PC's dialog stays open too - the first answer wins\. Until \d\d:\d\d\./.test(aBoard.text(aBoard.$('cAsk'))) &&
        /behind the relay/.test(aBoard.text(aBoard.$('cAsk'))) && askMarked(aBoard, 'chat'), radios.length + '/' + boxes.length + '/' + texts.length);
    check('the question has no button of its own: the card holds no button, the answer is the only choice (no radio) and the one Send, its own bubble reading Send answer, is not hidden by the asking mark',
        aBoard.all('cAsk').every((e) => e.tagName !== 'BUTTON') && aBoard.acts('cActs').length === 0 && aBoard.place('cActs') === 'alone' && aSend === aBoard.$('cSend') && !aSend.hidden &&
        /\[data-asking\] \.compose, \[data-asking\] #prefill, \[data-asking\] #chosen \{ display: none; \}/.test(html) && !/\.asend/.test(html));
    pick(radios[0]);
    const offOne = aSend.disabled;
    pick(boxes[1]);
    type(texts[1], 'free text ' + HANGUL);
    check('Send answer off until every question has an answer; typing in Other chooses it', offOne && !aSend.disabled && boxes[2].checked === true && radios[0].checked === true &&
        !radios[1].checked);
    const adraft = store.get('chatq-adraft:' + RID);
    check('the draft, per rid: the choices and the Other texts only', adraft === JSON.stringify({ pick: [[0], [1]], other: [false, true], text: ['', 'free text ' + HANGUL] }), adraft);
    aBoard.$('cBack').fire('click');
    let before = aBoard.posts.length;
    aBoard.row('Radar').fire('click');
    const r2 = inputs(aBoard, 'cAsk', 'radio'), b2 = inputs(aBoard, 'cAsk', 'checkbox'), t2 = inputs(aBoard, 'cAsk', 'text');
    check('drawn again: the draft restored - the choices checked, the Other text back, Send on', r2[0].checked && b2[1].checked && b2[2].checked && !b2[0].checked &&
        t2[1].value === 'free text ' + HANGUL && !sendOf(aBoard, 'cAsk').disabled);
    const bSend = sendOf(aBoard, 'cAsk');
    await aBoard.run(1000);
    await readOf(aBoard, before);
    n1 = aBoard.posts.length;
    bSend.fire('click');
    clock += 120;
    bSend.fire('click');
    await waitFor(() => aBoard.posts.length === n1 + 1);
    await new Promise((r) => realSetTimeout(r, 30));
    const earlyB = aBoard.posts.length;
    const ansB = aBoard.opened(n1);
    check('Send answer: one tap sends, as a prompt\'s Send does; a double tap\'s second half sends nothing more', earlyB === n1 + 1 && !!ansB);
    check('the answer on the compose wire: act answer, the row\'s handle and id, rid, qh, a and o as chosen - in the watcher\'s key order, no label',
        !!ansB && ansB.json.act === 'answer' && ansB.json.h === 'hwaita' && ansB.json.id === '1a2b3c4d' && ansB.json.rid === RID && ansB.json.qh === QH &&
        JSON.stringify(ansB.json.a) === '[[0],[1]]' && JSON.stringify(ansB.json.o) === JSON.stringify(['', 'free text ' + HANGUL]) &&
        Object.keys(ansB.json).join() === 'v,act,h,id,rid,qh,a,o,nonce,ts' && ansB.text.indexOf('Site fleet') < 0, ansB && ansB.text);
    aBoard.answer(n1, { kind: 'ack', act: 'answer', ok: false, say: 'that chat moved on at the PC - the list is out of date, refresh it' });
    await aBoard.run(4000);
    await waitFor(() => aBoard.posts.length === n1 + 2);
    check('an ack "out of date": back to the board, asked for afresh, the refusal said there - the draft kept', !aBoard.$('board').hidden && aBoard.opened(n1 + 1).json.act === 'board' &&
        /out of date/.test(aBoard.$('bNote')._text) && store.get('chatq-adraft:' + RID) === adraft);
    aBoard.answer(n1 + 1, aBoardAnswer);
    await aBoard.run(4000);
    before = aBoard.posts.length;
    aBoard.row('Radar').fire('click');
    const cSendA = sendOf(aBoard, 'cAsk');
    await aBoard.run(1000);
    await readOf(aBoard, before);
    const readAt = aBoard.posts.length - 1;
    n1 = aBoard.posts.length;
    cSendA.fire('click');
    await waitFor(() => aBoard.posts.length === n1 + 1 && /Sent - waiting/.test(aBoard.$('cStatusText')._text));
    check('sent again from the restored draft: the same answer', JSON.stringify(aBoard.opened(n1).json.a) === '[[0],[1]]' && /Sent - waiting for the PC/.test(aBoard.$('cStatusText').textContent));
    aBoard.answer(n1, { kind: 'ack', act: 'answer', ok: true, say: 'sent your answer to Radar viewer - it goes on, unless it was answered at the PC first' });
    await aBoard.run(4000);
    check('its ack ok: said in the chat\'s status line, in green; the draft gone; the answer has left the choices - the prompt box is back, Send is the message\'s (off, the box empty), the inputs off', aBoard.$('cStatus').getAttribute('data-kind') === 'ok' &&
        aBoard.$('cStatusText')._text === 'sent your answer to Radar viewer - it goes on, unless it was answered at the PC first' && !store.has('chatq-adraft:' + RID) &&
        !sendOf(aBoard, 'cAsk') && !askMarked(aBoard, 'chat') && !ansRow(aBoard, 'cAsk') && aBoard.$('cActs').hidden && aBoard.place('cActs') === 'box' && aBoard.$('cSend').textContent === 'Send' && aBoard.$('cSend').disabled &&
        inputs(aBoard, 'cAsk').length > 0 && inputs(aBoard, 'cAsk').every((e) => e.disabled), aBoard.$('cStatusText')._text);
    check('and the answer cannot go twice: a tap on Send with nothing to send posts nothing', (() => { const n = aBoard.posts.length; aBoard.$('cSend').fire('click'); return aBoard.posts.length === n; })());
    // the chat view's own read leaves the row's question where it is
    // (the read the view sent as it opened)
    aBoard.answer(readAt, { kind: 'reply', event: '', title: 'Radar viewer', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'Which way do you want it?' }] });
    await aBoard.run(4000);
    check('Read the last answer in the chat view: a reply with no question leaves the row\'s card up (its answer sent - still off)', !aBoard.$('cAsk').hidden && inputs(aBoard, 'cAsk').length > 0 &&
        inputs(aBoard, 'cAsk').every((e) => e.disabled) && !sendOf(aBoard, 'cAsk') && aBoard.$('cAnswer').getAttribute('data-state') === 'shown');

    // a failed answer in the chat view: Send says Try again and sends the very
    // same sealed message (the PC drops a copy of one it got); other choices
    // are another message. Alone or in a list of choices, the answer's Send
    // reads Send answer. The alert page's twin is below (reads, reads2).
    for (const listed of [false, true]) {
        const rid = listed ? 'tryagainbb' : 'tryagainaa';
        const row = Object.assign({}, board.open[0], { h: listed ? 'hretrl' : 'hretrs', id8: listed ? '4a4b4c4d' : '3a3b3c3d', t: 'Retries', ask: askCan({ rid }) });
        if (listed) Object.assign(row, { state: 'waiting', jobs: [{ h: 'hjobrr', n: 22, s: 'queued', e: 'after #21', k: 'prompt' }] });
        const rb = await load('');
        await waitFor(() => rb.posts.length === 1);
        rb.answer(0, Object.assign({}, board, { open: [row] }));
        await rb.run(4000);
        const from = rb.posts.length;
        rb.row('Retries').fire('click');
        await rb.run(1000);
        await readOf(rb, from);
        const rr0 = inputs(rb, 'cAsk', 'radio'), rb0 = inputs(rb, 'cAsk', 'checkbox'), cs = rb.$('cSend');
        pick(rr0[0]);
        pick(rb0[0]);
        const word = 'Send answer', who = listed ? ' in a list' : ' alone';
        check('chat view, the answer' + who + ': Send reads ' + word + ' and is on once the question is answered', cs.textContent === word && !cs.disabled && askMarked(rb, 'chat') && (listed ? ansRow(rb, 'cAsk').getAttribute('aria-checked') === 'true' && rb.place('cActs') === 'by answer' : rb.place('cActs') === 'alone'));
        const n = rb.posts.length;
        rb.postAnswer = { ok: false, status: 503 };
        cs.fire('click');
        await waitFor(() => rb.posts.length === n + 1 && rb.$('cStatus').getAttribute('data-kind') === 'bad');
        const failed = rb.posts[n].o.body, fo = rb.opened(n);
        check('chat view, a failed answer' + who + ': one post, the answer act for that rid, and Send says Try again - on, not busy', !!fo && fo.json.act === 'answer' && fo.json.rid === rid && cs.textContent === 'Try again' && !cs.disabled);
        // other choices are another answer: Send says what it did before
        pick(rb0[1]);
        const edited = cs.textContent;
        pick(rb0[1], false);
        check('chat view, a failed answer' + who + ': changed, Send is not Try again; changed back to the very choices that failed, it is again', edited === word && cs.textContent === 'Try again', edited + ' / ' + cs.textContent);
        if (!listed) {
            rb.postAnswer = null;
            cs.fire('click');
            await waitFor(() => rb.posts.length === n + 2);
            check('chat view, Try again: the very same sealed message goes again, not a new seal of the answer', rb.posts[n + 1].o.body === failed);
        } else {
            pick(rb0[1]);
            rb.postAnswer = null;
            cs.fire('click');
            await waitFor(() => rb.posts.length === n + 2);
            const again = rb.opened(n + 1);
            check('chat view, other choices after a failure: sealed afresh - another message, the same rid, the new choices', rb.posts[n + 1].o.body !== failed && !!again && again.json.rid === rid && JSON.stringify(again.json.a) !== JSON.stringify(fo.json.a));
        }
    }

    // a chat with a question AND a queued job: the answer first in the list, the job's acts after it
    const lBoard = await load('');
    await waitFor(() => lBoard.posts.length === 1);
    const busyAsk = Object.assign({}, board.open[1], { h: 'hbusyq', id8: '9a9b9c9d', t: 'Asks and queues', state: 'waiting', ask: askCan({ rid: 'ggggghhhhh' }), jobs: [{ h: 'hjobqq', n: 21, s: 'queued', e: 'after #20', k: 'prompt' }] });
    lBoard.answer(0, Object.assign({}, board, { open: [busyAsk] }));
    await lBoard.run(4000);
    lBoard.row('Asks and queues').fire('click');
    const lRows = () => lBoard.acts('cActs');
    check('a chat with a question and a queued job: My answer first and ticked, then Send now and Skip - no message row while the question is open, Send says Send answer and waits for the answers',
        lRows().map((b) => b._text).join('|') === 'My answer|Send now|Skip #21' && lRows().map((b) => b.getAttribute('aria-checked')).join() === 'true,false,false' && lBoard.$('cSend').textContent === 'Send answer' && lBoard.place('cActs') === 'by answer' &&
        lBoard.$('cSend').disabled && askMarked(lBoard, 'chat'), lRows().map((b) => b._text).join('|'));
    lRows()[2].fire('click');
    check('picking Skip beside the open question: Send is on at once, the card still up and unanswered', !lBoard.$('cSend').disabled && !lBoard.$('cAsk').hidden && lRows()[2].getAttribute('aria-checked') === 'true');
    await lBoard.run(1000);

    // the talk opens at the question, not at its foot; the head says it can be answered here
    check('a question open: the card carries data-open, which puts the answer it came with out of the way; the state line says to answer below',
        lBoard.$('cAsk').getAttribute('data-open') === '' && lBoard.$('cState')._text === 'Asks you - answer below' && lBoard.$('cLine').getAttribute('data-keep') === null, lBoard.$('cState')._text);
    // Copy at the end of a long answer, the question over it still open
    {
        const at = lBoard.posts.findIndex((p, i) => lBoard.opened(i).json.act === 'read'), lTalk = lBoard.$('cTalk');
        lBoard.answer(at, { kind: 'reply', event: '', title: 'Asks', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'Long.' }] });
        await lBoard.run(4000);
        lTalk.scrollHeight = 1000; lTalk.clientHeight = 400;
        lTalk.scrollTop = 600; lTalk.fire('scroll');
        lBoard.all('cAnswer').find((e) => e._text === 'Copy').fire('click');
        await lBoard.run(100);
        check('Copy at the foot, a question open above: the talk stays at its foot, not back up to the question', lTalk.scrollTop === 1000, String(lTalk.scrollTop));
    }
    // its time runs out with the chat open: the head says again what a message would do
    clock += 3 * 3600 * 1000;
    await lBoard.run(60000);
    check('the question\'s time is up: the head no longer says to answer below, and the line stays with the keyboard up, as a message is not the answer',
        /^waits on you at the PC/.test(lBoard.$('cState')._text) && lBoard.$('cLine').getAttribute('data-keep') === 'state' && !askMarked(lBoard, 'chat'), lBoard.$('cState')._text);
    clock -= 3 * 3600 * 1000;

    // what was sent is in the talk; a fence opens; a chat read here has no dot;
    // the board's status stays in view and closes
    store.delete('chatq-seen');
    {
        const vBoard = await load('');
        await waitFor(() => vBoard.posts.length === 1);
        vBoard.answer(0, board);
        await vBoard.run(4000);
        const dots = () => vBoard.all('bList').filter((e) => e.className === 'nd').length, dots0 = dots();
        const rowPick = vBoard.row('Parser');
        rowPick.fire('click');
        await waitFor(() => vBoard.posts.length === 2);
        vBoard.answer(1, { kind: 'reply', event: '', title: 'Parser', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'Run it:\n```\none\ntwo\n```\nDone.' }] });
        await vBoard.run(4000);
        const line = () => vBoard.all('cAnswer').find((e) => e.className === 'codeline'), pres = () => vBoard.all('cAnswer').filter((e) => e.tagName === 'PRE').map((e) => vBoard.text(e).trim());
        const shut = line().getAttribute('aria-expanded') + pres().length;
        line().fire('click');
        const open1 = line().getAttribute('aria-expanded') + ' ' + pres().join();
        vBoard.all('cAnswer').find((e) => e._text === 'Copy').fire('click');
        await vBoard.run(100);
        const redrawn = line().getAttribute('aria-expanded') + ' ' + pres().join();
        const cc = vBoard.all('cAnswer').find((e) => e._text === 'Copy code');
        cc.fire('click');
        const ccText = cc.textContent;
        check('"Copy is blocked here" keeps its words', marksOn(cc) === '', marksOn(cc));
        line().fire('click');
        check('a fence: a button, shut; a tap opens the whole code with a Copy of its own, a redraw (Copy) keeps it open, a tap shuts it',
            line().tagName === 'BUTTON' && shut === 'false0' && open1 === 'true one\ntwo' && redrawn === open1 && ccText === 'Copy is blocked here' && line().getAttribute('aria-expanded') === 'false', [shut, open1, redrawn, ccText].join(' / '));
        const sent = () => vBoard.$('cSent').hidden ? '' : vBoard.$('cSent').kids.map((b) => b.className + ':' + b.kids.map((k) => k.textContent).join('|')).join();
        const bubbleMarks = () => vBoard.$('cSent').kids.map((b) => marksOn(b.kids[1])).join();
        let nv = vBoard.posts.length;
        type(vBoard.$('cText'), 'go on');
        vBoard.$('cSend').fire('click');
        await waitFor(() => vBoard.posts.length === nv + 1);
        const out1 = sent(), mark1 = bubbleMarks();
        vBoard.answer(nv, { kind: 'ack', act: 'send', ok: true, say: 'sent' });
        await vBoard.run(4000);
        const out2 = sent(), mark2 = bubbleMarks();
        check('the bubble\'s word is a mark: the hourglass while sending, the check once sent',
            mark1 === 'hold||true|sending\u2026|sending\u2026' && mark2 === 'done||true|sent|sent', mark1 + ' / ' + mark2);
        nv = vBoard.posts.length;
        vBoard.postAnswer = { ok: false, status: 503 };
        type(vBoard.$('cText'), 'and more');
        vBoard.$('cSend').fire('click');
        await waitFor(() => vBoard.posts.length === nv + 1 && vBoard.$('cStatus').getAttribute('data-kind') === 'bad');
        await vBoard.run(100);
        check('a message sent is a bubble at the foot of the talk, "sending", then "sent" when the PC has it; one that failed leaves again, its words in the box',
            out1 === 'cprompt msg sent:go on|sending\u2026' && out2 === 'cprompt msg sent:go on|sent' && sent() === out2 && vBoard.$('cText').value === 'and more', [out1, out2, sent()].join(' / '));
        type(vBoard.$('cText'), '');
        vBoard.postAnswer = null;
        nv = vBoard.posts.length;
        vBoard.$('cBack').fire('click');
        await waitFor(() => vBoard.posts.length === nv + 1);
        const gone = dots(), seenRow = Object.assign({}, board.open[1], { age: iso(clock) });
        vBoard.answer(nv, Object.assign({}, board, { open: [board.open[0], seenRow, board.open[2]] }));
        await vBoard.run(4000);
        check('a chat whose answer was read here loses its unread dot on the board; newer activity brings it back', dots0 === 2 && gone === 1 && dots() === 2, [dots0, gone, dots()].join());
        check('another chat\'s talk starts with no bubble', (vBoard.row('Parser').fire('click'), sent() === ''));
        vBoard.$('cBack').fire('click');
        await vBoard.run(4000);
        // Status' report: over the list, kept through the board's own refresh, gone when closed
        nv = vBoard.posts.length;
        vBoard.$('bStat').fire('click');
        await waitFor(() => vBoard.posts.length > nv && vBoard.opened(vBoard.posts.length - 1).json.act === 'status');
        vBoard.answer(vBoard.posts.length - 1, { kind: 'ack', act: 'status', ok: true, say: '#14 queued\n#12 needs you' });
        await vBoard.run(4000);
        const rep = () => vBoard.$('bStatus').hidden ? '' : vBoard.$('bStatusText')._text;
        const rep1 = rep(), closeShown = !vBoard.$('bClose').hidden, posts1 = vBoard.posts.length;
        await vBoard.run(45000);
        const asked = vBoard.posts.length > posts1, rep2 = rep();
        vBoard.$('bClose').fire('click');
        check('Status\' report stays, with Close, while the board refreshes itself; Close takes it away', /^#14 queued/.test(rep1) && closeShown && asked && rep2 === rep1 && rep() === '', [rep1, closeShown, asked, rep2, rep()].join(' / '));
        check('and it is in the board\'s head, which stays in view', /<div class="bhead">(?:(?!<\/?div class="b(?!head))[\s\S])*?id="bStatus"/.test(html) || html.indexOf('id="bStatus"') < html.indexOf('id="bUsage"'));

        // the page's look: chosen here, kept on the phone, the PC's own from the board
        const root = { vars: {}, attrs: {}, style: { setProperty(k, v) { root.vars[k] = v; }, removeProperty(k) { delete root.vars[k]; } }, setAttribute(k, v) { root.attrs[k] = v; }, removeAttribute(k) { delete root.attrs[k]; } };
        const metas = [0, 1].map(() => ({ c: '', setAttribute(k, v) { this.c = v; } }));
        const kBoard = await load('', { root, metas });
        await waitFor(() => kBoard.posts.length === 1);
        const hud0 = Object.keys(root.vars).length + ' ' + JSON.stringify(root.attrs) + ' ' + metas.map((m) => m.c).join();
        const choose = (v) => { kBoard.$('bLook').value = v; kBoard.$('bLook').fire('change'); };
        const seen = () => root.vars['--bg'] + ' ' + root.attrs['data-look'] + ' ' + root.style.colorScheme + ' ' + metas.map((m) => m.c).join();
        choose('panel');
        const panel1 = seen();
        choose('pc');
        const pc0 = seen() + ' ' + /has not said its theme/.test(kBoard.$('bLookNote')._text) + ' ' + kBoard.$('bLookNote').hidden;
        kBoard.answer(0, Object.assign({}, board, { look: { t: 'dark' } }));
        await kBoard.run(4000);
        const pc1 = seen() + ' ' + kBoard.$('bLookNote').hidden;
        const kept = local.get('chatq-look') + ' ' + local.get('chatq-look-pc');
        choose('hud');
        check('the look: the HUD is the page as it is, no variable set; Panel sets them, the mark, the scheme and the browser\'s bar; back to HUD takes them all off',
            hud0 === '0 {} #f4f5f7,#0a0c10' && panel1 === '#f6f8fa panel light #f6f8fa,#f6f8fa' && Object.keys(root.vars).length === 0 && !('data-look' in root.attrs) && root.style.colorScheme === '' && metas.map((m) => m.c).join() === '#f4f5f7,#0a0c10', [hud0, panel1, seen()].join(' / '));
        check('Match the PC: Panel and a note until a board says the PC\'s theme, then that; the choice and the theme are kept on the phone', pc0 === panel1 + ' true false' && pc1 === '#08080d panel dark #08080d,#08080d true' && kept === 'pc {"t":"dark"}', [pc0, pc1, kept].join(' / '));
        choose('pc');
        const root2 = { vars: {}, attrs: {}, style: { setProperty(k, v) { root2.vars[k] = v; }, removeProperty(k) { delete root2.vars[k]; } }, setAttribute(k, v) { root2.attrs[k] = v; }, removeAttribute(k) { delete root2.attrs[k]; } };
        await load('#v=2&a=hjkmn23457&e=done&n=6&c=x&p=claude&j=done&f=1', { root: root2, metas });
        check('and an alert\'s page, which asks for no board, has it at once', root2.vars['--bg'] === '#08080d' && root2.attrs['data-look'] === 'panel');
        store.delete('chatq-reply');
        local.delete('chatq-look');
        local.delete('chatq-look-pc');
    }

    // the chat itself at the PC: open, seen, unseen, archive, delete - what the
    // row's acts say, Archive and Delete held in the HUD, tapped twice in Panel
    {
        const with_ = (i, acts) => Object.assign({}, board.open[i], { acts });
        const tBoardOf = () => Object.assign({}, board, { queue: [], open: [with_(0, ['unseen', 'open']), with_(1, ['seen']), with_(2, ['seen', 'open', 'archive', 'delete', 'bogus'])] });
        const open2 = async (o) => {
            const p = await load('', o);
            await waitFor(() => p.posts.length === 1);
            p.answer(0, tBoardOf());
            await p.run(4000);
            return p;
        };
        // the chat view of a row, its own read of the last answer out of the way
        const view = async (p, t) => {
            const n = p.posts.length;
            p.row(t).fire('click');
            await readOf(p, n);
        };
        // each button's title is its words; what it shows is its icon
        const tools = (p) => p.$('cTools').hidden ? '' : p.$('cTools').kids.map((b) => b.title).join('|');
        const faces = (p) => p.$('cTools').kids.map((b) => b._text + b.kids.map((k) => k.className).join()).join('|');
        const tool = (p, act) => p.$('cTools').kids.find((b) => b.getAttribute('data-act') === act);
        const actsSent = (p) => p.posts.map((x, i) => p.opened(i).json).filter((j) => ['open', 'seen', 'unseen', 'archive', 'delete'].indexOf(j.act) >= 0);
        const down = { isPrimary: true, button: 0, clientX: 10, clientY: 10, preventDefault() { } };
        check('chatTools: what the row\'s acts say, in their order, an unknown one left out; none with compose off or from a PC that says no acts',
            B.chatTools(tBoardOf(), tBoardOf().open[2]).map((t) => t.act).join() === 'seen,open,archive,delete' && B.chatTools(tBoardOf(), board.open[2]).length === 0 &&
            B.chatTools(Object.assign(tBoardOf(), { compose: false }), tBoardOf().open[2]).length === 0 && B.chatTools(tBoardOf(), { h: 'x', acts: ['constructor', 'toString'] }).length === 0);

        const tp = await open2();
        await view(tp, 'Notify feature');
        check('the chat view: Mark read, Open on PC, Archive, Delete', tools(tp) === 'Mark read|Open on PC|Archive|Delete', tools(tp));
        const names = tp.$('cTools').kids.map((b) => b.getAttribute('aria-label')).join('|');
        check('each tool an icon alone, the words its accessible name - a held one says to hold',
            faces(tp) === 'ic ic-done|ic ic-monitor|ic ic-box|ic ic-bin' && names === 'Mark read|Open on PC|Archive, press and hold|Delete, press and hold', faces(tp) + ' / ' + names);
        // the HUD's hold: let go before 800 ms, nothing goes and the tip says how
        const del = tool(tp, 'delete');
        del.fire('pointerdown', down);
        const filling = del.getAttribute('data-hold');
        await tp.run(700);
        del.fire('pointerup', down);
        del.fire('click');
        await tp.run(1000);
        check('Delete let go at 700 ms: nothing sent, the fill gone, and the tip says to hold', filling === '1' && del.getAttribute('data-hold') === null && actsSent(tp).length === 0 && /^Hold to delete/.test(tp.$('cTip')._text), [filling, actsSent(tp).length, tp.$('cTip')._text].join());
        await tp.run(4000);
        check('the tip goes after 4 s', tp.$('cTip').hidden || !tp.$('cTip')._text);
        del.fire('pointerdown', down);
        del.fire('pointermove', Object.assign({}, down, { clientY: 30 }));
        await tp.run(1000);
        check('slid 20 px off: not done', actsSent(tp).length === 0);
        del.fire('pointerdown', Object.assign({}, down, { button: 2 }));
        await tp.run(1000);
        check('a right button held does nothing', actsSent(tp).length === 0);
        // left while the finger is down: the timer finds another view
        del.fire('pointerdown', down);
        tp.$('cBack').fire('click');
        await tp.run(1000);
        check('the view left with the finger down: nothing sent', actsSent(tp).length === 0);

        await view(tp, 'Notify feature');
        const nh = tp.posts.length;
        tool(tp, 'archive').fire('pointerdown', down);
        await tp.run(800);
        await waitFor(() => actsSent(tp).length === 1);
        const arch = actsSent(tp)[0];
        tool(tp, 'archive').fire('pointerup', down);
        check('Archive held 800 ms: one act, by the handle and the first 8 of the id, no text; its buttons off while it waits',
            !!arch && arch.act === 'archive' && arch.h === 'hidlea' && arch.id === '3c4d5e6f' && !('text' in arch) && tp.$('cTools').kids.every((b) => b.disabled), JSON.stringify(arch));
        const na = tp.posts.findIndex((x, i) => i >= nh && tp.opened(i).json.act === 'archive');
        tp.answer(na, { kind: 'ack', act: 'archive', ok: false, say: '"Notify feature" is working - archive it once it finishes.' });
        await tp.run(4000);
        check('refused: the PC\'s words, the chat view stays, the buttons on again', !tp.$('chat').hidden && /is working - archive it/.test(tp.$('cStatusText')._text) && tool(tp, 'archive').disabled === false, tp.$('cStatusText')._text);
        // Enter held is a press held; its repeats are not more of them
        const ent = { key: 'Enter', preventDefault() { } };
        tool(tp, 'delete').fire('keydown', ent);
        tool(tp, 'delete').fire('keydown', Object.assign({ repeat: true }, ent));
        await tp.run(800);
        await waitFor(() => actsSent(tp).length === 2);
        const nd = tp.posts.findIndex((x, i) => tp.opened(i).json.act === 'delete');
        check('Enter held does it as a finger does, once', actsSent(tp).length === 2 && nd > 0);
        store.set('chatq-cdraft:claude:3c4d5e6f', 'half a message');
        tp.answer(nd, { kind: 'ack', act: 'delete', ok: true, say: 'Deleted "Notify feature".' });
        await tp.run(4000);
        check('done: back on the board, its row gone at once, the draft too, and the PC\'s words', !tp.$('board').hidden && tp.$('chat').hidden && !tp.row('Notify feature') && !!tp.row('Radar') &&
            !store.has('chatq-cdraft:claude:3c4d5e6f') && /Deleted "Notify feature"/.test(tp.$('bStatusText')._text), tp.$('bStatusText')._text);

        // one tap each: the dot, and Open
        const sp = await open2();
        await view(sp, 'Radar');
        check('a waiting chat with no dot: Mark unread and Open on PC, no Archive or Delete', tools(sp) === 'Mark unread|Open on PC' && faces(sp) === 'ic ic-unread|ic ic-monitor', tools(sp) + ' / ' + faces(sp));
        tool(sp, 'unseen').fire('click');
        await waitFor(() => actsSent(sp).length === 1);
        sp.answer(sp.posts.length - 1, { kind: 'ack', act: 'unseen', ok: true, say: 'marked unread at the PC' });
        await sp.run(4000);
        check('Mark unread, one tap: said, and the button is Mark read now', actsSent(sp)[0].act === 'unseen' && actsSent(sp)[0].id === '1a2b3c4d' && tools(sp) === 'Mark read|Open on PC' && /marked unread/.test(sp.$('cStatusText')._text), tools(sp));
        tool(sp, 'open').fire('click');
        await waitFor(() => actsSent(sp).length === 2);
        sp.answer(sp.posts.length - 1, { kind: 'ack', act: 'open', ok: true, say: 'opened at the PC' });
        await sp.run(4000);
        check('Open on PC, one tap: said, the chat view stays', actsSent(sp)[1].act === 'open' && !sp.$('chat').hidden && /opened at the PC/.test(sp.$('cStatusText')._text));

        // a screen reader's click has no press before it: it asks twice
        const rp = await open2();
        await view(rp, 'Notify feature');
        tool(rp, 'delete').fire('click');
        await rp.run(700);
        const first = actsSent(rp).length;
        const asks = rp.$('cTip')._text;
        tool(rp, 'delete').fire('click');
        await waitFor(() => actsSent(rp).length === 1);
        check('a click with no press before it (a screen reader): asks, and a second one does it', first === 0 && /^Tap again to delete/.test(asks) && actsSent(rp).length === 1, asks);

        // and one that sends a press of no size along with it
        const vp = await open2();
        await view(vp, 'Notify feature');
        const virt = Object.assign({}, down, { pointerType: 'mouse', width: 1, height: 1, pressure: 0 });
        const vtap = () => { const b = tool(vp, 'delete'); b.fire('pointerdown', virt); b.fire('pointerup', virt); b.fire('click'); };
        vtap();
        await vp.run(700);
        const vfirst = actsSent(vp).length, vasks = vp.$('cTip')._text;
        vtap();
        await waitFor(() => actsSent(vp).length === 1);
        check('a screen reader that sends its own press: asks, and a second one does it', vfirst === 0 && /^Tap again to delete/.test(vasks) && actsSent(vp).length === 1, vasks);
        // Back while the PC has it: the answer still takes the chat off, and
        // a board asked for before it is not drawn over that
        vp.$('cBack').fire('click');
        check('left while it waits: the row is still there', !!vp.row('Notify feature'));
        vp.$('bRefresh').fire('click');
        await waitFor(() => vp.opened(vp.posts.length - 1).json.act === 'board');
        const vb = vp.posts.length - 1, vn = vp.posts.findIndex((x, i) => vp.opened(i).json.act === 'delete');
        vp.answer(vn, { kind: 'ack', act: 'delete', ok: true, say: 'Deleted "Notify feature".' });
        await vp.run(4000);
        const vgone = !vp.row('Notify feature') && /Deleted/.test(vp.$('bStatusText')._text);
        vp.answer(vb, tBoardOf());
        await vp.run(8000);
        await waitFor(() => vp.posts.length > vb + 1);
        check('answered after Back: its row goes, a board from before does not bring it back, and a new one is asked for',
            vgone && !vp.row('Notify feature') && vp.opened(vp.posts.length - 1).json.act === 'board', [vgone, !!vp.row('Notify feature'), vp.opened(vp.posts.length - 1).json.act].join());
        check('olderRows: an older chat keeps what the PC offers for it', B.olderRows({}, { chats: [{ h: 'h', id: '12345678', t: 'x', acts: ['open', 'delete'] }] })[0].acts.join() === 'open,delete');

        // Panel: a second tap, and a press held is no more than a tap
        const root = { attrs: {}, style: { setProperty() { }, removeProperty() { } }, setAttribute(k, v) { root.attrs[k] = v; }, getAttribute(k) { return k in root.attrs ? root.attrs[k] : null; }, removeAttribute(k) { delete root.attrs[k]; } };
        local.set('chatq-look', 'panel');
        const pp = await open2({ root, metas: [] });
        local.delete('chatq-look');
        await view(pp, 'Notify feature');
        tool(pp, 'archive').fire('pointerdown', down);
        await pp.run(1000);
        const heldP = actsSent(pp).length;
        tool(pp, 'archive').fire('click');
        const askP = tool(pp, 'archive')._text + ' ' + tool(pp, 'archive').getAttribute('aria-label');
        await pp.run(3100);
        const back = tool(pp, 'archive');
        check('armed, the button says "Sure?", its name with the act; left alone it has its icon and name back',
            askP === 'Sure? Archive, Sure?' && back.getAttribute('data-armed') === null && back._text === '' && back.kids.map((k) => k.className).join() === 'ic ic-box' && back.getAttribute('aria-label') === 'Archive', askP + ' / ' + faces(pp));
        tool(pp, 'archive').fire('click');
        tool(pp, 'archive').fire('click');
        await pp.run(100);
        const bounce = actsSent(pp).length;
        await pp.run(700);
        tool(pp, 'archive').fire('click');
        await waitFor(() => actsSent(pp).length === 1);
        check('the Panel look: a hold does nothing, the first tap asks, a bounce is not the second, the second does it', root.attrs['data-look'] === 'panel' && heldP === 0 && bounce === 0 && actsSent(pp).length === 1, [heldP, askP, bounce, actsSent(pp).length].join());
        store.clear(); kStore.forEach((v, k) => store.set(k, v));
        local.clear(); kLocal.forEach((v, k) => local.set(k, v));
    }

    // earlier messages in the chat view: a board of its own, the talk's height following what it holds
    const eBoard = await load('');
    await waitFor(() => eBoard.posts.length === 1);
    eBoard.answer(0, board);
    await eBoard.run(4000);
    const eTalk = eBoard.$('cTalk');
    // 100 px for each child of the pages, so a page drawn above moves the view down by as much
    Object.defineProperty(eTalk, 'scrollHeight', { get: () => 1000 + 100 * eBoard.$('cPages').kids.length, configurable: true });
    eTalk.clientHeight = 400;
    const eReadIdx = (n) => eBoard.posts.map((p, i) => i).filter((i) => i >= n && eBoard.opened(i).json.act === 'read')[0];
    const openParserE = async (reply) => {
        const n = eBoard.posts.length;
        eBoard.row('Parser').fire('click');
        await waitFor(() => eReadIdx(n) !== undefined);
        eBoard.answer(eReadIdx(n), Object.assign({ kind: 'reply', event: '', title: 'Parser', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'newest answer' }] }, reply));
        await eBoard.run(4000);
    };
    const earlierPosts = () => eBoard.posts.map((p, i) => i).filter((i) => eBoard.opened(i).json.act === 'earlier');
    const nextEarlier = async (had) => { await waitFor(() => earlierPosts().length > had); return earlierPosts()[had]; };
    const moreText = () => eBoard.$('cMore').textContent;
    const pageKinds = () => eBoard.$('cPages').kids.map((k) => k.className || k.tagName).join();
    const EARLY = { kind: 'earlier', top: false, cut: 0, parts: [{ t: 'you', s: 'older question' }, { t: 'text', s: 'older answer' }, { t: 'tool', s: 'Bash ls' }, { t: 'cmp', s: 'Conversation compacted \u00b7 13:02' }, { t: 'text', s: 'after it' }] };
    await openParserE({});
    check('a read with no from: no earlier line - the chat is not a Claude transcript the PC can page, or the PC is older', eBoard.$('cEarlier').hidden && moreText() === '' && eBoard.$('chat').getAttribute('data-earlier') === null);
    eBoard.$('cBack').fire('click');
    await openParserE({ from: 5000 });
    check('a read with a from: the line "Earlier messages - pull down, or tap" above the talk, on, no page yet, nothing asked', !eBoard.$('cEarlier').hidden && moreText() === B.EARLIER.idle &&
        !eBoard.$('cMore').disabled && eBoard.$('cPages').kids.length === 0 && earlierPosts().length === 0 && eBoard.$('cEarlier').getAttribute('data-x') === null);
    eTalk.scrollTop = 0; eTalk.fire('scroll');
    eBoard.$('cMore').fire('click');
    eBoard.$('cMore').fire('click');
    const e1 = await nextEarlier(0);
    check('a tap on the line: one earlier act, the chat\'s handle and the from the read gave, in the wire\'s key order - a second tap while it loads sends nothing; the line says it is getting them',
        earlierPosts().length === 1 && eBoard.opened(e1).json.h === 'hbusya' && eBoard.opened(e1).json.from === 5000 && Object.keys(eBoard.opened(e1).json).join() === 'v,act,h,from,nonce,ts' &&
        moreText() === B.EARLIER.loading && eBoard.$('cMore').disabled);
    check('getting them: the turning arrow in place of the line, which it still says',
        marksOn(eBoard.$('cMore')) === 'again turn||true|' + B.EARLIER.loading + '|' + B.EARLIER.loading, marksOn(eBoard.$('cMore')));
    eBoard.answer(e1, Object.assign({ from: 2000 }, EARLY));
    await eBoard.run(4000);
    check('the page: you as a sent bubble, the run of text and tool a body, the compaction a rule line, the rest a body - above the last answer, oldest first', pageKinds() === 'cprompt msg sent,abody,cmp,abody' &&
        eBoard.$('cPages').kids[0]._text === 'older question' && eBoard.$('cPages').kids[2]._text === 'Conversation compacted \u00b7 13:02' && /older answer/.test(eBoard.text(eBoard.$('cPages'))) &&
        /Bash ls/.test(eBoard.text(eBoard.$('cPages').kids[1])) && /after it/.test(eBoard.text(eBoard.$('cPages').kids[3])) &&
        eBoard.$('chat').getAttribute('data-earlier') === '1' && moreText() === B.EARLIER.idle && !eBoard.$('cMore').disabled, pageKinds());
    check('the place is kept: what was drawn above (4 x 100 px) moves the scroll down by as much, so the same lines stay under the finger', eTalk.scrollTop === 400, String(eTalk.scrollTop));
    check('with a page drawn the last answer\'s own "left out" line is hidden by CSS, and the pull must not reload the page; with the keyboard up the pages are off',
        /\.chat\[data-earlier\] #cAnswer \.acut \{ display: none; \}/.test(html) && /html:has\(#chat:not\(\[hidden\]\)\) \{ overscroll-behavior-y: contain; \}/.test(html) &&
        /@media \(max-height: 520px\) \{[^@]*\.chat \.earlier \{ display: none; \}/.test(html));
    eBoard.$('cMore').fire('click');
    const e2 = await nextEarlier(1);
    check('the next tap asks from where the last page began', eBoard.opened(e2).json.from === 2000 && earlierPosts().length === 2);
    eBoard.answer(e2, { kind: 'earlier', from: 0, top: true, cut: 30, parts: [{ t: 'you', s: 'first question' }] });
    await eBoard.run(4000);
    check('the start: "Start of the chat.", off - the page above the others, its cut line first, the earliest at the top', moreText() === B.EARLIER.top && eBoard.$('cMore').disabled &&
        pageKinds() === 'acut,cprompt msg sent,cprompt msg sent,abody,cmp,abody' && /30 characters are left out/.test(eBoard.$('cPages').kids[0]._text), pageKinds());
    eBoard.$('cMore').fire('click');
    eTalk.scrollTop = 0; eTalk.fire('wheel', { deltaY: -50 });
    eTalk.fire('touchstart', { touches: [{ clientY: 100 }], target: eBoard.$('cPages') });
    eTalk.fire('touchmove', { touches: [{ clientY: 300 }] });
    await eBoard.run(500);
    check('at the start nothing more is asked: not by a tap, a wheel or a pull', earlierPosts().length === 2);
    // another chat, or the same one again, starts with none
    eBoard.$('cBack').fire('click');
    check('back to the board: the pages are gone with the view', eBoard.$('cPages').kids.length === 0 && eBoard.$('cEarlier').hidden && eBoard.$('chat').getAttribute('data-earlier') === null);
    await openParserE({ from: 5000 });
    check('the same chat opened again: no page from before, from 5000 again', eBoard.$('cPages').kids.length === 0 && !eBoard.$('cEarlier').hidden && moreText() === B.EARLIER.idle);
    // a refusal says its words, the retry asks the same page
    eBoard.$('cMore').fire('click');
    const e3 = await nextEarlier(2);
    eBoard.answer(e3, { kind: 'ack', act: 'earlier', ok: false, say: 'that chat is gone' });
    await eBoard.run(4000);
    check('an ack: its say, and how to try again; the line is on', moreText() === 'that chat is gone - pull down to try again.' && !eBoard.$('cMore').disabled && eBoard.$('cPages').kids.length === 0);
    eTalk.scrollTop = 0; eTalk.fire('wheel', { deltaY: -20 });
    const e4 = await nextEarlier(3);
    check('a wheel up at the top asks again - the same from', eBoard.opened(e4).json.from === 5000 && earlierPosts().length === 4);
    await eBoard.run(0);
    await eBoard.run(50000);
    check('no answer in 45 s: "No answer from the PC - pull down to try again."', moreText() === B.EARLIER.noanswer && !eBoard.$('cMore').disabled, moreText());
    eBoard.$('cMore').fire('click');
    const e5 = await nextEarlier(4);
    check('and the retry sends the same from', eBoard.opened(e5).json.from === 5000 && eBoard.opened(e5).cid !== eBoard.opened(e4).cid);
    eBoard.answer(e5, Object.assign({ from: 5000 }, EARLY));
    await eBoard.run(4000);
    check('a page that does not end below the last is no answer: nothing drawn, the same from still', eBoard.$('cPages').kids.length === 0 && moreText() === B.EARLIER.noanswer && !eBoard.$('cMore').disabled, moreText());
    eBoard.$('cMore').fire('click');
    const e6 = await nextEarlier(5);
    eBoard.answer(e6, { kind: 'earlier', from: 3000, top: false, cut: 0, parts: [] });
    await eBoard.run(4000);
    check('an empty page that is not the start: "Nothing to show in that stretch - pull down for earlier." - and the next asks from 3000', moreText() === B.EARLIER.empty && eBoard.$('cPages').kids.length === 0 &&
        eBoard.$('chat').getAttribute('data-earlier') === null && !eBoard.$('cMore').disabled);
    // the pull: 64 px down, begun at the top, one finger, no keyboard, no field
    const pull = (dy, o) => { o = o || {}; eTalk.fire('touchstart', { touches: [{ clientY: 100 }], target: o.target || eBoard.$('cPages') }); eTalk.fire('touchmove', { touches: o.touches || [{ clientY: 100 + dy }] }); eTalk.fire('touchend', {}); };
    eTalk.scrollTop = 0;
    pull(50);
    check('a pull of 50 px asks nothing', earlierPosts().length === 6);
    eTalk.scrollTop = 120;
    pull(200);
    check('a pull that began with the talk scrolled (scrollTop 120) asks nothing', earlierPosts().length === 6);
    eTalk.scrollTop = 0;
    pull(200, { target: eBoard.$('cText') });
    check('a pull that began in the message box asks nothing', earlierPosts().length === 6);
    eTalk.fire('touchstart', { touches: [{ clientY: 100 }, { clientY: 140 }], target: eBoard.$('cPages') });
    eTalk.fire('touchmove', { touches: [{ clientY: 300 }, { clientY: 340 }] });
    check('two fingers ask nothing', earlierPosts().length === 6);
    eBoard.win.matchMedia = (q) => ({ matches: /max-height: 520px/.test(q) });
    pull(200);
    eTalk.fire('wheel', { deltaY: -50 });
    eBoard.$('cMore').fire('click');
    check('with the keyboard up (the 520 px query matches): no pull, no wheel, no tap asks', earlierPosts().length === 6);
    eBoard.win.matchMedia = () => ({ matches: false });
    pull(70);
    const e7 = await nextEarlier(6);
    check('64 px or more, at the top, keys down: it asks - from 3000, where the empty page left it', eBoard.opened(e7).json.from === 3000 && moreText() === B.EARLIER.loading);
    // the chat is left before the answer comes: it lands nowhere
    eBoard.$('cBack').fire('click');
    eBoard.answer(e7, Object.assign({ from: 1000 }, EARLY));
    await eBoard.run(4000);
    check('an answer to a view left since changes nothing: the board stays, no page drawn', !eBoard.$('board').hidden && eBoard.$('cPages').kids.length === 0 && eBoard.$('chat').getAttribute('data-earlier') === null);
    eBoard.row('Notify feature').fire('click');
    check('another chat: no line, no page - its own read will say if it has any', eBoard.$('cEarlier').hidden && eBoard.$('cPages').kids.length === 0 && moreText() === '');
    eBoard.$('cBack').fire('click');

    // an alert's page: the whole answer above the box
    const aid = 'abcdefgh23';
    const askedAt = Math.floor(clock / 1000);
    const alert = await load('#v=2&a=' + aid + '&e=done&n=3&c=Parser&p=claude&j=done&f=1&o=' + Math.floor(clock / 1000));
    alert.feed.set(aid, [{ message: sealDown(D, aid, { v: 3, kind: 'reply', ref: aid, ts: clock, event: 'done', title: 'Parser', at: iso(clock), cut: 0, parts: [{ t: 'text', s: '# Result\nAll **green**.\n\nSecond paragraph.\n\nThird.\n```\none\ntwo\nthree\n```' }, { t: 'tool', s: 'a' }, { t: 'tool', s: 'b' }, { t: 'tool', s: 'c' }] }) }]);
    await alert.run(100);
    const ap = alert.all('answer');
    check('f=1: the whole answer looked for at once and shown above the box - the heading, bold, three tools folded', !alert.$('app').hidden && alert.$('answer').getAttribute('data-state') === 'shown' &&
        ap.some((e) => e.className === 'ah' && e._text === 'Result') && ap.some((e) => e.tagName === 'STRONG' && e._text === 'green') && ap.some((e) => e.className === 'tools' && /3 tools/.test(e._text)) &&
        /Claude's answer - \d\d:\d\d/.test(alert.text(alert.$('answer'))) && alert.gets[0].url.indexOf('since=' + (askedAt - 120)) > 0, alert.text(alert.$('answer')));
    const bubbles = ap.filter((e) => e.className === 'msg');
    check('the whole answer: three paragraphs and a fence are four bubbles (the heading in the first), one CLAUDE header above them, the folded tools after',
        bubbles.length === 4 && bubbles[0].kids.map((k) => k.className || k.tagName).join() === 'ah,P' && bubbles[1].kids.length === 1 && ap.filter((e) => e.className === 'who').length === 1 &&
        /^CLAUDE \u00b7 \d\d:\d\d$/.test(ap.find((e) => e.className === 'who')._text) && ap.indexOf(bubbles[3]) < ap.findIndex((e) => e.className === 'tools'), bubbles.length + ' ' + ap.filter((e) => e.className === 'who').map((e) => e._text).join());
    // C3 on the alert page too: a fence is one muted line, Copy still has all of it
    check('the alert page: a fence is one line "[code, 3 lines]", no PRE; the part still has the fence for Copy',
        ap.filter((e) => e.className === 'codeline').map((e) => e._text).join('|') === '[code, 3 lines]' && !ap.some((e) => e.tagName === 'PRE') &&
        B.answerText([{ t: 'text', s: 'Third.\n```\none\ntwo\nthree\n```' }]).indexOf('```\none\ntwo\nthree\n```') > 0, ap.filter((e) => e.className === 'codeline').map((e) => e._text).join('|'));
    const copy = ap.find((e) => e._text === 'Copy');
    copy.fire('click');
    check('Copy with no clipboard here: says so', /Copy is blocked here/.test(alert.text(alert.$('answer'))));

    // a relay with a store: looked in every second, ntfy.sh through it every 5 s, and the
    // next earlier page asked for ahead of the pull
    const phoneRec = dbs.get('chatq').stores.get('phone').get('phone');
    phoneRec.s = 'https://relay.example.workers.dev';
    const relayStore = new Map(store), relayLocal = new Map(local);
    // the board, not the alert this tab showed last
    store.delete('chatq-reply');
    const looks = (page, from) => page.gets.slice(from).map((g) => (/&kept=1$/.test(g.url) ? 'store' : 'full')).join();
    const oldRelay = await load('');
    await waitFor(() => oldRelay.posts.length === 1);
    await oldRelay.run(9500);
    check('an older relay: one look in the store at 1 s, which it does not know, then the 4 s of before', looks(oldRelay, 0) === 'store,full,full', looks(oldRelay, 0));
    const sBoard = await load('');
    sBoard.store = true;
    await waitFor(() => sBoard.posts.length === 1);
    await sBoard.run(10500);
    check('a relay with a store: its store every second, everywhere every 5 s', looks(sBoard, 0) === 'store,store,store,store,full,store,store,store,store,full', looks(sBoard, 0));
    sBoard.answer(0, board);
    await sBoard.run(1000);
    check('and the board is drawn within a second of its answer', sBoard.rows().length === 7);
    const sPosts = () => sBoard.posts.map((p, i) => i).filter((i) => sBoard.opened(i).json.act === 'earlier');
    const sNext = async (had) => { await waitFor(() => sPosts().length > had); return sPosts()[had]; };
    const sMore = () => sBoard.$('cMore').textContent, sKinds = () => sBoard.$('cPages').kids.length;
    const sOpen = async () => {
        const n = sBoard.posts.length, read = () => sBoard.posts.map((p, i) => i).filter((i) => i >= n && sBoard.opened(i).json.act === 'read')[0];
        sBoard.row('Parser').fire('click');
        await waitFor(() => read() !== undefined);
        sBoard.answer(read(), { kind: 'reply', event: '', title: 'Parser', at: iso(clock), cut: 0, from: 5000, parts: [{ t: 'text', s: 'newest answer' }] });
        await sBoard.run(1000);
    };
    await sOpen();
    const s1 = await sNext(0);
    check('a chat opened from the store: the page above is asked for with no pull, and nothing shows it', sBoard.opened(s1).json.from === 5000 && sMore() === B.EARLIER.idle && !sBoard.$('cMore').disabled && sKinds() === 0);
    sBoard.answer(s1, Object.assign({ from: 2000 }, EARLY));
    await sBoard.run(1000);
    check('it came: still not drawn, nothing more asked', sKinds() === 0 && sPosts().length === 1);
    sBoard.$('cMore').fire('click');
    check('the pull draws it at once, no wait', sKinds() === 4 && sMore() === B.EARLIER.idle, sKinds() + ' ' + sMore());
    const s2 = await sNext(1);
    check('and the one above it is asked for in turn', sBoard.opened(s2).json.from === 2000 && sPosts().length === 2);
    sBoard.$('cMore').fire('click');
    check('a pull while it is on its way: the line says so, no second ask', sMore() === B.EARLIER.loading && sPosts().length === 2);
    sBoard.answer(s2, { kind: 'earlier', from: 0, top: true, cut: 0, parts: [{ t: 'you', s: 'first question' }] });
    await sBoard.run(1000);
    check('it is drawn as it comes; at the start nothing more is asked', sKinds() === 5 && sMore() === B.EARLIER.top && sPosts().length === 2, sKinds() + ' ' + sMore());
    sBoard.$('cBack').fire('click');
    await sOpen();
    const s3 = await sNext(2);
    sBoard.answer(s3, { kind: 'ack', act: 'earlier', ok: false, say: 'too many (earlier)' });
    await sBoard.run(1000);
    check('one refused ahead of a pull is not said', sMore() === B.EARLIER.idle && !sBoard.$('cMore').disabled);
    sBoard.$('cMore').fire('click');
    const s4 = await sNext(3);
    check('and the pull asks for itself', sBoard.opened(s4).json.from === 5000 && sMore() === B.EARLIER.loading);
    sBoard.$('cBack').fire('click');
    phoneRec.s = SERVER;
    store.clear(); relayStore.forEach((v, k) => store.set(k, v));
    local.clear(); relayLocal.forEach((v, k) => local.set(k, v));

    // D1, D3: the alert page's talk is the one scroller, opened at its foot - and its earlier
    // messages, asked by the alert's own id on the compose channel. A page of its own for each
    // flow; the 100 px for each child of the pages moves the view down by as much, as the board's.
    const nowS = () => Math.floor(clock / 1000);
    const alertPage = async (aidX, tail, reply, o) => {
        o = o || {};
        const pgx = await load('#v=2&a=' + aidX + '&e=' + (o.e || 'done') + '&n=3&c=Parser&p=' + (o.p || 'claude') + '&j=done&f=1' + (tail || '') + '&o=' + nowS());
        const tk = pgx.$('aTalk');
        Object.defineProperty(tk, 'scrollHeight', { get: () => 1000 + 100 * pgx.$('aPages').kids.length, configurable: true });
        tk.clientHeight = 400;
        pgx.feed.set(aidX, [{ message: sealDown(D, aidX, Object.assign({ v: 3, kind: 'reply', ref: aidX, ts: clock, event: 'done', title: 'Parser', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'the alert answer' }] }, reply || {})) }]);
        await pgx.run(100);
        pgx.eaPosts = () => pgx.posts.map((p, i) => i).filter((i) => pgx.opened(i).json.act === 'earlier');
        pgx.nextEa = async (had) => { await waitFor(() => pgx.eaPosts().length > had); return pgx.eaPosts()[had]; };
        pgx.moreText = () => pgx.$('aMore').textContent;
        pgx.pageKinds = () => pgx.$('aPages').kids.map((k) => k.className || k.tagName).join();
        pgx.tk = tk;
        return pgx;
    };
    const eaid = 'kmnpqr2345';
    const eA = await alertPage(eaid);
    const eaTalk = eA.tk;
    check('the alert page opens at the foot of its talk: the answer drawn, the talk at its end', eA.$('answer').getAttribute('data-state') === 'shown' && eaTalk.scrollTop === 1000, String(eaTalk.scrollTop));
    eaTalk.scrollTop = 100; eaTalk.fire('scroll');
    eA.all('answer').find((e) => e._text === 'Copy').fire('click');
    check('scrolled up: a redraw of the alert\'s answer (Copy) leaves the talk where it was', eaTalk.scrollTop === 100, String(eaTalk.scrollTop));
    eaTalk.scrollTop = 598; eaTalk.fire('scroll');
    eA.all('answer').find((e) => e._text === 'Copy').fire('click');
    check('within a few px of the foot counts as the foot: a redraw takes it to the end', eaTalk.scrollTop === 1000, String(eaTalk.scrollTop));
    check('a Claude alert with a whole answer: the line "Earlier messages - pull down, or tap" in the talk above the answer, on, no page yet, nothing asked or posted',
        !eA.$('aEarlier').hidden && eA.moreText() === B.EARLIER.idle && !eA.$('aMore').disabled && eA.$('aPages').kids.length === 0 && eA.posts.length === 0 && eA.$('app').getAttribute('data-earlier') === null);
    check('the board\'s chat view is not touched by it: its line off, no page, no words', eA.$('cEarlier').hidden && eA.$('cPages').kids.length === 0 && eA.$('cMore')._text === '' && eA.$('chat').getAttribute('data-earlier') === null);
    eaTalk.scrollTop = 0; eaTalk.fire('scroll');
    eA.$('aMore').fire('click');
    eA.$('aMore').fire('click');
    const ea1 = await eA.nextEa(0);
    check('a tap on the line: one earlier act, h the alert\'s own id and from -1, in the wire\'s key order - a second tap while it loads sends nothing; the line says it is getting them',
        eA.eaPosts().length === 1 && eA.opened(ea1).json.h === eaid && eA.opened(ea1).json.from === -1 && Object.keys(eA.opened(ea1).json).join() === 'v,act,h,from,nonce,ts' &&
        eA.moreText() === B.EARLIER.loading && eA.$('aMore').disabled);
    eA.answer(ea1, Object.assign({ from: 2000 }, EARLY));
    await eA.run(4000);
    check('the first page, taken after -1: the board\'s page kinds, in #aPages above the answer, the app marked, the line idle again',
        eA.pageKinds() === 'cprompt msg sent,abody,cmp,abody' && eA.$('aPages').kids[0]._text === 'older question' && /Bash ls/.test(eA.text(eA.$('aPages').kids[1])) &&
        eA.$('app').getAttribute('data-earlier') === '1' && eA.moreText() === B.EARLIER.idle && !eA.$('aMore').disabled, eA.pageKinds());
    check('the place is kept: what was drawn above (4 x 100 px) moves the scroll down by as much', eaTalk.scrollTop === 400, String(eaTalk.scrollTop));
    check('and the chat view\'s line, pages and mark are still untouched', eA.$('cEarlier').hidden && eA.$('cPages').kids.length === 0 && eA.$('chat').getAttribute('data-earlier') === null);
    eA.$('aMore').fire('click');
    const ea2 = await eA.nextEa(1);
    check('the next tap asks from where the first page began, 2000', eA.opened(ea2).json.from === 2000 && eA.opened(ea2).json.h === eaid && eA.eaPosts().length === 2);
    eA.answer(ea2, { kind: 'earlier', from: 0, top: true, cut: 30, parts: [{ t: 'you', s: 'first question' }] });
    await eA.run(4000);
    check('the start: "Start of the chat.", off - the page above the others, its cut line first', eA.moreText() === B.EARLIER.top && eA.$('aMore').disabled &&
        eA.pageKinds() === 'acut,cprompt msg sent,cprompt msg sent,abody,cmp,abody' && /30 characters are left out/.test(eA.$('aPages').kids[0]._text), eA.pageKinds());
    eA.$('aMore').fire('click');
    eaTalk.scrollTop = 0; eaTalk.fire('wheel', { deltaY: -50 });
    eaTalk.fire('touchstart', { touches: [{ clientY: 100 }], target: eA.$('aPages') });
    eaTalk.fire('touchmove', { touches: [{ clientY: 300 }] });
    await eA.run(500);
    check('at the start nothing more is asked: not by a tap, a wheel or a pull', eA.eaPosts().length === 2);

    // a refusal, no answer, a page not below the last, the pull, the alert left
    const eB = await alertPage('qrstuv2345');
    const eaB = eB.tk;
    eaB.scrollTop = 0; eaB.fire('scroll');
    eB.$('aMore').fire('click');
    const eb1 = await eB.nextEa(0);
    eB.answer(eb1, { kind: 'ack', act: 'earlier', ok: false, say: 'that alert expired - open the chat from the board' });
    await eB.run(4000);
    check('an ack (the PC cannot, or is older than the alert page): its say on the line, how to try again; the line is on, nothing drawn', eB.moreText() === 'that alert expired - open the chat from the board - pull down to try again.' && !eB.$('aMore').disabled && eB.$('aPages').kids.length === 0);
    eaB.scrollTop = 0; eaB.fire('wheel', { deltaY: -20 });
    const eb2 = await eB.nextEa(1);
    check('a wheel up at the top asks again - the same first page, from -1', eB.opened(eb2).json.from === -1 && eB.opened(eb2).json.h === 'qrstuv2345' && eB.eaPosts().length === 2);
    await eB.run(0);
    await eB.run(50000);
    check('no answer in 45 s: "No answer from the PC - pull down to try again."', eB.moreText() === B.EARLIER.noanswer && !eB.$('aMore').disabled, eB.moreText());
    eB.$('aMore').fire('click');
    const eb3 = await eB.nextEa(2);
    check('and the retry sends the same from, -1', eB.opened(eb3).json.from === -1 && eB.opened(eb3).cid !== eB.opened(eb2).cid);
    eB.answer(eb3, Object.assign({ from: 2000 }, EARLY));
    await eB.run(4000);
    eB.$('aMore').fire('click');
    const eb4 = await eB.nextEa(3);
    eB.answer(eb4, Object.assign({ from: 2500 }, EARLY));
    await eB.run(4000);
    check('a page that does not end below the last is no answer: nothing more drawn, the same from still', eB.$('aPages').kids.length === 4 && eB.moreText() === B.EARLIER.noanswer && !eB.$('aMore').disabled, eB.moreText());
    const pullB = (dy, o) => { o = o || {}; eaB.fire('touchstart', { touches: [{ clientY: 100 }], target: o.target || eB.$('aPages') }); eaB.fire('touchmove', { touches: o.touches || [{ clientY: 100 + dy }] }); eaB.fire('touchend', {}); };
    eaB.scrollTop = 0;
    pullB(50);
    check('a pull of 50 px asks nothing', eB.eaPosts().length === 4);
    eaB.scrollTop = 120;
    pullB(200);
    check('a pull that began with the talk scrolled asks nothing', eB.eaPosts().length === 4);
    eaB.scrollTop = 0;
    pullB(200, { target: eB.$('text') });
    check('a pull that began in the message box asks nothing', eB.eaPosts().length === 4);
    eaB.fire('touchstart', { touches: [{ clientY: 100 }, { clientY: 140 }], target: eB.$('aPages') });
    eaB.fire('touchmove', { touches: [{ clientY: 300 }, { clientY: 340 }] });
    check('two fingers ask nothing', eB.eaPosts().length === 4);
    eB.win.matchMedia = (q) => ({ matches: /max-height: 520px/.test(q) });
    pullB(200);
    eaB.fire('wheel', { deltaY: -50 });
    eB.$('aMore').fire('click');
    check('with the keyboard up: no pull, no wheel, no tap asks', eB.eaPosts().length === 4);
    eB.win.matchMedia = () => ({ matches: false });
    pullB(70);
    const eb5 = await eB.nextEa(4);
    check('64 px or more, at the top, keys down: it asks - from 2000, where the first page left it', eB.opened(eb5).json.from === 2000 && eB.moreText() === B.EARLIER.loading);
    // the alert is left (Other chats) before the answer comes: it lands nowhere
    const kidsB = eB.$('aPages').kids.length;
    eB.$('toBoard').fire('click');
    eB.answer(eb5, Object.assign({ from: 1000 }, EARLY));
    await eB.run(4000);
    check('an answer after the alert was left draws nothing', eB.$('aPages').kids.length === kidsB && eB.$('board').hidden === false);
    eB.$('bBack').fire('click');
    await eB.run(4000);
    check('The alert again: no pages, no mark, the line idle - a fresh look at the alert, at the foot', eB.$('aPages').kids.length === 0 && eB.$('app').getAttribute('data-earlier') === null && !eB.$('aEarlier').hidden && eB.moreText() === B.EARLIER.idle && eaB.scrollTop === 1000, String(eaB.scrollTop));
    check('and the chat view\'s line was never touched', eB.$('cEarlier').hidden && eB.$('cPages').kids.length === 0 && eB.$('cMore')._text === '');

    // the alert's turn is the chat's first: an empty first page at the start
    const eC = await alertPage('rstuvw2345');
    eC.$('aMore').fire('click');
    const ec1 = await eC.nextEa(0);
    eC.answer(ec1, { kind: 'earlier', from: 0, top: true, cut: 0, parts: [] });
    await eC.run(4000);
    check('a first page at from 0 with no parts: "Start of the chat.", off, nothing drawn', eC.moreText() === B.EARLIER.top && eC.$('aMore').disabled && eC.$('aPages').kids.length === 0 && eC.$('app').getAttribute('data-earlier') === null);

    // a Codex alert pages back as a Claude one does: the PC reads its rollout
    const eX = await alertPage('stuvwx2345', '', null, { p: 'codex' });
    check('a Codex alert: the answer shown, the Earlier line on, nothing asked yet', eX.$('answer').getAttribute('data-state') === 'shown' && !eX.$('aEarlier').hidden && eX.moreText() === B.EARLIER.idle && eX.posts.length === 0);
    eX.$('aMore').fire('click');
    const ex1 = await eX.nextEa(0);
    check('a tap on it: one earlier act, h the alert\'s own id, from -1', eX.opened(ex1).json.h === 'stuvwx2345' && eX.opened(ex1).json.from === -1);
    eX.answer(ex1, Object.assign({ from: 2000 }, EARLY));
    await eX.run(4000);
    check('its first page is drawn above the answer, the line idle for the next', eX.pageKinds() === 'cprompt msg sent,abody,cmp,abody' && eX.$('app').getAttribute('data-earlier') === '1' && eX.moreText() === B.EARLIER.idle, eX.pageKinds());
    // where there is nothing to page back from: a provider with no reader
    const eU = await alertPage('stuvwx2346', '', null, { p: 'gemini' });
    check('an alert of a provider the PC cannot read: the answer shown, no line', eU.$('answer').getAttribute('data-state') === 'shown' && eU.$('aEarlier').hidden && eU.moreText() === '');
    // a link with an empty p= (a job with no provider) names no chat to page back through
    const eE = await alertPage('stuvwx2347', '', null, { p: '%20' });
    check('an alert whose link has no provider: the answer shown, no line (the board\'s hasTalk takes none as Claude, the alert page does not)', eE.$('answer').getAttribute('data-state') === 'shown' && eE.$('aEarlier').hidden && eE.moreText() === '');
    // whose talk: one table (B.whoOf) names the heading, the turn and the answer's line
    const whoLine = (pgx) => (pgx.all('answer').find((e) => e.className === 'who') || {})._text || '';
    check('whoOf: Claude, Codex and Antigravity by the provider, whatever its case; none or one unknown is Claude',
        B.whoOf('claude') === 'Claude' && B.whoOf('CODEX') === 'Codex' && B.whoOf(' antigravity ') === 'Antigravity' && B.whoOf('') === 'Claude' && B.whoOf(null) === 'Claude' && B.whoOf('other') === 'Claude' &&
        B.answerHead({}, 'codex') === 'Codex\'s answer' && B.answerHead({}) === 'Claude\'s answer');
    check('a Codex alert: the talk is headed Codex, its turn and its answer\'s line too', eX.tk.getAttribute('data-who') === 'Codex' && /^CODEX\b/.test(whoLine(eX)) && /Codex's answer/.test(eX.text(eX.$('answer'))),
        eX.tk.getAttribute('data-who') + ' ' + whoLine(eX));
    const eG = await alertPage('uvwxyz2345', '', null, { p: 'antigravity' });
    check('an Antigravity alert: headed Antigravity', eG.tk.getAttribute('data-who') === 'Antigravity' && /^ANTIGRAVITY\b/.test(whoLine(eG)), eG.tk.getAttribute('data-who') + ' ' + whoLine(eG));
    const eCp = await alertPage('uvwxyz2346', '', null, { p: 'copilotcli' });
    check('a Copilot CLI alert: headed Copilot CLI, not Claude, and a Copilot CLI row offers its last answer',
        eCp.tk.getAttribute('data-who') === 'Copilot CLI' && /^COPILOT CLI\b/.test(whoLine(eCp)) && B.hasTalk('copilotcli') &&
        B.answerHead({}, 'copilotcli') === 'Copilot CLI\'s answer' && B.chatActions('older', { h: 'aaaaaa', p: 'copilotcli' }, {}).map((a) => a.act).join() === 'read',
        eCp.tk.getAttribute('data-who') + ' ' + whoLine(eCp));
    check('a Claude alert: headed Claude, and the heading is the attribute\'s, not a fixed word', eA.tk.getAttribute('data-who') === 'Claude' &&
        /content: "Messages \\203A  " attr\(data-who\)/.test(html) && !/MESSAGES \\203A  CLAUDE/i.test(html));
    const eQ = await alertPage('tuvwxy2345', '', { event: 'needs input', at: null, parts: [], ask: askObj }, { e: 'needs%20input' });
    check('a question alone (no whole answer): no line', eQ.$('aEarlier').hidden && eQ.$('answer').hidden);
    const eS = await load('#v=2&a=uvwxyz2345&e=started&n=7&c=x&p=claude&j=running&f=1');
    const eJ = await load('#v=2&a=vwxyz22345&e=done&x=1&p=claude&f=1');
    check('a started alert, and one about no chat: no line', eS.$('aEarlier').hidden && eJ.$('aEarlier').hidden);
    const dsWas = globalThis.DecompressionStream;
    globalThis.DecompressionStream = undefined;
    const eN = await load('#v=2&a=wxyz222345&e=done&n=3&c=Parser&p=claude&j=done&f=1&o=' + nowS());
    globalThis.DecompressionStream = dsWas;
    check('a browser that cannot inflate: the answer says so, no line', eN.$('answer').getAttribute('data-state') === 'nodecomp' && eN.$('aEarlier').hidden);
    // an attachment, and one gone
    const aid2 = 'bcdefgh234';
    const big = await load('#v=2&a=' + aid2 + '&e=needs%20input&n=4&c=x&p=claude&j=needs-input&f=1&o=' + Math.floor(clock / 1000));
    big.files.set('/file/zz.txt', sealDown(D, aid2, { v: 3, kind: 'reply', ref: aid2, ts: clock, event: 'needs input', title: 'x', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'from the file' }] }));
    big.feed.set(aid2, [{ message: 'chatq', attachment: { name: aid2 + '.txt', url: SERVER + '/file/zz.txt', size: 5000, expires: Math.floor(clock / 1000) + 3600 } }]);
    await big.run(100);
    check('a long answer as an attachment: fetched from the server\'s /file/, and shown', big.$('answer').getAttribute('data-state') === 'shown' && /from the file/.test(big.text(big.$('answer'))) &&
        big.gets.some((g) => g.url === SERVER + '/file/zz.txt'));
    const aid3 = 'cdefgh2345';
    const gone = await load('#v=2&a=' + aid3 + '&e=done&n=5&c=x&p=claude&j=done&f=1&o=' + Math.floor(clock / 1000));
    gone.feed.set(aid3, [{ message: 'chatq', attachment: { name: 'x.txt', url: SERVER + '/file/gone.txt', size: 5000, expires: Math.floor(clock / 1000) - 10 } }]);
    await gone.run(35000);
    await waitFor(() => gone.posts.length === 1);
    const readA = gone.posts[0] ? openAlert(gone.posts[0].o.body, D) : null;
    const noBtn = (pg, id) => pg.all(id).every((e) => e.tagName !== 'BUTTON');
    check('an attachment past its 3 hours (f=1): after the 30 s wait the page asks the PC once by itself - the alert act read, sealed for that alert, text empty - and says so, with no button to do it',
        gone.posts.length === 1 && !!readA && readA.aid === aid3 && readA.json.act === 'read' && readA.json.text === '' && gone.$('answer').getAttribute('data-state') === 'asked' && noBtn(gone, 'answer'),
        gone.posts.length + ' / ' + gone.$('answer').getAttribute('data-state'));
    await gone.run(65000);
    check('no answer to that ask in a minute: said, no button, never asked again - the one read stays the only post, the asking mark off',
        gone.$('answer').getAttribute('data-state') === 'noanswer' && /The PC may be asleep/.test(gone.text(gone.$('answer'))) && noBtn(gone, 'answer') && gone.posts.length === 1 && !askMarked(gone, 'app'));
    await gone.run(120000);
    check('and later still: the same words, still one read', gone.$('answer').getAttribute('data-state') === 'noanswer' && gone.posts.length === 1);
    const nof = await load('#v=2&a=defgh23456&e=failed&n=6&c=x&p=claude&j=failed');
    await waitFor(() => nof.posts.length === 1);
    const readN = nof.posts[0] ? openAlert(nof.posts[0].o.body, D) : null;
    check('no f=1: nothing looked for first - the page itself posts act read, sealed for that alert, exactly once as its first post - the panel says it asked, with no button, and no Ask the PC for it',
        nof.posts.length === 1 && !!readN && readN.aid === 'defgh23456' && readN.json.act === 'read' && readN.json.text === '' && nof.posts[0].url === SERVER + '/' + TOPIC &&
        nof.$('answer').getAttribute('data-state') === 'asked' && noBtn(nof, 'answer') && !/Ask the PC for it/.test(html), nof.posts.length + ' / ' + nof.$('answer').getAttribute('data-state'));
    await nof.run(65000);
    check('unanswered: said (noanswer), no button, never asked again, the asking mark off',
        nof.$('answer').getAttribute('data-state') === 'noanswer' && /The PC may be asleep/.test(nof.text(nof.$('answer'))) && noBtn(nof, 'answer') && nof.posts.length === 1 && !askMarked(nof, 'app'));
    // a failed ask: the error text, no button, no second ask, the asking mark not stuck
    const nof2 = await load('#v=2&a=hjkmn23456&e=failed&n=6&c=x&p=claude&j=failed', { postAnswer: { ok: false, status: 503 } });
    await nof2.run(65000);
    check('a failed ask (the POST refused): the error text, no button, one try only, the asking mark off',
        nof2.posts.length === 1 && nof2.$('answer').getAttribute('data-state') === 'none' && /./.test(nof2.text(nof2.$('answer'))) && noBtn(nof2, 'answer') && !askMarked(nof2, 'app'),
        nof2.posts.length + ' / ' + nof2.$('answer').getAttribute('data-state'));
    check('an alert whose answer never came (none back, or a refused ask): no line', gone.$('aEarlier').hidden && nof.$('aEarlier').hidden && nof2.$('aEarlier').hidden);
    const started = await load('#v=2&a=efgh234567&e=started&n=7&c=x&p=claude&j=running&f=1');
    check('a started alert, or one about no chat: no answer panel', started.$('answer').hidden && (await load('#v=2&a=fgh2345678&e=done&x=1')).$('answer').hidden);

    // the question on a live needs input alert's page
    const qa = 'ghjk234567';
    const qAlone = await load('#v=2&a=' + qa + '&e=needs%20input&n=0&c=Feed&p=claude&j=live&f=1&o=' + Math.floor(clock / 1000));
    const qLoading = askMarked(qAlone, 'app') && qAlone.$('answer').getAttribute('data-state') === 'loading';
    qAlone.feed.set(qa, [{ message: sealDown(D, qa, { v: 3, kind: 'reply', ref: qa, ts: clock, event: 'needs input', title: 'Feed', at: null, cut: 0, parts: [], ask: askObj }) }]);
    await qAlone.run(100);
    const qText = qAlone.text(qAlone.$('ask'));
    check('a needs input alert with the question alone (whole answers off): the question drawn above the box - both, the options with their descriptions, answered at the PC - and no empty answer panel',
        !qAlone.$('ask').hidden && qAlone.$('answer').hidden && /Claude asks 2 questions/.test(qText) && /1 of 2/.test(qText) && /Stability log/.test(qText) && qText.indexOf(HANGUL) >= 0 &&
        /Integrate \(recommended\)/.test(qText) && /One rolling file/.test(qText) && /choose any/.test(qText) && /Answer it at the PC\./.test(qText) &&
        qAlone.all('ask').filter((e) => e.tagName === 'LI').length === 4, qText);
    check('a needs input alert while its whole answer loads: marked asking, no prompt box to take for the answer; a read-only question once here: the box back',
        qLoading && !askMarked(qAlone, 'app'));
    const qb = 'hjkm234567';
    const qBoth = await load('#v=2&a=' + qb + '&e=needs%20input&n=0&c=Feed&p=claude&j=live&f=1&o=' + Math.floor(clock / 1000));
    qBoth.feed.set(qb, [{ message: sealDown(D, qb, { v: 3, kind: 'reply', ref: qb, ts: clock, event: 'needs input', title: 'Feed', at: iso(clock), cut: 0, parts: [{ t: 'text', s: 'Before I go on:' }], ask: askObj }) }]);
    await qBoth.run(100);
    check('with the whole answer too: both, the question first', !qBoth.$('ask').hidden && qBoth.$('answer').getAttribute('data-state') === 'shown' && /Before I go on/.test(qBoth.text(qBoth.$('answer'))));

    // Part B on a needs input alert's page: act answer on the alert wire,
    // sealed with the alert's key, the page's status and log below
    const qc = 'jkmn234567', ARID = 'pqrstuvwxy';
    const aAlert = await load('#v=2&a=' + qc + '&e=needs%20input&n=0&c=Feed&p=claude&j=live&f=1&o=' + Math.floor(clock / 1000));
    aAlert.feed.set(qc, [{ message: sealDown(D, qc, { v: 3, kind: 'reply', ref: qc, ts: clock, event: 'needs input', title: 'Feed', at: null, cut: 0, parts: [], ask: askCan({ rid: ARID }) }) }]);
    await aAlert.run(100);
    const ar = inputs(aAlert, 'ask', 'radio'), ab = inputs(aAlert, 'ask', 'checkbox'), at = inputs(aAlert, 'ask', 'text'), aS = sendOf(aAlert, 'ask');
    check('an answerable question on the alert\'s page: its controls, no button of its own, Send (the page\'s one) off as the answer\'s and the prompt not offered, the page marked asking - CSS hides the prompt box, the prefill and the chosen note, never Send',
        !aAlert.$('ask').hidden && ar.length === 3 && ab.length === 3 && noBtn(aAlert, 'ask') && !!aS && aS === aAlert.$('send') && aS.disabled && !aS.hidden && askMarked(aAlert, 'app') &&
        !aAlert.acts('more').some((b) => b.getAttribute('data-act') === 'prompt') && (aAlert.acts('more').length ? aAlert.place('more') === 'by answer' && aAlert.acts('more').some((b) => b.getAttribute('data-act') === 'answer' && b.getAttribute('aria-checked') === 'true') : aAlert.place('more') === 'alone') &&
        /\[data-asking\] \.compose, \[data-asking\] #prefill, \[data-asking\] #chosen \{ display: none; \}/.test(html) && !/\[data-asking\][^{]*#(c?send)\b/.test(html),
        aAlert.acts('more').map((b) => b._text).join('|') + ' / ' + aS.textContent);
    pick(ar[1]);
    type(at[1], HANGUL.repeat(1000));
    const cnt = aAlert.all('ask').find((e) => /\bacount\b/.test(e.className || ''));
    check('Other text past the payload limit: "N bytes too long", Send answer stays off', !!cnt && !cnt.hidden && /^\d+ bytes too long$/.test(cnt._text) && aS.disabled, cnt && cnt._text);
    type(at[1], 'x');
    pick(ab[0]);
    check('trimmed back and a box ticked: Send answer on, the count gone', !aS.disabled && cnt.hidden && store.get('chatq-adraft:' + ARID) === JSON.stringify({ pick: [[1], [0]], other: [false, true], text: ['', 'x'] }));
    aS.fire('click');
    await waitFor(() => aAlert.posts.length === 1 && aAlert.$('status').getAttribute('data-kind') === 'ok');
    const ansA = aAlert.posts[0] ? openAlert(aAlert.posts[0].o.body, D) : null;
    check('one tap: posted to the paired topic, opened with the alert\'s key - act answer, text empty, rid, qh, a and o as chosen, in the wire\'s key order',
        !!ansA && ansA.aid === qc && aAlert.posts[0].url === SERVER + '/' + TOPIC && ansA.json.act === 'answer' && ansA.json.text === '' &&
        ansA.json.rid === ARID && ansA.json.qh === QH && JSON.stringify(ansA.json.a) === '[[1],[0]]' && JSON.stringify(ansA.json.o) === '["","x"]' &&
        Object.keys(ansA.json).join() === 'v,act,text,nonce,ts,rid,qh,a,o', ansA && JSON.stringify(ansA.json));
    check('after it: "Sent - the PC reads it within about 20 s.", the draft gone, the answer off the choices - Send is the prompt\'s again (off, the box empty)', aAlert.$('statusText')._text === 'Sent - the PC reads it within about 20 s.' &&
        !store.has('chatq-adraft:' + ARID) && !sendOf(aAlert, 'ask') && !ansRow(aAlert, 'ask') && aAlert.$('send').disabled && aAlert.$('log').kids.length === 1, aAlert.$('statusText')._text + ' / ' + aAlert.$('send').textContent);
    check('the answer cannot go twice: a tap on Send with nothing picked posts nothing, and the answer\'s inputs are off', (() => { aAlert.$('send').fire('click'); return aAlert.posts.length === 1; })() && inputs(aAlert, 'ask').every((e) => e.disabled));
    check('answered: the asking mark off, the prompt box back', !askMarked(aAlert, 'app') && !aAlert.$('compose').hidden);
    const aLate = await load('#v=2&a=kmnp234567&e=needs%20input&n=0&c=Feed&p=claude&j=live&f=1&o=' + Math.floor(clock / 1000));
    aLate.feed.set('kmnp234567', [{ message: sealDown(D, 'kmnp234567', { v: 3, kind: 'reply', ref: 'kmnp234567', ts: clock, event: 'needs input', title: 'Feed', at: null, cut: 0, parts: [],
        ask: askCan({ rid: 'qrstuvwxyz', until: iso(clock - 1000) }) }) }]);
    await aLate.run(100);
    check('on an alert\'s page past until: no Send, no controls, the late words', !aLate.$('ask').hidden && !sendOf(aLate, 'ask') && inputs(aLate, 'ask').length === 0 &&
        /the phone could answer until/.test(aLate.text(aLate.$('ask'))) && !askMarked(aLate, 'app') && !aLate.$('compose').hidden &&
        aLate.$('text').placeholder === 'A new prompt - not the answer');
    // the words just sent leave Send off, then a question arrives with the
    // PC's reply: the answer becomes the choice Send sends (off until
    // something is ticked), and a tap sends nothing
    const sgid = 'sgnqrt2345';
    const sg = await load('#v=2&a=' + sgid + '&e=done&n=2&c=Feed&p=claude&j=live&f=1&o=' + Math.floor(clock / 1000));
    await sg.run(3500);
    type(sg.$('text'), 'go on');
    sg.$('send').fire('click');
    await waitFor(() => sg.posts.length === 1 && sg.$('status').getAttribute('data-kind') === 'ok');
    sg.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    const sgOff = sg.$('send').disabled && sg.$('send').getAttribute('data-armed') === null && sg.$('send').textContent === 'Send' && sg.posts.length === 1;
    sg.feed.set(sgid, [{ message: sealDown(D, sgid, { v: 3, kind: 'reply', ref: sgid, ts: clock, event: 'done', title: 'Feed', at: null, cut: 0, parts: [], ask: askCan({ rid: 'sgaskridxy' }) }) }]);
    await sg.run(1000);
    check('the words just sent leave Send off (no second tap asked), then a question opens: Send is the answer\'s, off - and a tap sends nothing',
        sgOff && !!sendOf(sg, 'ask') && sg.$('send').getAttribute('data-armed') === null && sg.$('send').textContent === 'Send answer' && sg.$('send').disabled &&
        (() => { sg.$('send').fire('click'); return sg.posts.length === 1; })(), sg.$('send').textContent + ' / ' + sg.$('send').getAttribute('data-armed'));

    // The page's own read on an alert's page with no f=1: its reply is the
    // PC's word now, and the question comes with it. No button asks again, so
    // a second question (another rid) cannot arrive on the same page: each
    // scenario below is its own page.
    const RID_A = 'aaaaabbbbb', RID_B = 'cccccddddd', RID_C = 'eeeeefffff';
    let alertN = 0;
    const readsPage = async (x, opts) => {
        const aid = 'mnpq23456' + 'abcdefghjk'[alertN++];
        const pg = await load('#v=2&a=' + aid + '&e=needs%20input&n=0&c=Feed&p=claude&j=live', opts);
        await waitFor(() => pg.posts.length === 1);
        pg.feed.set(aid, [{ message: sealDown(D, aid, Object.assign({ v: 3, kind: 'reply', ref: aid, ts: clock, event: 'needs input', title: 'Feed', at: iso(clock), cut: 0, parts: [] }, x)) }]);
        await pg.run(5000);
        pg.aid = aid;
        return pg;
    };
    const reads = await readsPage({ ask: askCan({ rid: RID_A }) });
    const readFirst = openAlert(reads.posts[0].o.body, D);
    check('an alert with no f=1 whose PC answers the page\'s own read: the question drawn, answerable - one read, bound to the alert, no button', reads.posts.length === 1 && !!readFirst && readFirst.aid === reads.aid && readFirst.json.act === 'read' &&
        !reads.$('ask').hidden && inputs(reads, 'ask', 'radio').length === 3 && noBtn(reads, 'ask') && noBtn(reads, 'answer') && askMarked(reads, 'app'));
    let rr = inputs(reads, 'ask', 'radio'), rb = inputs(reads, 'ask', 'checkbox'), rt = inputs(reads, 'ask', 'text'), rs = sendOf(reads, 'ask');
    pick(rr[0]);
    type(rt[1], '\u200b');
    const zwOff = rs.disabled;
    type(rt[1], '');
    pick(rb[0]);
    reads.postAnswer = { ok: false, status: 503 };
    rs.fire('click');
    clock += 600;
    rs.fire('click');
    await waitFor(() => reads.$('status').getAttribute('data-kind') === 'bad');
    const failedA = reads.posts[reads.posts.length - 1].o.body;
    check('a zero-width space alone in Other keeps Send off; a failed answer offers Try again - Send itself says so, the status box has none - for that question, once (the double tap sent one)', zwOff && reads.posts.length === 2 &&
        reads.$('again').hidden && rs.textContent === 'Try again' && !rs.disabled && openAlert(failedA, D).json.rid === RID_A, rs.textContent);
    reads.postAnswer = null;
    rs.fire('click');
    await waitFor(() => reads.posts.length === 3 && reads.$('status').getAttribute('data-kind') === 'ok');
    check('Try again, from Send: the very same sealed message goes again, so the PC drops a copy; once sent, the answer leaves the choices', reads.posts[2].o.body === failedA && !sendOf(reads, 'ask') && !askMarked(reads, 'app'));
    // a failed answer belongs to its choices: edited, Try again is gone
    const reads2 = await readsPage({ ask: askCan({ rid: RID_B }) });
    rr = inputs(reads2, 'ask', 'radio');
    rb = inputs(reads2, 'ask', 'checkbox');
    rs = sendOf(reads2, 'ask');
    pick(rr[0]);
    pick(rb[0]);
    reads2.postAnswer = { ok: false, status: 503 };
    rs.fire('click');
    await waitFor(() => reads2.$('status').getAttribute('data-kind') === 'bad');
    const failedB = reads2.posts[reads2.posts.length - 1].o.body;
    const offerB = rs.textContent;
    pick(rb[1]);
    reads2.postAnswer = null;
    const n2 = reads2.posts.length;
    check('a failed answer, then another choice: Try again is dropped - Send says Send answer again - and what goes is sealed afresh, for the same rid',
        offerB === 'Try again' && reads2.$('again').hidden && rs.textContent === 'Send answer');
    rs.fire('click');
    await waitFor(() => reads2.posts.length === n2 + 1 && reads2.$('status').getAttribute('data-kind') === 'ok');
    const sentB = openAlert(reads2.posts[n2].o.body, D);
    check('and it goes sealed afresh, the new choices, the same rid', reads2.posts[n2].o.body !== failedB && !!sentB && sentB.json.rid === RID_B && JSON.stringify(sentB.json.a) === '[[0],[0,1]]');
    // a card for another question (rid) drops the failed answer. No event
    // draws a second card on one alert's page (the one wait ends with its
    // reply, the answer's own retry is the only post), so no page run can
    // reach it: what is held is the code of drawAsk itself - its comments and
    // strings off - which must drop the answer at the top of the function,
    // after v is the card's view and before the box is drawn, and nowhere
    // but as a statement of the function's own body (not a dead branch)
    const drawAskCode = codeOnly((html.match(/\n    function drawAsk\(id, ask\) \{[\s\S]*?\n    \}\n/) || [''])[0].replace(/\/\*[\s\S]*?\*\//g, ''));
    const dropAt = drawAskCode.indexOf('\n        if (id === \'\' && pending && pending.b.act === \'\' && !(v && v.open && v.rid === pending.rid)) {\n            pending = null;\n            $(\'\').hidden = true;\n        }\n');
    check('a card for another question (rid) drops a failed answer: drawAsk, as a statement of its own body, compares the rid the answer was sealed for with the card\'s own before it draws',
        drawAskCode.length > 500 && dropAt > drawAskCode.indexOf('B.askView(ask, now)') && dropAt > 0 && dropAt < drawAskCode.indexOf('box.textContent = \'\'') &&
        (drawAskCode.match(/\bv = /g) || []).length === 2 && (drawAskCode.match(/pending = null/g) || []).length === 1, drawAskCode.slice(0, 120));
    // the question runs out with a failed answer waiting: read-only, no Try again
    const reads3 = await readsPage({ ask: askCan({ rid: RID_C, until: iso(clock + 90000) }) });
    rr = inputs(reads3, 'ask', 'radio');
    rb = inputs(reads3, 'ask', 'checkbox');
    rs = sendOf(reads3, 'ask');
    pick(rr[0]);
    pick(rb[0]);
    reads3.postAnswer = { ok: false, status: 503 };
    rs.fire('click');
    await waitFor(() => reads3.$('status').getAttribute('data-kind') === 'bad');
    const tryHad = reads3.$('again').hidden && rs.textContent === 'Try again';
    await reads3.run(125000);
    check('the question runs out with a failed answer waiting: read-only with the late words, the asking mark off, Try again gone - Send is the prompt\'s', tryHad && reads3.$('again').hidden && !askMarked(reads3, 'app') && inputs(reads3, 'ask').length === 0 &&
        /the phone could answer until/.test(reads3.text(reads3.$('ask'))) && !sendOf(reads3, 'ask') && reads3.$('send').textContent !== 'Try again', reads3.$('send').textContent);
    // answered at the PC meanwhile: the reply comes without the question
    const reads4 = await readsPage({ parts: [{ t: 'text', s: 'Thanks, going on.' }] });
    check('an own read whose reply has no question: no card, no asking mark, the answer shown, the prompt box as it was', reads4.$('ask').hidden && !sendOf(reads4, 'ask') && !askMarked(reads4, 'app') &&
        reads4.$('answer').getAttribute('data-state') === 'shown' && /Thanks, going on/.test(reads4.text(reads4.$('answer'))) && reads4.posts.length === 1);

    // two PCs on one phone: the chooser, one PC's board at a time, Other PC. Every
    // switch goes back through the page's init, so a board never polls or seals
    // with another PC's key and never shows another PC's chats
    {
        const D2 = nodeCrypto.randomBytes(32), TOPIC2 = 'chatq-secondtopicsecondtopicsec', DOWN2 = topicOf(D2);
        const key2 = await webcrypto.subtle.importKey('raw', D2, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
        const slots = dbs.get('chatq').stores.get('phone');
        slots.set('phone:' + TOPIC2, { v: 3, s: SERVER, t: TOPIC2, key: key2, at: 1789995000000, h: 'LAPTOP', code: '123456' });
        store.clear();
        const two = await load('');
        const rowOf = (host) => two.$('cardList').kids.find((r) => r.kids[0].kids[0]._text === 'chatq on ' + host);
        check('the bare page with two PCs: the chooser, no board, nothing asked',
            !two.$('card').hidden && two.$('card').getAttribute('data-kind') === 'choose' && two.$('board').hidden && two.posts.length === 0 && two.gets.length === 0 &&
            two.$('cardList').kids.length === 2 && two.$('cardHead')._text === 'Which PC?');
        rowOf('LAPTOP').kids[0].fire('click');
        await waitFor(() => !two.$('board').hidden && two.posts.length === 1);
        check('a tap on a PC: its board, asked with its key on its topic, Other PC offered',
            two.$('bHost')._text === 'LAPTOP' && !!openCompose(two.posts[0].o.body, D2) && openCompose(two.posts[0].o.body, D) === null &&
            two.posts[0].url === SERVER + '/' + TOPIC2 && !two.$('bOther').hidden);
        const cidA = openCompose(two.posts[0].o.body, D2).cid;
        two.feed.set(cidA, [{ message: sealDown(D2, cidA, Object.assign({ v: 3, ref: cidA, ts: clock }, board, { host: 'LAPTOP' })) }]);
        await two.run(4000);
        check('it polls its own down topic and never the other\'s; its chats are drawn',
            two.gets.length > 0 && two.gets.every((g) => g.url.indexOf(DOWN2) >= 0 && g.url.indexOf(DOWN) < 0) && two.rows().length > 0);
        two.$('bOther').fire('click');
        await waitFor(() => !two.$('card').hidden);
        check('Other PC: back to the chooser; the board stopped, nothing more asked',
            two.$('card').getAttribute('data-kind') === 'choose' && two.$('board').hidden && two.posts.length === 1);
        const g0 = two.gets.length;
        rowOf('DESKTOP-7').kids[0].fire('click');
        await waitFor(() => !two.$('board').hidden && two.posts.length === 2);
        check('the other PC: its own key, its own topic, and none of the first PC\'s chats left on the screen',
            two.$('bHost')._text === 'DESKTOP-7' && !!openCompose(two.posts[1].o.body, D) && openCompose(two.posts[1].o.body, D2) === null &&
            two.posts[1].url === SERVER + '/' + TOPIC && two.rows().length === 0 && two.all('bList').filter((e) => e.className === 'skel').length === 3);
        await two.run(4000);
        check('and it polls its own down topic from then on, never the first PC\'s',
            two.gets.length > g0 && two.gets.slice(g0).every((g) => g.url.indexOf(DOWN) >= 0 && g.url.indexOf(DOWN2) < 0));
        // an Older chats ask still out when the PC is switched: the other PC's board asks afresh
        // (the first one's answer is dropped, so nothing else would clear it)
        two.$('bOther').fire('click');
        await waitFor(() => !two.$('card').hidden && two.$('board').hidden);
        rowOf('LAPTOP').kids[0].fire('click');
        await waitFor(() => !two.$('board').hidden && two.posts.length === 3);
        const cidL = openCompose(two.posts[2].o.body, D2).cid;
        two.feed.set(cidL, [{ message: sealDown(D2, cidL, Object.assign({ v: 3, ref: cidL, ts: clock }, board, { host: 'LAPTOP' })) }]);
        await two.run(4000);
        const olderL = two.all('bList').find((e) => e.id === 'bOlder');
        if (olderL) olderL.fire('click');
        await waitFor(() => two.posts.length === 4);
        two.$('bOther').fire('click');
        await waitFor(() => !two.$('card').hidden && two.$('board').hidden);
        rowOf('DESKTOP-7').kids[0].fire('click');
        await waitFor(() => !two.$('board').hidden && two.posts.length === 5);
        const cidD = openCompose(two.posts[4].o.body, D).cid;
        two.feed.set(cidD, [{ message: sealDown(D, cidD, Object.assign({ v: 3, ref: cidD, ts: clock }, board, { host: 'DESKTOP-7' })) }]);
        await two.run(4000);
        const olderD = two.all('bList').find((e) => e.id === 'bOlder');
        check('Older chats asked on one PC and the board switched to another before it answered: the other\'s Older chats is offered, not stuck asking',
            !!olderL && openCompose(two.posts[3].o.body, D2).json.act === 'list' && !!olderD && !olderD.disabled && olderD._text === 'Older chats', JSON.stringify([!!olderL, olderL && openCompose(two.posts[3].o.body, D2).json.act, !!olderD, olderD && olderD.disabled, olderD && olderD._text]));
        // Forget: two taps, that PC alone
        store.clear();
        const again = await load('');
        const gone = again.$('cardList').kids.find((r) => r.kids[0].kids[0]._text === 'chatq on LAPTOP').kids[1];
        gone.fire('click');
        check('Forget: the first tap only asks', gone._text === 'Tap again to forget' && slots.size === 2);
        clock += 600;
        gone.fire('click');
        await waitFor(() => slots.size === 1 && !again.$('board').hidden);
        check('a second tap deletes that PC alone; one PC left is the board of it', [...slots.keys()].join() === 'phone' && again.$('bHost')._text === 'DESKTOP-7' && again.$('bOther').hidden);
    }

    // nothing opened or the raw key is ever kept
    const forms =[b64url(D), D.toString('base64'), D.toString('hex')];
    const kept = [...store.values(), ...local.values()];
    check('the tab and the phone keep no form of the raw key, and nothing the PC sent - only the draft\'s own text', kept.every((t) => forms.every((f) => t.indexOf(f) < 0)) &&
        kept.every((t) => t.indexOf('Radar') < 0 && t.indexOf('tokenizer') < 0 && t.indexOf('from the file') < 0), JSON.stringify(kept));
}
