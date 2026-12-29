// The firmware this version ships (docs/desk-device-spec.md 10.6): beside the
// exe's own folder, `bin/<version>/esp32s3-175c/` holds `chatq-device.bin` and
// `chatq-device.json`, which device/tools/image.py makes, and the same two of
// the Panel firmware, `chatq-device-panel.*`. An update is the
// `file` named `firmware` (transfer.rs), and the device asks before it takes it.

use std::path::{Path, PathBuf};

use chatq_core::fsx::sha256_hex;
use serde_json::Value;

use super::ops::PROTO;

const BOARD: &str = "esp32s3-175c";

/// Which of the two firmwares: what the device shows with no question open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ui {
    #[default]
    Character,
    Panel,
}

impl Ui {
    pub const ALL: [Ui; 2] = [Ui::Character, Ui::Panel];

    /// As `stat`, the facts and an `update` say it.
    pub fn word(self) -> &'static str {
        match self {
            Ui::Character => "character",
            Ui::Panel => "panel",
        }
    }

    /// As the user reads it.
    pub fn name(self) -> &'static str {
        match self {
            Ui::Character => "Character",
            Ui::Panel => "Panel",
        }
    }

    pub fn of(word: &str) -> Option<Ui> {
        Ui::ALL.into_iter().find(|u| u.word() == word)
    }

    fn file(self, dir: &Path, ext: &str) -> PathBuf {
        dir.join(match self {
            Ui::Character => format!("chatq-device.{ext}"),
            Ui::Panel => format!("chatq-device-panel.{ext}"),
        })
    }
}

pub struct Image {
    pub fw: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

/// Where the image of this exe's version is, whether or not it is there.
pub fn folder() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let version = exe.parent().and_then(Path::parent);
    version.unwrap_or(Path::new("")).join(BOARD)
}

fn parts(fw: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let mut n = 0;
    for part in fw.split('.') {
        *out.get_mut(n)? = part.parse().ok()?;
        n += 1;
    }
    (n == 3).then_some(out)
}

/// Whether version `a` is newer than `b`, a firmware's or an offered skin
/// pack's (crate::packget); false when either is no `1.2.3`.
pub fn newer(a: &str, b: &str) -> bool {
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a > b)
}

fn facts(dir: &Path, ui: Ui) -> Option<(String, Value)> {
    let v: Value = serde_json::from_slice(&std::fs::read(ui.file(dir, "json")).ok()?).ok()?;
    let fw = v["fw"].as_str().filter(|f| parts(f).is_some())?.to_string();
    (v["proto"].as_i64() == Some(PROTO)).then_some((fw, v))
}

/// The versions of the two in `dir`, as [Ui::ALL] has them; "" for none.
pub fn all_shipped(dir: &Path) -> [String; 2] {
    Ui::ALL.map(|ui| shipped(dir, ui).unwrap_or_default())
}

/// The version of the `ui` firmware in `dir`; None where there is none.
pub fn shipped(dir: &Path, ui: Ui) -> Option<String> {
    let (fw, _) = facts(dir, ui)?;
    ui.file(dir, "bin").is_file().then_some(fw)
}

/// The `ui` image in `dir`, whole and as its facts say.
pub fn load(dir: &Path, ui: Ui) -> Result<Image, String> {
    let bad = || "The firmware file of this version is damaged.".to_string();
    let (fw, v) = facts(dir, ui).ok_or_else(bad)?;
    let bytes = std::fs::read(ui.file(dir, "bin")).map_err(|_| bad())?;
    let sha256 = sha256_hex(&bytes);
    if v["size"].as_u64() != Some(bytes.len() as u64) || v["sha256"] != sha256.as_str() {
        return Err(bad());
    }
    Ok(Image { fw, sha256, bytes })
}

/// An image folder for the tests: `size` bytes said to be firmware `fw`.
#[cfg(test)]
pub fn put(dir: &Path, ui: Ui, fw: &str, size: usize) {
    let bytes = vec![0xE9u8; size];
    std::fs::create_dir_all(dir).expect("the image's folder");
    std::fs::write(ui.file(dir, "bin"), &bytes).expect("the image");
    let facts = serde_json::json!({
        "fw": fw, "ui": ui.word(), "proto": PROTO, "size": size, "sha256": sha256_hex(&bytes),
    });
    std::fs::write(ui.file(dir, "json"), facts.to_string()).expect("its facts");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    #[test]
    fn versions_are_compared_by_number() {
        assert!(newer("0.10.0", "0.9.9") && newer("1.0.0", "0.99.0"));
        for (a, b) in [
            ("0.2.0", "0.2.0"),
            ("0.1.0", "0.2.0"),
            ("0.2", "0.1.0"),
            ("0.2.0.1", "0.1.0"),
            ("0.2.0", ""),
            ("x", "0.1.0"),
        ] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn an_image_is_taken_only_whole_and_of_this_protocol() {
        let dir = testkit::data_dir("update").join("fw");
        let ui = Ui::Character;
        assert_eq!(shipped(&dir, ui), None);
        put(&dir, ui, "0.2.0", 500);
        assert_eq!(shipped(&dir, ui).as_deref(), Some("0.2.0"));
        let image = load(&dir, ui).expect("an image");
        assert_eq!((image.fw.as_str(), image.bytes.len()), ("0.2.0", 500));
        // the other firmware is files of its own
        assert_eq!(shipped(&dir, Ui::Panel), None);
        put(&dir, Ui::Panel, "0.2.0", 600);
        assert_eq!(load(&dir, Ui::Panel).expect("the other").bytes.len(), 600);
        assert_eq!(load(&dir, ui).expect("the first").bytes.len(), 500);
        std::fs::write(ui.file(&dir, "bin"), [0xE9; 499]).unwrap();
        assert!(load(&dir, ui).is_err());
        let other = serde_json::json!({"fw": "0.3.0", "proto": PROTO + 1});
        std::fs::write(ui.file(&dir, "json"), other.to_string()).unwrap();
        assert_eq!(shipped(&dir, ui), None);
    }
}
