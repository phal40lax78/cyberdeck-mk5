//! chatq-send: Send-ChatqAlert ported to Rust, with the held summary and the
//! usage soon and reset alerts around it (native/SPEC.md). The crate
//! takes its HTTP through a trait and its caller's PowerShell as data, so
//! chatqd can call it now and the overlay later (A3). Nothing here may
//! depend on chatqd.
//!
//! Each item's doc comment names the PowerShell function it ports.

// the WinRT toast and idle modules opt in to what they need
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
pub mod idle;
pub mod join;
pub mod look;
pub mod ntfy;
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
