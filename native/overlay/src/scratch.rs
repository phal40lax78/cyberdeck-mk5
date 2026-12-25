//! The folder a test writes in: maint's tests', and those of what a Mac has
//! too, where maint is not.

/// A folder of its own for one test, beside the test exe (as packzip's and
/// skin's tests do), emptied first. Beside the exe, not under the manifest
/// dir, so it follows `--target-dir` out of the repo. Under a folder of the
/// run's process id, so two `cargo test` runs at once (the same exe) do not
/// empty each other's folders; the first call of a run sweeps what earlier
/// runs left, a day old or more.
pub fn scratch(module: &str, name: &str) -> std::path::PathBuf {
    static SWEPT: std::sync::Once = std::sync::Once::new();
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
        .join("maint-test");
    SWEPT.call_once(|| {
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        for old in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let age = old.metadata().and_then(|m| m.modified()).ok();
            if age.and_then(|t| t.elapsed().ok()).is_some_and(|e| e >= day) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
    });
    let dir = root
        .join(format!("p{}", std::process::id()))
        .join(module)
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
