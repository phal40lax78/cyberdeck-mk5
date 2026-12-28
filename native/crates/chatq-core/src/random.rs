//! Random names: the letters [New-ChatqRandomName](src/phone.ps1) picks, and
//! a byte source for the names of files.

use std::hash::{BuildHasher, RandomState};
use std::time::{SystemTime, UNIX_EPOCH};

const ABC: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// [New-ChatqRandomName](src/phone.ps1) over the bytes it was given: one
/// letter of `[a-z2-7]` per byte.
pub fn random_name(random: &[u8]) -> String {
    random
        .iter()
        .map(|b| ABC[usize::from(b % 32)] as char)
        .collect()
}

/// `len` letters for a file's name, which only has to differ from the other
/// names: std's hasher keys are the OS's. Not for a key or a topic, which
/// must not be guessed: those take real random bytes.
pub fn file_name(len: usize) -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let state = RandomState::new();
    let bytes: Vec<u8> = (0..len).map(|i| state.hash_one((t, i)) as u8).collect();
    random_name(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_is_its_length_of_the_letters_and_not_the_last() {
        let (a, b) = (file_name(16), file_name(16));
        assert!(a.len() == 16 && a.bytes().all(|c| ABC.contains(&c)), "{a}");
        assert_ne!(a, b);
    }
}
