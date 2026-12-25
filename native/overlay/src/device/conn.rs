// One connection to the device, over either carrier (docs/desk-device-spec.md
// 6.1): the bytes of the same frames, so the handshake and the session know
// only this. A read gives up every [super::tcp::TICK]; a write takes one whole
// frame, which Bluetooth cuts into packets.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::Duration;

use super::ble;

pub enum Conn {
    Tcp(TcpStream),
    Ble(ble::Conn),
}

impl Conn {
    // off Windows a [ble::Conn] has no value
    #[cfg_attr(not(windows), allow(unreachable_code))]
    pub fn try_clone(&self) -> io::Result<Conn> {
        Ok(match self {
            Conn::Tcp(s) => Conn::Tcp(s.try_clone()?),
            Conn::Ble(s) => Conn::Ble(s.clone()),
        })
    }

    pub fn is_ble(&self) -> bool {
        matches!(self, Conn::Ble(_))
    }

    /// How long a write waits from now on.
    pub fn write_limit(&self, limit: Duration) {
        match self {
            Conn::Tcp(s) => {
                let _ = s.set_write_timeout(Some(limit));
            }
            Conn::Ble(s) => s.write_limit(limit),
        }
    }

    /// Over, for every clone: a read then ends.
    pub fn shut(&self) {
        match self {
            Conn::Tcp(s) => {
                let _ = s.shutdown(Shutdown::Both);
            }
            Conn::Ble(s) => s.shut(),
        }
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Tcp(s) => s.read(buf),
            Conn::Ble(s) => s.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Tcp(s) => s.write(buf),
            Conn::Ble(s) => s.send(buf).map(|()| buf.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
