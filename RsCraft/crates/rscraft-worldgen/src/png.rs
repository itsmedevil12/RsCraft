//! A tiny PNG writer, so the previews need no dependencies.
//!
//! Only what is needed for an 8-bit RGB image is implemented: the two CRCs, the
//! `IHDR`/`IDAT`/`IEND` chunks, and zlib's *stored* (uncompressed) deflate
//! blocks. Stored blocks make the files a few times larger than a real encoder
//! would, and they are valid PNG — which is all a preview needs, and it keeps
//! this crate at zero dependencies.

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// An 8-bit RGB image, row-major from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pixels: Vec<u8>,
}

impl Image {
    /// A black image.
    pub fn new(width: u32, height: u32) -> Self {
        assert!(width > 0 && height > 0, "an image needs at least one pixel");
        Self {
            width,
            height,
            pixels: vec![0; (width as usize) * (height as usize) * 3],
        }
    }

    /// Sets one pixel. Coordinates out of bounds are ignored, so callers that
    /// scale a map do not need to clamp.
    pub fn set(&mut self, x: u32, y: u32, color: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = ((y as usize) * (self.width as usize) + x as usize) * 3;
        self.pixels[i..i + 3].copy_from_slice(&color);
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y as usize) * (self.width as usize) + x as usize) * 3;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The raw RGB bytes, `width * height * 3` of them.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Encodes to a PNG file's bytes.
    pub fn to_png(&self) -> Vec<u8> {
        // Scanlines, each prefixed by filter type 0 (none).
        let stride = self.width as usize * 3;
        let mut raw = Vec::with_capacity((stride + 1) * self.height as usize);
        for row in 0..self.height as usize {
            raw.push(0u8);
            raw.extend_from_slice(&self.pixels[row * stride..(row + 1) * stride]);
        }

        let mut out = Vec::new();
        out.extend_from_slice(&SIGNATURE);

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&self.width.to_be_bytes());
        ihdr.extend_from_slice(&self.height.to_be_bytes());
        ihdr.push(8); // bit depth
        ihdr.push(2); // colour type: truecolour RGB
        ihdr.push(0); // compression: deflate
        ihdr.push(0); // filter: adaptive
        ihdr.push(0); // interlace: none
        write_chunk(&mut out, b"IHDR", &ihdr);

        write_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
        write_chunk(&mut out, b"IEND", &[]);
        out
    }
}

/// Writes an image to `path`.
pub fn save(path: impl AsRef<std::path::Path>, image: &Image) -> std::io::Result<()> {
    std::fs::write(path, image.to_png())
}

/// One PNG chunk: length, type, data, CRC over type and data.
fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

/// zlib wrapping around deflate stored blocks.
///
/// The two-byte header is the standard `0x78 0x01`: deflate, 32 KiB window,
/// fastest, and it makes `(0x78 << 8 | 0x01) % 31 == 0` as zlib requires.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 0xFFFF;
    let mut out = Vec::with_capacity(data.len() + data.len() / MAX_BLOCK * 5 + 16);
    out.push(0x78);
    out.push(0x01);

    if data.is_empty() {
        // An empty stream still needs one final empty stored block.
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        for (i, block) in data.chunks(MAX_BLOCK).enumerate() {
            let last = (i + 1) * MAX_BLOCK >= data.len();
            out.push(if last { 0x01 } else { 0x00 });
            let len = block.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(block);
        }
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// The Adler-32 checksum zlib puts at the end of a stream.
fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// CRC-32 as PNG uses it, computed bitwise.
///
/// A table would be faster, but previews are written once per run and this keeps
/// the code short enough to check by eye.
struct Crc32 {
    value: u32,
}

impl Crc32 {
    const fn new() -> Self {
        Self { value: 0xFFFF_FFFF }
    }

    fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.value ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (self.value & 1).wrapping_neg();
                self.value = (self.value >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
    }

    const fn finish(self) -> u32 {
        self.value ^ 0xFFFF_FFFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_has_the_signature_and_the_three_required_chunks() {
        let mut image = Image::new(4, 3);
        image.set(1, 1, [255, 0, 0]);
        let png = image.to_png();
        assert_eq!(&png[..8], &SIGNATURE);
        // Type codes appear at a fixed offset from their length field.
        let text = String::from_utf8_lossy(&png);
        assert!(text.contains("IHDR"), "no IHDR");
        assert!(text.contains("IDAT"), "no IDAT");
        assert!(text.contains("IEND"), "no IEND");
    }

    #[test]
    fn the_adler_checksum_matches_the_published_example() {
        // The zlib specification's own example: "Wikipedia" -> 0x11E60398.
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
    }

    #[test]
    fn the_crc_matches_the_published_example() {
        // CRC-32 of "123456789" is the standard check value 0xCBF43926.
        let mut crc = Crc32::new();
        crc.update(b"123456789");
        assert_eq!(crc.finish(), 0xCBF4_3926);
    }

    #[test]
    fn the_zlib_header_is_valid() {
        let out = zlib_stored(b"hello");
        assert_eq!(out[0], 0x78);
        assert_eq!(out[1], 0x01);
        assert_eq!(
            ((u32::from(out[0]) << 8) | u32::from(out[1])) % 31,
            0,
            "zlib header check bits"
        );
    }

    #[test]
    fn a_large_image_splits_into_stored_blocks() {
        // 200x200 is 120,000 bytes of raw data: two stored blocks.
        let _image = Image::new(200, 200);
        let raw_len = (200 * 3 + 1) * 200;
        let zlib = zlib_stored(&vec![0u8; raw_len]);
        assert!(zlib.len() > raw_len);
        // 2-byte header, 5 bytes of block header each, 4 bytes of Adler.
        let expected = 2 + raw_len + 5 * raw_len.div_ceil(0xFFFF) + 4;
        assert_eq!(zlib.len(), expected);
    }

    #[test]
    fn pixels_round_trip() {
        let mut image = Image::new(3, 2);
        image.set(2, 1, [1, 2, 3]);
        assert_eq!(image.get(2, 1), [1, 2, 3]);
        assert_eq!(image.pixels().len(), 3 * 2 * 3);
        // Out of bounds writes are ignored rather than panicking.
        image.set(9, 9, [255, 255, 255]);
        assert_eq!(image.get(0, 0), [0, 0, 0]);
    }

    #[test]
    fn saving_writes_a_file_that_starts_with_the_signature() {
        let dir = std::env::temp_dir().join("rscraft-worldgen-png-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.png");
        let mut image = Image::new(2, 2);
        image.set(0, 0, [10, 20, 30]);
        save(&path, &image).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], &SIGNATURE);
        assert!(bytes.len() > 40);
    }
}
