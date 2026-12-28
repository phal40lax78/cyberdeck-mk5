//! chatq-send: Send-ChatqAlert ported to Rust, with the held summary and the
//! usage soon and reset alerts around it (native/SPEC.md). The crate
//! takes its HTTP through a trait and its caller's PowerShell as data: the
//! watcher, the permit hook and the outbox's sender ([outbox]) are chatqd's,
//! and the overlay's host reaches them by starting that sender. Nothing here
//! may depend on chatqd.
//!
//! Each item's doc comment names the PowerShell function it ports.

// the WinRT toast opts in to what it needs
#![deny(unsafe_code)]

pub mod alert;
pub mod alertlog;
pub mod answer;
pub mod command;
pub mod down;
pub mod env;
pub mod footer;
pub mod gate;
pub mod held;
pub mod join;
pub mod look;
pub mod ntfy;
pub mod outbox;
pub mod pairing;
pub mod push;
pub mod reply;
pub mod seal;
pub mod toast;
pub mod transport;
pub mod usage;

#[cfg(test)]
mod testing;

pub use alert::{Alert, Caller, CallerKind, Carry, Outcome, Sender};
pub use env::{Env, SystemEnv};
pub use transport::{Method, Reply, Request, Transport};
