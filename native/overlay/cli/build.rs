//! The version is the loader's `$script:ChatVersion`, and a Windows exe says
//! it in its version resource, as the panel's does (../build.rs; a build
//! script cannot use the one beside it).

use std::path::Path;

fn loader_version(text: &str) -> Option<String> {
    const HEAD: &str = "$script:ChatVersion = '";
    text.split(['\n', '\r']).find_map(|line| {
        let v = line.strip_prefix(HEAD)?.split('\'').next()?;
        let ok = v.split('.').count() == 3
            && v.split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        ok.then(|| v.to_string())
    })
}

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let loader = Path::new(&dir).join("../../../Chat-Session-Agent-Mk5.ps1");
    println!("cargo:rerun-if-changed={}", loader.display());
    let bytes =
        std::fs::read(&loader).unwrap_or_else(|e| panic!("cannot read {}: {e}", loader.display()));
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let want = loader_version(&text).expect("the loader has no $script:ChatVersion line");
    let have = std::env::var("CARGO_PKG_VERSION").unwrap();
    assert!(
        want == have,
        "native/overlay/cli/Cargo.toml says {have} but the loader's ChatVersion is {want}: bump them together"
    );

    let env = |k: &str| std::env::var(k).unwrap_or_default();
    assert!(
        env("CARGO_CFG_TARGET_ENV") != "msvc"
            || env("PROFILE") != "release"
            || env("CARGO_CFG_TARGET_FEATURE")
                .split(',')
                .any(|f| f == "crt-static"),
        "a release build needs +crt-static: run it inside native/, or pass \
         --config native/.cargo/config.toml"
    );
    if env("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let parent = Path::new(&dir).join("..");
    let manifest = parent.join("chatq-overlay.manifest");
    let icon = parent.join("icon.ico");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", icon.display());
    let slashed = |p: &Path| p.display().to_string().replace('\\', "/");
    let rc = format!(
        r#"1 24 "{manifest}"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {nums},0
PRODUCTVERSION {nums},0
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Cyberdeck Mk.5"
      VALUE "ProductName", "Cyberdeck Mk.5"
      VALUE "FileDescription", "chatq commands"
      VALUE "FileVersion", "{have}"
      VALUE "ProductVersion", "{have}"
      VALUE "OriginalFilename", "chatq-cli.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 0x04B0
  END
END
"#,
        manifest = slashed(&manifest),
        icon = slashed(&icon),
        nums = have.replace('.', ","),
    );
    let path = std::path::PathBuf::from(env("OUT_DIR")).join("version.rc");
    std::fs::write(&path, rc).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    if let Err(e) = embed_resource::compile(&path, embed_resource::NONE).manifest_required() {
        panic!("the version resource did not build: {e}");
    }
}
