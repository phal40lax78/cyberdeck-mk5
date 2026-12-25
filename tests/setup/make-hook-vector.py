"""Make native/vectors/hook-wait.json: the frozen guard-wait.py run over each
hook input below (maintenance-spec 9, the hook vector).

    python -I -X utf8 tests/setup/make-hook-vector.py [--out FILE]

It runs the frozen guard (tests/setup/guard-wait.py) as a child, input on
stdin, for every case, and writes what it printed: a deny (its reason), or
nothing. Where the guard raises (a `command` that is a number, a JSON value
that is no object), the case expects nothing and says why in `by`: a hook
error passes the call too. The warn text is derived from the guard's reason by
the spec's rule (8.2): `Blocked:` becomes `Chat Manager's token saver:` and
the tail's advice reads as the next time.

Tier 0: it runs only the frozen script over text it holds, writes nothing but
the vector, and run twice gives the same bytes.
"""
import argparse
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
GUARD = HERE / "guard-wait.py"
DEFAULT_OUT = ROOT / "native" / "vectors" / "hook-wait.json"

ABOUT = (
    "The token saver's hook (docs/maintenance-spec.md 8, maint/hook/wait.rs), "
    "made by tests/setup/make-hook-vector.py from the frozen guard "
    "tests/setup/guard-wait.py. Each case: input (the hook's stdin as a JSON "
    "value) or raw (stdin as text, for what is no JSON), and expect: null "
    "(nothing printed, exit 0) or {deny, warn}, the reason of the guard's "
    "deny and the text the Warn mode adds as additionalContext (spec 8.2). The "
    "test runs every case in both modes. A case with by is where the guard "
    "raises: the port's expectation is nothing (a hook error passes the call "
    "too)."
)

FIRST = "Wait in the background instead: "


def bash(command, **more):
    inp = {"command": command}
    inp.update(more)
    return {"tool_name": "Bash", "tool_input": inp}


# (name, "input" or "raw", value, by-or-None)
CASES = [
    ("monitor_denied", "input", {"tool_name": "Monitor", "tool_input": {}}, None),
    ("monitor_warned", "input",
     {"tool_name": "Monitor", "tool_input": {"command": "tail -f x.log", "description": "tests"}}, None),
    ("monitor_tool_input_null_denied", "input", {"tool_name": "Monitor", "tool_input": None}, None),
    ("monitor_tool_input_absent_denied", "input", {"tool_name": "Monitor"}, None),
    ("monitor_tool_input_a_string_denied", "input", {"tool_name": "Monitor", "tool_input": "x"}, None),
    ("background_bash_passes", "input", bash("tail -f x.log", run_in_background=True), None),
    ("background_sleep_loop_passes", "input",
     bash("while true; do sleep 5; done", run_in_background=True), None),
    ("run_in_background_string_true_is_foreground", "input",
     bash("tail -f x.log", run_in_background="true"), None),
    ("run_in_background_false_is_foreground", "input",
     bash("tail -f x.log", run_in_background=False), None),
    ("run_in_background_1_is_foreground", "input",
     bash("tail -f x.log", run_in_background=1), None),
    ("plain_command_passes", "input", bash("git status"), None),
    ("empty_command_passes", "input", bash(""), None),
    ("while_sleep_loop", "input", bash("while true; do sleep 5; done"), None),
    ("until_loop", "input", bash("until [ -f done.txt ]; do sleep 1; done"), None),
    ("for_in_loop_with_sleep", "input", bash("for i in 1 2 3; do sleep 2; done"), None),
    ("for_c_style_loop_with_sleep", "input", bash("for ((i=0;i<3;i++)); do sleep 1; done"), None),
    ("foreach_brace_start_sleep", "input", bash("foreach ($x in 1..3) { Start-Sleep 1 }"), None),
    ("do_block_sleep", "input", bash("do { Start-Sleep -Seconds 1 } while ($true)"), None),
    ("loop_over_lines_with_sleep", "input", bash("echo a\nwhile true\ndo sleep 5\ndone"), None),
    ("loop_without_sleep_passes", "input", bash("while read l; do echo $l; done < in.txt"), None),
    ("while_and_sleep_as_words_denied", "input",
     bash('git commit -m "fix the while loop, then the sleep"'), None),
    ("tail_f", "input", bash("tail -f server.log"), None),
    ("tail_capital_F", "input", bash("tail -F server.log"), None),
    ("tail_follow", "input", bash("tail --follow server.log"), None),
    ("tail_n_f_cluster", "input", bash("tail -nf 20 server.log"), None),
    ("tail_f_after_pipe_stage", "input", bash("cat a.log | tail -f"), None),
    ("tail_n_without_f_passes", "input", bash("tail -n 20 server.log"), None),
    ("tail_other_flag_passes", "input", bash("tail -c 100 server.log"), None),
    ("tail_f_upper_case_command", "input", bash("TAIL -F x.log"), None),
    ("get_content_wait", "input", bash("Get-Content x.log -Wait"), None),
    ("get_content_tail_wait", "input", bash("Get-Content x.log -Tail 10 -Wait"), None),
    ("get_content_without_wait_passes", "input", bash("Get-Content x.log -Tail 10"), None),
    ("wait_process", "input", bash("Wait-Process -Id 4242"), None),
    ("wait_job", "input", bash("Wait-Job $j"), None),
    ("wait_event", "input", bash("Wait-Event -Timeout 5"), None),
    ("wait_like_word_passes", "input", bash("echo Wait-List"), None),
    ("inotifywait", "input", bash("inotifywait -m ."), None),
    ("watch_n", "input", bash("watch -n 5 ls"), None),
    ("watch_after_semicolon", "input", bash("ls; watch df"), None),
    ("watch_as_a_word_in_text_passes", "input", bash("echo a stopwatch ticks"), None),
    ("watch_at_the_end_passes", "input", bash("echo watch"), None),
    ("watch_before_a_word_denied", "input", bash("echo watch this"), None),
    ("chatqd_run_wait", "input", bash("chatqd run wait abc123"), None),
    ("chatqd_exe_run_wait", "input", bash("chatqd.exe run wait abc123"), None),
    ("chatqd_path_run_wait", "input", bash("C:/Tools/bin/chatqd.exe run wait abc123"), None),
    ("chatqd_run_start_passes", "input", bash("chatqd run start abc123"), None),
    ("chatrun_wait", "input", bash("chatrun start job.json -Wait"), None),
    ("chatrun_without_wait_passes", "input", bash("chatrun start job.json"), None),
    ("sleep_9_passes", "input", bash("sleep 9"), None),
    ("sleep_10_denied", "input", bash("sleep 10"), None),
    ("sleep_1m", "input", bash("sleep 1m"), None),
    ("sleep_0_5h", "input", bash("sleep 0.5h"), None),
    ("sleep_2d", "input", bash("sleep 2d"), None),
    ("sleep_1_5m_is_90_s", "input", bash("sleep 1.5m"), None),
    ("sleep_10_5", "input", bash("sleep 10.5"), None),
    ("sleep_1234567_is_said_in_g_form", "input", bash("sleep 1234567"), None),
    ("sleep_123456_789", "input", bash("sleep 123456.789"), None),
    ("sleep_huge", "input", bash("sleep 99999999999999999999"), None),
    ("sleep_5_then_sleep_20", "input", bash("sleep 5; sleep 20"), None),
    ("sleep_20_then_sleep_5", "input", bash("sleep 20; sleep 5"), None),
    ("sleep_unit_word_reads_as_seconds", "input", bash("sleep 5 minutes"), None),
    ("sleep_two_dots_is_no_number", "input", bash("sleep 1.2.3"), None),
    ("sleep_a_dot_is_no_number", "input", bash("sleep ."), None),
    ("sleep_upper_case", "input", bash("SLEEP 30"), None),
    ("sleep_in_a_word_passes", "input", bash("echo asleep 30"), None),
    ("start_sleep_seconds_12", "input", bash("Start-Sleep -Seconds 12"), None),
    ("start_sleep_s_30", "input", bash("Start-Sleep -s 30"), None),
    ("start_sleep_positional", "input", bash("Start-Sleep 20"), None),
    ("start_sleep_9_passes", "input", bash("Start-Sleep 9"), None),
    ("start_sleep_milliseconds_is_read_as_seconds", "input",
     bash("Start-Sleep -Milliseconds 5000"), None),
    ("timeout_t_15", "input", bash("timeout /t 15"), None),
    ("timeout_exe_t_5_passes", "input", bash("timeout.exe /t 5"), None),
    ("timeout_exe_t_60", "input", bash("timeout.exe /t 60 /nobreak"), None),
    ("a_unicode_command_still_matches", "input", bash("echo h\u00e9llo \u2014 caf\u00e9; tail -f x.log"), None),
    ("other_tool_nothing", "input", {"tool_name": "Read", "tool_input": {"file_path": "x"}}, None),
    ("other_tool_with_a_wait_command_nothing", "input",
     {"tool_name": "Edit", "tool_input": {"command": "tail -f x.log"}}, None),
    ("tool_name_lower_case_nothing", "input", {"tool_name": "bash", "tool_input": {"command": "tail -f x"}}, None),
    ("tool_name_missing_nothing", "input", {"tool_input": {"command": "tail -f x"}}, None),
    ("tool_name_null_nothing", "input", {"tool_name": None, "tool_input": {"command": "tail -f x"}}, None),
    ("tool_name_a_number_nothing", "input", {"tool_name": 5, "tool_input": {"command": "tail -f x"}}, None),
    ("bad_json_nothing", "raw", "this is not json", None),
    ("empty_stdin_nothing", "raw", "", None),
    ("cut_off_json_nothing", "raw", '{"tool_name": "Monitor", "tool_inp', None),
    ("json_array_nothing", "raw", "[1, 2]", "the guard raises; a hook error passes the call too"),
    ("json_string_nothing", "raw", '"Monitor"', "the guard raises; a hook error passes the call too"),
    ("json_null_nothing", "raw", "null", "the guard raises; a hook error passes the call too"),
    ("command_missing_nothing", "input", {"tool_name": "Bash", "tool_input": {}}, None),
    ("command_null_nothing", "input", {"tool_name": "Bash", "tool_input": {"command": None}}, None),
    ("command_not_a_string_nothing", "input", {"tool_name": "Bash", "tool_input": {"command": 5}},
     "the guard raises; a hook error passes the call too"),
    ("command_a_list_nothing", "input", {"tool_name": "Bash", "tool_input": {"command": ["tail", "-f", "x"]}},
     "the guard raises; a hook error passes the call too"),
    ("command_empty_list_nothing", "input", {"tool_name": "Bash", "tool_input": {"command": []}}, None),
    ("tool_input_null_nothing", "input", {"tool_name": "Bash", "tool_input": None}, None),
    ("tool_input_absent_nothing", "input", {"tool_name": "Bash"}, None),
    ("tool_input_a_string_nothing", "input", {"tool_name": "Bash", "tool_input": "tail -f x"},
     "the guard raises; a hook error passes the call too"),
    ("tool_input_empty_list_nothing", "input", {"tool_name": "Bash", "tool_input": []}, None),
]


def guard(stdin_text):
    """The frozen guard's answer to `stdin_text`: (reason or None, raised)."""
    p = subprocess.run(
        [sys.executable, "-I", "-X", "utf8", str(GUARD)],
        input=stdin_text.encode("utf-8"),
        capture_output=True,
        check=False,
    )
    out = p.stdout.decode("utf-8").strip()
    if p.returncode != 0 or p.stderr:
        # a traceback: the guard raised, and the hook passes the call
        return None, True
    if not out:
        return None, False
    deny = json.loads(out)["hookSpecificOutput"]
    assert deny["permissionDecision"] == "deny"
    return deny["permissionDecisionReason"], False


def warn_of(reason):
    """The Warn mode's text for a guard reason (spec 8.2)."""
    head, tail = reason.split(FIRST)
    head = head.strip()
    assert head.startswith("Blocked: ")
    return (
        "Chat Manager's token saver: " + head[len("Blocked: "):]
        + " This went through. Next time, wait in the background: " + tail
    )


def build():
    cases = []
    for name, kind, value, by in CASES:
        text = value if kind == "raw" else json.dumps(value)
        reason, raised = guard(text)
        if raised != (by is not None):
            raise SystemExit(f"{name}: the guard {'raised' if raised else 'did not raise'}, "
                             f"the case says by={by!r}")
        case = {"name": name}
        case[kind] = value
        case["expect"] = None if reason is None else {"deny": reason, "warn": warn_of(reason)}
        if by:
            case["by"] = by
        cases.append(case)
    return json.dumps({"about": ABOUT, "cases": cases}, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    args = ap.parse_args()
    text = build()
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


main()
