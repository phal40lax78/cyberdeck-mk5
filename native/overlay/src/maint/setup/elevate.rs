// The elevated child (docs/maintenance-spec.md 5.5, 4.4, step 4.2): the
// machine-wide items of Apply need an administrator, and only they ask. The
// window's process starts its own exe through `ShellExecuteExW` with the verb
// `runas` as
//
//     setup elevated --root <R> --backup <stamp> <item>...
//
// and waits on it. There is no job file: the child acts on its command line
// alone, and takes from it only item ids of the catalog (privacy.rs), each of
// machine scope, so what an administrator writes is the catalog's values and
// nothing a caller chose. The stamp is the folder's name below
// `<R>/data/backups/`; the child builds the path itself and refuses it when it
// or a folder above it up to the root is a link or junction. Its answer is
// `elevated-result.json` in that folder, created new, which the parent folds
// into `backup.json`.
//
// The seams: [Elevator] asks Windows (the real one is [SystemElevator]; no
// test builds it, a test hands Apply an elevator that runs [run] in-process
// over a fake machine), and [run] writes through the [Machine], [Writer] and
// [Runner] it is given, as privacy.rs does.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::privacy::{self, Item, Machine, Scope, Writer};
use crate::maint::env::Env;
use crate::maint::out;
use crate::maint::run::Runner;

/// The child's answer, in the backup folder.
pub const RESULT: &str = "elevated-result.json";

/// FILE_ATTRIBUTE_REPARSE_POINT
const REPARSE: u32 = 0x400;

/// What the child's command line says: `--root R` (or `--root=R`),
/// `--backup S` (or `--backup=S`), and every other word an item id. A word
/// that names no item is therefore an id to refuse, not one to skip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub root: Option<PathBuf>,
    pub backup: Option<String>,
    pub ids: Vec<String>,
}

/// The words after `setup elevated`.
pub fn parse(words: &[&str]) -> Request {
    let mut r = Request::default();
    let mut it = words.iter();
    while let Some(w) = it.next() {
        if *w == "--root" {
            r.root = it.next().map(PathBuf::from);
        } else if let Some(v) = w.strip_prefix("--root=") {
            r.root = Some(PathBuf::from(v));
        } else if *w == "--backup" {
            r.backup = it.next().map(|s| s.to_string());
        } else if let Some(v) = w.strip_prefix("--backup=") {
            r.backup = Some(v.to_string());
        } else {
            r.ids.push(w.to_string());
        }
    }
    r
}

/// `(import|apply)-\d{8}-\d{6}`: the only folder names the child builds.
pub fn is_stamp(s: &str) -> bool {
    let Some(digits) = s
        .strip_prefix("import-")
        .or_else(|| s.strip_prefix("apply-"))
    else {
        return false;
    };
    let b = digits.as_bytes();
    b.len() == 15
        && b[8] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || c.is_ascii_digit())
}

/// A folder that is there and is no link or junction.
fn plain_dir(p: &Path) -> Result<(), String> {
    match fs::symlink_metadata(p) {
        Err(_) => Err(format!("{} is not there", p.display())),
        Ok(m) if m.file_attributes() & REPARSE != 0 => Err(format!(
            "{} is a link or junction; an administrator writes nowhere through one",
            p.display()
        )),
        Ok(m) if !m.is_dir() => Err(format!("{} is not a folder", p.display())),
        Ok(_) => Ok(()),
    }
}

/// A path that is not there or is no link or junction: what an administrator
/// may append to.
pub fn no_link(p: &Path) -> bool {
    match fs::symlink_metadata(p) {
        Ok(m) => m.file_attributes() & REPARSE == 0,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// What a request asks for once it is known to be sound: the items, in the
/// catalog's order, and the backup folder. Nothing is written before every
/// part of it has passed.
fn sound(env: &Env, req: &Request) -> Result<(Vec<&'static Item>, PathBuf), String> {
    let Some(stamp) = req.backup.as_deref() else {
        return Err("no --backup folder name was given".into());
    };
    if !is_stamp(stamp) {
        return Err(format!(
            "\"{stamp}\" is not the name of an import or apply folder"
        ));
    }
    if req.ids.is_empty() {
        return Err("no item was given".into());
    }
    for id in &req.ids {
        match privacy::find(id) {
            None => return Err(format!("\"{id}\" is not an item of the privacy catalog")),
            Some(i) if i.scope != Scope::Machine => {
                return Err(format!(
                    "{id} is not a machine-wide item; it is written unelevated"
                ));
            }
            Some(_) => {}
        }
    }
    let dir = env.backups_dir().join(stamp);
    for folder in [env.data(), env.backups_dir(), dir.clone()] {
        plain_dir(&folder)?;
    }
    let items = privacy::CATALOG
        .iter()
        .filter(|i| req.ids.iter().any(|id| id == i.id))
        .collect();
    Ok((items, dir))
}

/// The child's work: refuse a request that is not sound, then write each
/// item and the old values into `elevated-result.json`. `partly` when an item
/// did not go in or the answer could not be written whole.
pub fn run(
    env: &Env,
    req: &Request,
    m: &dyn Machine,
    w: &dyn Writer,
    runner: &dyn Runner,
) -> Value {
    let (items, dir) = match sound(env, req) {
        Ok(x) => x,
        Err(e) => return out::refused(&e),
    };
    // the answer's file is taken before anything is written, so a folder that
    // already holds one is refused with the machine untouched
    let mut file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(dir.join(RESULT))
    {
        Ok(f) => f,
        Err(e) => return out::refused(&format!("{RESULT} cannot be made: {e}")),
    };
    let done = privacy::apply(&items, m, w, runner, &env.home);
    let doc = json!({ "items": done.iter().map(privacy::Applied::json).collect::<Vec<_>>() });
    let text = serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n";
    let wrote = file.write_all(text.as_bytes()).and_then(|()| file.flush());
    let mut failed: Vec<Value> = done
        .iter()
        .filter(|d| !d.ok)
        .map(|d| json!({"id": d.id, "why": d.why}))
        .collect();
    if let Err(e) = wrote {
        failed.push(json!({"id": RESULT, "why": e.to_string()}));
    }
    json!({
        "outcome": if failed.is_empty() { "applied" } else { "partly" },
        "items": done.len(),
        "failed": failed,
    })
}

// ---- the parent's side ----------------------------------------------------

/// What asking Windows for an administrator came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// the child ran and ended with this exit code
    Ran(i32),
    /// the user said no at the UAC prompt
    Declined,
    /// it could not be started or waited on
    Failed(String),
}

/// Where UAC is asked. A test hands Apply its own: it runs the child's [run]
/// over a fake machine, or answers declined, and no real prompt is raised.
pub trait Elevator {
    /// This process already runs elevated: machine items are then written
    /// in-process.
    fn is_elevated(&self) -> bool;
    /// Starts `exe` with `args` as an administrator, hidden, and waits for it.
    fn run(&self, exe: &Path, args: &[String]) -> Asked;
}

/// The child's command line for an Apply: `setup elevated --root <R> --backup
/// <folder> <item>...`.
pub fn command(env: &Env, folder: &str, ids: &[&str]) -> Vec<String> {
    let mut args = vec![
        "setup".to_string(),
        "elevated".into(),
        "--root".into(),
        env.root.to_string_lossy().into_owned(),
        "--backup".into(),
        folder.to_string(),
    ];
    args.extend(ids.iter().map(|i| i.to_string()));
    args
}

/// One argument as the C runtime reads it back: in quotes when it holds a
/// space, a tab or a quote, with a quote and the backslashes before it
/// escaped, and the backslashes before the closing quote doubled.
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    let mut s = String::from("\"");
    let mut slashes = 0usize;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                s.push_str(&"\\".repeat(slashes * 2 + 1));
                s.push('"');
                slashes = 0;
            }
            _ => {
                s.push_str(&"\\".repeat(slashes));
                s.push(c);
                slashes = 0;
            }
        }
    }
    s.push_str(&"\\".repeat(slashes * 2));
    s.push('"');
    s
}

/// What the child said of each item asked of it: `(id, ok, why, before)`,
/// in the order asked. An item the file does not hold, or a file that cannot
/// be read, is an `Err` of words.
pub type Said = (String, bool, Option<String>, Vec<Value>);

pub fn read_result(dir: &Path, ids: &[&str]) -> Result<Vec<Said>, String> {
    let bytes = fs::read(dir.join(RESULT)).map_err(|e| format!("{RESULT} was not read: {e}"))?;
    let doc: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("{RESULT} is not JSON: {e}"))?;
    let items = doc["items"].as_array().ok_or("it holds no items")?;
    Ok(ids
        .iter()
        .map(|id| {
            // only what was asked is read; an item it does not name did not go in
            match items.iter().find(|i| i["id"].as_str() == Some(id)) {
                Some(i) => (
                    id.to_string(),
                    i["ok"].as_bool().unwrap_or(false),
                    i["why"].as_str().map(String::from),
                    i["before"].as_array().cloned().unwrap_or_default(),
                ),
                None => (
                    id.to_string(),
                    false,
                    Some("the elevated step did not answer for it".to_string()),
                    Vec::new(),
                ),
            }
        })
        .collect())
}

// ---- the real elevator ----------------------------------------------------

/// How long the parent waits on the child, UAC's prompt included.
const WAIT_MS: u32 = 15 * 60 * 1000;

/// Windows' own: the process token and `ShellExecuteExW` with `runas`. Only
/// the tool's own run builds one; no test does (a UAC prompt is a Tier 1 act).
pub struct SystemElevator;

impl Elevator for SystemElevator {
    fn is_elevated(&self) -> bool {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let mut token = HANDLE::default();
        // SAFETY: the token is this call's own and closed below; `got` and
        // `info` outlive the query.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut info = TOKEN_ELEVATION::default();
            let mut got = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut info as *mut TOKEN_ELEVATION).cast()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut got,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && info.TokenIsElevated != 0
        }
    }

    fn run(&self, exe: &Path, args: &[String]) -> Asked {
        use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
        use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        use windows::Win32::UI::Shell::{
            SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        };
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        use windows::core::{HRESULT, HSTRING, w};

        let file = HSTRING::from(exe.as_os_str());
        let params = HSTRING::from(
            args.iter()
                .map(|a| quote_arg(a))
                .collect::<Vec<_>>()
                .join(" "),
        );
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: windows::core::PCWSTR(file.as_ptr()),
            lpParameters: windows::core::PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: `file` and `params` outlive the call; the process handle it
        // returns is this function's own and closed on every path.
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut info) {
                return if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                    Asked::Declined
                } else {
                    Asked::Failed(e.message())
                };
            }
            let h = info.hProcess;
            if h.is_invalid() {
                return Asked::Failed("Windows gave no process to wait on".into());
            }
            let waited = WaitForSingleObject(h, WAIT_MS);
            let mut code = 0u32;
            let got = GetExitCodeProcess(h, &mut code);
            let _ = CloseHandle(h);
            if waited != WAIT_OBJECT_0 {
                return Asked::Failed("it did not finish in 15 minutes".into());
            }
            match got {
                Ok(()) => Asked::Ran(code as i32),
                Err(e) => Asked::Failed(e.message()),
            }
        }
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;

    type Answer = Box<dyn Fn(&[String]) -> Asked>;

    /// An elevator of tests: it raises no prompt. Elevated or not as set;
    /// each ask is kept, and answered as `answer` says (in-process, over a
    /// fake machine, the way the child would).
    pub struct Fake {
        pub elevated: bool,
        pub asked: RefCell<Vec<(PathBuf, Vec<String>)>>,
        pub answer: Answer,
    }

    impl Fake {
        pub fn new(elevated: bool, answer: impl Fn(&[String]) -> Asked + 'static) -> Fake {
            Fake {
                elevated,
                asked: RefCell::new(Vec::new()),
                answer: Box::new(answer),
            }
        }

        /// One that says no at the prompt.
        pub fn declining() -> Fake {
            Fake::new(false, |_| Asked::Declined)
        }
    }

    impl Elevator for Fake {
        fn is_elevated(&self) -> bool {
            self.elevated
        }
        fn run(&self, exe: &Path, args: &[String]) -> Asked {
            self.asked
                .borrow_mut()
                .push((exe.to_path_buf(), args.to_vec()));
            (self.answer)(args)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::privacy::fake::{Rig, Table};
    use super::*;
    use crate::maint::run::Fake as FakeRunner;
    use crate::maint::scratch;

    /// A root and home in a scratch folder, with the backup folder `stamp`
    /// made as the parent makes it.
    fn fixture(name: &str, stamp: &str) -> (Env, PathBuf) {
        let d = scratch("elevate", name);
        let env = Env::under(&d.join("home"), &d.join("root"));
        let dir = env.backups_dir().join(stamp);
        fs::create_dir_all(&dir).unwrap();
        (env, dir)
    }

    fn req(stamp: &str, ids: &[&str]) -> Request {
        Request {
            root: None,
            backup: Some(stamp.to_string()),
            ids: ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    const STAMP: &str = "apply-20261216-101500";

    #[test]
    fn the_command_line_is_the_root_the_folder_and_ids() {
        assert_eq!(
            parse(&[
                "--root",
                r"D:\Tools\chat",
                "--backup",
                STAMP,
                "location",
                "error-reporting"
            ]),
            Request {
                root: Some(PathBuf::from(r"D:\Tools\chat")),
                backup: Some(STAMP.to_string()),
                ids: vec!["location".into(), "error-reporting".into()],
            }
        );
        let r = parse(&[
            r"--root=D:\x",
            &format!("--backup={STAMP}"),
            "location",
            "--wat",
        ]);
        assert_eq!(r.root, Some(PathBuf::from(r"D:\x")));
        assert_eq!(r.backup.as_deref(), Some(STAMP));
        // an unknown flag is an id: it is refused, not skipped
        assert_eq!(r.ids, ["location", "--wat"]);
        let env = Env::under(Path::new(r"C:\h"), Path::new(r"D:\Tools\chat"));
        let args = command(&env, STAMP, &["location", "telemetry-services"]);
        assert_eq!(
            parse(&args[2..].iter().map(String::as_str).collect::<Vec<_>>()).ids,
            ["location", "telemetry-services"]
        );
        assert_eq!(&args[..2], ["setup", "elevated"]);
    }

    #[test]
    fn arguments_are_quoted_the_way_the_runtime_reads_them() {
        assert_eq!(quote_arg("location"), "location");
        assert_eq!(quote_arg(r"C:\Tools\chat"), r"C:\Tools\chat");
        assert_eq!(quote_arg(r"C:\My Tools\chat"), r#""C:\My Tools\chat""#);
        // backslashes before the closing quote are doubled, or they would eat it
        assert_eq!(quote_arg(r"C:\My Tools\"), r#""C:\My Tools\\""#);
        assert_eq!(quote_arg(r#"a "b""#), r#""a \"b\"""#);
        assert_eq!(quote_arg(""), r#""""#);
    }

    #[test]
    fn a_stamp_is_import_or_apply_with_a_date_and_a_time() {
        assert!(is_stamp("apply-20261216-101500"));
        assert!(is_stamp("import-20261211-101500"));
        for bad in [
            "",
            "undo-20261216-101500",
            "apply-20261216-10150",
            "apply-20261216-1015000",
            "apply-2026121-6101500",
            "apply-20261216_101500",
            "apply-20261216-10150a",
            "apply-..",
            r"apply-20261216-101500\..",
            "apply-20261216-101500-2",
            "../apply-20261216-101500",
            "APPLY-20261216-101500",
        ] {
            assert!(!is_stamp(bad), "{bad}");
        }
    }

    #[test]
    fn elevated_refuses_unknown_ids_before_any_write() {
        let (env, dir) = fixture("unknown", STAMP);
        let rig = Rig::new(Table::default());
        // one good id and one that is no item: nothing at all is written
        for ids in [
            vec!["location", "no-such-item"],
            vec!["location", "--wat"],
            vec!["location", r"HKLM\SOFTWARE\x"],
            vec!["location", "LOCATION"],
            vec!["location", ""],
        ] {
            let o = run(&env, &req(STAMP, &ids), &rig, &rig, &FakeRunner::new(&[]));
            assert_eq!(o["outcome"], "refused", "{ids:?}: {o}");
            assert!(
                rig.log.borrow().is_empty(),
                "{ids:?}: {:?}",
                rig.log.borrow()
            );
            assert!(!dir.join(RESULT).exists(), "{ids:?}");
        }
        // none given
        let o = run(&env, &req(STAMP, &[]), &rig, &rig, &FakeRunner::new(&[]));
        assert_eq!(o["outcome"], "refused");
        assert!(rig.log.borrow().is_empty());
    }

    #[test]
    fn elevated_takes_machine_items_only() {
        let (env, dir) = fixture("scope", STAMP);
        let rig = Rig::new(Table::default());
        // a user item (and PlatformIO's child) is never written by an administrator
        for id in [
            "advertising-id",
            "env-dotnet-telemetry",
            "platformio-telemetry",
        ] {
            let o = run(
                &env,
                &req(STAMP, &["location", id]),
                &rig,
                &rig,
                &FakeRunner::new(&[]),
            );
            assert_eq!(o["outcome"], "refused", "{id}");
            assert!(o["error"].as_str().unwrap().contains("machine-wide"), "{o}");
        }
        assert!(rig.log.borrow().is_empty());
        assert!(!dir.join(RESULT).exists());
    }

    #[test]
    fn elevated_refuses_a_bad_stamp() {
        let (env, _) = fixture("stamp", STAMP);
        let rig = Rig::new(Table::default());
        for bad in [
            "apply-20261216-10150",
            "undo-20261216-101500",
            r"apply-20261216-101500\..\..",
            "..",
            "",
        ] {
            let o = run(
                &env,
                &req(bad, &["location"]),
                &rig,
                &rig,
                &FakeRunner::new(&[]),
            );
            assert_eq!(o["outcome"], "refused", "{bad}");
        }
        // none given at all
        let none = Request {
            root: None,
            backup: None,
            ids: vec!["location".into()],
        };
        assert_eq!(
            run(&env, &none, &rig, &rig, &FakeRunner::new(&[]))["outcome"],
            "refused"
        );
        // a well-formed one whose folder is not there
        let o = run(
            &env,
            &req("apply-20200101-000000", &["location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "refused");
        assert!(rig.log.borrow().is_empty());
    }

    /// A junction `link` to `target`, made with `mklink /J` (no privilege
    /// needed); false where it could not be made.
    fn junction(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn elevated_refuses_reparse_points_on_the_backup_path() {
        let rig = Rig::new(Table::default());
        // the stamp's own folder is a junction to somewhere else
        let d = scratch("elevate", "reparse-stamp");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(env.backups_dir()).unwrap();
        assert!(junction(&env.backups_dir().join(STAMP), &elsewhere));
        let o = run(
            &env,
            &req(STAMP, &["location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"].as_str().unwrap().contains("link or junction"),
            "{o}"
        );
        assert!(!elsewhere.join(RESULT).exists());

        // a folder above it: data/backups is the junction
        let d = scratch("elevate", "reparse-backups");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(elsewhere.join(STAMP)).unwrap();
        fs::create_dir_all(env.data()).unwrap();
        assert!(junction(&env.backups_dir(), &elsewhere));
        let o = run(
            &env,
            &req(STAMP, &["location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(!elsewhere.join(STAMP).join(RESULT).exists());

        // and data itself
        let d = scratch("elevate", "reparse-data");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(elsewhere.join("backups").join(STAMP)).unwrap();
        fs::create_dir_all(&env.root).unwrap();
        assert!(junction(&env.data(), &elsewhere));
        let o = run(
            &env,
            &req(STAMP, &["location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(!elsewhere.join("backups").join(STAMP).join(RESULT).exists());
        assert!(rig.log.borrow().is_empty());
    }

    #[test]
    fn elevated_writes_the_machine_items_and_answers_in_its_result_file() {
        let (env, dir) = fixture("writes", STAMP);
        let rig = Rig::new(Table::default());
        let o = run(
            &env,
            &req(STAMP, &["telemetry-services", "location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "applied", "{o}");
        let doc: Value = serde_json::from_slice(&fs::read(dir.join(RESULT)).unwrap()).unwrap();
        // in the catalog's order, whatever order they were asked in
        let ids: Vec<_> = doc["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["location", "telemetry-services"]);
        assert_eq!(doc["items"][0]["ok"], true);
        assert!(
            doc["items"][0]["before"][0]["key"]
                .as_str()
                .unwrap()
                .starts_with("HKLM\\")
        );
        assert!(!rig.log.borrow().is_empty());
    }

    #[test]
    fn elevated_result_file_is_created_new() {
        let (env, dir) = fixture("created-new", STAMP);
        let rig = Rig::new(Table::default());
        // a file already there (planted, or an earlier run's) is never written
        // over, and the machine is left alone
        fs::write(dir.join(RESULT), "planted").unwrap();
        let o = run(
            &env,
            &req(STAMP, &["location"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "refused", "{o}");
        assert_eq!(fs::read_to_string(dir.join(RESULT)).unwrap(), "planted");
        assert!(rig.log.borrow().is_empty());
        // and it is held with no sharing while the child writes it
        fs::remove_file(dir.join(RESULT)).unwrap();
        let held = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(dir.join(RESULT))
            .unwrap();
        assert!(fs::read(dir.join(RESULT)).is_err());
        drop(held);
    }

    #[test]
    fn a_failed_item_is_partly_and_the_result_says_why() {
        let (env, dir) = fixture("partly", STAMP);
        let rig = Rig::new(Table::default());
        rig.t.borrow_mut().services.insert(
            "WerSvc".into(),
            privacy::Svc::Is {
                disabled: false,
                stopped: false,
            },
        );
        rig.deny.borrow_mut().push("WerSvc".into());
        let o = run(
            &env,
            &req(STAMP, &["error-reporting"]),
            &rig,
            &rig,
            &FakeRunner::new(&[]),
        );
        assert_eq!(o["outcome"], "partly", "{o}");
        assert_eq!(o["failed"][0]["id"], "error-reporting");
        let doc: Value = serde_json::from_slice(&fs::read(dir.join(RESULT)).unwrap()).unwrap();
        assert_eq!(doc["items"][0]["ok"], false);
        assert!(doc["items"][0]["why"].as_str().unwrap().contains("WerSvc"));
    }

    #[test]
    fn the_result_is_read_for_the_ids_asked_and_no_others() {
        let d = scratch("elevate", "read");
        fs::write(
            d.join(RESULT),
            r#"{"items":[
                {"id":"location","ok":true,"why":null,"before":[{"key":"HKLM\\x","name":"Value","before":null}]},
                {"id":"not-asked","ok":true,"why":null,"before":[]}
            ]}"#,
        )
        .unwrap();
        let said = read_result(&d, &["location", "telemetry-services"]).unwrap();
        assert_eq!(said.len(), 2);
        assert!(said[0].1 && said[0].3.len() == 1);
        assert!(!said[1].1);
        assert!(said[1].2.as_deref().unwrap().contains("did not answer"));
        assert!(read_result(&d.join("nowhere"), &["location"]).is_err());
        fs::write(d.join(RESULT), "not json").unwrap();
        assert!(read_result(&d, &["location"]).is_err());
    }
}
