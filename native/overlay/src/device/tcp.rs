// The TCP carrier (docs/desk-device-spec.md 6.1), and the PC's half of the
// handshake (6.3) over either: `hello`, `welcome`, `proof`, `ready`.
//
// The PC speaks first and checks last. What the device sends is checked
// against what was actually sent and received (the proofs cover the exact
// bytes of `hello` and `welcome`), so a changed byte anywhere ends the
// handshake as `Proof`. A failed proof is answered with silence: nothing is
// written after it, and nothing is said of why.

use std::io::{self, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use chatq_core::wire::same_bytes;

use super::conn::Conn;
use super::frame::{End, From, Reader, clear};
use super::link::Timing;
use super::seal::{self, Opener, Sealer};

/// How long a write through Bluetooth waits to go.
pub const WRITE_LIMIT: Duration = Duration::from_secs(5);
/// How long the link waits for a device that takes nothing more (it has
/// stopped reading); the bye at the end is given less ([Timing::bye_wait]).
/// The silence rule's 15 s: a slow one may take nothing for over 5 s and go
/// on, as the test's fake on a Mac seems to have in the middle of a pack.
pub const STUCK_LIMIT: Duration = Duration::from_secs(15);
/// A read gives up this often, so the reader sees the stall rule, a stop and
/// a deadline: the stream's own timeout, not a limit on the device.
pub const TICK: Duration = Duration::from_millis(50);

/// A connection to `addr` within `limit`: no Nagle (frames are small and
/// whole), a write timeout, and the short read timeout the [Reader] counts its
/// stalls with.
pub fn dial(addr: SocketAddr, limit: Duration) -> io::Result<Conn> {
    let s = TcpStream::connect_timeout(&addr, limit)?;
    s.set_nodelay(true)?;
    s.set_write_timeout(Some(STUCK_LIMIT))?;
    s.set_read_timeout(Some(TICK))?;
    Ok(Conn::Tcp(s))
}

/// What a proven handshake leaves: the keys of each direction.
pub struct Keys {
    pub out: Sealer,
    pub inn: Opener,
}

fn io_end(e: io::Error) -> End {
    End::Io(e.to_string())
}

/// The PC's side with the link key `l`, all of it within `t.deadline` of now
/// (spec 6.3's 3 s from the connect; [Timing::deadline_to] gives a forwarded
/// one longer) and the stall rule inside each frame.
pub fn handshake(s: &mut Conn, l: &[u8; 32], t: &Timing) -> Result<Keys, End> {
    let peer = match s {
        Conn::Tcp(c) => c.peer_addr().ok(),
        _ => None,
    };
    let deadline = Instant::now() + t.deadline_to(peer);
    let h = seal::hello(&seal::nonce());
    s.write_all(&clear(h.as_bytes())).map_err(io_end)?;
    let mut reader = Reader::new(s.try_clone().map_err(io_end)?, t.stall);
    let welcome = reader.next(From::Device, false, Some(deadline))?;
    // the nonce is checked before the proof is waited for: a device that
    // sends rubbish ends here
    seal::read_welcome(&welcome.rest)?;
    let proof = reader.next(From::Device, false, Some(deadline))?;
    let theirs = seal::read_proof(&proof.rest, "proof")?;
    let d = seal::derive(l, h.as_bytes(), &welcome.rest);
    if !same_bytes(&theirs, &d.dev_proof) {
        // no word to the device: it learns nothing from this side
        return Err(End::Proof);
    }
    s.write_all(&clear(seal::ready(&d.pc_proof).as_bytes()))
        .map_err(io_end)?;
    Ok(Keys {
        out: Sealer::new(d.pc),
        inn: Opener::new(d.dev),
    })
}
