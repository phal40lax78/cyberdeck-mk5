// Maintenance: carry, check and tune Claude's and VS Code's setup
// (docs/maintenance-spec.md, FUTURE_WORK.md "A Maintenance menu"). Modules of
// the overlay itself, so the code ships in the chatq-overlay.exe both VSIX
// flavours already carry and its version is the overlay's (spec 4.1).
//
// What is here: the sink the operations report through (out.rs), what they
// read of the machine (env.rs), the child processes they start (run.rs), the
// verbs for programs (cli.rs), the setup zip's writer and reader (zip.rs),
// Export and Import (setup/), the chat history backup (backup/), the token
// saver's hook (hook/), and the pages of its window (pages.rs, work.rs,
// dialogs.rs), which the Settings window hosts (settings/, which `main`
// starts for `--settings` and the panel's menu and the console's header chip
// start through settings/launch.rs). The rest of Maintenance comes with its
// own sub-steps.

pub mod backup;
pub mod cli;
pub mod dialogs;
pub mod env;
pub mod hook;
pub mod out;
pub mod pages;
pub mod root;
pub mod run;
pub mod setup;
pub mod work;
pub mod zip;

#[cfg(test)]
pub use crate::scratch::scratch;
