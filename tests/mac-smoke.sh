#!/bin/sh
# The package on a Mac: a staged universal exe, installed and run for real -
# the overlay's host and panel, chatqd as the watcher, a job on a
# stand-in CLI, a fake ntfy and the system proxy. CI's step "The package on a
# Mac" (.github/workflows/build.yml), and what a person runs first on a real
# Mac, after sh native/stage-mac.sh --watcher.
#
#   sh tests/mac-smoke.sh [ROOT]
#
# ROOT (this checkout by default) holds the loader, src/, extension/ and bin/
# as native/stage-mac.sh --watcher left them. It is copied, never written to.
# Needs pwsh and node. Each case prints one line, PASS, FAIL or SKIP; a
# failure does not stop the rest, and any one makes the exit code 1.
#
# - Everything it writes is under $RUNNER_TEMP, or ROOT/data without one:
#   a folder of its own, taken away at the end, and smoke-logs/, which stays.
#   HOME and every CLI's folder are inside it.
# - It ends only what it started: by pid, each shown to be its own by a path
#   under that folder in its command line, cwd or program.
# - The topic and the key are made up. Neither, and no environment's values,
#   are printed or left in smoke-logs/.
# - Case 7b changes the network service's secure web proxy and puts it back.
#   Without sudo that asks no password it is skipped.
#
# This file is pure ASCII, with LF line ends (.gitattributes).

set -u

[ "$(uname -s)" = Darwin ] || { echo 'mac-smoke: macOS only' >&2; exit 2; }
for tool in pwsh node lsof shasum; do
    command -v "$tool" >/dev/null 2>&1 || { echo "mac-smoke: no $tool on PATH" >&2; exit 2; }
done

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd -P)
src=${1:-$repo}
src=$(CDPATH='' cd -- "$src" 2>/dev/null && pwd -P) || { echo 'mac-smoke: no such ROOT' >&2; exit 2; }
tmp=${RUNNER_TEMP:-$src/data}
mkdir -p -- "$tmp"
tmp=$(CDPATH='' cd -- "$tmp" && pwd -P)
SMOKE=$tmp/chatq-smoke.$$
LOGS=$tmp/smoke-logs
rm -rf -- "$SMOKE" "$LOGS"
mkdir -p "$SMOKE/home" "$SMOKE/claude" "$SMOKE/codex" "$SMOKE/proj" "$SMOKE/fake/env" "$SMOKE/keep" "$SMOKE/installed" "$LOGS"

V=$(sed -n 's/^[$]script:ChatVersion = .\([0-9][0-9.]*\).*/\1/p' "$src/Chat-Session-Agent-Mk5.ps1" | head -n 1)
[ -n "$V" ] || { echo "mac-smoke: no version in $src's loader" >&2; exit 2; }
T=universal-apple-darwin
[ -x "$src/bin/$V/$T/chatq-overlay" ] && [ -x "$src/bin/$V/$T/chatqd" ] ||
    { echo "mac-smoke: nothing staged in bin/$V/$T - sh native/stage-mac.sh --watcher" >&2; exit 2; }

REAL_HOME=$HOME
REPORTS=$REAL_HOME/Library/Logs/DiagnosticReports
HOME=$SMOKE/home
CLAUDE_CONFIG_DIR=$SMOKE/claude
CODEX_HOME=$SMOKE/codex
CHATQ_CLAUDE=$SMOKE/fake/claude
CHATQ_CODEX=$SMOKE/fake/codex
CHATQ_ANTIGRAVITY=$SMOKE/fake/agy
CHATQ_COPILOTCLI=$SMOKE/fake/copilot
SMOKE_TAG=none
export HOME CLAUDE_CONFIG_DIR CODEX_HOME CHATQ_CLAUDE CHATQ_CODEX CHATQ_ANTIGRAVITY CHATQ_COPILOTCLI SMOKE_TAG
unset CLAUDECODE CHATQ_ENGINE CHATQ_ENGINE_LAUNCH CHATQ_CHATQD CHATQ_ALLPARTS CHATQ_ROLE CHATQ_WATCHER CHATQ_OVERLAY

TOPIC=chatq-smoke-made-up-topic
KEY=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8

# ---- the stand-in CLI -------------------------------------------------------
# A run (--session-id or --resume) writes its environment down, waits while
# fake/hold is there, and answers as claude does; the limit probe is answered
# at once.
cat > "$SMOKE/fake/claude" <<'EOF'
#!/bin/sh
d=$(dirname "$0")
case ${1-} in
    --version) echo 2.1.300; exit 0 ;;
    plugin) exit 0 ;;
    agents) echo '[]'; exit 0 ;;
esac
echo "$$" >> "$d/pids"
case " $* " in
    *' --session-id '* | *' --resume '*)
        env -0 > "$d/env/$SMOKE_TAG"
        while [ -f "$d/hold" ]; do sleep 1; done ;;
esac
echo '{"type":"result","subtype":"success","is_error":false,"result":"ok","num_turns":1,"session_id":"s1","permission_denials":[]}'
EOF
chmod 755 "$SMOKE/fake/claude"
for n in codex agy copilot; do cp "$SMOKE/fake/claude" "$SMOKE/fake/$n"; done

# ---- a fake ntfy and a proxy, both on loopback ------------------------------
cat > "$SMOKE/ntfy.js" <<'EOF'
// every request answered 200 and empty; its line written down, topic blanked
const fs = require('fs');
const [log, port, topic] = process.argv.slice(2);
require('http').createServer((q, a) => {
    fs.appendFileSync(log, q.method + ' ' + q.url.split(topic).join('TOPIC') + '\n');
    q.resume();
    a.end();
}).listen(0, '127.0.0.1', function () { fs.writeFileSync(port, String(this.address().port)); });
EOF
cat > "$SMOKE/proxy.js" <<'EOF'
// CONNECT to the marker host is written down and refused; every other one is
// tunnelled, so nothing else on this Mac loses its way out meanwhile
const fs = require('fs');
const net = require('net');
const [log, port] = process.argv.slice(2);
const server = require('http').createServer((q, a) => { a.statusCode = 502; a.end(); });
server.on('connect', (q, sock, head) => {
    sock.on('error', () => { });
    const i = q.url.lastIndexOf(':');
    const host = q.url.slice(0, i), p = Number(q.url.slice(i + 1)) || 443;
    if (host === 'chatq-smoke.invalid') {
        fs.appendFileSync(log, 'CONNECT ' + q.url + '\n');
        sock.end('HTTP/1.1 502 Bad Gateway\r\n\r\n');
        return;
    }
    const out = net.connect(p, host, () => {
        sock.write('HTTP/1.1 200 Connection Established\r\n\r\n');
        if (head.length) out.write(head);
        out.pipe(sock);
        sock.pipe(out);
    });
    out.on('error', () => sock.destroy());
});
server.listen(0, '127.0.0.1', () => fs.writeFileSync(port, String(server.address().port)));
EOF
cat > "$SMOKE/job.js" <<'EOF'
// the job under data/ that holds the marker: its state, then all of it
const fs = require('fs');
const path = require('path');
const [data, marker] = process.argv.slice(2);
const walk = (d) => {
    let list;
    try { list = fs.readdirSync(d, { withFileTypes: true }); } catch (e) { return false; }
    for (const e of list) {
        const p = path.join(d, e.name);
        if (e.isDirectory()) { if (e.name !== 'logs' && walk(p)) return true; continue; }
        if (!e.name.endsWith('.json')) continue;
        try {
            const j = JSON.parse(fs.readFileSync(p, 'utf8').replace(/^\uFEFF/, ''));
            if (j && j.id && j.state && JSON.stringify(j).includes(marker)) {
                console.log(j.state);
                console.log(JSON.stringify(j));
                return true;
            }
        } catch (e) { }
    }
    return false;
};
walk(data);
EOF
cat > "$SMOKE/envhas.js" <<'EOF'
// the names of the wanted NAME=value entries an env -0 dump does not hold;
// no value is printed
const fs = require('fs');
const have = new Set(fs.readFileSync(process.argv[2], 'utf8').split('\0'));
console.log(process.argv.slice(3).filter((w) => !have.has(w)).map((w) => w.slice(0, w.indexOf('='))).join(', '));
EOF

# ---- processes: ours, and ended by pid --------------------------------------
STARTED=''
# whether pid $1 is one of this run's: a path under $SMOKE in its command
# line, its cwd or its program
ours() {
    [ -n "$1" ] && kill -0 "$1" 2>/dev/null || return 1
    ps -ww -o command= -p "$1" 2>/dev/null | grep -qF -- "$SMOKE" && return 0
    lsof -a -p "$1" -d cwd,txt -Fn 2>/dev/null | grep -qF -- "$SMOKE"
}
# every pid with $SMOKE in its command line
mine() {
    ps -axww -o pid=,command= | S="$SMOKE" awk -v me="$$" 'index($0, ENVIRON["S"]) && $1 != me { print $1 }'
}
# mine, the chatq-overlay ones: $1 = host, the hosts alone
overlays() {
    ps -axww -o pid=,command= | S="$SMOKE" H="${1-}" awk '
        index($0, ENVIRON["S"]) && index($0, "chatq-overlay") && (ENVIRON["H"] == "" || index($0, " --host ")) { print $1 }'
}
children() { ps -axo pid=,ppid= | awk -v p="$1" '$2 == p { print $1 }'; }
# end $1 and what it started, the children first
end() {
    for c in $(children "$1"); do end "$c"; done
    kill "$1" 2>/dev/null || return 0
    for _ in 1 2 3 4 5; do kill -0 "$1" 2>/dev/null || return 0; sleep 1; done
    kill -9 "$1" 2>/dev/null
}
# the pid a file under data/ names, when that process is still ours
pid_in() {
    [ -f "$1" ] || return 1
    p=$(tr -dc '0-9' < "$1" 2>/dev/null)
    ours "$p" && echo "$p"
}
watcher_pid() { pid_in "$ROOT/data/watcher.pid"; }
overlay_pid() { pid_in "$ROOT/data/overlay.pid"; }
name_of() { [ -n "$1" ] && basename -- "$(ps -o comm= -p "$1" 2>/dev/null)" 2>/dev/null; }
stop_watcher() {
    p=$(watcher_pid)
    [ -n "$p" ] && end "$p"
    rm -f "$SMOKE/fake/hold"
    return 0
}
# poll a command once a second, $1 seconds at most
until_true() {
    n=$1
    shift
    while :; do
        "$@" && return 0
        [ "$n" -le 0 ] && return 1
        n=$((n - 1))
        sleep 1
    done
}

# ---- PowerShell ---------------------------------------------------------------
# ps_run <seconds> <log name> <script>: a pwsh that loads the tool and runs
# the script; its output goes to a file, never a pipe, so what it starts does
# not hold this script. macOS has no timeout(1).
ps_run() {
    pwsh -NoProfile -NonInteractive -Command ". '$ROOT/Chat-Session-Agent-Mk5.ps1'; $3; exit 0" \
        > "$LOGS/$2.txt" 2>&1 < /dev/null &
    p=$!
    STARTED="$STARTED $p"
    n=$1
    while kill -0 "$p" 2>/dev/null; do
        if [ "$n" -le 0 ]; then
            echo "mac-smoke: $2 did not end in $1 s" >> "$LOGS/$2.txt"
            end "$p"
            break
        fi
        n=$((n - 1))
        sleep 1
    done
    wait "$p" 2>/dev/null
}
lock_held() {
    ps_run 60 lock "if (Test-ChatqLockHeld '$ROOT/data/overlay.lock') { 'HELD' } else { 'FREE' }"
    grep -q HELD "$LOGS/lock.txt"
}
stop_overlay() {
    ps_run 60 stop 'cyberdeck -Stop'
    p=$(overlay_pid)
    [ -n "$p" ] && end "$p"
    for p in $(overlays); do end "$p"; done
    return 0
}

# ---- the tool's files -----------------------------------------------------------
redact() { sed -e "s/$TOPIC/<topic>/g" -e "s/$KEY/<key>/g"; }
# config.json: the overlay as this script wants it, and with $1 = a server,
# phone replies listening there for good
config() {
    mkdir -p "$ROOT/data"
    reply=''
    if [ -n "${1-}" ]; then
        reply=",\"reply\":{\"on\":true,\"listen\":\"always\",\"server\":\"$1\",\"topic\":{\"value\":\"$TOPIC\",\"protected\":false},\"key\":{\"value\":\"$KEY\",\"protected\":false}}"
    fi
    printf '{"overlay":{"autoStart":false,"liveUsage":false,"copilotUsage":false,"codexUsage":false,"antigravityUsage":false}%s}\n' \
        "$reply" > "$ROOT/data/config.json"
}
forget_native() {
    for f in fuse last pending verified missed panel-missing; do rm -f "$ROOT/data/native/$f.json"; done
}
job_state() { node "$SMOKE/job.js" "$ROOT/data" "$1" 2>/dev/null | head -n 1; }
job_is() { [ "$(job_state "$1")" = "$2" ]; }
new_job() { ps_run 120 "job-$1" "chatq -New '$SMOKE/proj' -Prompt '$1'"; }
copy_tree() {
    mkdir -p "$2"
    tar -C "$1" --exclude ./data --exclude ./.git --exclude ./native/target --exclude ./native/overlay/target -cf - . | tar -C "$2" -xf -
}

# ---- results ----------------------------------------------------------------------
FAILED=0
WHY=''
no() { WHY="$WHY${WHY:+; }$1"; }
verdict() {
    if [ -z "$WHY" ]; then
        echo "PASS case $1: $2"
    else
        echo "FAIL case $1: $2 - $WHY" | redact
        FAILED=$((FAILED + 1))
    fi
    WHY=''
}
# the end of a log, under a case that failed
show() {
    [ -n "$WHY" ] || return 0
    for f in "$@"; do
        [ -f "$f" ] || continue
        echo "  -- ${f##*/}"
        tail -n 15 "$f" | redact | sed 's/^/  /'
    done
}

PROXY_SERVICE=''
proxy_back() {
    [ -n "$PROXY_SERVICE" ] || return 0
    if [ "$PROXY_WAS" = Yes ]; then
        sudo -n networksetup -setsecurewebproxy "$PROXY_SERVICE" "$PROXY_HOST" "$PROXY_PORT"
    else
        [ -z "$PROXY_HOST" ] || sudo -n networksetup -setsecurewebproxy "$PROXY_SERVICE" "$PROXY_HOST" "$PROXY_PORT"
        sudo -n networksetup -setsecurewebproxystate "$PROXY_SERVICE" off
    fi
    PROXY_SERVICE=''
}
cleanup() {
    trap - EXIT INT TERM HUP
    proxy_back
    rm -f "$SMOKE/fake/hold"
    if [ -n "${ROOT-}" ]; then
        for p in $(watcher_pid) $(overlay_pid); do end "$p"; done
        cp -R "$ROOT/data/logs" "$LOGS/data-logs" 2>/dev/null
    fi
    for p in $STARTED $(cat "$SMOKE/fake/pids" 2>/dev/null); do ours "$p" && end "$p"; done
    for p in $(mine); do end "$p"; done
    cp "$SMOKE/ntfy.log" "$SMOKE/proxy.log" "$LOGS/" 2>/dev/null
    find "$LOGS" -type f | while IFS= read -r f; do
        redact < "$f" > "$f.r" 2>/dev/null && mv -f "$f.r" "$f"
    done
    rm -rf -- "$SMOKE"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP

echo "mac-smoke: chatq $V, $(uname -m), logs in $LOGS"

# ---- case 1: installed from a package -------------------------------------------
# build.js packs a Mac exe named by CHATQ_OVERLAY_MAC_EXE, build.json beside
# it; setup.js copyPayload puts it under both names.
pack=$SMOKE/pack
copy_tree "$src" "$pack"
mkdir -p "$SMOKE/macexe"
cp "$src/bin/$V/$T/chatq-overlay" "$src/bin/$V/$T/chatq-cli" "$SMOKE/macexe/"
cp "$src/bin/$V/$T/THIRD-PARTY-NOTICES.html" "$SMOKE/macexe/" 2>/dev/null
tree=$(git -C "$repo" rev-parse HEAD:native 2>/dev/null || echo unknown)
sha=$(shasum -a 256 "$SMOKE/macexe/chatq-overlay" | awk '{ print $1 }')
csha=$(shasum -a 256 "$SMOKE/macexe/chatq-cli" | awk '{ print $1 }')
printf '{"version":"%s","tree":"%s","sha256":"%s","cliSha256":"%s"}\n' "$V" "$tree" "$sha" "$csha" > "$SMOKE/macexe/build.json"
CHATQ_OVERLAY_MAC_EXE=$SMOKE/macexe/chatq-overlay node "$pack/extension/build.js" > "$LOGS/build.txt" 2>&1 ||
    no 'build.js failed'
node -e "require(process.argv[1])._copyPayload(process.argv[2], process.argv[3], console.log, 'darwin')" \
    "$pack/extension/setup.js" "$pack/extension/payload" "$SMOKE/installed" > "$LOGS/install.txt" 2>&1 ||
    no 'copyPayload failed'
for d in "$V" current; do
    for n in chatq-overlay chatqd chatq-cli; do
        f=$SMOKE/installed/bin/$d/$T/$n
        if [ ! -f "$f" ]; then no "no bin/$d/$T/$n"
        elif [ ! -x "$f" ]; then no "bin/$d/$T/$n is not executable"
        elif xattr "$f" 2>/dev/null | grep -q com.apple.quarantine; then no "bin/$d/$T/$n is quarantined"
        fi
    done
done
show "$LOGS/build.txt" "$LOGS/install.txt"
if [ -z "$WHY" ]; then
    ROOT=$SMOKE/installed
else
    # the rest runs on the staged files as they are
    ROOT=$SMOKE/tool
    copy_tree "$src" "$ROOT"
    rm -rf "$ROOT/data"
fi
verdict 1 'installed from the package, both names, executable, no quarantine'
exe=$ROOT/bin/$V/$T/chatq-overlay

# ---- case 2: cyberdeck starts one host and its panel ------------------------------
config
ls "$REPORTS" 2>/dev/null | grep -i '^chatq' | sort > "$SMOKE/reports.before"
ps_run 120 deck1 'cyberdeck'
lock_held || no 'overlay.lock is not held'
host=$(overlay_pid)
[ -n "$host" ] && ps -ww -o command= -p "$host" | grep -q -- ' --host ' || no 'overlay.pid names no host'
grep -q 'overlay started' "$LOGS/deck1.txt" || no 'cyberdeck did not say it started it'
has_panel() { [ -n "$host" ] && [ -n "$(children "$host" | while read -r c; do ps -ww -o command= -p "$c" | grep -F chatq-overlay; done)" ]; }
until_true 30 has_panel || no 'the host has no panel child'
ps_run 120 deck2 'cyberdeck'
[ "$(overlays host | wc -l | tr -d ' ')" = 1 ] || no 'a second cyberdeck left other than one host'
[ "$(overlay_pid)" = "$host" ] || no 'a second cyberdeck changed the host'
show "$LOGS/deck1.txt" "$LOGS/deck2.txt" "$ROOT/data/logs/overlay.log"
verdict 2 'the launcher starts one host, its panel a child, and a second start none'

# ---- case 3: cyberdeck -Stop --------------------------------------------------------
ps_run 60 stop 'cyberdeck -Stop'
no_overlay() { [ -z "$(overlays)" ]; }
until_true 15 no_overlay || no 'a chatq-overlay is still there 15 s after -Stop'
sleep 10
ls "$REPORTS" 2>/dev/null | grep -i '^chatq' | sort > "$SMOKE/reports.after"
new=$(comm -13 "$SMOKE/reports.before" "$SMOKE/reports.after")
if [ -n "$new" ]; then
    no "a crash report: $(echo "$new" | tr '\n' ' ')"
    for f in $new; do cp "$REPORTS/$f" "$LOGS/"; done
fi
show "$LOGS/stop.txt" "$ROOT/data/logs/overlay.log"
verdict 3 '-Stop ends host and panel, with no crash report'
stop_overlay

# ---- case 4: the host restarts onto a newer version ---------------------------------
# both exes come from one build, so the new version's is a script that says
# the new number, puts the loader back and hands over to the real one
v2=${V%.*}.$((${V##*.} + 1))
ps_run 120 deck3 'cyberdeck'
host=$(overlay_pid)
[ -n "$host" ] || no 'no host to begin with'
mkdir -p "$ROOT/bin/$v2/$T"
cp "$ROOT/Chat-Session-Agent-Mk5.ps1" "$SMOKE/keep/loader"
cat > "$ROOT/bin/$v2/$T/chatq-overlay" <<EOF
#!/bin/sh
[ "\${1-}" = --version ] && { echo 'chatq-overlay $v2'; exit 0; }
echo "\$*" >> '$SMOKE/standin.args'
cat '$SMOKE/keep/loader' > '$ROOT/Chat-Session-Agent-Mk5.ps1'
exec '$exe' "\$@"
EOF
chmod 755 "$ROOT/bin/$v2/$T/chatq-overlay"
sed "s/^\([\$]script:ChatVersion = '\)$V'/\1$v2'/" "$SMOKE/keep/loader" > "$ROOT/Chat-Session-Agent-Mk5.ps1"
new_host() { p=$(overlay_pid); [ -n "$p" ] && [ "$p" != "$host" ] && [ -s "$SMOKE/standin.args" ]; }
until_true 180 new_host || no 'no new host from the new exe in 180 s'
cat "$SMOKE/keep/loader" > "$ROOT/Chat-Session-Agent-Mk5.ps1"
sleep 5
lock_held || no 'overlay.lock is not held afterwards'
grep -q 'restarting on it' "$ROOT/data/logs/overlay.log" 2>/dev/null || no 'overlay.log has no restart line'
show "$SMOKE/standin.args" "$ROOT/data/logs/overlay.log"
verdict 4 "the host restarts on version $v2"
stop_overlay
rm -rf "$ROOT/bin/$v2"

# ---- case 5: chatqd runs a job, with no help from pwsh ------------------------------
config
forget_native
touch "$SMOKE/fake/hold"
new_job smokefive
until_true 90 job_is smokefive running || no "the job is $(job_state smokefive), not running"
w=$(watcher_pid)
if [ -z "$w" ]; then no 'no watcher outlived the shell that queued the job'
elif [ "$(name_of "$w")" != chatqd ]; then no "the watcher is $(name_of "$w"), not chatqd"
fi
rm -f "$SMOKE/fake/hold"
until_true 90 job_is smokefive 'done' || no "the job ended $(job_state smokefive), not done"
# every step of a plain run is chatqd's own
if grep -qE 'helper step|step [0-9]+ ' "$ROOT/data/logs/chatqd.log" 2>/dev/null; then no 'chatqd.log names a PowerShell step'; fi
show "$LOGS/job-smokefive.txt" "$ROOT/data/logs/chatqd.log" "$ROOT/data/logs/watcher.log"
verdict 5 'chatqd runs a job without PowerShell and outlives its shell'
stop_watcher

# ---- case 8: a run's environment under chatqd -----------------------------------------
# (before 6, while no watcher stays for the phone)
FOO=upper foo=lower claudecode=lower SMOKE_EMPTY=''
export FOO foo claudecode SMOKE_EMPTY
SMOKE_TAG=native
rm -rf "$ROOT/data/queue"
forget_native
new_job smokeenv
until_true 90 test -s "$SMOKE/fake/env/native" || no 'no run'
w=$(watcher_pid)
[ -z "$w" ] || [ "$(name_of "$w")" = chatqd ] || no "the watcher is $(name_of "$w")"
until_true 60 job_is smokeenv 'done' || no "the job is $(job_state smokeenv)"
stop_watcher
if [ -s "$SMOKE/fake/env/native" ]; then
    odd=$(node "$SMOKE/envhas.js" "$SMOKE/fake/env/native" FOO=upper foo=lower claudecode=lower SMOKE_EMPTY= SMOKE_TAG=native \
        "HOME=$HOME" "CLAUDE_CONFIG_DIR=$CLAUDE_CONFIG_DIR" "CODEX_HOME=$CODEX_HOME")
    [ -z "$odd" ] || no "the run's environment differs in $odd"
fi
SMOKE_TAG=none
unset FOO foo claudecode SMOKE_EMPTY
show "$LOGS/job-smokeenv.txt" "$ROOT/data/logs/chatqd.log"
verdict 8 "a run's environment under chatqd is the shell's"

# ---- the fake ntfy -----------------------------------------------------------------------
: > "$SMOKE/ntfy.log"
node "$SMOKE/ntfy.js" "$SMOKE/ntfy.log" "$SMOKE/ntfy.port" "$TOPIC" > "$LOGS/ntfy-server.txt" 2>&1 &
STARTED="$STARTED $!"
until_true 15 test -s "$SMOKE/ntfy.port"
server=http://127.0.0.1:$(cat "$SMOKE/ntfy.port" 2>/dev/null)

# ---- case 6: chatqd killed mid-run --------------------------------------------------------
rm -rf "$ROOT/data/queue"
forget_native
config "$server"
ps_run 120 deck6 'cyberdeck'
touch "$SMOKE/fake/hold"
new_job smokesix
until_true 90 job_is smokesix running || no "the job is $(job_state smokesix), not running"
w=$(watcher_pid)
[ -n "$w" ] && [ "$(name_of "$w")" = chatqd ] || no 'no chatqd to kill'
if [ -n "$w" ]; then
    kill -9 "$w" 2>/dev/null
    for p in $(cat "$SMOKE/fake/pids" 2>/dev/null); do ours "$p" && end "$p"; done
fi
rm -f "$SMOKE/fake/hold"
other_watcher() { p=$(watcher_pid); [ -n "$p" ] && [ "$p" != "$w" ]; }
if until_true 20 other_watcher; then echo '  (a watcher came back by itself)'; else echo '  (no watcher came back by itself in 20 s; restarting the host)'; fi
# the host asks for a watcher as it starts, where the phone is listened for
stop_overlay
ps_run 120 deck6b 'cyberdeck'
until_true 90 other_watcher || no 'the host started no watcher'
until_true 60 job_is smokesix failed || no "the job is $(job_state smokesix), not failed"
node "$SMOKE/job.js" "$ROOT/data" smokesix 2>/dev/null | grep -q 'interrupted' || no 'the job does not say interrupted'
show "$LOGS/deck6b.txt" "$ROOT/data/logs/chatqd.log" "$ROOT/data/logs/watcher.log" "$ROOT/data/logs/overlay.log"
verdict 6 'a killed chatqd: its job is interrupted and the host starts a watcher'
stop_overlay
stop_watcher

# ---- case 7a: listening, at a fake ntfy ------------------------------------------------------
rm -rf "$ROOT/data/queue"
forget_native
: > "$SMOKE/ntfy.log"
ps_run 120 listen 'Start-ChatShellDuties'
until_true 60 grep -q '^GET /TOPIC/json?poll=1' "$SMOKE/ntfy.log" || no 'no poll reached the server'
w=$(watcher_pid)
[ -n "$w" ] && [ "$(name_of "$w")" = chatqd ] || no "the watcher is $(name_of "$w"), not chatqd"
show "$LOGS/listen.txt" "$ROOT/data/logs/chatqd.log" "$ROOT/data/logs/replies.log"
verdict 7a 'chatqd listens at the server config.json names'
stop_watcher

# ---- case 7b: through the system's proxy -------------------------------------------------------
dev=$(route -n get default 2>/dev/null | awk '/interface:/ { print $2 }')
service=$(networksetup -listnetworkserviceorder 2>/dev/null | awk -v d="$dev" '
    /^\([0-9*]+\) / { sub(/^\([0-9*]+\) /, ""); name = $0 }
    index($0, "Device: " d ")") { print name; exit }')
if ! sudo -n true 2>/dev/null; then
    echo 'SKIP case 7b: the system proxy - sudo wants a password'
elif networksetup -getsecurewebproxy "$service" 2>/dev/null | grep -q '^Authenticated Proxy Enabled: 1'; then
    echo 'SKIP case 7b: the system proxy - it has a password, which could not be put back'
elif [ -z "$dev" ] || [ -z "$service" ]; then
    no 'no network service found for the default route'
    verdict 7b "chatqd asks through the system's secure web proxy"
else
    : > "$SMOKE/proxy.log"
    node "$SMOKE/proxy.js" "$SMOKE/proxy.log" "$SMOKE/proxy.port" > "$LOGS/proxy-server.txt" 2>&1 &
    STARTED="$STARTED $!"
    until_true 15 test -s "$SMOKE/proxy.port"
    was=$(networksetup -getsecurewebproxy "$service")
    PROXY_WAS=$(echo "$was" | awk -F': ' '$1 == "Enabled" { print $2 }')
    PROXY_HOST=$(echo "$was" | awk -F': ' '$1 == "Server" { print $2 }')
    PROXY_PORT=$(echo "$was" | awk -F': ' '$1 == "Port" { print $2 }')
    PROXY_SERVICE=$service
    sudo -n networksetup -setsecurewebproxy "$service" 127.0.0.1 "$(cat "$SMOKE/proxy.port")" ||
        no 'the proxy could not be set'
    forget_native
    config https://chatq-smoke.invalid
    ps_run 120 listen-proxy 'Start-ChatShellDuties'
    until_true 60 grep -q '^CONNECT chatq-smoke.invalid:443' "$SMOKE/proxy.log" || no 'no CONNECT reached the proxy'
    w=$(watcher_pid)
    [ -n "$w" ] && [ "$(name_of "$w")" = chatqd ] || no "the watcher is $(name_of "$w"), not chatqd"
    stop_watcher
    proxy_back
    show "$LOGS/listen-proxy.txt" "$ROOT/data/logs/chatqd.log" "$ROOT/data/logs/replies.log"
    verdict 7b "chatqd asks through the system's secure web proxy"
fi

# ---- case 9: a program that will not start ----------------------------------------------------------
# the overlay: cyberdeck says why in one line and starts no overlay, its own
# or PowerShell's, and no host or panel is left
cp -p "$exe" "$SMOKE/keep/overlay"
stand_in() { printf '#!/bin/sh\n%s\n' "$2" > "$1"; chmod 755 "$1"; }
for how in noexec exits nolock missing; do
    config
    forget_native
    rm -f "$exe"
    cp -p "$SMOKE/keep/overlay" "$exe"
    case $how in
        noexec) chmod 644 "$exe"; say='is not executable. Run: chmod 755 ' ;;
        exits) stand_in "$exe" 'exit 3'; say='macOS did not run ' ;;
        nolock) stand_in "$exe" "[ \"\${1-}\" = --version ] && { echo 'chatq-overlay $V'; exit 0; }; exit 3"
                say='The overlay did not start (its launcher ended with 3). See data/logs/overlay.log' ;;
        missing) rm -f "$exe"; say="The overlay's program is missing: " ;;
    esac
    : > "$SMOKE/overlay.mark"
    [ -f "$ROOT/data/logs/overlay.log" ] && cp "$ROOT/data/logs/overlay.log" "$SMOKE/overlay.mark"
    ps_run 120 "bad-$how" 'cyberdeck'
    tail -c +$(($(wc -c < "$SMOKE/overlay.mark") + 1)) "$ROOT/data/logs/overlay.log" > "$SMOKE/overlay.new" 2>/dev/null
    grep -qF -- "$say" "$SMOKE/overlay.new" || no "$how: overlay.log does not say '$say'"
    grep -qF -- "$say" "$LOGS/bad-$how.txt" || no "$how: cyberdeck does not say '$say'"
    if grep -qF -- "PowerShell's overlay" "$SMOKE/overlay.new" "$LOGS/bad-$how.txt"; then no "$how: PowerShell's overlay is named"; fi
    sleep 3
    [ -z "$(overlays)" ] || no "$how: a chatq-overlay is left"
    if lock_held; then no "$how: an overlay holds the lock"; fi
    stop_overlay
    show "$LOGS/bad-$how.txt" "$SMOKE/overlay.new"
    verdict "9 overlay $how" 'cyberdeck says why and starts no overlay'
done
rm -f "$exe"
cp -p "$SMOKE/keep/overlay" "$exe"

# chatqd: chatq says in one line and no watcher runs
cur=$ROOT/bin/current/$T/chatqd
ver=$ROOT/bin/$V/$T/chatqd
cp -p "$cur" "$SMOKE/keep/chatqd-current"
cp -p "$ver" "$SMOKE/keep/chatqd-version"
for how in noexec exits missing; do
    config "$server"
    forget_native
    for f in "$cur" "$ver"; do
        rm -f "$f"
        cp -p "$SMOKE/keep/chatqd-version" "$f"
        case $how in
            noexec) chmod 644 "$f" ;;
            exits) stand_in "$f" 'exit 3' ;;
            missing) rm -f "$f" ;;
        esac
    done
    rm -rf "$ROOT/data/queue"
    ps_run 120 "bad-chatqd-$how" "chatq -New '$SMOKE/proj' -Prompt 'nine-$how'"
    grep -qF -- 'the watcher did not start' "$LOGS/bad-chatqd-$how.txt" || no "$how: chatq does not say the watcher did not start"
    sleep 3
    [ -z "$(watcher_pid)" ] || no "a watcher runs: $(name_of "$(watcher_pid)")"
    stop_watcher
    show "$LOGS/bad-chatqd-$how.txt" "$ROOT/data/logs/chatqd.log"
    verdict "9 chatqd $how" 'chatq says the watcher did not start and none runs'
done
rm -f "$cur" "$ver"
cp -p "$SMOKE/keep/chatqd-current" "$cur"
cp -p "$SMOKE/keep/chatqd-version" "$ver"

# ---- case 10: footprint, printed and not judged -----------------------------------------------------------
forget_native
config "$server"
ps_run 120 deck10 'cyberdeck'
ps_run 120 watch10 'Start-ChatShellDuties'
sleep 60
echo 'case 10: after 60 s (not judged)'
for p in $(overlays) $(watcher_pid); do
    ps -ww -o pid=,rss=,command= -p "$p" | awk '{ n = $3; sub(/.*\//, "", n); print "  pid " $1 ", rss " $2 " KB, " n ($4 == "--host" ? " --host" : "") }'
    footprint "$p" 2>/dev/null | grep -m 1 'Footprint:' | sed 's/^/  /'
done
stop_overlay
stop_watcher

# ---- case 11: a deleted chat goes to the Trash --------------------------------------------
# on a CI runner only: the Trash is the user's own, the one thing outside $SMOKE
# that a case writes to
if [ -z "${RUNNER_TEMP-}" ]; then
    echo 'SKIP case 11: a delete into the Trash - only on a CI runner'
else
    sid=smoke-trash-$$
    d=$CLAUDE_CONFIG_DIR/projects/$(printf %s "$SMOKE/proj" | sed 's/[^A-Za-z0-9]/-/g')
    mkdir -p "$d" "$SMOKE/trash/data/queue"
    printf '{"type":"user","sessionId":"%s","timestamp":"2026-01-01T00:00:00.000Z","message":{"role":"user","content":"throwaway"}}\n' "$sid" > "$d/$sid.jsonl"
    "$exe" --chat-act --format 1 --act delete --data "$SMOKE/trash/data" --sid "$sid" \
        --cwd "$SMOKE/proj" --title 'smoke trash' --home "$CLAUDE_CONFIG_DIR" \
        --transcript "$d/$sid.jsonl" --out "$SMOKE/trash/out.json" ||
        no "--chat-act kept it: $(cat "$SMOKE/trash/out.json" 2>/dev/null)"
    [ ! -e "$d/$sid.jsonl" ] || no 'the transcript is still there'
    if [ -e "$REAL_HOME/.Trash/$sid.jsonl" ]; then
        rm -f "$REAL_HOME/.Trash/$sid.jsonl"
    else
        no 'no file of that name in the Trash'
    fi
    verdict 11 'a deleted chat goes to the Trash'
fi

echo "mac-smoke: $FAILED case(s) failed"
[ "$FAILED" = 0 ]
