//! Where chatqd's tests find `fake-cli`, the
//! test-only program that stands in for `claude` and `codex`.
//!
//! `cargo test --workspace` (CI's line) has built it beside the test
//! binaries before any test runs. When it is not there, as after
//! `cargo test -p chatqd` alone, the first test to ask builds it with the
//! cargo that is running the tests and the same target folder. A stale one
//! is not rebuilt: `--workspace` does that.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The built `fake-cli`.
pub fn exe() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let me = std::env::current_exe().expect("the test's own path");
        // <target>/<profile>/deps/<test exe>, or since cargo 1.100's build-dir
        // layout <target>/<profile>/build/<pkg>/<hash>/out/<test exe>: the
        // profile is the folder above the nearest `deps` or `build`.
        let profile = me
            .ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == "deps" || n == "build"))
            .and_then(Path::parent)
            .expect("a target folder");
        let name = format!("fake-cli{}", std::env::consts::EXE_SUFFIX);
        let exe = profile.join(&name);
        if !exe.exists() {
            let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
            let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
            cargo
                .args(["build", "-p", "fake-cli", "--manifest-path"])
                .arg(manifest)
                .arg("--target-dir")
                .arg(profile.parent().expect("a target folder"));
            if profile.file_name().is_some_and(|p| p == "release") {
                cargo.arg("--release");
            }
            let built = cargo.status().expect("cargo starts");
            assert!(built.success(), "cargo build -p fake-cli failed");
        }
        assert!(exe.exists(), "no {} after the build", exe.display());
        exe
    })
}
