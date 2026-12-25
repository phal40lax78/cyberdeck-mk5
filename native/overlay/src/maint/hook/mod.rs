// The hooks Chat Manager's Claude Code plugin runs through this exe
// (docs/maintenance-spec.md 8): the token saver's PreToolUse hook (wait.rs,
// 8.1 and 8.2) and the saver's switch (saver.rs, 8.4).

pub mod saver;
pub mod wait;
