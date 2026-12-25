//! The head check of the chip's native open: whether Claude Code lists a
//! chat. PowerShell twins in [src/live-chats.ps1]: Read-ChatJsonStringAt,
//! Get-ChatEntrypointIn, Get-ChatUnlistedWhy, Read-ChatHeadTail. The one copy
//! is chatq-core's ([chatq_core::transcript]), which chatqd's post-run uses
//! too; these are its names here. Vector: native/vectors/overlay-unlisted.json
//! (`Deferred:` comments sit at the symbols, in chatq-core).

pub use chatq_core::transcript::{
    HeadTail, SPAN, Unlisted, entrypoint_in, head_tail, json_string_at, unlisted_why,
};
