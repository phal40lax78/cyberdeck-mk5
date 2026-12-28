//! Reading a transcript, under the names the collector's other modules and
//! tests call its readers by: each is chatq-core's
//! ([chatq_core::tailscan], [chatq_core::transcript],
//! [chatq_core::autoscan::read], [chatq_core::live::tail]), re-exported or
//! called with an [Env].
//! Indices are byte offsets into a block's decoded text; they order as
//! PowerShell's UTF-16 ones do. Vector: native/vectors/overlay-text.json.

use crate::types::{Env, TailRecords};
use chatq_core::time::{Flavour, Zone};
use std::io;
use std::path::Path;

// ---------------------------------------------------------------- .NET text

pub(crate) use chatq_core::autoscan::read::{like_starts, wide_bom_text};
pub(crate) use chatq_core::transcript::{
    Rec, invariant_date, like_has, member, net_trim, squash, step, utc, zoned_dates,
};

// moved to chatq-core ([chatq_core::live::tail]), which chatqd reads with too
pub(crate) use chatq_core::live::tail::{get_string, open_read};

// ---------------------------------------------------------------- readers

/// Test-ChatNoise: machinery rather than something typed.
pub fn is_noise(text: &str) -> bool {
    is_noise_in(text, Flavour::Desktop)
}

// Test-ChatNoise under the PowerShell `fl`, and Read-ClaudePrompt with pwsh 7's
// dates made in a `zone`
pub use chatq_core::autoscan::read::{is_noise_in, read_claude_prompt_in};

/// Read-ClaudePrompt: what the user typed on a `user` line, or None.
pub fn read_claude_prompt(line: &str, fl: Flavour) -> Option<String> {
    read_claude_prompt_in(line, fl, Zone::Local)
}

// moved to chatq-core ([chatq_core::tailscan]), which chatqd reads with too
pub use chatq_core::tailscan::{
    last_mode, last_stamp, prompt_after, read_slash_command, read_slash_command_in, record_back,
    typed_at,
};

/// [chatq_core::tailscan::line_stamp]; `_env` stays for the signature: no
/// edition finds lines its own way.
/// Deferred: DEFERRED.md "The transcript readers' copies kept apart"
pub fn line_stamp(text: &str, at: usize, _env: &Env) -> Option<i64> {
    chatq_core::tailscan::line_stamp(text, at)
}

/// [chatq_core::tailscan::find_tail_records] in `env`.
pub fn find_tail_records(
    path: &Path,
    from: u64,
    budget: u64,
    want_mode: bool,
    env: &Env,
) -> io::Result<TailRecords> {
    chatq_core::tailscan::find_tail_records(path, from, budget, want_mode, env.fl, env.zone)
}

pub use chatq_core::live::tail::{Chunk, read_chunk, read_chunk_in};

/// Get-ChatJsonLines: the first `max` whole lines holding `marker`, under
/// 200000 UTF-16 units and none of the skip words.
pub fn json_lines(text: &str, marker: &str, max: usize) -> Vec<String> {
    json_lines_in(text, marker, max, Flavour::Desktop)
}

// [json_lines] under the PowerShell `fl`, and Get-ChatJsonLines `-FromEnd`
pub use chatq_core::autoscan::read::{json_lines_back_in, json_lines_in};

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::transcript::{lf_back, lf_fwd};

    #[test]
    fn crlf_line_ends_are_found() {
        let t = "x\r\ny\nz";
        assert_eq!(lf_fwd(t, 0), Some(2));
        assert_eq!(lf_fwd(t, 3), Some(4));
        assert_eq!(lf_back(t, 3), Some(2));
        assert_eq!(lf_back(t, 1), None);
    }

    #[test]
    fn wide_bom_text_reads_a_mark_as_streamreader_does() {
        let text = "a\u{AC00}\u{1F600}\n";
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        let u32le: Vec<u8> = [0xFF, 0xFE, 0, 0]
            .into_iter()
            .chain(text.chars().flat_map(|c| u32::from(c).to_le_bytes()))
            .collect();
        for fl in [Flavour::Desktop, Flavour::Core] {
            assert_eq!(wide_bom_text(&le, fl).as_deref(), Some(text));
            assert_eq!(wide_bom_text(&be, fl).as_deref(), Some(text));
            assert_eq!(wide_bom_text(&u32le, fl).as_deref(), Some(text));
            // a mark alone is an empty text; no mark, or a UTF-8 one, is the
            // caller's own read
            assert_eq!(wide_bom_text(&[0xFF, 0xFE], fl).as_deref(), Some(""));
            assert_eq!(wide_bom_text(b"\xEF\xBB\xBFab", fl), None);
            assert_eq!(wide_bom_text(b"ab", fl), None);
            assert_eq!(wide_bom_text(b"", fl), None);
        }
    }
}
