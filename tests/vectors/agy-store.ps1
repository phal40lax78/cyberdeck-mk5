# tests/vectors/agy-store.ps1: native/vectors/agy-store.json, the one
# brain\<id> check (Get-ChatAgyStore, src/core.ps1) that agy_store and
# app_data_dir (native/crates/chatq-core/src/runpre.rs) answer the same.
# Input {path}: an Antigravity chat's transcript path. Answer {found, home,
# id, appDataDir}: the home and chat id it lives under and the home's own
# name where that is not antigravity-cli (agy's --app_data_dir); found false,
# the rest null, where the path is not <home>\brain\<id>\.system_generated\
# logs\transcript.jsonl (names by case-blind match). Read by
# native/crates/chatq-core/tests/agy_store_vectors.rs.

Register-NvVector -Name 'agy-store' -About 'Get-ChatAgyStore (src/core.ps1): the home and id of an Antigravity chat from its transcript path, and the app data dir its home needs: {path} -> {found, home, id, appDataDir}' -Cases {
    $sub = '\.system_generated\logs\transcript.jsonl'
    $guid = '0f8fad5b-d9cb-469f-a165-70867728950e'
    foreach ($c in @(
            @('the CLI home', "C:\Users\u\.gemini\antigravity-cli\brain\$guid$sub"),
            @('the sidebar home', "C:\Users\u\.gemini\antigravity\brain\$guid$sub"),
            @('a home named like the CLI home with more', "C:\Users\u\.gemini\antigravity-cli2\brain\$guid$sub"),
            @('a home named like the CLI home with less', "C:\Users\u\.gemini\antigravity-cl\brain\$guid$sub"),
            @('names in other case', "C:\Users\u\.gemini\ANTIGRAVITY-CLI\BRAIN\$guid\.SYSTEM_GENERATED\LOGS\Transcript.JSONL"),
            @('forward slashes', "C:/Users/u/.gemini/antigravity/brain/$guid/.system_generated/logs/transcript.jsonl"),
            @('an id that is no GUID', "C:\h\antigravity-cli\brain\odd-chat$sub"),
            @('another file name', "C:\h\antigravity-cli\brain\$guid\.system_generated\logs\other.jsonl"),
            @('not under brain', "C:\h\antigravity-cli\notbrain\$guid$sub"),
            @('a level too deep', "C:\h\antigravity-cli\brain\$guid\.system_generated\logs\sub\transcript.jsonl"),
            @('a level missing', "C:\h\antigravity-cli\brain\.system_generated\logs\transcript.jsonl"),
            @('an empty id', "C:\h\antigravity-cli\brain\\.system_generated\logs\transcript.jsonl"),
            @('the file name alone', 'transcript.jsonl'),
            @('no path', '')
        )) {
        [ordered]@{ name = $c[0]; input = [ordered]@{ path = $c[1] } }
    }
} -Expect {
    param($In, $Name)
    $s = Get-ChatAgyStore ([string]$In.path)
    if (-not $s) { return [ordered]@{ found = $false; home = $null; id = $null; appDataDir = $null } }
    return [ordered]@{ found = $true; home = $s.Home; id = $s.Id; appDataDir = $s.AppDataDir }
}
