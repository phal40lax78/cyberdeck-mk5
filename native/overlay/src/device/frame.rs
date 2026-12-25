// The link frame (docs/desk-device-spec.md 6.2), one format on both
// carriers, little-endian: u32 length of what follows, a kind byte, and the
// rest. Pure: no crypto here (seal.rs), so the limits and the stall rule are
// held apart from it. native/vectors/device-link.json pins the limits (its
// `head` cases) and whole frames.
//
// Every limit is on the length field, so a frame is refused before its bytes
// are taken in: the 512 of a clear frame as soon as the 4 length bytes are
// there, the others as soon as the kind byte, the next one, is.

use std::io::{self, Read};
use std::time::{Duration, Instant};

pub const KIND_CLEAR: u8 = 0;
pub const KIND_JSON: u8 = 1;
pub const KIND_FILE: u8 = 2;

/// A sealed frame's length field beyond its ciphertext: the kind (1), the
/// counter (8), the iv (16) and the MAC (32).
pub const SEAL_OVER: u32 = 57;
/// Before `ready` a frame is a clear kind 0, at most 512 long.
pub const CLEAR_MAX: u32 = 512;

/// The most a body may be, by kind and direction (spec 6.2's table).
pub const BODY_PC_MAX: usize = 65_536;
pub const BODY_DEV_MAX: usize = 8_192;
pub const BODY_FILE_MAX: usize = 4_096;

/// The length field of a sealed frame that carries `body` bytes at most: the
/// body padded to the next 16 (PKCS7 always adds a byte, so a body of a
/// whole block gets a whole block more), plus [SEAL_OVER]. Worked out here
/// from the body limits; the tests hold the results to the spec's
/// 65,609, 8,265 and 4,169.
const fn sealed_max(body: usize) -> u32 {
    SEAL_OVER + (body / 16 + 1) as u32 * 16
}

pub const PC_JSON_MAX: u32 = sealed_max(BODY_PC_MAX);
pub const DEV_JSON_MAX: u32 = sealed_max(BODY_DEV_MAX);
pub const FILE_MAX: u32 = sealed_max(BODY_FILE_MAX);

/// Bytes that stop coming for this long inside a frame end the session, on
/// both carriers (spec 6.2, the stall rule).
pub const STALL: Duration = Duration::from_secs(2);

/// Who sent a frame: the limits and the kinds differ by direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    // the device-side reader of a PC frame is the fake device (tests) and,
    // in M4, nothing else on the PC
    #[cfg_attr(not(test), allow(dead_code))]
    Pc,
    Device,
}

/// Why a session (or a handshake) ends. The spec has the link end it with
/// no reply in every protocol case; the word is for the log and the vectors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// the other side closed the connection
    Closed,
    /// bytes stopped coming inside a frame (the stall rule)
    Stall,
    /// a length past its limit
    Limit,
    /// a kind not allowed here (kind 0 after `ready`, 1 or 2 before it,
    /// 2 from the device, 3 or more, or none at all)
    Kind,
    /// a sealed frame whose ciphertext is not a whole, non-zero number of
    /// 16-byte blocks
    Blocks,
    Mac,
    Counter,
    Padding,
    /// a body that is not UTF-8, one JSON object with a text `t`
    Json,
    /// a Bluetooth packet out of step (packets.rs)
    Packet,
    /// a nonce that does not decode to 16 bytes
    Nonce,
    /// a `hello` or `welcome` whose `v` is not 1
    V,
    /// a proof that does not match
    Proof,
    /// no `ready` 3 s after the connect
    Deadline,
    /// nothing came for 15 s
    Silence,
    /// no `stat` within 5 s of `ready`
    NoStat,
    /// a `stat` the PC cannot work with
    Version,
    /// the device said `bye`, with its reason
    Bye(String),
    Io(String),
    /// the host (or a test) stopped the link
    Stop,
    /// a `forget` request was taken: the pairing is going
    Forgotten,
    /// a `set` request changed the carrier, or WiFi proved itself beside
    /// Bluetooth: a new session (spec 6.1)
    Carrier,
}

impl End {
    /// The word the vectors and the log use.
    pub fn word(&self) -> &str {
        match self {
            End::Closed => "closed",
            End::Stall => "stall",
            End::Limit => "limit",
            End::Kind => "kind",
            End::Blocks => "blocks",
            End::Mac => "mac",
            End::Counter => "counter",
            End::Padding => "padding",
            End::Json => "json",
            End::Packet => "packet",
            End::Nonce => "nonce",
            End::V => "v",
            End::Proof => "proof",
            End::Deadline => "deadline",
            End::Silence => "silence",
            End::NoStat => "nostat",
            End::Version => "version",
            End::Bye(_) => "bye",
            End::Io(_) => "io",
            End::Stop => "stop",
            End::Forgotten => "forgotten",
            End::Carrier => "carrier",
        }
    }
}

/// The 512 of a clear frame, checked as soon as the length field is read:
/// before `ready` anything longer ends the session at once. A length of 0
/// holds not even a kind byte.
pub fn check_len(len: u32, ready: bool) -> Result<(), End> {
    if len == 0 {
        return Err(End::Kind);
    }
    if !ready && len > CLEAR_MAX {
        return Err(End::Limit);
    }
    Ok(())
}

/// Everything the length field and the kind byte tell, before the rest is
/// taken in: the kind is allowed here, the length is within its limit, and a
/// sealed frame's ciphertext is whole, non-zero blocks.
pub fn check_kind(len: u32, kind: u8, from: From, ready: bool) -> Result<(), End> {
    check_len(len, ready)?;
    let max = match (kind, from, ready) {
        // the handshake, and only before `ready`
        (KIND_CLEAR, _, false) => return Ok(()),
        (KIND_JSON, From::Pc, true) => PC_JSON_MAX,
        (KIND_JSON, From::Device, true) => DEV_JSON_MAX,
        // files go from the PC to the device only
        (KIND_FILE, From::Pc, true) => FILE_MAX,
        _ => return Err(End::Kind),
    };
    if len > max {
        return Err(End::Limit);
    }
    // a sealed frame holds at least one block, and only whole ones
    let ct = len.saturating_sub(SEAL_OVER);
    if ct == 0 || !ct.is_multiple_of(16) {
        return Err(End::Blocks);
    }
    Ok(())
}

/// A kind 0 frame holding `body`: `u32le(1 + n) || 0 || body`.
pub fn clear(body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(1 + body.len()).expect("a handshake body is a few hundred bytes");
    let mut out = Vec::with_capacity(4 + 1 + body.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.push(KIND_CLEAR);
    out.extend_from_slice(body);
    out
}

/// A frame as taken in: its kind and everything after the kind byte (for a
/// sealed one: counter, iv, ciphertext, MAC).
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub rest: Vec<u8>,
}

/// Takes frames in from a stream. The stream's read timeout is the caller's
/// (a few tens of milliseconds): a `TimedOut` or `WouldBlock` read is "no
/// byte yet", and this counts how long that has gone on, since a read with no
/// timeout of its own could never see the stall rule.
pub struct Reader<R: Read> {
    inner: R,
    stall: Duration,
}

impl<R: Read> Reader<R> {
    pub fn new(inner: R, stall: Duration) -> Self {
        Reader { inner, stall }
    }

    /// The next frame, or why the session ends. Before a frame's first byte
    /// it waits for good, except that a passed `deadline` (the handshake's
    /// 3 s from the connect) gives `Deadline`; from the first byte on, no
    /// byte for `stall` gives `Stall`, and the deadline still holds.
    pub fn next(
        &mut self,
        from: From,
        ready: bool,
        deadline: Option<Instant>,
    ) -> Result<Frame, End> {
        let mut head = [0u8; 4];
        self.fill(&mut head, true, deadline)?;
        let len = u32::from_le_bytes(head);
        check_len(len, ready)?;
        let mut kind = [0u8; 1];
        self.fill(&mut kind, false, deadline)?;
        check_kind(len, kind[0], from, ready)?;
        // the limits above bound this: at most 65,608 bytes
        let mut rest = vec![0u8; len as usize - 1];
        self.fill(&mut rest, false, deadline)?;
        Ok(Frame {
            kind: kind[0],
            rest,
        })
    }

    /// `buf` full, or the end. `first`: the wait for its first byte has no
    /// stall limit (a quiet link is not a stalled frame).
    fn fill(&mut self, buf: &mut [u8], first: bool, deadline: Option<Instant>) -> Result<(), End> {
        let mut got = 0;
        let mut last = Instant::now();
        while got < buf.len() {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return Err(End::Deadline);
            }
            match self.inner.read(&mut buf[got..]) {
                Ok(0) => return Err(End::Closed),
                Ok(n) => {
                    got += n;
                    last = Instant::now();
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    let waiting_for_a_frame = first && got == 0;
                    if !waiting_for_a_frame && last.elapsed() >= self.stall {
                        return Err(End::Stall);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(End::Io(e.to_string())),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn the_limits_are_the_specs() {
        // spec 6.2: 65,609 = 57 + 65,552, 8,265 = 57 + 8,208, 4,169 = 57 + 4,112
        assert_eq!(PC_JSON_MAX, 65_609);
        assert_eq!(DEV_JSON_MAX, 8_265);
        assert_eq!(FILE_MAX, 4_169);
        assert_eq!((SEAL_OVER, CLEAR_MAX), (57, 512));
        assert_eq!((KIND_CLEAR, KIND_JSON, KIND_FILE), (0, 1, 2));
    }

    #[test]
    fn a_clear_frame_is_its_length_a_zero_and_the_body() {
        assert_eq!(clear(b"{}"), [3, 0, 0, 0, 0, b'{', b'}']);
    }

    #[test]
    fn the_512_holds_at_once_and_only_before_ready() {
        assert_eq!(check_len(512, false), Ok(()));
        assert_eq!(check_len(513, false), Err(End::Limit));
        // after ready the kind byte decides, so a long frame is not yet wrong
        assert_eq!(check_len(513, true), Ok(()));
        assert_eq!(check_len(0, false), Err(End::Kind));
    }

    #[test]
    fn the_kinds_and_their_limits() {
        use End::*;
        let k = check_kind;
        // before ready: a clear frame only
        assert_eq!(k(100, 0, From::Device, false), Ok(()));
        assert_eq!(k(513, 0, From::Device, false), Err(Limit));
        assert_eq!(k(73, 1, From::Pc, false), Err(Kind));
        assert_eq!(k(73, 2, From::Pc, false), Err(Kind));
        // after ready: no clear frame, no kind 3
        assert_eq!(k(100, 0, From::Pc, true), Err(Kind));
        assert_eq!(k(73, 3, From::Pc, true), Err(Kind));
        // each limit to the byte, and the blocks
        assert_eq!(k(65_609, 1, From::Pc, true), Ok(()));
        assert_eq!(k(65_610, 1, From::Pc, true), Err(Limit));
        assert_eq!(k(8_265, 1, From::Device, true), Ok(()));
        assert_eq!(k(8_266, 1, From::Device, true), Err(Limit));
        assert_eq!(k(4_169, 2, From::Pc, true), Ok(()));
        assert_eq!(k(4_170, 2, From::Pc, true), Err(Limit));
        // a file goes to the device, never from it
        assert_eq!(k(73, 2, From::Device, true), Err(Kind));
        // 57 holds no block; 72 is one block short of 73
        assert_eq!(k(57, 1, From::Pc, true), Err(Blocks));
        assert_eq!(k(72, 1, From::Pc, true), Err(Blocks));
        assert_eq!(k(73, 1, From::Pc, true), Ok(()));
        assert_eq!(k(10, 1, From::Pc, true), Err(Blocks));
    }

    #[test]
    fn every_end_has_its_word() {
        let all = [
            End::Closed,
            End::Stall,
            End::Limit,
            End::Kind,
            End::Blocks,
            End::Mac,
            End::Counter,
            End::Padding,
            End::Json,
            End::Nonce,
            End::V,
            End::Proof,
            End::Deadline,
            End::Silence,
            End::NoStat,
            End::Version,
            End::Bye("closing".into()),
            End::Io("x".into()),
            End::Stop,
        ];
        let words: Vec<&str> = all.iter().map(End::word).collect();
        let mut sorted = words.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), words.len(), "one word each: {words:?}");
    }

    /// A stream that hands out `bytes` and then, as a socket with a read
    /// timeout does, reports no byte yet (after a short sleep, so the
    /// stall's clock runs without a busy loop), or EOF when `eof`.
    struct Script {
        bytes: Vec<u8>,
        at: usize,
        eof: bool,
    }

    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.at < self.bytes.len() {
                let n = buf.len().min(self.bytes.len() - self.at).min(3);
                buf[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
                self.at += n;
                return Ok(n);
            }
            if self.eof {
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(5));
            Err(io::ErrorKind::TimedOut.into())
        }
    }

    fn script(bytes: &[u8], eof: bool) -> Reader<Script> {
        let s = Script {
            bytes: bytes.to_vec(),
            at: 0,
            eof,
        };
        Reader::new(s, Duration::from_millis(100))
    }

    #[test]
    fn a_clear_frame_is_taken_in_a_few_bytes_at_a_time() {
        let mut r = script(&clear(b"{\"t\":\"x\"}"), false);
        let f = r.next(From::Device, false, None).expect("a frame");
        assert_eq!(f.kind, KIND_CLEAR);
        assert_eq!(f.rest, b"{\"t\":\"x\"}");
    }

    #[test]
    fn half_a_frame_then_nothing_is_a_stall() {
        let whole = clear(b"{\"t\":\"hello\"}");
        let t = Instant::now();
        let mut r = script(&whole[..8], false);
        assert_eq!(r.next(From::Device, false, None), Err(End::Stall));
        let took = t.elapsed();
        assert!(took >= Duration::from_millis(100), "{took:?}");
        assert!(took < Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn a_quiet_link_is_not_a_stall_but_a_passed_deadline_ends_the_wait() {
        let mut r = script(&[], false);
        let t = Instant::now();
        let d = t + Duration::from_millis(300);
        assert_eq!(r.next(From::Device, false, Some(d)), Err(End::Deadline));
        // it waited past the stall's 100 ms, for the deadline
        assert!(t.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn the_deadline_holds_inside_a_frame_too() {
        // a drip that never stalls (a byte every few ms) is still cut at it
        struct Drip(usize);
        impl Read for Drip {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                std::thread::sleep(Duration::from_millis(5));
                // a length of 256, a kind 0, then a body that never ends
                buf[0] = [0, 1, 0, 0, 0].get(self.0).copied().unwrap_or(7);
                self.0 += 1;
                Ok(1)
            }
        }
        let d = Instant::now() + Duration::from_millis(200);
        let mut r = Reader::new(Drip(0), Duration::from_secs(1));
        assert_eq!(r.next(From::Device, false, Some(d)), Err(End::Deadline));
    }

    #[test]
    fn a_closed_stream_is_closed_whether_or_not_a_frame_began() {
        assert_eq!(
            script(&[], true).next(From::Pc, false, None),
            Err(End::Closed)
        );
        assert_eq!(
            script(&[5, 0, 0, 0, 0, 1], true).next(From::Pc, false, None),
            Err(End::Closed)
        );
    }

    #[test]
    fn a_long_length_is_refused_before_its_bytes() {
        // 513 before ready: Limit with only the 4 length bytes sent
        let mut r = Reader::new(Cursor::new(513u32.to_le_bytes().to_vec()), STALL);
        assert_eq!(r.next(From::Pc, false, None), Err(End::Limit));
        // after ready, the kind byte brings the limit
        let mut b = 65_610u32.to_le_bytes().to_vec();
        b.push(KIND_JSON);
        let mut r = Reader::new(Cursor::new(b), STALL);
        assert_eq!(r.next(From::Pc, true, None), Err(End::Limit));
    }

    #[test]
    fn two_frames_in_a_row_are_taken_one_at_a_time() {
        let mut b = clear(b"{\"a\":1}");
        b.extend(clear(b"{\"b\":2}"));
        let mut r = Reader::new(Cursor::new(b), STALL);
        assert_eq!(
            r.next(From::Pc, false, None).map(|f| f.rest),
            Ok(b"{\"a\":1}".to_vec())
        );
        assert_eq!(
            r.next(From::Pc, false, None).map(|f| f.rest),
            Ok(b"{\"b\":2}".to_vec())
        );
        assert_eq!(r.next(From::Pc, false, None), Err(End::Closed));
    }

    #[test]
    fn a_read_error_is_an_io_end() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::ConnectionReset.into())
            }
        }
        let mut r = Reader::new(Broken, STALL);
        assert!(matches!(r.next(From::Pc, false, None), Err(End::Io(_))));
    }
}
