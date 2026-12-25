// Opens what chatq-send sealed with docs/reply.html's own code:
// each whole answer with ChatqBoard.openDown and
// each permit card with ChatqCrypto.openCard, the page's crypto, logic and
// board blocks lifted out as tests/wire-vectors.js lifts them and run under
// Node's webcrypto and DecompressionStream. The file is the Rust test
// seal_out's, as for tests/send-seal-check.ps1:
//
//     cargo test --manifest-path native/crates/chatq-send/Cargo.toml --test send_seal_out
//     node tests/send-seal-page-check.js native/crates/chatq-send/target/tmp/send-seal-out.json
//
// The exit code is the number of failures.
const fs = require('fs');
const path = require('path');
const nodeCrypto = require('crypto');
const { markedBlock } = require(path.join(__dirname, 'page-kit.js'));
const webcrypto = globalThis.crypto || nodeCrypto.webcrypto;

const html = fs.readFileSync(path.join(__dirname, '..', 'docs', 'reply.html'), 'utf8');
const blocks = ['crypto', 'logic', 'board'].map((n) => {
    const b = markedBlock(html, n);
    if (b === null) throw new Error('docs/reply.html: no chatq-' + n + ' block');
    return b;
});
const page = new Function('crypto', 'TextEncoder', 'btoa', 'atob', 'URL', 'DecompressionStream',
    blocks.join('\n') + '\nreturn { C: ChatqCrypto, B: ChatqBoard };')(webcrypto, TextEncoder, btoa, atob, URL, DecompressionStream);

const file = process.argv[2];
if (!file) {
    console.error('usage: node tests/send-seal-page-check.js <send-seal-out.json>');
    process.exit(2);
}
const entries = JSON.parse(fs.readFileSync(file, 'utf8'));

(async () => {
    let failed = 0;
    let n = 0;
    for (const e of entries) {
        n++;
        const d = Uint8Array.from(Buffer.from(e.d, 'hex'));
        let ok = false;
        let why = 'did not open';
        try {
            if (e.kind === 'down') {
                const r = await page.B.openDown(d, e.message, e.id);
                ok = r.ok && JSON.stringify(r.payload) === JSON.stringify(JSON.parse(e.plaintext));
                if (!r.ok) why = r.why;
                else if (!ok) why = 'the payload differs';
            } else {
                const o = await page.C.openCard(d, e.id, e.message);
                ok = !!o && JSON.stringify(o) === JSON.stringify(JSON.parse(e.plaintext));
                if (o && !ok) why = 'the card differs';
            }
        } catch (x) {
            why = String(x && x.stack || x);
        }
        console.log((ok ? '  ok    ' : '  FAIL  ') + '#' + n + ' ' + e.kind + ' ' + e.id + ' (' + e.message.length + ' chars)' + (ok ? '' : ' - ' + why));
        if (!ok) failed++;
    }
    if (n === 0) {
        console.log('  FAIL  nothing to check in the file');
        failed++;
    }
    console.log((n - failed) + ' of ' + n + ' opened');
    process.exit(failed);
})();
