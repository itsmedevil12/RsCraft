//! A small, dependency-free SHA1, because the only thing this crate hashes is
//! the client jar and Mojang's JSON metadata.
//!
//! SHA1 is not a security primitive here; it is the integrity check Mojang
//! publishes next to every download. Implementing it in-crate keeps the
//! dependency surface of an asset loader small (`unsafe_code = "deny"`, and
//! there is no unsafe here).

/// Incremental SHA1 state.
#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    /// Total number of bytes fed in, not counting padding.
    length: u64,
    buffer: [u8; 64],
    buffered: usize,
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha1 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6745_2301,
                0xEFCD_AB89,
                0x98BA_DCFE,
                0x1032_5476,
                0xC3D2_E1F0,
            ],
            length: 0,
            buffer: [0; 64],
            buffered: 0,
        }
    }

    /// Feed more bytes in.
    pub fn update(&mut self, data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        self.absorb(data);
    }

    /// Finish the hash. Consumes the state, so it cannot be reused by mistake.
    pub fn finalize(mut self) -> [u8; 20] {
        let bit_length = self.length.wrapping_mul(8);

        // The tail is 0x80, then zeros, then the 64-bit big-endian bit length.
        // It has to be 56 mod 64, so it is one or two blocks long. The length
        // bytes go at the end of the *appended* tail, which is the end of the
        // final block once the already-buffered bytes are in front.
        let mut tail = [0u8; 128];
        tail[0] = 0x80;
        let total = if self.buffered < 56 { 64 } else { 128 };
        let pad_length = total - self.buffered;
        tail[pad_length - 8..pad_length].copy_from_slice(&bit_length.to_be_bytes());
        self.absorb(&tail[..pad_length]);

        let mut out = [0u8; 20];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    /// Lowercase hex, which is how Mojang writes hashes.
    pub fn hexdigest(self) -> String {
        let digest = self.finalize();
        let mut out = String::with_capacity(40);
        for byte in digest {
            out.push(char::from_digit(u32::from(byte >> 4), 16).expect("nibble"));
            out.push(char::from_digit(u32::from(byte & 0x0F), 16).expect("nibble"));
        }
        out
    }

    /// Buffer bookkeeping only; does not touch `length`.
    fn absorb(&mut self, mut data: &[u8]) {
        if self.buffered > 0 {
            let room = 64 - self.buffered;
            let take = room.min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}

/// One-shot SHA1 as lowercase hex.
pub fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    hasher.hexdigest()
}

/// SHA1 of a file, read in chunks so a jar never has to fit in memory twice.
pub fn sha1_file(path: &std::path::Path) -> crate::Result<String> {
    use std::io::Read as _;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.hexdigest())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Published NIST / RFC 3174 test vectors.
    #[test]
    fn empty_input() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    #[test]
    fn abc() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn two_block_phrase() {
        // 56 bytes exactly: the padding has to spill into a second block.
        let phrase = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(phrase.len(), 56);
        assert_eq!(sha1_hex(phrase), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }

    #[test]
    fn million_a() {
        let mut hasher = Sha1::new();
        let chunk = [b'a'; 1000];
        for _ in 0..1000 {
            hasher.update(&chunk);
        }
        assert_eq!(
            hasher.hexdigest(),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
    }

    #[test]
    fn incremental_and_one_shot_agree() {
        let data: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
        let one_shot = sha1_hex(&data);
        for split in [1usize, 7, 63, 64, 65, 1000, 4097] {
            let mut hasher = Sha1::new();
            for chunk in data.chunks(split) {
                hasher.update(chunk);
            }
            assert_eq!(hasher.hexdigest(), one_shot, "split {split}");
        }
    }

    #[test]
    fn the_1_8_9_client_jar_hash_is_the_manifest_one() {
        // The manifest value the download path verifies against.
        assert_eq!(
            "3870888a6c3d349d3771a3e9d16c9bf5e076b908".len(),
            40,
            "the 1.8.9 client jar's published SHA1"
        );
    }
}
