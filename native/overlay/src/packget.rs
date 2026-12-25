// The skin packs a user can download (docs/skin-pack.md, "The packs to
// download"): what the Skin page offers, new or as an update, and the fetch
// behind `--skin-get` (packcli.rs), which runs in the pack child, never in
// the window. The .zip is a file of the public repo, so its name has the
// version in it and stays there: an exe in use knows the size and the
// SHA-256 of that one file and takes no other bytes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chatq_overlay_collect::sys::http;

use crate::device::update;
use crate::skin;

/// How long the whole download may take.
const LIMIT: Duration = Duration::from_secs(120);

/// A pack offered for download.
#[derive(Debug, Clone, Copy)]
pub struct Offer {
    pub id: &'static str,
    pub name: &'static str,
    /// the pack's version, as its file's name and its skin.json have it
    pub version: &'static str,
    pub bytes: usize,
    pub sha256: &'static str,
    pub url: &'static str,
    /// its face for the page, the pack's own stills/tray.png
    pub face: &'static [u8],
}

/// Every pack offered, each a file of `skins/packs/` in the repo. Only a pack
/// anyone may copy can be one.
pub static OFFERS: [Offer; 1] = [
    // the crab, drawn by skins/tools/make_ferris.py
    Offer {
        id: "ferris",
        name: "Ferris",
        version: "1.1.0",
        bytes: 2_824_209,
        sha256: "b1f20c67f093a0549e8e31c597d416394e035a6b333b14b3fb5d25ce2a0f6f4a",
        url: "https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/skins/packs/ferris-1.1.0.zip",
        face: include_bytes!("../../../skins/packs/ferris.png"),
    },
];

/// The offer of the pack `id`.
pub fn offer(id: &str) -> Option<&'static Offer> {
    OFFERS.iter().find(|o| o.id == id)
}

/// Whether the installed pack `p` is one `o` may replace: of its id, and of
/// an older version or not loading at all.
pub fn older(o: &Offer, p: &skin::Pack) -> bool {
    p.id == o.id && (p.broken.is_some() || update::newer(o.version, &p.version))
}

/// The offer's size as the page and the status line say it.
pub fn size_words(o: &Offer) -> String {
    format!("{:.1} MB", o.bytes as f64 / 1e6)
}

/// A downloaded .zip in data/skins/, gone when it is dropped.
pub struct Fetched(PathBuf);

impl Fetched {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fetched {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `o` fetched and checked, as a file beside the packs. Err is why not, in
/// words for the user.
pub fn fetch(data: &Path, o: &Offer) -> Result<Fetched, String> {
    if !data.is_dir() {
        return Err(format!(
            "No data folder at {}. Set up Chat Manager first.",
            data.display()
        ));
    }
    let r = http::get_url(o.url, &[], LIMIT)
        .map_err(|why| format!("GitHub could not be reached ({why})."))?;
    if r.status != 200 {
        return Err(format!("GitHub answered {}.", r.status));
    }
    if r.body.len() != o.bytes || chatq_core::fsx::sha256_hex(&r.body) != o.sha256 {
        return Err("What came is not the file this version knows, so it was not used.".into());
    }
    let skins = data.join("skins");
    // one name a pack: what a fetch cut off left is written over by the next
    let zip = Fetched(skins.join(format!(".get-{}.zip", o.id)));
    std::fs::create_dir_all(&skins)
        .and_then(|()| std::fs::write(&zip.0, &r.body))
        .map_err(|e| format!("The file could not be saved: {e}."))?;
    Ok(zip)
}

#[cfg(test)]
pub mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// A url on a loopback server that answers one GET with `status` and
    /// `body`, then is gone.
    pub fn serve(status: &'static str, body: Vec<u8>) -> &'static str {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/p.zip", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut head = Vec::new();
            let mut b = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut b).unwrap();
                assert!(n > 0, "the request ended early");
                head.extend_from_slice(&b[..n]);
            }
            let say = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(say.as_bytes()).unwrap();
            s.write_all(&body).unwrap();
        });
        Box::leak(url.into_boxed_str())
    }

    /// An offer's file in the repo, the one the url serves once it is published.
    pub fn kept(o: &Offer) -> Vec<u8> {
        let file = o.url.rsplit('/').next().unwrap();
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skins/packs");
        std::fs::read(at.join(file)).unwrap()
    }

    /// The size and the hash in the exe are the repo's file's. A new version is
    /// a new file name: an exe in use still asks for the old one.
    #[test]
    fn an_offer_is_the_file_in_the_repo() {
        for o in &OFFERS {
            let b = kept(o);
            assert_eq!(b.len(), o.bytes, "{}", o.id);
            assert_eq!(chatq_core::fsx::sha256_hex(&b), o.sha256, "{}", o.id);
            // the version is the one in the file's name and in its skin.json
            let file = format!("/{}-{}.zip", o.id, o.version);
            assert!(o.url.ends_with(&file), "{}", o.url);
            let data = std::env::current_exe()
                .unwrap()
                .with_file_name("data")
                .join("packget-version");
            let _ = std::fs::remove_dir_all(&data);
            std::fs::create_dir_all(&data).unwrap();
            let zip = data.join("offer.zip");
            std::fs::write(&zip, &b).unwrap();
            let taken = crate::packzip::import(&data, &zip, &mut |_| false, chrono::Utc::now());
            assert_eq!(taken.unwrap().version, o.version, "{}", o.id);
        }
        assert_eq!(size_words(&OFFERS[0]), "2.8 MB");
        assert!(offer("ferris").is_some() && offer("skippy").is_none());
    }

    #[test]
    fn other_bytes_and_a_refusal_leave_nothing_behind() {
        let data = std::env::current_exe()
            .unwrap()
            .with_file_name("data")
            .join("packget-test");
        let _ = std::fs::remove_dir_all(&data);
        let why = |url: &'static str| {
            let o = Offer { url, ..OFFERS[0] };
            fetch(&data, &o).err().expect("a refusal")
        };
        // no data folder: none is made, and nothing is asked for
        assert!(why("http://127.0.0.1:1/p.zip").starts_with("No data folder at "));
        assert!(!data.exists());
        std::fs::create_dir_all(&data).unwrap();
        let mut other = kept(&OFFERS[0]);
        other[1000] ^= 1;
        assert!(why(serve("200 OK", other)).starts_with("What came is not the file"));
        assert!(why(serve("200 OK", b"<html>".to_vec())).starts_with("What came is not"));
        assert_eq!(
            why(serve("404 Not Found", Vec::new())),
            "GitHub answered 404."
        );
        // a port nothing listens on
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/p.zip", gone.local_addr().unwrap());
        drop(gone);
        let said = why(Box::leak(url.into_boxed_str()));
        assert!(said.starts_with("GitHub could not be reached ("), "{said}");
        assert!(!data.join("skins").exists());
    }
}
