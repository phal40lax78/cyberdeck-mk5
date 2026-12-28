//! The panel's version is the loader's `$script:ChatVersion`, as chatqd's
//! is (native/crates/chatqd/build.rs, SPEC 4.6): the exe ships inside the
//! VSIX under bin/<version>/, and extension/build.js stages it only when
//! `chatq-overlay --version` names the loader's version. A copy of chatqd's
//! build script, because a build script cannot use the crate beside it.

use std::path::Path;

fn loader_version(text: &str) -> Option<String> {
    const HEAD: &str = "$script:ChatVersion = '";
    text.split(['\n', '\r']).find_map(|line| {
        let mut it = line.strip_prefix(HEAD)?;
        let mut parts = Vec::new();
        for k in 0..3 {
            let n = it.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            parts.push(&it[..n]);
            it = it[n..].strip_prefix(if k < 2 { '.' } else { '\'' })?;
        }
        Some(parts.join("."))
    })
}

/// The version resource, icon and `asInvoker` manifest of chatq-overlay.exe, as
/// chatqd's (native/crates/chatqd/build.rs `embed_version_resource`,
/// docs/m7-spec.md 10.2). The manifest says nothing of DPI: the panel sets
/// its awareness at run time (picker.rs, winit), which a manifest's own
/// setting would turn into a refused call. Windows targets only.
fn embed_version_resource(
    version: &str,
    description: &str,
    file: &str,
    manifest: &Path,
    icon: &Path,
) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", icon.display());
    let nums: Vec<&str> = version.split('.').collect();
    assert!(
        nums.len() == 3,
        "ChatVersion {version} is not major.minor.patch"
    );
    let company = "Cyberdeck Mk.5";
    let rc = format!(
        r#"1 24 "{manifest}"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "{company}"
      VALUE "ProductName", "Cyberdeck Mk.5"
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "{file}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 0x04B0
  END
END
"#,
        manifest = manifest.display().to_string().replace('\\', "/"),
        icon = icon.display().to_string().replace('\\', "/"),
        a = nums[0],
        b = nums[1],
        c = nums[2],
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let path = out.join("version.rc");
    std::fs::write(&path, rc).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    if let Err(e) = embed_resource::compile(&path, embed_resource::NONE).manifest_required() {
        panic!("the version resource did not build: {e}");
    }
}

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let loader = Path::new(&dir).join("../../Chat-Session-Agent-Mk5.ps1");
    println!("cargo:rerun-if-changed={}", loader.display());
    let bytes =
        std::fs::read(&loader).unwrap_or_else(|e| panic!("cannot read {}: {e}", loader.display()));
    // latin1, as extension/setup.js reads it
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let want = loader_version(&text).expect("the loader has no $script:ChatVersion line");
    let have = std::env::var("CARGO_PKG_VERSION").unwrap();
    assert!(
        want == have,
        "native/overlay/Cargo.toml says {have} but the loader's ChatVersion is {want}: bump them together"
    );

    // as chatqd's: a release exe that needs vcruntime140.dll is the wrong
    // one to ship, so a release build without +crt-static is refused
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let features = env("CARGO_CFG_TARGET_FEATURE");
    assert!(
        env("CARGO_CFG_TARGET_ENV") != "msvc"
            || env("PROFILE") != "release"
            || features.split(',').any(|f| f == "crt-static"),
        "a release build needs +crt-static: run it inside native/, or pass \
         --config native/.cargo/config.toml"
    );

    // the description is what Task Manager and the firewall's prompt show, for
    // the panel and, under the name chatqd.exe, for the watcher alike
    embed_version_resource(
        &have,
        "chatq",
        "chatq-overlay.exe",
        &Path::new(&dir).join("chatq-overlay.manifest"),
        // skins/tools/make_icon.py's; the Start menu's shortcut shows it
        &Path::new(&dir).join("icon.ico"),
    );
}
