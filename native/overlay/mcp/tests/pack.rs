// native/mcp.ps1 run by Windows PowerShell 5.1 over
// an exe it is given, not one it builds: the zip holds the three entries,
// named with a forward slash, and the manifest's version is filled in. Its
// folders are under the test exe's own, data/mcp-test/pack-*.
//
// The exe it packs is the one cargo built for this run: the script asks it
// its version, so a stand-in file would be refused. PATH holds PowerShell's
// own folder alone, so the script finds no npx and does not go to the
// network; the validate run is the Tier 1 step's (TESTING.md).

#![cfg(windows)]

mod common;

use common::case;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_chatq-mcp");
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn repo() -> PathBuf {
    // native/overlay/mcp -> native/overlay -> native -> the checkout
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf()
}

fn powershell() -> PathBuf {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    PathBuf::from(sys).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}

fn ps(args: &[&str]) -> std::process::Output {
    let ps = powershell();
    Command::new(&ps)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass"])
        .args(args)
        .env("PATH", ps.parent().unwrap())
        .output()
        .expect("Windows PowerShell starts")
}

fn pack(root: &std::path::Path, version: Option<&str>) -> std::process::Output {
    let script = repo().join("native").join("mcp.ps1");
    let target = root.join("target");
    let mut args = vec![
        "-File",
        script.to_str().unwrap(),
        "-Root",
        root.to_str().unwrap(),
        "-Exe",
        EXE,
        "-TargetDir",
        target.to_str().unwrap(),
    ];
    if let Some(v) = version {
        args.extend(["-Version", v]);
    }
    ps(&args)
}

#[test]
fn the_pack_holds_the_manifest_the_icon_and_the_exe_with_the_version_filled_in() {
    let f = case("pack-ok");
    let o = pack(&f.root, Some(VERSION));
    let said = String::from_utf8_lossy(&o.stdout);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "stdout: {said}\nstderr: {err}");
    assert!(said.contains("npx was not found"), "{said}");
    let mcpb = f.root.join("bin").join(VERSION).join("chatq.mcpb");
    assert!(mcpb.is_file(), "{said}");
    assert!(!mcpb.with_extension("mcpb.part").exists());

    // the zip read back by .NET's own reader
    let script = "Add-Type -AssemblyName System.IO.Compression.FileSystem; \
        $z = [IO.Compression.ZipFile]::OpenRead($args[0]); \
        try { foreach ($e in $z.Entries) { \"$($e.FullName)|$($e.Length)\" }; '---'; \
        $r = New-Object IO.StreamReader($z.GetEntry('manifest.json').Open()); $r.ReadToEnd(); $r.Dispose() } \
        finally { $z.Dispose() }";
    let o = ps(&[
        "-Command",
        &format!("& {{ {script} }}"),
        mcpb.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    let (names, manifest) = out.split_once("---").expect(&out);
    let entries: Vec<(&str, u64)> = names
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (n, len) = l.trim().split_once('|').unwrap();
            (n, len.parse().unwrap())
        })
        .collect();
    let named: Vec<&str> = entries.iter().map(|e| e.0).collect();
    assert_eq!(named, ["manifest.json", "icon.png", "server/chatq-mcp.exe"]);
    assert_eq!(
        entries[1].1,
        std::fs::metadata(repo().join("extension").join("icon.png"))
            .unwrap()
            .len()
    );
    assert_eq!(entries[2].1, std::fs::metadata(EXE).unwrap().len());

    let m: Value =
        serde_json::from_str(manifest.trim().trim_start_matches('\u{feff}')).expect(manifest);
    assert_eq!(m["version"], VERSION);
    assert!(!manifest.contains("0.0.0"), "the placeholder is gone");
    assert_eq!(m["manifest_version"], "0.3");
    assert_eq!(m["server"]["entry_point"], "server/chatq-mcp.exe");
    assert_eq!(
        m["server"]["mcp_config"]["args"][1],
        "${user_config.chatq_dir}"
    );
    assert_eq!(m["compatibility"]["platforms"][0], "win32");

    // a second run replaces the pack, and leaves no piece of one
    let o = pack(&f.root, Some(VERSION));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(mcpb.is_file());
}

#[test]
fn an_exe_of_another_version_is_refused_and_nothing_is_written() {
    let f = case("pack-refused");
    let o = pack(&f.root, Some("9.9.9"));
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("mcp: ") && err.contains("is not chatq-mcp 9.9.9"),
        "{err}"
    );
    assert!(!f.root.join("bin").exists());
}

#[test]
fn with_no_version_given_the_pack_takes_the_crates() {
    let f = case("pack-default");
    let o = pack(&f.root, None);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(
        f.root
            .join("bin")
            .join(VERSION)
            .join("chatq.mcpb")
            .is_file()
    );
}
