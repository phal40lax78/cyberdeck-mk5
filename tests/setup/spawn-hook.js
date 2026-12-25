// The built chatq-overlay.exe started the way Claude Code starts a hook
// (docs/maintenance-spec.md 8.2, 10.1): by Node's child_process.spawn, stdin,
// stdout and stderr piped, no console window, the tool call written to stdin
// and the pipe closed. `hook wait` must answer the deny on one stdout line,
// exit 0 and say nothing on stderr; with the saver off, or on a root it cannot
// find, or on input that is no JSON, it must print nothing and still exit 0.
//
//   node tests/setup/spawn-hook.js <path to chatq-overlay.exe>
//
// Tier 0: a fixture root (only its loader) and a fixture home under the
// clone's data/, every home variable of the child pointing at the fixture,
// so nothing of this PC's is read and nothing real is written. Exit 0 when
// every check held.

const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');

const exe = process.argv[2];
if (!exe || !fs.existsSync(exe)) {
  console.error('usage: node tests/setup/spawn-hook.js <chatq-overlay.exe>');
  process.exit(2);
}

const base = path.join(__dirname, '..', '..', 'data', 'spawn-hook-' + process.pid);
const root = path.join(base, 'root');
const home = path.join(base, 'home');
fs.rmSync(base, { recursive: true, force: true });
fs.mkdirSync(root, { recursive: true });
fs.mkdirSync(path.join(home, '.claude'), { recursive: true });
fs.writeFileSync(path.join(root, 'Chat-Session-Agent-Mk5.ps1'), '# loader\n');

const MONITOR = '{"tool_name":"Monitor","tool_input":{"command":"watch it"}}';

let passed = 0;
let failed = 0;
function check(name, ok, detail) {
  if (ok) { passed++; console.log('ok   ' + name); }
  else { failed++; console.log('FAIL ' + name + (detail ? '  ' + detail : '')); }
}

function choose(mode) {
  const dir = path.join(root, 'data', 'setup');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'choices.json'), JSON.stringify({ format: 1, tokenSaver: mode }));
}

function hook(args, input) {
  return new Promise((resolve) => {
    const child = spawn(exe, args, {
      cwd: home,
      stdio: 'pipe',
      windowsHide: true,
      env: Object.assign({}, process.env, {
        USERPROFILE: home,
        HOME: home,
        APPDATA: path.join(home, 'AppData', 'Roaming'),
        LOCALAPPDATA: path.join(home, 'AppData', 'Local'),
        CLAUDE_CONFIG_DIR: path.join(home, '.claude'),
        CODEX_HOME: path.join(home, '.codex'),
      }),
    });
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { err += d; });
    const timer = setTimeout(() => child.kill(), 60000);
    child.on('close', (code) => { clearTimeout(timer); resolve({ code, out, err }); });
    child.stdin.end(input);
  });
}

(async () => {
  const wait = ['hook', 'wait', '--root', root];

  // the saver on Deny: one line, the deny, exit 0, stderr empty
  choose('deny');
  let r = await hook(wait, MONITOR);
  check('deny: exit 0', r.code === 0, String(r.code));
  check('deny: stderr empty', r.err === '', r.err);
  const lines = r.out.split(/\r?\n/).filter((l) => l.trim());
  check('deny: one stdout line', lines.length === 1, r.out);
  let o = null;
  try { o = JSON.parse(lines[0]).hookSpecificOutput; } catch (e) { /* checked below */ }
  check('deny: PreToolUse deny', !!o && o.hookEventName === 'PreToolUse' && o.permissionDecision === 'deny', r.out);

  // a Bash call that waits is stopped as well; one that does not is let through
  r = await hook(wait, '{"tool_name":"Bash","tool_input":{"command":"sleep 30"}}');
  check('deny: a Bash sleep is denied', r.code === 0 && r.out.includes('"deny"'), r.out);
  r = await hook(wait, '{"tool_name":"Bash","tool_input":{"command":"ls"}}');
  check('deny: a plain Bash call prints nothing', r.code === 0 && r.out === '' && r.err === '', r.out + r.err);

  // off: nothing printed, exit 0
  choose('off');
  r = await hook(wait, MONITOR);
  check('off: nothing printed, exit 0', r.code === 0 && r.out === '' && r.err === '', r.code + ' ' + r.out + r.err);

  // a root with no Chat Manager in it, and input that is no JSON
  const bare = path.join(base, 'not-a-root');
  fs.mkdirSync(bare, { recursive: true });
  r = await hook(['hook', 'wait', '--root', bare], MONITOR);
  check('no root: nothing printed, exit 0', r.code === 0 && r.out === '' && r.err === '', r.code + ' ' + r.out + r.err);
  choose('deny');
  r = await hook(wait, 'not json');
  check('bad input: nothing printed, exit 0', r.code === 0 && r.out === '' && r.err === '', r.code + ' ' + r.out + r.err);

  fs.rmSync(base, { recursive: true, force: true });
  console.log(passed + ' passed, ' + failed + ' failed');
  process.exit(failed ? 1 : 0);
})();
