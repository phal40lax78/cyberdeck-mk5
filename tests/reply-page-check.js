// Checks docs/reply.html, the page a phone pairs and replies from: lifts its
// crypto block out and holds it to tests/fixtures/reply-vector.json and
// pair-vector.json (made by Node's own crypto, independent of the page and of
// the watcher), opens what it seals with Node's crypto the way the watcher
// does, drives its pure logic - the links it reads, what the phone keeps, the
// buttons each alert gets - and then the whole page against a small fake DOM
// and an in-memory IndexedDB: what it posts, where, what it keeps (a key that
// will not export, never the raw bytes) and what it shows. Last, what the page
// must never do: load anything, or post anything but text/plain. A wrong byte
// anywhere here fails silently on the phone - the watcher drops a message
// whose MAC does not verify, or a pairing it cannot open, and says nothing.
//
//     node tests/reply-page-check.js
//
// The exit code is the number of failed checks.
const fs = require('fs');
const path = require('path');
const nodeCrypto = require('crypto');
const zlib = require('zlib');
const { markedBlock, codeOnly, fakeElement, fakeIndexedDb, marksOn } = require(path.join(__dirname, 'page-kit.js'));
const webcrypto = globalThis.crypto || nodeCrypto.webcrypto;
let failed = 0, total = 0;
const check = (name, ok, detail) => {
    total++;
    if (!ok) failed++;
    console.log((ok ? '  ok    ' : '  FAIL  ') + name + (ok || detail === undefined ? '' : '  ' + detail));
};
const root = path.join(__dirname, '..');
const pagePath = path.join(root, 'docs', 'reply.html');
const html = fs.readFileSync(pagePath, 'utf8');
const vectorText = fs.readFileSync(path.join(__dirname, 'fixtures', 'reply-vector.json'), 'utf8');
const vec = JSON.parse(vectorText);
const pairText = fs.readFileSync(path.join(__dirname, 'fixtures', 'pair-vector.json'), 'utf8');
const pv = JSON.parse(pairText);
const HANGUL = String.fromCharCode(0xD55C, 0xAE00);
const ANDROID_UA = 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.6613.127 Mobile Safari/537.36';

// --- Node's side: what the watcher does with a message ------------------------
const b64url = (buf) => Buffer.from(buf).toString('base64').replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const unb64 = (s) => Buffer.from(s.replace(/-/g, '+').replace(/_/g, '/'), 'base64');
const hmac = (key, msg) => nodeCrypto.createHmac('sha256', key).update(typeof msg === 'string' ? Buffer.from(msg, 'utf8') : msg).digest();
const alertKeyOf = (d, aid) => hmac(Buffer.from(d), 'chatq-alert:' + aid);
// the confirmation code of a phone key, as the PC works it out
const codeOf = (d) => String(hmac(Buffer.from(d), 'chatq-confirm').readUInt32BE(0) % 1000000).padStart(6, '0');
// the pick tag an alert's link carries, as the PC works it out: 8 letters from HMAC(D, "chatq-pick:" + aid)
const pickOf = (d, aid) => Array.from(hmac(Buffer.from(d), 'chatq-pick:' + aid).subarray(0, 8), (b) => 'abcdefghijklmnopqrstuvwxyz234567'[b % 32]).join('');
// verify, then decrypt: null for anything the watcher would drop. prefix
// the message's first part; idName what its second is called
const opener = (prefix, idName) => (message, k) => {
    const parts = String(message).split('.');
    if (parts.length !== 5 || parts[0] !== prefix || !/^[a-z2-7]{10}$/.test(parts[1])) return null;
    const want = hmac(hmac(k, 'mac'), parts.slice(0, 4).join('.'));
    const got = unb64(parts[4]);
    if (got.length !== want.length || !nodeCrypto.timingSafeEqual(got, want)) return null;
    try {
        const d = nodeCrypto.createDecipheriv('aes-256-cbc', hmac(k, 'enc'), unb64(parts[2]));
        const text = Buffer.concat([d.update(unb64(parts[3])), d.final()]).toString('utf8');
        return { [idName]: parts[1], text, json: JSON.parse(text) };
    } catch (e) {
        return null;
    }
};
const openMessage = opener('chatq1', 'aid');
// the same for a message about no alert, "chatq3c.", under k_phone
const openComposeMessage = opener('chatq3c', 'cid');
// the PC's private key, from the fixture's .NET-shaped fields
const pairKey = (() => {
    try {
        const p = pv.private;
        const u = (s) => b64url(Buffer.from(s, 'base64'));
        return nodeCrypto.createPrivateKey({ format: 'jwk', key: { kty: 'RSA', n: u(p.Modulus), e: u(p.Exponent), d: u(p.D), p: u(p.P), q: u(p.Q), dp: u(p.DP), dq: u(p.DQ), qi: u(p.InverseQ) } });
    } catch (e) {
        return null;
    }
})();
// what the PC does with a pairing message: null for anything it would drop
const openPair = (message) => {
    const m = /^chatq2p\.([a-z2-7]{10})\.([A-Za-z0-9_-]+)$/.exec(String(message));
    if (!m || !pairKey) return null;
    try {
        const text = nodeCrypto.privateDecrypt({ key: pairKey, padding: nodeCrypto.constants.RSA_PKCS1_OAEP_PADDING, oaepHash: 'sha256' }, unb64(m[2])).toString('utf8');
        return { pid: m[1], text, json: JSON.parse(text) };
    } catch (e) {
        return null;
    }
};

// --- the fixtures themselves: still what Node's crypto makes -------------------
{
    const master = unb64(vec.master), iv = unb64(vec.iv);
    const k = hmac(master, 'chatq-alert:' + vec.aid);
    const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(k, 'enc'), iv);
    const ct = Buffer.concat([c.update(Buffer.from(vec.payload, 'utf8')), c.final()]);
    const head = 'chatq1.' + vec.aid + '.' + b64url(iv) + '.' + b64url(ct);
    check('the reply fixture: the spec\'s fixed inputs', master.equals(Buffer.from(Array.from({ length: 32 }, (_, i) => i))) &&
        iv.equals(Buffer.from(Array.from({ length: 16 }, (_, i) => 0x10 + i))) && vec.aid === 'abcdefghij' &&
        vec.payload === '{"v":1,"act":"prompt","text":"yes, commit it ' + HANGUL + '","nonce":"AAAAAAAAAAAAAAAAAAAAAA","ts":1790000000000}');
    check('the reply fixture: the Hangul raw in the payload, 6 bytes of UTF-8, and the file itself ASCII',
        Buffer.from(vec.payload, 'utf8').length === vec.payload.length + 4 && /^[\x00-\x7f]*$/.test(vectorText));
    check('the reply fixture: k and the message are what Node\'s crypto makes of them',
        vec.k === b64url(k) && vec.message === head + '.' + b64url(hmac(hmac(k, 'mac'), head)), vec.message);
    check('the reply fixture opens as the watcher opens it', (openMessage(vec.message, k) || {}).text === vec.payload);
    // the pick tag: byte j of HMAC(master, "chatq-pick:" + aid) mod 32, a letter of a-z2-7, eight of them
    const ph = hmac(master, 'chatq-pick:' + vec.aid);
    check('the reply fixture: pick is the pick tag Node\'s crypto makes - 8 letters of a-z2-7',
        /^[a-z2-7]{8}$/.test(vec.pick) && vec.pick === Array.from(ph.subarray(0, 8), (b) => 'abcdefghijklmnopqrstuvwxyz234567'[b % 32]).join(''), vec.pick);

    const p = pv.private || {};
    const len = (s) => Buffer.from(String(s || ''), 'base64').length;
    check('the pair fixture: ASCII, pid and the spec\'s payload verbatim', /^[\x00-\x7f]*$/.test(pairText) && pv.pid === 'abcdefghij' &&
        pv.payload === '{"v":2,"d":"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8","label":"Android - Chrome 128","ts":1790000000000}');
    check('the pair fixture: a 2048-bit key, every private field at the full width .NET\'s ImportParameters wants',
        len(p.Modulus) === 256 && len(p.D) === 256 && ['P', 'Q', 'DP', 'DQ', 'InverseQ'].every((n) => len(p[n]) === 128) &&
        len(p.Exponent) >= 1 && ['Modulus', 'Exponent', 'D', 'P', 'Q', 'DP', 'DQ', 'InverseQ'].every((n) => /^[A-Za-z0-9+/]+=*$/.test(p[n])));
    check('the pair fixture: the link\'s n and x are the private key\'s modulus and exponent, base64url',
        unb64(pv.modulus).equals(Buffer.from(p.Modulus, 'base64')) && unb64(pv.exponent).equals(Buffer.from(p.Exponent, 'base64')) &&
        /^[A-Za-z0-9_-]+$/.test(pv.modulus + pv.exponent));
    const o = openPair(pv.message);
    check('the pair fixture: its message opens with its private key to the payload exactly', !!o && o.pid === pv.pid && o.text === pv.payload,
        pairKey ? 'did not open' : 'the private key would not load');
    check('the pair fixture: its code is the confirmation code of the payload\'s D, six digits with the leading zeros',
        /^[0-9]{6}$/.test(pv.code || '') && pv.code === codeOf(unb64(JSON.parse(pv.payload).d)) && pv.code === codeOf(Buffer.from(Array.from({ length: 32 }, (_, i) => i))),
        String(pv.code));
}

// --- the page's two marked blocks ---------------------------------------------
const cryptoJs = markedBlock(html, 'crypto');
const logicJs = markedBlock(html, 'logic');
check('the crypto block is marked, once', cryptoJs !== null);
check('the logic block is marked, once, after it', logicJs !== null && html.indexOf('chatq-logic-begin') > html.indexOf('chatq-crypto-end'));
check('the crypto and logic blocks touch no page: no document, window, location, storage or fetch',
    cryptoJs !== null && logicJs !== null && !/\b(document|window|location|sessionStorage|localStorage|indexedDB|navigator|fetch|XMLHttpRequest)\b/.test(codeOnly(cryptoJs + logicJs)));
const GLOBALS = ['crypto', 'TextEncoder', 'btoa', 'atob', 'URL'];
const globalsArgs = [webcrypto, TextEncoder, btoa, atob, URL];
let C = null, P = null;
try {
    C = new Function(...GLOBALS, (cryptoJs || '') + '\nreturn ChatqCrypto;')(...globalsArgs);
    P = new Function(...GLOBALS, (cryptoJs || '') + '\n' + (logicJs || '') + '\nreturn ChatqPage;')(...globalsArgs);
} catch (e) {
    console.log('  ' + e.message);
}
check('the crypto block runs alone under Node\'s webcrypto', !!C && typeof C.seal === 'function' && typeof C.pair === 'function');
check('the logic block runs on top of it', !!P && typeof P.parseFragment === 'function');

const randomAid = () => Array.from(nodeCrypto.randomBytes(10), (b) => 'abcdefghijklmnopqrstuvwxyz234567'[b % 32]).join('');
// a link's fragment: each field in order as name=value, an undefined one left out
const fragOf = (q) => '#' + Object.keys(q).filter((n) => q[n] !== undefined).map((n) => n + '=' + encodeURIComponent(q[n])).join('&');

(async () => {
    if (C) {
        const master = C.unb64url(vec.master), iv = C.unb64url(vec.iv);
        check('b64url: the page reads the fixture\'s keys back to the bytes they were',
            master.length === 32 && master.every((b, i) => b === i) && iv.length === 16 && iv.every((b, i) => b === 0x10 + i) &&
            C.b64url(master) === vec.master && C.b64url(iv) === vec.iv);
        check('b64url: every length, padding stripped, and no + or /', [0, 1, 2, 3, 4, 31, 32, 33].every((n) => {
            const b = nodeCrypto.randomBytes(n);
            const s = C.b64url(new Uint8Array(b));
            return s === b64url(b) && Buffer.from(C.unb64url(s)).equals(b);
        }) && C.b64url(new Uint8Array([0xfb, 0xff])) === '-_8');
        check('b64url: what is not base64url is null, not a guess',
            C.unb64url('ab+c') === null && C.unb64url('ab/c') === null && C.unb64url('abcde') === null && C.unb64url('ab=') === null && C.unb64url(7) === null);
        // v2: the fixture's master is the phone's key D, kept on the phone
        const k = await C.alertKey(master, vec.aid);
        check('the alert key: k from the phone\'s key, as the fixture has it from the master', C.b64url(k) === vec.k, C.b64url(k));
        const keys = await C.deriveKeys(k);
        check('deriveKeys: enc and mac are HMACs of k, as Node makes them',
            Buffer.from(keys.enc).equals(hmac(Buffer.from(k), 'enc')) && Buffer.from(keys.mac).equals(hmac(Buffer.from(k), 'mac')));
        const text = 'yes, commit it ' + HANGUL;
        check('the payload: JSON.stringify gives the spec\'s JSON exactly - key order, no spaces, Hangul raw',
            C.buildPayload('prompt', text, 'AAAAAAAAAAAAAAAAAAAAAA', 1790000000000) === vec.payload);
        const sealed = await C.seal(k, vec.aid, 'prompt', text, { iv, nonce: 'AAAAAAAAAAAAAAAAAAAAAA', ts: 1790000000000 });
        check('the test vector: the phone\'s key -> k -> seal() makes the fixture\'s message, byte for byte', sealed.message === vec.message, sealed.message);
        check('and sealPayload() over the verbatim payload too', (await C.sealPayload(C.unb64url(vec.k), vec.aid, vec.payload, iv)) === vec.message);

        // a fresh message each time: random key, alert, text; Node opens it
        const hard = 'line one\nline "two" \\ tab\there ' + HANGUL + ' ' + String.fromCodePoint(0x1F600) + ' </script> %20 & = #';
        const rk = new Uint8Array(nodeCrypto.randomBytes(32));
        const raid = randomAid();
        const before = Date.now();
        const s1 = await C.seal(rk, raid, 'prompt', hard);
        const s2 = await C.seal(rk, raid, 'prompt', hard);
        const o1 = openMessage(s1.message, Buffer.from(rk));
        check('round trip: Node verifies the MAC and decrypts a random message', !!o1 && o1.aid === raid && o1.json.text === hard && o1.json.act === 'prompt' && o1.json.v === 1);
        check('round trip: the payload\'s keys in the spec\'s order', !!o1 && Object.keys(o1.json).join() === 'v,act,text,nonce,ts');
        check('round trip: a nonce of 16 random bytes, and ts the time now in ms', !!o1 && /^[A-Za-z0-9_-]{22}$/.test(o1.json.nonce) &&
            unb64(o1.json.nonce).length === 16 && o1.json.ts >= before && o1.json.ts <= Date.now());
        check('round trip: two sends of one text differ in iv, nonce and all', s1.message !== s2.message && s1.nonce !== s2.nonce &&
            s1.message.split('.')[2] !== s2.message.split('.')[2]);
        check('round trip: the message is plain ASCII, five parts', /^[\x21-\x7e]+$/.test(s1.message) && s1.message.split('.').length === 5);
        const flip = (m, part) => { const p = m.split('.'); const c = p[part][5]; p[part] = p[part].slice(0, 5) + (c === 'A' ? 'B' : 'A') + p[part].slice(6); return p.join('.'); };
        check('a changed byte anywhere - the aid, iv, ciphertext or MAC - does not verify',
            openMessage(flip(s1.message, 1).replace(/^chatq1\.[^.]*/, 'chatq1.' + (raid[0] === 'a' ? 'b' : 'a') + raid.slice(1)), Buffer.from(rk)) === null &&
            [2, 3, 4].every((i) => openMessage(flip(s1.message, i), Buffer.from(rk)) === null));
        check('nor does another alert\'s key', openMessage(s1.message, nodeCrypto.randomBytes(32)) === null);
        const lost = [];
        for (const act of ['prompt', 'retry', 'allow', 'skip', 'stop', 'status', 'ping', 'wake']) {
            const o = openMessage((await C.seal(rk, raid, act, act === 'prompt' ? 'x' : '')).message, Buffer.from(rk));
            if (!o || o.json.act !== act) lost.push(act);
        }
        check('round trip: every act the watcher knows', lost.length === 0, lost.join());

        // --- pairing: the page seals, Node's privateDecrypt opens ------------------
        const pm = await C.sealPair(pv.modulus, pv.exponent, pv.pid, pv.payload).catch((e) => 'threw: ' + e.message);
        const po = openPair(pm);
        check('pairing: the page\'s RSA-OAEP (WebCrypto, JWK import) opens with Node\'s privateDecrypt to the payload exactly',
            !!po && po.pid === pv.pid && po.text === pv.payload, String(pm).slice(0, 80));
        check('pairing: "chatq2p." + pid + "." + 256 bytes of ciphertext, base64url, ASCII',
            /^chatq2p\.abcdefghij\.[A-Za-z0-9_-]{342}$/.test(String(pm)) && unb64(String(pm).split('.')[2]).length === 256);
        const fixedD = new Uint8Array(Array.from({ length: 32 }, (_, i) => i));
        const pp = await C.pair(pv.modulus, pv.exponent, pv.pid, 'Android - Chrome 128', { d: fixedD, ts: 1790000000000 });
        check('pairing: pair() writes the fixture\'s payload byte for byte from D, the label and ts', pp.payload === pv.payload &&
            (openPair(pp.message) || {}).text === pv.payload, pp.payload);
        const pr = await C.pair(pv.modulus, pv.exponent, pv.pid, 'x');
        const pro = openPair(pr.message);
        check('pairing: a fresh D of 32 random bytes each time, and it is the D in the message',
            pr.d.length === 32 && !!pro && pro.json.d === C.b64url(pr.d) && pro.json.v === 2 && Object.keys(pro.json).join() === 'v,d,label,ts' &&
            C.b64url((await C.pair(pv.modulus, pv.exponent, pv.pid, 'x')).d) !== C.b64url(pr.d));
        const worst = C.buildPairPayload(C.b64url(new Uint8Array(32).fill(255)), 'W'.repeat(40), 9999999999999);
        check('pairing: a 40-character label keeps the payload within RSA-OAEP\'s 190 bytes', Buffer.byteLength(worst) <= 190 && C.MAX_PAIR_PAYLOAD === 190,
            Buffer.byteLength(worst) + ' bytes');
        let over = false;
        try { await C.sealPair(pv.modulus, pv.exponent, pv.pid, 'x'.repeat(191)); } catch (e) { over = true; }
        check('pairing: a payload over 190 bytes is refused before it is sealed', over);
        const bogus = await C.sealPair(b64url(nodeCrypto.randomBytes(256)), pv.exponent, pv.pid, pv.payload).catch(() => null);
        check('pairing: sealed to another key, the PC cannot open it', bogus === null || openPair(bogus) === null);

        // --- the confirmation code, and the key the phone keeps -------------------
        check('the code: the fixture D\'s is the fixture\'s, as Node makes it', (await C.confirmCode(fixedD)) === pv.code, await C.confirmCode(fixedD));
        const codeMiss = [];
        let zeros = 0;
        for (let i = 0; i < 300; i++) {
            const d = nodeCrypto.randomBytes(32);
            const c = await C.confirmCode(new Uint8Array(d));
            if (c !== codeOf(d)) codeMiss.push(b64url(d) + ' ' + c + ' != ' + codeOf(d));
            if (c[0] === '0') zeros++;
        }
        check('the code: 300 random keys, each the code Node\'s HMAC gives (' + zeros + ' of them with a leading zero)', codeMiss.length === 0 && zeros > 0, codeMiss.slice(0, 3).join(' | '));
        const pk = await C.phoneKey(new Uint8Array(fixedD));
        const exportRefused = await webcrypto.subtle.exportKey('raw', pk).then(() => false, () => true);
        check('the kept key: HMAC SHA-256, sign only, and it will not export',
            pk.type === 'secret' && pk.extractable === false && pk.algorithm.name === 'HMAC' && pk.algorithm.hash.name === 'SHA-256' &&
            pk.usages.join() === 'sign' && exportRefused && C.isKey(pk) && !C.isKey(fixedD) && !C.isKey(null));
        check('the kept key: k from it is k from the raw D - the fixture\'s k', C.b64url(await C.alertKey(pk, vec.aid)) === vec.k);
        const kMiss = [];
        for (let i = 0; i < 20; i++) {
            const d = new Uint8Array(nodeCrypto.randomBytes(32)), aid = randomAid();
            const fromKey = await C.alertKey(await C.phoneKey(d), aid);
            if (!Buffer.from(fromKey).equals(Buffer.from(await C.alertKey(d, aid))) || !Buffer.from(fromKey).equals(alertKeyOf(d, aid))) kMiss.push(aid);
        }
        check('the kept key: 20 random keys and alerts, k the same from the key, from the bytes and from Node', kMiss.length === 0, kMiss.join());
        check('the kept key: its code is the raw D\'s', (await C.confirmCode(pk)) === pv.code);
        const viaKey = await C.seal(await C.alertKey(pk, vec.aid), vec.aid, 'prompt', text, { iv, nonce: 'AAAAAAAAAAAAAAAAAAAAAA', ts: 1790000000000 });
        check('the test vector through the kept key: the fixture\'s message, byte for byte', viaKey.message === vec.message);
        // the pick tag: the fixture's, from the raw D and from a key that will not export; a fresh alert's, as Node makes it
        check('the pick tag: the fixture\'s, from the raw D and from the kept key that will not export',
            (await C.pickTag(master, vec.aid)) === vec.pick && (await C.pickTag(pk, vec.aid)) === vec.pick, await C.pickTag(master, vec.aid));
        const tagMiss = [];
        for (let i = 0; i < 20; i++) {
            const d = new Uint8Array(nodeCrypto.randomBytes(32)), aid = randomAid();
            const want = Array.from(hmac(Buffer.from(d), 'chatq-pick:' + aid).subarray(0, 8), (b) => 'abcdefghijklmnopqrstuvwxyz234567'[b % 32]).join('');
            if ((await C.pickTag(d, aid)) !== want || (await C.pickTag(await C.phoneKey(d), aid)) !== want || !/^[a-z2-7]{8}$/.test(want)) tagMiss.push(aid);
        }
        check('the pick tag: 20 random keys and alerts, the same from the bytes, from the key and from Node', tagMiss.length === 0, tagMiss.join());
        check('the pick tag: another alert, another tag; another key, another tag',
            (await C.pickTag(master, 'abcdefghik')) !== vec.pick && (await C.pickTag(new Uint8Array(32), vec.aid)) !== vec.pick);
    }

    if (P) {
        // --- the label the PC names this phone by ------------------------------
        const labels = {
            [ANDROID_UA]: 'Android - Chrome 128',
            'Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1': 'iPhone - Safari 17',
            'Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/128.0.6613.98 Mobile/15E148 Safari/604.1': 'iPhone - Chrome 128',
            'Mozilla/5.0 (Linux; Android 14; SM-S918B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/25.0 Chrome/121.0.0.0 Mobile Safari/537.36': 'Android - Samsung Internet 25',
            'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Mobile Safari/537.36 EdgA/128.0.0.0': 'Android - Edge 128',
            'Mozilla/5.0 (Android 14; Mobile; rv:130.0) Gecko/130.0 Firefox/130.0': 'Android - Firefox 130',
            '': 'Phone'
        };
        const wrongLabels = Object.keys(labels).filter((ua) => P.deviceLabel(ua) !== labels[ua]);
        check('the label: OS and browser, as "Android - Chrome 128"', wrongLabels.length === 0, wrongLabels.map((ua) => P.deviceLabel(ua)).join(' | '));
        const odd = P.deviceLabel('Mozilla/5.0 (Linux; Android 14) SamsungBrowser/12345678901234567890123 "x"');
        check('the label: never past 40 characters, printable ASCII, no quote or backslash',
            odd.length <= 40 && /^[\x20-\x7e]*$/.test(odd) && !/["\\]/.test(odd) && P.LABEL_MAX === 40, odd);

        // --- the links -------------------------------------------------------
        const alertLink = (x) => fragOf(Object.assign({ v: '2', a: 'k2m3n4p5q6', e: 'needs input', n: '7', c: 'fix the build ' + HANGUL, p: 'claude', j: 'needs-input' }, x));
        const r = P.parseFragment(alertLink({}));
        check('an alert link: every field read, the title decoded',
            r.ok && r.mode === 'alert' && r.f.aid === 'k2m3n4p5q6' && r.f.event === 'needs input' && r.f.seq === '7' &&
            r.f.title === 'fix the build ' + HANGUL && r.f.provider === 'claude' && r.f.job === 'needs-input' && r.f.jobless === false, JSON.stringify(r));
        check('an alert link: with or without its #', P.parseFragment(alertLink({}).slice(1)).ok);
        const smuggled = P.parseFragment(alertLink({ k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' }));
        check('an alert link: k, s and t in it are never read - nothing of a key or a destination comes from an alert',
            smuggled.ok && !('key' in smuggled.f) && !('server' in smuggled.f) && !('topic' in smuggled.f) &&
            !/evil|k=/.test(P.alertFragment(smuggled.f)), JSON.stringify(smuggled.f));
        check('an alert link: x=1 marks an alert about no chat', P.parseFragment(alertLink({ x: '1', n: '', j: '', e: 'reply' })).f.jobless === true);
        const kept = P.alertFragment(r.f);
        const back = P.parseFragment(kept);
        check('what a tab keeps of an alert: its own fields, and it reads back the same', /^v=2&a=k2m3n4p5q6&/.test(kept) &&
            back.ok && JSON.stringify(back.f) === JSON.stringify(r.f), kept);
        check('the heading: #seq and the title; none, the title alone', P.heading(r.f) === '#7 fix the build ' + HANGUL &&
            P.heading(P.parseFragment(alertLink({ n: '' })).f) === 'fix the build ' + HANGUL && P.heading(P.parseFragment(alertLink({ n: '', c: '', e: 'test' })).f) === 'chatq test');
        check('an event with a dash or in capitals reads as the words', P.parseFragment(alertLink({ e: 'Needs-Input' })).f.event === 'needs input');
        check('a seq that is no number is dropped', P.parseFragment(alertLink({ n: '7; x' })).f.seq === '');
        check('control characters in a title become spaces', P.parseFragment(alertLink({ c: 'a\nb\tc' })).f.title === 'a b c');
        check('no fragment, or none of ours: missing', ['', '#', '#foo=bar', undefined].every((h) => P.parseFragment(h).why === 'missing'));
        check('a v1 link, with its key in it: refused as from before pairing',
            P.parseFragment('#v=1&s=https%3A%2F%2Fntfy.sh&t=chatq-x&a=k2m3n4p5q6&k=' + b64url(nodeCrypto.randomBytes(32)) + '&e=done').why === 'old' &&
            P.cardText('old').code === 'chatnotify -Pair');
        check('a newer version of the link says so', P.parseFragment(alertLink({ v: '3' })).why === 'version' && P.parseFragment(alertLink({ m: 'unpair' })).why === 'version');

        const pairLink = (x) => fragOf(Object.assign({ v: '2', m: 'pair', s: 'https://ntfy.sh', t: 'chatq-abcdefghijklmnopqrstuvwx', a: 'abcdefghij', n: pv.modulus, x: pv.exponent, h: 'DESKTOP-7' }, x));
        const pl = P.parseFragment(pairLink({}));
        check('a pairing link: server, topic, pid, the key and the host read',
            pl.ok && pl.mode === 'pair' && pl.f.server === 'https://ntfy.sh' && pl.f.topic === 'chatq-abcdefghijklmnopqrstuvwx' && pl.f.pid === 'abcdefghij' &&
            pl.f.n === pv.modulus && pl.f.e === pv.exponent && pl.f.host === 'DESKTOP-7', JSON.stringify(pl));
        check('a pairing link: posted to the server, then the topic', pl.ok && P.postUrl(pl.f) === 'https://ntfy.sh/chatq-abcdefghijklmnopqrstuvwx');
        const self = P.parseFragment(pairLink({ s: 'https://push.example.org/ntfy/' }));
        check('a server of its own: its path kept, the trailing slash dropped', self.ok && self.f.server === 'https://push.example.org/ntfy');
        check('a host name: control characters out, 30 characters at most', P.parseFragment(pairLink({ h: 'A\nB' + 'x'.repeat(40) })).f.host === 'A B' + 'x'.repeat(27));
        const badPair = {
            'no server': { s: undefined },
            'an http server': { s: 'http://ntfy.sh' },
            'a server with a query': { s: 'https://ntfy.sh/?x=1' },
            'a server with a login': { s: 'https://u:p@ntfy.sh' },
            'not a url': { s: 'ntfy.sh' },
            'no topic': { t: undefined },
            'a topic with a slash': { t: 'a/b' },
            'a pid in capitals': { a: 'ABCDEFGHIJ' },
            'a pid of 9': { a: 'abcdefghi' },
            'no modulus': { n: undefined },
            'a modulus under 2048 bits': { n: b64url(nodeCrypto.randomBytes(128)) },
            'a modulus in plain base64': { n: pv.modulus.slice(0, -1) + '+' },
            'no exponent': { x: undefined },
            'an exponent of 9 bytes': { x: b64url(nodeCrypto.randomBytes(9)) }
        };
        const wrongPair = Object.keys(badPair).filter((n) => P.parseFragment(pairLink(badPair[n])).why !== 'bad');
        check('a damaged pairing link is refused: ' + Object.keys(badPair).length + ' ways', wrongPair.length === 0, wrongPair.join(', '));
        const badAlert = { 'no version': { v: undefined, m: undefined }, 'no aid': { a: undefined }, 'an aid in capitals': { a: 'K2M3N4P5Q6' }, 'an aid with a 1': { a: 'k2m3n4p5q1' } };
        const wrongAlert = Object.keys(badAlert).filter((n) => P.parseFragment(alertLink(badAlert[n])).why !== 'bad');
        check('a damaged alert link is refused: ' + Object.keys(badAlert).length + ' ways', wrongAlert.length === 0, wrongAlert.join(', '));
        check('and a broken %-escape too', P.parseFragment(alertLink({}) + '&c=%E0%A4%A').why === 'bad');

        // --- what the phone keeps --------------------------------------------
        const D = nodeCrypto.randomBytes(32);
        const rec = P.phoneRecord(pl.f, new Uint8Array(D), 1790000000000);
        const ph = P.parsePhone(rec);
        check('the phone\'s record: v, s, t, d, at, h - and it reads back',
            Object.keys(JSON.parse(rec)).join() === 'v,s,t,d,at,h' && !!ph && Buffer.from(ph.d).equals(D) && ph.server === 'https://ntfy.sh' &&
            ph.topic === pl.f.topic && ph.at === 1790000000000 && ph.host === 'DESKTOP-7', rec);
        const recObj = JSON.parse(rec);
        const badRec = [null, '', 'x', '{}', JSON.stringify(Object.assign({}, recObj, { v: 1 })), JSON.stringify(Object.assign({}, recObj, { d: recObj.d.slice(1) })),
            JSON.stringify(Object.assign({}, recObj, { s: 'http://ntfy.sh' })), JSON.stringify(Object.assign({}, recObj, { t: 'a/b' }))];
        check('a record that is not whole and sane reads as not paired', badRec.every((t) => P.parsePhone(t) === null));
        // v3, in IndexedDB: the key a CryptoKey that will not export
        const hk = (ext) => webcrypto.subtle.importKey('raw', new Uint8Array(D), { name: 'HMAC', hash: 'SHA-256' }, ext, ['sign']);
        const lockedKey = await hk(false);
        const sr = P.storedRecord(pl.f, lockedKey, 1790000000000, '026316');
        const sp = P.parseStored(sr);
        check('the kept record: {v: 3, s, t, key, at, h, code}, the key the CryptoKey itself, and it reads back',
            Object.keys(sr).join() === 'v,s,t,key,at,h,code' && sr.v === 3 && sr.key === lockedKey && !!sp && sp.key === lockedKey && sp.server === 'https://ntfy.sh' &&
            sp.topic === pl.f.topic && sp.at === 1790000000000 && sp.host === 'DESKTOP-7' && sp.code === '026316' && sp.readable === false);
        const badStored = {
            'v 2': Object.assign({}, sr, { v: 2 }),
            'a key that exports': Object.assign({}, sr, { key: await hk(true) }),
            'raw bytes for a key': Object.assign({}, sr, { key: new Uint8Array(D) }),
            'an AES key': Object.assign({}, sr, { key: await webcrypto.subtle.importKey('raw', new Uint8Array(D), { name: 'AES-CBC' }, false, ['encrypt']) }),
            'an http server': Object.assign({}, sr, { s: 'http://ntfy.sh' }),
            'a topic with a slash': Object.assign({}, sr, { t: 'a/b' }),
            'nothing': undefined, 'a string': '{"v":3}'
        };
        const wrongStored = Object.keys(badStored).filter((n) => P.parseStored(badStored[n]) !== null);
        check('a kept record that is not whole and sane reads as not paired: ' + Object.keys(badStored).length + ' ways', wrongStored.length === 0, wrongStored.join(', '));
        check('a kept record with a code that is not six digits: paired, and no code shown', P.parseStored(Object.assign({}, sr, { code: '12345' })).code === '');
        check('the code as shown: "026 316"; nothing for what is not six digits', P.codeText('026316') === '026 316' && P.codeText('12345') === '' && P.codeText(undefined) === '');
        check('where a pairing link sends replies: the host and the topic\'s start past chatq-',
            P.whereTo(pl.f) === 'ntfy.sh, topic chatq-abcdef\u2026' && P.whereTo({ server: 'https://push.example.org/ntfy', topic: 'evil' }) === 'push.example.org, topic evil' &&
            P.whereTo({ server: 'https://ntfy.sh', topic: 'phishyphishy' }) === 'ntfy.sh, topic phishy\u2026', P.whereTo(pl.f));
        const rc = P.cardText('replace', { pf: pl.f, phone: { host: 'LAPTOP' } });
        check('the replace card: only if you just pressed Pair phone, where replies would go, the pairing it ends, and a second tap',
            /^Only continue if you just pressed Pair phone on your PC\./.test(rc.warn) && rc.warn.indexOf('ntfy.sh, topic chatq-abcdef\u2026') >= 0 &&
            /chatq on LAPTOP/.test(rc.warn) && rc.button === 'Replace pairing' && rc.confirm === 'Tap again to replace', rc.warn);
        const fc = P.cardText('pair', { pf: pl.f });
        check('a first pairing: no warning, one tap', !fc.warn && fc.button === 'Pair' && !fc.confirm);
        // one phone, several PCs
        const sc = P.cardText('replace', { pf: pl.f, phone: { host: 'LAPTOP' }, single: true });
        check('the replace card on a browser with one slot: the same sentence, and "This browser keeps only one pairing."',
            sc.warn === rc.warn + ' This browser keeps only one pairing.' && rc.warn.indexOf('only one pairing') < 0, sc.warn);
        const ac = P.cardText('add', { pf: pl.f, list: [{ host: 'LAPTOP' }, { host: 'OFFICE' }] });
        check('the add card: "... too", only if you just pressed Pair phone, where replies would go, the PCs that stay, and a second tap',
            ac.head === 'Pair this phone with chatq on DESKTOP-7 too' && /^Only continue if you just pressed Pair phone on your PC\./.test(ac.warn) &&
            ac.warn.indexOf('ntfy.sh, topic chatq-abcdef\u2026') >= 0 && /stays paired with chatq on LAPTOP, chatq on OFFICE\.$/.test(ac.warn) &&
            ac.button === 'Pair' && ac.confirm === 'Tap again to pair' && !/ends here/.test(ac.warn), ac.warn);
        const oc = P.cardText('otherpc', { f: r.f }), cz = P.cardText('choose', { f: r.f }), cb = P.cardText('choose', { f: null });
        check('the other-PC card: heading of the alert, what to run on the PC, nothing to press; the chooser: "Which PC?", for an alert or the bare page',
            oc.kicker === '#7 fix the build ' + HANGUL + ' - needs input' && oc.head === 'This phone is not paired with the PC that sent this' && oc.code === 'chatnotify -Pair' && !oc.button &&
            cz.head === 'Which PC?' && cb.head === 'Which PC?' && !cz.button && /does not say which PC/.test(cz.body) && !/does not say/.test(cb.body) && cb.kicker === '', JSON.stringify([oc, cz, cb]));
        // i=: the pick tag, read for choosing only
        const tagged = P.parseFragment(alertLink({ i: 'abcdefg2' }));
        check('an alert link: i= read when it is 8 of a-z2-7, else none - and kept after a=, so a reload goes to the same PC',
            tagged.ok && tagged.f.pick === 'abcdefg2' && r.f.pick === '' && ['ABCDEFG2', 'abcdefg', 'abcdefg22', 'abcdefg1', ''].every((x) => P.parseFragment(alertLink({ i: x })).f.pick === '') &&
            /^v=2&a=k2m3n4p5q6&i=abcdefg2&e=needs%20input&/.test(P.alertFragment(tagged.f)) && P.parseFragment(P.alertFragment(tagged.f)).f.pick === 'abcdefg2' && !/&i=/.test(P.alertFragment(r.f)),
            P.alertFragment(tagged.f));
        check('an alert link with i= still reads no k, s or t: the tag only chooses',
            (() => { const s = P.parseFragment(alertLink({ i: 'abcdefg2', k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' })); return s.ok && !('key' in s.f) && !('server' in s.f) && !('topic' in s.f) && !/evil|k=/.test(P.alertFragment(s.f)) && /i=abcdefg2/.test(P.alertFragment(s.f)); })());
        // what a pairing link does to what the phone holds
        const ent = (slot, host, topic, at) => ({ slot, phone: { server: 'https://ntfy.sh', topic, host, at, readable: false } });
        const dsk = ent('phone', 'DESKTOP-7', 'chatq-desk', 5), lap = ent('phone:chatq-lap', 'LAPTOP', 'chatq-lap', 9);
        const to = (host, topic) => ({ server: 'https://ntfy.sh', topic, host });
        const pf0 = P.pairingFor([], to('DESKTOP-7', 'chatq-new'), false), pf1 = P.pairingFor([dsk], to('LAPTOP', 'chatq-lap'), false);
        const pf2 = P.pairingFor([lap, dsk], to('DESKTOP-7', 'chatq-new'), false), pf3 = P.pairingFor([dsk, lap], to('LAPTOP', 'chatq-lap'), false);
        const pf4 = P.pairingFor([lap], to('OFFICE', 'chatq-off'), false), pf5 = P.pairingFor([lap], to('DESKTOP-7', 'chatq-desk-2'), true);
        const pf6 = P.pairingFor([ent(null, 'DESKTOP-7', 'chatq-desk', 5)], to('DESKTOP-7', 'chatq-new'), false);
        check('pairingFor: nothing kept - pair, in slot "phone"', pf0.kind === 'pair' && pf0.slot === 'phone' && pf0.phone === null);
        check('pairingFor: another PC - add, in a new slot of its own: "phone" when free, else "phone:" and its topic',
            pf1.kind === 'add' && pf1.slot === 'phone:chatq-lap' && pf4.kind === 'add' && pf4.slot === 'phone' &&
            P.pairingFor([ent('phone:chatq-lap', 'LAPTOP', 'chatq-lap', 9)], to('OFFICE', 'chatq-off'), false).slot === 'phone');
        check('pairingFor: the same host - replace, that record\'s slot, wherever it is in the list; the server and topic the same - same, with that record',
            pf2.kind === 'replace' && pf2.slot === 'phone' && pf2.phone === dsk.phone && pf3.kind === 'same' && pf3.slot === 'phone:chatq-lap' && pf3.phone === lap.phone);
        check('pairingFor: the newest of two records of one host is the one replaced; a readable record (no slot) goes to a free slot',
            P.pairingFor([ent('phone', 'X', 'chatq-a', 1), ent('phone:chatq-b', 'X', 'chatq-b', 2)], to('X', 'chatq-c'), false).slot === 'phone:chatq-b' &&
            pf6.kind === 'replace' && pf6.slot === 'phone' && pf6.phone.topic === 'chatq-desk');
        check('pairingFor: a browser with one slot (single) replaces whatever it kept, whatever the host',
            pf5.kind === 'replace' && pf5.phone === lap.phone && P.pairingFor([lap], to('DESKTOP-7', 'chatq-lap'), true).kind === 'same');
        // a link whose topic is one a record already holds under another server must not land on that record's slot
        const clash = P.pairingFor([dsk, { slot: 'phone:chatq-lap', phone: { server: 'https://other.example', topic: 'chatq-lap', host: 'LAPTOP', at: 9, readable: false } }], to('OFFICE', 'chatq-lap'), false);
        const clash2 = P.pairingFor([dsk, { slot: 'phone:chatq-lap', phone: { server: 'https://other.example', topic: 'chatq-lap', host: 'LAPTOP', at: 9, readable: false } },
            { slot: 'phone:chatq-lap#2', phone: { server: 'https://third.example', topic: 'chatq-lap', host: 'HOME', at: 8, readable: false } }], to('OFFICE', 'chatq-lap'), false);
        check('pairingFor: an add never takes a slot a record holds - the same topic under another server gets a slot of its own',
            clash.kind === 'add' && clash.slot === 'phone:chatq-lap#2' && clash2.kind === 'add' && clash2.slot === 'phone:chatq-lap#3');
        // a readable record is the one a localStorage fallback overwrites, so it is the one a single-slot browser replaces
        const rd = { slot: null, phone: Object.assign({}, ent(null, 'OLD', 'chatq-old', 3).phone, { readable: true }) };
        const pf7 = P.pairingFor([dsk, rd], to('X', 'chatq-new'), true), pf8 = P.pairingFor([rd, dsk], to('X', 'chatq-new'), true);
        check('pairingFor: with one readable slot, the readable record is replaced even when another record is newer - whichever comes first',
            pf7.kind === 'replace' && pf7.phone === rd.phone && pf8.kind === 'replace' && pf8.phone === rd.phone && pf7.slot === 'phone:chatq-new');
        const cc = P.cardText('paired', { pf: pl.f, phone: { code: '026316' } });
        check('after the pairing POST: the code big, "On the PC, confirm this code"', cc.big === '026 316' && cc.head === 'On the PC, confirm this code' && !cc.warn);
        check('a phone with no IndexedDB is told its key is readable to this site\'s pages',
            /keeps the key readable to this site's pages/.test(P.READABLE) && ['paired', 'same', 'home'].every((k) => P.cardText(k, { pf: pl.f, phone: { code: '026316', readable: true } }).warn === P.READABLE) &&
            ['paired', 'same', 'home'].every((k) => !P.cardText(k, { pf: pl.f, phone: { code: '026316' } }).warn));
        // j=1: the PC pairs the first answer by itself (reply.trustJoin) - no code to compare
        const tl = P.parseFragment(pairLink({ j: '1' }));
        check('a pairing link: j=1 reads as trust, no j or any other j does not',
            tl.ok && tl.f.trust === true && pl.f.trust === false && P.parseFragment(pairLink({ j: '2' })).f.trust === false);
        const pj = P.cardText('pairedJoin', { pf: tl.f, phone: { code: '026316' } });
        check('the pairedJoin card: no big code, a head that does not ask to confirm, the code small in "after"',
            !pj.big && pj.mark === 'ok' && /pairs it by itself/.test(pj.head) && !/confirm/i.test(pj.head) && pj.after.indexOf('026 316') >= 0 && !pj.warn, JSON.stringify(pj));
        check('the pair card with j=1 says the PC pairs by itself; without it, the code to confirm',
            /pairs the first phone to answer this alert by itself; no code to compare\.$/.test(P.cardText('pair', { pf: tl.f }).body) &&
            /Once you confirm there the code/.test(P.cardText('pair', { pf: pl.f }).body) && !!P.cardText('replace', { pf: tl.f, phone: { host: 'L' } }).body.match(/by itself/) &&
            !!P.cardText('add', { pf: tl.f, list: [] }).body.match(/by itself/));
        const sj = P.cardText('same', { pf: tl.f, phone: { code: '026316' } });
        check('the same card with j=1: the code in "after", not big; without it, as before', !sj.big && sj.after.indexOf('026 316') >= 0 && P.cardText('same', { pf: pl.f, phone: { code: '026316' } }).big === '026 316');

        // --- the buttons each alert gets ----------------------------------------
        const acts = (e, p, x) => { const b = P.buttonsFor(e, p, x); return b.send.act + '|' + b.more.map((y) => y.act).join(','); };
        check('done: Send | Status', acts('done', 'claude') === 'prompt|status');
        check('needs input, Claude: Send | Allow edits & continue | Continue | Skip | Status',
            acts('needs input', 'claude') === 'prompt|allow,retry,skip,status' &&
            P.buttonsFor('needs input', 'claude').more.map((x) => x.label).join('|') === 'Allow edits & continue|Continue|Skip|Status');
        check('needs input, Codex: no Allow - raising the mode is Claude\'s alone', acts('needs input', 'codex') === 'prompt|retry,skip,status' &&
            acts('needs input', '') === 'prompt|retry,skip,status');
        check('failed: Send | Retry | Skip | Status', acts('failed', 'codex') === 'prompt|retry,skip,status');
        check('started: Send, queued after this run | Stop | Status', acts('started', 'claude') === 'prompt|stop,status' && /after this run|this run finishes/.test(P.buttonsFor('started').hint));
        check('test: only Send a test reply, a ping, no box', acts('test') === 'ping|' && P.buttonsFor('test').text === false &&
            P.buttonsFor('test').send.label === 'Send a test reply' && acts('test', '', true) === 'ping|');
        check('the rest - limited, overloaded, waiting, a reply, none: Send | Status',
            ['limited', 'overloaded', 'waiting', 'reply', '', 'something new'].every((e) => acts(e, 'claude') === 'prompt|status'));
        check('about no chat (x=1): no box, Status; a reply (the PC\'s answer, a pairing\'s confirmation) also offers a test reply',
            acts('reply', '', true) === 'status|ping' && acts('done', 'claude', true) === 'status|' && P.buttonsFor('reply', '', true).text === false &&
            ['reply', 'done', 'needs input', 'failed', 'started'].every((e) => !P.buttonsFor(e, 'claude', true).text));
        // one Send: a choice is picked, then Send is tapped - those are the two
        // deliberate taps, so no act asks for another (no confirm field at all)
        const noConfirm = (b) => [b.send].concat(b.more).every((a) => !('confirm' in a));
        check('no act asks for a second tap any more: Skip, Stop, Allow once and Don\'t continue carry no confirm field, in any alert',
            ['done', 'needs input', 'failed', 'started', 'test', 'waiting', 'limited', 'overloaded', 'reply', 'usage', '', 'something new'].every((e) => ['claude', 'codex', ''].every((p) =>
                [false, true].every((x) => [false, true].every((w) => ['', 'queued', 'live', 'running', 'needs-input'].every((j) => noConfirm(P.buttonsFor(e, p, x, j, w))))))) &&
            noConfirm(P.buttonsFor('permission', 'claude', false, 'running', false, { u: 1790000600000, h: 'AAAAAAAAAAAAAAAAAAAAAA' }, 1790000000000)) &&
            noConfirm(P.buttonsFor('permission', 'claude', false, 'running', false, null, 1790000000000)));
        const EVENTS = ['done', 'needs input', 'failed', 'started', 'limited', 'overloaded', 'waiting', 'reply', ''];
        const live = (e, p) => { const b = P.buttonsFor(e, p, false, 'live'); return b.send.act + '|' + b.more.map((y) => y.act).join(','); };
        check('a chat run in VS Code (j=live): Send | Status whatever the event - no Continue, Allow, Retry, Skip or Stop',
            EVENTS.every((e) => ['claude', 'codex', ''].every((p) => live(e, p) === 'prompt|status' && P.buttonsFor(e, p, false, 'live').text === true)),
            EVENTS.map((e) => e + '=' + live(e, 'claude')).join(' '));
        check('j=live: the hint says it goes in once the chat is not working, its tab closing - needs input aside',
            EVENTS.filter((e) => e !== 'needs input').every((e) => /goes in after its turn - closes its PC tab/.test(P.buttonsFor(e, 'claude', false, 'live').hint)));
        const liveHeld = P.buttonsFor('needs input', 'claude', false, 'live');
        check('j=live needing input: the hint says it is not the answer but a new prompt for after the PC answers, and nothing offers to answer it',
            /not the answer: a new prompt, for after the PC answers/.test(liveHeld.hint) && !/answer it/i.test(liveHeld.placeholder) &&
            P.buttonsFor('needs-input', 'codex', false, 'live').hint === liveHeld.hint, liveHeld.hint + ' | ' + liveHeld.placeholder);
        check('j=live does not leak: a real job id still gets the full set',
            acts('needs input', 'claude') === 'prompt|allow,retry,skip,status' &&
            P.buttonsFor('needs input', 'claude', false, 'j-20260926-abc').more.map((x) => x.act).join() === 'allow,retry,skip,status' &&
            P.buttonsFor('started', 'claude', false, 'live').more.every((x) => x.act !== 'stop'));
        const lp = P.parseFragment(alertLink({ e: 'needs input', p: 'claude', j: 'live' }));
        check('a j=live link parses to job live and keeps it in the tab\'s fragment',
            lp.ok && lp.f.job === 'live' && /(^|&)j=live(&|$)/.test(P.alertFragment(lp.f)) &&
            P.buttonsFor(lp.f.event, lp.f.provider, lp.f.jobless, lp.f.job).more.map((x) => x.act).join() === 'status', JSON.stringify(lp));
        // auto-continue (0.9.0): limited about a continue still queued offers
        // Don't continue - skip, which the watcher knows, picked then Send
        const lim = P.buttonsFor('limited', 'claude', false, 'queued');
        const dont = lim.more[0] || {};
        check('limited, a continue queued (j=queued): Send | Don\'t continue | Status, no second tap, and the box says the prompt goes after it',
            lim.send.act === 'prompt' && lim.more.map((x) => x.act).join() === 'skip,status' && dont.label === 'Don\'t continue' &&
            !('confirm' in dont) && lim.placeholder === 'Next prompt - goes after the continue' &&
            P.buttonsFor('limited', 'claude', false, 'live').more.map((x) => x.act).join() === 'status' &&
            P.buttonsFor('limited', 'claude', false, 'running').more.map((x) => x.act).join() === 'status', JSON.stringify(lim));
        // answer joins the choices from a question's card, it is not
        // one buttonsFor offers
        const ACTS = ['prompt', 'retry', 'allow', 'skip', 'stop', 'status', 'ping', 'wake',
            'permit', 'refuse', 'answer'];
        const offered = new Set();
        for (const e of ['done', 'needs input', 'failed', 'started', 'test', 'limited', 'overloaded', 'waiting', 'reply', 'usage', 'summary', '']) {
            for (const p of ['claude', 'codex', '']) {
                for (const x of [false, true]) {
                    for (const w of [false, true]) {
                        const b = P.buttonsFor(e, p, x, '', w);
                        [b.send].concat(b.more).forEach((y) => offered.add(y.act));
                    }
                }
            }
        }
        // a permission request: with a card that opened, and with none
        for (const perm of [{ u: 1790000600000, h: 'AAAAAAAAAAAAAAAAAAAAAA' }, null]) {
            const b = P.buttonsFor('permission', 'claude', false, 'running', false, perm, 1790000000000);
            [b.send].concat(b.more).forEach((y) => offered.add(y.act));
        }
        check('every act a button sends is one the watcher knows, and every one is offered somewhere',
            [...offered].every((a) => ACTS.includes(a)) && ACTS.every((a) => a === 'answer' || offered.has(a)) && !offered.has('answer') && P.ACTS.join() === ACTS.join(),
            [...offered].join());

        // choices(spec): what the one Send can send ({ list }, Status left out)
        // and Status's own link ({ status }) - the same acts buttonsFor offers,
        // in the same order, split; a spec whose send act is Status keeps all
        // of its acts and has no link, since Status is then all there is
        const NOW0 = 1790000000000, CARD0 = { u: NOW0 + 600000, h: 'AAAAAAAAAAAAAAAAAAAAAA' };
        const chs = (spec) => { const c = P.choices(spec); return c.list.map((a) => a.act).join() + '/' + (c.status ? c.status.act : '-'); };
        const CHCASES = [
            ['done, claude', P.buttonsFor('done', 'claude'), 'prompt/status'],
            ['needs input, claude', P.buttonsFor('needs input', 'claude'), 'prompt,allow,retry,skip/status'],
            ['needs input, codex', P.buttonsFor('needs input', 'codex'), 'prompt,retry,skip/status'],
            ['failed', P.buttonsFor('failed', 'codex'), 'prompt,retry,skip/status'],
            ['started', P.buttonsFor('started', 'claude'), 'prompt,stop/status'],
            ['limited, a continue queued', P.buttonsFor('limited', 'claude', false, 'queued'), 'prompt,skip/status'],
            ['limited, running', P.buttonsFor('limited', 'claude', false, 'running'), 'prompt/status'],
            ['a chat run in VS Code', P.buttonsFor('needs input', 'claude', false, 'live'), 'prompt/status'],
            ['a test alert', P.buttonsFor('test'), 'ping/-'],
            ['about no chat, a reply', P.buttonsFor('reply', '', true), 'status,ping/-'],
            ['about no chat, done', P.buttonsFor('done', 'claude', true), 'status/-'],
            ['usage', P.buttonsFor('usage', '', true), 'status/-'],
            ['usage with a wake', P.buttonsFor('usage', '', true, '', true), 'wake/status'],
            ['permission, the card open', P.buttonsFor('permission', 'claude', false, 'running', false, CARD0, NOW0), 'permit,refuse/status'],
            ['permission, too late', P.buttonsFor('permission', 'claude', false, 'running', false, CARD0, CARD0.u), 'status/-'],
            ['permission, no card', P.buttonsFor('permission', 'claude', false, 'running', false, null, NOW0), 'refuse/status']
        ];
        check('choices(spec) for every alert: the list the one Send picks from, Status as its link - and Status alone as the lone Send where it is the send act',
            CHCASES.every(([, spec, want]) => chs(spec) === want), CHCASES.filter(([, spec, want]) => chs(spec) !== want).map(([n, spec, want]) => n + ': ' + chs(spec) + ' != ' + want).join(' | '));
        const chBad = [];
        for (const e of ['done', 'needs input', 'failed', 'started', 'test', 'limited', 'overloaded', 'waiting', 'reply', 'usage', 'summary', 'permission', '']) {
            for (const p of ['claude', 'codex', '']) {
                for (const x of [false, true]) {
                    for (const w of [false, true]) {
                        for (const pm of [null, CARD0]) {
                            const spec = P.buttonsFor(e, p, x, '', w, pm, NOW0), all = [spec.send].concat(spec.more), c = P.choices(spec);
                            const st = all.filter((a) => a.act === 'status');
                            const ok = spec.send.act === 'status' ? c.list.length === all.length && c.list.every((a, i) => a === all[i]) && c.status === null
                                : c.list[0] === spec.send && c.list.every((a) => a.act !== 'status') && c.list.length === all.length - st.length && c.status === (st[0] || null) && st.length <= 1;
                            if (!ok) chBad.push([e, p, x, w, !!pm].join('/'));
                        }
                    }
                }
            }
        }
        const specCh = P.buttonsFor('needs input', 'claude'), specChJson = JSON.stringify(specCh);
        P.choices(specCh);
        check('choices(spec): the acts themselves, in buttonsFor\'s order, for every combination - one status at most, none in the list unless it is Send\'s; the spec itself untouched; no spec, nothing',
            chBad.length === 0 && JSON.stringify(specCh) === specChJson && P.choices(null).list.length === 0 && P.choices(null).status === null &&
            typeof P.choices === 'function' && Object.keys(P.choices(specCh)).join() === 'list,status', chBad.slice(0, 5).join(' | '));

        // --- usage alerts, and text from outside the page ---
        const wl = P.parseFragment(alertLink({ e: 'usage', n: '', c: '', p: '', j: '', x: '1', w: '1' }));
        check('a usage alert about a reset coming: w=1 read as wake, and kept in the tab\'s fragment',
            wl.ok && wl.f.wake === true && wl.f.jobless === true && /(^|&)w=1(&|$)/.test(P.alertFragment(wl.f)) &&
            P.parseFragment(alertLink({})).f.wake === false && !/(^|&)w=/.test(P.alertFragment(P.parseFragment(alertLink({})).f)), JSON.stringify(wl.f));
        check('usage with wake: no box, Send now big (wake), Status small; without: Status alone',
            acts('usage', '', true) === 'status|' && (() => { const b = P.buttonsFor('usage', '', true, '', true); return b.send.act === 'wake' && b.send.label === 'Send now' &&
                b.more.map((y) => y.act).join() === 'status' && b.text === false && /a probe goes first/.test(b.about); })() &&
            /About usage limits/.test(P.buttonsFor('usage', '', true, '').about) && acts('summary', '', true) === 'status|' &&
            P.buttonsFor('done', 'claude', true, '', true).send.act === 'status');
        check('Send now says so once sent', P.sentText({ act: 'wake', label: 'Send now' }) === 'Sent "Send now". The PC answers with a push.');
        const tx = (t) => P.parseFragment('#v=2&a=abcdefghij&e=done&n=3&c=x' + (t === undefined ? '' : '&text=' + t));
        const t1 = tx('hello%20world');
        check('text=: read into f.text, the link otherwise the same', t1.ok && t1.mode === 'alert' && t1.f.text === 'hello world' && t1.f.aid === 'abcdefghij', JSON.stringify(t1));
        check('text=: + is a space, %2B a plus', tx('a+b%2Bc').f.text === 'a b+c');
        check('text=: Hangul and a 4-byte emoji survive, CRLF is a newline, NUL and other controls go, the tab stays',
            tx('%ED%95%9C%20%F0%9F%98%80').f.text === HANGUL[0] + ' ' + String.fromCodePoint(0x1F600) && tx('a%0D%0Ab%00c%07%09d').f.text === 'a\nbc\td', JSON.stringify(tx('a%0D%0Ab%00c%07%09d').f.text));
        const brokenText = tx('%E0%A4');
        check('text=: a broken escape is no text - and the link is still good', brokenText.ok === true && brokenText.f.text === '' && brokenText.f.event === 'done');
        check('text=: over 16,000 characters is dropped, not cut', tx('a'.repeat(16001)).f.text === '' && tx('a'.repeat(16000)).f.text.length === 16000 && P.TEXT_MAX === 16000);
        check('text=: none is empty; surrounding space trimmed', tx().f.text === '' && tx('%20%20hi%0A').f.text === 'hi');
        const pairWithText = P.parseFragment(pairLink({}) + '&text=hello');
        check('text= on a pairing link is not read; a v1 link is refused whole as ever', pairWithText.ok && pairWithText.mode === 'pair' && !('text' in pairWithText.f) &&
            P.parseFragment('#v=1&a=abcdefghij&e=done&text=hi').why === 'old');
        check('the tab\'s kept fragment never carries the text', !/text/.test(P.alertFragment(t1.f)) && P.parseFragment(P.alertFragment(t1.f)).f.text === '');
        const specDone = P.buttonsFor('done', 'claude', false, 'done'), specTest = P.buttonsFor('test');
        const pTest = P.prefill(specTest, { text: 'hi' }, null);
        const pNew = P.prefill(specDone, { text: 'hi' }, null);
        const pOver = P.prefill(specDone, { text: 'hi' }, { text: 'what I typed' });
        const pSame = P.prefill(specDone, { text: 'hi' }, { text: 'hi' });
        const pNone = P.prefill(specDone, { text: '' }, { text: 'draft' });
        check('prefill: an alert that takes no text drops it and says so',
            pTest.text === null && pTest.note === 'This alert takes no text - what was sent along was left out.' && P.prefill(specTest, { text: '' }, null).note === '');
        check('prefill: the link\'s text wins, with the note; over a different draft the note says it replaced it',
            pNew.text === 'hi' && pNew.note === P.PREFILL_NOTE && P.PREFILL_NOTE === 'Filled in from outside the page - check it, then Send.' &&
            pOver.text === 'hi' && /It replaced what was typed here before\.$/.test(pOver.note) && pSame.note === P.PREFILL_NOTE);
        check('prefill: no text from the link - the draft as ever, no note', pNone.text === 'draft' && pNone.note === '' && P.prefill(specDone, { text: '' }, null).text === '');
        check('nothing a link can say names an act: no field of parseFragment\'s answer is act, send, press or confirm',
            ['act', 'send', 'press', 'confirm', 'go'].every((k) => !(k in P.parseFragment(alertLink({ act: 'stop', send: '1', press: '1', confirm: '1', go: '1' })).f)));

        // do=: a button on the phone's notification only marks a button here
        const chosenOf = (x) => P.parseFragment(alertLink(x)).f.chosen;
        check('do=: read only from the acts a notification button names; prompt, status, stop, junk, empty and none give nothing',
            P.CHOSEN_ACTS.join() === 'permit,refuse,retry,allow,skip,wake' && P.CHOSEN_ACTS.every((a) => chosenOf({ do: a }) === a) &&
            ['prompt', 'status', 'stop', 'ping', 'answer', 'x', 'RETRY', '', 'retry,skip', '<script>'].every((a) => chosenOf({ do: a }) === '') && chosenOf({}) === '');
        check('do=: a bad value, a broken escape too, never makes the link bad - it is none',
            P.parseFragment(alertLink({ do: 'nonsense' })).ok === true && P.parseFragment(alertLink({ do: 'retry' })).ok === true &&
            P.parseFragment(alertLink({}) + '&do=%E0%A4').ok === true && P.parseFragment(alertLink({}) + '&do=%E0%A4').f.chosen === '');
        check('do=: ignored on a pairing link; the tab\'s kept fragment never carries it',
            !('chosen' in P.parseFragment(pairLink({}) + '&do=retry').f) && !/do=/.test(P.alertFragment(P.parseFragment(alertLink({ do: 'retry' })).f)) &&
            P.parseFragment(P.alertFragment(P.parseFragment(alertLink({ do: 'retry' })).f)).f.chosen === '');
        // the fixture the PC's button table is held to: every button it shows
        // is a button the page offers for the same link
        const abFix = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'alert-buttons.json'), 'utf8'));
        const nowT = 1790000000000;
        const abMiss = [];
        abFix.cases.forEach((c) => {
            const permit = c.card ? { v: 1, t: 'Bash', w: 'x', d: '', f: '', c: '', n: 1, h: 'h', u: nowT + 60000 } : null;
            const spec = P.buttonsFor(c.event, c.provider, c.jobless, c.job, c.wake, permit, nowT);
            c.acts.forEach((a) => {
                const b = P.chosenButton(spec, a).button;
                if (!b) abMiss.push(c.name + ': ' + a);
                // a row of the page's choices (or its one Send), never the Status link
                else if (P.choices(spec).list.indexOf(b) < 0) abMiss.push(c.name + ': ' + a + ' is not a choice');
            });
        });
        check('every act of the notification\'s buttons (tests/fixtures/alert-buttons.json) is found among the page\'s choices for that alert, and chosenButton gives its label and its note: pick it, then Send',
            abFix.cases.length >= 15 && abMiss.length === 0 && abFix.cases.some((c) => c.acts.length === 0) &&
            P.chosenButton(P.buttonsFor('needs input', 'claude', false, 'needs-input'), 'allow').note === 'Chosen on the notification - pick Allow edits & continue, then tap Send.' &&
            P.chosenButton(P.buttonsFor('needs input', 'claude', false, 'needs-input'), 'skip').note === 'Chosen on the notification - pick Skip, then tap Send.', abMiss.join(' | '));
        const specNi = P.buttonsFor('needs input', 'claude', false, 'needs-input');
        check('chosenButton: the send act first, then the more ones; nothing chosen is no note; an act not offered says so, and marks nothing',
            P.chosenButton(P.buttonsFor('permission', 'claude', false, 'running', false, { u: nowT + 1000 }, nowT), 'permit').button.label === 'Allow once' &&
            P.chosenButton(specNi, '').button === null && P.chosenButton(specNi, '').note === '' &&
            P.chosenButton(specNi, 'wake').button === null && P.chosenButton(specNi, 'wake').note === 'The notification\'s answer is not offered here now - pick one above.' &&
            // one act to send: no row to pick, so the note says tap it
            P.chosenButton(P.buttonsFor('usage', '', true, '', true), 'wake').note === 'Chosen on the notification - tap Send now to send it.' &&
            P.chosenButton(P.buttonsFor('permission', 'claude', false, 'running', false, null, nowT), 'refuse').note === 'Chosen on the notification - tap Deny to send it.' &&
            P.chosenButton(P.buttonsFor('permission', 'claude', false, 'running', false, { u: nowT + 1000 }, nowT), 'permit').note === 'Chosen on the notification - pick Allow once, then tap Send.' &&
            P.chosenButton(P.buttonsFor('permission', 'claude', false, 'running', false, { u: nowT - 1 }, nowT), 'permit').button === null &&
            P.chosenButton(null, 'retry').button === null);

        // --- the payload limit ---------------------------------------------------
        if (C) {
            const rk = new Uint8Array(nodeCrypto.randomBytes(32));
            const base = P.payloadBytes('');
            const fill = (n) => HANGUL[0].repeat(Math.floor(n / 3)) + 'a'.repeat(n % 3);
            const biggest = fill(P.MAX_PAYLOAD - base);
            const big = await C.seal(rk, randomAid(), 'prompt', biggest);
            check('the limit: a payload of exactly 2900 bytes seals under ntfy\'s 4096-byte message',
                P.MAX_PAYLOAD === 2900 && P.payloadBytes(biggest) === 2900 && Buffer.from(big.payload, 'utf8').length === 2900 && big.message.length <= 4096,
                P.payloadBytes(biggest) + ' ' + big.message.length);
            check('the counter: fine, then warned before the limit, then over and Send off',
                P.counter('hi').state === 'ok' && P.counter(fill(P.WARN_AT - base)).state === 'warn' && P.WARN_AT < P.MAX_PAYLOAD &&
                P.counter(biggest).state === 'warn' && P.counter(biggest + 'a').state === 'over' && /1 bytes too long/.test(P.counter(biggest + 'a').label));
            check('the counter: an empty box reads 0 of what the payload leaves the text', P.counter('').label === '0 / ' + (2900 - base) + ' bytes', P.counter('').label);
            check('the counter counts Hangul as the 3 bytes it takes', P.payloadBytes(HANGUL) - P.payloadBytes('') === 6);
            check('and a quote or newline as the escape JSON writes', P.payloadBytes('"\n') - P.payloadBytes('') === 4);
        }
    }

    // --- a permission request's card and answer ----
    await checkPermitLogic();

    // --- an answer to a question the chat waits on ---
    await checkAnswerCrypto();

    // --- the whole page, against a fake DOM ------------------------------------
    await driveThePage();

    // --- what the page must never do ------------------------------------------
    check('the page is pure ASCII', /^[\x00-\x7f]*$/.test(html));
    check('no URL of its own: neither http:// nor https:// anywhere in it', !/https?:\/\//i.test(html));
    check('no <script src>: every script is inline', !/<script\b[^>]*\bsrc\s*=/i.test(html) && (html.match(/<script\b/gi) || []).length === 1);
    check('no <link> but the empty data: icon, the app manifest and its home-screen icon, both beside the page',
        (html.match(/<link\b[^>]*>/gi) || []).join('') === '<link rel="icon" href="data:,"><link rel="manifest" href="app.webmanifest"><link rel="apple-touch-icon" href="icon-192.png">');
    {
        const docs = path.join(root, 'docs');
        let man = null;
        try { man = JSON.parse(fs.readFileSync(path.join(docs, 'app.webmanifest'), 'utf8')); } catch (e) { }
        check('the manifest: chatq, standalone, start and scope relative (a project page sits under a subpath), the page\'s colour',
            !!man && man.name === 'chatq' && man.display === 'standalone' && man.start_url === 'reply.html' && man.scope === './' && !('id' in man) &&
            man.theme_color === '#f4f5f7' && man.background_color === '#f4f5f7');
        const size = (f) => { try { const b = fs.readFileSync(path.join(docs, f)); return b.toString('latin1', 1, 4) === 'PNG' ? b.readUInt32BE(16) + 'x' + b.readUInt32BE(20) : ''; } catch (e) { return ''; } };
        check('its icons are PNGs of the sizes it says: 192, 512 and a maskable 512',
            !!man && man.icons.map((i) => i.src + ' ' + i.sizes + ' ' + (i.purpose || 'any')).join() ===
            'icon-192.png 192x192 any,icon-512.png 512x512 any,icon-maskable-512.png 512x512 maskable' && man.icons.every((i) => size(i.src) === i.sizes));
    }
    check('no <img>, <iframe>, <object>, <embed>, <base>, <form>, <use> or <image>', !/<(img|iframe|object|embed|base|form|audio|video|source|use|image)\b/i.test(html));
    const css = (html.match(/<style>([\s\S]*?)<\/style>/) || [])[1] || '';
    check('no CSS that loads: no url() but data:, no @import, no style="" to hide one in',
        css.length > 0 && !/url\(\s*["']?(?!data:)/i.test(css) && !/@import/i.test(html) && !/\sstyle\s*=/i.test(html));
    // the board's usage table is a grid, the alert page's usage line (p#usage.usage) is text
    check('the usage grid is the board table\'s (#bUsage) alone: no bare .usage rule makes a grid',
        /(^|\})\s*#bUsage\s*\{[^}]*display\s*:\s*grid/.test(css) && !/(^|\})\s*\.usage\s*\{[^}]*display\s*:\s*grid/.test(css));
    // The HUD look (0.12.9) draws its glyphs in CSS and loads nothing; the
    // one thing the CSS may ever load is an inline SVG as a data: URL, and
    // each must be just a drawing - one <svg> with its namespace, and
    // nothing in it that references, scripts or styles
    const cssUrls = [...css.matchAll(/url\(\s*([^)]*?)\s*\)/gi)].map((u) => u[1].replace(/^["']|["']$/g, ''));
    const svgs = cssUrls.map((u) => { try { return decodeURIComponent(u.slice(u.indexOf(',') + 1)); } catch (e) { return null; } });
    check('every CSS data: URL is an SVG image, "data:image/svg+xml," and then its percent-encoded drawing',
        cssUrls.every((u) => u.startsWith('data:image/svg+xml,')), cssUrls.map((u) => u.slice(0, 30)).join(' | '));
    check('each decodes to one <svg xmlns=\'http://www.w3.org/2000/svg\' ...> and its closing tag',
        svgs.every((s) => s !== null && /^<svg xmlns='http:\/\/www\.w3\.org\/2000\/svg'[^>]*>[\s\S]*<\/svg>$/.test(s) && (s.match(/<svg\b/g) || []).length === 1),
        svgs.join(' | '));
    check('and none holds an href, <use, <image, <script, <style, foreignObject, an on...= handler or a url(',
        svgs.every((s) => s !== null && !/href|<use|<image|<script|<style|foreignObject|[\s'"]on[a-z]+\s*=|url\(/i.test(s)),
        svgs.join(' | '));
    const csp = (html.match(/<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]*)"/i) || [])[1] || '';
    const dirs = {};
    csp.split(';').map((d) => d.trim().split(/\s+/)).filter((d) => d[0]).forEach((d) => { dirs[d[0]] = d.slice(1).join(' '); });
    check('the CSP meta: nothing by default, inline style and script only, connect to https only; of its own origin only icons, the manifest and the worker',
        csp === "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src https:; img-src data: 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'" && dirs['script-src'] === "'unsafe-inline'", csp);
    check('the referrer meta: no-referrer', /<meta\s+name="referrer"\s+content="no-referrer">/i.test(html));
    const fetches = html.match(/\bfetch\(/g) || [];
    const at = html.indexOf('fetch(');
    const opts = at < 0 ? '' : html.slice(at, html.indexOf('})', at) + 2);
    // the POST, and since 0.9.0 the GET that reads the down topic
    const at2 = html.indexOf('fetch(', at + 1);
    const getOpts = at2 < 0 ? '' : html.slice(at2, html.indexOf('})', at2) + 2);
    check('two requests only, both fetch - the POST and the GET of the down topic; no XHR, beacon, socket or event source',
        fetches.length === 2 && !/XMLHttpRequest|sendBeacon|WebSocket|EventSource|importScripts|\bimport\(/.test(html));
    check('the GET: no header at all, no cookie, no referrer - a CORS simple request',
        /method:\s*'GET'/.test(getOpts) && !/headers:/.test(getOpts) && /credentials:\s*'omit'/.test(getOpts) && /referrerPolicy:\s*'no-referrer'/.test(getOpts), getOpts);
    check('the POST: Content-Type text/plain and no other header - a CORS simple request',
        /method:\s*'POST'/.test(opts) && /headers:\s*\{\s*'Content-Type':\s*'text\/plain'\s*\}/.test(opts) && (opts.match(/headers:/g) || []).length === 1, opts);
    check('the POST sends no cookie and no referrer', /credentials:\s*'omit'/.test(opts) && /referrerPolicy:\s*'no-referrer'/.test(opts));
    const named = [...html.matchAll(/\bact:\s*'([^']*)'/g)].map((m) => m[1]);
    // an alert's acts, read (the whole answer again), and the board's:
    // tests/board-page-check.js holds those to
    // the watcher's own list
    const boardActs = ['read', 'board', 'list', 'send', 'new', 'continue', 'now'];
    // 'message' is no act at all: the chat view's own row for "the text in
    // the box" (MESSAGE), which sendTapC turns into the compose act send or
    // new - it is never sealed under that name
    const localActs = named.filter((a) => a === 'message');
    check('every act written in the page is one the watcher knows - but the chat view\'s one local row, message, which is never sent under that name',
        named.length > 0 && localActs.length === 1 && /var MESSAGE = \{ act: 'message', label: 'Send' \};/.test(html) &&
        named.filter((a) => a !== 'message').every((a) => ['prompt', 'retry', 'allow', 'skip', 'stop', 'status', 'ping', 'wake', 'permit', 'refuse', 'answer'].concat(boardActs).includes(a)) &&
        !/(sendAct|seal|compose|buildPayload)\([^)]*'message'/.test(html), named.join());
    check('the key is kept in IndexedDB chatq / phone, imported as a key that will not export; localStorage chatq-phone only without it, beside the 429 count (a number), the page\'s look and which pairing has notifications on',
        /var DB = 'chatq', DB_STORE = 'phone'/.test(html) && /indexedDB\.open\(DB, 1\)/.test(html) &&
        /importKey\('raw', d, \{ name: 'HMAC', hash: 'SHA-256' \}, false, \['sign'\]\)/.test(html) && !/importKey\('raw'[^)]*\btrue\b/.test(html) &&
        /'chatq-phone'/.test(html) && (html.match(/localStorage\.setItem\(/g) || []).length === 5 && /localStorage\.setItem\(PUSH, JSON\.stringify\(\{ p: pushId\(ph\), h: ph\.host \|\| '' \}\)\)/.test(html) && [...html.matchAll(/\blset\((?!k, v)(\w+)/g)].every((m) => m[1] === 'LOOK' || m[1] === 'LOOK_PC') && /localStorage\.setItem\(PHONE, P.phoneRecord/.test(html) &&
        /localStorage\.setItem\(LIMITED, String\(n\)\)/.test(html));
    check('no request event is told preventDefault inside a transaction: a failed write aborts, never completes as kept',
        !/tx\.onerror[^\n]*preventDefault/.test(html));
    // No auto-send: sealing and sending happen only in a tap or keydown
    // handler (Send, Status, the chat's Send), with exactly one
    // named exception, askAlertRead - the page's one unprompted send, an act
    // read of the alert's whole answer, which changes nothing on the PC. A
    // crude walk over the script (strings and comments skipped, braces
    // counted) finds the function or handler each call sits inside, and the
    // map of who calls whom is pinned whole.
    {
        const js = (html.match(/<script>([\s\S]*?)<\/script>/) || [])[1] || '';
        const opens = [];
        const calls = [];
        for (let i = 0; i < js.length; i++) {
            const c = js[i];
            if (c === '/' && js[i + 1] === '/') { const nl = js.indexOf('\n', i); i = nl < 0 ? js.length : nl; continue; }
            if (c === '/' && js[i + 1] === '*') { const e = js.indexOf('*/', i + 2); i = e < 0 ? js.length : e + 1; continue; }
            if (c === '\'' || c === '"') { let j = i + 1; while (j < js.length && js[j] !== c) { if (js[j] === '\\') j++; j++; } i = j; continue; }
            if (c === '/' && /[(,=:[!&|?{};]$|^$/.test(js.slice(0, i).trimEnd().slice(-1))) {
                // a regex literal: to its closing slash, past any [...] in it
                let j = i + 1, cls = false;
                while (j < js.length && (cls || js[j] !== '/')) { if (js[j] === '\\') j++; else if (js[j] === '[') cls = true; else if (js[j] === ']') cls = false; j++; }
                i = j;
                continue;
            }
            if (c === '{') { opens.push(i); continue; }
            if (c === '}') { opens.pop(); continue; }
            if (/[\w$.]/.test(js[i - 1] || '')) continue;
            const m = /^(?:C\.)?(press|deliver|sealAnswer|seal|sendTapC|sendTap|sendAnswer|askAlertRead)\(/.exec(js.slice(i, i + 20));
            if (!m) continue;
            if (/function\s+$/.test(js.slice(Math.max(0, i - 20), i))) continue;
            calls.push({ name: m[1], at: i, stack: opens.slice() });
            i += m[0].length - 1;
        }
        // what a call sits in: the innermost named function, or the
        // element and event of the handler
        const ownerOf = (stack) => {
            for (let k = stack.length - 1; k >= 0; k--) {
                const head = js.slice(Math.max(0, stack[k] - 200), stack[k]);
                let r = /(?:async )?function (\w+)\s*\([^)]*\)\s*$/.exec(head);
                if (r) return 'fn:' + r[1];
                r = /(?:\$\('(\w+)'\)|\b(\w+))\.addEventListener\('(\w+)',\s*(?:async )?function\s*\([^)]*\)\s*$/.exec(head);
                if (r) return 'on:' + (r[1] || r[2]) + ':' + r[3];
            }
            return '?';
        };
        const who = {};
        calls.forEach((c) => { (who[c.name] = who[c.name] || new Set()).add(ownerOf(c.stack)); });
        const mapOf = (n) => [...(who[n] || [])].sort().join(' ');
        check('no auto-send: press( is called only from sendTap and the Status link\'s click; sendTap( only from Send\'s click and the box\'s keydown; sendTapC( only from the chat Send\'s click and its box\'s keydown',
            mapOf('press') === 'fn:sendTap on:stat:click' && mapOf('sendTap') === 'on:send:click on:text:keydown' && mapOf('sendTapC') === 'on:cSend:click on:cText:keydown',
            Object.keys(who).map((n) => n + '( ' + mapOf(n)).join(' | '));
        check('deliver( and sealAnswer( sit in press, sendAnswer or Try again\'s click, nowhere else; sendAnswer( is called only from sendTap and sendTapC - the picked row, tapped Send',
            mapOf('deliver') === 'fn:press fn:sendAnswer on:again:click' && mapOf('sealAnswer') === 'fn:sendAnswer' && mapOf('sendAnswer') === 'fn:sendTap fn:sendTapC' &&
            [...js.matchAll(/sendAnswer\(/g)].length === 3, Object.keys(who).map((n) => n + '( ' + mapOf(n)).join(' | '));
        const sealHeads = calls.filter((c) => c.name === 'seal').map((c) => ownerOf(c.stack));
        check('seal( is called from press and askAlertRead only - and only askAlertRead seals the act read, once, bound to the alert',
            sealHeads.slice().sort().join(' ') === 'fn:askAlertRead fn:press' && (js.match(/C\.seal\([^;]*'read'/g) || []).length === 1 &&
            /async function askAlertRead[\s\S]*?C\.seal\(await C\.alertKey\(phone\.key, aid\), aid, 'read', ''\)/.test(js), sealHeads.join());
        // askAlertRead is the one exception: called with parentheses only in
        // answerInit (no wait to make) and handed, bare, to settlePanel once
        // (when the wait for the PC ends) - where it runs at most once per alert
        const bare = [...js.matchAll(/\baskAlertRead\b(?!\s*\()/g)].filter((m) => !js.slice(js.lastIndexOf('\n', m.index) + 1, m.index).includes('//'))
            .map((m) => js.slice(Math.max(0, m.index - 40), m.index + 20).replace(/\s+/g, ' '));
        check('askAlertRead, the one unprompted send: called only from answerInit, handed to settlePanel once - nothing else mentions it',
            mapOf('askAlertRead') === 'fn:answerInit' && calls.filter((c) => c.name === 'askAlertRead').length === 1 && /async function askAlertRead\s*\(\)/.test(js) &&
            bare.filter((t) => !/function askAlertRead/.test(t)).length === 1 && /settlePanel\(id, res, askAlertRead, 'none'\)/.test(js), bare.join(' | '));
        check('and once per alert at most: the auto-ask runs under the panel\'s asked flag, set before it goes, in both ways in',
            /if \(autoAsk && !p\.asked\) \{ p\.asked = true; return autoAsk\(\); \}/.test(js) && /if \(!f\.full\) \{ p\.asked = true; return askAlertRead\(\); \}/.test(js) &&
            (js.match(/settlePanel\(/g) || []).length === 4 && /settlePanel\(id, res, null\)/.test(js) && /'noanswer', true\)/.test(js));
        // the answer's own wording: no button asks the PC for it, no second tap
        check('no "Ask the PC for it" button, no .asend, no "Tap again to ..." line for an act - the second tap is Forget\'s, Deny\'s and a replacing Pair\'s alone',
            !/\.asend|Ask the PC for it|Tap again to (skip|stop|allow)|Tap again - it will not continue|\.more button\[data-armed/.test(html) &&
            /\.key\[data-armed=\"1\"\] > \.disc/.test(css) && /\.prow \.forget\[data-armed=\"1\"\]/.test(css) && !/Tap again to send it twice|Send again/.test(html));
        // (:not([data-asking]) is a rule for the page with no question: not one of these)
        const asking = css.replace(/:not\(\[data-asking\]\)/g, '').match(/\[data-asking\][^{]*\{[^}]*\}/g) || [];
        check('while a question is asked, [data-asking] hides the box, the prefill line and the chosen line - never Send or the chat\'s Send - and the Skip/Stop rows stay',
            asking.length === 1 && /^\[data-asking\] \.compose, \[data-asking\] #prefill, \[data-asking\] #chosen\s*\{/.test(asking[0]) && !/#send|#cSend|#more/.test(asking.join()), asking.join(' | '));
        check('the chat view has no row for Status: its Status is the link beside the chat', !/#cActs \[data-act="status"\]/.test(css) && !/\.more[^{]*\{[^}]*--bad/.test(css));
        const pressSrc = (js.match(/async function press\([\s\S]*?\n    \}\r?\n/) || [''])[0];
        check('press asks for a second tap for one thing alone: Deny with the box empty (its note is typed before the tap)',
            pressSrc.length > 100 && (pressSrc.match(/\barmed\(/g) || []).length === 1 && (pressSrc.match(/confirm/g) || []).length === 1 &&
            /b\.act === 'refuse' && !text && !armed\(\{ confirm: 'Tap again to deny without a note'/.test(pressSrc), pressSrc.slice(0, 200));
        // the corner of a cut box: its stroke must reach the cut - the status
        // box and its button are cut and drawn with it, and no later rule sets a
        // background shorthand on a tiled box (it would reset the tile's image)
        check('the status box (the red one too) and its button are cut and stroked with the corner tile, so their bottom-right corners are whole',
            /\.chat \.status, \.chat \.status button \{\s*--edge: var\(--line\);\s*background-image:/.test(css) &&
            /\.chat \.status \{[^}]*border: 1px solid var\(--edge\)/.test(css) && /\.chat \.status\[data-kind="bad"\], \.chat \.status button \{ --edge: var\(--bad\); \}/.test(css) &&
            /\.chat \.status button \{ border-radius: 0; clip-path: var\(--cut\); \}/.test(css));
        check('the picked bubble, the lit box and a lone Send are lit by one rule, every other bubble at rest',
            /\.mine, \.more \.opt, \.key\.lone > \.kl \{\s*--t: 4px; --b-fill: var\(--rest-fill\); --b-edge: var\(--rest-edge\); --b-ink: var\(--rest-ink\);/.test(css) &&
            /\.mrow\.lit \.mine, \.more \.opt\[aria-checked="true"\], [^{]*\{\s*--b-fill: var\(--mine-fill\); --b-edge: var\(--mine-edge\); --b-ink: var\(--mine-ink\);/.test(css));
        // a row (the board's, and the chat's quest head) is cut at two corners
        check('a row draws both its cuts\' edges with a tile each, and the transparent rows keep them (background-color, not the shorthand)',
            /\.row \{[^}]*background-image:\s*linear-gradient\(to top right[^;]*var\(--rline\)[^;]*,\s*linear-gradient\(to top right[^;]*var\(--rline\)[^;]*;[^}]*background-position: 100% 0, 0 100%; background-size: 7px 7px;/.test(css) &&
            /\.row\[data-sec="recent"\] \{ background-color: transparent; \}/.test(css) && /\.row\[data-sec="older"\] \{ background-color: transparent; \}/.test(css));
    }
    check('the box autofocuses', /<textarea\b[^>]*\bautofocus\b/.test(html));
    check('dark and light by prefers-color-scheme', /@media \(prefers-color-scheme: dark\)/.test(html) && /<meta name="color-scheme" content="light dark">/.test(html));
    check('the keyboard resizes the page rather than covering Send', /interactive-widget=resizes-content/.test(html));
    const nj = path.join(root, 'docs', '.nojekyll');
    check('docs/.nojekyll is there, empty: GitHub Pages serves docs/ as it is', fs.existsSync(nj) && fs.statSync(nj).size === 0);

    console.log('');
    console.log('  ' + (total - failed) + ' passed, ' + failed + ' failed');
    process.exit(failed);
})().catch((e) => {
    console.log('  FAIL  threw: ' + (e && e.stack || e));
    process.exit(failed + 1);
});

// A card sealed the way the PC seals one (Protect-ChatqPermitCard), by
// Node's own crypto: the page is only ever asked to open it
function sealCard(d, aid, obj, iv) {
    const kc = hmac(Buffer.from(d), 'chatq-card:' + aid);
    iv = iv || nodeCrypto.randomBytes(16);
    const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(kc, 'enc'), iv);
    const ct = Buffer.concat([c.update(Buffer.from(typeof obj === 'string' ? obj : JSON.stringify(obj), 'utf8')), c.final()]);
    const head = 'chatq1c.' + aid + '.' + b64url(iv) + '.' + b64url(ct);
    return head + '.' + b64url(hmac(hmac(kc, 'mac'), head));
}

// The card, the permit's payload and the buttons, held to
// tests/fixtures/card-vector.json (Node's own crypto) and to the watcher:
// every act the page can send is one Invoke-ChatqReply has a case for.
async function checkPermitLogic() {
    let cv = null;
    try { cv = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'card-vector.json'), 'utf8')); } catch (e) { }
    check('the card fixture is there, ASCII', !!cv && /^[\x00-\x7f]*$/.test(fs.readFileSync(path.join(__dirname, 'fixtures', 'card-vector.json'), 'latin1')));
    if (!cv || !C || !P) return;
    const master = C.unb64url(cv.master);
    const want = JSON.parse(cv.card);
    const fromBytes = await C.openCard(master, cv.aid, cv.sealed);
    const fromKey = await C.openCard(await C.phoneKey(new Uint8Array(master)), cv.aid, cv.sealed);
    check('openCard: the fixture\'s card opens with the raw key and with the kept CryptoKey, to the card exactly',
        JSON.stringify(fromBytes) === JSON.stringify(want) && JSON.stringify(fromKey) === JSON.stringify(want) && want.w.indexOf(HANGUL) > 0, JSON.stringify(fromBytes));
    check('the card fixture: its seal is Node\'s, and the card names the request\'s own digest',
        sealCard(master, cv.aid, cv.card, unb64(cv.iv)) === cv.sealed && want.h === cv.digest &&
        cv.digest === b64url(nodeCrypto.createHash('sha256').update(Buffer.from('chatq-permit\n' + cv.rid + '\n' + cv.tool + '\n' + cv.inputRaw, 'utf8')).digest().subarray(0, 16)));
    const parts = cv.sealed.split('.');
    const flip = (i) => { const p = parts.slice(); const c = p[i][3]; p[i] = p[i].slice(0, 3) + (c === 'A' ? 'B' : 'A') + p[i].slice(4); return p.join('.'); };
    const bad = [flip(2), flip(3), flip(4)];
    const opened = await Promise.all(bad.map((m) => C.openCard(master, cv.aid, m)));
    check('openCard: a changed byte in the iv, the ciphertext or the MAC gives null', opened.every((o) => o === null));
    check('openCard: another alert\'s id, another key, a reply message or junk gives null',
        (await C.openCard(master, 'zzzzzzzzzz', cv.sealed)) === null && (await C.openCard(new Uint8Array(nodeCrypto.randomBytes(32)), cv.aid, cv.sealed)) === null &&
        (await C.openCard(master, cv.aid, cv.permitMessage)) === null && (await C.openCard(master, cv.aid, 'chatq1c.abcdefghij.x.y.z')) === null &&
        (await C.openCard(master, cv.aid, '')) === null);
    // the permit: h last, and only when given
    check('buildPayload without h is the reply fixture\'s payload still; with h, the permit fixture\'s',
        C.buildPayload('prompt', 'yes, commit it ' + HANGUL, 'AAAAAAAAAAAAAAAAAAAAAA', 1790000000000) === vec.payload &&
        C.buildPayload('permit', '', 'AAAAAAAAAAAAAAAAAAAAAA', 1790000000000, cv.digest) === cv.permitPayload);
    const sp = await C.seal(await C.alertKey(master, cv.aid), cv.aid, 'permit', '', { iv: C.unb64url(cv.replyIv), nonce: 'AAAAAAAAAAAAAAAAAAAAAA', ts: 1790000000000 }, cv.digest);
    const spo = openMessage(sp.message, alertKeyOf(master, cv.aid));
    check('the sealed permit: the fixture\'s message byte for byte, and h opens intact', sp.message === cv.permitMessage && !!spo && spo.json.h === cv.digest &&
        Object.keys(spo.json).join() === 'v,act,text,nonce,ts,h', sp.message);
    const rk = new Uint8Array(nodeCrypto.randomBytes(32)), raid = randomAid();
    const lost = [];
    for (const act of ['permit', 'refuse']) {
        const o = openMessage((await C.seal(rk, raid, act, act === 'refuse' ? 'not now ' + HANGUL : '', undefined, act === 'permit' ? cv.digest : undefined)).message, Buffer.from(rk));
        if (!o || o.json.act !== act || (act === 'permit') !== ('h' in o.json)) lost.push(act);
    }
    check('round trip: permit (with h) and refuse (without)', lost.length === 0, lost.join());

    // the buttons, and what the page shows
    const now = 1790000000000;
    const card = { v: 1, t: 'Bash', w: 'git push', d: 'Push', f: 'parser', c: 'Parser', n: 12, h: cv.digest, u: now + 12 * 60000 };
    const open = P.buttonsFor('permission', 'claude', false, 'running', false, card, now);
    check('a permission request with its card: Allow once, Deny - two choices, picked then Send, no second tap - and Status apart; the box a note for Deny, optional',
        open.send.act === 'permit' && open.send.label === 'Allow once' && !('confirm' in open.send) &&
        open.more.map((b) => b.act + ':' + b.label).join('|') === 'refuse:Deny|status:Status' && !('confirm' in open.more[0]) && !('confirm' in open.more[1]) &&
        P.choices(open).list.map((b) => b.act).join() === 'permit,refuse' && P.choices(open).status.act === 'status' && open.text === true && open.optional === true &&
        open.placeholder === 'A note for Claude, with Deny (optional)' && open.hint === 'the note goes only with Deny');
    const late = P.buttonsFor('permission', 'claude', false, 'running', false, card, card.u);
    const none = P.buttonsFor('permission', 'claude', false, 'running', false, null, now);
    const acts = (b) => [b.send].concat(b.more).map((y) => y.act);
    check('no Allow after the deadline (Status alone), nor without a card that opened (Deny and Status)',
        acts(late).join() === 'status' && late.text === false && acts(none).join() === 'refuse,status' && none.text === true &&
        acts(late).concat(acts(none)).indexOf('permit') < 0);
    check('ACTS holds permit and refuse', P.ACTS.indexOf('permit') >= 0 && P.ACTS.indexOf('refuse') >= 0);
    const routes = fs.readFileSync(path.join(root, 'native', 'crates', 'chatq-core', 'src', 'replyacts.rs'), 'utf8').split('#[cfg(test)]')[0];
    check('and each is an act the watcher has a case for (replyacts::route)', P.ACTS.every((a) => routes.indexOf('"' + a + '"') >= 0), P.ACTS.filter((a) => routes.indexOf('"' + a + '"') < 0).join());
    const pv = P.permitView(Object.assign({}, card, { c: 'Parser rewrite ' + HANGUL }), { provider: 'claude' }, now);
    check('the card shown: #12 and the chat, Allow this once?, the call, the tool and folder, Claude\'s words, the time left, the fine print',
        pv.state === 'open' && pv.kicker === '#12 Parser rewrite ' + HANGUL && pv.head === 'Allow this once?' && pv.what === 'git push' &&
        pv.where === 'Bash \u00b7 in parser' && pv.detail === 'Claude: Push' && /^answer by \d\d:\d\d - 12 min left$/.test(pv.left) &&
        pv.fine === 'Allow runs this one call. It changes nothing else the run may do.' && !pv.body, JSON.stringify(pv));
    const asked = (p) => P.permitView(card, { provider: p }, now).detail + ' | ' + P.buttonsFor('permission', p, false, 'running', false, card, now).placeholder;
    check('the asker is named by the request\'s provider',
        asked('codex') === 'Codex: Push | A note for Codex, with Deny (optional)' && asked('copilotcli') === 'Copilot CLI: Push | A note for Copilot CLI, with Deny (optional)',
        asked('codex') + ' / ' + asked('copilotcli'));
    check('no provider, or one not known: nobody is named',
        ['', undefined, 'gemini', 'constructor'].every((p) => asked(p) === 'It says: Push | A note with Deny (optional)'), asked(''));
    const risks = (r) => P.permitView(Object.assign({}, card, r === undefined ? {} : { r }), {}, now).risk.join('|');
    check('r: the words of its letters in their fixed order; a letter not known, no r or no string: none',
        risks('odfi') === 'DELETES FILES|FORCE PUSH|INSTALLS|OUTSIDE PROJECT' && risks('zf') === 'FORCE PUSH' &&
        risks(undefined) === '' && risks(7) === '' && pv.risk.length === 0, risks('odfi'));
    const px = P.permitView(Object.assign({}, card, { x: 1 }), {}, now);
    check('a card whose call is not all there (x): says so, and to deny what cannot be told', px.state === 'open' &&
        /^Not all of this call is shown - parts are hidden \(\*\*\*\) or cut\. If you cannot tell what it does, Deny\.$/.test(px.body), JSON.stringify(px));
    const pl = P.permitView(card, {}, card.u + 1);
    const pn = P.permitView(null, { seq: '12', title: 'Parser' }, now);
    check('too late: At <time> the run went on without it; no card: nothing to approve here',
        pl.state === 'late' && pl.head === 'Too late' && /^At \d\d:\d\d the run went on without it\.$/.test(pl.body) &&
        pn.state === 'none' && pn.head === 'Nothing to approve here' && /sealed for another key, or changed on the way/.test(pn.body) && pn.kicker === '#12 Parser');
    // the link: r read only in a card's own shape, and kept for a reload
    const withCard = P.parseFragment('#v=2&a=abcdefghij&e=permission&n=12&c=x&p=claude&j=running&r=' + encodeURIComponent(cv.sealed));
    const junk = P.parseFragment('#v=2&a=abcdefghij&e=permission&n=12&r=' + encodeURIComponent('<script>'));
    check('a permission link: r read as the card, kept in the tab\'s fragment; anything else in r is dropped',
        withCard.ok && withCard.f.card === cv.sealed && P.parseFragment(P.alertFragment(withCard.f)).f.card === cv.sealed &&
        junk.ok && junk.f.card === '' && P.alertFragment(junk.f).indexOf('r=') < 0);
}

// The alert-bound answer (act answer on chatq1), held to
// tests/fixtures/ask-vector.json - Node's own crypto - and opened as the
// watcher opens a reply. The board-bound one is board-page-check.js's.
async function checkAnswerCrypto() {
    let av = null, text = '';
    try { text = fs.readFileSync(path.join(__dirname, 'fixtures', 'ask-vector.json'), 'latin1'); av = JSON.parse(text); } catch (e) { }
    check('the ask fixture is there, ASCII', !!av && /^[\x00-\x7f]*$/.test(text));
    if (!av || !C || !P) return;
    const master = unb64(av.master), iv = unb64(av.iv);
    const k = alertKeyOf(master, av.aid);
    const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(k, 'enc'), iv);
    const head = 'chatq1.' + av.aid + '.' + b64url(iv) + '.' + b64url(Buffer.concat([c.update(Buffer.from(av.alertPayload, 'utf8')), c.final()]));
    check('the ask fixture: its alert message is Node\'s seal of its payload under HMAC(D, "chatq-alert:" + aid)', av.kAlert === b64url(k) &&
        av.alertMessage === head + '.' + b64url(hmac(hmac(k, 'mac'), head)) && (openMessage(av.alertMessage, k) || {}).text === av.alertPayload);
    const x = { rid: av.rid, qh: av.qh, a: av.a, o: av.o };
    const built = C.buildAnswerPayload(av.nonce, av.ts, x);
    check('buildAnswerPayload: the fixture\'s payload byte for byte - buildPayload\'s layout, text empty, then rid, qh, a, o',
        built === av.alertPayload && Object.keys(JSON.parse(built)).join() === 'v,act,text,nonce,ts,rid,qh,a,o' && built.indexOf('free text ' + HANGUL) > 0 &&
        built === JSON.stringify({ v: 1, act: 'answer', text: '', nonce: av.nonce, ts: av.ts, rid: av.rid, qh: av.qh, a: av.a, o: av.o }), built);
    check('and every other reply is as it was: the reply fixture\'s payload from buildPayload still', C.buildPayload('prompt', 'yes, commit it ' + HANGUL, 'AAAAAAAAAAAAAAAAAAAAAA', 1790000000000) === vec.payload);
    const fixed = { iv: new Uint8Array(iv), nonce: av.nonce, ts: av.ts };
    const s1 = await C.sealAnswer(await C.alertKey(new Uint8Array(master), av.aid), av.aid, x, fixed);
    const s2 = await C.sealAnswer(await C.alertKey(await C.phoneKey(new Uint8Array(master)), av.aid), av.aid, x, fixed);
    check('sealAnswer: the fixture\'s alert message byte for byte, from the raw D and from the kept key', s1.message === av.alertMessage && s2.message === av.alertMessage &&
        s1.payload === av.alertPayload, s1.message);
    const rk = new Uint8Array(nodeCrypto.randomBytes(32)), raid = randomAid();
    const fresh = await C.sealAnswer(rk, raid, x);
    const fo = openMessage(fresh.message, Buffer.from(rk));
    check('a fresh one: a new nonce and the time now, and the watcher opens it to the same answer', !!fo && fo.aid === raid && fo.json.act === 'answer' && fo.json.text === '' &&
        JSON.stringify(fo.json.a) === JSON.stringify(av.a) && JSON.stringify(fo.json.o) === JSON.stringify(av.o) && fo.json.nonce !== av.nonce &&
        fresh.message !== (await C.sealAnswer(rk, raid, x)).message);
    check('after it is sent: "Sent - the PC reads it within about 20 s."; answer is in ACTS', P.sentText({ act: 'answer', label: 'Send answer' }) === 'Sent - the PC reads it within about 20 s.' &&
        P.ACTS.indexOf('answer') >= 0);
}

// The page's whole script under a fake DOM: just enough elements, a clock it
// reads, storage that outlives a reload as a tab's and a phone's do (the
// phone's IndexedDB too), and a fetch that records what it was given and
// answers as it is told - or holds its answer until released.
// every look the page made was for this alert's own messages on the down topic
const onlyLooks = (pg) => pg.gets.every((g) => { const u = new URL(g.url); return u.searchParams.get('poll') === '1' && !!u.searchParams.get('title'); });
async function driveThePage() {
    const script = (html.match(/<script>([\s\S]*?)<\/script>/) || [])[1];
    const tags = [...html.matchAll(/<\w+\b([^>]*?)\bid="([^"]+)"([^>]*)>/g)];
    const ids = tags.map((m) => m[2]);
    // what the HTML itself hides until the script shows it
    const hiddenAtFirst = new Set(tags.filter((m) => /\shidden(\s|=|$)/.test(m[1] + ' ' + m[3])).map((m) => m[2]));
    const D = nodeCrypto.randomBytes(32);
    const SERVER = 'https://ntfy.sh', TOPIC = 'chatq-topictopictopictopic12';
    const phoneRec = (d, x) => JSON.stringify(Object.assign({ v: 2, s: SERVER, t: TOPIC, d: b64url(d), at: 1789990000000, h: 'DESKTOP-7' }, x));
    const frag = (x) => fragOf(Object.assign({ v: '2', a: 'abcdefgh23', e: 'needs input', n: '12', c: 'Fix the build', p: 'claude', j: 'needs-input' }, x));
    const pairFrag = (x) => fragOf(Object.assign({ v: '2', m: 'pair', s: SERVER, t: 'chatq-newtopicnewtopicnewtopi', a: 'pairpairpa', n: pv.modulus, x: pv.exponent, h: 'DESKTOP-7' }, x));
    const realSetTimeout = setTimeout;
    const waitFor = async (ok) => {
        for (let i = 0; i < 400 && !ok(); i++) await new Promise((r) => realSetTimeout(r, 5));
        return ok();
    };
    const type = (e, v) => { e.value = v; e.fire('input'); };
    // An alert about a chat that came without its whole answer (no f=1) asks
    // the PC for it by itself - one sealed act read, the page's one send
    // without a tap. The harness tells that read from what a test taps: it
    // opens each alert-bound POST with the keys it knows (every D a test
    // made or learned) and files a read in page.reads, the rest in
    // page.posts. A test about taps counts page.posts; the read has checks
    // of its own, and every "nothing sent" check also looks at page.reads.
    const knownD = [D];
    const learn = (d) => { if (d && !knownD.some((x) => Buffer.from(x).equals(Buffer.from(d)))) knownD.push(Buffer.from(d)); return d; };
    const readOf = (body) => {
        const m = /^chatq1\.([a-z2-7]{10})\./.exec(String(body));
        if (!m) return false;
        for (const d of knownD) {
            const o = openMessage(body, alertKeyOf(d, m[1]));
            if (o) return o.json.act === 'read';
        }
        return false;
    };
    const iso = (ms) => new Date(ms).toISOString();
    // the PC's down message: "chatq3d." + did, the JSON raw-deflated, sealed under HMAC(D, "chatq-down:" + did)
    const sealDown = (d, did, obj) => {
        const k = hmac(Buffer.from(d), 'chatq-down:' + did);
        const iv = nodeCrypto.randomBytes(16);
        const c = nodeCrypto.createCipheriv('aes-256-cbc', hmac(k, 'enc'), iv);
        const head = 'chatq3d.' + did + '.' + b64url(iv) + '.' + b64url(Buffer.concat([c.update(zlib.deflateRawSync(Buffer.from(JSON.stringify(obj), 'utf8'))), c.final()]));
        return head + '.' + b64url(hmac(hmac(k, 'mac'), head));
    };
    let clock = 1790000000000;
    class FakeDate extends Date {
        constructor(...a) { if (a.length) super(...a); else super(clock); }
        static now() { return clock; }
    }

    // one run of the page: a fresh document; the tab's sessionStorage and
    // the phone's localStorage kept across runs, as a reload keeps them
    const store = new Map(), local = new Map(), dbs = new Map();
    const storage = (m, opt) => ({
        setItem: (k, v) => { if (opt && opt.refuse) throw new Error('QuotaExceededError'); m.set(k, String(v)); },
        getItem: (k) => (m.has(k) ? m.get(k) : null),
        removeItem: (k) => { m.delete(k); }
    });
    // a record of the phone in IndexedDB (db chatq, store phone) by its slot -
    // the first PC's is 'phone' - or undefined
    const kept = (slot) => {
        const db = dbs.get('chatq');
        const st = db && db.stores.get('phone');
        return st ? st.get(slot || 'phone') : undefined;
    };
    // every slot there, in key order
    const slots = () => {
        const db = dbs.get('chatq');
        const st = db && db.stores.get('phone');
        return st ? Array.from(st.keys()).sort() : [];
    };
    // Everything the phone and the tab keep, as text, CryptoKeys aside: no
    // form of D may be in it - base64url, base64, hex, or the bytes as a list
    const noRawKey = (d) => {
        d = Buffer.from(d);
        const forms = [b64url(d), d.toString('base64'), d.toString('hex'), Array.from(d).join(',')];
        const texts = [...local.values(), ...store.values()];
        for (const db of dbs.values()) {
            for (const st of db.stores.values()) {
                for (const v of st.values()) {
                    texts.push(JSON.stringify(v, (k, x) => (x && x.constructor && x.constructor.name === 'CryptoKey' ? '[CryptoKey]' :
                        x instanceof Uint8Array || x instanceof ArrayBuffer || Buffer.isBuffer(x) ? Array.from(new Uint8Array(x.buffer || x)).join(',') : x)));
                }
            }
        }
        return texts.every((t) => forms.every((f) => String(t).indexOf(f) < 0));
    };
    // opt: noIdb (no IndexedDB at all), idb (fakeIndexedDb's options),
    // refuseLocal (localStorage throws on a write)
    const load = async (hash, opt) => {
        opt = opt || {};
        const doc = { activeElement: null, title: '', els: {} };
        const el = fakeElement(doc);
        ids.forEach((id) => {
            doc.els[id] = el(id, id === 'text' ? 'textarea' : ['send', 'again', 'pair', 'stat'].includes(id) ? 'button' : 'div');
            doc.els[id].hidden = hiddenAtFirst.has(id);
        });
        doc.getElementById = (id) => doc.els[id] || null;
        doc.createElement = (tag) => el('', tag);
        // opt.vis: a document that can be out of view, and says when it is
        // seen again (page.see)
        const docOn = {};
        if (opt.vis) {
            doc.visibilityState = opt.vis;
            doc.addEventListener = (t, fn) => { (docOn[t] = docOn[t] || []).push(fn); };
        }
        const loc = { hash, pathname: '/cyberdeck-mk5/reply.html', search: '' };
        const hist = { replaceState: (s, t, url) => { loc.hash = url.indexOf('#') >= 0 ? url.slice(url.indexOf('#')) : ''; } };
        const winOn = {};
        const win = { crypto: webcrypto, TextEncoder, addEventListener(t, fn) { (winOn[t] = winOn[t] || []).push(fn); } };
        // posts: what a test tapped for; reads: the page's own act read (see
        // readOf); gets: looks at the down topic, answered from page.feed (a
        // title -> messages map), empty when it holds nothing
        const posts = [], reads = [], gets = [], feed = new Map(opt.feed || []), timers = [];
        const page = { doc, loc, posts, reads, gets, feed, timers, answer: opt.answer || { ok: true, status: 200 }, release: null };
        const fakeFetch = (url, o) => {
            if (!(o && o.method === 'POST')) {
                gets.push({ url, o });
                if (page.probe && page.probe.throw) return Promise.reject(page.probe.throw);
                const lines = (feed.get(new URL(url).searchParams.get('title')) || []).map((m, i) => JSON.stringify(Object.assign({ id: 'm' + i, time: 1, event: 'message', topic: 'down' }, m)));
                return Promise.resolve({ ok: true, status: 200, text: async () => lines.join('\n') + '\n' });
            }
            (readOf(o.body) ? reads : posts).push({ url, o });
            const a = page.answer;
            if (a.hold) return new Promise((res) => { page.release = (x) => res(x || { ok: true, status: 200 }); });
            return a.throw ? Promise.reject(a.throw) : Promise.resolve(a);
        };
        // timers never run by themselves: a test runs the ones it means to,
        // by their delay
        const fakeSetTimeout = (fn, ms) => { timers.push({ fn, ms: ms || 0, done: false }); return timers.length; };
        const fakeClearTimeout = (id) => { if (timers[id - 1]) timers[id - 1].done = true; };
        const idb = opt.noIdb ? undefined : fakeIndexedDb(dbs, opt.idb);
        win.indexedDB = idb;
        const names = ['document', 'window', 'location', 'history', 'sessionStorage', 'localStorage', 'indexedDB', 'navigator', 'fetch', 'crypto', 'TextEncoder',
            'btoa', 'atob', 'URL', 'Date', 'setTimeout', 'clearTimeout', 'AbortController'];
        Object.assign(win, opt.win);
        new Function(...names, script)(doc, win, loc, hist, storage(store), storage(local, { refuse: opt.refuseLocal }), idb, Object.assign({ userAgent: ANDROID_UA }, opt.nav),
            fakeFetch, webcrypto, TextEncoder, btoa, atob, URL, FakeDate, fakeSetTimeout, fakeClearTimeout, AbortController);
        page.$ = (id) => doc.els[id];
        // the acts' bubbles: Send stands among them beside the lit one, or alone
        page.more = () => doc.els.more.kids.filter((b) => b !== doc.els.send);
        page.btn = (act) => page.more().find((b) => b.getAttribute('data-act') === act);
        // the act bubbles: their words, the act ticked, and a pick (a tap on a bubble, which sends nothing).
        // The message has no bubble: it is the pick when Send says so and none is ticked
        page.rows = () => page.more().map((b) => b.textContent);
        page.ticked = () => page.more().filter((b) => b.getAttribute('aria-checked') === 'true').map((b) => b.getAttribute('data-act')).join() ||
            (page.more().length && doc.els.send.getAttribute('data-act') === 'prompt' ? 'prompt' : '');
        // the message is picked again by a tap in its box
        page.pick = (act) => (act === 'prompt' ? doc.els.text : page.btn(act)).fire('click');
        // where Send stands: at the box, by an act's bubble, alone as that bubble, or none seen
        page.place = () => {
            const send = doc.els.send, box = doc.els.more;
            if (send.cls.has('none')) return 'none';
            if (send.parentNode === doc.els.mrow) return 'box';
            if (send.parentNode !== box) return 'gone';
            return send.cls.has('lone') ? 'alone' : 'by ' + box.kids[box.kids.indexOf(send) - 1].getAttribute('data-act');
        };
        // run the timers due by a delay filter, and what they start, until none is left
        page.run = async (due) => {
            for (let n = 0; n < 50; n++) {
                await new Promise((r) => realSetTimeout(r, 25));
                const t = timers.find((x) => !x.done && due(x.ms));
                if (!t) break;
                t.done = true;
                await t.fn();
            }
            await new Promise((r) => realSetTimeout(r, 25));
        };
        page.see = (v) => { doc.visibilityState = v; (docOn.visibilitychange || []).forEach((fn) => fn()); };
        page.go = (h) => { loc.hash = h; (winOn.hashchange || []).forEach((fn) => fn()); };
        page.fire = (t, ev) => { (winOn[t] || []).forEach((fn) => fn(ev)); };
        page.open = (i) => (posts[i] ? openMessage(posts[i].o.body, alertKeyOf(D, posts[i].o.body.split('.')[1])) : null);
        page.cardKind = () => (doc.els.card.hidden ? null : doc.els.card.getAttribute('data-kind'));
        // the page reads what the phone keeps before it shows anything
        page.ready = await waitFor(() => !doc.els.app.hidden || !doc.els.card.hidden || (doc.els.board && !doc.els.board.hidden));
        // an alert that asks for its answer by itself says so at once (the
        // panel's state 'asked'); wait until that read has gone, so a test
        // that sets page.answer next never races it
        if (!doc.els.app.hidden && doc.els.answer.getAttribute('data-state') === 'asked') await waitFor(() => reads.length > 0);
        // the bare page on a paired phone is the board, which asks for itself
        page.board = () => !!doc.els.board && !doc.els.board.hidden;
        page.openCompose = (i, d) => {
            const m = posts[i] && /^chatq3c\.([a-z2-7]{10})\./.exec(posts[i].o.body);
            return m ? openComposeMessage(posts[i].o.body, hmac(Buffer.from(d), 'chatq-phone:' + m[1])) : null;
        };
        return page;
    };
    if (!script || !ids.includes('text') || !ids.includes('pair')) {
        check('the page: its script and elements found', false);
        return;
    }

    // --- not paired ------------------------------------------------------------
    let pg;
    try {
        pg = await load(frag({ e: 'done' }));
    } catch (e) {
        check('the page loads under a fake DOM', false, e.message);
        return;
    }
    check('the page shows something once it has read what the phone keeps', pg.ready);
    check('not paired, an alert: a card that says exactly what to run on the PC, and no form',
        pg.$('app').hidden && pg.cardKind() === 'unpaired' && pg.$('cardHead').textContent === 'This phone is not paired' &&
        pg.$('cardCode').textContent === 'chatnotify -Pair' && !pg.$('cardCode').hidden && /Pair phone in the setup window/.test(pg.$('cardAfter').textContent) &&
        pg.$('pair').hidden && pg.$('kicker').textContent === '#12 Fix the build - done' && pg.$('cardBig').hidden, pg.$('cardHead').textContent);
    check('not paired: nothing posted', pg.posts.length === 0);
    store.clear();
    const none = await load('');
    check('no link and not paired: the same card', none.cardKind() === 'unpaired' && none.$('kicker').hidden);

    // --- pairing ---------------------------------------------------------------
    const pf = pairFrag({});
    pg = await load(pf);
    check('a pairing link: "Pair this phone with chatq on <h>", what it does, one big Pair button',
        pg.cardKind() === 'pair' && pg.$('cardHead').textContent === 'Pair this phone with chatq on DESKTOP-7' && pg.$('cardBody').textContent.length > 40 &&
        !pg.$('pair').hidden && pg.$('pair').textContent === 'Pair' && pg.$('cardWarn').hidden && pg.posts.length === 0, pg.$('cardHead').textContent);
    check('a pairing link is not kept in the tab\'s storage, and stays in the bar until it is used', !store.has('chatq-reply') && pg.loc.hash === pf);
    pg.answer = { ok: false, status: 503 };
    pg.$('pair').fire('click');
    check('Pair: busy at once', pg.$('pair').disabled && pg.$('pair').textContent === 'Pairing\u2026');
    await waitFor(() => pg.posts.length === 1 && !pg.$('pair').disabled);
    check('a failed pairing POST: said, Try again offered, and NOTHING kept on the phone',
        pg.$('cardStatusText').textContent === 'ntfy.sh answered 503.' && pg.$('pair').textContent === 'Try again' && !local.has('chatq-phone') &&
        kept() === undefined && pg.loc.hash === pf);
    pg.answer = { ok: true, status: 200 };
    pg.$('pair').fire('click');
    await waitFor(() => pg.posts.length === 2 && pg.cardKind() === 'paired');
    const p0 = pg.posts[0] || { o: {} }, p1 = pg.posts[1] || { o: {} };
    check('Pair: to the link\'s server and topic, text/plain alone', p1.url === SERVER + '/chatq-newtopicnewtopicnewtopi' && p1.o.method === 'POST' &&
        JSON.stringify(p1.o.headers) === '{"Content-Type":"text/plain"}' && p1.o.credentials === 'omit', JSON.stringify(p1.url));
    check('Try again sends the very same sealed pairing - the same key - in case the first did arrive', !!p0.o.body && p0.o.body === p1.o.body);
    const po = openPair(p1.o.body);
    // D is what the PC got; the phone itself no longer has it in any form
    const phoneD = learn(po && typeof po.json.d === 'string' ? unb64(po.json.d) : null);
    check('the PC opens it: v 2, a D of 32 bytes, the label, ts', !!po && po.pid === 'pairpairpa' && po.json.v === 2 && !!phoneD && phoneD.length === 32 &&
        po.json.label === 'Android - Chrome 128' && po.json.ts === clock && Buffer.byteLength(po.text) <= 190, po && po.text);
    const rec = kept();
    check('kept in IndexedDB only after the POST went through: chatq / phone = {v: 3, s, t, key, at, h, code}, nothing in localStorage',
        !!rec && Object.keys(rec).join() === 'v,s,t,key,at,h,code' && rec.v === 3 && rec.s === SERVER && rec.t === 'chatq-newtopicnewtopicnewtopi' &&
        rec.h === 'DESKTOP-7' && rec.at === clock && !local.has('chatq-phone'), rec && Object.keys(rec).join());
    const recKey = rec && rec.key;
    const exportRefused = recKey ? await webcrypto.subtle.exportKey('raw', recKey).then(() => false, () => true) : false;
    check('the key kept is a CryptoKey that will not export: HMAC SHA-256, sign only',
        !!recKey && recKey.constructor.name === 'CryptoKey' && recKey.extractable === false && recKey.type === 'secret' && recKey.algorithm.name === 'HMAC' &&
        recKey.algorithm.hash.name === 'SHA-256' && recKey.usages.join() === 'sign' && exportRefused);
    if (recKey && phoneD) {
        const aid = randomAid();
        const fromKept = Buffer.from(new Uint8Array(await webcrypto.subtle.sign('HMAC', recKey, Buffer.from('chatq-alert:' + aid))));
        check('k from the kept key is k from the D the PC got', fromKept.equals(alertKeyOf(phoneD, aid)));
    }
    check('no raw D anywhere the phone or the tab keeps things', !!phoneD && noRawKey(phoneD));
    const code = phoneD ? codeOf(phoneD) : '';
    check('the code after the POST: big, "123 456", the code of the D the PC got, and kept with the key',
        pg.$('cardHead').textContent === 'On the PC, confirm this code' && !pg.$('cardBig').hidden && pg.$('cardBig').textContent === code.slice(0, 3) + ' ' + code.slice(3) &&
        !!rec && rec.code === code && pg.$('kicker').textContent === 'chatq on DESKTOP-7', pg.$('cardBig').textContent + ' / ' + code);
    check('paired once the PC confirms the code: said so, nothing to press, and the pairing link gone from the bar',
        pg.$('cardStatusText').textContent === 'Sent - paired once the PC confirms the code.' && pg.$('cardStatus').getAttribute('data-kind') === 'ok' &&
        /Confirm the one with this code/.test(pg.$('cardBody').textContent) && pg.$('cardWarn').hidden && pg.$('pair').hidden && pg.loc.hash === '');
    const sameAgain = await load(pf);
    check('the same pairing link again: already used, nothing to press (a second send would break the pairing), the code shown again',
        sameAgain.cardKind() === 'same' && sameAgain.$('pair').hidden && sameAgain.$('cardHead').textContent === 'This pairing alert is already used' &&
        sameAgain.$('cardBig').textContent === code.slice(0, 3) + ' ' + code.slice(3) && sameAgain.posts.length === 0);
    const home = await load('');
    await waitFor(() => home.posts.length === 1);
    const ho = phoneD ? home.openCompose(0, phoneD) : null;
    check('paired, and no link: the board - headed by the PC\'s name, and it asks the PC for itself, sealed with the kept key', home.board() && home.cardKind() === null &&
        home.$('bHost').textContent === 'DESKTOP-7' && !!ho && ho.json.act === 'board' && home.posts[0].url === SERVER + '/chatq-newtopicnewtopicnewtopi' &&
        home.$('bNote').hidden, home.$('bHost').textContent + ' / ' + (ho && ho.text));
    // an alert link now opens the form, the key derived from what was kept
    if (phoneD) {
        const a = await load(frag({ e: 'done', n: '3', c: 'paired now' }));
        type(a.$('text'), 'hello');
        a.$('send').fire('click');
        await waitFor(() => a.posts.length === 1 && a.$('status').getAttribute('data-kind') === 'ok');
        const ao = a.posts[0] ? openMessage(a.posts[0].o.body, alertKeyOf(phoneD, 'abcdefgh23')) : null;
        check('after pairing, an alert\'s reply is sealed with the kept key, to the paired topic',
            !!ao && ao.json.text === 'hello' && a.posts[0].url === SERVER + '/chatq-newtopicnewtopicnewtopi');
    }

    // --- another PC's pairing link on a paired phone: added beside the first ------
    const deskRec = kept(), deskD = phoneD;
    const LAP = 'chatq-othertopicothertopicothe';
    const otherFrag = pairFrag({ t: LAP, a: 'otherpairp', h: 'LAPTOP' });
    const other = await load(otherFrag);
    const ow = other.$('cardWarn').textContent;
    check('another PC\'s pairing link: the add card - "... too", only if you just pressed Pair phone, where replies would go, and the PC that stays paired',
        other.cardKind() === 'add' && !other.$('cardWarn').hidden && /^Only continue if you just pressed Pair phone on your PC\./.test(ow) &&
        ow.indexOf('ntfy.sh, topic chatq-othert\u2026') >= 0 && /This phone stays paired with chatq on DESKTOP-7\.$/.test(ow) && !/ends here/.test(ow) &&
        !other.$('pair').hidden && other.$('pair').textContent === 'Pair' && other.$('cardHead').textContent === 'Pair this phone with chatq on LAPTOP too', ow);
    other.$('pair').fire('click');
    check('Pair (add): the first tap only asks', other.posts.length === 0 && other.$('pair').textContent === 'Tap again to pair' &&
        other.$('pair').getAttribute('data-armed') === '1' && !other.$('pair').disabled);
    clock += 120;
    other.$('pair').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('Pair (add): a second tap 120 ms later does nothing, still asking', other.posts.length === 0 && other.$('pair').getAttribute('data-armed') === '1');
    clock += 500;
    other.$('pair').fire('click');
    await waitFor(() => other.posts.length === 1 && other.cardKind() === 'paired');
    const oo = other.posts[0] ? openPair(other.posts[0].o.body) : null;
    const otherD = learn(oo ? unb64(oo.json.d) : null);
    const lapRec = kept('phone:' + LAP);
    check('a second tap past 500 ms adds it: to the new topic, a new D, a record of its own in "phone:" and its topic - the first PC\'s record untouched',
        !!otherD && other.posts[0].url === SERVER + '/' + LAP && !otherD.equals(deskD || Buffer.alloc(0)) && !!lapRec && slots().join() === 'phone,phone:' + LAP &&
        kept() === deskRec && lapRec.t === LAP && lapRec.h === 'LAPTOP' && lapRec.code === codeOf(otherD) && lapRec.key.extractable === false &&
        other.$('cardBig').textContent === codeOf(otherD).slice(0, 3) + ' ' + codeOf(otherD).slice(3) && !local.has('chatq-phone'), slots().join());
    check('both records: {v, s, t, key, at, h, code}, each key a CryptoKey that will not export, and no raw D of either anywhere',
        [deskRec, lapRec].every((x) => !!x && Object.keys(x).join() === 'v,s,t,key,at,h,code' && x.key.extractable === false && x.key.usages.join() === 'sign') &&
        !!deskD && !!otherD && noRawKey(deskD) && noRawKey(otherD));
    // the same link once more, now that it is held: already used - and that PC's code, though the first PC sits in "phone"
    const sameLap = await load(otherFrag);
    check('a pairing link equal to the second PC\'s server and topic: "already used", that PC\'s code, nothing to press, nothing sent',
        sameLap.cardKind() === 'same' && sameLap.$('pair').hidden && !!otherD && sameLap.$('cardBig').textContent === codeOf(otherD).slice(0, 3) + ' ' + codeOf(otherD).slice(3) &&
        sameLap.$('kicker').textContent === 'chatq on LAPTOP' && sameLap.posts.length === 0);

    // --- an alert says which PC sent it ------------------------------------------
    const desk = { d: deskD, topic: 'chatq-newtopicnewtopicnewtopi' }, lap = { d: otherD, topic: LAP };
    const sendFrom = async (hash, text, btnAct) => {
        const p = await load(hash);
        if (p.$('app').hidden) return p;
        if (text) type(p.$('text'), text);
        // an act other than the prompt is picked first: a tap on a row sends nothing, the tap on Send does
        if (btnAct) p.pick(btnAct);
        p.$('send').fire('click');
        await waitFor(() => p.posts.length === 1 && p.$('status').getAttribute('data-kind') === 'ok');
        return p;
    };
    const sealedBy = (p, who, aid) => (p.posts[0] ? openMessage(p.posts[0].o.body, alertKeyOf(who.d, aid)) : null);
    if (deskD && otherD) {
        const toDesk = await sendFrom(frag({ a: 'pickdeskaa', i: pickOf(deskD, 'pickdeskaa') }), 'to the desktop');
        const toLap = await sendFrom(frag({ a: 'picklapaaa', i: pickOf(otherD, 'picklapaaa') }), 'to the laptop');
        const od = sealedBy(toDesk, desk, 'pickdeskaa'), ol = sealedBy(toLap, lap, 'picklapaaa');
        check('i= naming the first PC: sealed with its key, posted to its topic - and the form says which PC',
            !!od && od.json.text === 'to the desktop' && toDesk.posts[0].url === SERVER + '/' + desk.topic && sealedBy(toDesk, lap, 'pickdeskaa') === null &&
            toDesk.$('meta').textContent === 'chatq on DESKTOP-7 \u00b7 claude' && /^To chatq on DESKTOP-7\./.test(toDesk.$('fine').textContent));
        check('i= naming the second PC: sealed with its key, posted to its topic',
            !!ol && ol.json.text === 'to the laptop' && toLap.posts[0].url === SERVER + '/' + LAP && sealedBy(toLap, desk, 'picklapaaa') === null &&
            toLap.$('meta').textContent === 'chatq on LAPTOP \u00b7 claude' && /^To chatq on LAPTOP\./.test(toLap.$('fine').textContent));
        const unknown = await load(frag({ a: 'pickunknow', i: 'zzzzzzzz' }));
        check('i= that no pairing here matches: "not paired with the PC that sent this", what to run on the PC, no form - and nothing sent with another PC\'s key',
            unknown.cardKind() === 'otherpc' && unknown.$('app').hidden && unknown.$('cardHead').textContent === 'This phone is not paired with the PC that sent this' &&
            unknown.$('cardCode').textContent === 'chatnotify -Pair' && unknown.$('pair').hidden && unknown.posts.length === 0 && unknown.$('kicker').textContent === '#12 Fix the build - needs input');
        const chooseAlert = await load(frag({ a: 'pickoldrec' }));
        check('no i= and two pairings, an alert about a chat: the chooser, one row per PC with its host, when and code - newest first, nothing sent',
            chooseAlert.cardKind() === 'choose' && chooseAlert.$('cardHead').textContent === 'Which PC?' && chooseAlert.$('app').hidden && chooseAlert.posts.length === 0 &&
            chooseAlert.$('cardList').kids.length === 2 && !chooseAlert.$('cardList').hidden && chooseAlert.$('kicker').textContent === '#12 Fix the build - needs input' &&
            chooseAlert.$('cardList').kids.map((r) => r.kids[0].kids[0]._text).join() === 'chatq on LAPTOP,chatq on DESKTOP-7' &&
            chooseAlert.$('cardList').kids[0].kids[0].kids[1]._text.endsWith(codeOf(otherD).slice(0, 3) + ' ' + codeOf(otherD).slice(3)) &&
            chooseAlert.$('cardList').kids.every((r) => r.kids[1]._text === 'Forget'),
            chooseAlert.$('cardList').kids.map((r) => r.kids[0].kids.map((k) => k._text).join('/')).join(' | '));
        // choosing: the choice goes into the kept alert as i=, so a reload goes straight to that PC
        chooseAlert.$('cardList').kids[0].kids[0].fire('click');
        await waitFor(() => !chooseAlert.$('app').hidden);
        const chosenTag = pickOf(otherD, 'pickoldrec');
        check('choosing a PC: the alert opens for it, and the tab keeps it with the alert as i=',
            chooseAlert.cardKind() === null && /^v=2&a=pickoldrec&i=/.test(store.get('chatq-reply') || '') && store.get('chatq-reply').indexOf('&i=' + chosenTag + '&') > 0 &&
            /^To chatq on LAPTOP\./.test(chooseAlert.$('fine').textContent), store.get('chatq-reply'));
        const again = await load('');
        check('a reload goes straight to the same PC: no chooser', again.cardKind() === null && !again.$('app').hidden && /^To chatq on LAPTOP\./.test(again.$('fine').textContent));
        type(again.$('text'), 'after the choice');
        again.$('send').fire('click');
        await waitFor(() => again.posts.length === 1 && again.$('status').getAttribute('data-kind') === 'ok');
        const ac = sealedBy(again, lap, 'pickoldrec');
        check('and its reply is sealed with that PC\'s key, to that PC\'s topic', !!ac && ac.json.text === 'after the choice' && again.posts[0].url === SERVER + '/' + LAP);
        // an alert with no tag: a permission card sealed for one PC opens under that PC's key alone
        const permCard = { v: 1, t: 'Bash', w: 'git push', d: 'Push', f: 'parser', c: 'Parser', n: 12, h: 'hhhhhhhhhhhhhhhhhhhhhh', u: clock + 12 * 60000 };
        const permFor = (who, aid) => frag({ a: aid, e: 'permission', j: 'running', r: sealCard(who ? who.d : nodeCrypto.randomBytes(32), aid, permCard) });
        store.clear();
        const pOne = await load(permFor(lap, 'permitllll'));
        check('no i=, two pairings, a permission card that opens under one PC\'s key: that PC, no chooser - the call shown, the PC named',
            pOne.cardKind() === null && !pOne.$('permit').hidden && pOne.$('title').textContent === 'Allow this once?' && pOne.$('permitWhat').textContent === 'git push' &&
            /^chatq on LAPTOP \u00b7 /.test(pOne.$('meta').textContent) && /^To chatq on LAPTOP\./.test(pOne.$('fine').textContent));
        check('and nothing is picked there: Allow once and Deny are rows, neither ticked, Send off - nothing was sent, not even by the page itself',
            pOne.rows().join() === 'Allow once,Deny' && pOne.ticked() === '' && pOne.$('send').disabled && pOne.posts.length === 0 && pOne.reads.length === 0 && onlyLooks(pOne));
        // a note, so Deny goes at once: an empty box asks for a second tap
        type(pOne.$('text'), 'not now');
        pOne.pick('refuse');
        pOne.$('send').fire('click');
        await waitFor(() => pOne.posts.length === 1 && pOne.$('status').getAttribute('data-kind') === 'ok');
        const pd = sealedBy(pOne, lap, 'permitllll');
        check('and Deny goes to that PC: its key, its topic', !!pd && pd.json.act === 'refuse' && pOne.posts[0].url === SERVER + '/' + LAP && sealedBy(pOne, desk, 'permitllll') === null);
        store.clear();
        const pNone = await load(permFor(null, 'permitmmmm'));
        check('no i=, two pairings, a card no key opens: the chooser, nothing sent', pNone.cardKind() === 'choose' && pNone.posts.length === 0 && pNone.$('app').hidden);
        // a link made up to send elsewhere: still only a stored PC's topic, and the tab keeps i= but never k, s or t
        store.clear();
        const smug = await sendFrom(frag({ a: 'smuggleaaa', i: pickOf(deskD, 'smuggleaaa'), k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' }), 'x');
        check('a link with k, s and t of someone else\'s and a real i=: posted only to that stored PC\'s topic; the tab keeps i= and never k, s or t',
            smug.posts.length === 1 && smug.posts[0].url === SERVER + '/' + desk.topic && !!sealedBy(smug, desk, 'smuggleaaa') &&
            /&i=/.test(store.get('chatq-reply') || '') && !/evil|[?&#]k=|&s=|&t=/.test(store.get('chatq-reply') || ''), store.get('chatq-reply'));
        store.clear();
        const smug2 = await load(frag({ a: 'smuggleaab', k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' }));
        check('the same without i=: the chooser, and nothing posted anywhere', smug2.cardKind() === 'choose' && smug2.posts.length === 0 && smug2.$('cardList').kids.length === 2);
        store.clear();
    }

    // --- the same PC pairs again: only its own record is replaced ----------------------
    const REP = 'chatq-replacedtopicreplacedtop';
    const repl = await load(pairFrag({ t: REP, a: 'replacepai', h: 'LAPTOP' }));
    const rw = repl.$('cardWarn').textContent;
    check('the same host\'s new pairing link: the replace card - names only that PC, and a second tap',
        repl.cardKind() === 'replace' && /^Only continue if you just pressed Pair phone on your PC\./.test(rw) && /the pairing with chatq on LAPTOP ends here/.test(rw) &&
        rw.indexOf('DESKTOP-7') < 0 && rw.indexOf('only one pairing') < 0 && repl.$('pair').textContent === 'Replace pairing' &&
        repl.$('cardHead').textContent === 'Pair this phone with chatq on LAPTOP', rw);
    repl.$('pair').fire('click');
    check('Replace pairing: the first tap only asks', repl.posts.length === 0 && repl.$('pair').textContent === 'Tap again to replace' &&
        repl.$('pair').getAttribute('data-armed') === '1' && !repl.$('pair').disabled);
    clock += 120;
    repl.$('pair').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('Replace pairing: a second tap 120 ms later does nothing, still asking', repl.posts.length === 0 && repl.$('pair').getAttribute('data-armed') === '1');
    clock += 500;
    repl.$('pair').fire('click');
    await waitFor(() => repl.posts.length === 1 && repl.cardKind() === 'paired');
    const repOpen = repl.posts[0] ? openPair(repl.posts[0].o.body) : null;
    const repD = learn(repOpen ? unb64(repOpen.json.d) : null);
    const lapNew = kept('phone:' + LAP);
    check('a second tap past 500 ms replaces that PC\'s record in its own slot - the new topic, a new D - and the other PC\'s record is the very one it was',
        !!repD && repl.posts[0].url === SERVER + '/' + REP && !!otherD && !repD.equals(otherD) && !!lapNew && slots().join() === 'phone,phone:' + LAP && kept() === deskRec &&
        lapNew.t === REP && lapNew.h === 'LAPTOP' && lapNew.code === codeOf(repD) && lapNew.key.extractable === false && noRawKey(repD) && noRawKey(deskD) && !local.has('chatq-phone'), slots().join());
    if (deskD && repD) {
        // the replaced PC's old alerts no longer match anything held: their tag names a key that is gone
        const stale = await load(frag({ a: 'staleoldaa', i: pickOf(otherD, 'staleoldaa') }));
        const fresh = await sendFrom(frag({ a: 'freshnewaa', i: pickOf(repD, 'freshnewaa') }), 'to the new pairing');
        check('after the re-pair: an old alert of that PC (its tag) gets the other-PC card; a new one reaches it on the new topic',
            stale.cardKind() === 'otherpc' && stale.posts.length === 0 && fresh.posts.length === 1 && fresh.posts[0].url === SERVER + '/' + REP &&
            !!sealedBy(fresh, { d: repD }, 'freshnewaa'));
        const lapBoard = { d: repD, topic: REP };

        // --- the bare page with two PCs: the chooser, the board of one, Other PC, Forget --------
        store.clear();
        const bare = await load('');
        check('the bare page with two PCs: the chooser, no board, nothing asked',
            bare.cardKind() === 'choose' && !bare.board() && bare.posts.length === 0 && bare.$('kicker').hidden && bare.$('cardList').kids.length === 2 &&
            !/does not say which PC/.test(bare.$('cardBody').textContent) && bare.$('bOther').hidden);
        const rowOf = (p, host) => p.$('cardList').kids.find((r) => r.kids[0].kids[0]._text === 'chatq on ' + host);
        rowOf(bare, 'LAPTOP').kids[0].fire('click');
        await waitFor(() => bare.board() && bare.posts.length === 1);
        const bo = bare.openCompose(0, repD);
        check('a tap on a PC: its board, asked with its key on its topic; Other PC offered',
            bare.board() && bare.$('bHost').textContent === 'LAPTOP' && !!bo && bo.json.act === 'board' && bare.posts[0].url === SERVER + '/' + lapBoard.topic &&
            bare.openCompose(0, deskD) === null && !bare.$('bOther').hidden && bare.$('bBack').hidden, bare.$('bHost').textContent);
        bare.$('bOther').fire('click');
        await waitFor(() => bare.cardKind() === 'choose');
        check('Other PC: back to the chooser, the board gone, nothing more asked', bare.cardKind() === 'choose' && !bare.board() && bare.posts.length === 1 && bare.$('cardList').kids.length === 2);
        rowOf(bare, 'DESKTOP-7').kids[0].fire('click');
        await waitFor(() => bare.board() && bare.posts.length === 2);
        const bo2 = bare.openCompose(1, deskD);
        check('the other PC: asked with its own key on its own topic - never with the first one\'s',
            bare.$('bHost').textContent === 'DESKTOP-7' && !!bo2 && bo2.json.act === 'board' && bare.posts[1].url === SERVER + '/' + desk.topic && bare.openCompose(1, repD) === null);
        const bare2 = await load('');
        check('the choice was for one load: the next bare page asks which PC again', bare2.cardKind() === 'choose' && !bare2.board() && bare2.posts.length === 0);
        // the board opened from an alert is that alert's PC, and goes back to the alert, not to a chooser
        const viaAlert = await load(frag({ a: 'viaalertaa', i: pickOf(repD, 'viaalertaa') }));
        viaAlert.$('toBoard').fire('click');
        await waitFor(() => viaAlert.board() && viaAlert.posts.length === 1);
        check('the board from an alert: that alert\'s PC, The alert back - and no Other PC',
            !!viaAlert.openCompose(0, repD) && viaAlert.posts[0].url === SERVER + '/' + REP && !viaAlert.$('bBack').hidden && viaAlert.$('bOther').hidden);
        // Forget: two taps, one record (the tab's kept alert from the check above cleared, as a fresh tab has none)
        store.clear();
        const gone = rowOf(bare2, 'LAPTOP').kids[1];
        gone.fire('click');
        await new Promise((r) => realSetTimeout(r, 20));
        check('Forget: the first tap only asks, and nothing is deleted', gone._text === 'Tap again to forget' && gone.getAttribute('data-armed') === '1' && slots().length === 2);
        clock += 120;
        gone.fire('click');
        await new Promise((r) => realSetTimeout(r, 20));
        check('Forget: a second tap 120 ms later does nothing', slots().length === 2 && bare2.cardKind() === 'choose');
        clock += 500;
        gone.fire('click');
        await waitFor(() => slots().length === 1 && bare2.board());
        check('Forget: a second deliberate tap deletes that PC alone - the other\'s record is the very one it was - and one PC left is the board, asked with its key',
            slots().join() === 'phone' && kept() === deskRec && bare2.board() && bare2.$('bHost').textContent === 'DESKTOP-7' && bare2.$('bOther').hidden, [slots().join(), kept() === deskRec, bare2.board(), bare2.$('bHost').textContent, bare2.$('bOther').hidden].join(' / '));
        // Forget in the chooser of an alert that did not say which PC sent it: the one PC left is not assumed to be it
        dbs.get('chatq').stores.get('phone').set('phone:' + LAP, lapNew);
        store.clear();
        const fal = await load(frag({ a: 'forgetalrt' }));
        const fgBtn = fal.$('cardList').kids.find((r) => r.kids[0].kids[0]._text === 'chatq on LAPTOP').kids[1];
        fgBtn.fire('click');
        clock += 600;
        fgBtn.fire('click');
        await waitFor(() => slots().length === 1 && fal.$('cardList').kids.length === 1);
        check('Forget in an alert\'s chooser: the PC left is a row to choose, not the PC that answers - the form not shown, nothing sent',
            fal.cardKind() === 'choose' && fal.$('app').hidden && fal.posts.length === 0 && slots().join() === 'phone' &&
            fal.$('cardList').kids[0].kids[0].kids[0]._text === 'chatq on DESKTOP-7', fal.cardKind() + ' / ' + slots().join());
        fal.$('cardList').kids[0].kids[0].fire('click');
        await waitFor(() => !fal.$('app').hidden);
        check('and choosing it opens the alert for that PC', fal.cardKind() === null && /^To chatq on DESKTOP-7\./.test(fal.$('fine').textContent));
        store.clear();
    }

    // --- no IndexedDB: the v2 way, said -----------------------------------------
    dbs.clear();
    local.clear();
    for (const [what, opt] of [['no IndexedDB at all', { noIdb: true }], ['an IndexedDB that throws on open', { idb: { throwOpen: true } }],
        ['one that refuses to open', { idb: { refuseOpen: true } }], ['one that will not take the write', { idb: { failPut: true } }]]) {
        dbs.clear();
        local.clear();
        const fb = await load(pf, opt);
        fb.$('pair').fire('click');
        await waitFor(() => fb.posts.length === 1 && fb.cardKind() === 'paired');
        const fo = fb.posts[0] ? openPair(fb.posts[0].o.body) : null;
        const fd = learn(fo ? unb64(fo.json.d) : null);
        const v2 = P.parsePhone(local.get('chatq-phone'));
        check(what + ': paired, the key in localStorage as v2 did, and the page says it is readable',
            !!fd && !!v2 && Buffer.from(v2.d).equals(fd) && kept() === undefined && fb.$('cardWarn').textContent === P.READABLE &&
            /keeps the key readable to this site's pages/.test(fb.$('cardWarn').textContent) &&
            fb.$('cardBig').textContent === codeOf(fd).slice(0, 3) + ' ' + codeOf(fd).slice(3), fb.$('cardWarn').textContent);
        // one readable key is all there is: another PC's link replaces it, and the card says so
        const second = await load(pairFrag({ t: 'chatq-secondtopicsecondtopicsec', a: 'secondpair', h: 'LAPTOP' }), opt);
        check(what + ': a second PC\'s pairing link is the replace card - "This browser keeps only one pairing." - never the add card',
            second.cardKind() === 'replace' && /the pairing with chatq on DESKTOP-7 ends here: its alerts stop working on this phone\. This browser keeps only one pairing\.$/.test(second.$('cardWarn').textContent) &&
            second.$('pair').textContent === 'Replace pairing', second.cardKind() + ' / ' + second.$('cardWarn').textContent);
        if (what === 'no IndexedDB at all' && fd) {
            const fr = await load(frag({ e: 'done', a: 'fallbackaa' }), opt);
            type(fr.$('text'), 'from the fallback');
            fr.$('send').fire('click');
            await waitFor(() => fr.posts.length === 1 && fr.$('status').getAttribute('data-kind') === 'ok');
            const fro = fr.posts[0] ? openMessage(fr.posts[0].o.body, alertKeyOf(fd, 'fallbackaa')) : null;
            check('no IndexedDB: a reply sealed with the key from localStorage, and the record left where it is',
                !!fro && fro.json.text === 'from the fallback' && local.has('chatq-phone'));
            store.clear();
            const fh = await load('', opt);
            check('no IndexedDB: the board says the key is readable', fh.board() && fh.$('bNote').textContent.indexOf(P.READABLE) >= 0);
        }
    }
    dbs.clear();
    local.clear();
    const refused = await load(pf, { refuseLocal: true, noIdb: true });
    refused.$('pair').fire('click');
    await waitFor(() => refused.cardKind() === 'storage');
    check('a browser that will keep the key nowhere: said so before anything is sent', refused.cardKind() === 'storage' && refused.posts.length === 0);

    // --- a v2 phone: moved into IndexedDB, beside any other PC --------------------------------------
    dbs.clear();
    local.clear();
    local.set('chatq-phone', phoneRec(D));
    const stay = await load('', { noIdb: true });
    await waitFor(() => stay.posts.length === 1);
    const so = stay.openCompose(0, D);
    check('a v2 record where there is no IndexedDB: used where it is - the board asks with it - and said to be readable',
        stay.board() && local.has('chatq-phone') && stay.$('bNote').textContent.indexOf(P.READABLE) >= 0 && !!so && so.json.act === 'board');
    const failMove = await load('', { idb: { failPut: true } });
    check('a v2 record IndexedDB will not take: kept in localStorage, still used', failMove.board() && local.has('chatq-phone') && kept() === undefined);
    // a v2 record meets the pairings IndexedDB holds by the rule a pairing link follows
    // (P.pairingFor): never pasted over another PC's record
    const idbRec = (host, topic, key) => ({ v: 3, s: SERVER, t: topic, key, at: 1, h: host, code: '000000' });
    const lockedKey = () => webcrypto.subtle.importKey('raw', nodeCrypto.randomBytes(32), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
    const putDb = (entries) => dbs.set('chatq', { version: 1, stores: new Map([['phone', new Map(entries)]]) });
    // 1. another PC's record in "phone": the v2 record is a PC of its own, in a slot of its own
    const oldRec = idbRec('OLD', 'chatq-olderolderolderolderolde', await lockedKey());
    putDb([['phone', oldRec]]);
    store.clear();
    const merged = frag({ i: pickOf(D, 'abcdefgh23'), k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' });
    pg = await load(merged);
    const mig = kept('phone:' + TOPIC);
    check('a v2 record, another PC already in "phone": moved into a slot of its own as a key that will not export, that PC\'s record the very one it was, the v2 copy removed',
        !local.has('chatq-phone') && slots().join() === 'phone,phone:' + TOPIC && kept() === oldRec && !!mig && Object.keys(mig).join() === 'v,s,t,key,at,h,code' && mig.t === TOPIC &&
        mig.h === 'DESKTOP-7' && mig.at === 1789990000000 && mig.key.extractable === false && mig.code === codeOf(D) && noRawKey(D), slots().join());
    if (mig) {
        const aid = randomAid();
        check('the moved key gives the k the raw D gave',
            Buffer.from(new Uint8Array(await webcrypto.subtle.sign('HMAC', mig.key, Buffer.from('chatq-alert:' + aid)))).equals(alertKeyOf(D, aid)));
    }
    check('and the alert (its i= is the moved PC\'s) opens for it: the form, the reply to that PC\'s topic only - the smuggled k, s and t unread',
        !pg.$('app').hidden && pg.$('card').hidden && /&i=/.test(store.get('chatq-reply') || '') && !/evil|&s=|&t=/.test(store.get('chatq-reply') || '') && pg.posts.length === 0);
    // 2. the same host, an older record in "phone": replaced where it is
    local.set('chatq-phone', phoneRec(D));
    putDb([['phone', idbRec('DESKTOP-7', 'chatq-olderolderolderolderolde', await lockedKey())]]);
    store.clear();
    await load('');
    const inPlace = kept();
    check('a v2 record, the same host\'s older record in IndexedDB: replaces it in place - one record, the v2 one, the v2 copy removed',
        !local.has('chatq-phone') && slots().join() === 'phone' && !!inPlace && inPlace.t === TOPIC && inPlace.code === codeOf(D) && inPlace.key.extractable === false && noRawKey(D), slots().join());
    // 3. the very pairing already there: the v2 copy is dropped, the record stays
    local.set('chatq-phone', phoneRec(D));
    const sameRec = idbRec('DESKTOP-7', TOPIC, await lockedKey());
    putDb([['phone', sameRec]]);
    await load('');
    check('a v2 record of a pairing IndexedDB already holds (server and topic): the v2 copy dropped, the record untouched', !local.has('chatq-phone') && kept() === sameRec && slots().join() === 'phone');
    // 4. IndexedDB will not take it: it stays, as the one readable key, and a pairing of another host replaces it
    local.set('chatq-phone', phoneRec(D));
    const idbOpt = { failPut: true };
    putDb([['phone', oldRec]]);
    const lateFrag = pairFrag({ t: 'chatq-latertopiclatertopiclat', a: 'laterpairp', h: 'LAPTOP' });
    const late2 = await load(lateFrag, { idb: idbOpt });
    check('a v2 record IndexedDB will not take, another PC beside it: kept in localStorage - and one readable key is all there is, so a link of another host is offered as a replace, and says so',
        local.has('chatq-phone') && late2.cardKind() === 'replace' && /the pairing with chatq on DESKTOP-7 ends here/.test(late2.$('cardWarn').textContent) &&
        / This browser keeps only one pairing\.$/.test(late2.$('cardWarn').textContent) && kept() === oldRec);
    idbOpt.failPut = false;
    late2.$('pair').fire('click');
    clock += 600;
    late2.$('pair').fire('click');
    await waitFor(() => late2.posts.length === 1 && late2.cardKind() === 'paired');
    check('and once that goes through: a slot of its own in IndexedDB, the v2 copy it replaced gone, the other PC\'s record the very one it was',
        late2.cardKind() === 'paired' && !local.has('chatq-phone') && slots().length === 2 && kept() === oldRec && !!kept('phone:chatq-latertopiclatertopiclat'), slots().join());
    // 5. the v2 record is the PC being paired again: the new record replaces it, and its v2 copy goes
    local.set('chatq-phone', phoneRec(D));
    idbOpt.failPut = true;
    putDb([['phone', oldRec]]);
    const reFrag = pairFrag({ t: 'chatq-retopicretopicretopicretop', a: 'repairpair', h: 'DESKTOP-7' });
    const re2 = await load(reFrag, { idb: idbOpt });
    idbOpt.failPut = false;
    check('a v2 record IndexedDB would not take, and this PC pairs again: the replace card', re2.cardKind() === 'replace' && /the pairing with chatq on DESKTOP-7 ends here/.test(re2.$('cardWarn').textContent));
    re2.$('pair').fire('click');
    clock += 600;
    re2.$('pair').fire('click');
    await waitFor(() => re2.posts.length === 1 && re2.cardKind() === 'paired');
    check('and once kept in IndexedDB the v2 copy goes - the record it replaced - and the other PC\'s record stays',
        !local.has('chatq-phone') && kept() === oldRec && slots().length === 2 && !!kept('phone:chatq-retopicretopicretopicretop'), slots().join());
    // 6. back to one PC, as the alert checks below expect
    local.set('chatq-phone', phoneRec(D));
    putDb([]);
    store.clear();
    const smuggle = frag({ k: b64url(nodeCrypto.randomBytes(32)), s: 'https://evil.example', t: 'evil-topic' });
    pg = await load(smuggle);
    const $ = pg.$;
    check('the form: shown, no card', !$('app').hidden && $('card').hidden);
    check('the alert kept for this tab - its own fields only, no k, s or t - and taken out of the bar',
        store.get('chatq-reply') === P.alertFragment(P.parseFragment(frag({})).f) && pg.loc.hash === '', store.get('chatq-reply'));
    check('"#12 Fix the build", the event, and the provider', $('title').textContent === '#12 Fix the build' &&
        $('ev').textContent === 'needs input' && $('ev').getAttribute('data-ev') === 'needs input' && $('meta').textContent === 'claude');
    check('the box has the focus, Send is off while it is empty',
        pg.doc.activeElement === $('text') && $('send').disabled && $('send').textContent === 'Send' && !$('compose').hidden);
    check('the choices: the message first and picked, with no bubble of its own and Send at its box; then a bubble each for Allow edits & continue, Continue, Skip in buttonsFor\'s order - a radiogroup "What to send" of radios, each with its act and label; Status is none',
        pg.rows().join('|') === 'Allow edits & continue|Continue|Skip' && pg.ticked() === 'prompt' && !$('more').hidden &&
        $('more').getAttribute('role') === 'radiogroup' && $('more').getAttribute('aria-label') === 'What to send' &&
        pg.more().every((b) => b.getAttribute('role') === 'radio' && b.type === 'button' && ['true', 'false'].includes(b.getAttribute('aria-checked'))) &&
        pg.more().map((b) => b.getAttribute('data-act')).join() === 'allow,retry,skip' && pg.more().every((b) => b.getAttribute('aria-checked') === 'false') &&
        pg.more().map((b) => b.getAttribute('data-label')).join('|') === 'Allow edits & continue|Continue|Skip' && !pg.btn('status') &&
        pg.place() === 'box' && $('send').getAttribute('data-act') === 'prompt', pg.rows().join('|') + ' / ' + pg.place());
    check('Status is a link of its own, in one row with Other chats: shown, saying Status, on',
        !$('stat').hidden && $('stat').textContent === 'Status' && !$('stat').disabled && !$('toBoard').hidden &&
        /<div class="alinks">\s*<button id="toBoard" class="linkish" type="button">[^<]*<\/button>\s*<button id="stat" class="linkish" type="button"[^>]*>Status<\/button>\s*<\/div>/.test(html));
    // the page's one send without a tap: an alert about a chat that came
    // without its whole answer asks the PC for it, act read, once
    const rd = pg.reads[0] ? openMessage(pg.reads[0].o.body, alertKeyOf(D, 'abcdefgh23')) : null;
    check('an alert about a chat, no f=1: the page asked the PC for the whole answer by itself - one sealed act read, empty, with this alert\'s key and aid, to the paired topic - and nothing else is out',
        pg.reads.length === 1 && !!rd && rd.json.act === 'read' && rd.json.text === '' && rd.aid === 'abcdefgh23' && pg.reads[0].url === SERVER + '/' + TOPIC &&
        JSON.stringify(pg.reads[0].o.headers) === '{"Content-Type":"text/plain"}' && pg.posts.length === 0 && $('answer').getAttribute('data-state') === 'asked', pg.reads.length + ' ' + (rd && rd.text));
    type($('text'), '  yes ' + HANGUL + '\n');
    check('typing turns Send on and counts the bytes', !$('send').disabled && $('count').textContent === P.counter('yes ' + HANGUL).label &&
        $('count').getAttribute('data-state') === 'ok');
    $('send').fire('click');
    check('Send: busy at once, every button off - the choices, Status too', $('send').disabled && $('send').textContent === 'Sending\u2026' && pg.more().every((b) => b.disabled) && $('stat').disabled);
    check('on Send, the turning arrow in place of the word, which it still says', marksOn($('send')) === 'again turn||true|Sending\u2026|Sending\u2026', marksOn($('send')));
    pg.pick('skip');
    check('and a tap on a row while busy picks nothing', pg.ticked() === 'prompt');
    await waitFor(() => pg.posts.length === 1 && $('status').getAttribute('data-kind') === 'ok');
    const q1 = pg.posts[0] || { o: {} };
    const o1 = pg.open(0);
    check('Send: one POST to the PAIRED server/topic - not the link\'s - text/plain alone, no cookie, no referrer',
        pg.posts.length === 1 && q1.url === SERVER + '/' + TOPIC && q1.o.method === 'POST' &&
        JSON.stringify(q1.o.headers) === '{"Content-Type":"text/plain"}' && q1.o.credentials === 'omit' && q1.o.referrerPolicy === 'no-referrer',
        JSON.stringify(q1.url));
    check('Send: the watcher opens it with the key derived from the phone\'s - the text trimmed, the alert\'s aid',
        !!o1 && o1.json.act === 'prompt' && o1.json.text === 'yes ' + HANGUL && o1.aid === 'abcdefgh23', o1 && o1.text);
    check('sent: said so, the text kept but greyed, and Send still says Send but is off - the same words cannot go twice', $('statusText').textContent === P.sentText({ act: 'prompt' }) &&
        $('text').cls.has('sent') && $('send').textContent === 'Send' && $('send').disabled && $('log').kids.length === 1 &&
        pg.ticked() === 'prompt' && !$('stat').disabled && $('stat').textContent === 'Status');
    check('sent: a check and "the PC answers with a push", the whole sentence read out and in the tooltip',
        marksOn($('statusText')) === 'done|the PC answers with a push|true|' + P.sentText({ act: 'prompt' }) + '|' + P.sentText({ act: 'prompt' }), marksOn($('statusText')));
    check('and the draft for this alert cleared', !store.has('chatq-draft:abcdefgh23'));
    $('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('a tap on the off Send asks nothing and sends nothing; no "Tap again" asking', pg.posts.length === 1 &&
        $('send').textContent === 'Send' && $('send').getAttribute('data-armed') === null);
    type($('text'), 'yes ' + HANGUL + ' and more');
    check('an edited text is no longer greyed, and Send is on again, saying Send', !$('text').cls.has('sent') && $('send').textContent === 'Send' && !$('send').disabled);
    type($('text'), 'yes ' + HANGUL);
    check('typed back to the words that went: off again', $('text').cls.has('sent') && $('send').disabled);
    type($('text'), 'a different message');
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 2 && $('status').getAttribute('data-kind') === 'ok');
    const o2 = pg.open(1);
    check('the edited text goes as a new message, a new nonce, and is off in its turn', !!o2 && o2.json.text === 'a different message' && o2.json.nonce !== o1.json.nonce && $('log').kids.length === 2 && $('send').disabled);
    type($('text'), 'something else');
    check('an edited text is no longer greyed, and the button says Send', !$('text').cls.has('sent') && $('send').textContent === 'Send' && !$('send').disabled);

    pg.answer = { ok: false, status: 503 };
    // Status is the link: one tap sends it, whatever is picked and typed
    $('stat').fire('click');
    check('Status: one tap on its link sends it - busy at once, the pick and the box left alone', $('stat').disabled && $('stat').textContent === 'Sending\u2026' &&
        pg.ticked() === 'prompt' && $('text').value === 'something else');
    await waitFor(() => pg.posts.length === 3 && $('status').getAttribute('data-kind') === 'bad');
    check('an error keeps its words in the box: no mark', marksOn($('statusText')) === '' && $('status').getAttribute('data-marks') === null && $('statusText').textContent === 'ntfy.sh answered 503.', marksOn($('statusText')));
    check('an error: said, and Try again offered; Status back on and saying Status, the pick where it was', $('statusText').textContent === 'ntfy.sh answered 503.' && !$('again').hidden &&
        !$('stat').disabled && $('stat').textContent === 'Status' && pg.ticked() === 'prompt' && $('send').textContent === 'Send' && !$('send').disabled);
    pg.answer = { ok: true, status: 200 };
    $('again').fire('click');
    await waitFor(() => pg.posts.length === 4 && $('status').getAttribute('data-kind') === 'ok');
    const o3 = pg.open(2);
    check('Try again posts the very same message, so the watcher\'s replay guard drops a copy that did get through',
        pg.posts.length === 4 && pg.posts[3].o.body === pg.posts[2].o.body && !!o3 && o3.json.act === 'status' && o3.json.text === '' &&
        $('statusText').textContent === 'Sent "Status". The PC answers with a push.' && $('again').hidden);
    // a POST that fails with no answer is probed once: a poll of the same topic
    // since now. The probe answered - the server is up and refused the send; it
    // did not - the old words. A timeout, an http error and a success probe nothing.
    const gets0 = pg.gets.length;
    pg.answer = { throw: new TypeError('Failed to fetch') };
    pg.pick('retry');
    check('Continue picked: a tap on its row sends nothing, Send says Continue, on', pg.posts.length === 4 && pg.ticked() === 'retry' && $('send').textContent === 'Continue' && !$('send').disabled &&
        pg.btn('retry').getAttribute('aria-checked') === 'true' && pg.place() === 'by retry' && !$('mrow').cls.has('lit'));
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 5 && $('status').getAttribute('data-kind') === 'bad');
    const pr = pg.gets.slice(gets0);
    check('POST network + probe ok: the server refused the send, said so, and needs pairing again through a relay',
        $('statusText').textContent === 'ntfy.sh refused the send - pair this PC again through a relay.');
    check('and the probe was one poll of the paired topic since now, reading nothing: no title, GET, no header',
        pr.length === 1 && /^[^?]*\/json\?poll=1&since=\d+$/.test(pr[0].url) && pr[0].url.startsWith(SERVER + '/' + TOPIC + '/json?') &&
        pr[0].o.method === 'GET' && !pr[0].o.headers, pr[0] && pr[0].url);
    check('a failed Continue stays picked, and Send now says Try again - the status box has no second one', pg.ticked() === 'retry' && $('send').textContent === 'Try again' && !$('send').disabled && $('again').hidden);
    pg.probe = { throw: new TypeError('Failed to fetch') };
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 6 && $('status').getAttribute('data-kind') === 'bad');
    check('POST network + probe network: the old words stay', $('statusText').textContent === 'Could not reach ntfy.sh - check the connection.' && pg.gets.length === gets0 + 2);
    check('pressing Try again after Continue failed re-posts the same message too', pg.posts[5].o.body === pg.posts[4].o.body);
    pg.probe = null;
    pg.answer = { throw: Object.assign(new Error('aborted'), { name: 'AbortError' }) };
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 7 && $('status').getAttribute('data-kind') === 'bad');
    check('POST timeout: no probe, the 15 s words', pg.gets.length === gets0 + 2 && $('statusText').textContent === 'No answer from ntfy.sh in 15 s.', $('statusText').textContent);
    pg.answer = { ok: true, status: 200 };
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 8 && $('status').getAttribute('data-kind') === 'ok');
    check('POST ok: no probe', pg.gets.length === gets0 + 2);
    pg.answer = { ok: false, status: 503 };
    pg.pick('retry');
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 9 && $('status').getAttribute('data-kind') === 'bad');
    check('POST http error: no probe', pg.gets.length === gets0 + 2 && $('statusText').textContent === 'ntfy.sh answered 503.', $('statusText').textContent);
    // a relay passes on ntfy.sh's 403 (blocked) or 429 (limit): the page names the host and says what to do
    const relayHost = P.hostOf('https://relay.example.workers.dev');
    const t403 = P.errorText({ status: 403 }, relayHost), t429 = P.errorText({ status: 429 }, relayHost);
    check('http 403 from a relay: names the host, says it refused, not "answered 403"', t403.startsWith('relay.example.workers.dev refused') && /another relay/.test(t403) && !/answered/.test(t403), t403);
    check('http 429 from a relay: names ntfy.sh as the one limiting, and the relay, after 3 tries', t429 === 'ntfy.sh is rate limiting your relay (relay.example.workers.dev) - tried 3 times; try again in a few minutes.', t429);
    check('http 429 straight from ntfy.sh: ntfy.sh alone', P.errorText({ status: 429 }, 'ntfy.sh') === 'ntfy.sh is rate limiting - tried 3 times; try again in a few minutes.');
    pg.answer = { throw: new TypeError('Failed to fetch') };

    // Send after a failed send: the same sealed message
    pg.pick('prompt');
    type($('text'), 'ship it');
    $('send').fire('click');
    await waitFor(() => pg.posts.length === 10 && $('status').getAttribute('data-kind') === 'bad');
    check('a failed prompt: Send turns into Try again while the text is unchanged - the one Try again, none in the status box', $('send').textContent === 'Try again' && !$('send').disabled && $('again').hidden);
    check('the disc a still arrow, and the line under the box says to tap it', pg.$('why').textContent === 'Tap the arrow to try again' && !pg.$('why').hidden && pg.$('why').getAttribute('data-kind') === null &&
        pg.$('send').kids[1].kids[0].className === 'ic ic-again' && pg.place() === 'box' && pg.$('mrow').cls.has('lit'), pg.$('why').textContent);
    const draft = JSON.parse(store.get('chatq-draft:abcdefgh23') || 'null');
    check('the draft keeps the text and the sealed message, not known to have arrived', !!draft && draft.text === 'ship it' &&
        draft.sealed && draft.sealed.message === pg.posts[9].o.body);
    // the tab reloads: the box comes back, and so does Try again
    const re = await load('');
    check('a reload: the text back in the box, Send says Try again (the status box has none), and why', re.$('text').value === 'ship it' && re.$('send').textContent === 'Try again' &&
        re.$('again').hidden &&/very same message/.test(re.$('statusText').textContent));
    re.$('send').fire('click');
    await waitFor(() => re.posts.length === 1 && re.$('status').getAttribute('data-kind') === 'ok');
    check('Send after a failure re-posts the same sealed message - no new nonce to get past the replay guard',
        re.posts.length === 1 && re.posts[0].o.body === pg.posts[9].o.body && !store.has('chatq-draft:abcdefgh23'));
    re.answer = { ok: false, status: 500 };
    type(re.$('text'), 'ship it now');
    re.$('send').fire('click');
    await waitFor(() => re.posts.length === 2 && re.$('status').getAttribute('data-kind') === 'bad');
    type(re.$('text'), 'ship it, now');
    check('editing the text drops the failed message: Send, Try again hidden', re.$('send').textContent === 'Send' && re.$('again').hidden);
    re.answer = { ok: true, status: 200 };
    re.$('send').fire('click');
    await waitFor(() => re.posts.length === 3 && re.$('status').getAttribute('data-kind') === 'ok');
    const ro = re.open(2);
    check('and the new text goes as a new message', !!ro && ro.json.text === 'ship it, now' && re.posts[2].o.body !== re.posts[1].o.body);

    // ntfy.sh's 429: the page waits a minute and sends the very same message
    // again, 3 sends in all, and counts each one for the PC
    local.delete('chatq-limited');
    const lm = await load(frag({ a: 'limitaaaaa', c: 'L' }));
    lm.answer = { ok: false, status: 429 };
    type(lm.$('text'), 'go on');
    lm.$('send').fire('click');
    await waitFor(() => lm.posts.length === 1 && /sending again/.test(lm.$('statusText').textContent));
    check('a 429: the page says ntfy.sh is limiting and that it sends again, counted once',
        lm.$('statusText').textContent === 'ntfy.sh is rate limiting - sending again in 60 s (2 of 3)…' && lm.$('status').getAttribute('data-kind') === 'wait' &&
        local.get('chatq-limited') === '1', lm.$('statusText').textContent);
    lm.answer = { ok: true, status: 200 };
    await lm.run((ms) => ms === P.LIMIT_WAIT_MS);
    await waitFor(() => lm.posts.length === 2 && lm.$('status').getAttribute('data-kind') === 'ok');
    check('a minute on: the very same message again, and it went', lm.posts[1].o.body === lm.posts[0].o.body && lm.$('statusText').textContent === 'Sent. The PC queues it and answers with a push.');
    lm.answer = { ok: false, status: 429 };
    type(lm.$('text'), 'and again');
    lm.$('send').fire('click');
    await waitFor(() => lm.posts.length === 3);
    await lm.run((ms) => ms === P.LIMIT_WAIT_MS);
    await waitFor(() => lm.posts.length === 5 && lm.$('status').getAttribute('data-kind') === 'bad');
    check('3 sends refused: it stops, says so, offers Try again, 4 counted in all',
        lm.$('statusText').textContent === 'ntfy.sh is rate limiting - tried 3 times; try again in a few minutes.' && lm.$('send').textContent === 'Try again' &&
        local.get('chatq-limited') === '4' && lm.posts[4].o.body === lm.posts[2].o.body, lm.$('statusText').textContent);
    local.delete('chatq-limited');

    // drafts, one per alert
    store.clear();
    const da = await load(frag({ a: 'draftaaaaa', c: 'A' }));
    type(da.$('text'), 'for A');
    const dbp = await load(frag({ a: 'draftbbbbb', c: 'B' }));
    check('a draft is per alert: another alert\'s box starts empty', dbp.$('text').value === '');
    type(dbp.$('text'), 'for B');
    const da2 = await load(frag({ a: 'draftaaaaa', c: 'A' }));
    check('and coming back to the first brings its text back', da2.$('text').value === 'for A' && !da2.$('text').cls.has('sent'));
    check('no key and no topic anywhere in the tab\'s storage', [...store.values()].every((v) => v.indexOf(b64url(D)) < 0 && v.indexOf(TOPIC) < 0));

    // Skip: picked, then Send - and what went is not sent again by the next tap
    pg = await load(frag({}));
    pg.pick('skip');
    check('Skip picked: only that - nothing sent, no second-tap asking anywhere, Send says Skip and is on, Skip ticked and the prompt not',
        pg.posts.length === 0 && pg.reads.length === 1 && pg.ticked() === 'skip' && pg.$('send').textContent === 'Skip' && pg.$('send').getAttribute('data-armed') === null && !pg.$('send').disabled &&
        pg.$('send').getAttribute('data-act') === 'skip' && pg.btn('skip').textContent === 'Skip' && pg.btn('skip').getAttribute('data-armed') === null);
    await new Promise((r) => realSetTimeout(r, 20));
    check('and picking it sent nothing, even a while later', pg.posts.length === 0);
    pg.$('send').fire('click');
    pg.$('send').fire('click');
    await waitFor(() => pg.posts.length === 1 && pg.$('status').getAttribute('data-kind') === 'ok');
    await new Promise((r) => realSetTimeout(r, 20));
    const o4 = pg.open(0);
    check('Send: one tap sends Skip - and a second tap on it at once (a double tap, a bounce) sends nothing more', !!o4 && o4.json.act === 'skip' && o4.json.text === '' && pg.posts.length === 1 &&
        pg.$('statusText').textContent === 'Sent "Skip". The PC answers with a push.');
    check('after Skip went the pick is back at the default - My message, the box empty so Send is off - and Skip is not ticked',
        pg.ticked() === 'prompt' && pg.$('send').disabled && pg.$('send').textContent === 'Send' && pg.$('send').getAttribute('data-act') === 'prompt' && pg.btn('skip').getAttribute('aria-checked') === 'false');
    pg.$('send').fire('click');
    clock += 600;
    pg.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 30));
    check('a later tap on Send, even past the old half second, does not send Skip again', pg.posts.length === 1);
    // typing a message after it: Send is the prompt, not Skip
    type(pg.$('text'), 'and then this');
    pg.$('send').fire('click');
    await waitFor(() => pg.posts.length === 2 && pg.$('status').getAttribute('data-kind') === 'ok');
    check('and a message typed after it goes as a message', !!pg.open(1) && pg.open(1).json.act === 'prompt' && pg.open(1).json.text === 'and then this' && pg.posts.length === 2);
    // the words just sent: Send is off; another pick turns it on, and back on the prompt it is off again
    check('after a sent message, with its words still in the box, Send is off', pg.$('send').disabled && pg.$('send').textContent === 'Send');
    pg.pick('skip');
    check('another row picked: Send says Skip and is on, and the next tap sends it', pg.$('send').textContent === 'Skip' && !pg.$('send').disabled && pg.posts.length === 2 && pg.ticked() === 'skip');
    pg.pick('prompt');
    check('and back on the prompt, the words just sent are off again, not asked twice', pg.$('send').textContent === 'Send' && pg.$('send').disabled && pg.posts.length === 2);

    // Stop: the same, on a run that is going
    const stopPg = await load(frag({ e: 'started', j: 'running', a: 'stopaaaaaa' }));
    check('a started alert: My message and Stop as rows, Status as the link, the box says when it runs, the job state shown',
        stopPg.rows().join('|') === 'Stop' && stopPg.ticked() === 'prompt' && !stopPg.$('stat').hidden && /this run finishes/.test(stopPg.$('hint').textContent) &&
        stopPg.$('meta').textContent === 'claude \u00b7 job running' && stopPg.reads.length === 0);
    stopPg.pick('stop');
    stopPg.$('send').fire('click');
    stopPg.$('send').fire('click');
    await waitFor(() => stopPg.posts.length === 1 && stopPg.$('status').getAttribute('data-kind') === 'ok');
    stopPg.$('send').fire('click');
    clock += 600;
    stopPg.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 30));
    check('Stop: picked then Send sends it once; the taps after it send nothing - the pick is back on the prompt', stopPg.posts.length === 1 && !!stopPg.open(0) && stopPg.open(0).json.act === 'stop' &&
        stopPg.ticked() === 'prompt' && stopPg.$('send').disabled);

    // Send's place: at the box for the message, by an act's bubble once one is
    // picked, and back; the box lit only while the message is what goes
    const pl = await load(frag({ a: 'placeaaaaa', c: 'P' }));
    const lit = () => pl.$('mrow').cls.has('lit');
    const unticked = () => pl.more().every((b) => b.getAttribute('aria-checked') === 'false');
    check('the box empty: Send at it, off, the bubble at rest', pl.place() === 'box' && pl.$('send').disabled && !lit() && unticked());
    type(pl.$('text'), 'go on');
    check('typed: the box lit, Send on, its disc a plane and its word read out, not seen', lit() && !pl.$('send').disabled && pl.place() === 'box' &&
        pl.$('send').textContent === 'Send' && pl.$('send').kids[0].className === 'sr' && pl.$('send').kids[1].className === 'disc' &&
        pl.$('send').kids[1].getAttribute('aria-hidden') === 'true' && pl.$('send').kids[1].kids[0].className === 'ic ic-send');
    pl.pick('skip');
    await new Promise((r) => realSetTimeout(r, 20));
    check('a tap on an act\'s bubble moves Send beside it, the box at rest - and sends nothing', pl.place() === 'by skip' && !lit() && pl.posts.length === 0 &&
        pl.btn('skip').getAttribute('aria-checked') === 'true' && pl.more().filter((b) => b.getAttribute('aria-checked') === 'true').length === 1);
    pl.$('text').fire('focus');
    check('the box focused alone (a tab coming back does that) picks nothing', pl.place() === 'by skip');
    pl.$('text').fire('click');
    check('a tap in the box picks the message again: Send back at it, no bubble ticked', pl.place() === 'box' && pl.ticked() === 'prompt' && unticked() && lit() && pl.posts.length === 0);
    pl.pick('retry');
    type(pl.$('text'), 'go on then');
    check('and so does typing', pl.place() === 'box' && pl.ticked() === 'prompt' && unticked() && pl.$('send').textContent === 'Send');
    pl.answer = { hold: true };
    pl.$('send').fire('click');
    await waitFor(() => pl.posts.length === 1 && !!pl.release);
    check('while it goes: the box still lit, the disc the turning arrow and off', lit() && pl.$('send').disabled && marksOn(pl.$('send')) === 'again turn||true|Sending\u2026|Sending\u2026', marksOn(pl.$('send')));
    pl.answer = { ok: true, status: 200 };
    pl.release({ ok: true, status: 200 });
    await waitFor(() => pl.$('status').getAttribute('data-kind') === 'ok');
    check('sent: the box at rest, Send still at it after the redraw', !lit() && pl.place() === 'box' && pl.$('send').disabled);
    pl.pick('skip');
    pl.$('send').fire('click');
    await waitFor(() => pl.posts.length === 2 && pl.$('status').getAttribute('data-kind') === 'ok');
    check('an act sent from beside its bubble: the bubbles are drawn again and Send is still in the page, back at the box', pl.place() === 'box' && pl.more().length === 3);

    // one act alone, sent and failed: the bubble itself says Try again
    const lone = await load(frag({ e: 'test', n: '', c: '', p: '', j: '', x: '1', a: 'loneaaaaaa' }));
    const name = () => lone.$('send').kids.filter((k) => k.className === 'kl')[0];
    check('the only act: Send is its bubble, the name seen, one button with the disc', lone.place() === 'alone' && name().textContent === 'Send a test reply' && lone.$('send').kids[1].className === 'disc' && lone.more().length === 0);
    lone.answer = { hold: true };
    lone.$('send').fire('click');
    await waitFor(() => lone.posts.length === 1 && !!lone.release);
    check('while it goes its bubble keeps the name, the turning arrow for a disc', name().getAttribute('data-t') === 'Send a test reply' && lone.$('send').textContent === 'Sending\u2026' && !!marksOn(lone.$('send')));
    lone.release({ ok: false, status: 503 });
    await waitFor(() => lone.$('status').getAttribute('data-kind') === 'bad');
    check('failed: the bubble says Try again, a still arrow for a disc, and no line about tapping the arrow', name().textContent === 'Try again' && lone.$('send').kids[1].kids[0].className === 'ic ic-again' && lone.$('why').hidden);

    // a new link while a POST is out
    pg = await load(frag({ c: 'first' }));
    pg.answer = { hold: true };
    type(pg.$('text'), 'mid-flight');
    pg.$('send').fire('click');
    await waitFor(() => pg.posts.length === 1 && !!pg.release);
    pg.go(frag({ a: 'secondaaaa', c: 'second', e: 'done' }));
    await new Promise((r) => realSetTimeout(r, 20));
    check('a new link while a POST is out: the send is left alone - still busy, the same alert, the text still there',
        pg.$('send').disabled && pg.$('send').textContent === 'Sending\u2026' && pg.$('title').textContent === '#12 first' && pg.$('text').value === 'mid-flight');
    pg.release({ ok: true, status: 200 });
    await waitFor(() => pg.$('title').textContent === '#12 second');
    const o5 = pg.open(0);
    check('once it settles: it went as the first alert\'s, and then the new link opens',
        !!o5 && o5.aid === 'abcdefgh23' && o5.json.text === 'mid-flight' && pg.$('title').textContent === '#12 second' &&
        pg.$('ev').textContent === 'done' && pg.$('text').value === '' && !store.has('chatq-draft:abcdefgh23'));
    pg.go(frag({ a: 'thirdaaaaa', c: 'third' }));
    check('a new link with nothing out: opens at once', await waitFor(() => pg.$('title').textContent === '#12 third'));
    // two links close together: the later one wins, whichever read of the
    // phone's storage comes back first
    pg.go(frag({ a: 'fourthaaaa', c: 'fourth' }));
    pg.go(frag({ a: 'fifthaaaaa', c: 'fifth' }));
    await waitFor(() => pg.$('title').textContent === '#12 fifth');
    await new Promise((r) => realSetTimeout(r, 30));
    check('two new links at once: the later one shows', pg.$('title').textContent === '#12 fifth');

    // the other kinds of alert
    const cut = await load(frag({}).slice(0, 12));
    check('a link cut short: said so, nothing offered', cut.$('app').hidden && cut.cardKind() === 'bad' && cut.$('cardHead').textContent === 'This link is incomplete' && cut.$('pair').hidden);
    const v1 = await load('#v=1&s=https%3A%2F%2Fntfy.sh&t=chatq-x&a=abcdefgh23&k=' + b64url(nodeCrypto.randomBytes(32)) + '&e=done');
    check('a v1 link (a key in it): from before pairing, what to run, and out of the bar, never kept',
        v1.cardKind() === 'old' && v1.$('cardCode').textContent === 'chatnotify -Pair' && v1.loc.hash === '' && ![...store.values()].some((v) => /k=/.test(v)));
    const test = await load(frag({ e: 'test', n: '', c: '', p: '', j: '', x: '1' }));
    check('a test alert: no box, no rows, no Status link - one Send, saying Send a test reply, on - and nothing asked for by itself (it is about no chat)',
        test.$('compose').hidden && test.more().length === 0 && !test.$('more').hidden && test.place() === 'alone' && test.$('stat').hidden &&
        test.$('send').textContent === 'Send a test reply' && !test.$('send').disabled && test.$('title').textContent === 'chatq test' && test.reads.length === 0);
    test.$('send').fire('click');
    await waitFor(() => test.posts.length === 1 && test.$('status').getAttribute('data-kind') === 'ok');
    const o6 = test.open(0);
    check('and it sends a ping', !!o6 && o6.json.act === 'ping' && o6.json.text === '' && test.$('statusText').textContent === 'Test reply sent. The PC answers with a push.');
    const jl = await load(frag({ e: 'reply', n: '', c: '', p: '', j: '', x: '1' }));
    // Status is this alert's send act, so it is a choice like the test reply -
    // there is no link, and nothing is picked until one is
    check('an alert about no chat (x=1): no prompt box; Status and a test reply are the two choices, neither ticked, Send off, and no Status link (Status is a choice here)',
        jl.$('compose').hidden && jl.rows().join('|') === 'Status|Send a test reply' && jl.more().map((b) => b.getAttribute('data-act')).join() === 'status,ping' && jl.ticked() === '' &&
        jl.$('send').disabled && jl.$('send').textContent === 'Send' && jl.$('stat').hidden && !jl.$('about').hidden && jl.reads.length === 0, jl.rows().join('|'));
    jl.pick('status');
    check('Status picked: Send is on - and a tap on the row sent nothing', !jl.$('send').disabled && jl.ticked() === 'status' && jl.posts.length === 0);
    jl.$('send').fire('click');
    await waitFor(() => jl.posts.length === 1 && jl.$('status').getAttribute('data-kind') === 'ok');
    const o7 = jl.open(0);
    check('and Status sends a status, then nothing is picked again', !!o7 && o7.json.act === 'status' && jl.ticked() === '' && jl.$('send').disabled);
    const jb = await load(frag({ e: 'done', j: '', n: '', c: '', p: '', x: '1', a: 'nochatdone' }));
    check('done about no chat: Status is the lone Send - no rows, no link, the label Status, on',
        !jb.$('more').hidden && jb.place() === 'alone' && jb.more().length === 0 && jb.$('stat').hidden && jb.$('send').textContent === 'Status' && !jb.$('send').disabled && jb.$('send').getAttribute('data-act') === 'status');
    jb.$('send').fire('click');
    await waitFor(() => jb.posts.length === 1 && jb.$('status').getAttribute('data-kind') === 'ok');
    check('and it sends the status', !!jb.open(0) && jb.open(0).json.act === 'status' && jb.posts.length === 1);
    const started = await load(frag({ e: 'started', j: 'running' }));
    check('a started alert: Stop and Status, the box says when it runs, the job state shown',
        started.more().map((b) => b.getAttribute('data-act')).join() === 'stop' && started.place() === 'box' && started.$('send').getAttribute('data-act') === 'prompt' && !started.$('stat').hidden && /this run finishes/.test(started.$('hint').textContent) &&
        started.$('meta').textContent === 'claude \u00b7 job running');
    const liveNi = await load(frag({ e: 'needs input', j: 'live' }));
    check('a chat run in VS Code (j=live), needing input: the box, Send alone - the prompt is the one choice, so no rows - and Status as the link, the answered-at-the-PC hint and "a chat you run"',
        !liveNi.$('compose').hidden && liveNi.$('send').textContent === 'Send' && liveNi.$('more').hidden && liveNi.more().length === 0 && liveNi.place() === 'box' && !liveNi.$('stat').hidden &&
        /not the answer: a new prompt, for after the PC answers/.test(liveNi.$('hint').textContent) && !/answer it/i.test(liveNi.$('text').placeholder) &&
        liveNi.$('meta').textContent === 'claude \u00b7 a chat you run',
        liveNi.rows().join() + ' | ' + liveNi.$('hint').textContent + ' | ' + liveNi.$('meta').textContent);
    const liveDone = await load(frag({ e: 'done', j: 'live' }));
    check('j=live done: the hint says it goes in once the chat is not working, its tab closing', /goes in after its turn - closes its PC tab/.test(liveDone.$('hint').textContent), liveDone.$('hint').textContent);
    const long = await load(frag({ e: 'done', a: 'longlonglo' }));
    type(long.$('text'), HANGUL[0].repeat(1000));
    check('too long: the counter says by how much and Send stays off', long.$('count').getAttribute('data-state') === 'over' && long.$('send').disabled);
    long.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 30));
    check('and a press sends nothing', long.posts.length === 0);

    // text= from outside the page (a Tasker reply): into the box, never sent
    store.clear();
    const pre = await load(frag({ e: 'done', a: 'prefillaaa', c: 'Tasker', text: 'from tasker ' + HANGUL }));
    await new Promise((r) => realSetTimeout(r, 30));
    const preDraft = JSON.parse(store.get('chatq-draft:prefillaaa') || 'null');
    check('text= fills the box, says so, counts it and turns Send on - and sends nothing',
        pre.$('text').value === 'from tasker ' + HANGUL && !pre.$('prefill').hidden && pre.$('prefill').textContent === P.PREFILL_NOTE &&
        pre.$('count').textContent === P.counter('from tasker ' + HANGUL).label && !pre.$('send').disabled && pre.posts.length === 0 &&
        pre.doc.activeElement === pre.$('text'), pre.$('text').value + ' | ' + pre.$('prefill').textContent);
    check('text= leaves the bar at once, the tab keeps the alert without it, and the draft holds it',
        pre.loc.hash === '' && !/text/.test(store.get('chatq-reply') || '') && !!preDraft && preDraft.text === 'from tasker ' + HANGUL, store.get('chatq-reply'));
    const preRe = await load('');
    check('a reload: the text still in the box, from the draft, no note, nothing sent',
        preRe.$('text').value === 'from tasker ' + HANGUL && preRe.$('prefill').hidden && preRe.posts.length === 0);
    type(preRe.$('text'), 'typed here');
    const preOver = await load(frag({ e: 'done', a: 'prefillaaa', c: 'Tasker', text: 'second reply' }));
    check('a second text= for the same alert replaces what was typed, and the note says so',
        preOver.$('text').value === 'second reply' && /It replaced what was typed here before\.$/.test(preOver.$('prefill').textContent) && preOver.posts.length === 0,
        preOver.$('prefill').textContent);
    preOver.$('send').fire('click');
    await waitFor(() => preOver.posts.length === 1 && preOver.$('status').getAttribute('data-kind') === 'ok');
    const preSent = preOver.open(0);
    check('and it goes only on the tap on Send, as a prompt', !!preSent && preSent.json.act === 'prompt' && preSent.json.text === 'second reply');
    const preTest = await load(frag({ e: 'test', n: '', c: '', p: '', j: '', x: '1', a: 'prefilltst', text: 'ignored' }));
    check('text= on a test alert: no box, the text dropped, the note says so, nothing sent',
        preTest.$('compose').hidden && !preTest.$('prefill').hidden && /takes no text/.test(preTest.$('prefill').textContent) && preTest.posts.length === 0 &&
        !store.has('chatq-draft:prefilltst'));
    const preBad = await load(frag({ e: 'done', a: 'prefillbad' }) + '&text=%E0%A4');
    check('text= with a broken escape: the alert opens, the box empty, no note', !preBad.$('app').hidden && preBad.$('text').value === '' && preBad.$('prefill').hidden);
    const preUsage = await load(frag({ e: 'usage', n: '', c: '', p: '', j: '', x: '1', w: '1', a: 'usagewakea' }));
    check('a usage alert with w=1: Send now alone (no rows), Status as the link, no box', preUsage.$('compose').hidden && preUsage.$('send').textContent === 'Send now' &&
        preUsage.more().length === 0 && !preUsage.$('more').hidden && preUsage.place() === 'alone' && !preUsage.$('stat').hidden && preUsage.$('send').getAttribute('data-act') === 'wake');
    preUsage.$('send').fire('click');
    await waitFor(() => preUsage.posts.length === 1 && preUsage.$('status').getAttribute('data-kind') === 'ok');
    const preWake = preUsage.open(0);
    check('and Send now sends act wake', !!preWake && preWake.json.act === 'wake' && preWake.json.text === '');
    dbs.clear();
    local.set('chatq-phone', '{"v":2,"s":"http://ntfy.sh"}');
    const broken = await load(frag({}));
    check('a kept v2 record that is not whole: treated as not paired', broken.cardKind() === 'unpaired');
    local.clear();
    const openKey = await webcrypto.subtle.importKey('raw', D, { name: 'HMAC', hash: 'SHA-256' }, true, ['sign']);
    dbs.set('chatq', { version: 1, stores: new Map([['phone', new Map([['phone', { v: 3, s: SERVER, t: TOPIC, key: openKey, at: 1, h: 'X', code: '123456' }]])]]) });
    const exportable = await load(frag({}));
    check('a kept v3 record whose key would export: treated as not paired', exportable.cardKind() === 'unpaired');

    // --- a permission request ------------------------------------------------------
    // the phone paired with D again; its card sealed for D by Node, as the PC seals it
    dbs.clear();
    local.clear();
    store.clear();
    local.set('chatq-phone', phoneRec(D));
    const pcard = { v: 1, t: 'Bash', w: 'git push origin main', d: 'Push the release', f: 'parser', c: 'Parser rewrite ' + HANGUL, n: 12, h: 'hhhhhhhhhhhhhhhhhhhhhh', u: clock + 12 * 60000 };
    const pfrag = (x, c) => frag(Object.assign({ a: 'permitaaaa', e: 'permission', j: 'running', r: sealCard(D, (x && x.a) || 'permitaaaa', c || pcard) }, x));
    const pp = await load(pfrag({}));
    check('a permission request: "Allow this once?", the chat, the call from the card, the tool and folder, Claude\'s words, the time left and the fine print',
        !pp.$('app').hidden && !pp.$('permit').hidden && pp.$('ev').textContent === 'permission' && pp.$('title').textContent === 'Allow this once?' &&
        pp.$('meta').textContent === '#12 Parser rewrite ' + HANGUL && pp.$('permitWhat').textContent === 'git push origin main' &&
        pp.$('permitWhere').textContent === 'Bash \u00b7 in parser' && pp.$('permitDetail').textContent === 'Claude: Push the release' &&
        /^answer by \d\d:\d\d - 12 min left$/.test(pp.$('permitLeft').textContent) && pp.$('permitBody').hidden &&
        pp.$('permitFine').textContent === 'Allow runs this one call. It changes nothing else the run may do.', pp.$('title').textContent + ' | ' + pp.$('meta').textContent);
    check('a card with no r draws no tag', pp.$('permitRisk').hidden && pp.$('permitRisk').children.length === 0);
    const risky = await load(pfrag({}, Object.assign({}, pcard, { r: 'fd' })));
    check('a risky one: its words as tags over the call',
        !risky.$('permitRisk').hidden && risky.$('permitRisk').children.map((t) => t.textContent).join('|') === 'DELETES FILES|FORCE PUSH');
    check('the permission page: Allow once and Deny are the two rows, neither ticked - nothing is chosen for you - Send off, and why above it, Status as the link; no box yet, a note goes with Deny alone, and no keyboard over the request; the page asked for nothing',
        pp.rows().join('|') === 'Allow once|Deny' && pp.ticked() === '' && pp.$('send').disabled && pp.$('send').textContent === 'Send' && !pp.$('stat').hidden &&
        pp.$('compose').hidden && pp.doc.activeElement !== pp.$('text') && pp.$('why').textContent === 'Pick Allow or Deny' && !pp.$('why').hidden &&
        pp.$('permit').getAttribute('data-state') === 'open' && pp.$('text').placeholder === 'A note for Claude, with Deny (optional)' && pp.posts.length === 0 && pp.reads.length === 0 && onlyLooks(pp),
        pp.rows().join('|') + ' / ' + pp.ticked());
    check('before a pick no disc is seen', pp.place() === 'none', pp.place());
    pp.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('a tap on Send with nothing picked sends nothing, and asks for nothing', pp.posts.length === 0 && pp.$('send').getAttribute('data-armed') === null && pp.$('send').textContent === 'Send');
    type(pp.$('text'), 'a note nobody asked for');
    pp.pick('permit');
    check('Allow once picked: Send beside its bubble', pp.place() === 'by permit', pp.place());
    check('Allow once picked: Send says so and is on, the box still away with the note in it (an Allow takes none) - a tap on the row sent nothing, and there is no second tap to ask for',
        pp.posts.length === 0 && pp.ticked() === 'permit' && !pp.$('send').disabled && pp.$('send').textContent === 'Allow once' && pp.$('send').getAttribute('data-armed') === null &&
        pp.$('compose').hidden && pp.$('why').hidden && pp.$('send').getAttribute('data-act') === 'permit');
    pp.$('send').fire('click');
    pp.$('send').fire('click');
    await waitFor(() => pp.posts.length === 1 && pp.$('status').getAttribute('data-kind') === 'ok');
    await new Promise((r) => realSetTimeout(r, 20));
    const po1 = pp.open(0);
    check('Allow: one tap on Send sends a permit naming the card\'s h, no text - the note in the box stays out of it - to the paired topic; a second tap at once sent nothing',
        !!po1 && po1.json.act === 'permit' && po1.json.h === pcard.h && po1.json.text === '' && po1.aid === 'permitaaaa' && pp.posts[0].url === SERVER + '/' + TOPIC && pp.posts.length === 1 &&
        pp.$('statusText').textContent === 'Sent - the PC reads it within about 5 s.', po1 && po1.text);
    pp.$('send').fire('click');
    clock += 600;
    pp.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 30));
    check('after Allow went, nothing is picked and Send is off: a later tap, even past the old half second, does not allow it twice',
        pp.posts.length === 1 && pp.ticked() === '' && pp.$('send').disabled && pp.btn('permit').getAttribute('aria-checked') === 'false');
    check('and the line over Send no longer asks to pick Allow or Deny: the status says it went', pp.$('why').hidden && pp.$('why').textContent === '', pp.$('why').textContent);
    const pd = await load(pfrag({}));
    type(pd.$('text'), 'not on main ' + HANGUL);
    pd.pick('refuse');
    check('Deny picked: Send says Deny, on, its note\'s box there with the focus, nothing sent by the pick', pd.posts.length === 0 && pd.$('send').textContent === 'Deny' && !pd.$('compose').hidden && pd.doc.activeElement === pd.$('text') && pd.ticked() === 'refuse' && !pd.$('send').disabled && pd.$('send').getAttribute('data-act') === 'refuse');
    pd.$('send').fire('click');
    await waitFor(() => pd.posts.length === 1 && pd.$('status').getAttribute('data-kind') === 'ok');
    const po2 = pd.open(0);
    check('Deny: Send sends it, the note along, no h', !!po2 && po2.json.act === 'refuse' && po2.json.text === 'not on main ' + HANGUL && !('h' in po2.json), po2 && po2.text);
    // Deny with the box empty: the first tap asks, the box is focused for the note
    const pe = await load(pfrag({ a: 'permitffff' }));
    pe.pick('refuse');
    pe.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('Deny, box empty: the first tap sends nothing - Send asks "Tap again to deny without a note", and the box has the focus',
        pe.posts.length === 0 && pe.$('send').getAttribute('data-armed') === '1' && pe.$('send').textContent === 'Tap again to deny without a note' && pe.doc.activeElement === pe.$('text'),
        pe.posts.length + ' / ' + pe.$('send').textContent);
    check('asked: the disc beside Deny, red by its mark, and the words on the line in the bad colour', pe.place() === 'by refuse' && pe.$('why').textContent === 'Tap again to deny without a note' &&
        !pe.$('why').hidden && pe.$('why').getAttribute('data-kind') === 'bad' && /\.key\[data-armed="1"\] > \.disc \{ background: var\(--bad\);/.test(html), pe.$('why').textContent);
    clock += 120;
    pe.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('Deny, box empty: a second tap 120 ms later (a double tap) sends nothing', pe.posts.length === 0);
    clock += 500;
    pe.$('send').fire('click');
    await waitFor(() => pe.posts.length === 1 && pe.$('status').getAttribute('data-kind') === 'ok');
    const po3 = pe.open(0);
    check('Deny, box empty: the deliberate second tap sends the refuse, with no text', !!po3 && po3.json.act === 'refuse' && po3.json.text === '' && !('h' in po3.json), po3 && po3.text);
    const pw = await load(pfrag({ a: 'permitgggg' }));
    type(pw.$('text'), 'wrong branch');
    pw.pick('refuse');
    pw.$('send').fire('click');
    await waitFor(() => pw.posts.length === 1);
    check('Deny with a note: one tap sends it, no asking', pw.posts.length === 1 && pw.open(0).json.text === 'wrong branch' && pw.$('send').getAttribute('data-armed') === null);
    // Deny armed on an empty box, then a note typed: the asking ends, Send is Deny again, one tap sends the note
    const pt = await load(pfrag({ a: 'permithhhh' }));
    pt.pick('refuse');
    const ptLabel = pt.$('send').textContent;
    pt.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    const ptArmed = pt.$('send').getAttribute('data-armed') === '1' && pt.$('send').textContent === 'Tap again to deny without a note';
    type(pt.$('text'), 'use the other branch');
    check('Deny armed on an empty box, then a note typed: the asking ends, Send has its normal label again',
        ptArmed && pt.$('send').getAttribute('data-armed') === null && pt.$('send').textContent === ptLabel && pt.$('send').textContent !== 'Tap again to deny without a note', ptArmed + ' / ' + pt.$('send').textContent);
    pt.$('send').fire('click');
    await waitFor(() => pt.posts.length === 1);
    check('and the next tap sends the note at once', pt.open(0).json.act === 'refuse' && pt.open(0).json.text === 'use the other branch');
    const pn = await load(pfrag({ a: 'permitbbbb' }));
    check('a note is kept per alert: another request\'s box starts empty', pn.$('text').value === '');
    const pback = await load(pfrag({}));
    check('and the first one\'s note is back', pback.$('text').value === 'not on main ' + HANGUL);
    const plate = await load(pfrag({ a: 'permitcccc' }, Object.assign({}, pcard, { u: clock - 60000 })));
    check('past its deadline: "Too late", when the run went on, Status alone - no Allow, no box, no rows, no second link',
        plate.$('title').textContent === 'Too late' && /^At \d\d:\d\d the run went on without it\.$/.test(plate.$('permitBody').textContent) &&
        plate.$('send').textContent === 'Status' && plate.more().length === 0 && !plate.$('more').hidden && plate.place() === 'alone' && plate.$('stat').hidden && plate.$('compose').hidden && plate.$('permitWhat').hidden);
    const noCard = await load(frag({ a: 'permitdddd', e: 'permission', j: 'running' }));
    const otherKey = await load(pfrag({ a: 'permiteeee' }).replace(/r=[^&]*/, 'r=' + encodeURIComponent(sealCard(nodeCrypto.randomBytes(32), 'permiteeee', pcard))));
    const noAllow = (pg) => [pg.$('send')].concat(pg.more()).every((b) => b.getAttribute('data-act') !== 'permit');
    check('no card, or one sealed for another key: "Nothing to approve here", Deny as the one choice (no rows, Send saying Deny, on), Status as the link, and no Allow anywhere',
        [noCard, otherKey].every((pg) => pg.$('title').textContent === 'Nothing to approve here' && /sealed for another key/.test(pg.$('permitBody').textContent) &&
            pg.$('send').getAttribute('data-act') === 'refuse' && pg.$('send').textContent === 'Deny' && !pg.$('send').disabled && !pg.$('more').hidden && pg.place() === 'alone' && pg.more().length === 0 &&
            !pg.$('stat').hidden && noAllow(pg) && pg.$('permitWhat').hidden),
        noCard.$('title').textContent + ' / ' + otherKey.$('title').textContent);
    // the deadline passes while the page is open: its re-render leaves a list that is whole
    const soon = await load(pfrag({ a: 'permitsoon' }, Object.assign({}, pcard, { u: clock + 90000 })));
    soon.pick('permit');
    check('a card still open: Allow once picked, Send on', soon.ticked() === 'permit' && !soon.$('send').disabled && soon.rows().join('|') === 'Allow once|Deny');
    check('its last two minutes: counted in seconds, and marked so', /^answer by \d\d:\d\d - 90 s left$/.test(soon.$('permitLeft').textContent) && soon.$('permitLeft').getAttribute('data-soon') === '' &&
        pp.$('permitLeft').getAttribute('data-soon') === null, soon.$('permitLeft').textContent);
    clock += 5000;
    await soon.run((ms) => ms === 1000);
    check('the time left is drawn as the clock and "time \u00b7 left", the whole words read out',
        /^queued\|\d\d:\d\d \u00b7 85 s\|true\|(answer by \d\d:\d\d - 85 s left)\|\1$/.test(marksOn(soon.$('permitLeft'))) &&
        /^queued\|\d\d:\d\d \u00b7 12 min\|/.test(marksOn(pp.$('permitLeft'))), marksOn(soon.$('permitLeft')) + ' / ' + marksOn(pp.$('permitLeft')));
    check('and each second again', / - 85 s left$/.test(soon.$('permitLeft').textContent) && soon.ticked() === 'permit', soon.$('permitLeft').textContent);
    clock += 95000;
    await soon.run((ms) => ms === 1000);
    check('the deadline passed on the open page (permitTick): "Too late", the Allow row gone with its pick, Send is Status and nothing else, no stray link - and nothing was sent',
        soon.$('title').textContent === 'Too late' && soon.more().length === 0 && !soon.$('more').hidden && soon.place() === 'alone' && soon.$('send').textContent === 'Status' && soon.$('send').getAttribute('data-act') === 'status' &&
        soon.$('stat').hidden && noAllow(soon) && soon.posts.length === 0, soon.$('title').textContent + ' / ' + soon.$('send').textContent);

    // --- a permission request of a chat you run (j=live) ------------------------------
    const lcard = Object.assign({}, pcard, { n: 0, c: 'Parser', u: clock + 12 * 60000 });
    const lfrag = (aid, x, c) => frag(Object.assign({ a: aid, e: 'permission', n: '0', j: 'live', r: sealCard(D, aid, c || lcard) }, x));
    const settledMsg = (aid, state, x) => ({ message: sealDown(D, aid, Object.assign({ v: 1, kind: 'settled', aid, state, at: iso(clock) }, x)) });
    const nap = () => new Promise((r) => realSetTimeout(r, 40));
    // the 10 s look that waits, if one does
    const waiting10 = (pg) => pg.timers.filter((x) => !x.done && x.ms === 10000);
    const look = async (pg) => { const t = waiting10(pg)[0]; if (t) { t.done = true; t.fn(); } await nap(); };
    const lv = await load(lfrag('liveaaaaaa', {}));
    await waitFor(() => lv.gets.length === 1 && waiting10(lv).length === 1);
    check('a chat you run: the card with no #0, and a fine line of this chat - the PC\'s prompt works too, the first answer wins',
        lv.$('title').textContent === 'Allow this once?' && lv.$('meta').textContent === 'Parser' && lv.doc.title.indexOf('#0') < 0 &&
        lv.$('permitFine').textContent === 'Allow runs this one call. It changes nothing else this chat may do. The prompt on the PC works too - the first answer wins.' &&
        lv.rows().join('|') === 'Allow once|Deny', lv.$('meta').textContent + ' | ' + lv.$('permitFine').textContent);
    const asked = lv.gets[0] ? new URL(lv.gets[0].url) : null;
    check('opened, it looks on the down topic for the alert\'s id, and again every 10 s',
        !!asked && asked.searchParams.get('title') === 'liveaaaaaa' && asked.searchParams.get('poll') === '1' && waiting10(lv).length === 1);
    await look(lv);
    check('nothing there: the card as it was, and one more look waiting', lv.gets.length === 2 && waiting10(lv).length === 1 && lv.rows().join('|') === 'Allow once|Deny' && lv.$('status').hidden);
    lv.probe = { throw: new TypeError('Failed to fetch') };
    await look(lv);
    check('a look that fails says nothing, and the next one still comes', lv.gets.length === 3 && waiting10(lv).length === 1 && lv.$('status').hidden && lv.$('title').textContent === 'Allow this once?');
    lv.probe = null;
    lv.pick('permit');
    lv.$('send').fire('click');
    await waitFor(() => lv.posts.length === 1 && lv.$('status').getAttribute('data-kind') === 'ok');
    check('Allow sent: "Sent - the PC reads it within about 15 s."', lv.$('statusText').textContent === 'Sent - the PC reads it within about 15 s.', lv.$('statusText').textContent);
    check('a "Sent" sentence with seconds in it keeps its words', marksOn(lv.$('statusText')) === '', marksOn(lv.$('statusText')));
    lv.feed.set('liveaaaaaa', [settledMsg('liveaaaaaa', 'pc')]);
    await look(lv);
    const noButtons = (pg) => pg.more().length === 0 && pg.place() === 'alone' && pg.$('compose').hidden && pg.$('stat').hidden && pg.$('permitWhat').hidden &&
        pg.$('send').getAttribute('data-act') === 'status';
    check('settled at the PC, after all: "Answered at the PC", no Allow or Deny, and no more looks',
        lv.$('title').textContent === 'Answered at the PC' && noButtons(lv) && waiting10(lv).length === 0 && lv.posts.length === 1, lv.$('title').textContent);
    const saids = [['timeout', 'Too late - the prompt on the PC is still open'], ['gone', 'That chat has ended'], ['off', 'Approvals were switched off'], ['pc', 'Answered at the PC'],
        ['back', 'You are back - the prompt is on the PC'], ['allowed', 'Allowed'], ['refused', 'Denied']];
    const got = [];
    for (let i = 0; i < saids.length; i++) {
        const aid = 'liveset' + 'bcdefgh'[i] + 'aa';
        const pg = await load(lfrag(aid, {}), { feed: [[aid, [settledMsg(aid, saids[i][0])]]] });
        await waitFor(() => pg.$('title').textContent === saids[i][1]);
        await nap();
        got.push(pg.$('title').textContent === saids[i][1] && noButtons(pg) && pg.$('permitBody').hidden && waiting10(pg).length === 0 && pg.posts.length === 0);
    }
    check('already over as it is opened, each way it can be: says which, no Allow or Deny, no further look', got.every(Boolean), got.join());
    const odd = await load(lfrag('livebadaaa', {}), { feed: [['livebadaaa', [settledMsg('livebadaaa', 'open'), settledMsg('livebadaaa', 'pc', { aid: 'liveothera' }),
        { message: sealDown(nodeCrypto.randomBytes(32), 'livebadaaa', { v: 1, kind: 'settled', aid: 'livebadaaa', state: 'pc' }) }]]] });
    await waitFor(() => odd.gets.length === 1 && waiting10(odd).length === 1);
    check('a settled message of a state the page does not know, of another alert, or sealed with another key changes nothing', odd.rows().join('|') === 'Allow once|Deny' && odd.$('title').textContent === 'Allow this once?');
    const bidi = await load(lfrag('livebidiaa', {}, Object.assign({}, lcard, { w: 'rm a\u202Etxt.b\u200B\n\u2066ls', d: 'x\u202Ey' })));
    check('a call with hidden or reversing characters is shown with their codes, its lines kept',
        bidi.$('permitWhat').textContent === 'rm a\\u202etxt.b\\u200b\n\\u2066ls' && bidi.$('permitDetail').textContent === 'Claude: x\\u202ey', bidi.$('permitWhat').textContent);
    const bare = await load(frag({ a: 'livenocard', e: 'permission', n: '0', j: 'live' }), { feed: [['livenocard', [settledMsg('livenocard', 'gone')]]] });
    await waitFor(() => bare.$('title').textContent === 'That chat has ended');
    await nap();
    check('no card that opens: a settled request takes the Deny away too', bare.$('title').textContent === 'That chat has ended' && noButtons(bare));
    const unseen = await load(lfrag('livehidden', {}), { vis: 'hidden', feed: [['livehidden', [settledMsg('livehidden', 'pc')]]] });
    await nap();
    const before = unseen.gets.length;
    unseen.see('visible');
    await waitFor(() => unseen.$('title').textContent === 'Answered at the PC');
    check('out of view it does not look; seen again, it does at once', before === 0 && unseen.gets.length === 1 && unseen.$('title').textContent === 'Answered at the PC', before + ' / ' + unseen.gets.length);
    const ran = await load(lfrag('livelatera', {}, Object.assign({}, lcard, { u: clock + 90000 })));
    await waitFor(() => waiting10(ran).length === 1);
    clock += 100000;
    await ran.run((ms) => ms === 1000);
    check('its deadline passes: "Too late", the prompt on the PC is still open - not that a run went on',
        ran.$('title').textContent === 'Too late' && /^At \d\d:\d\d the time to answer from here ran out\. The prompt on the PC is still open\.$/.test(ran.$('permitBody').textContent) &&
        !/\brun\b/.test(ran.$('permitBody').textContent), ran.$('permitBody').textContent);
    const looks = ran.gets.length;
    await look(ran);
    check('and once no longer open it stops looking', waiting10(ran).length === 0 && ran.gets.length <= looks + 1);
    const queued = await load(pfrag({ a: 'permitrunn' }, Object.assign({}, pcard, { u: clock + 600000 })));
    await nap();
    check('a run\'s card looks too, and waits for the next look', queued.gets.length === 1 && waiting10(queued).length === 1 && queued.rows().join('|') === 'Allow once|Deny');
    // answered on the desk device, or by nobody: a run has no prompt on the PC to speak of
    const runSaids = [['allowed', 'Allowed'], ['refused', 'Denied'], ['timeout', 'Too late'], ['gone', 'That run is over']];
    const runGot = [];
    for (let i = 0; i < runSaids.length; i++) {
        const aid = 'runset' + 'bcde'[i] + 'aaa';
        const pg = await load(pfrag({ a: aid }, Object.assign({}, pcard, { u: clock + 600000 })), { feed: [[aid, [settledMsg(aid, runSaids[i][0])]]] });
        await waitFor(() => pg.$('title').textContent === runSaids[i][1]);
        await nap();
        runGot.push(pg.$('title').textContent === runSaids[i][1] && noButtons(pg) && waiting10(pg).length === 0 && pg.posts.length === 0);
    }
    check('a run\'s request that ended elsewhere: says how, no Allow or Deny, no further look', runGot.every(Boolean), runGot.join());
    clock -= 100000;

    // --- a button on the notification: marks one, never picks or sends ----------------
    // The mark is the chosen class; it selects nothing beyond the default, focuses
    // nothing and sends nothing: only a pick and then a tap on Send do
    const marked = (pg) => [pg.$('send')].concat(pg.more()).filter((b) => b.cls.has('chosen')).map((b) => b.getAttribute('data-act'));
    const onlyRead = (pg) => pg.reads.length <= 1 && pg.reads.every((r) => { const o = openMessage(r.o.body, alertKeyOf(D, r.o.body.split('.')[1])); return !!o && o.json.act === 'read'; });
    const calm = (pg) => pg.posts.length === 0 && onlyLooks(pg) && onlyRead(pg);
    const dDeny = await load(pfrag({ a: 'chosenaaaa', do: 'refuse' }));
    await new Promise((r) => realSetTimeout(r, 30));
    check('do=refuse on a permission request: Deny marked, the line says pick it, then Send; nothing ticked, Send off; nothing sent, nothing pressed, no focus on a row or on Send',
        marked(dDeny).join() === 'refuse' && !dDeny.$('chosen').hidden && dDeny.$('chosen').textContent === 'Chosen on the notification - pick Deny, then tap Send.' && dDeny.ticked() === '' &&
        dDeny.$('send').disabled && dDeny.$('send').textContent === 'Send' && calm(dDeny) && dDeny.$('send').getAttribute('data-armed') !== '1' &&
        ![dDeny.btn('refuse'), dDeny.btn('permit'), dDeny.$('send')].includes(dDeny.doc.activeElement),
        marked(dDeny).join() + ' | ' + dDeny.$('chosen').textContent + ' | ' + dDeny.ticked());
    dDeny.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('a tap on Send with Deny only marked sends nothing: a mark is no pick', calm(dDeny) && dDeny.ticked() === '');
    dDeny.pick('refuse');
    await new Promise((r) => realSetTimeout(r, 20));
    check('Deny picked as well: still nothing sent until Send is tapped', calm(dDeny) && dDeny.ticked() === 'refuse' && !dDeny.$('send').disabled && marked(dDeny).join() === 'refuse');
    // same tab, a second button: the mark moves, never two; without do= it goes
    dDeny.go(pfrag({ a: 'chosenaaaa', do: 'permit' }));
    await waitFor(() => marked(dDeny).join() === 'permit');
    const dSecond = marked(dDeny).join() + ' | ' + dDeny.$('chosen').textContent;
    const dSecondTick = dDeny.ticked();
    dDeny.go(pfrag({ a: 'chosenaaaa' }));
    await waitFor(() => marked(dDeny).length === 0);
    check('a second button in the same tab moves the mark to its answer (one marked, never two) and ticks nothing; a link without do= marks none',
        dSecond === 'permit | Chosen on the notification - pick Allow once, then tap Send.' && dSecondTick === '' && marked(dDeny).length === 0 && dDeny.$('chosen').hidden && dDeny.ticked() === '' && dDeny.posts.length === 0, dSecond);
    const dAllow = await load(pfrag({ a: 'chosenbbbb', do: 'permit' }));
    check('do=permit: Allow once marked, the line says pick it, then Send; nothing ticked, Send off, nothing sent',
        marked(dAllow).join() === 'permit' && dAllow.$('chosen').textContent === 'Chosen on the notification - pick Allow once, then tap Send.' && calm(dAllow) && dAllow.ticked() === '' &&
        dAllow.$('send').disabled);
    dAllow.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('and a tap on Send there sends nothing - Allow once was only marked', calm(dAllow));
    dAllow.pick('permit');
    check('Allow once picked: still nothing sent - the tap on Send does that, once; no second tap to ask for', calm(dAllow) && !dAllow.$('send').disabled && dAllow.$('send').getAttribute('data-armed') === null);
    dAllow.$('send').fire('click');
    await waitFor(() => dAllow.posts.length === 1 && dAllow.$('status').getAttribute('data-kind') === 'ok');
    check('and then the permit goes, once', !!dAllow.open(0) && dAllow.open(0).json.act === 'permit' && dAllow.posts.length === 1);
    const dLate = await load(pfrag({ a: 'chosencccc', do: 'permit' }, Object.assign({}, pcard, { u: clock - 60000 })));
    check('do=permit past the deadline: nothing marked, "not offered here now", nothing sent',
        marked(dLate).length === 0 && !dLate.$('chosen').hidden && dLate.$('chosen').textContent === 'The notification\'s answer is not offered here now - pick one above.' && calm(dLate));
    const dNi = await load(frag({ a: 'chosendddd', do: 'skip' }));
    await new Promise((r) => realSetTimeout(r, 30));
    check('do=skip on a needs input: Skip marked, the line says pick it, then Send; the ticked row is the default, My message, not Skip - nothing sent, nothing focused',
        marked(dNi).join() === 'skip' && dNi.$('chosen').textContent === 'Chosen on the notification - pick Skip, then tap Send.' && !dNi.$('chosen').hidden && dNi.ticked() === 'prompt' &&
        dNi.btn('skip').getAttribute('aria-checked') === 'false' && calm(dNi) && dNi.doc.activeElement !== dNi.btn('skip') && dNi.doc.activeElement !== dNi.$('send'));
    dNi.$('send').fire('click');
    dNi.$('text').fire('keydown', { key: 'Enter', ctrlKey: true, preventDefault() { } });
    await new Promise((r) => realSetTimeout(r, 20));
    check('and Send, or Ctrl+Enter in the box, with the empty prompt ticked sends nothing: the marked Skip is not what they send', calm(dNi));
    dNi.pick('skip');
    check('Skip picked: nothing sent yet', calm(dNi) && dNi.ticked() === 'skip');
    dNi.$('send').fire('click');
    await waitFor(() => dNi.posts.length === 1 && dNi.$('status').getAttribute('data-kind') === 'ok');
    dNi.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 20));
    check('and the tap on Send sends Skip, once - the next tap sends nothing', !!dNi.open(0) && dNi.open(0).json.act === 'skip' && dNi.posts.length === 1 && dNi.ticked() === 'prompt');
    const dKey = await load(frag({ a: 'chosenkeyy', do: 'skip' }));
    await new Promise((r) => realSetTimeout(r, 30));
    type(dKey.$('text'), 'typed');
    dKey.$('text').fire('keydown', { key: 'Enter', ctrlKey: true, preventDefault() { } });
    await waitFor(() => dKey.posts.length === 1 && dKey.$('status').getAttribute('data-kind') === 'ok');
    check('Ctrl+Enter sends what is ticked, as Send does - the prompt typed, not the marked Skip', !!dKey.open(0) && dKey.open(0).json.act === 'prompt' && dKey.open(0).json.text === 'typed' && dKey.posts.length === 1);
    const dDone = await load(frag({ a: 'chosenffff', e: 'done', j: 'done', do: 'retry' }));
    check('do=retry on a done alert: nothing marked, "not offered here now", nothing sent',
        marked(dDone).length === 0 && !dDone.$('chosen').hidden && /not offered here now/.test(dDone.$('chosen').textContent) && calm(dDone));
    const dPlain = await load(frag({ a: 'chosengggg', do: 'bogus' }));
    check('do= that names nothing the notification has: the plain page, no line',
        marked(dPlain).length === 0 && dPlain.$('chosen').hidden && !dPlain.$('app').hidden);
    const dWake = await load(frag({ e: 'usage', n: '', c: '', p: '', j: '', x: '1', w: '1', a: 'chosenwake', do: 'wake' }));
    check('do=wake on a usage alert (Send now is its one choice, no rows): marked on Send itself, the line says tap it - and still only marked, nothing sent',
        marked(dWake).join() === 'wake' && dWake.$('chosen').textContent === 'Chosen on the notification - tap Send now to send it.' && dWake.more().length === 0 && calm(dWake));
    // --- the page asks the PC for the answer by itself, once ----------------------
    // With f=1 the answer was sent just before the push: looked for first, for 30 s;
    // if it did not come, ONE act read. Without f=1, that read at once. Never a
    // button, never twice
    const walk = (e, out) => { (e.kids || []).forEach((k) => { out.push(k); walk(k, out); }); return out; };
    const inputsOf = (pg, type) => walk(pg.$('ask'), []).filter((e) => e.tagName === 'INPUT' && (!type || e.type === type));
    const pickIn = (e) => { e.checked = true; e.fire('change'); };
    const anAsk = (rid) => ({ k: 'toolu_askone', at: iso(clock), more: 0, cut: false, can: true, rid, qh: 'QUJDREVGR0hJSktMTU5PUA', until: iso(clock + 3600000), q: [
        { h: 'Stability log', t: 'Which way? ' + HANGUL, m: false, o: [{ l: 'Integrate (recommended)', d: 'One rolling file' }, { l: 'Just delete it', d: 'Less code' }] },
        { h: 'Reach', t: 'Where are the gateways?', m: true, o: [{ l: 'Bench', d: '' }, { l: 'Site fleet', d: 'behind the relay' }] }] });
    const reply = (aid, x) => ({ message: sealDown(D, aid, Object.assign({ v: 3, kind: 'reply', ref: aid, ts: clock, event: 'needs input', title: 'Feed', at: null, cut: 0, parts: [] }, x)) });
    const nowS = () => String(Math.floor(clock / 1000));
    const noBtn = (pg) => walk(pg.$('answer'), []).every((e) => e.tagName !== 'BUTTON');
    const af = await load(frag({ a: 'autoaskabc', f: '1', o: nowS() }));
    check('f=1, needs input: nothing read at once (the PC sent the answer just before) - the panel loading, the page marked asking early: no prompt row, no box, Send off',
        af.reads.length === 0 && af.posts.length === 0 && af.$('answer').getAttribute('data-state') === 'loading' && af.$('app').getAttribute('data-asking') !== null &&
        !af.rows().includes('My message') && af.$('send').disabled, af.$('answer').getAttribute('data-state'));
    clock += 31000;
    await af.run((ms) => ms === 0);
    check('the 30 s wait found nothing: exactly one act read goes, the panel says it asked, no button', af.reads.length === 1 && af.posts.length === 0 &&
        af.$('answer').getAttribute('data-state') === 'asked' && noBtn(af), af.$('answer').getAttribute('data-state') + ' / ' + af.reads.length);
    clock += 61000;
    await af.run((ms) => ms === 4000);
    check('and when that came to nothing too: "noanswer", no button to ask again, never a second read, the asking mark cleared, the prompt back',
        af.reads.length === 1 && af.$('answer').getAttribute('data-state') === 'noanswer' && noBtn(af) && af.$('app').getAttribute('data-asking') === null && af.ticked() === 'prompt' && af.posts.length === 0,
        af.$('answer').getAttribute('data-state') + ' / ' + af.reads.length);
    const ae = await load(frag({ a: 'autoaskerr' }), { answer: { ok: false, status: 503 } });
    await waitFor(() => ae.$('answer').getAttribute('data-state') === 'none');
    check('the read fails (503): the error said, no button to try again, one read only, nothing marked asking',
        ae.reads.length === 1 && ae.$('answer').getAttribute('data-state') === 'none' && noBtn(ae) && /503|server|PC/i.test(ae.$('answer').textContent || walk(ae.$('answer'), []).map((e) => e.textContent).join('')) &&
        ae.$('app').getAttribute('data-asking') === null && ae.posts.length === 0, ae.$('answer').getAttribute('data-state'));
    const ag = await load(frag({ a: 'autoaskgon', f: '1', o: nowS() }), { answer: { ok: false, status: 503 } });
    clock += 31000;
    await ag.run((ms) => ms === 0);
    await waitFor(() => ag.$('answer').getAttribute('data-state') === 'none');
    check('f=1 and the fallback read fails too: one read, the error said, the early asking mark cleared (it never sticks)',
        ag.reads.length === 1 && ag.$('answer').getAttribute('data-state') === 'none' && ag.$('app').getAttribute('data-asking') === null && noBtn(ag) && ag.ticked() === 'prompt');
    // the answer row: the question open, the prompt's row gives way to it
    const qa = 'jkmn234567', qrid = 'mnopqrstuv';
    const qp = await load(frag({ a: qa, f: '1', o: nowS() }));
    qp.feed.set(qa, [reply(qa, { ask: anAsk(qrid) })]);
    await qp.run((ms) => ms === 0);
    check('a question open on a needs input alert (f=1): My answer takes the prompt row\'s place, ticked and first; the prompt box is hidden; the PC was not asked',
        qp.rows().join('|') === 'My answer|Allow edits & continue|Continue|Skip' && qp.ticked() === 'answer' && qp.$('app').getAttribute('data-asking') !== null && qp.$('compose').hidden === false &&
        qp.reads.length === 0 && qp.posts.length === 0 && !qp.more().some((b) => b.getAttribute('data-act') === 'prompt') && qp.place() === 'by answer', qp.rows().join('|') + ' / ' + qp.ticked());
    check('Send is off until every question has an answer, and says which has none', qp.$('send').disabled && qp.$('send').textContent === 'Send answer' && qp.$('why').textContent === '0 of 2 answered - question 1 has no answer', qp.$('why').textContent);
    const radios = inputsOf(qp, 'radio'), boxes = inputsOf(qp, 'checkbox');
    pickIn(radios[1]);
    check('one question answered: Send still off', qp.$('send').disabled && qp.posts.length === 0 && qp.$('why').textContent === '1 of 2 answered - question 2 has no answer', qp.$('why').textContent);
    pickIn(boxes[0]);
    check('both answered: Send is on, nothing was sent by the picks', !qp.$('send').disabled && qp.$('why').hidden && qp.posts.length === 0 && qp.ticked() === 'answer');
    qp.$('send').fire('click');
    qp.$('send').fire('click');
    await waitFor(() => qp.posts.length === 1 && qp.$('status').getAttribute('data-kind') === 'ok');
    await new Promise((r) => realSetTimeout(r, 30));
    const qo = qp.open(0);
    check('one Send tap posts the answer, sealed for the alert: act answer, the rid and qh, what was picked - a second tap sent nothing',
        !!qo && qo.json.act === 'answer' && qo.json.rid === qrid && qo.json.qh === 'QUJDREVGR0hJSktMTU5PUA' && JSON.stringify(qo.json.a) === '[[1],[0]]' && qp.posts.length === 1, qo && JSON.stringify(qo.json));
    check('after it: the asking mark gone, the answer row leaves and the prompt row is back, ticked; Send off',
        qp.$('app').getAttribute('data-asking') === null && qp.rows().join('|') === 'Allow edits & continue|Continue|Skip' && qp.ticked() === 'prompt' && qp.$('send').disabled && qp.place() === 'box');
    qp.$('send').fire('click');
    clock += 600;
    qp.$('send').fire('click');
    await new Promise((r) => realSetTimeout(r, 30));
    check('and a later tap sends nothing: the answer was sent once', qp.posts.length === 1);
    // a live chat (no Allow/Continue/Skip to offer): the answer is the one choice, so no rows - Send says what it sends
    const ql = await load(frag({ a: 'mnpq234567', j: 'live', f: '1', o: nowS() }));
    ql.feed.set('mnpq234567', [reply('mnpq234567', { ask: anAsk('rrrrrsssss') })]);
    await ql.run((ms) => ms === 0);
    check('a live chat\'s question: the answer is the only choice - no rows, Send says Send answer, off until answered, the stat link there',
        !ql.$('more').hidden && ql.place() === 'alone' && ql.more().length === 0 && ql.$('send').textContent === 'Send answer' && ql.$('send').getAttribute('data-act') === 'answer' && ql.$('send').disabled && !ql.$('stat').hidden,
        ql.$('send').textContent + ' / ' + ql.rows().join('|'));
    // a question that ended elsewhere: read-only, and the prompt is back
    const askEnds = [['answered', 'Answered on the desk device.'], ['pc', 'Answered at the PC.'], ['gone', 'That chat has ended.'],
        ['off', 'Answer it at the PC. To answer from the phone: chatnotify -Ask on.'], ['timeout', 'Answer it at the PC - the phone could answer until ']];
    const askGot = [];
    for (let i = 0; i < askEnds.length; i++) {
        const aid = 'askend' + 'bcdef'[i] + 'aaa';
        const pg = await load(frag({ a: aid, j: 'live', f: '1', o: nowS() }));
        pg.feed.set(aid, [reply(aid, { ask: anAsk('askendaaa' + 'bcdef'[i]) }), settledMsg(aid, askEnds[i][0])]);
        await pg.run((ms) => ms === 0);
        const said = () => walk(pg.$('ask'), []).some((e) => String(e.textContent).indexOf(askEnds[i][1]) === 0);
        await waitFor(said);
        askGot.push(said() && inputsOf(pg).length === 0 && pg.$('app').getAttribute('data-asking') === null && pg.$('send').getAttribute('data-act') === 'prompt' &&
            waiting10(pg).length === 0 && pg.posts.length === 0);
    }
    check('a question that ended elsewhere, each way it can: says how, nothing left to pick, the prompt back, no further look', askGot.every(Boolean), askGot.join());
    // nothing yet, then the end: a look that finds nothing is followed by another
    const qLate = await load(frag({ a: 'asklateaaa', j: 'live', f: '1', o: nowS() }));
    qLate.feed.set('asklateaaa', [reply('asklateaaa', { ask: anAsk('asklateaab') })]);
    await qLate.run((ms) => ms === 0);
    await waitFor(() => waiting10(qLate).length === 1);
    const lateOpen = waiting10(qLate).length === 1 && inputsOf(qLate).length > 0;
    qLate.feed.get('asklateaaa').push(settledMsg('asklateaaa', 'pc'));
    await qLate.run((ms) => ms === 10000);
    await waitFor(() => inputsOf(qLate).length === 0);
    check('a question still open: looked at again 10 s on, and closed once the PC says it ended', lateOpen && inputsOf(qLate).length === 0 && waiting10(qLate).length === 0);
    const qOld = await load(frag({ a: 'askoldaaaa', j: 'live', f: '1', o: nowS() }));
    qOld.feed.set('askoldaaaa', [settledMsg('askoldaaaa', 'pc', { at: iso(clock - 60000) }), reply('askoldaaaa', { ask: anAsk('askoldaaab') })]);
    await qOld.run((ms) => ms === 0);
    await waitFor(() => waiting10(qOld).length === 1);
    check('one from before the question was asked is about another: still open, and one more look waits',
        inputsOf(qOld).length > 0 && qOld.$('app').getAttribute('data-asking') !== null && waiting10(qOld).length === 1);
    // a failed answer: Try again goes again as the very same sealed message
    const qf = 'kmnp234567';
    const qe = await load(frag({ a: qf, f: '1', o: nowS() }));
    qe.feed.set(qf, [reply(qf, { ask: anAsk('qrstuvwxyz') })]);
    await qe.run((ms) => ms === 0);
    pickIn(inputsOf(qe, 'radio')[0]);
    pickIn(inputsOf(qe, 'checkbox')[1]);
    qe.answer = { ok: false, status: 503 };
    qe.$('send').fire('click');
    await waitFor(() => qe.$('status').getAttribute('data-kind') === 'bad');
    await new Promise((r) => realSetTimeout(r, 30));
    check('a failed answer (503): Send says Try again, the answer still the one ticked, the page still asking',
        qe.posts.length === 1 && qe.$('send').textContent === 'Try again' && qe.ticked() === 'answer' && !qe.$('send').disabled && qe.$('app').getAttribute('data-asking') !== null, qe.$('send').textContent);
    qe.answer = { ok: true, status: 200 };
    qe.$('send').fire('click');
    await waitFor(() => qe.posts.length === 2 && qe.$('status').getAttribute('data-kind') === 'ok');
    check('Try again sends the very same sealed message, not a new seal', qe.posts.length === 2 && qe.posts[0].o.body === qe.posts[1].o.body);

    check('a reload of the tab shows the plain page: the kept fragment dropped do',
        !/do=/.test(store.get('chatq-reply') || ''), store.get('chatq-reply'));

    // --- notifications from this page (Web Push) -------------------------------
    // one pairing put straight into the database, and a browser's push parts
    const nd = nodeCrypto.randomBytes(32);
    const nkey = await C.phoneKey(new Uint8Array(nd));
    const npaired = () => {
        local.clear();
        store.clear();
        dbs.clear();
        dbs.set('chatq', { version: 1, stores: new Map([['phone', new Map([['phone', P.storedRecord({ server: SERVER, topic: 'chatq-newtopicnewtopicnewtopi', host: 'DESKTOP-7' }, nkey, clock, codeOf(nd))]])]]) });
    };
    const bytes = (n, first) => Uint8Array.from({ length: n }, (_, i) => (i ? i & 255 : first)).buffer;
    const pushEnv = (o) => {
        o = o || {};
        const env = { perm: o.perm || 'default', asked: 0, registered: [], made: [], dropped: [], sub: null };
        const reg = {
            pushManager: {
                getSubscription: async () => env.sub,
                subscribe: async (opt) => {
                    env.made.push(opt);
                    const endpoint = 'https://fcm.googleapis.com/fcm/send/e' + env.made.length;
                    env.sub = { endpoint, getKey: (n) => (n === 'p256dh' ? bytes(65, 4) : bytes(16, 7)), unsubscribe: async () => { env.dropped.push(endpoint); env.sub = null; return true; } };
                    return env.sub;
                }
            }
        };
        env.load = (hash) => load(hash || '', {
            nav: Object.assign(o.noWorker ? {} : { serviceWorker: { register: async (u, x) => { env.registered.push([u, x]); if (o.broken) throw new Error('SecurityError'); return reg; }, ready: Promise.resolve(reg), getRegistration: async () => reg } }, o.nav),
            win: {
                PushManager: o.noWorker ? undefined : function () { }, isSecureContext: true,
                Notification: o.noWorker ? undefined : { get permission() { return env.perm; }, requestPermission: async () => { env.asked++; env.perm = o.says || 'granted'; return env.perm; } },
                matchMedia: (q) => ({ matches: !!o.standalone && /standalone/.test(q) })
            }
        });
        return env;
    };
    // the line's words: its text, or those behind the bell, which only a screen reader gets
    const said = (pg) => { const e = pg.$('bPushText'); return e.kids.length ? e.kids[1].textContent : e.textContent; };
    const bell = (pg) => pg.$('bPushText').kids.map((k) => k.className + ':' + k.getAttribute('aria-hidden')).join() + ' ' + pg.$('bPushText').title;
    const note = (pg) => (pg.$('bPushNote').hidden ? '' : pg.$('bPushNote').textContent);
    const PRE = 'Notifications from this page: ';
    // the push acts posted, opened as the PC opens them
    const acts = (pg) => pg.posts.map((p, i) => pg.openCompose(i, nd)).filter((o) => o && o.json.act === 'push');
    const sent = (pg, n) => waitFor(() => acts(pg).length >= n);
    const answer = async (pg, x) => {
        const o = acts(pg).pop();
        pg.feed.set(o.cid, [{ message: sealDown(nd, o.cid, Object.assign({ v: 3, ref: o.cid, kind: 'push' }, x)) }]);
        await pg.run((ms) => ms === 4000);
    };
    const KEY = b64url(Buffer.from(bytes(65, 4)));

    npaired();
    const none2 = pushEnv({ noWorker: true });
    let np = await none2.load();
    check('notifications, a browser without push: not supported here, no button, the board as it was',
        np.board() && said(np) === PRE + 'not supported here' && np.$('bPushBtn').hidden && note(np) === '', said(np));
    np = await pushEnv({ noWorker: true, nav: { userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Version/18.0 Mobile Safari' } }).load();
    check('on an iPhone in Safari: add it to the Home Screen first', /Home Screen first/.test(note(np)), note(np));
    np = await pushEnv({ perm: 'denied' }).load();
    check('refused in the browser: blocked in the browser, no button', said(np) === PRE + 'blocked in the browser' && np.$('bPushBtn').hidden, said(np));

    let env = pushEnv();
    np = await env.load();
    check('off until asked: Turn on, and loading the board asks no permission, registers no worker, keeps no mark',
        said(np) === PRE + 'off' && np.$('bPushBtn').textContent === 'Turn on' && !np.$('bPushBtn').hidden && env.asked === 0 && env.registered.length === 0 && !local.has('chatq-push'), said(np));
    check('off is the bell alone to see, its words read out and the title', bell(np) === 'ic ic-bell:true,sr:null ' + PRE + 'off', bell(np));
    np.$('bPushBtn').fire('click');
    check('Turn on: the permission is asked inside the tap itself', env.asked === 1);
    await sent(np, 1);
    let a = acts(np)[0];
    check('then the worker, sw.js beside the page, never taken from the HTTP cache; and the key asked for: v 1, act push, op key, nonce, ts',
        env.registered.length === 1 && env.registered[0][0] === 'sw.js' && env.registered[0][1].updateViaCache === 'none' &&
        !!a && Object.keys(a.json).join() === 'v,act,op,nonce,ts' && a.json.v === 1 && a.json.op === 'key', a && a.text);
    check('meanwhile: waiting for the PC, in words, no button', np.$('bPushText').textContent === PRE + 'waiting for the PC' && np.$('bPushText').kids.length === 0 && np.$('bPushBtn').hidden, said(np));
    await answer(np, { key: KEY });
    await sent(np, 2);
    a = acts(np)[1];
    check('subscribed with that key, userVisibleOnly', env.made.length === 1 && env.made[0].userVisibleOnly === true && b64url(Buffer.from(env.made[0].applicationServerKey)) === KEY);
    check('and the subscription posted sealed: endpoint, p256dh and auth base64url without padding, a device name',
        !!a && Object.keys(a.json).join() === 'v,act,op,sub,name,nonce,ts' && a.json.op === 'sub' && Object.keys(a.json.sub).join() === 'endpoint,p256dh,auth' &&
        a.json.sub.endpoint === 'https://fcm.googleapis.com/fcm/send/e1' && a.json.sub.p256dh === KEY && /^[A-Za-z0-9_-]{22}$/.test(a.json.sub.auth) &&
        a.json.name === 'Android - Chrome 128' && np.posts.every((p) => p.o.body.indexOf('fcm.googleapis') < 0), a && a.text);
    await answer(np, { on: true });
    await waitFor(() => said(np) === PRE + 'on');
    check('the PC takes it: on, Turn off, and one line that Join or ntfy would ring too',
        np.$('bPushBtn').textContent === 'Turn off' && /Join or ntfy alerts for this phone can be turned off on the PC/.test(note(np)), note(np));
    const np2 = await env.load();
    await waitFor(() => said(np2) === PRE + 'on');
    check('a reload: still on, nothing asked again', said(np2) === PRE + 'on' && env.asked === 1 && acts(np2).length === 0, said(np2));
    np.$('bPushBtn').fire('click');
    await sent(np, 3);
    a = acts(np)[2];
    check('Turn off: unsubscribed here, and the PC told which address', env.dropped.join() === 'https://fcm.googleapis.com/fcm/send/e1' &&
        !!a && Object.keys(a.json).join() === 'v,act,op,endpoint,nonce,ts' && a.json.endpoint === 'https://fcm.googleapis.com/fcm/send/e1', a && a.text);
    await answer(np, { on: false });
    await waitFor(() => said(np) === PRE + 'off');
    check('and off, the mark gone', said(np) === PRE + 'off' && !local.has('chatq-push') && note(np) === '', note(np));

    env = pushEnv({ perm: 'granted' });
    np = await env.load();
    np.$('bPushBtn').fire('click');
    await sent(np, 1);
    await answer(np, { key: KEY });
    await sent(np, 2);
    await answer(np, { on: false, why: 'four phones have it already' });
    await waitFor(() => said(np) === PRE + 'off');
    check('the PC refuses: off, its words, and the subscription undone', note(np) === 'four phones have it already' && env.sub === null && env.dropped.length === 1 && !local.has('chatq-push'), note(np));

    env = pushEnv({ perm: 'granted' });
    np = await env.load();
    np.$('bPushBtn').fire('click');
    await sent(np, 1);
    await answer(np, { key: KEY });
    await sent(np, 2);
    clock += 46000;
    await np.run((ms) => ms === 4000);
    await waitFor(() => said(np) === PRE + 'off');
    check('no answer to the subscription: off, said, undone', /No answer from the PC/.test(note(np)) && env.sub === null && !local.has('chatq-push'), note(np));

    env = pushEnv({ perm: 'granted' });
    np = await env.load();
    np.$('bPushBtn').fire('click');
    await sent(np, 1);
    await answer(np, { key: b64url(Buffer.from(bytes(64, 4))) });
    await waitFor(() => said(np) === PRE + 'off');
    check('a key that is not 65 bytes starting 4: nothing subscribed', env.made.length === 0 && /no usable key/.test(note(np)), note(np));

    env = pushEnv({ broken: true });
    np = await env.load();
    np.$('bPushBtn').fire('click');
    await waitFor(() => said(np) === PRE + 'off' && note(np) !== '');
    check('a worker the browser will not start: said, nothing sent, the board still there', /worker/.test(note(np)) && acts(np).length === 0 && np.board(), note(np));

    let prompted = 0, held = false;
    np = await pushEnv().load();
    check('no install line until the browser offers one', np.$('bInstall').hidden);
    np.fire('beforeinstallprompt', { preventDefault() { held = true; }, prompt() { prompted++; } });
    const offered = !np.$('bInstall').hidden;
    np.$('bInstall').fire('click');
    check('offered: one line, a tap asks the browser, then it goes', held && offered && prompted === 1 && np.$('bInstall').hidden);

    local.clear();
    store.clear();
    dbs.clear();
    np = await pushEnv({ standalone: true }).load();
    check('the installed app, not paired: a place to paste the pairing link', np.cardKind() === 'unpaired' && !np.$('paste').hidden);
    np.$('pasteLink').value = 'https://example.invalid/reply.html#v=2&a=abcdefgh23&e=done';
    np.$('pasteGo').fire('click');
    check('anything but a pairing link is turned down', np.$('cardStatusText').textContent === 'That is not a pairing link.' && np.loc.hash === '');
    const pasted = pairFrag({});
    np.$('pasteLink').value = 'https://example.invalid/reply.html' + pasted;
    np.$('pasteGo').fire('click');
    np.go(np.loc.hash);
    await waitFor(() => np.cardKind() === 'pair');
    check('a pasted pairing link opens as a tapped one: the card, Pair, nothing sent', np.loc.hash === pasted && np.$('paste').hidden && np.posts.length === 0);
    np = await load('', {});
    check('in a browser tab there is no paste box', np.cardKind() === 'unpaired' && np.$('paste').hidden);
}
