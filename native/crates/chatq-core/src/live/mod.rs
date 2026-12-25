//! What the live-chat code shares, moved out of the overlay collector so
//! chatqd can use it: [types] (the registry entry, the process, the
//! case-blind maps), [procs] (the process table, whether a pid runs,
//! ending a process tree) and [registry] (the session registry, what makes
//! an entry alive) and [background] (the work a chat's transcript says it
//! has out), [index] (the chat index, and the casts and reads that go with
//! it), [tail] (the ends of a transcript) and [transcript] (finding a
//! chat's transcript and its project's files) and [idleended] (the note
//! that a window's idle process of a chat was ended) and [signals] (the
//! request a delete, an archive or a run leaves for the extension) and
//! [stop] (who holds a chat, and ending what is a window's and idle) and
//! [chatidle] (whether a project's chats are idle).

pub mod background;
pub mod chatidle;
pub mod idleended;
pub mod index;
pub mod procs;
pub mod registry;
pub mod signals;
pub mod stop;
pub mod tail;
pub mod transcript;
pub mod types;
