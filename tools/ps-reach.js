#!/usr/bin/env node
'use strict';
// Which PowerShell is still reached: what D1 and D2 may delete.
//
//   node tools/ps-reach.js [--drop a,b] [--cut f,g] [--generators x,y] [--json out.json]
//
// A function is reached when its name is mentioned - strings in, comments out -
// by a root or by a reached function. That is an over-approximation, except
// for names built at run time, which are printed to be read by hand.
// Roots: the loader, shell.ps1, thin.ps1, the top level of every part that
// stays, the command names (src/shell.ps1's list), extension/*.js, the
// installers, and the vector generators given by --generators (none without
// it: what each generator alone would need is printed instead).
// --drop names files of src/ to treat as deleted, --cut functions: what is
// being deleted while something that stays still says its name.
// PowerShell's own parser reads the scripts (pwsh, or CHATQ_PWSH).

const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const root = path.resolve(__dirname, '..');
const argv = process.argv.slice(2);
const opt = n => { const i = argv.indexOf(n); return i < 0 ? '' : argv[i + 1]; };
const drop = (opt('--drop') || 'native-step,overlay-step,ask-hook,agy-hub-run,codex-sidebar-run,agyhub,codex-appserver,overlay-host,overlay-mac,phone-setup-ops,host-work')
    .split(',').filter(Boolean);
const cut = (opt('--cut') || 'Invoke-ChatqWatchLoop').toLowerCase().split(',').filter(Boolean);
const keptGen = (opt('--generators') || '').split(',').filter(Boolean);

const ls = (d, re) => fs.existsSync(path.join(root, d))
    ? fs.readdirSync(path.join(root, d)).filter(f => re.test(f)).map(f => `${d}/${f}`) : [];
const psFiles = [
    'Chat-Session-Agent-Mk5.ps1', 'install.ps1',
    ...ls('src', /\.ps1$/), ...ls('tools', /\.ps1$/),
    ...ls('tests/vectors', /\.ps1$/), ...ls('tests/vectors/oracle', /\.ps1$/),
];

// each file with its comments blanked, its functions and the places a name is built
const dumper = `
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$root = $env:PSREACH_ROOT
$out = foreach ($rel in ($env:PSREACH_FILES -split '\\|')) {
    $tokens = $null; $errors = $null
    $text = [IO.File]::ReadAllText((Join-Path $root $rel))
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($text, [ref]$tokens, [ref]$errors)
    if ($errors) { throw "$rel does not parse: $($errors[0].Message)" }
    $code = New-Object System.Text.StringBuilder $text
    $queue = New-Object System.Collections.Generic.Stack[object]
    $queue.Push($tokens)
    while ($queue.Count) {
        foreach ($t in $queue.Pop()) {
            if ($t.Kind -eq 'Comment') {
                for ($i = $t.Extent.StartOffset; $i -lt $t.Extent.EndOffset; $i++) { if ($code[$i] -ne [char]10) { $code[$i] = [char]32 } }
            }
            elseif ($t.PSObject.Properties['NestedTokens'] -and $t.NestedTokens) { $queue.Push($t.NestedTokens) }
        }
    }
    $funcs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true) | ForEach-Object {
        @{ name = $_.Name -replace '^(script|global|local):', ''; start = $_.Extent.StartOffset; end = $_.Extent.EndOffset
           line = $_.Extent.StartLineNumber; lines = $_.Extent.EndLineNumber - $_.Extent.StartLineNumber + 1 } })
    $built = @($ast.FindAll({ param($n)
        ($n -is [System.Management.Automation.Language.CommandAst] -and (
            ($n.InvocationOperator -ne 'Unknown' -and $n.CommandElements[0] -isnot [System.Management.Automation.Language.StringConstantExpressionAst] -and $n.CommandElements[0] -isnot [System.Management.Automation.Language.ScriptBlockExpressionAst]) -or
            $n.GetCommandName() -in 'Get-Command', 'gcm', 'Invoke-Expression', 'iex')) -or
        ($n -is [System.Management.Automation.Language.ExpandableStringExpressionAst] -and $n.Value -match '(Chat\\w*-?\\$|\\b[A-Z][a-z]+-\\$|function:[^ ]*\\$)')
    }, $true) | ForEach-Object { @{ line = $_.Extent.StartLineNumber; text = ($_.Extent.Text -split '\\r?\\n')[0] } })
    @{ file = $rel; code = $code.ToString(); funcs = $funcs; built = $built }
}
ConvertTo-Json -InputObject @($out) -Depth 5 -Compress
`;
const dumped = JSON.parse(cp.execFileSync(process.env.CHATQ_PWSH || 'pwsh',
    ['-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(dumper, 'utf16le').toString('base64')],
    { env: { ...process.env, PSREACH_ROOT: root, PSREACH_FILES: psFiles.join('|') }, maxBuffer: 1 << 28, encoding: 'utf8' }));
const files = Object.fromEntries(dumped.map(f => [f.file, f]));

const part = f => (/^src\/(.+)\.ps1$/.exec(f) || [])[1];
const isDropped = f => drop.includes(part(f));
const engine = f => f === 'Chat-Session-Agent-Mk5.ps1' || f.startsWith('src/');

// the functions of the loader and src/, and the text that is each one's own
const nodes = new Map();   // lower name -> { name, defs: [{file, line, lines}], text }
const top = {};            // file -> its text outside every function
for (const f of dumped) {
    const inner = [...f.funcs].sort((a, b) => a.start - b.start);
    // the text of [from, to) with the functions defined inside it taken out
    const own = (from, to, self) => {
        let s = '', at = from;
        for (const c of inner) {
            if (c === self || c.start < at || c.end > to) continue;
            s += f.code.slice(at, c.start) + ' ';
            at = c.end;
        }
        return s + f.code.slice(at, to);
    };
    top[f.file] = own(0, f.code.length, null);
    if (!engine(f.file)) continue;
    for (const fn of inner) {
        const k = fn.name.toLowerCase();
        if (!nodes.has(k)) nodes.set(k, { name: fn.name, defs: [], text: '' });
        const n = nodes.get(k);
        n.defs.push({ file: f.file, line: fn.line, lines: fn.lines });
        n.text += own(fn.start, fn.end, fn) + '\n';
    }
}

// every defined name a text mentions
const nameRe = /[A-Za-z][\w]*(?:-[A-Za-z]\w*)*/g;
const mentions = text => {
    const out = new Set();
    for (const m of text.match(nameRe) || []) if (nodes.has(m.toLowerCase())) out.add(m.toLowerCase());
    return out;
};
const uses = new Map([...nodes].map(([k, n]) => [k, mentions(n.text)]));

const stripJs = s => s.replace(/\/\*[\s\S]*?\*\//g, ' ').replace(/^\s*\/\/.*$/gm, ' ').replace(/\s\/\/\s.*$/gm, ' ');
const commands = (/\$script:ChatShellCommands = ([\s\S]*?)\r?\n\r?\n/.exec(files['src/shell.ps1'].code) || [, ''])[1]
    .match(/'[\w-]+'/g).map(s => s.slice(1, -1).toLowerCase());

// root groups: label -> names
const groups = new Map();
const addRoot = (label, names) => {
    const s = groups.get(label) || new Set();
    for (const n of names) if (nodes.has(n)) s.add(n);
    groups.set(label, s);
};
addRoot('commands', commands);
addRoot('loader', mentions(top['Chat-Session-Agent-Mk5.ps1']));
// what the loader defines itself is what a process from before calls by name
for (const n of nodes.values()) if (n.defs.some(d => d.file === 'Chat-Session-Agent-Mk5.ps1')) addRoot('loader', [n.name.toLowerCase()]);
for (const f of Object.keys(files)) {
    if (!f.startsWith('src/') || isDropped(f)) continue;
    addRoot(`top level of ${f}`, mentions(top[f]));
}
for (const n of nodes.values()) {
    if (n.defs.some(d => d.file === 'src/shell.ps1' || d.file === 'src/thin.ps1')) addRoot('shell.ps1 and thin.ps1', [n.name.toLowerCase()]);
}
for (const f of ls('extension', /\.js$/)) addRoot(f, mentions(stripJs(fs.readFileSync(path.join(root, f), 'utf8'))));
for (const f of psFiles.filter(f => f === 'install.ps1' || f.startsWith('tools/'))) {
    addRoot(f, mentions(files[f].funcs.length ? files[f].code : top[f]));
}
const genText = f => files[f].code;
const generators = psFiles.filter(f => /^tests\/vectors\/[^/]+\.ps1$/.test(f) && !/\/(common|live|live-run|live-sums)\.ps1$/.test(f));
const genName = f => path.basename(f, '.ps1');
for (const f of generators.filter(f => keptGen.includes(genName(f)))) addRoot(f, mentions(genText(f)));
if (keptGen.length) addRoot('tests/vectors/common.ps1', mentions(genText('tests/vectors/common.ps1')));

const allRoots = new Set([...groups.values()].flatMap(s => [...s]));
// reached from the roots, never entering a skipped name; parent = how it was first reached
const reach = (roots, skip) => {
    const parent = new Map();
    const q = [];
    const out = k => k === skip || cut.includes(k);
    for (const r of roots) if (!out(r) && !parent.has(r)) { parent.set(r, null); q.push(r); }
    for (let i = 0; i < q.length; i++) {
        for (const u of uses.get(q[i])) if (!out(u) && !parent.has(u)) { parent.set(u, q[i]); q.push(u); }
    }
    return parent;
};
const reached = reach(allRoots);

const lines = k => nodes.get(k).defs.reduce((s, d) => s + d.lines, 0);
const sum = ks => [...ks].reduce((s, k) => s + lines(k), 0);
const say = s => console.log(s);

say('== roots');
for (const [label, s] of groups) if (s.size) say(`${label}: ${[...s].map(k => nodes.get(k).name).sort().join(' ')}`);
say(`dropped files: ${drop.filter(d => files[`src/${d}.ps1`]).join(' ')}`);
say(`cut functions: ${cut.join(' ') || 'none'}`);
say(`kept generators: ${keptGen.join(' ') || 'none'}`);

say('\n== functions reached from a dropped file (they keep living there)');
for (const k of [...reached.keys()].sort()) {
    for (const d of nodes.get(k).defs) {
        if (!isDropped(d.file)) continue;
        const via = [];
        for (let x = k; x; x = reached.get(x)) via.push(nodes.get(x).name);
        const from = [...groups].find(([, s]) => s.has(via[via.length - 1].toLowerCase()));
        say(`${d.file} ${via[0]} (${d.lines}): ${via.reverse().join(' > ')} [${from ? from[0] : '?'}]`);
    }
}

say('\n== files');
const srcFiles = Object.keys(files).filter(engine).sort();
const gone = [...nodes.keys()].filter(k => !reached.has(k));
for (const f of srcFiles) {
    const inFile = [...nodes].filter(([, n]) => n.defs.some(d => d.file === f));
    const lost = inFile.filter(([k]) => !reached.has(k));
    const ll = lost.reduce((s, [, n]) => s + n.defs.filter(d => d.file === f).reduce((a, d) => a + d.lines, 0), 0);
    const all = fs.readFileSync(path.join(root, f), 'utf8').split('\n').length;
    say(`${f}: ${all} lines, ${inFile.length} functions, ${lost.length} unreachable (${ll} lines)${inFile.length && lost.length === inFile.length ? '  ALL' : ''}`);
}
say(`total: ${nodes.size} functions (${sum(nodes.keys())} lines), ${gone.length} unreachable (${sum(gone)} lines), ${reached.size} reached (${sum(reached.keys())} lines)`);

say('\n== unreachable functions');
for (const f of srcFiles) {
    const lost = gone.filter(k => nodes.get(k).defs.some(d => d.file === f)).sort();
    if (lost.length) say(`${f}: ${lost.map(k => `${nodes.get(k).name}(${lines(k)})`).join(' ')}`);
}

say('\n== what holds the most: lines no longer reached if this one function were gone');
const holds = [...reached.keys()]
    .filter(k => !commands.includes(k))
    .map(k => { const r = reach(allRoots, k); return [k, sum([...reached.keys()].filter(x => !r.has(x)))]; })
    .sort((a, b) => b[1] - a[1]).slice(0, 30);
for (const [k, n] of holds) {
    const via = [];
    for (let x = k; x; x = reached.get(x)) via.push(nodes.get(x).name);
    say(`${String(n).padStart(6)}  ${nodes.get(k).name}: ${via.reverse().join(' > ')}`);
}

say('\n== what each root alone holds');
for (const [label] of groups) {
    const others = new Set([...groups].filter(([l]) => l !== label).flatMap(([, s]) => [...s]));
    const r = reach(others);
    const only = [...reached.keys()].filter(x => !r.has(x));
    if (only.length) say(`${label}: ${only.length} functions, ${sum(only)} lines`);
}

say('\n== vector generators that need what is otherwise unreachable');
const live = [];
for (const f of generators) {
    const need = [...reach([...mentions(genText(f))]).keys()].filter(k => !reached.has(k));
    const direct = [...mentions(genText(f))].filter(k => !reached.has(k));
    if (!need.length) live.push(genName(f));
    else say(`${genName(f)}: ${need.length} (${sum(need)} lines), named: ${direct.map(k => nodes.get(k).name).join(' ')}`);
}
say(`need nothing more (${live.length}): ${live.join(' ')}`);
say(`common.ps1 needs: ${[...reach([...mentions(genText('tests/vectors/common.ps1'))]).keys()].filter(k => !reached.has(k)).map(k => nodes.get(k).name).join(' ')}`);

say('\n== script variables set only by what goes, read by what stays');
const setRe = /\$script:(\w+)(?:\[[^\]]*\]|\.\w+)*\s*(?:=|\+=)(?!=)/g;
const readRe = /\$(?:script:)?(\w+)/g;
const stays = [], goes = [];
for (const f of srcFiles) (isDropped(f) ? goes : stays).push(top[f]);
for (const [k, n] of nodes) {
    if (!reached.has(k)) goes.push(n.text); else stays.push(n.text);
}
const vars = (texts, re) => new Set(texts.flatMap(t => [...t.matchAll(re)].map(m => m[1].toLowerCase())));
const set = vars(stays, setRe), read = vars(stays, readRe);
const lostSet = vars(goes, setRe);
say([...lostSet].filter(v => read.has(v) && !set.has(v)).sort().join(' ') || 'none');

say('\n== names built at run time (read by hand)');
for (const f of srcFiles) for (const b of files[f].built) say(`${f}:${b.line}: ${b.text.trim().slice(0, 140)}`);

say('\n== unreachable names mentioned elsewhere');
const walk = d => fs.readdirSync(path.join(root, d), { withFileTypes: true }).flatMap(e => {
    if (['target', 'node_modules', '.sandbox', 'vectors', 'fixtures'].includes(e.name)) return [];
    const p = `${d}/${e.name}`;
    return e.isDirectory() ? walk(p) : [p];
});
const others = ['extension', 'native', 'tools', 'device', 'skins'].filter(d => fs.existsSync(path.join(root, d)))
    .flatMap(walk).concat('install.ps1', 'Chat-Session-Agent-Mk5.ps1').filter(f => /\.(js|rs|ps1|sh|py|slint|html|yml)$/.test(f));
const goneSet = new Set(gone);
for (const f of others) {
    const hit = new Set();
    for (const l of fs.readFileSync(path.join(root, f), 'utf8').split('\n')) {
        if (/^\s*(\/\/|\*|#)/.test(l)) continue;
        // a name inside quotes: code that could run it or say it
        for (const q of l.match(/(["'`])(?:(?!\1)[^\\]|\\.)*\1/g) || []) {
            for (const m of q.match(nameRe) || []) if (goneSet.has(m.toLowerCase())) hit.add(nodes.get(m.toLowerCase()).name);
        }
    }
    if (hit.size) say(`${f}: ${[...hit].join(' ')}`);
}

if (opt('--json')) {
    fs.writeFileSync(opt('--json'), JSON.stringify({
        gone: gone.map(k => ({ name: nodes.get(k).name, defs: nodes.get(k).defs })), liveGenerators: live,
    }, null, 1));
}
