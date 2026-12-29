// Checks that the citations in the repo's docs and code still resolve: title
// cites (DEFERRED.md "A heading"), section cites (SPEC 3.6, maintenance-spec 9),
// step ids (TESTING.md S59), markdown links, symbol links
// ([Invoke-ChatqWatchLoop](src/watcher.ps1)) and the banned line-anchor link.
// Docs and code cite each other by title and number, so cutting, renaming or
// renumbering a doc leaves cites behind that point at nothing; this names them.
// Reads only; no network. Needs git on PATH (it lists the files).
//
//     node tests/cites-check.js              the check
//     node tests/cites-check.js --list       every cite parsed, one per line
//     node tests/cites-check.js --write-known  rewrite tests/cites-known.txt
//
// tests/cites-known.txt lists the cites that were already dangling when the
// check was made. The check fails on a dangling cite that is not listed, and on
// a listed entry that no longer dangles, so the list can only shrink. A line added
// to it is a debt taken on and wants a reviewer's eye: --write-known blesses
// whatever dangles at that moment, so never run it to make a failure go away.
// The exit code is 1 when any check fails, else 0. The time printed at the end
// assumes a quiet machine; most of it is git listing the files.
//
// tests/cites-deleted.txt lists what was deleted from src/: "file<TAB>name" for a
// function, "file<TAB>-" for a whole file. A symbol link to a listed name, or a
// link to a listed file, resolves, so the docs that name the old PowerShell need
// no edit at the deletion itself. A listed name still defined in its file, or a
// listed file still there, fails.
//
// What it cannot see, so a reorganisation does not lean on it for these:
//  - A section cite resolves when its number is a heading of the doc; the text after
//    the number is not compared. Renumbering that only shifts numbers up (insert a
//    section, bump the rest) leaves every old number still a heading, so it passes.
//  - A title resolves when it equals a heading, a bold or italic lead-in, or the
//    leading phrase of either up to a comma or a colon, without
//    its trailing "(...)" tag, its first letter in either case. Failing that, a cite of
//    two words or more resolves when it opens a block of the doc: a heading, a lead-in
//    (with or without its "Label: "), a paragraph, a list item or a table cell, ending
//    at a word. So a rewording that keeps the opening words still resolves, and a title
//    that two headings share resolves while either stays.
//  - A symbol link resolves when the name is defined (not just used) in the target
//    file, and each owner before it is a module of the file's path (crate folder,
//    folders under src/, file stem), a type defined there, or a type it has an impl for.
//    A name moved to another file fails; a name defined twice passes.
//  - A file exists when git lists it (tracked, or untracked and not ignored) and it is
//    on disk, so a file git ignores resolves nothing. Case is git's.
//  - A cite of a design-repo doc (OUT_OF_REPO_DOCS), or of a doc after another project's
//    possessive ("AS-BW's DEFERRED.md"), is not checked and not counted.
//  - A cite wrapped inside a PowerShell <# #> block or an HTML comment keeps its
//    line breaks, and the grammar's gaps take one break.
'use strict';
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const ROOT = path.resolve(__dirname, '..');
const KNOWN_FILE = 'tests/cites-known.txt';
const GONE_FILE = 'tests/cites-deleted.txt';

// ---------------------------------------------------------------- scope

// Never a cite SOURCE. A trailing slash is a folder prefix, else an exact path.
// (They can still be cite TARGETS: CHANGELOG.md and vendor/README.md are cited.)
const NOT_SOURCE = [
    'CHANGELOG.md',               // history: it may cite what is gone
    'native/vectors/',            // captured vector data, not prose
    'tests/fixtures/',            // captured service responses, not prose
    'tests/vectors/oracle/',      // frozen copies of the old implementation
    'native/overlay/vendor/',     // vendored crates: third-party
    'device/lib/',                // vendored Arduino libraries: third-party
    'design/',                    // a separate private repo
    'data/',                      // runtime data
    'extension/payload/',         // build output
    KNOWN_FILE,                   // it quotes the cites it lists
    GONE_FILE,
    'tests/cites-check.js'        // its fixtures are cites on purpose
];
const TEXT_EXT = ['md', 'rs', 'ps1', 'psm1', 'js', 'py', 'slint', 'toml', 'yml', 'yaml', 'sh', 'html'];
const CODE_EXT = ['rs', 'ps1', 'psm1', 'js', 'py', 'slint', 'toml', 'sh'];

const extOf = rel => { const m = /\.([A-Za-z0-9]+)$/.exec(rel); return m ? m[1].toLowerCase() : ''; };
const baseOf = rel => rel.slice(rel.lastIndexOf('/') + 1);
const dirOf = rel => (rel.lastIndexOf('/') < 0 ? '' : rel.slice(0, rel.lastIndexOf('/')));

function isSource(rel) {
    if (TEXT_EXT.indexOf(extOf(rel)) < 0) return false;
    if (/(^|\/)(node_modules|target)\//.test(rel)) return false;
    return !NOT_SOURCE.some(p => (p.endsWith('/') ? rel.startsWith(p) : rel === p));
}

// ---------------------------------------------------------------- repo views

// A repo is { files: Set of live paths, exists(rel), isFile(rel), read(rel) }.
// Existence comes from git's listing and never from the disk alone: a file git
// ignores exists on this PC only, and a cite of it would dangle on a checkout. The
// disk is asked only whether a listed name is still there. Git's paths are
// case-exact, so a link whose case is wrong is not in the listing (fs.existsSync
// says yes to it on Windows and macOS). A name is compared in NFC: macOS lists a
// composed name decomposed, git lists it as committed.
function realRepo(root) {
    let listed;
    try {
        listed = cp.execFileSync('git', ['-C', root, 'ls-files', '-co', '--exclude-standard', '-z'],
            { maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] }).toString('utf8').split('\0').filter(Boolean);
    } catch (e) {
        console.error('  cites-check needs git on PATH and a git checkout to list the files');
        process.exit(1);
    }
    return listedRepo(root, listed);
}

// the repo view of a listing of names under root
function listedRepo(root, listed) {
    // in the index but deleted on disk: not live. The name as listed is kept for reading.
    const onDisk = new Map();
    for (const n of listed) if (fs.existsSync(path.join(root, n))) onDisk.set(n.normalize('NFC'), n);
    const files = new Set(onDisk.keys());
    const dirs = new Set(['']);
    for (const f of files) { let d = dirOf(f); while (d && !dirs.has(d)) { dirs.add(d); d = dirOf(d); } }
    const exists = rel => { const r = rel.normalize('NFC'); return files.has(r) || dirs.has(r); };
    const isFile = rel => files.has(rel.normalize('NFC'));
    // a file removed since the listing reads as empty
    const read = rel => { try { return fs.readFileSync(path.join(root, onDisk.get(rel.normalize('NFC')) || rel), 'utf8'); } catch (e) { return ''; } };
    return { files, exists, isFile, read };
}

function fakeRepo(map) {
    const files = new Set(Object.keys(map));
    const dirs = new Set(['']);
    for (const f of files) { let d = dirOf(f); while (d) { dirs.add(d); d = dirOf(d); } }
    return {
        files,
        exists: rel => files.has(rel) || dirs.has(rel),
        isFile: rel => files.has(rel),
        read: rel => map[rel]
    };
}

// ---------------------------------------------------------------- targets

const stripBom = s => s.replace(/^\uFEFF/, '');

// text of a heading as a person reads it: links reduced to their text, code
// ticks and bold marks dropped, whitespace collapsed
const plainHeading = raw => raw
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/`/g, '').replace(/\*+/g, '')
    .replace(/\s+/g, ' ').trim();

// GitHub's anchor for a heading, before the -1, -2 suffix of a repeat
const slugOf = raw => plainHeading(raw).toLowerCase().replace(/[^\p{L}\p{N}\p{M}_\- ]/gu, '').replace(/ /g, '-');

// The lines of a doc that are text: not inside a code fence and not inside an HTML
// comment (a heading in either is no target). One walk for the heading index and
// the step ids, so the two agree on what is live.
function liveLines(text, fn) {
    let fence = null;
    let comment = false;
    for (const raw of stripBom(text).split(/\r?\n/)) {
        let line = raw;
        if (!fence) {
            if (comment) {
                const e = line.indexOf('-->');
                if (e < 0) continue;
                comment = false;
                line = line.slice(e + 3);
            }
            // by indexOf, not a lazy regex: many "<!--" and no "-->" on one line must stay linear
            let kept = '';
            for (let i = 0; ; ) {
                const o = line.indexOf('<!--', i);
                if (o < 0) { kept += line.slice(i); break; }
                kept += line.slice(i, o);
                const e = line.indexOf('-->', o + 4);
                if (e < 0) { comment = true; break; }
                i = e + 3;
            }
            line = kept;
        }
        const f = /^\s*(`{3,}|~{3,})(.*)$/.exec(line);
        if (fence) {
            if (f && f[1][0] === fence[0] && f[1].length >= fence.length && f[2].trim() === '') fence = null;
            continue;
        }
        if (f) { fence = f[1]; continue; }
        fn(line);
    }
}

// The docs title a paragraph or a bullet by a bold (or italic) lead-in, "**The
// phone** (H5, ...)", "- **Native verbs (1.1.3).** ...", "- *What it leaves out:*",
// and cite it as they cite a heading. The lead's own text, minus a closing "." or ":".
const LEAD_RE = /^\s*(?:(?:[-+]|\*(?=\s)|\d+[.)])\s+)?(?:\*\*(.+?)\*\*|\*(?!\*)([^*]+?)\*(?!\*))/;

// A line longer than this in a doc is no prose (a pasted blob): the scans that can
// backtrack on a long unterminated run (links, code spans, anchors, headings) skip it.
const MAX_MD_LINE = 20000;
// no heading is this long
const MAX_HEADING = 2000;

// The text of an ATX heading line, or null. The cheap test comes first, and the
// closing run of "#" is cut by hand: a regex for it backtracks on a long run of
// spaces or hashes.
function headingOf(line) {
    const t = line.trim();
    if (t[0] !== '#' || t.length > MAX_HEADING || !/^ {0,3}#/.test(line)) return null;
    const m = /^#{1,6}[ \t]+(.*)$/.exec(t);
    if (!m) return null;
    let s = m[1];
    let i = s.length;
    while (i > 0 && s[i - 1] === '#') i--;
    if (i > 0 && i < s.length && (s[i - 1] === ' ' || s[i - 1] === '\t')) s = s.slice(0, i).replace(/[ \t]+$/, '');
    return [t, s];
}

// headings and leads of one doc
function indexDoc(text) {
    const titles = new Set();
    const nums = new Set();
    const slugs = new Set();
    const seen = new Map();
    liveLines(text, line => {
        if (line.length > MAX_MD_LINE) return;
        // an explicit anchor, <a id="x"></a>, is a target as a heading is
        const a = /<a\s+(?:id|name)="([^"]+)"/g;
        for (let am; (am = a.exec(line)); ) slugs.add(am[1].toLowerCase());
        const m = headingOf(line);
        if (!m) {
            const lead = LEAD_RE.exec(line);
            if (lead) for (const v of shortForms(plainHeading(lead[1] || lead[2]).replace(/[.:]+$/, ''))) titles.add(v);
            return;
        }
        const title = plainHeading(m[1]);
        const n = /^(\d+(?:\.\d+){0,3})\.?(?:\s+(.*))?$/.exec(title);
        // a cite may leave the number off
        const forms = [title];
        if (n) { nums.add(n[1]); if (n[2]) forms.push(n[2]); }
        for (const f of forms) for (const v of shortForms(f)) titles.add(v);
        let slug = slugOf(m[1]);
        const k = seen.get(slug) || 0;
        seen.set(slug, k + 1);
        slugs.add(k ? slug + '-' + k : slug);
    });
    return { titles: Array.from(titles).sort((a, b) => b.length - a.length), nums, slugs };
}

// The ways a heading is cited. TESTING.md ends its headings in a tag, "(1.4.5,
// Tier 0)" or "(S35)", and a cite drops the tag or stops at a comma or a colon
// ("Maintenance: step 2" for "Maintenance: step 2, Export and Import (1.4.5, Tier
// 0)"; "Run it for real" for "Run it for real: gemini"). So a heading is cited by
// itself, by its leading phrase up to a comma or colon, each without its trailing
// parentheses. That is deliberately loose: a rewording that keeps the leading phrase
// still resolves, and a plain prefix that stops mid-phrase does not.
function shortForms(title) {
    const out = new Set();
    // a lead-in of nothing but marks ("** **") has no title
    if (!title) return out;
    // a cite in mid-sentence lowers the first letter, so either case of it is the title
    const put = s => { out.add(s); out.add(s[0].toLowerCase() + s.slice(1)); out.add(s[0].toUpperCase() + s.slice(1)); };
    const add = s => {
        put(s);
        for (let m; (m = /^(.*\S)\s*\([^()]*\)$/.exec(s)); ) { s = m[1]; put(s); }
    };
    add(title);
    // a leading phrase may be one word: SPEC 3.6 "Ops" is how the lead-in "Ops, each a ..." is cited
    for (const m of title.matchAll(/[,:] /g)) if (m.index > 0) add(title.slice(0, m.index));
    return out;
}

const twoWords = s => /\S\s+\S/.test(s.trim());

// The second way a title is cited, tried only when no heading or lead-in (nor its leading
// phrase) is the title: the opening words of a block of the doc. People quote how a
// heading or a lead-in begins without a comma there ("The README's panel frame" for
// "The README's panel frame is no longer drawn"), the first words of a paragraph, a list
// item or a table cell ("After a send" for a row that starts "After a send:"), or a lead-in
// without its label ("a job that waits ..." for "**Fixed: a job that waits ...**").
// One pass over a doc gives the start of each block, outside code fences and HTML
// comments, with inline markup dropped and its first letter lowered. A paragraph or an
// item is read whole across its wrapped lines, as a cite is.
function blockStarts(text) {
    const out = [];
    const put = raw => {
        const t = plainHeading(raw);
        if (t) out.push(t[0].toLowerCase() + t.slice(1));
    };
    let cur = null;
    const flush = () => {
        if (!cur) return;
        const item = /^(?:[-+*]|\d+[.)])\s+(.*)$/.exec(cur);
        put(item ? item[1] : cur);
        const lead = LEAD_RE.exec(cur);
        if (lead) {
            const t = plainHeading(lead[1] || lead[2]).replace(/[.:]+$/, '');
            put(t);
            const c = t.indexOf(': ');
            if (c > 0 && c <= 40) put(t.slice(c + 2));
        }
        cur = null;
    };
    liveLines(text, line => {
        if (!line.trim() || line.length > MAX_MD_LINE) { flush(); return; }
        const h = headingOf(line);
        if (h) {
            flush();
            const title = plainHeading(h[1]);
            put(title);
            const n = /^\d+(?:\.\d+){0,3}\.?\s+(.*)$/.exec(title);
            if (n) put(n[1]);
            return;
        }
        const body = line.replace(/^\s*(?:>\s?)*/, '');
        const row = /^\|(.*)$/.exec(body);
        if (row) {
            flush();
            for (const cell of row[1].split('|')) if (/[^\s:-]/.test(cell)) put(cell);
        } else if (!cur || /^(?:[-+*]|\d+[.)])\s/.test(body)) {
            flush();
            cur = body;
        } else if (cur.length < 600) {
            cur += ' ' + body.trim();
        }
    });
    flush();
    return out;
}

// does a cite of two words or more open one of the blocks
function opensBlock(blocks, cite) {
    const c = plainHeading(cite);
    if (!twoWords(c)) return false;
    const w = c[0].toLowerCase() + c.slice(1);
    const edge = !/\w/.test(w[w.length - 1]);
    return blocks.some(b => b.startsWith(w) && (edge || b.length === w.length || !/\w/.test(b[w.length])));
}

// step ids a doc defines: TESTING.md writes them as a bold lead-in at the head of a
// bullet or paragraph, a heading with "(S59)" or ", M9a" in it or "S58, ..." at its
// head, or a table row; any one shape defines it. A bold id in mid-sentence is a
// mention, not a definition.
function stepIds(text) {
    const ids = new Set();
    const ID = '[A-Z]{1,2}\\d+[a-z]?';
    const lead = new RegExp('^\\s*(?:(?:[-+]|\\*(?=\\s)|\\d+[.)])\\s+|\\|\\s*)?\\*\\*(' + ID + ')\\b');
    liveLines(text, line => {
        let m = lead.exec(line);
        if (m) ids.add(m[1]);
        if (/^#+\s/.test(line)) {
            const tail = new RegExp('[(,]\\s*(' + ID + ')(?=[,)\\s]|$)', 'g');
            while ((m = tail.exec(line))) ids.add(m[1]);
            m = new RegExp('^#+\\s+(' + ID + ')\\b').exec(line);
            if (m) ids.add(m[1]);
        }
        m = new RegExp('^\\|\\s*(' + ID + ')\\s*\\|').exec(line);
        if (m) ids.add(m[1]);
    });
    return ids;
}

function makeCtx(repo) {
    const gone = parseGone(repo.files.has(GONE_FILE) || repo.isFile(GONE_FILE) ? repo.read(GONE_FILE) : '');
    const docs = new Map();
    const steps = new Map();
    const texts = new Map();
    const byBase = new Map();
    for (const f of repo.files) {
        if (extOf(f) !== 'md') continue;
        const b = baseOf(f);
        if (!byBase.has(b)) byBase.set(b, []);
        byBase.get(b).push(f);
    }
    // one read per file, for the scan and for the targets that are read again
    const text = rel => {
        if (!texts.has(rel)) texts.set(rel, repo.files.has(rel) || repo.isFile(rel) ? repo.read(rel) : null);
        return texts.get(rel);
    };
    const defsOf = new Map();
    const implsOf = new Map();
    const blocksOf = new Map();
    return {
        repo, byBase, text,
        gone,
        blocks: rel => { if (!blocksOf.has(rel)) blocksOf.set(rel, blockStarts(text(rel) || '')); return blocksOf.get(rel); },
        impls: rel => { if (!implsOf.has(rel)) implsOf.set(rel, extOf(rel) === 'rs' ? implTypes(text(rel) || '') : new Set()); return implsOf.get(rel); },
        defs: rel => { if (!defsOf.has(rel)) defsOf.set(rel, definedNames(extOf(rel), text(rel) || '')); return defsOf.get(rel); },
        doc: rel => { if (!docs.has(rel)) docs.set(rel, indexDoc(text(rel) || '')); return docs.get(rel); },
        steps: rel => { if (!steps.has(rel)) steps.set(rel, stepIds(text(rel) || '')); return steps.get(rel); }
    };
}

// ---------------------------------------------------------------- grammar

// One required or optional gap: spaces, or one line break (a wrapped comment).
const WS = String.raw`(?:[ \t]*\n[ \t]*|[ \t]+)`;
const WS0 = String.raw`(?:[ \t]*\n[ \t]*|[ \t]*)`;
const SECT = '\u00a7';
const LB = String.raw`(?<![\w./-])`;
const PATHMD = String.raw`(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]+\.md`;
const STEM = String.raw`(?:docs/)?[a-z0-9]+(?:-[a-z0-9]+)*-spec`;
const DOCTOK = `(?:${PATHMD}|${STEM}|SPEC|[Ss]pec)`;
// Two digits at most for the first part (so 2026 is no section), three levels,
// and no further ".digit" (so a version 1.2.3.4 is no section).
const NUM = String.raw`\d{1,2}(?:\.\d+){0,2}(?!\.?\d)`;

// The quote that opens a title: straight or curly, double or single. The closer is
// the matching one, either style; a heading may hold the apostrophe or the quote
// itself, so a title is found by asking which heading plus a closer starts the text.
// A single quote opens a title only after a space, a bracket or a comma, and not as
// the possessive's apostrophe ("README's panel").
const QUOTE_OPEN = '(?:["\u201c]|(?<=[\\s(,:])[\'\u2018](?!s\\b))';
const CLOSERS = { '"': ['"', '\u201d'], '\u201c': ['\u201d', '"'], "'": ["'", '\u2019'], '\u2018': ['\u2019', "'"] };
// <doc>[ n.m][, 's][,|:] ["]: the title cite's lead. Group 1 is the doc as written,
// 2 a possessive, 3 the opening quote. A bare SPEC or README is a doc here as well.
const TITLE_RE = new RegExp(`${LB}(${PATHMD}|${STEM}|DEFERRED|FUTURE_WORK|TESTING|README|SPEC)(?!\\w)('s)?[,:]?`
    + `(?:${WS}(?:${SECT}${WS0}|sections?${WS})?${NUM})?${WS0}[,:]?${WS0}\\(?(?:\\\\|\`)?(${QUOTE_OPEN})(?=\\S)`, 'g');
// the next title of a list that names the doc once: , "B"  and "B"  (then "B")
const TITLE_MORE_RE = new RegExp(`^\\s*(?:[,;]\\s*(?:\\(?(?:and|or|then)\\s+)?|\\(?(?:and|or|then)\\s+)(${QUOTE_OPEN})`);
// <doc> [section|\u00a7] N. Group 2 is the comma, if one stood between doc and number.
const SECTION_RE = new RegExp(`${LB}(${DOCTOK})(?:'s)?(,)?${WS}(?:(?:${SECT}|sections?)${WS0})?(${NUM})`, 'g');
// N of <doc>
const NUM_OF_RE = new RegExp(`(?<![\\w.])(\\d{1,2}\\.\\d+(?:\\.\\d+)?)(?!\\.?\\d)${WS}of${WS}(${DOCTOK})`, 'g');
// A bare "\u00a7N" in a spec's own text. Group 1 is the number.
const SELF_RE = new RegExp(`(?<!\\w)${SECT}{1,2}${WS0}(${NUM})`, 'g');
// the rest of a list: ", 4.2", ", and 4.2", " or 4.2", ", \u00a74.2", " D2, 3.1", " to 3.5"
// ("to" only before a dotted number: "SPEC 3 to 4 weeks" is no list)
const DOTNUM = String.raw`\d{1,2}(?:\.\d+){1,2}(?!\.?\d)`;
const MORE_RE = new RegExp(`^(?:${WS}[A-Z]{1,2}\\d+[a-z]?)?(?:(?:,${WS0}(?:(?:and|or)${WS})?|${WS}(?:and|or)${WS})${SECT}?(${NUM})|${WS}to${WS}${SECT}?(${DOTNUM}))`);
const STEPID = '[A-Z]{1,2}\\d+[a-z]?';
const STEP_RE = new RegExp(`${LB}TESTING(?:\\.md)?(?:'s)?[,:]?${WS}(?:steps?${WS})?\\(?(${STEPID})(?!\\w)`, 'g');
// "S24 in TESTING", "S46 (TESTING.md"
const STEP_REV_RE = new RegExp(`(?<![\\w.-])(${STEPID})(?!\\w)${WS}(?:(?:in|of)${WS}\\(?|\\()TESTING`, 'g');
// the rest of a step list: ", S72", " and S71"
const STEP_MORE_RE = new RegExp(`^(?:,${WS0}(?:(?:and|or)${WS})?|${WS}(?:and|or)${WS})(${STEPID})(?!\\w)`);
// "spec S46": a bare spec followed by a step id, not a section
const SPEC_STEP_RE = new RegExp(`${LB}spec${WS}(S\\d+)(?!\\w)`, 'g');
const DOCNAME_RE = new RegExp(`${LB}(${PATHMD}|${STEM})`, 'g');

// A line's comment leader is dropped so a wrapped cite joins into one text.
// Escapes of the quoting language are undone: a cite sits in strings too.
// (Leaders handled: //, ///, //!, /* */, *, #, and Markdown's ">". A PowerShell
// <# #> block or an HTML <!-- --> carries none, so a cite wrapped there keeps its
// line breaks, which the grammar's one-break gaps accept.)
const LEAD_RES = [
    [['ps1', 'psm1', 'py', 'sh', 'yml', 'yaml', 'toml'], /^[ \t]*#+[ \t]?/],
    [['md'], /^[ \t]*(?:>[ \t]?)*/]
];
const LEAD_DEFAULT = /^[ \t]*(?:\/\/[\/!]?|\/\*+!?|\*(?!\/))[ \t]?/;
const leadRe = ext => { const h = LEAD_RES.find(p => p[0].indexOf(ext) >= 0); return h ? h[1] : LEAD_DEFAULT; };
function stripLead(ext, line) {
    let s = line.replace(leadRe(ext), '');
    if (ext === 'ps1' || ext === 'psm1') s = s.replace(/''/g, "'");
    else if (['rs', 'js', 'py', 'html'].indexOf(ext) >= 0) s = s.replace(/\\(["'])/g, '$1');
    return s;
}
// a line a wrapped cite may continue onto: a comment line (a Markdown line: any text)
const isCommentLine = (ext, line) => (ext === 'md' ? line.trim() !== '' : leadRe(ext).test(line));

const collapse = s => s.replace(/`/g, '').replace(/\s+/g, ' ').trim();
const clip = (s, n) => (s.length > n ? s.slice(0, n) : s);

// Docs of the private design repo: design/ is a separate repo, ignored by git here, so a
// cite of one is a cite out of this repo and not this check's to resolve.
const OUT_OF_REPO_DOCS = ['hud-spec', 'tracker-spec'];
const isOutOfRepoDoc = tok => OUT_OF_REPO_DOCS.indexOf(baseOf(tok).replace(/\.md$/, '')) >= 0;
// A doc token right after the possessive of a capitalised name on its line ("AS-BW's
// DEFERRED.md") is that other project's doc, and no heading of this repo's.
const afterPossessive = (text, at) => /[A-Z][\w-]*['\u2019]s[ \t]+$/.test(text.slice(Math.max(0, at - 80), at));

// which doc a name written in a cite means; null when the repo has none
function resolveDoc(ctx, tok, fromRel) {
    if (tok === 'SPEC' || tok === 'SPEC.md') {
        // upper-case SPEC is native/SPEC.md, except in the Brain's own folder
        const s = fromRel.startsWith('native/brain/') ? 'native/brain/SPEC.md' : 'native/SPEC.md';
        return ctx.repo.files.has(s) ? s : null;
    }
    if (/^(DEFERRED|FUTURE_WORK|TESTING|README)$/.test(tok)) tok += '.md';
    const listed = rel => ctx.repo.files.has(rel);
    let name = tok;
    if (!/\.md$/.test(name)) name = (name.startsWith('docs/') ? name : 'docs/' + name) + '.md';
    if (listed(name)) return name;
    const rel = path.posix.normalize(path.posix.join(dirOf(fromRel) || '.', name));
    if (listed(rel)) return rel;
    const c = ctx.byBase.get(baseOf(name));
    return c && c.length === 1 ? c[0] : null;
}

// a doc a bare lower-case "spec" can mean: it has numbered headings
const numbered = (ctx, rel) => rel !== 'CHANGELOG.md' && ctx.doc(rel).nums.size > 0;

// Symbol-shaped link text: an identifier, or a path of them joined by "." or "::",
// where a PowerShell Verb-Noun counts as one identifier; optional "()". Prose,
// a hyphenated word, a path and a file name are not symbols.
function isSymbolText(t) {
    const id = '(?:[A-Z][a-z]+-[A-Z]\\w*|[A-Za-z_]\\w*)';
    if (!new RegExp('^' + id + '(?:(?:::|\\.)' + id + ')*(?:\\(\\))?$').test(t)) return false;
    const last = t.replace(/\(\)$/, '').split(/::|\./).pop();
    return !(t.indexOf('.') >= 0 && /^(rs|ps1|psm1|md|js|py|toml|slint|sh|yml|yaml|json|html|cmd|txt)$/i.test(last));
}

// What a slint file declares inside a component. A slint! macro in a .rs file declares
// the same, so the .rs patterns take these too.
const SLINT_MEMBERS = [/\b(?:function|callback)\s+([\w-]+)/g, /\bproperty\s*<[^>]*>\s*([\w-]+)/g];

// The names a code file defines, found at their definition and not at a use: a call
// or a word in a comment would keep a link alive after the thing it names is gone.
// One pass per file, a pattern per language; a pattern errs on the side of counting
// a line as a definition (a struct field, an enum variant and a hash key look alike
// by line), never on missing one. PowerShell is case-blind, so its names are lowered.
const DEF_PATTERNS = {
    // `const` takes the name after it, so a `const fn` (or `const unsafe fn`) is left to the `fn` alternative
    rs: [/\b(?:fn|struct|enum|trait|union|const(?!\s+(?:(?:unsafe|async|extern(?:\s+"[^"]*")?)\s+)*fn\b)|static|type|mod)\s+(?:mut\s+)?(?:r#)?([A-Za-z_]\w*)/g,
        /\b(?:component|global)\s+([\w-]+)/g, ...SLINT_MEMBERS,
        /\bmacro_rules!\s*([A-Za-z_]\w*)/g,
        // a field, a variant or a constant on its own line: "name: T", "Name,", "Name {", "Name = 3"
        /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:r#)?([A-Za-z_]\w*)\s*(?::(?!:)|,|\{|=(?!=)|$)/,
        /^\s*([A-Z]\w*)\s*\(/,
        // fields of a one-line struct, "{ a: u8, pub b: u8 }"
        /[{,]\s*(?:pub(?:\([^)]*\))?\s+)?([A-Za-z_]\w*)\s*:(?!:)/g],
    slint: [/\b(?:component|struct|enum|global)\s+([\w-]+)/g, ...SLINT_MEMBERS, /([\w-]+)\s*:=/g, /^\s*([\w-]+)\s*(?::|,|\{|$)/],
    js: [/\b(?:function\*?|class|const|let|var)\s+([\w$]+)/g, /^\s*(?:async\s+|static\s+|get\s+|set\s+)*([\w$]+)\s*\([^)]*\)\s*\{/,
        /^\s*['"]?([\w$]+)['"]?\s*:/, /\.([\w$]+)\s*=(?!=)/g, /\bexports\.([\w$]+)/g, /^\s*([\w$]+)\s*,?$/],
    py: [/\b(?:def|class)\s+(\w+)/g, /^\s*(\w+)\s*(?::[^=]+)?=(?!=)/, /\bas\s+(\w+)/g, /^\s*(?:from\s+\S+\s+)?import\s+(.+)$/],
    ps1: [/\b(?:function|filter|class|enum|workflow)\s+(?:(?:global|script|local):)?([\w-]+)/gi,
        /\bSet-Alias\s+(?:-Name\s+)?([\w-]+)/gi, /\$(?:script:|global:|local:)?(\w+)\s*=(?!=)/g,
        /^\s*['"]?([\w-]+)['"]?\s*=(?!=)/, /\]\s*\$(\w+)/g],
    toml: [/^\s*([\w.-]+)\s*=/, /^\s*\[+([\w.-]+)\]+/],
    sh: [/^\s*(?:function\s+)?([\w-]+)\s*\(\)/, /\bfunction\s+([\w-]+)/g, /^\s*(?:export\s+)?(\w+)=/]
};
DEF_PATTERNS.psm1 = DEF_PATTERNS.ps1;
const LINE_COMMENT = { rs: /^\s*(?:\/\/|\/\*|\*)/, slint: /^\s*(?:\/\/|\/\*|\*)/, js: /^\s*(?:\/\/|\/\*|\*)/,
    py: /^\s*#/, ps1: /^\s*#/, psm1: /^\s*#/, toml: /^\s*#/, sh: /^\s*#/ };

// The code of a line without its trailing comment, so a word in the comment (function,
// "callback") defines nothing. Only languages whose patterns would take such a word
// are cut (JavaScript, Python, shell and TOML patterns need a keyword or a shape a
// comment rarely holds). A marker counts only after whitespace and outside a string:
// "http://x" and "a#b" are not comments, and PowerShell quotes with either mark.
const TRAIL_MARK = { rs: '//', slint: '//', ps1: '#', psm1: '#' };
function stripTrailing(ext, line) {
    const mark = TRAIL_MARK[ext];
    if (!mark || line.indexOf(mark) < 0) return line;
    const ps = ext === 'ps1' || ext === 'psm1';
    let q = '';
    for (let i = 0; i < line.length; i++) {
        const c = line[i];
        if (q) {
            if (c === '\\' && !ps) i++;
            else if (c === q) q = '';
        } else if (c === '"' || (ps && c === "'")) q = c;
        else if (line.startsWith(mark, i) && i > 0 && /\s/.test(line[i - 1])) return line.slice(0, i);
    }
    return line;
}

// The names in the braces of a destructuring or of module.exports = { ... }: "a, b: c, d = 1".
// A renamed one defines both sides, so the check errs towards counting a name.
function bracedNames(body, add) {
    for (const item of body.replace(/\/\*[^]*?\*\//g, '').replace(/\/\/.*/g, '').split(',')) {
        const m = /^\s*(?:\.\.\.)?([\w$]+)\s*(?::\s*([\w$]+)\s*)?(?:=[^]*)?$/.exec(item);
        if (m) { add(m[1]); add(m[2]); }
    }
}

function definedNames(ext, text) {
    const names = new Set();
    const pats = DEF_PATTERNS[ext];
    if (!pats) return names;
    const ci = ext === 'ps1' || ext === 'psm1';
    const add = n => { if (n) names.add(ci ? n.toLowerCase() : n); };
    for (const raw of text.split(/\r?\n/)) {
        if (LINE_COMMENT[ext].test(raw) || raw.length > 1000) continue;
        const line = stripTrailing(ext, raw);
        for (const re of pats) {
            re.lastIndex = 0;
            for (let m; (m = re.exec(line)); ) {
                if (ext === 'py' && /import/.test(re.source)) { for (const w of m[1].match(/\w+/g) || []) add(w); } else add(m[1]);
                if (!re.global) break;
            }
        }
        // a re-export or an import names what it brings in: "use a::{B, C as D};"
        if (ext === 'rs' && /^\s*(?:pub(?:\([^)]*\))?\s+)?use\b/.test(line)) for (const w of line.match(/[A-Za-z_]\w*/g) || []) add(w);
    }
    // the exported names of a CommonJS file, on one line or over several
    if (ext === 'js') {
        for (const re of [/\bmodule\.exports\s*=\s*\{([^{}]*)\}/g, /\b(?:const|let|var)\s*\{([^{}]*)\}\s*=\s*require\s*\(/g]) {
            for (let m; (m = re.exec(text)); ) bracedNames(m[1], add);
        }
    }
    return names;
}

// The types a Rust file adds methods to: "impl<T> Trait for Type<T>" names Type. The
// type itself is defined in another file, and a link to its method points here.
function implTypes(text) {
    const out = new Set();
    for (const line of text.split(/\r?\n/)) {
        if (line.length > 1000) continue;
        const m = /^\s*(?:unsafe\s+)?impl\b(?:<[^>]*>)?\s+(?:[^{]*?\bfor\s+)?&?\s*(?:\w+::)*([A-Za-z_]\w*)/.exec(line);
        if (m) out.add(m[1]);
    }
    return out;
}

// The module path of a Rust file, as a link writes it: the crate's folder (the one that
// holds src/, its "-" a "_"), the folders under src/, and the file's own stem. Where a
// file sits outside a src/ folder only its stem is a module.
function modulePath(rel) {
    const norm = x => x.replace(/-/g, '_');
    const parts = rel.split('/');
    const stem = norm(parts.pop().replace(/\.[^.]+$/, ''));
    const at = parts.indexOf('src');
    if (extOf(rel) !== 'rs' || at < 0) return [stem];
    return (at > 0 ? [norm(parts[at - 1])] : []).concat(parts.slice(at + 1).map(norm), [stem]);
}

// A symbol link [Owner.member](file) or [a::b::c](file) resolves when the last name is
// defined in the file and each owner before it is a module of the file's path (see
// modulePath; crate, self and super too), a type defined there, or a type it has an impl
// for. An owner that only occurs as a word, in a comment say, is no owner.
function symbolIn(ctx, text, targetRel) {
    const name = text.replace(/\(\)$/, '');
    const norm = s => s.replace(/-/g, '_');
    const mods = new Set(modulePath(targetRel).concat(['crate', 'self', 'super']));
    const segs = name.split(/::|\./);
    const last = segs.pop();
    const isModule = s => mods.has(norm(s));
    if (isModule(last)) return true;
    const ci = /\.psm?1$/i.test(targetRel);
    const defs = ctx.defs(targetRel);
    const has = n => defs.has(ci ? n.toLowerCase() : n);
    if (!has(last)) return false;
    return segs.every(s => isModule(s) || has(s) || ctx.impls(targetRel).has(s));
}

// a link target against the disk: relative to the file's folder, else to the
// repo root (the numbered specs write root-relative paths from sub-folders)
function resolveLink(ctx, fromRel, target) {
    let t = target;
    try { t = decodeURI(t); } catch (e) { /* keep as written */ }
    t = t.split('#')[0].split('?')[0];
    if (!t) return { rel: fromRel, how: 'same' };
    const cands = [['file', path.posix.normalize(path.posix.join(dirOf(fromRel) || '.', t))],
        ['root', path.posix.normalize(t.replace(/^\/+/, ''))]];
    for (const c of cands) {
        const r = c[1].replace(/\/+$/, '');
        if (!r || r === '.' || r.startsWith('../') || r === '..') continue;
        if (ctx.repo.exists(r)) return { rel: r, how: c[0] };
    }
    return null;
}

// GONE_FILE's lines: file -> the names deleted from it, '-' for the file itself.
// PowerShell's names have no case.
function parseGone(text) {
    const gone = new Map();
    for (const l of stripBom(text || '').split(/\r?\n/)) {
        if (!l || l.startsWith('#')) continue;
        const [file, name] = l.split('\t');
        if (!gone.has(file)) gone.set(file, new Set());
        gone.get(file).add(String(name).toLowerCase());
    }
    return gone;
}

// the listed file a link target means, as resolveLink would read it
function goneTarget(ctx, fromRel, target) {
    const t = target.split('#')[0].split('?')[0];
    const cands = [path.posix.normalize(path.posix.join(dirOf(fromRel) || '.', t)), path.posix.normalize(t.replace(/^\/+/, ''))];
    return cands.find(c => ctx.gone.has(c)) || null;
}

const goneName = (ctx, rel, label) => {
    const names = ctx.gone.get(rel);
    return !!names && names.has(label.replace(/\(\)$/, '').split(/::|\./).pop().toLowerCase());
};

// listed entries that are back: a file that is there again, a name defined again
function backAgain(ctx) {
    const back = [];
    for (const [file, names] of ctx.gone) {
        if (!ctx.repo.isFile(file)) continue;
        const defs = ctx.defs(file);
        for (const n of names) if (n === '-' || defs.has(n)) back.push(file + ' ' + n);
    }
    return back.sort();
}

// ---------------------------------------------------------------- parser

// The grammar regexes are slow over 30 MB, so each runs only on a window round
// every hit of a cheap hint regex, and a match is handled once however many
// windows hold it. The window starts at a token boundary, where the lookbehind
// in the grammar would hold anyway, and fn gets (match, absoluteIndex).
function eachMatch(text, hint, re, fn) {
    const done = new Set();
    hint.lastIndex = 0;
    for (let h; (h = hint.exec(text)); ) {
        let s = Math.max(0, h.index - 120);
        while (s > 0 && /[\w./-]/.test(text[s - 1]) && s > h.index - 400) s--;
        const e = h.index + h[0].length + 260;
        const w = text.slice(s, e);
        re.lastIndex = 0;
        for (let m; (m = re.exec(w)); ) {
            if (m[0] === '') { re.lastIndex++; continue; }
            // a match at the cut may be a cut number ("10." for "10.2"); its own hint's window has it whole
            if (e < text.length && m.index + m[0].length + 8 >= w.length) continue;
            const abs = s + m.index;
            if (done.has(abs)) continue;
            done.add(abs);
            fn(m, abs);
        }
    }
}
const HINT_TITLE = /\.md\b|DEFERRED|FUTURE_WORK|TESTING|README|\bSPEC\b|-spec\b/g;
const HINT_SECTION = /\.md\b|-spec\b|\bSPEC\b|\b[Ss]pec\b/g;
const HINT_NAME = /\.md\b|-spec\b/g;
const HINT_SELF = /\u00a7/g;

// a spec doc cited by SPEC, SPEC.md, a "-spec" stem or a path to either
const isSpecTok = tok => /(^|\/)SPEC(\.md)?$|-spec(\.md)?$/.test(tok);
// a doc that has numbered headings and so can be cited by number
const isSpecDocPath = rel => /(^|\/)(SPEC|[^/]*-spec)\.md$/.test(rel);
// names that end in ".md" and are not repo docs
const NOT_A_REPO_DOC = /^(MEMORY|CLAUDE)\.md$/;
// words before "spec" that do not say which spec: "the spec", "this spec"
const PLAIN_SPEC_WORD = /^(the|this|that|its|own|same|a|per|in|of|and|or|to|by|see|whole|full)$/i;

// every cite in one file: { cls, line, text, res: ok|bad|unbound, why, target }
function parseFile(ctx, rel, rawText) {
    const out = [];
    const ext = extOf(rel);
    const lines = stripBom(rawText).split(/\r?\n/);
    // a Markdown line over the cap is no prose: it holds no cite and no link (it still counts as a line)
    const sl = lines.map(l => (ext === 'md' && l.length > MAX_MD_LINE ? '' : stripLead(ext, l)));
    const cmt = lines.map(l => isCommentLine(ext, l));
    // one text for the whole file so a cite that wraps is whole in it
    let text = '';
    const starts = [];
    for (let i = 0; i < sl.length; i++) {
        starts.push(text.length);
        text += sl[i];
        if (i < sl.length - 1) text += (/\/$/.test(sl[i]) && /^[A-Za-z0-9]/.test(sl[i + 1])) ? '' : '\n';
    }
    const lineOf = off => {
        let lo = 0, hi = starts.length - 1;
        while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (starts[mid] <= off) lo = mid; else hi = mid - 1; }
        return lo + 1;
    };
    // The text of a cite that does not resolve runs to its closing quote, but no
    // further than its own line and the comment line after it: the key of a known
    // entry is made of it, and an edit to the code below must not change the key.
    const ownEnd = off => {
        const li = lineOf(off) - 1;
        const last = cmt[li] && li + 1 < lines.length && cmt[li + 1] ? li + 1 : li;
        return last + 1 < starts.length ? starts[last + 1] : text.length;
    };
    const add = (cls, off, ctext, res, why, target) =>
        out.push({ cls, line: lineOf(off), text: ctext.replace(/\s+/g, ' ').replace(/\t/g, ' '), res, why: why || '', target: target || '' });

    // ---- title cites
    eachMatch(text, HINT_TITLE, TITLE_RE, (tm, at) => {
        const tok = tm[1];
        if (isOutOfRepoDoc(tok) || afterPossessive(text, at)) return;
        const q = at + tm[0].length;
        let open = tm[3];
        let rest = collapse(text.slice(q, q + 700));
        // a placeholder in a convention note, not a cite
        if (!rest || rest.startsWith('<') || rest.startsWith('...')) return;
        const docRel = resolveDoc(ctx, tok, rel);
        const doc = docRel ? ctx.doc(docRel) : null;
        // titles may hold quotes, so ask which heading plus a closing quote starts the text
        const exact = (s, o) => (doc ? doc.titles.find(t => CLOSERS[o].some(c => s.startsWith(t + c))) : undefined);
        // else the cite may be the opening words of a block: try each closing quote in reach
        const loose = (s, o) => {
            if (!doc) return undefined;
            const blocks = ctx.blocks(docRel);
            for (let i = 1, n = 0; i < Math.min(s.length, 300) && n < 6; i++) {
                if (CLOSERS[o].indexOf(s[i]) < 0) continue;
                n++;
                if (opensBlock(blocks, s.slice(0, i))) return s.slice(0, i);
            }
            return undefined;
        };
        const find = (s, o) => { const t = exact(s, o); return t !== undefined ? t : loose(s, o); };
        let hit = find(rest, open);
        if (hit !== undefined) {
            // a list that names the doc once: , "B"  and "B"  (then "B")
            for (; ; ) {
                add('title', at, `${tok} "${hit}"`, 'ok', '', docRel);
                const more = TITLE_MORE_RE.exec(rest.slice(hit.length + 1));
                if (!more) return;
                rest = rest.slice(hit.length + 1 + more[0].length);
                open = more[1];
                hit = find(rest, open);
                // an unresolved one ends at its next quote, and the list goes on after it
                while (hit === undefined) {
                    const end = rest.search(new RegExp('[' + CLOSERS[open].join('') + ']'));
                    add('title', at, `${tok} "${clipShown(rest, open)}"`, 'bad', `no heading with that title in ${docRel}`);
                    const next = end < 0 ? null : TITLE_MORE_RE.exec(rest.slice(end + 1));
                    if (!next) return;
                    rest = rest.slice(end + 1 + next[0].length);
                    open = next[1];
                    hit = find(rest, open);
                }
            }
        }
        // a title opens with a letter or a digit; else it is a "x.md" string in code, then more code
        if (!/^[A-Za-z0-9]/.test(rest)) return;
        const shown = clipShown(collapse(text.slice(q, Math.min(q + 700, ownEnd(q)))), open);
        // <doc>'s "..." quotes a phrase of the doc's text; it names no heading
        if (tm[2]) { add('title', at, `${tok} "${shown}"`, 'unbound', 'a phrase quoted from the doc'); return; }
        // a title has no code in it: "=", "$", braces, a call "f(" (headings do hold "(M9a)")
        if (ext !== 'md' && /[=${};]|\w\(/.test(shown)) { add('title', at, `${tok} "${shown}"`, 'unbound', 'reads as code'); return; }
        if (!docRel) add('title', at, `${tok} "${shown}"`, 'bad', 'no such doc ' + tok);
        else add('title', at, `${tok} "${shown}"`, 'bad', `no heading with that title in ${docRel}`);
    });

    // ---- section cites
    // A bare lower-case "spec" means the one spec doc the file names by path or
    // stem (docs/x-spec.md, native/SPEC.md); none or two or more: unbound.
    let named = null;
    const namedDocs = () => {
        if (named) return named;
        const set = new Set();
        eachMatch(text, HINT_NAME, DOCNAME_RE, nm => {
            const d = resolveDoc(ctx, nm[1], rel);
            if (d && isSpecDocPath(d) && numbered(ctx, d)) set.add(d);
        });
        named = Array.from(set);
        return named;
    };
    let quiet = false;
    const sectionCite = (off, tok, num) => {
        if (quiet || isOutOfRepoDoc(tok)) return;
        let docRel;
        if (tok === 'spec' || tok === 'Spec') {
            const n = namedDocs();
            if (n.length !== 1) { add('section', off, `${tok} ${num}`, 'unbound', n.length ? 'file names several docs' : 'file names no doc'); return; }
            docRel = n[0];
        } else {
            docRel = resolveDoc(ctx, tok, rel);
            if (!docRel) {
                // a spec that is not there is dangling; any other ".md" name is, unless it is
                // a doc outside the repo or one of several of that name
                if (isSpecTok(tok)) add('section', off, `${tok} ${num}`, 'bad', 'no such doc ' + tok);
                else if (/\.md$/.test(tok) && !NOT_A_REPO_DOC.test(baseOf(tok)) && !ctx.byBase.has(baseOf(tok)) && !ctx.repo.exists(tok)) {
                    add('section', off, `${tok} ${num}`, 'bad', 'no such doc ' + tok);
                }
                return;
            }
            // a doc with no numbered headings is no target for a number, unless it is cited as a spec
            if (!numbered(ctx, docRel)) {
                if (isSpecTok(tok)) add('section', off, `${tok} ${num}`, 'bad', `${docRel} has no numbered headings`);
                return;
            }
        }
        if (ctx.doc(docRel).nums.has(num)) add('section', off, `${tok} ${num}`, 'ok', '', docRel + '#' + num);
        else add('section', off, `${tok} ${num}`, 'bad', `no heading numbered ${num} in ${docRel}`);
    };
    // the rest of a list after a cite that ended at pos: returns where the list ends
    const sectionList = (off, tok, pos) => {
        let more;
        while ((more = MORE_RE.exec(text.slice(pos, pos + 80)))) {
            sectionCite(off, tok, more[1] || more[2]);
            pos += more[0].length;
        }
        return pos;
    };
    // text spans a doc-bound cite used, so a bare "\u00a7" inside one is not read twice
    const used = [];
    eachMatch(text, HINT_SECTION, SECTION_RE, (sm, at) => {
        const tok = sm[1];
        // "the spec's 25" is prose; a possessive is a cite only on a doc's name
        if ((tok === 'spec' || tok === 'Spec') && sm[0].startsWith(tok + "'s")) return;
        // after "doc," a three-part number is a version ("docs/x-spec.md, 1.5.7"), not a section
        if (sm[2] && /^\d+\.\d+\.\d+$/.test(sm[3])) return;
        quiet = afterPossessive(text, at);
        sectionCite(at, tok, sm[3]);
        used.push([at, sectionList(at, tok, at + sm[0].length)]);
        quiet = false;
    });
    eachMatch(text, HINT_SECTION, NUM_OF_RE, (nm, at) => {
        sectionCite(at, nm[2], nm[1]);
        used.push([at - 3, at + nm[0].length]);
    });
    // A bare "\u00a7N" is the section sign of the doc it stands in: a numbered spec binds
    // it to itself; any other file to the one spec it names (as a bare "spec" does). Not
    // bound when, earlier in its own paragraph, another doc is named ("`SPEC.md`
    // \u00a74.5", "docs/x-spec.md: \u00a70 and \u00a72.1"), when a qualifier names another spec ("the
    // phone spec \u00a73.3"), or when it follows a possessive ("M6's \u00a76.5"): the section is
    // then another doc's, and which one is not for the parser to guess.
    const selfSpec = isSpecDocPath(rel) && numbered(ctx, rel);
    const foreignDocBefore = s => {
        const part = s.slice(s.lastIndexOf('\n\n') + 1);
        const re = new RegExp(`${LB}(${PATHMD}|${STEM}|SPEC|DEFERRED|FUTURE_WORK|TESTING|README)(?!\\w)`, 'g');
        for (let m; (m = re.exec(part)); ) if (resolveDoc(ctx, m[1], rel) !== rel) return true;
        return false;
    };
    eachMatch(text, HINT_SELF, SELF_RE, (sm, at) => {
        if (used.some(r => at >= r[0] && at < r[1])) return;
        const before = text.slice(Math.max(0, at - 500), at);
        const shown = '\u00a7' + sm[1];
        let why = '';
        // (outside a spec the doc named earlier is the very one a bare number binds to)
        if (selfSpec && foreignDocBefore(before)) why = 'another doc is named before it';
        else if (/\b[A-Z][\w-]*'s[ \t]+$/.test(before)) why = 'it follows a possessive: another doc\'s section';
        else {
            const qual = /([A-Za-z][\w-]*)[ \t]+spec(?:'s)?[ \t]*$/i.exec(before);
            if (qual && !PLAIN_SPEC_WORD.test(qual[1])) why = qual[1] + ' spec is named just before it';
        }
        let d = null;
        if (!why) {
            if (selfSpec) d = rel;
            else {
                const n = namedDocs();
                if (n.length === 1) d = n[0];
                else why = n.length ? 'file names several docs' : 'file names no doc';
            }
        }
        if (!d) { add('section', at, shown, 'unbound', why); return; }
        sectionCite(at, d, sm[1]);
        used.push([at, sectionList(at, d, at + sm[0].length)]);
    });

    // ---- step ids
    const stepCite = (off, id, shown) => {
        const t = 'TESTING.md';
        if (!ctx.repo.files.has(t)) { add('step', off, shown, 'bad', 'no TESTING.md'); return; }
        // "TESTING.md S53" names a step wherever it is written: the steps done by
        // hand have a file of their own
        const at = [t, 'docs/testing-by-hand.md'].find(d => ctx.repo.files.has(d) && ctx.steps(d).has(id));
        if (at) add('step', off, shown, 'ok', '', at + '#' + id);
        else add('step', off, shown, 'bad', `no step ${id} defined in TESTING.md or docs/testing-by-hand.md`);
    };
    eachMatch(text, /TESTING/g, STEP_RE, (sm, at) => {
        if (afterPossessive(text, at)) return;
        stepCite(at, sm[1], 'TESTING.md ' + sm[1]);
        let pos = at + sm[0].length;
        for (let more; (more = STEP_MORE_RE.exec(text.slice(pos, pos + 40))); pos += more[0].length) stepCite(at, more[1], 'TESTING.md ' + more[1]);
    });
    eachMatch(text, /TESTING/g, STEP_REV_RE, (sm, at) => stepCite(at, sm[1], 'TESTING.md ' + sm[1]));
    eachMatch(text, /\bspec\b/g, SPEC_STEP_RE, (sm, at) => stepCite(at, sm[1], 'spec ' + sm[1]));

    // ---- links and line anchors, read off the raw lines
    let fence = null;
    for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        if (ext === 'md') {
            const f = /^\s*(`{3,}|~{3,})(.*)$/.exec(line);
            if (fence) {
                if (f && f[1][0] === fence[0] && f[1].length >= fence.length && f[2].trim() === '') fence = null;
                continue;
            }
            if (f) { fence = f[1]; continue; }
        }
        // a very long line (a minified script, a pasted blob) is no prose, and the scans below
        // are not linear on it
        if (line.length > (ext === 'md' ? MAX_MD_LINE : 2000)) continue;
        // an anchor on a line, a banned form; a URL is another site's business.
        // (The run before "#L" is bounded: a path is not 300 characters.)
        const lr = /[^\s()<>"'`\[\]]{1,300}[^\s()<>"'`\[\]#]#L\d+(?:-L?\d+)?(?![\w])/g;
        let l;
        while (line.indexOf('#L') >= 0 && (l = lr.exec(line))) {
            if (l[0].indexOf('://') >= 0) continue;
            out.push({ cls: 'lineref', line: i + 1, text: l[0], res: 'bad', why: 'a link with a line anchor', target: '' });
        }
        if (line.indexOf('](') < 0) continue;
        const spans = codeSpans(line);
        // label, target and title are bounded so that "[" with no "]" and "](" with no ")" cannot backtrack
        const lk = /(!?)\[([^\]\n]{0,1000})\]\(([^)\s]{0,1000})(?:\s+"[^"]{0,300}")?\)/g;
        while ((l = lk.exec(line))) {
            if (spans.some(s => l.index >= s[0] && l.index < s[1])) continue;
            const label = l[2], target = l[3];
            if (!target || /^[A-Za-z][A-Za-z0-9+.-]*:/.test(target)) continue;
            const hash = target.indexOf('#');
            const frag = hash >= 0 ? target.slice(hash + 1) : '';
            if (/^L\d+/.test(frag)) continue;
            const pathPart = hash >= 0 ? target.slice(0, hash) : target;
            // In code only a link to a code file or a doc counts: PowerShell casts, rustdoc paths and the
            // [name](shot.png) attachment links the tests feed chatq look like links too.
            // A doc counts when written as a path ("[spec](docs/x-spec.md)"); "[a](a.md)" in a test is a fixture.
            const codeOk = CODE_EXT.indexOf(extOf(pathPart)) >= 0 || (extOf(pathPart) === 'md' && pathPart.indexOf('/') >= 0);
            if (ext !== 'md' && (!codeOk || /[$(,'"%]/.test(target))) continue;
            const hit = resolveLink(ctx, rel, target);
            const at = { cls: 'link', line: i + 1, text: target };
            if (!hit) {
                const was = goneTarget(ctx, rel, target);
                const listed = was && ctx.gone.get(was).has('-') && (!isSymbolText(label) || label.indexOf('/') >= 0 || /\.ps1$/i.test(label) || goneName(ctx, was, label));
                out.push(Object.assign(at, listed ? { res: 'ok', why: '', target: was + ' (deleted)' } : { res: 'bad', why: 'no such path', target: '' }));
                continue;
            }
            if (frag && extOf(hit.rel) === 'md') {
                let want = frag;
                try { want = decodeURIComponent(frag); } catch (e) { /* as written */ }
                const slugs = hit.how === 'same' ? ctx.doc(rel).slugs : ctx.doc(hit.rel).slugs;
                if (!slugs.has(want.toLowerCase())) {
                    out.push(Object.assign(at, { res: 'bad', why: `no heading with the anchor #${frag} in ${hit.rel}`, target: hit.rel }));
                    continue;
                }
            }
            out.push(Object.assign(at, { res: 'ok', why: '', target: hit.rel + ' (' + hit.how + ')' }));
            if (hit.how !== 'same' && CODE_EXT.indexOf(extOf(hit.rel)) >= 0 && ctx.repo.isFile(hit.rel) && isSymbolText(label)) {
                const ok = symbolIn(ctx, label, hit.rel) || goneName(ctx, hit.rel, label);
                out.push({ cls: 'symbol', line: i + 1, text: `${label} (${target})`, res: ok ? 'ok' : 'bad',
                    why: ok ? '' : `${label.replace(/\(\)$/, '').split(/::|\./).pop()} is not defined in ${hit.rel}`, target: hit.rel });
            }
        }
    }
    return out;
}

// The [start, end) of each code span on a line: a run of n backticks closes at the next
// run of exactly n, and a run with none is plain text. One pass; a regex with a back
// reference rescans to the end of the line from every unmatched backtick.
function codeSpans(line) {
    const runs = [];
    for (let i = 0; i < line.length; i++) {
        if (line[i] !== '`') continue;
        let j = i;
        while (j < line.length && line[j] === '`') j++;
        runs.push([i, j]);
        i = j - 1;
    }
    const nextOf = new Map();
    const spans = [];
    for (let a = 0; a < runs.length; a++) {
        const n = runs[a][1] - runs[a][0];
        let b = Math.max(nextOf.get(n) || 0, a + 1);
        while (b < runs.length && runs[b][1] - runs[b][0] !== n) b++;
        nextOf.set(n, b);
        if (b < runs.length) { spans.push([runs[a][0], runs[b][1]]); a = b; }
    }
    return spans;
}

// the title text of an unresolved title cite: up to its closing quote, 100 characters at most
function clipShown(s, open) {
    const i = s.search(new RegExp('[' + CLOSERS[open].join('') + ']'));
    return clip(i < 0 ? s : s.slice(0, i), 100);
}


// ---------------------------------------------------------------- known list

const HEADER = [
    '# Known-unresolved citations: one "class<TAB>source<TAB>cite" per line, sorted; the check fails on a dangling cite not here and on a line here that no longer dangles.',
    '# Each line is a debt to fix (make the cite resolve, then delete the line), never an exemption to add.',
    '# Regenerate after a deliberate fix or a reviewed parser change: node tests/cites-check.js --write-known'
];

// The list is ASCII, so a character outside it, in the cite or in the path, is written
// as \uXXXX. The path is NFC first: macOS lists a composed name decomposed.
const entryKey = (cls, rel, text) => (cls + '\t' + rel.normalize('NFC') + '\t' + text)
    .replace(/[^\x00-\x7f]/g, c => '\\u' + ('0000' + c.charCodeAt(0).toString(16)).slice(-4));

function parseKnown(text) {
    return new Set(stripBom(text).split(/\r?\n/).filter(l => l && !l.startsWith('#')));
}

// the entries of a list that no unresolved cite matches
const staleEntries = (known, badKeys) => Array.from(known).filter(k => !badKeys.has(k)).sort();

// each cite's verdict against the list: ok, unbound, known (unresolved and listed) or
// new (unresolved and not listed); returns the keys of the unresolved ones
function judge(cites, known) {
    for (const c of cites) c.verdict = c.res === 'ok' ? 'ok' : c.res === 'unbound' ? 'unbound' : known.has(c.key) ? 'known' : 'new';
    return new Set(cites.filter(c => c.res === 'bad').map(c => c.key));
}

// ---------------------------------------------------------------- scan

function scan(repo) {
    const ctx = makeCtx(repo);
    const all = [];
    for (const rel of Array.from(repo.files).sort()) {
        if (!isSource(rel)) continue;
        const seen = new Set();
        for (const c of parseFile(ctx, rel, ctx.text(rel) || '')) {
            const key = entryKey(c.cls, rel, c.text);
            // one cite repeated in one file is one cite
            if (seen.has(key)) continue;
            seen.add(key);
            c.rel = rel;
            c.key = key;
            all.push(c);
        }
    }
    return all;
}

// ---------------------------------------------------------------- self-test

let failed = 0, total = 0;
let say = s => console.log(s);
const check = (name, ok, extra) => {
    total++;
    if (!ok) failed++;
    say((ok ? '  ok    ' : '  FAIL  ') + name + (!ok && extra ? '  [' + extra + ']' : ''));
};

function selfTest() {
    const S = '\u00a7';
    const docs = {
        'DEFERRED.md': '# Deferred\n\n## A console on macOS\n\n## Background shells and "safe to reload"\n\n## A Monitor\'s row: Tier 1 not run\n\n'
            + '## Run it for real: gemini (key)\n\n- **The phone** (H5, 0.1) says so.\n- **Native verbs (1.1.3).** more\n- **`code` lead, then a tail:** more\n'
            + '- *An italic lead.* more\n**Restart on new code.** a paragraph\n\n<!--\n## Hidden by a comment\n-->\n\n## Last one\n',
        'TESTING.md': '# Testing\n\n```\n# Not a heading\n```\n\n### Permissions from the phone (S35)\n\n- **S59, the native watcher**\n\n### The panel end to end, M9a (Tier 0)\n\n'
            + 'Mentioned in a sentence: **S77** is not a definition.\n',
        'docs/testing-by-hand.md': '# By hand\n\n### S53, the card\n',
        'README.md': '# R\n\n## Cyberdeck in Claude Desktop\n',
        'native/SPEC.md': '# Spec\n\n## 3. Architecture\n\n### 3.6 Alerts\n\n**Failure.** what a failure does\n\n### 3.10 Last\n\n## 7. Milestones\n\n## 2. Contracts\n\n### 4.8 Signing\n',
        'native/brain/SPEC.md': '# Brain\n\n## 2. Rules\n',
        'docs/m-spec.md': '# M\n\n## 4. A\n\n### 4.2 B\n\n## 9. C\n\n### 3.6 Own six\n',
        'docs/other-spec.md': '# O\n\n## 1. Z\n',
        'docs/flat-spec.md': '# F\n\n## No numbers here\n',
        'src/q.ps1': 'function Get-Foo { }\n# Get-Ghost is only named in a comment\nGet-Used\n',
        'src/m.rs': '// ghost_fn is only named here\npub fn real_fn() { ghost_fn(); }\npub struct Owner { pub field: u8 }\n',
        'src/c.rs': '// Ghost is only a word in this comment\npub fn f() {}\npub struct Real { pub x: u8 }\n',
        'src/sub/mod.rs': 'pub fn g() {}\n',
        'crates/foo-bar/src/live/x.rs': 'impl<T> Show for Widget<T> {\n    pub fn go() {}\n}\npub fn run() {}\n',
        'docs/x.md': '# X\n\n## Heading Two\n',
        'a.rs': '', 'b.rs': ''
    };
    const ctx = makeCtx(fakeRepo(docs));
    const run = (rel, text) => parseFile(ctx, rel, text);
    const one = (rel, text) => run(rel, text).map(c => c.cls + ':' + c.res + ':' + c.text);
    const has = (list, s) => list.indexOf(s) >= 0;

    let r = one('a.rs', '// Deferred: DEFERRED.md "A Monitor\'s\n// row: Tier 1 not run").\n');
    check('self: a title wrapped onto the next comment line resolves', has(r, 'title:ok:DEFERRED.md "A Monitor\'s row: Tier 1 not run"'), r.join('|'));
    r = one('a.rs', '// Deferred: DEFERRED.md "Background shells and "safe to reload"";\n');
    check('self: a title that holds quotes resolves to the whole heading', has(r, 'title:ok:DEFERRED.md "Background shells and "safe to reload""'), r.join('|'));
    r = one('a.rs', '// Deferred: DEFERRED.md "Not a heading at all" and more\n');
    check('self: a missing title is unresolved', r.length === 1 && r[0].startsWith('title:bad:'), r.join('|'));
    r = one('a.rs', '// Deferred: DEFERRED.md "A console on macOS"\n// DEFERRED, "A console on macOS" TESTING.md\'s "Permissions from the phone (S35)"\n');
    check('self: the bare stem, a comma and a possessive all read as title cites', r.filter(x => x.startsWith('title:ok:')).length === 3, r.join('|'));
    r = one('a.rs', '// the convention is `Deferred: DEFERRED.md "<title>"`\n');
    check('self: a placeholder title is no cite', r.length === 0, r.join('|'));
    r = one('a.rs', '// native/SPEC.md ' + S + '3.6 "No such title"\n');
    check('self: a section and a title in one cite are both checked', has(r, 'section:ok:native/SPEC.md 3.6') && r.some(x => x.startsWith('title:bad:')), r.join('|'));

    r = one('a.rs', '// (SPEC 3.6) (SPEC 3.10) (native/SPEC.md ' + S + '3.6) (SPEC 7 M0)\n');
    check('self: SPEC n.m, a two-digit minor, the section sign and "SPEC 7 M0" resolve',
        has(r, 'section:ok:SPEC 3.6') && has(r, 'section:ok:SPEC 3.10') && has(r, 'section:ok:native/SPEC.md 3.6') && has(r, 'section:ok:SPEC 7'), r.join('|'));
    r = one('native/brain/x.rs', '// SPEC section 2, and SPEC.md section 9\n');
    check('self: in the Brain folder SPEC is the Brain spec', has(r, 'section:ok:SPEC 2') && has(r, 'section:bad:SPEC.md 9'), r.join('|'));
    r = one('a.rs', '// (docs/m-spec.md 4.2, m-spec 9) and 4.2 of docs/m-spec.md; also docs/m-spec.md 2 D2, 4.2 and gone-spec 3.8\n');
    check('self: a path, a stem, number-before-doc and a list resolve',
        has(r, 'section:ok:docs/m-spec.md 4.2') && has(r, 'section:ok:m-spec 9'), r.join('|'));
    check('self: a section number that is no heading is unresolved, a missing spec doc too',
        has(r, 'section:bad:docs/m-spec.md 2') && has(r, 'section:bad:gone-spec 3.8'), r.join('|'));
    r = one('a.rs', '// the spec for docs/m-spec.md 4 says (spec 4.2); SPEC 2.7, 3.6\n');
    check('self: a bare spec binds to the one doc the file names, and a list follows its doc',
        has(r, 'section:ok:spec 4.2') && has(r, 'section:bad:SPEC 2.7') && has(r, 'section:ok:SPEC 3.6'), r.join('|'));
    r = one('a.rs', '// docs/m-spec.md 4 and docs/other-spec.md 1, then spec 4.2\n');
    check('self: a bare spec in a file that names two docs is unbound, not guessed', has(r, 'section:unbound:spec 4.2'), r.join('|'));
    r = one('b.rs', '// see spec 4.2\n');
    check('self: a bare spec in a file that names none is unbound', has(r, 'section:unbound:spec 4.2'), r.join('|'));
    r = one('a.rs', '// pwsh 7, PowerShell 5.1, version 1.2.3.4, step 3, section 5 of the docs, 2026 spec, UTF-8, 127.0.0.1\n');
    check('self: look-alikes (a version, "step 3", "pwsh 7", an IP) do not parse', r.length === 0, r.join('|'));
    r = one('a.rs', '// TESTING.md S59 step 1, TESTING.md, S35, (spec S35 part 1), TESTING.md, M9a; TESTING.md S99\n');
    check('self: step ids resolve against the doc, and an undefined one is unresolved',
        has(r, 'step:ok:TESTING.md S59') && has(r, 'step:ok:TESTING.md S35') && has(r, 'step:ok:spec S35')
        && has(r, 'step:ok:TESTING.md M9a') && has(r, 'step:bad:TESTING.md S99'), r.join('|'));
    r = one('a.rs', "// the spec's 25 rounded, spec 65 units\n");
    check('self: a possessive on a bare spec is prose', !r.some(x => x.indexOf('spec 25') >= 0), r.join('|'));

    r = one('docs/x.md', 'See [a](src/q.ps1), [b](docs/x.md#heading-two), [c](#heading-two), [d](src/nope.ps1), [e](src/Q.ps1), [f](https://a.b/c), [g](#nope).\n');
    check('self: a root-relative link from a sub-folder resolves', has(r, 'link:ok:src/q.ps1'), r.join('|'));
    check('self: a dead link, a link whose case is wrong and a bad anchor are unresolved',
        has(r, 'link:bad:src/nope.ps1') && has(r, 'link:bad:src/Q.ps1') && has(r, 'link:bad:#nope'), r.join('|'));
    check('self: a good anchor resolves and a URL is skipped', has(r, 'link:ok:docs/x.md#heading-two') && has(r, 'link:ok:#heading-two') && !r.some(x => x.indexOf('a.b') >= 0), r.join('|'));
    r = one('docs/x.md', '`[x](nul)`, [see it](../../q.ps1) and [file-relative](../src/q.ps1)\n');
    check('self: a link inside a code span is no link; a link out of the repo is unresolved; ../ from a sub-folder resolves',
        r.length === 2 && has(r, 'link:bad:../../q.ps1') && has(r, 'link:ok:../src/q.ps1'), r.join('|'));
    r = one('a.rs', '// [Get-Foo](src/q.ps1) [Get-Bar](src/q.ps1) [src/q.ps1](src/q.ps1) [int]($x) [a::b](crate::a::b) [q](src/q.ps1#L12)\n');
    check('self: a symbol link resolves, a symbol missing from the file does not, a path or a cast is no symbol',
        has(r, 'symbol:ok:Get-Foo (src/q.ps1)') && has(r, 'symbol:bad:Get-Bar (src/q.ps1)') && !r.some(x => x.startsWith('symbol:') && x.indexOf('src/q.ps1 (src') >= 0)
        && r.filter(x => x.startsWith('symbol:')).length === 2 && !r.some(x => x.indexOf('crate') >= 0), r.join('|'));
    check('self: a line-anchor link is always unresolved', has(r, 'lineref:bad:src/q.ps1#L12'), r.join('|'));
    r = one('a.rs', '// https://github.com/x/y/blob/abc/lib.rs#L72-L79\n');
    check('self: a line anchor in a URL is not the repo\'s', r.length === 0, r.join('|'));

    check('self: an <a id> anchor is a target', indexDoc('- <a id="by-id"></a>**x**\n').slugs.has('by-id'));
    const idx = indexDoc('# T\n\n```\n## Fenced\n```\n\n## Real one\n\n### 3.1 Numbered\n\n## Dup\n\n## Dup\n');
    check('self: a heading inside a code fence is not indexed', idx.titles.indexOf('Fenced') < 0 && idx.titles.indexOf('Real one') >= 0, idx.titles.join('|'));
    check('self: a numbered heading gives its number, a repeated heading its -1 slug', idx.nums.has('3.1') && idx.slugs.has('dup-1') && idx.slugs.has('real-one'));
    const crlf = parseFile(ctx, 'a.rs', '// Deferred: DEFERRED.md "A console\r\n// on macOS"\r\n');
    check('self: CRLF sources read the same as LF', crlf.length === 1 && crlf[0].res === 'ok', JSON.stringify(crlf));

    // ---- headings, leads and tags
    r = one('a.rs', '// DEFERRED.md "the phone", DEFERRED.md "Native verbs", DEFERRED.md "Restart on new code",\n'
        + '// DEFERRED.md "code lead, then a tail", DEFERRED.md "An italic lead", DEFERRED.md "Run it for real"\n');
    check('self: a bold or italic lead-in (its tag, closing dot or colon, and code ticks dropped) and a heading up to its colon are titles',
        r.filter(x => x.startsWith('title:ok:')).length === 6, r.join('|'));
    r = one('a.rs', '// TESTING.md S53, TESTING.md S99\n');
    check('self: a step id written in the by-hand file resolves too', has(r, 'step:ok:TESTING.md S53') && has(r, 'step:bad:TESTING.md S99'), r.join('|'));
    r = one('a.rs', '// DEFERRED.md "Hidden by a comment" and DEFERRED.md "Last one"\n');
    check('self: a heading inside an HTML comment is not indexed, the one after it is',
        has(r, 'title:ok:DEFERRED.md "Last one"') && r.some(x => x.startsWith('title:bad:') && x.indexOf('Hidden') >= 0), r.join('|'));
    r = one('a.rs', '// TESTING.md S77, TESTING.md S59, TESTING.md S35\n');
    check('self: a bold step id in mid-sentence is no definition',
        has(r, 'step:bad:TESTING.md S77') && has(r, 'step:ok:TESTING.md S59') && has(r, 'step:ok:TESTING.md S35'), r.join('|'));

    // ---- title lead shapes
    r = one('a.rs', '// of DEFERRED.md: "A console on macOS"; TESTING.md ("The panel end to end, M9a").\n');
    check('self: a colon after the doc, and a bracket before the quote, are read', r.filter(x => x.startsWith('title:ok:')).length === 2, r.join('|'));
    r = one('a.rs', '// DEFERRED.md "A console on macOS", "No such one"\n// (then "Last one")\n');
    check('self: later titles of a list that names the doc once are checked',
        has(r, 'title:ok:DEFERRED.md "A console on macOS"') && has(r, 'title:ok:DEFERRED.md "Last one"')
        && has(r, 'title:bad:DEFERRED.md "No such one"'), r.join('|'));
    r = one('a.rs', '// DEFERRED.md "A console\n// on\n// macOS" wrapped over three lines\n');
    check('self: a title wrapped over three comment lines resolves', has(r, 'title:ok:DEFERRED.md "A console on macOS"'), r.join('|'));
    r = one('a.rs', '// SPEC 3.6 "Failure", SPEC 3.6 "Alerts", README "Cyberdeck in Claude Desktop", README "Gone title"\n');
    check('self: a bare SPEC (with a number) and a bare README head a title cite',
        has(r, 'title:ok:SPEC "Failure"') && has(r, 'title:ok:SPEC "Alerts"') && has(r, 'title:ok:README "Cyberdeck in Claude Desktop"')
        && r.some(x => x.startsWith('title:bad:README "Gone title')), r.join('|'));
    r = one('a.rs', "// DEFERRED 'A console on macOS' and README \u201cCyberdeck in Claude Desktop\u201d, DEFERRED.md 'Not there'\n");
    check('self: single and curly quotes open a title', has(r, 'title:ok:DEFERRED "A console on macOS"')
        && has(r, 'title:ok:README "Cyberdeck in Claude Desktop"') && r.some(x => x.startsWith('title:bad:') && x.indexOf('Not there') >= 0), r.join('|'));
    r = one('docs/x.md', "FUTURE_WORK.md's \"2 to 4 days\" counted it; README's panel is old; DEFERRED.md's \"A console on macOS\"\n");
    check('self: a possessive on the doc is a title only if it resolves; the apostrophe is no quote',
        r.length === 2 && r[0] === 'title:unbound:FUTURE_WORK.md "2 to 4 days"' && has(r, 'title:ok:DEFERRED.md "A console on macOS"'), r.join('|'));
    r = one('a.rs', 'let a = ["DEFERRED.md",\n    "x"];\nlet b = "TESTING.md"\nfoo();\n');
    check('self: a closing quote at the end of a line is no opening quote', r.length === 0, r.join('|'));
    r = one('a.rs', '// DEFERRED.md "x = y;"\n');
    check('self: a title that reads as code is counted unbound, not dropped', r.length === 1 && r[0].startsWith('title:unbound:'), r.join('|'));
    r = one('a.rs', '// DEFERRED.md "Gone title" ... and then\nlet x = 1;\n');
    const r2 = one('a.rs', '// DEFERRED.md "Gone title" ... and then\nlet x = 2; // changed\n');
    check('self: the key of an unresolved title does not depend on the code below it', r.length === 1 && r[0] === r2[0], r.join('|') + ' vs ' + r2.join('|'));

    // ---- section cites
    r = one('docs/m-spec.md', 'Own: (' + S + '4.2), ' + S + '3.6 to 4.2, ' + S + '9 and ' + S + '4.8; SPEC ' + S + '4.8, ' + S + '3.10; docs/other-spec.md: ' + S + '1 and ' + S + '2.1.\n');
    check('self: a bare section sign in a spec is its own, a list follows it, and one after another doc named with a colon is unbound',
        has(r, 'section:ok:docs/m-spec.md 4.2') && has(r, 'section:ok:docs/m-spec.md 3.6') && has(r, 'section:ok:docs/m-spec.md 9')
        && has(r, 'section:bad:docs/m-spec.md 4.8') && has(r, 'section:ok:SPEC 4.8') && has(r, 'section:ok:SPEC 3.10')
        && has(r, 'section:unbound:' + S + '1') && has(r, 'section:unbound:' + S + '2.1'), r.join('|'));
    r = one('docs/m-spec.md', 'The phone spec\'s ' + S + '3.3 and M6\'s ' + S + '6.5; `native/SPEC.md` ' + S + '4.5; TESTING ' + S + '2.\n\nThe spec\'s ' + S + '4.2.\n');
    check('self: a section sign after a qualifier, a possessive or a named doc is unbound; "the spec" is its own',
        has(r, 'section:unbound:' + S + '3.3') && has(r, 'section:unbound:' + S + '6.5') && has(r, 'section:unbound:' + S + '4.5')
        && has(r, 'section:unbound:' + S + '2') && has(r, 'section:ok:docs/m-spec.md 4.2'), r.join('|'));
    r = one('a.rs', '// (' + S + '4.2) with docs/m-spec.md, and one more ' + S + '9\n');
    check('self: in a file that is no spec, a bare section sign binds to the one spec it names',
        has(r, 'section:ok:docs/m-spec.md 4.2') && has(r, 'section:ok:docs/m-spec.md 9'), r.join('|'));
    r = one('b.rs', '// (' + S + '4.2)\n');
    check('self: a bare section sign in a file that names no spec is unbound', has(r, 'section:unbound:' + S + '4.2'), r.join('|'));
    r = one('a.rs', '// docs/m-spec.md, 1.5.7 shipped it; docs/m-spec.md, 4.2 says\n');
    check('self: a three-part number after "doc," is a version, a two-part one a section',
        r.length === 1 && has(r, 'section:ok:docs/m-spec.md 4.2'), r.join('|'));
    r = one('a.rs', '// docs/gone-spec.md 3, docs/flat-spec.md 1, gaps.md 3, MEMORY.md 2, docs/x.md 1, SPEC 1.2.3.4, SPEC 3.6\n');
    check('self: a spec doc that is gone or has no numbers, and another gone .md, are unresolved; a doc outside the repo and one with no numbers are not',
        has(r, 'section:bad:docs/gone-spec.md 3') && has(r, 'section:bad:docs/flat-spec.md 1') && has(r, 'section:bad:gaps.md 3')
        && !r.some(x => x.indexOf('MEMORY') >= 0 || x.indexOf('docs/x.md') >= 0 || x.indexOf('1.2.3') >= 0) && has(r, 'section:ok:SPEC 3.6'), r.join('|'));
    const lone = makeCtx(fakeRepo({ 'a.rs': '', 'docs/x.md': '# X\n' }));
    r = parseFile(lone, 'a.rs', '// SPEC 3.6 and native/SPEC.md 2\n').map(c => c.cls + ':' + c.res);
    check('self: SPEC with no native/SPEC.md in the repo is unresolved, not skipped', r.length === 2 && r.every(x => x === 'section:bad'), r.join('|'));

    // ---- steps
    r = one('a.rs', '// S35 in TESTING, S59 (TESTING.md, TESTING.md S35, S59 and M9a, TESTING.md steps S35 and S99\n');
    check('self: "S35 in TESTING", "S59 (TESTING.md" and the rest of a step list are read',
        has(r, 'step:ok:TESTING.md S35') && has(r, 'step:ok:TESTING.md S59') && has(r, 'step:ok:TESTING.md M9a') && has(r, 'step:bad:TESTING.md S99'), r.join('|'));
    r = one('a.rs', '// TESTING.md step 3, step 4 of TESTING, spec 2026, SPEC 1.2.3.4, TESTING.md 3 times\n');
    check('self: "TESTING.md step 3", a year after "spec" and a four-part version are no cites', r.length === 0, r.join('|'));

    // ---- links and symbols
    r = one('docs/x.md', 'See [a](docs/x.md "a title"), [b](docs/x.md#heading-two "t").\n');
    check('self: a link with a title text resolves', r.filter(x => x.startsWith('link:ok:')).length === 2, r.join('|'));
    r = one('a.rs', '// [real_fn](src/m.rs) [ghost_fn](src/m.rs) [Owner.field](src/m.rs) [Nobody.field](src/m.rs) [Get-Foo](src/q.ps1) [Get-Ghost](src/q.ps1) [Get-Used](src/q.ps1) [spec](docs/x.md) [a](a.md)\n');
    check('self: a symbol must be defined in its file; a call or a word in a comment is no definition',
        has(r, 'symbol:ok:real_fn (src/m.rs)') && has(r, 'symbol:bad:ghost_fn (src/m.rs)') && has(r, 'symbol:ok:Get-Foo (src/q.ps1)')
        && has(r, 'symbol:bad:Get-Ghost (src/q.ps1)') && has(r, 'symbol:bad:Get-Used (src/q.ps1)'), r.join('|'));
    check('self: Type.member needs the type in the file too', has(r, 'symbol:ok:Owner.field (src/m.rs)') && has(r, 'symbol:bad:Nobody.field (src/m.rs)'), r.join('|'));
    check('self: in code a link to a doc counts when written as a path, "[a](a.md)" is a fixture', has(r, 'link:ok:docs/x.md') && !r.some(x => x === 'link:bad:a.md'), r.join('|'));

    // ---- definitions
    let defs = definedNames('rs', 'pub const fn a() {}\npub(crate) const unsafe fn b() {}\nasync fn c() {}\nunsafe fn d() {}\nextern "C" fn e() {}\npub const MAX: u8 = 1;\nconst S: &str = "x";\n');
    check('self: a Rust const fn, async fn, unsafe fn and extern fn define their own name, a const defines itself',
        ['a', 'b', 'c', 'd', 'e', 'MAX', 'S'].every(n => defs.has(n)) && !defs.has('fn') && !defs.has('unsafe'), Array.from(defs).join('|'));
    defs = definedNames('js', 'const { a, b: c, d = 1 } = require("x");\nconst {\n    e,\n    // note\n    f: g,\n} = require("y");\nmodule.exports = { h, i: j };\nmodule.exports = {\n    k,\n    l,\n};\nconst { notReq } = other();\n');
    check('self: JS names from module.exports = { ... } and const { ... } = require(...), on one line or over several',
        ['a', 'c', 'd', 'e', 'g', 'h', 'i', 'k', 'l'].every(n => defs.has(n)) && !defs.has('notReq'), Array.from(defs).join('|'));
    defs = definedNames('rs', 'slint::slint! {\n    component A {\n        callback clicked(int);\n        function pick() {}\n        in property <int> count;\n    }\n}\n');
    check('self: a slint! macro in a .rs file defines its callbacks, functions and properties', ['A', 'clicked', 'pick', 'count'].every(n => defs.has(n)), Array.from(defs).join('|'));
    defs = definedNames('rs', 'pub fn real() {} // function ghost, callback phantom\nlet u = "http://x"; fn after_url() {}\nlet t = "a // b"; fn after_str() {}\n');
    check('self: a trailing // comment in Rust defines nothing, a // in a URL or a string is no comment',
        defs.has('real') && !defs.has('ghost') && !defs.has('phantom') && defs.has('after_url') && defs.has('after_str'), Array.from(defs).join('|'));
    defs = definedNames('ps1', 'function Real { } # function ghost\n$s = "x #y"; function Kept { }\nWrite-Host "http://a#b" ; function Url { }\n');
    check('self: a trailing # comment in PowerShell defines nothing, a # in a string or a URL is no comment',
        defs.has('real') && !defs.has('ghost') && defs.has('kept') && defs.has('url'), Array.from(defs).join('|'));

    // ---- symbol owners
    check('self: Type.member needs the type DEFINED in the file, not just named in a comment',
        symbolIn(ctx, 'Real.x', 'src/c.rs') && !symbolIn(ctx, 'Ghost.f', 'src/c.rs') && !symbolIn(ctx, 'Ghost::f', 'src/c.rs'));
    check('self: an owner is the file stem, crate, self or super, or a module on the file\'s path; src, a folder above the crate and any other name are not',
        symbolIn(ctx, 'c::f', 'src/c.rs') && symbolIn(ctx, 'crate::f', 'src/c.rs') && !symbolIn(ctx, 'src::f', 'src/c.rs')
        && symbolIn(ctx, 'sub::g', 'src/sub/mod.rs') && !symbolIn(ctx, 'src::g', 'src/sub/mod.rs') && !symbolIn(ctx, 'other::g', 'src/sub/mod.rs')
        && symbolIn(ctx, 'foo_bar::live::x::run', 'crates/foo-bar/src/live/x.rs') && symbolIn(ctx, 'live::run', 'crates/foo-bar/src/live/x.rs')
        && !symbolIn(ctx, 'crates::run', 'crates/foo-bar/src/live/x.rs') && !symbolIn(ctx, 'src::run', 'crates/foo-bar/src/live/x.rs'));
    check('self: the owner of a method is a type the file has an impl for, though another file defines the type',
        symbolIn(ctx, 'Widget.go', 'crates/foo-bar/src/live/x.rs') && symbolIn(ctx, 'Widget::go', 'crates/foo-bar/src/live/x.rs')
        && !symbolIn(ctx, 'Gadget.go', 'crates/foo-bar/src/live/x.rs') && !symbolIn(ctx, 'Show.go', 'crates/foo-bar/src/live/x.rs'));

    // ---- cites out of this repo
    r = one('a.rs', '// hud-spec 3.7, tracker-spec.md section 1, docs/hud-spec.md "A title", design/tracker-spec.md 2 and gone-spec 3.8\n');
    check('self: a cite of a design-repo doc (hud-spec, tracker-spec) is skipped, not unresolved and not unbound; another missing spec is not',
        r.length === 1 && has(r, 'section:bad:gone-spec 3.8'), r.join('|'));
    r = one('docs/x.md', "AS-BW's DEFERRED.md: \"No coredump partition\", and AS-BW's x-spec 4.2; the README's panel; DEFERRED.md \"No coredump partition\"\n");
    check('self: a doc token after a capitalised name\'s possessive is another project\'s doc and is skipped; the same title unprefixed is checked',
        r.length === 1 && r[0] === 'title:bad:DEFERRED.md "No coredump partition"', r.join('|'));

    // ---- one very long line
    const shapes = ['[', '`', '<!--', '](', '#', 'a.md ', ' ', '*', '# ', 'S1 TESTING.md ', '3.6 of SPEC ', ' x#', 'a.#L'];
    let slowest = 0, slowShape = '';
    for (const sh of shapes) {
        // one far over the cap, one at the cap (the bounded scans run on it)
        const bodies = [200000, MAX_MD_LINE].map(n => sh.repeat(Math.ceil(n / sh.length)).slice(0, n));
        for (const body of bodies.concat(bodies.map(b => '# ' + b), bodies.map(b => '- **' + b))) {
            const t0 = Date.now();
            parseFile(ctx, 'docs/x.md', body + '\n\nSee [a](docs/x.md).\n');
            indexDoc(body + '\n');
            const ms = Date.now() - t0;
            if (ms > slowest) { slowest = ms; slowShape = JSON.stringify(sh); }
        }
    }
    check('self: a 200000-character line parses in well under a second (slowest ' + slowest + ' ms on ' + slowShape + ')', slowest <= 1000);
    r = one('docs/x.md', 'x '.repeat(30000) + '[a](src/nope.ps1)\n\nSee [b](src/nope.ps1).\n');
    check('self: a line over the cap is not scanned for links, the next line is', r.length === 1 && has(r, 'link:bad:src/nope.ps1'), r.join('|'));
    check('self: an unclosed <!-- on a long line opens a comment, a closed one does not', indexDoc('<!--'.repeat(5) + ' x\n## In comment\n-->\n## Out\n').titles.indexOf('In comment') < 0
        && indexDoc('<!-- a --> ## b <!-- c -->\n## Out\n').titles.indexOf('Out') >= 0);

    // ---- a title that is the opening words of a block
    const prose = makeCtx(fakeRepo({
        'a.rs': '',
        'README.md': '# R\n\n## The README\'s panel frame is no longer drawn\n\n## Solo\n\n## Alpha, beta gamma\n\n## Run it for real: gemini\n\n'
            + '**A named field holding another scalar** is an alias.\n\nMood ids are a closed set of five words.\n\n| Event | Meaning |\n|---|---|\n| After a send: the card clears | one |\n\n'
            + 'Everything it writes is in `data/` beside the exe.\n\n- **Fixed: a job that waits for you to leave its tab starts when you\n  leave.** more\n\n'
            + '<!--\nHidden paragraph that is commented out\n-->\n\n```\nFenced paragraph start\n```\n\nA wrapped paragraph line one\ncontinues with mid words here.\n'
    }));
    const prow = text => parseFile(prose, 'a.rs', text).map(c => c.cls + ':' + c.res + ':' + c.text);
    r = prow('// README "The README\'s panel frame", README "A named field", README "mood ids", README "after a send", README "Everything it writes is in data/",\n'
        + '// README "a job that waits for you to leave its tab starts when you leave", README "Run it for real", README "Solo", README "Alpha, beta gamma"\n');
    check('self: a title that is the opening words of a heading, a lead-in, a paragraph, a table cell or a lead-in without its label resolves',
        r.length === 9 && r.every(x => x.startsWith('title:ok:')), r.join('|'));
    r = prow('// README "Mood", README "Alpha", README "Mood id", README "Hidden paragraph", README "Fenced paragraph", README "continues with mid words", README "The README"\n');
    check('self: one word that opens a paragraph, a cut inside a word, a comment, a fence and a line inside a paragraph do not resolve; a one-word leading phrase up to a comma does',
        r.filter(x => x.startsWith('title:bad:')).length === 5 && r.filter(x => x.startsWith('title:ok:')).length === 2 && has(r, 'title:ok:README "The README"') && has(r, 'title:ok:README "Alpha"'), r.join('|'));

    // ---- what was deleted
    const was = makeCtx(fakeRepo({
        'tests/cites-deleted.txt': '# c\nsrc/gone.ps1\t-\nsrc/gone.ps1\tGet-Old\nsrc/q.ps1\tGet-Cut\nsrc/q.ps1\tGet-Foo\n',
        'src/q.ps1': 'function Get-Foo { }\n', 'docs/x.md': '# X\n'
    }));
    const del = text => parseFile(was, 'docs/x.md', text).map(c => c.cls + ':' + c.res + ':' + c.text);
    const okd = del('[Get-Cut](src/q.ps1) [get-old](src/gone.ps1) [the old file](../src/gone.ps1) [src/gone.ps1](src/gone.ps1)\n');
    check('self: a link to a listed name, or to a listed file, resolves', okd.length === 5 && okd.every(x => x.indexOf(':ok:') > 0), okd.join('|'));
    const bad = del('[Get-Never](src/q.ps1) [Get-Never](src/gone.ps1) [Get-Old](src/other.ps1)\n');
    check('self: a link to a name neither listed nor defined, or to a file neither listed nor there, still fails',
        bad.filter(x => x.indexOf(':bad:') > 0).length === 3, bad.join('|'));
    check('self: a listed name that is defined again is named', backAgain(was).join() === 'src/q.ps1 get-foo', backAgain(was).join());

    // ---- keys and the listing
    check('self: a key holds no character outside ASCII, whether in the cite or in the path, and the path is NFC first',
        entryKey('link', 'caf\u00e9.md', 'x') === 'link\tcaf\\u00e9.md\tx' && entryKey('link', 'cafe\u0301.md', 'x') === entryKey('link', 'caf\u00e9.md', 'x'));
    const me = path.relative(ROOT, __filename).split(path.sep).join('/');
    const lr = listedRepo(ROOT, [me, 'gone/x.md', 'also-not-listed-' + me]);
    check('self: only a listed name that is on the disk exists; its folders do; a wrong case, an unlisted file and a vanished one do not',
        lr.exists(me) && lr.isFile(me) && lr.exists(dirOf(me)) && !lr.isFile(dirOf(me)) && !lr.exists(me.toUpperCase()) && !lr.exists('README.md') && !lr.exists('gone/x.md')
        && !lr.exists('gone') && lr.files.size === 1, Array.from(lr.files).join('|'));

    // ---- the list and the verdicts
    const known = parseKnown('# c\nlink\ta.md\tgone.md\nlink\tb.md\tstill.md\n');
    const stale = staleEntries(known, new Set(['link\tb.md\tstill.md']));
    check('self: a known entry that no longer dangles is stale', stale.length === 1 && stale[0] === 'link\ta.md\tgone.md', stale.join('|'));
    const cs = [
        { cls: 'link', res: 'bad', key: 'link\tb.md\tstill.md' },
        { cls: 'link', res: 'bad', key: 'link\tc.md\tnewly-dead.md' },
        { cls: 'link', res: 'ok', key: 'link\td.md\tfine.md' },
        { cls: 'section', res: 'unbound', key: 'section\te.md\tspec 4' }
    ];
    const keys = judge(cs, known);
    check('self: a dangling cite not in the list is new, one in it known, and a resolved or unbound one is neither',
        cs.map(c => c.verdict).join() === 'known,new,ok,unbound' && keys.size === 2, cs.map(c => c.verdict).join());
    check('self: a character outside ASCII is written as \\uXXXX in a key', entryKey('title', 'a.md', 'x \u2026 y') === 'title\ta.md\tx \\u2026 y');
}

// ---------------------------------------------------------------- main

function main() {
    const args = process.argv.slice(2);
    const list = args.indexOf('--list') >= 0;
    const write = args.indexOf('--write-known') >= 0;
    if (args.some(a => a !== '--list' && a !== '--write-known') || (list && write)) {
        console.error('usage: node tests/cites-check.js [--list | --write-known]');
        process.exit(1);
    }
    const t0 = Date.now();
    if (list) say = s => console.error(s);
    selfTest();
    if (failed) {
        console.error('\n  the parser self-test failed; the repo was not scanned');
        process.exitCode = 1;
        return;
    }

    const repo = realRepo(ROOT);
    const cites = scan(repo);
    const knownPath = path.join(ROOT, KNOWN_FILE);
    const known = fs.existsSync(knownPath) ? parseKnown(fs.readFileSync(knownPath, 'utf8')) : new Set();
    const badKeys = judge(cites, known);

    if (write) {
        const lines = Array.from(badKeys).sort();
        fs.writeFileSync(knownPath, HEADER.concat(lines).join('\n') + '\n');
        console.log('  wrote ' + KNOWN_FILE + ': ' + lines.length + ' entries');
        return;
    }
    if (list) {
        for (const c of cites) console.log([c.cls, c.verdict, c.rel + ':' + c.line, c.text, c.target].join('\t'));
        return;
    }

    const UNBOUND = {
        title: ' unbound (a phrase quoted from the doc, or text that reads as code)',
        section: ' unbound (a "spec" or section sign with no one doc to mean)'
    };
    for (const cls of ['title', 'section', 'step', 'link', 'symbol', 'lineref']) {
        const mine = cites.filter(c => c.cls === cls);
        const n = v => mine.filter(c => c.verdict === v).length;
        const parts = [mine.length + ' cites', n('ok') + ' resolved', n('known') + ' known-unresolved'];
        if (UNBOUND[cls]) parts.push(n('unbound') + UNBOUND[cls]);
        check(cls + ': ' + parts.join(', ') + (n('new') ? ', ' + n('new') + ' NEW unresolved' : ''), n('new') === 0);
        for (const c of mine.filter(x => x.verdict === 'new')) say('        ' + c.rel + ':' + c.line + '  ' + c.cls + '  ' + c.text + '  ' + c.why);
    }
    const back = backAgain(makeCtx(repo));
    check('deleted list: nothing on it is in the tree', back.length === 0);
    for (const b of back) say('        back  ' + b);
    const stale = staleEntries(known, badKeys);
    check('known list: every entry still dangles (' + known.size + ' entries)', stale.length === 0);
    for (const k of stale) say('        stale  ' + k.replace(/\t/g, '  '));
    // whoever meets a failure may never have heard of this check: say what mends it
    if (cites.some(c => c.verdict === 'new')) say('        a NEW cite points at nothing: mend the cite or what it names (TESTING.md "Citations")');
    if (stale.length) say('        a stale line resolves again or its cite is gone: delete the line from ' + KNOWN_FILE);
    // the elapsed time assumes a quiet machine: most of it is git listing the files
    console.log('');
    console.log('  ' + (total - failed) + ' passed, ' + failed + ' failed  (' + ((Date.now() - t0) / 1000).toFixed(1) + ' s)');
    process.exitCode = failed > 0 ? 1 : 0;
}

main();
