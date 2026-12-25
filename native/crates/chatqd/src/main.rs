//! chatqd as a program of its own: see lib.rs.

// no console is ever created or flashed (SPEC 4.1). Not the test exe: with
// no console of its own, each child a test starts got a new one, and Windows
// handed every one of them to Windows Terminal as a tab.
#![cfg_attr(not(test), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    chatqd::main()
}
