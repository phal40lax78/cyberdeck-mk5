//! Reading the ends of a transcript, moved out of the overlay collector so
//! chatqd can use it: [open_read] (Open-ChatRead), [get_string]
//! (`UTF8.GetString`) and [read_chunk] ([Read-ChatChunk](src/core.ps1)).

use crate::time::Flavour;
use crate::utf8::{Decoder, Encoding};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// `[System.Text.Encoding]::UTF8.GetString($bytes)`: no mark taken off, an
/// invalid sequence U+FFFD as that .NET puts it, an unfinished one at the
/// end one U+FFFD (GetString flushes, on 5.1 too).
pub fn get_string(bytes: &[u8], fl: Flavour) -> String {
    let mut d = Decoder::new(Encoding::Utf8, fl);
    let mut out = String::with_capacity(bytes.len() + 1);
    d.decode(bytes, &mut out);
    // a NUL ends whatever is unfinished, as the flush does, then goes
    d.decode(&[0], &mut out);
    out.pop();
    out
}

/// Open-ChatRead: read, sharing read, write and delete.
pub fn open_read(path: &Path) -> io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        o.share_mode(7);
    }
    o.open(path)
}

/// What [read_chunk] read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    /// `Head`: the first `size` bytes, or the whole file at `2 * size` or less
    pub head: String,
    /// `Tail`: the last `size` bytes, when split
    pub tail: String,
    /// `Split`
    pub split: bool,
}

/// Read-ChatChunk: None when it will not open.
pub fn read_chunk(path: &Path, size: u64) -> Option<Chunk> {
    read_chunk_in(path, size, Flavour::Desktop)
}

/// [read_chunk], decoding as the PowerShell `fl`'s GetString does.
pub fn read_chunk_in(path: &Path, size: u64, fl: Flavour) -> Option<Chunk> {
    let mut fs = open_read(path).ok()?;
    let len = fs.metadata().ok()?.len();
    // one Read each, as the PS does: a short one leaves zeros
    let mut one = |at: Option<u64>, n: usize| -> Vec<u8> {
        let mut b = vec![0u8; n];
        if let Some(a) = at {
            let _ = fs.seek(SeekFrom::Start(a));
        }
        let _ = fs.read(&mut b);
        b
    };
    if len <= 2 * size {
        let b = one(None, len as usize);
        return Some(Chunk {
            head: get_string(&b, fl),
            tail: String::new(),
            split: false,
        });
    }
    let hb = one(None, size as usize);
    let tb = one(Some(len - size), size as usize);
    Some(Chunk {
        head: get_string(&hb, fl),
        tail: get_string(&tb, fl),
        split: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_string_flushes_an_unfinished_character() {
        for fl in [Flavour::Desktop, Flavour::Core] {
            assert_eq!(get_string(b"a\xED\x95", fl), "a\u{FFFD}");
            assert_eq!(get_string(b"ab", fl), "ab");
        }
    }

    #[test]
    fn a_file_that_will_not_open_has_no_chunk() {
        assert_eq!(
            read_chunk(Path::new("no-such-file-for-read-chunk"), 8),
            None
        );
    }
}
