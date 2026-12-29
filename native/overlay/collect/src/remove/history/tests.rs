use super::*;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("tmp")
        .join(format!("history-{name}"));
    let _ = fs::remove_dir_all(&d);
    d
}

const ID: &str = "aaaaaaaa-1111-2222-3333-444444444444";

fn file(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = scratch(name);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("h.jsonl");
    fs::write(&p, bytes).unwrap();
    p
}

fn run(p: &Path, lock: &Lock, shape: Shape) -> Result<usize, String> {
    drop_entries(p, lock, shape, "sessionId", ID, |_| {}).map(|(g, _)| g.len())
}

fn only(p: &Path) -> Vec<String> {
    fs::read_dir(p.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn every_other_line_stays_byte_for_byte() {
    let mine = format!("{{\"sessionId\":\"{ID}\",\"display\":\"gone\"}}");
    let upper = format!("{{\"sessionId\":\"{}\"}}", ID.to_uppercase());
    // a BOM, CRLF and LF, a line that is no JSON, invalid UTF-8, the id in a
    // text, an unknown field, no final newline
    let mut before = b"\xEF\xBB\xBF".to_vec();
    before.extend(format!("{mine}\r\n").bytes());
    let keep: &[&[u8]] = &[
        b"{\"sessionId\":\"other\",  \"x\":1.50}\r\n",
        b"not json\n",
        b"{\"sessionId\":\"\xff\"}\n",
    ];
    for k in keep {
        before.extend_from_slice(k);
    }
    before.extend(format!("{upper}\n").bytes());
    let text = format!("{{\"display\":\"{ID}\"}}");
    before.extend(text.bytes());
    let p = file("lines", &before);
    assert_eq!(run(&p, &Lock::Folder, Shape::Lines), Ok(2));
    let mut want = b"\xEF\xBB\xBF".to_vec();
    for k in keep {
        want.extend_from_slice(k);
    }
    want.extend(text.bytes());
    assert_eq!(fs::read(&p).unwrap(), want);
    assert_eq!(only(&p), ["h.jsonl"], "no lock or copy left");
}

#[test]
fn an_array_keeps_its_other_elements_as_written() {
    let mine = format!("{{\"sessionId\":\"{ID}\"}}");
    let (a, b) = ("{\"sessionId\": \"a\"}", "{\"sessionId\":\"b\",\"n\":1}");
    for (name, before, after) in [
        (
            "first",
            format!("[\n  {mine},\n  {a}\n]\n"),
            format!("[\n  {a}\n]\n"),
        ),
        ("middle", format!("[{a},{mine},{b}]"), format!("[{a},{b}]")),
        ("last", format!("[{a},\r\n {mine}]"), format!("[{a}]")),
        ("alone", format!("[{mine}]"), "[]".to_string()),
    ] {
        let p = file(name, before.as_bytes());
        assert_eq!(run(&p, &Lock::None, Shape::Array(None)), Ok(1), "{name}");
        assert_eq!(fs::read_to_string(&p).unwrap(), after, "{name}");
    }
    let p = file(
        "member",
        format!("{{\"version\":1,\"entries\":[{mine},{a}],\"z\":2}}").as_bytes(),
    );
    assert_eq!(run(&p, &Lock::None, Shape::Array(Some("entries"))), Ok(1));
    assert_eq!(
        fs::read_to_string(&p).unwrap(),
        format!("{{\"version\":1,\"entries\":[{a}],\"z\":2}}")
    );
    let p = file("torn", format!("[{mine},").as_bytes());
    assert!(run(&p, &Lock::None, Shape::Array(None)).is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), format!("[{mine},"));
}

#[test]
fn a_held_lock_leaves_the_file() {
    let mine = format!("{{\"sessionId\":\"{ID}\"}}\n");
    let p = file("folder-held", mine.as_bytes());
    let lock = p.with_file_name("h.jsonl.lock");
    fs::create_dir(&lock).unwrap();
    assert!(run(&p, &Lock::Folder, Shape::Lines).is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), mine);
    assert!(lock.is_dir(), "another's lock stays");

    let p = file("itself-held", mine.as_bytes());
    let other = File::options().read(true).write(true).open(&p).unwrap();
    other.lock().unwrap();
    assert!(run(&p, &Lock::Itself, Shape::Lines).is_err());
    other.unlock().unwrap();
    drop(other);
    assert_eq!(run(&p, &Lock::Itself, Shape::Lines), Ok(1));
    assert_eq!(fs::read_to_string(&p).unwrap(), "");
}

#[test]
fn a_writer_that_ignores_the_lock_is_read_again() {
    let mine = format!("{{\"sessionId\":\"{ID}\"}}\n");
    let p = file("changed", mine.as_bytes());
    let mut left = 1;
    let got = drop_entries(&p, &Lock::None, Shape::Lines, "sessionId", ID, |s| {
        if s == "history-written" && left > 0 {
            left -= 1;
            let mut f = File::options().append(true).open(&p).unwrap();
            f.write_all(b"{\"sessionId\":\"new\"}\n").unwrap();
        }
    });
    assert_eq!(got.map(|(g, _)| g.len()), Ok(1));
    assert_eq!(fs::read_to_string(&p).unwrap(), "{\"sessionId\":\"new\"}\n");
    assert_eq!(only(&p), ["h.jsonl"]);

    // and where it never stops, the file is left
    fs::write(&p, &mine).unwrap();
    let got = drop_entries(&p, &Lock::None, Shape::Lines, "sessionId", ID, |_| {
        let mut f = File::options().append(true).open(&p).unwrap();
        f.write_all(b"x\n").unwrap();
    });
    assert!(got.is_err());
    assert!(fs::read_to_string(&p).unwrap().starts_with(&mine));
    assert_eq!(only(&p), ["h.jsonl"]);
}

#[test]
fn no_file_and_no_line_write_nothing() {
    let p = file("none", b"{\"sessionId\":\"a\"}\n");
    assert_eq!(run(&p, &Lock::Folder, Shape::Lines), Ok(0));
    assert_eq!(
        run(&p.with_file_name("gone"), &Lock::Folder, Shape::Lines),
        Ok(0)
    );
    assert_eq!(only(&p), ["h.jsonl"]);
}
