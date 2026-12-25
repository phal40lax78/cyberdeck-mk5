//! The CLIs chatqd starts, to the end ([run]), for their version
//! ([version]) and as a codex app-server it asks one question
//! ([appserver]); see SPEC 2.6. The lane's
//! probe is the first caller; runs are the next.

pub mod appserver;
pub mod run;
pub mod version;
