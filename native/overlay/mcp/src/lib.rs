//! chatq's tools for Claude Desktop: five read-only MCP
//! tools over the files chatq already writes, served on stdio by the
//! `chatq-mcp` bin. The tools are plain functions of a data folder, so the
//! tests call them without the protocol; [protocol] is the one place a JSON-RPC
//! line is read and answered.
//!
//! Nothing here writes a file, starts a process or opens a socket. Files are
//! read as Windows PowerShell 5.1 writes them ([Flavour::Desktop]) and
//! wall-clock dates in the local zone, as the console does
//! ([console::index](native/overlay/src/console/index.rs)).

#![deny(unsafe_code)]

pub mod args;
pub mod board;
pub mod chats;
pub mod protocol;
pub mod queue;
pub mod root;
pub mod text;
pub mod tools;

/// The crate's version, which is the overlay's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
