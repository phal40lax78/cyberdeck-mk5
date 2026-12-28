//! [chatq_core::risk]: a table of commands per shell and the letters each
//! gets, and the label words the page and the desk device hold copies of.

use chatq_core::cmdread::Places;
use chatq_core::provider::Cli;
use chatq_core::risk::{LABELS, risk, words};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

const CWD: &str = "C:\\work\\app";

fn places() -> Places {
    Places {
        home: "C:/Users/me".into(),
        temp: vec!["C:/Users/me/AppData/Local/Temp".into(), "/tmp".into()],
        own: vec!["C:/Users/me/.claude/projects".into()],
    }
}

fn of(cli: Cli, tool: &str, input: Value) -> String {
    risk(cli, tool, Some(&input), CWD, &places(), &|p| {
        p.starts_with("\\\\") || p.starts_with("//")
    })
    .letters()
}

fn table(tool: &str, cases: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for (command, want) in cases {
        let got = of(Cli::Claude, tool, json!({ "command": command }));
        if got != *want {
            wrong.push(format!("{command:?}: {got:?}, not {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn bash_commands() {
    table(
        "Bash",
        &[
            ("ls -la", ""),
            ("rm a.txt", "d"),
            ("rm -rf build && echo done", "d"),
            ("sudo rm -rf build", "d"),
            ("sudo -u root rm build/x", "d"),
            ("env X=1 rm x", "d"),
            ("nice -n 10 rm x", "d"),
            ("timeout -s KILL 5 rm x", "d"),
            ("ls | xargs rm -f", "d"),
            ("ls | xargs -I{} rm {}", "d"),
            ("echo $(rm x)", "d"),
            ("echo \"left $(rm x)\"", "d"),
            ("echo `rm x`", "d"),
            ("(cd sub; rm x)", "d"),
            ("bash -c \"rm x\"", "d"),
            ("sh -lc 'git push -f'", "f"),
            ("cmd //c \"del /q x\"", "d"),
            ("powershell.exe -NoProfile -Command \"Remove-Item x\"", "d"),
            ("pwsh -c 'ri x'", "d"),
            ("find . -name '*.o' -delete", "d"),
            ("find . -name '*.o' -exec rm {} \\;", "d"),
            ("find /tmp/x -delete", ""),
            ("find /etc -exec rm -f {} +", "do"),
            ("git clean -fdx", "d"),
            ("git clean -n -fd", ""),
            ("git clean -d", ""),
            ("git rm old.rs", "d"),
            ("git rm --cached old.rs", ""),
            ("rm \"$BUILD\"", "d"),
            ("rm -rf /tmp/scratch", ""),
            ("rm -rf $TEMP/x", ""),
            ("rm -rf ~/AppData/Local/Temp/x", ""),
            // force pushes: any form, any statement
            ("git push", ""),
            ("git push -f", "f"),
            ("git push --force-with-lease", "f"),
            ("git push origin +main", "f"),
            ("git push origin main && git push --force", "f"),
            ("git -C sub push -f", "f"),
            ("git push --force --dry-run", ""),
            ("git push -nf", ""),
            // installs
            ("npm install", "i"),
            ("npm ci", "i"),
            ("pnpm i left-pad", "i"),
            ("yarn install", "i"),
            ("pip install -r requirements.txt", "i"),
            ("python -m pip install x", "i"),
            ("uv sync", "i"),
            ("uv pip install x", "i"),
            ("cargo install --path .", "i"),
            ("cargo build", ""),
            ("msiexec /i a.msi", "i"),
            ("apt-get install -y jq", "i"),
            ("npm run build", ""),
            ("npm install --dry-run", ""),
            // false friends
            ("echo \"rm -rf /\"", ""),
            ("echo 'git push --force'", ""),
            ("grep -rf patterns.txt src", ""),
            ("command -v rm", ""),
            ("ls # rm x", ""),
            ("cat <<EOF\nrm -rf /\nEOF", ""),
            ("echo '[IO.File]::Delete'", ""),
            // outside the folder
            ("rm ../other/x", "do"),
            ("rm -rf .", "d"),
            ("cd .. && rm x", "do"),
            ("rm C:/Windows/x", "do"),
            ("rm /c/elsewhere/x", "do"),
            ("rm ~/notes.txt", "do"),
            ("cd /d/x; git clean -f", "do"),
            ("rm //server/share/x", "do"),
            (
                "bash <(echo x); apply_patch <<'P'\n*** Begin Patch\n*** Delete File: ../x\n*** End Patch\nP",
                "do",
            ),
        ],
    );
    #[cfg(windows)]
    table(
        "Bash",
        &[
            ("rm /mnt/c/work/app/x", "d"),
            ("rm /cygdrive/c/elsewhere/x", "do"),
            ("rm /mnt/c/Users/me/AppData/Local/Temp/x", ""),
        ],
    );
}

#[test]
fn powershell_commands() {
    table(
        "PowerShell",
        &[
            ("Get-ChildItem", ""),
            ("Remove-Item -Recurse -Force .\\build", "d"),
            ("Get-ChildItem *.tmp | Remove-Item", "d"),
            ("ri C:\\other\\x", "do"),
            ("Remove-Item $path", "d"),
            ("Remove-Item $env:TEMP\\x", ""),
            ("Remove-Item x -WhatIf", ""),
            ("[IO.File]::Delete('a.txt')", "d"),
            ("[System.IO.Directory]::Delete(\"C:\\other\", $true)", "do"),
            ("$x = [IO.File]::Delete($p)", "d"),
            ("foreach ($f in $all) { Remove-Item $f }", "d"),
            ("Write-Output \"$(Remove-Item x)\"", "d"),
            ("Install-Module Pester", "i"),
            ("cmd /c \"rd /s /q build\"", "d"),
            ("git push --force; npm i", "fi"),
            ("Write-Host 'Remove-Item x'", ""),
        ],
    );
}

#[test]
fn each_providers_tools() {
    let file = |tool: &str, key: &str, path: &str| of(Cli::Claude, tool, json!({ key: path }));
    for tool in ["Edit", "MultiEdit", "Write", "Read"] {
        assert_eq!(file(tool, "file_path", "C:\\work\\app\\a.rs"), "", "{tool}");
        assert_eq!(file(tool, "file_path", "src/a.rs"), "", "{tool}");
        assert_eq!(file(tool, "file_path", "C:\\work\\b.rs"), "o", "{tool}");
    }
    assert_eq!(file("NotebookEdit", "notebook_path", "~/n.ipynb"), "o");
    // the temporary folder and the agents' own folders are nobody's news
    assert_eq!(file("Write", "file_path", "/tmp/x"), "");
    assert_eq!(
        file("Write", "file_path", "~/.claude/projects/p/memory/a.md"),
        ""
    );
    // Codex's patch
    let patch = |body: &str| {
        let command = format!("*** Begin Patch\n{body}\n*** End Patch");
        of(Cli::Codex, "apply_patch", json!({ "command": command }))
    };
    assert_eq!(patch("*** Add File: a.rs\n+x"), "");
    assert_eq!(patch("*** Delete File: a.rs"), "d");
    assert_eq!(patch("*** Update File: ../a.rs"), "o");
    // Codex's `Bash`: its own shell, else read both ways on Windows
    let codex = |input: Value| of(Cli::Codex, "Bash", input);
    let back = "Remove-Item C:\\other\\x";
    assert_eq!(codex(json!({ "command": back, "shell": "pwsh.exe" })), "do");
    assert_eq!(
        codex(json!({ "command": ["bash", "-lc", "git push -f"] })),
        "f"
    );
    // one reading as PowerShell, the other as Bash, and either's label stays
    let either = json!({ "command": "echo `\"; rm x" });
    let want = if cfg!(windows) { "d" } else { "" };
    assert_eq!(codex(either), want);
    assert_eq!(
        of(Cli::Claude, "Bash", json!({ "command": "echo `\"; rm x" })),
        ""
    );
    // Copilot CLI's names, as a card has them and as it has them
    for tool in ["Bash", "bash", "PowerShell", "powershell"] {
        let got = of(Cli::CopilotCli, tool, json!({ "command": "rm x" }));
        assert_eq!(got, "d", "{tool}");
    }
    // a tool with nothing to read
    assert_eq!(of(Cli::Claude, "WebFetch", json!({ "url": "x" })), "");
    assert_eq!(
        of(Cli::Claude, "mcp__fs__delete", json!({ "path": "/x" })),
        ""
    );
    assert!(risk(Cli::Claude, "Bash", None, CWD, &places(), &|_| false).is_empty());
}

#[test]
fn no_folder_and_the_whole_command() {
    let at = |cwd: &str, command: &str| {
        let input = json!({ "command": command });
        risk(Cli::Claude, "Bash", Some(&input), cwd, &places(), &|_| {
            false
        })
        .letters()
    };
    // an empty folder counts as inside
    assert_eq!(at("", "rm /x/y"), "d");
    // past the eight lines and 400 characters a card shows
    let long = format!("{}git push -f", "echo ok\n".repeat(200));
    assert_eq!(at(CWD, &long), "f");
}

/// A worktree of the chat's own repository is inside it.
#[test]
fn a_worktree_of_the_same_repository_is_inside() {
    let root: PathBuf = std::env::temp_dir().join(format!("chatq-risk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (main, tree, other) = (root.join("main"), root.join("tree"), root.join("other"));
    fs::create_dir_all(main.join(".git").join("worktrees").join("tree")).unwrap();
    fs::create_dir_all(&tree).unwrap();
    fs::create_dir_all(other.join(".git")).unwrap();
    let gitdir = main.join(".git/worktrees/tree");
    let link = format!("gitdir: {}\n", gitdir.to_string_lossy().replace('\\', "/"));
    fs::write(tree.join(".git"), link).unwrap();
    fs::create_dir_all(main.join("sub")).unwrap();
    let mut p = places();
    p.temp = vec!["/tmp".into()];
    let cwd = main.join("sub");
    let at = |path: PathBuf| {
        let input = json!({ "file_path": path.to_string_lossy() });
        risk(
            Cli::Claude,
            "Write",
            Some(&input),
            &cwd.to_string_lossy(),
            &p,
            &|_| false,
        )
        .letters()
    };
    let got = [
        at(main.join("a")),
        at(tree.join("a")),
        at(other.join("a")),
        at(root.join("a")),
    ];
    let _ = fs::remove_dir_all(&root);
    assert_eq!(got, ["", "", "o", "o"]);
}

#[test]
fn hostile_text_neither_panics_nor_runs_long() {
    let mut slow = Vec::new();
    for unit in [
        "$(",
        "(",
        "`",
        "\"",
        "'",
        "{",
        "{ ",
        ";",
        "|",
        "$a= ",
        "[void] ",
        "[void]",
        "<<A\n",
        "bash <<A\n",
        "<<a ",
        "cat <<a | ",
        "sudo ",
        "bash -c ",
        "apply_patch;",
        "apply_patch;\n*** Begin Patch\n",
        "if ",
        "if exist x ",
        "for x do ",
        "/s",
        "\\",
        "%",
        "rm a ",
        "cd a;",
        "@(",
        "@('a',",
        "find . -exec ",
        "start ",
        "iex ",
        "rm ../x ",
        "$'\\",
        "> ",
        "cmd /c ",
        "[IO.File]::Delete(",
        "\u{d55c}; ",
    ] {
        let text = unit.repeat(64 * 1024 / unit.len() + 1);
        for (cli, tool) in [
            (Cli::Claude, "Bash"),
            (Cli::Claude, "PowerShell"),
            (Cli::Codex, "Bash"),
        ] {
            let began = std::time::Instant::now();
            of(cli, tool, json!({ "command": text }));
            let took = began.elapsed();
            // Codex's `Bash` is read both ways
            let most = if cli == Cli::Codex { 2 } else { 1 };
            if took.as_secs_f64() >= f64::from(most) {
                slow.push(format!("{unit:?} as {cli:?} {tool}: {took:?}"));
            }
        }
    }
    // lists in a list, each ending in a comma: no text is joined twice
    let mut nested = format!("'{}',", "x".repeat(1000));
    for _ in 0..15 {
        nested = format!("@('a', {nested}),");
    }
    let began = std::time::Instant::now();
    of(Cli::Claude, "PowerShell", json!({ "command": nested }));
    let took = began.elapsed();
    if took.as_millis() >= 100 {
        slow.push(format!("nested lists: {took:?}"));
    }
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

#[test]
fn a_drive_written_another_way_with_a_variable_after() {
    table(
        "Bash",
        &[
            ("rm /mnt/c/work/$f", "d"),
            ("rm /cygdrive/c/work/app/$f", "d"),
            ("rm /c/work/app/$f", "d"),
            ("rm -rf /c/Users/me/AppData/Local/Temp/$f", ""),
            ("rm /c/Users/me/AppData/Local/Temp/x", ""),
            ("cd /c/work/app/src && rm x", "d"),
            ("cd $X; cd /c/work/app; rm x", "d"),
            ("pushd /c/elsewhere; rm x", "do"),
            ("git -C /c/work/app/sub clean -f", "d"),
        ],
    );
    #[cfg(windows)]
    table(
        "Bash",
        &[
            ("rm -rf /mnt/c/Users/me/AppData/Local/Temp/$f", ""),
            ("cd /mnt/c/work/app && rm x", "d"),
            ("cd /cygdrive/c/elsewhere && rm x", "do"),
            ("git -C /mnt/c/work/app clean -f", "d"),
        ],
    );
}

#[cfg(windows)]
#[test]
fn codex_with_no_shell_named() {
    let of = |command: &str| of(Cli::Codex, "Bash", json!({ "command": command }));
    assert_eq!(of("Remove-Item C:\\work\\app\\build\\x"), "d");
    assert_eq!(of("Remove-Item C:\\Users\\me\\AppData\\Local\\Temp\\x"), "");
    let readme = "cat > README.md <<'EOF'\nnpm install\nC:\\x\nEOF";
    assert_eq!(of(readme), "");
    assert_eq!(of("cat <<EOF\nnpm install\nEOF"), "");
    // both signs: both readings, and PowerShell has no heredoc to skip
    let both = "cat C:\\x <<EOF\nnpm ci\nEOF";
    assert_eq!(of(both), "i");
}

#[test]
fn powershell_blocks_and_assignments() {
    table(
        "PowerShell",
        &[
            ("gci *.log | %{ Remove-Item $_ }", "d"),
            (
                "if (Test-Path build){Remove-Item -Recurse -Force build}",
                "d",
            ),
            ("try{git push -f}catch{}", "f"),
            ("$out = git push --force 2>&1", "f"),
            ("$out=git push -f", "f"),
            ("$null = npm install", "i"),
            ("$x += npm ci", "i"),
            ("[void] (npm ci)", "i"),
            ("[void]npm ci", "i"),
            ("$h = @{a=1}", ""),
            ("\"{0}\" -f $x", ""),
            ("Write-Host ${env:x}", ""),
        ],
    );
}

#[test]
fn cmd_switches_are_no_targets() {
    table(
        "PowerShell",
        &[
            ("rd /s/q build", "d"),
            ("del /f/q/s *.obj", "d"),
            ("del /a:h x", "d"),
            ("cmd /c \"rmdir /s/q build\"", "d"),
            ("erase /a:-r x", "d"),
        ],
    );
}

#[test]
fn installs_with_options_before_the_verb() {
    table(
        "Bash",
        &[
            ("npm --prefix ./web ci", "i"),
            ("npm -C web ci", "i"),
            ("pnpm --filter app ci", "i"),
            ("uv --directory api sync", "i"),
            ("npm run ci", ""),
        ],
    );
}

#[test]
fn wrappers_and_text_that_is_run() {
    table(
        "Bash",
        &[
            ("exec rm x", "d"),
            ("setsid rm x", "d"),
            ("stdbuf -o L git push -f", "f"),
            ("nohup rm x &", "d"),
            ("command rm x", "d"),
            ("builtin command rm x", "d"),
            ("time -p rm x", "d"),
            ("wsl rm x", "d"),
            ("wsl -e rm x", "d"),
            ("wsl -- npm ci", "i"),
            ("doas rm x", "d"),
            ("bash <<'EOF'\nrm x\nEOF", "d"),
            ("sudo sh <<EOF\ngit push -f\nEOF", "f"),
            ("bash -s <<EOF | tee log\nnpm ci\nEOF", "i"),
            ("bash build.sh <<EOF\nrm x\nEOF", ""),
            ("eval 'git push -f'", "f"),
            ("eval \"$cmd\"", ""),
        ],
    );
    // `git push -f` as `-EncodedCommand` takes it
    let encoded = "ZwBpAHQAIABwAHUAcwBoACAALQBmAA==";
    table(
        "PowerShell",
        &[
            ("Start-Process git -ArgumentList 'push','-f'", "f"),
            (
                "Start-Process -FilePath npm -ArgumentList \"ci\" -Wait",
                "i",
            ),
            ("start \"\" /b npm ci", "i"),
            ("iex 'Remove-Item x'", "d"),
            ("Invoke-Expression -Command \"npm ci\"", "i"),
            ("iex $text", ""),
            (&format!("powershell -EncodedCommand {encoded}"), "f"),
            (&format!("pwsh -NoProfile -enc {encoded}"), "f"),
        ],
    );
}

#[test]
fn the_temporary_folder_as_each_shell_writes_it() {
    table(
        "Bash",
        &[
            ("cmd //c \"del %TEMP%\\x\"", ""),
            ("cmd //c \"rd /s/q %tmp%\\x\"", ""),
            ("cmd //c \"cd /d %TEMP% && del x\"", ""),
            ("cmd //c \"del %TEMPLATES%\\x\"", "d"),
            ("rm $TMPDIR/x", ""),
        ],
    );
    table(
        "PowerShell",
        &[
            ("[IO.File]::Delete(\"$env:TEMP\\x\")", ""),
            ("Remove-Item /tmp/x", ""),
        ],
    );
}

/// Past the lookups a path is not looked at, and says so.
#[test]
fn past_the_repository_lookups_a_path_is_outside() {
    let root: PathBuf = std::env::temp_dir().join(format!("chatq-looks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (main, tree) = (root.join("main"), root.join("tree"));
    fs::create_dir_all(main.join(".git").join("worktrees").join("tree")).unwrap();
    fs::create_dir_all(&tree).unwrap();
    let gitdir = main.join(".git/worktrees/tree");
    let link = format!("gitdir: {}\n", gitdir.to_string_lossy().replace('\\', "/"));
    fs::write(tree.join(".git"), link).unwrap();
    let mut p = places();
    p.temp = vec!["/tmp".into()];
    let at = |n: usize| {
        let files: Vec<String> = (0..n)
            .map(|i| format!("'{}/d{i}/a'", tree.to_string_lossy().replace('\\', "/")))
            .collect();
        let input = json!({ "command": format!("rm {}", files.join(" ")) });
        risk(
            Cli::Claude,
            "Bash",
            Some(&input),
            &main.to_string_lossy(),
            &p,
            &|_| false,
        )
        .letters()
    };
    let got = [at(10), at(80)];
    let _ = fs::remove_dir_all(&root);
    assert_eq!(got, ["d", "do"]);
}

#[test]
fn a_heredoc_is_fed_as_the_wrappers_have_it() {
    table(
        "Bash",
        &[
            ("wsl bash <<E\nrm x\nE", "d"),
            ("sudo -u root bash <<E\nrm x\nE", "d"),
            ("timeout 600 bash <<E\nnpm ci\nE", "i"),
            ("cat <<E | bash\ngit push -f\nE", "f"),
            ("cat <<E | sudo sh\nrm x\nE", "d"),
            ("cat <<E | bash; echo\nrm x\nE", "d"),
            ("cat <<E | grep a\nrm x\nE", ""),
            ("cat <<E | grep a | bash\nrm x\nE", ""),
            ("cat <<E; bash\nrm x\nE", ""),
        ],
    );
}

#[test]
fn cmds_if_and_for() {
    table(
        "Bash",
        &[
            ("cmd //c \"if exist build rd /s /q build\"", "d"),
            ("cmd //c \"if /i not exist x npm ci\"", "i"),
            ("cmd //c \"if errorlevel 1 git push -f\"", "f"),
            ("cmd //c \"if not defined V del x\"", "d"),
            ("cmd //c \"if %A%==1 del x\"", "d"),
            ("cmd //c 'if \"%1\"==\"\" del x'", "d"),
            ("cmd //c 'if \"%1\" == \"\" del x'", "d"),
            ("cmd //c \"for %f in (*.log) do del %f\"", "d"),
            ("cmd //c \"if exist a if exist b del x\"", "d"),
            ("cmd //c \"if exist del echo\"", ""),
            ("if exist rm x", ""),
        ],
    );
}

#[test]
fn doubled_switches_are_no_network_paths() {
    table(
        "Bash",
        &[
            ("cmd //c rd //s //q build", "d"),
            ("cmd //c del //f //q x", "d"),
            ("rmdir //s //q build", "d"),
            ("rm //s/share/x", "do"),
        ],
    );
}

#[test]
fn a_patch_given_as_an_argument() {
    let patch = "*** Begin Patch\n*** Delete File: ../x\n*** End Patch";
    let argv = json!({ "command": ["apply_patch", patch] });
    for tool in ["Bash", "apply_patch"] {
        assert_eq!(of(Cli::Codex, tool, argv.clone()), "do", "{tool}");
    }
    table("Bash", &[(&format!("apply_patch '{patch}'"), "do")]);
}

#[cfg(windows)]
#[test]
fn quoted_signs_leave_codex_both_readings() {
    let of = |command: &str| of(Cli::Codex, "Bash", json!({ "command": command }));
    // a quoted `<<` is no heredoc: PowerShell's reading stays
    assert_eq!(of("echo '<<EOF'; $null = npm install"), "i");
    // a quoted path, one after `%` or a letter, or in a comment: Bash's stays
    for command in [
        "echo 'C:\\y' \\\"; rm x",
        "echo %d:\\n \\\"; rm x",
        "echo ab:\\n \\\"; rm x",
        "echo \\\"; rm x # C:\\y",
    ] {
        assert_eq!(of(command), "d", "{command}");
    }
    // a heredoc in `$( )` in quotes is one all the same
    let message = "git commit -m \"$(cat <<'EOF'\nnpm install\nEOF\n)\"";
    assert_eq!(of(message), "");
}

#[test]
fn what_powershell_and_the_others_start_or_delete() {
    table(
        "PowerShell",
        &[
            ("$null=[IO.File]::Delete('a.txt')", "d"),
            ("[void] [System.IO.File]::Delete($p)", "d"),
            ("[void][IO.Directory]::Delete('C:\\other')", "do"),
            ("Start-Process git 'push --force'", "f"),
            ("start git 'push --force' -Wait", "f"),
            ("Start-Process cmd.exe '/c rd /s /q build'", "d"),
            ("Start-Process git -ArgumentList @('push','-f')", "f"),
            (
                "Start-Process git -ArgumentList @('push', '-f') -NoNewWindow",
                "f",
            ),
            ("Remove-Item @('C:\\other\\a','b')", "do"),
            ("Start-Process git -ArgumentList @('status')", ""),
        ],
    );
    table(
        "Bash",
        &[
            ("powershell \"Remove-Item x\"", "d"),
            (
                "powershell.exe -NoProfile -ExecutionPolicy Bypass \"npm ci\"",
                "i",
            ),
            ("powershell -ep bypass git push -f", "f"),
            ("powershell -File x.ps1 rm", ""),
            ("pwsh \"rm x\"", ""),
            ("pwsh -nop x.ps1", ""),
        ],
    );
}

#[test]
fn powershells_quoted_first_word_is_a_string() {
    table(
        "PowerShell",
        &[
            ("$verb = \"del\"", ""),
            ("$verb=\"del\"", ""),
            ("$verbs = @('del')", ""),
            ("\"rm x\"", ""),
            ("'rm' x", ""),
            ("if ($a) { \"rm x\" }", ""),
            ("Get-Date && \"rm x\"", ""),
            ("& \"rm\" x", "d"),
            ("&'git' push -f", "f"),
            (". \"rm\" x", "d"),
            ("if ($a) { & 'rm' x }", "d"),
            ("cmd /c '\"rm\" x'", "d"),
        ],
    );
    table("Bash", &[("\"rm\" x", "d")]);
}

/// Commands made of the lexer's own characters, from a fixed seed.
#[test]
fn made_up_text_never_panics() {
    const PIECES: &[&str] = &[
        " ",
        " ",
        " ",
        "\n",
        "\r\n",
        "\t",
        ";",
        "|",
        "||",
        "&",
        "&&",
        ">",
        "<",
        "<<",
        "<<-",
        "<<'E'",
        "E",
        "(",
        ")",
        "$(",
        "{",
        "}",
        "${",
        "[",
        "]",
        "\"",
        "'",
        "`",
        "\\",
        "$",
        "$'",
        "@'",
        "'@",
        "@\"",
        "#",
        "=",
        "+=",
        ",",
        ":",
        "*",
        "?",
        "!",
        "~",
        "..",
        "/",
        "-",
        "--",
        "$f",
        "$x=",
        "$env:TEMP",
        "%TEMP%",
        "/tmp",
        "/mnt/c",
        "/mnt/c/work/",
        "/cygdrive/c",
        "/c/",
        "/c",
        "C:\\",
        "/s/q",
        "rm ",
        "del ",
        "rd ",
        "rmdir ",
        "cd ",
        "pushd ",
        "git ",
        "-C ",
        "push ",
        "clean -f ",
        "npm ",
        "ci ",
        "find . -exec ",
        "-delete ",
        "bash <<E\n",
        "bash -c ",
        "cmd /c ",
        "pwsh -enc ",
        "AAAA",
        "eval ",
        "iex ",
        "start ",
        "Start-Process ",
        "-ArgumentList ",
        "sudo ",
        "wsl ",
        "apply_patch ",
        "*** Begin Patch\n",
        "*** Delete File: ",
        "*** End Patch",
        "[void]",
        "[IO.File]::Delete(",
        "\u{d55c}",
        "\u{ae00}",
        "\u{1f600}",
        "\u{e9}",
        "a",
        "x",
    ];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut below = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let began = std::time::Instant::now();
    for round in 0..4000 {
        let mut text = String::new();
        for _ in 0..1 + below(40) {
            text.push_str(PIECES[below(PIECES.len())]);
        }
        for cli in [Cli::Claude, Cli::Codex, Cli::Antigravity, Cli::CopilotCli] {
            for tool in ["Bash", "PowerShell", "apply_patch", "Write"] {
                let input = json!({ "command": text, "file_path": text, "workdir": "" });
                let got = std::panic::catch_unwind(|| of(cli, tool, input));
                assert!(got.is_ok(), "round {round}, {tool}: {text:?}");
            }
        }
    }
    let took = began.elapsed();
    assert!(took.as_secs() < 10, "{took:?}");
}

/// One table: the page's and the desk device's copies say the same words for
/// the same letters, in the same order.
#[test]
fn the_page_and_the_firmware_hold_the_same_words() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let read = |f: &str| fs::read_to_string(root.join(f)).unwrap();
    let page = read("docs/reply.html");
    let firmware = read("device/src/ui/hud_answer.cpp");
    let of_page: Vec<String> = LABELS
        .iter()
        .map(|(c, w)| format!("['{c}', '{w}']"))
        .collect();
    let of_firmware: Vec<String> = LABELS
        .iter()
        .map(|(c, w)| format!("{{'{c}', \"{w}\"}}"))
        .collect();
    for (file, text, want) in [
        (
            "reply.html",
            &page,
            format!("var RISK = [{}];", of_page.join(", ")),
        ),
        (
            "hud_answer.cpp",
            &firmware,
            format!("kRisk[] = {{{}}};", of_firmware.join(", ")),
        ),
    ] {
        assert!(text.contains(&want), "{file} has no {want}");
    }
    assert_eq!(words("oxd"), "DELETES FILES, OUTSIDE PROJECT");
    assert_eq!(words(""), "");
}
