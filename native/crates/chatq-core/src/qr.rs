//! The pairing link as a QR code: byte mode, error correction L (a screen
//! takes no print damage), versions 1 to 20 (858 bytes), the mask with the
//! lowest penalty. Held to a known encoder's symbols by
//! tests/fixtures/qr-vector.json and to the ones PowerShell made, module for
//! module, by native/vectors/pair-qr.json.
//!
//! The text is a pairing link, which holds the reply topic: no error says
//! any of it, and [Code] has no `Debug`.

// per version 1..20, index 0 unused: error correction codewords per block,
// blocks, all codewords - the data ones are what is left (ISO 18004, level L)
const ECC: [usize; 21] = [
    0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28,
];
const BLOCKS: [usize; 21] = [
    0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8,
];
const RAW: [usize; 21] = [
    0, 26, 44, 70, 100, 134, 172, 196, 242, 292, 346, 404, 466, 532, 581, 655, 733, 815, 901, 991,
    1085,
];
/// The centres of the alignment patterns, as the standard's table has them.
const ALIGN: [&[usize]; 21] = [
    &[],
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
    &[6, 30, 54],
    &[6, 32, 58],
    &[6, 34, 62],
    &[6, 26, 46, 66],
    &[6, 26, 48, 70],
    &[6, 26, 50, 74],
    &[6, 30, 54, 78],
    &[6, 30, 56, 82],
    &[6, 30, 58, 86],
    &[6, 34, 62, 90],
];
const MAX_VERSION: u8 = 20;
const MAX_BYTES: usize = 858;

/// One symbol: `modules` row by row, a byte per module, 1 dark.
#[derive(Clone, PartialEq, Eq)]
pub struct Code {
    pub version: u8,
    pub mask: u8,
    pub size: usize,
    pub modules: Vec<u8>,
}

impl Code {
    /// The rows as strings of 0 and 1, as the vectors hold them.
    pub fn rows(&self) -> Vec<String> {
        self.modules
            .chunks(self.size)
            .map(|r| r.iter().map(|m| char::from(b'0' + m)).collect())
            .collect()
    }
}

/// The smallest version that holds `len` bytes; 0 when none does.
pub fn version(len: usize) -> u8 {
    (1..=MAX_VERSION)
        .find(|v| {
            let i = usize::from(*v);
            let data = RAW[i] - ECC[i] * BLOCKS[i];
            let count = if *v <= 9 { 8 } else { 16 };
            len <= (data * 8 - 4 - count) / 8
        })
        .unwrap_or(0)
}

/// `text`'s UTF-8 bytes as a symbol. `mask` 0 to 7 forces a mask (the test
/// vectors); anything else takes the one with the lowest penalty, the
/// lowest number on a tie.
pub fn encode(text: &str, mask: Option<u8>) -> Result<Code, String> {
    let bytes = text.as_bytes();
    let ver = version(bytes.len());
    if ver == 0 {
        return Err(format!(
            "too long for a QR code: {} bytes, {MAX_BYTES} at most",
            bytes.len()
        ));
    }
    let words = codewords(bytes, ver);
    let sheet = Sheet::new(ver, &words);
    let size = sheet.size;
    let (mask, modules) = match mask {
        Some(m) if m <= 7 => (m, sheet.draw(m)),
        _ => (0..8u8)
            .map(|m| (m, sheet.draw(m)))
            // min_by_key keeps the first of equals
            .min_by_key(|(_, s)| penalty(s, size))
            .unwrap_or_else(|| (0, sheet.draw(0))),
    };
    Ok(Code {
        version: ver,
        mask,
        size,
        modules,
    })
}

/// The data and error correction codewords, the blocks interleaved.
fn codewords(bytes: &[u8], ver: u8) -> Vec<u8> {
    let v = usize::from(ver);
    let (ecc_len, blocks, raw) = (ECC[v], BLOCKS[v], RAW[v]);
    let data_len = raw - ecc_len * blocks;

    // mode 0100, the count, the bytes, up to four zeros, padding
    let mut data = vec![0u8; data_len];
    let cap = data_len * 8;
    let mut pos = 0;
    let mut put = |val: usize, bits: usize| {
        for i in (0..bits).rev() {
            if (val >> i) & 1 == 1 {
                data[pos >> 3] |= 0x80 >> (pos & 7);
            }
            pos += 1;
        }
    };
    put(4, 4);
    put(bytes.len(), if ver <= 9 { 8 } else { 16 });
    for b in bytes {
        put(usize::from(*b), 8);
    }
    pos += (cap - pos).min(4);
    pos = pos.next_multiple_of(8);
    for (at, pad) in (pos / 8..data_len).zip([0xEC, 0x11].into_iter().cycle()) {
        data[at] = pad;
    }

    // Reed-Solomon over GF(256) with the polynomial 0x11D
    let mut exp = [0u8; 512];
    let mut log = [0usize; 256];
    let mut x = 1usize;
    for (i, e) in exp.iter_mut().enumerate().take(255) {
        *e = x as u8;
        log[x] = i;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
    }
    for i in 255..512 {
        exp[i] = exp[i - 255];
    }
    let mul_log = |a: u8, log_b: usize| exp[log[usize::from(a)] + log_b];
    let mut divisor = vec![0u8; ecc_len];
    divisor[ecc_len - 1] = 1;
    let mut root = 1u8;
    for _ in 0..ecc_len {
        for j in 0..ecc_len {
            let d = divisor[j];
            divisor[j] = if d != 0 {
                mul_log(d, log[usize::from(root)])
            } else {
                0
            };
            if j + 1 < ecc_len {
                divisor[j] ^= divisor[j + 1];
            }
        }
        root = exp[log[usize::from(root)] + 1];
    }

    let num_short = blocks - raw % blocks;
    let short_len = raw / blocks;
    let mut cut = Vec::with_capacity(blocks);
    let mut k = 0;
    for i in 0..blocks {
        let len = short_len - ecc_len + usize::from(i >= num_short);
        let block = &data[k..k + len];
        let mut rem = vec![0u8; ecc_len];
        for b in block {
            let factor = b ^ rem[0];
            rem.rotate_left(1);
            rem[ecc_len - 1] = 0;
            if factor != 0 {
                let lf = log[usize::from(factor)];
                for (r, d) in rem.iter_mut().zip(&divisor) {
                    if *d != 0 {
                        *r ^= mul_log(*d, lf);
                    }
                }
            }
        }
        cut.push((block, rem));
        k += len;
    }
    let mut all = Vec::with_capacity(raw);
    for i in 0..short_len - ecc_len + 1 {
        all.extend(cut.iter().filter_map(|(d, _)| d.get(i)));
    }
    for i in 0..ecc_len {
        all.extend(cut.iter().map(|(_, e)| e[i]));
    }
    all
}

/// The unmasked symbol, and which modules are function patterns.
struct Sheet {
    size: usize,
    modules: Vec<u8>,
    fixed: Vec<bool>,
}

impl Sheet {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.modules[y * self.size + x] = u8::from(dark);
        self.fixed[y * self.size + x] = true;
    }

    /// The function patterns, then the codewords in their zigzag.
    fn new(ver: u8, words: &[u8]) -> Sheet {
        let v = usize::from(ver);
        let size = v * 4 + 17;
        let mut s = Sheet {
            size,
            modules: vec![0; size * size],
            fixed: vec![false; size * size],
        };
        for i in 0..size {
            s.set(6, i, i % 2 == 0);
            s.set(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for y in cy.saturating_sub(4)..=(cy + 4).min(size - 1) {
                for x in cx.saturating_sub(4)..=(cx + 4).min(size - 1) {
                    let dist = x.abs_diff(cx).max(y.abs_diff(cy));
                    s.set(x, y, dist != 2 && dist != 4);
                }
            }
        }
        let al = ALIGN[v];
        for (a, &ax) in al.iter().enumerate() {
            for (b, &ay) in al.iter().enumerate() {
                let last = al.len() - 1;
                if (a == 0 && b == 0) || (a == 0 && b == last) || (a == last && b == 0) {
                    continue;
                }
                for y in ay - 2..=ay + 2 {
                    for x in ax - 2..=ax + 2 {
                        s.set(x, y, x.abs_diff(ax).max(y.abs_diff(ay)) != 1);
                    }
                }
            }
        }
        // the format bits' places (drawn per mask) and the version info
        for i in 0..9 {
            s.fixed[i * size + 8] = true;
            s.fixed[8 * size + i] = true;
        }
        for i in 0..8 {
            s.fixed[8 * size + size - 1 - i] = true;
            s.fixed[(size - 1 - i) * size + 8] = true;
        }
        if ver >= 7 {
            let mut rem = v;
            for _ in 0..12 {
                rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
            }
            let bits = (v << 12) | rem;
            for i in 0..18 {
                let dark = (bits >> i) & 1 == 1;
                s.set(size - 11 + i % 3, i / 3, dark);
                s.set(i / 3, size - 11 + i % 3, dark);
            }
        }
        let mut i = 0;
        let mut right = size - 1;
        while right >= 1 {
            // the timing column is no half of a pair
            if right == 6 {
                right = 5;
            }
            let upward = (right + 1) & 2 == 0;
            for vert in 0..size {
                let y = if upward { size - 1 - vert } else { vert };
                for x in [right, right - 1] {
                    if !s.fixed[y * size + x] && i < words.len() * 8 {
                        s.modules[y * size + x] = (words[i >> 3] >> (7 - (i & 7))) & 1;
                        i += 1;
                    }
                }
            }
            if right < 2 {
                break;
            }
            right -= 2;
        }
        s
    }

    /// One mask applied and its format bits drawn.
    fn draw(&self, mask: u8) -> Vec<u8> {
        let size = self.size;
        let mut out = self.modules.clone();
        for y in 0..size {
            for x in 0..size {
                if self.fixed[y * size + x] {
                    continue;
                }
                let flip = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => (x * y) % 2 + (x * y) % 3 == 0,
                    6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
                    _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
                };
                out[y * size + x] ^= u8::from(flip);
            }
        }
        // level L is 01, then the mask; BCH(15,5), 0x537; masked with 0x5412
        let data = (1u32 << 3) | u32::from(mask);
        let mut rem = data;
        for _ in 0..10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
        }
        let bits = ((data << 10) | rem) ^ 0x5412;
        let bit = |n: usize| ((bits >> n) & 1) as u8;
        for t in 0..=5 {
            out[t * size + 8] = bit(t);
        }
        out[7 * size + 8] = bit(6);
        out[8 * size + 8] = bit(7);
        out[8 * size + 7] = bit(8);
        for t in 9..15 {
            out[8 * size + 14 - t] = bit(t);
        }
        for t in 0..8 {
            out[8 * size + size - 1 - t] = bit(t);
        }
        for t in 8..15 {
            out[(size - 15 + t) * size + 8] = bit(t);
        }
        out[(size - 8) * size + 8] = 1;
        out
    }
}

/// The ISO 18004 mask penalty: 3 per run of five or more and 1 for each module
/// past five; 3 per 2x2 block of one colour; 40 per 10111010000 or
/// 00001011101 inside a row or a column; 10 per 5 points of dark's share off
/// half.
fn penalty(modules: &[u8], size: usize) -> usize {
    let mut score = 0;
    let dark: usize = modules.iter().map(|m| usize::from(*m)).sum();
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let at = y * size + x;
            let v = modules[at];
            if modules[at + 1] == v && modules[at + size] == v && modules[at + size + 1] == v {
                score += 3;
            }
        }
    }
    let mut line = vec![0u8; size];
    for i in 0..size * 2 {
        for (j, m) in line.iter_mut().enumerate() {
            *m = if i < size {
                modules[i * size + j]
            } else {
                modules[j * size + i - size]
            };
        }
        score += line
            .chunk_by(|a, b| a == b)
            .filter(|run| run.len() >= 5)
            .map(|run| run.len() - 2)
            .sum::<usize>();
        score += 40
            * line
                .windows(11)
                .filter(|w| {
                    *w == [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0]
                        || *w == [0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1]
                })
                .count();
    }
    let total = size * size;
    score + 10 * ((dark * 20).abs_diff(total * 10) / total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_ends_where_the_next_begins() {
        assert_eq!(version(0), 1);
        assert_eq!(version(17), 1);
        assert_eq!(version(18), 2);
        assert_eq!(version(858), 20);
        assert_eq!(version(859), 0);
    }

    #[test]
    fn too_long_a_text_is_named_by_its_length_only() {
        let err = encode(&"s".repeat(859), None).err();
        assert_eq!(
            err.as_deref(),
            Some("too long for a QR code: 859 bytes, 858 at most")
        );
    }

    fn board(size: usize, odd: usize) -> Vec<u8> {
        (0..size * size)
            .map(|i| u8::from((i / size + i % size) % 2 == odd))
            .collect()
    }

    /// Penalties worked by hand: one colour, a checkerboard, and 10111010000
    /// in a row or a column, either way round.
    #[test]
    fn the_mask_penalty_by_hand() {
        // rule 1: 42 lines of one run of 21 (19 each); rule 2: 400 blocks of
        // 3; rule 4: 10 steps of 10
        assert_eq!(penalty(&[0; 441], 21), 2098);
        assert_eq!(penalty(&[1; 441], 21), 2098);
        assert_eq!(penalty(&board(21, 1), 21), 0);
        let mut row = board(11, 1);
        row[..11].copy_from_slice(&[1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(penalty(&row, 11), 40);
        let column: Vec<u8> = (0..121).map(|i| row[(i % 11) * 11 + i / 11]).collect();
        assert_eq!(penalty(&column, 11), 40);
        let mut back = board(11, 1);
        back[..11].copy_from_slice(&[0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1]);
        assert_eq!(penalty(&back, 11), 40);
        assert_eq!(penalty(&[0; 121], 11), 598);
    }

    /// Rule 2 alone (one 2 x 2 block) and rule 4 alone (dark's share).
    #[test]
    fn the_block_and_share_rules_apart() {
        let mut one = board(21, 1);
        one[1] = 0;
        one[21] = 0;
        assert_eq!(penalty(&one, 21), 3);
        let mut five = board(5, 0);
        assert_eq!(penalty(&five, 5), 0);
        five[1] = 1;
        assert_eq!(penalty(&five, 5), 10);
        five[11] = 1;
        assert_eq!(penalty(&five, 5), 20);
        let mut low = board(5, 1);
        low[1] = 0;
        assert_eq!(penalty(&low, 5), 10);
    }
}
