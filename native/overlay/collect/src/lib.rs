//! The overlay's collector, [Invoke-ChatOverlayCycle](src/overlay-data.ps1)'s
//! core in Rust: the host itself, `chatq-overlay --host` ([host], SPEC 3.10),
//! started by [Start-ChatOverlayProcess](src/overlay.ps1). Its cycle builds
//! the snapshot every 2 s; its steps, the work that needs PowerShell, run by
//! [ostep].
//!
//! One module per area of the pass, called by [cycle] in the PowerShell
//! order; [types] holds what more than one area uses. Every OS call is in
//! [sys], the only place `unsafe` is allowed.

#![deny(unsafe_code)]

pub mod paths;
pub mod sys;
pub mod types;

pub mod config;
pub mod context;

pub mod copilot_chat;
pub mod copilot_cli;

pub mod registry;

pub mod tail;
pub mod text;

pub mod background;
pub mod bgstore;

pub mod card;

pub mod remove;

pub mod queue;
pub mod usage;
pub mod usage_fetch;

pub mod reloads;
pub mod snooze;
pub mod stops;
pub mod tabs;
pub mod tasks;
pub mod unread;

pub mod leaks;
pub mod memory;
pub mod restart;
pub mod sysinfo;

pub mod notes;
pub mod outbox;
pub mod quiet;
pub mod rows;
pub mod words;

pub mod recent;

pub mod actions;
pub mod actions_feed;
pub mod ask;
pub mod autochat;
pub mod autochip;
pub mod autostate;
pub mod consolejob;
pub mod cutoff;
pub mod cycle;
pub mod daemons;
pub mod diff;
pub mod host;
pub mod index;
pub mod jobrow;
pub mod live_chats;
// Codex's and Antigravity's open chats
pub mod agy_live;
pub mod codex_live;
pub mod lookqueue;
pub mod lookstep;
pub mod marks;
pub mod ostep;
pub mod pager;
pub mod render;
pub mod requeue;
pub mod respawn;
pub mod restarts;
pub mod service;
pub mod shadow;
pub mod tokens;

pub mod alerts;
pub mod hostwork;
pub mod phone;
pub mod phonesteps;
pub mod watch;

pub mod chip;
pub mod code;
pub mod judge;
pub mod request;
pub mod resume;
pub mod unlisted;
