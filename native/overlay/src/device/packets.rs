// The Bluetooth carrier's packets (docs/desk-device-spec.md 6.1): a link frame
// cut to what one GATT write or notification holds, and put together again.
// Each packet starts with one byte: bit 7 on a frame's first, bit 6 on its
// last, bits 0 to 5 a number from 0, one more per packet in each direction,
// 63 then 0. Pure. native/vectors/device-ble.json holds this and the device's
// twin (device/src/link/packets.h) to the same bytes.
//
// A packet's bytes are handed on as they come, not once the frame is whole:
// frame.rs's Reader takes them as it takes TCP's, with its limits and its
// stall rule.

use super::frame::End;

const FIRST: u8 = 0x80;
const LAST: u8 = 0x40;
const NUMBER: u8 = 0x3F;

/// The smallest packet there is, and the largest: GATT's own limit on a value.
const ROOM_MIN: usize = 20;
const ROOM_MAX: usize = 512;

/// The bytes a packet may have on a connection of this ATT size, of which a
/// write or a notification takes 3 for itself.
pub fn room(pdu: usize) -> usize {
    pdu.saturating_sub(3).clamp(ROOM_MIN, ROOM_MAX)
}

#[derive(Default)]
pub struct Cutter {
    next: u8,
}

impl Cutter {
    /// `frame`, whole, as packets of at most `room` bytes.
    pub fn cut(&mut self, frame: &[u8], room: usize) -> Vec<Vec<u8>> {
        let chunks = frame.chunks(room.max(ROOM_MIN) - 1);
        let last = chunks.len().saturating_sub(1);
        chunks
            .enumerate()
            .map(|(i, chunk)| {
                let mut head = self.next;
                self.next = (self.next + 1) & NUMBER;
                if i == 0 {
                    head |= FIRST;
                }
                if i == last {
                    head |= LAST;
                }
                let mut packet = Vec::with_capacity(1 + chunk.len());
                packet.push(head);
                packet.extend_from_slice(chunk);
                packet
            })
            .collect()
    }
}

#[derive(Default)]
pub struct Joiner {
    next: u8,
    /// what the open frame still lacks, 0 with none open
    left: u64,
}

impl Joiner {
    /// The frame's bytes in `packet`. Every broken rule is `End::Packet`: the
    /// session is over and the joiner is not used again.
    pub fn take<'a>(&mut self, packet: &'a [u8]) -> Result<&'a [u8], End> {
        let (head, bytes) = packet.split_first().ok_or(End::Packet)?;
        let first = head & FIRST != 0;
        if head & NUMBER != self.next || first != (self.left == 0) || bytes.is_empty() {
            return Err(End::Packet);
        }
        if first {
            let len = bytes.first_chunk().ok_or(End::Packet)?;
            self.left = 4 + u64::from(u32::from_le_bytes(*len));
        }
        let n = bytes.len() as u64;
        // the last packet is the one that fills the frame, and only that one
        if n > self.left || (head & LAST != 0) != (n == self.left) {
            return Err(End::Packet);
        }
        self.left -= n;
        self.next = (self.next + 1) & NUMBER;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;
    use serde_json::{Value, json};

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn unhex(v: &Value) -> Vec<u8> {
        let s = v.as_str().expect("hex");
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
            .collect()
    }

    #[test]
    fn the_device_ble_vectors_hold() {
        let mut seen = std::collections::BTreeSet::new();
        for c in testkit::load("device-ble") {
            let list = |k: &str| c.input[k].as_array().expect(k).clone();
            let got = match c.input["op"].as_str() {
                Some("cut") => {
                    let mut cutter = Cutter::default();
                    let room = c.input["room"].as_u64().expect("room") as usize;
                    let packets: Vec<String> = list("frames")
                        .iter()
                        .flat_map(|f| cutter.cut(&unhex(f), room))
                        .map(|p| hex(&p))
                        .collect();
                    json!({ "packets": packets })
                }
                Some("join") => {
                    let mut joiner = Joiner::default();
                    let mut bytes = Vec::new();
                    let mut end = String::new();
                    for p in list("packets") {
                        match joiner.take(&unhex(&p)) {
                            Ok(b) => bytes.extend_from_slice(b),
                            Err(e) => {
                                end = e.word().into();
                                break;
                            }
                        }
                    }
                    json!({"bytes": hex(&bytes), "end": end})
                }
                other => panic!("{}: no such op {other:?}", c.name),
            };
            assert_eq!(got, c.expect, "{}", c.name);
            seen.insert(c.input["op"].to_string());
        }
        assert_eq!(seen.len(), 2);
    }

    #[test]
    fn what_is_cut_joins_again_at_every_size() {
        let mut frame = 700u32.to_le_bytes().to_vec();
        frame.extend((0..700u32).map(|i| i as u8));
        for room in [0, 23, 24, 185, 517].map(room) {
            let (mut c, mut j) = (Cutter::default(), Joiner::default());
            // twice, so the numbers go on over a frame's end
            for _ in 0..2 {
                let mut back = Vec::new();
                for p in c.cut(&frame, room) {
                    assert!(p.len() <= room);
                    back.extend_from_slice(j.take(&p).expect("in step"));
                }
                assert_eq!(back, frame, "{room}");
            }
        }
    }
}
