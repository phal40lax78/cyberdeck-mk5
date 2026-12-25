// The Mac twin of device/ble.rs, which is WinRT. There is no Bluetooth
// carrier on a Mac yet: [radio] says there is none, so the link says what it
// says on a PC without one and goes on over WiFi. [find] and [connect] refuse,
// and a [Conn] cannot be made.
// Deferred: DEFERRED.md "The Slint overlay on a Mac"

use std::io;
use std::time::Duration;

pub use super::btaddr::{parse, text_of};

use super::Stop;

/// Whether this Mac has a Bluetooth radio the link can use.
pub fn radio() -> bool {
    false
}

/// A device heard: never one here, as [find] refuses.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub struct Found {
    pub addr: u64,
}

pub fn find(
    _name: &str,
    _known: Option<u64>,
    _skip: impl Fn(u64) -> bool,
    _limit: Duration,
    _stop: &Stop,
) -> io::Result<Option<Found>> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn connect(_: Found) -> io::Result<Conn> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A connection: there is no value of it, so its calls have no body to run.
#[derive(Clone)]
pub enum Conn {}

impl Conn {
    pub fn send(&self, _: &[u8]) -> io::Result<()> {
        match *self {}
    }

    pub fn read(&self, _: &mut [u8]) -> io::Result<usize> {
        match *self {}
    }

    pub fn write_limit(&self, _: Duration) {
        match *self {}
    }

    pub fn shut(&self) {
        match *self {}
    }
}
