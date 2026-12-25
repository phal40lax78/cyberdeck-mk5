// Checks that docs/testing-by-hand.md holds only what a person must still do
// (its "What stays here"):
//  - no step says "By hand: nothing": a step the scripts hold in full is cut,
//    its number kept as "Gone: ..." where the number may be cited
//  - a section that says steps have passed says "Again when: ..." too, the
//    change that makes them worth another run
//  - a script that a "Script:" or a "Gone:" names is there, and defines the
//    scenarios named with it
// Reads only. The exit code is 1 when any check fails, else 0.
//
//     node tests/byhand-check.js
//
// What it cannot see: a step some test holds in full without the step saying
// so, a pass told in other words than PASSED reads, and a passed step in a
// section whose "Again when:" is about another.
'use strict';
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const DOC = 'docs/testing-by-hand.md';
// where a script named by its bare file name is
const FOLDERS = ['tests/live/', 'tests/m9/', 'tests/setup/'];
// a scenario's name: chip-delay.1, open-native.a, panel-card.real, L-one-window
const SCENARIO = /^(?:[a-z][a-z0-9-]*)?\.(?:\d+|[a-z]|real|wheel-[a-z])$|^L-[\w-]+$/;

// "nothing beyond a real restart" leaves something, and is no match
const NOTHING = /By hand:\s+(?:nothing|none)(?:\s+more)?\s*(?:[.;,]|$)/i;
const PASSED = /\bhave\s+passed\b|\bseen\s+to\s+pass\b|\bpassed\s+once\b/i;
const AGAIN = /\bAgain when:\s+\S/;

// Whether a script defines a scenario, as the tests/live scripts write them:
// $sc['chip-delay.1'] = @{ ... }, Add-ConsoleScenario 'smoke.1', page-live.js's
// sc('phone-board.1', and tests/m9's Check 'L-one-window: ...'. A key may hold a
// variable: one set to a plain string in the file is put in, and another
// ("open-native.$letter") stands for any key of the file's own tables.
function definer(text) {
    const ids = new Set(), open = [];
    const vars = new Map([...text.matchAll(/\$(?:script:)?(\w+)\s*=\s*'([^'\r\n]*)'/g)].map(m => [m[1], m[2]]));
    for (const m of text.matchAll(/\[\s*(?:'([^'\r\n]+)'|"([^"\r\n]+)")\s*\]\s*=\s*@\{/g)) {
        if (m[1]) { ids.add(m[1]); continue; }
        const key = m[2].replace(/\$(?:script:)?(\w+)/g, (all, v) => (vars.has(v) ? vars.get(v) : all));
        const v = /^([^$]*)\$\w+$/.exec(key);
        if (v) open.push(v[1]); else ids.add(key);
    }
    for (const m of text.matchAll(/^\s*(?:Add-ConsoleScenario |sc\()'([^'\r\n]+)'/gm)) ids.add(m[1]);
    for (const m of text.matchAll(/\bCheck '([\w.-]+):/g)) ids.add(m[1]);
    return id => ids.has(id) || open.some(p => id.startsWith(p) && ids.has(id.slice(p.length)));
}

// the doc's sections by its ## and ### headings, each with its first line's number
function sections(text) {
    const out = [{ title: '(top)', line: 1, lines: [] }];
    text.split(/\r?\n/).forEach((l, i) => {
        const h = /^#{2,3} (.*)$/.exec(l);
        if (h) out.push({ title: h[1], line: i + 1, lines: [] });
        else out[out.length - 1].lines.push(l);
    });
    return out;
}

// What a "Script:" or "Gone:" part names, up to the next part or numbered step:
// a file, then its scenarios (`.2` after `keys.1` is `keys.2`), before the
// " - " that starts its words; the same again after a
// ";" with a " - " of its own. Switches and other quoted words are passed over,
// and so is a part that names no file (S69's cases of its own rig).
function scriptRefs(body) {
    const refs = [];
    for (const m of body.matchAll(/\b(?:Script|Gone): ([\s\S]*?)(?=\bScript: |\bBy hand:|\n\s*\n|\n\s*\d+\. |$)/g)) {
        const part = m[1].replace(/\s+/g, ' ');
        const heads = [part.split(' - ')[0]];
        for (const h of part.matchAll(/; ((?:`[^`]+`(?:, | and |, and )?)+) - /g)) heads.push(h[1]);
        let ref = null, last = '';
        for (const t of heads.flatMap(h => [...h.matchAll(/`([^`]+)`/g)]).flatMap(x => x[1].split(' '))) {
            if (/\.(ps1|js|py)$/.test(t)) {
                ref = { at: m.index, file: t, ids: [] };
                refs.push(ref);
            } else if (ref && SCENARIO.test(t)) {
                last = t[0] === '.' ? last.replace(/\.[^.]*$/, '') + t : t;
                ref.ids.push(last);
            }
        }
    }
    return refs;
}

// read(rel) gives a file's text, or null where there is none
function problems(text, read) {
    const out = [];
    const known = new Map();
    const definesOf = f => {
        if (!known.has(f)) {
            const t = (f.includes('/') ? [f] : FOLDERS.map(d => d + f)).map(read).find(x => x !== null);
            known.set(f, t === undefined ? null : definer(t));
        }
        return known.get(f);
    };
    for (const s of sections(text)) {
        if (s.title === '(top)' || s.title === 'What stays here') continue; // the rules, which quote the words
        const body = s.lines.join('\n');
        const lineAt = i => s.line + body.slice(0, i).split('\n').length;
        for (const m of body.matchAll(new RegExp(NOTHING.source, 'gim'))) {
            out.push({ rule: 'nothing', line: lineAt(m.index), what: `"${s.title}": a step with nothing left by hand` });
        }
        const p = PASSED.exec(body);
        if (p && !AGAIN.test(body)) {
            out.push({ rule: 'passed', line: lineAt(p.index), what: `"${s.title}": steps passed, and no "Again when:"` });
        }
        for (const r of scriptRefs(body)) {
            const line = lineAt(r.at);
            const defines = definesOf(r.file);
            if (defines === null) { out.push({ rule: 'script', line, what: `"${s.title}": no script ${r.file}` }); continue; }
            for (const id of r.ids) if (!defines(id)) out.push({ rule: 'script', line, what: `"${s.title}": ${r.file} defines no ${id}` });
        }
    }
    return out;
}

// ---------------------------------------------------------------- run

let failed = 0, passed = 0;
function check(name, ok, detail) {
    if (ok) { passed++; console.log(`  ok    ${name}`); return; }
    failed++;
    console.log(`  FAIL  ${name}${detail ? '\n' + detail : ''}`);
}

const LIVE_FAKE = { 'tests/live/a.ps1': "$sc['one.1'] = @{ What = 'x' }\n$sc['one.2'] = @{ What = 'y' }\n# 'one.3' is only named here\n$G = 'grp'\n$sc[\"$G.1\"] = @{ }\n$cases['a'] = @{ }\n$sc[\"open.$letter\"] = @{ }", 'tests/live/b.js': "sc('page.1', [1], 'x')", 'tests/m9/c.ps1': "    Check 'L-one: it holds' (" };
const rules = body => problems('# T\n\nBy hand: nothing.\n\n### S\n\n' + body, f => (f in LIVE_FAKE ? LIVE_FAKE[f] : null)).map(p => p.rule).join(' ');
const self = (name, body, want) => { const got = rules(body); check(`self: ${name}`, got === want, `        got "${got}", want "${want}"`); };
self('"By hand: nothing more." is found, and the words above the first section are not', '1. A.\n   By hand: nothing more.\n', 'nothing');
self('"nothing;" and a wrapped "nothing" are found', 'By hand: nothing; done.\n\nBy hand:\nnothing.\n', 'nothing nothing');
self('"nothing beyond the real box" leaves something', 'By hand: nothing beyond the real box.\n', '');
self('a pass with no trigger is found, wrapped or not', 'Steps 1 to 3 have\npassed.\n', 'passed');
self('a pass with its trigger is no problem', 'Steps 1 to 3 have passed. Again when: a new CLI.\n', '');
self('"the reset has passed" is no pass', 'Wait till the reset has passed.\n', '');
self('a script and its scenarios resolve, two before the dash, one after a semicolon', 'Script: `a.ps1` `one.1` and\n`one.2` - x; `one.1` - y.\n', '');
self('a scenario only named in a comment is not defined', 'Script: `a.ps1` `one.3` - x.\n', 'script');
self('one missing after a semicolon is found', 'Script: `a.ps1` `one.1` - x; `no.1` - y.\n', 'script');
self('a missing script file is found', 'Script: `z.ps1` `one.1` - x.\n', 'script');
self('a Script: with no file is passed over', 'Script: `twin-auth`.\n', '');
self('switches and other quoted words are no scenario', 'Script: `a.ps1` `one.1` with `-Real`, `card.json` and `gh` - x.\n', '');
self('keys with a variable resolve by its string, or by the file\'s own tables', 'Script: `a.ps1` `grp.1` and `open.a` - x.\n', '');
self('a table\'s missing key is found', 'Script: `a.ps1` `open.z` - x.\n', 'script');
self('".2" goes on from the name before, and a second file follows in one part', 'Script: `a.ps1` `one.1` and `.2`, `b.js` `page.1`.\n', '');
self('a file and its scenario in one code span, and a file given by its path', 'Script: `b.js page.1` - x.\nScript: `tests/m9/c.ps1` `L-one` - y.\nScript: `c.ps1` `L-one` - y.\n', '');
self('a Gone: naming no such scenario is found, and one naming none is passed over', '1. Gone: `a.ps1` `no.1` holds it.\n2. Gone: it is no more.\n', 'script');
self('a part ends at the next numbered step', '1. Gone: `a.ps1` `one.1` holds it.\n2. Look at `no.1`.\n', '');
self('a file named in the words is no scenario', 'Script: `a.ps1` `one.1` - reads `overlay.json`.\n', '');

const text = fs.readFileSync(path.join(ROOT, DOC), 'utf8');
const found = problems(text, f => { try { return fs.readFileSync(path.join(ROOT, f), 'utf8'); } catch (e) { return null; } });
const list = rule => found.filter(p => p.rule === rule).map(p => `        ${DOC}, line ${p.line}, ${p.what}`).join('\n');
const names = scriptRefs(text).reduce((n, r) => n + r.ids.length, 0);
check('no step has nothing left by hand', !list('nothing'), list('nothing'));
check('every section with passed steps says when to run them again', !list('passed'), list('passed'));
check(`every Script: and Gone: names a scenario its file defines (${names} names)`, names > 0 && !list('script'), list('script'));

console.log(`\n  ${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
