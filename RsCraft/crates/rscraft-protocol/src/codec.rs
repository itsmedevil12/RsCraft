//! Primitive 1.8.9 data types.
//!
//! All fixed-width integers are big-endian. VarInts are little-endian groups
//! of seven bits. Every read is bounds-checked and every write validates the
//! protocol limit of the field it is writing.

use std::io::{Read, Write};

use crate::error::ProtocolError;
use crate::error::ProtocolError::{Malformed, StringTooLong, Truncated};

/// A packed 1.8 block position: x 26 bits, y 12 bits, z 26 bits (all signed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Position {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// The 64-bit value 1.8 puts on the wire.
    pub const fn to_raw(self) -> i64 {
        (((self.x as i64) & 0x3FF_FFFF) << 38)
            | (((self.y as i64) & 0xFFF) << 26)
            | ((self.z as i64) & 0x3FF_FFFF)
    }

    pub const fn from_raw(raw: i64) -> Self {
        let x = (((raw >> 38) & 0x3FF_FFFF) as i32) << 6 >> 6;
        let y = (((raw >> 26) & 0xFFF) as i32) << 20 >> 20;
        let z = ((raw & 0x3FF_FFFF) as i32) << 6 >> 6;
        Self { x, y, z }
    }
}

const MAX_NBT_DEPTH: usize = 512;

/// A cursor over a packet body.
#[derive(Clone, Debug)]
pub struct PacketReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> PacketReader<'a> {
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn need(&self, count: usize) -> Result<(), ProtocolError> {
        if self.remaining() < count {
            return Err(Truncated {
                needed: count,
                available: self.remaining(),
            });
        }
        Ok(())
    }

    pub fn read_u8(&mut self) -> Result<u8, ProtocolError> {
        self.need(1)?;
        let byte = self.buf[self.pos];
        self.pos += 1;
        Ok(byte)
    }

    pub fn read_i8(&mut self) -> Result<i8, ProtocolError> {
        Ok(self.read_u8()? as i8)
    }

    /// Vanilla `readBoolean`: any non-zero byte is true.
    pub fn read_bool(&mut self) -> Result<bool, ProtocolError> {
        Ok(self.read_u8()? != 0)
    }

    pub fn read_u16(&mut self) -> Result<u16, ProtocolError> {
        self.need(2)?;
        let bytes = [self.buf[self.pos], self.buf[self.pos + 1]];
        self.pos += 2;
        Ok(u16::from_be_bytes(bytes))
    }

    pub fn read_i16(&mut self) -> Result<i16, ProtocolError> {
        Ok(self.read_u16()? as i16)
    }

    pub fn read_i32(&mut self) -> Result<i32, ProtocolError> {
        self.need(4)?;
        let bytes = [
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ];
        self.pos += 4;
        Ok(i32::from_be_bytes(bytes))
    }

    pub fn read_i64(&mut self) -> Result<i64, ProtocolError> {
        self.need(8)?;
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&self.buf[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(i64::from_be_bytes(bytes))
    }

    pub fn read_f32(&mut self) -> Result<f32, ProtocolError> {
        Ok(f32::from_bits(self.read_i32()? as u32))
    }

    pub fn read_f64(&mut self) -> Result<f64, ProtocolError> {
        Ok(f64::from_bits(self.read_i64()? as u64))
    }

    /// A 1.8 VarInt. At most five bytes; the fifth may only contribute four
    /// payload bits.
    pub fn read_varint(&mut self) -> Result<i32, ProtocolError> {
        let mut result: u32 = 0;
        for index in 0..5 {
            let byte = self.read_u8()?;
            let shift = index * 7;
            if index == 4 && byte & 0x70 != 0 {
                return Err(ProtocolError::VarIntOverflow);
            }
            result |= u32::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(result as i32);
            }
        }
        Err(ProtocolError::VarIntTooLong)
    }

    /// A String with a VarInt byte length and UTF-8 contents.
    ///
    /// `max_chars` is the number of Unicode scalar values 1.8 allows for this
    /// field. The byte-length check (`max_chars * 4`) prevents an oversized
    /// allocation before UTF-8 validation.
    pub fn read_string(&mut self, max_chars: usize) -> Result<String, ProtocolError> {
        let length = self.read_varint()?;
        if length < 0 {
            return Err(Malformed(format!("negative string length {length}")));
        }
        let length = length as usize;
        let max_bytes = max_chars.saturating_mul(4);
        if length > max_bytes {
            return Err(StringTooLong {
                length,
                max: max_bytes,
            });
        }
        let bytes = self.read_bytes(length)?;
        let text = std::str::from_utf8(bytes)?;
        let chars = text.chars().count();
        if chars > max_chars {
            return Err(StringTooLong {
                length: chars,
                max: max_chars,
            });
        }
        Ok(text.to_owned())
    }

    /// A length-prefixed byte array with an explicit upper bound.
    pub fn read_byte_array(&mut self, max_len: usize) -> Result<Vec<u8>, ProtocolError> {
        let length = self.read_varint()?;
        if length < 0 {
            return Err(Malformed(format!("negative byte-array length {length}")));
        }
        let length = length as usize;
        if length > max_len {
            return Err(ProtocolError::Oversized {
                length,
                max: max_len,
            });
        }
        Ok(self.read_bytes(length)?.to_vec())
    }

    /// Exactly `length` bytes, borrowed from the buffer.
    pub fn read_bytes(&mut self, length: usize) -> Result<&'a [u8], ProtocolError> {
        self.need(length)?;
        let bytes = &self.buf[self.pos..self.pos + length];
        self.pos += length;
        Ok(bytes)
    }

    /// Every byte left in the buffer.
    pub fn read_rest(&mut self) -> &'a [u8] {
        let bytes = &self.buf[self.pos..];
        self.pos = self.buf.len();
        bytes
    }

    pub fn read_position(&mut self) -> Result<Position, ProtocolError> {
        Ok(Position::from_raw(self.read_i64()?))
    }

    /// A 16-byte UUID, in the order 1.8 puts it on the wire.
    pub fn read_uuid(&mut self) -> Result<[u8; 16], ProtocolError> {
        let bytes = self.read_bytes(16)?;
        let mut uuid = [0u8; 16];
        uuid.copy_from_slice(bytes);
        Ok(uuid)
    }

    /// Read one NBT tag and return its raw bytes.
    ///
    /// 1.8 item slots carry optional NBT. The crate does not interpret tags;
    /// this only walks the tag far enough to find where the next slot starts.
    /// Returns the tag type byte through the last payload byte.
    pub fn read_nbt(&mut self) -> Result<Vec<u8>, ProtocolError> {
        let start = self.pos;
        let tag = self.read_u8()?;
        if tag == 0 {
            // TAG_End is a complete empty tag and has no name.
            return Ok(self.buf[start..self.pos].to_vec());
        }
        // The root tag carries its own name, usually an empty one.
        let name_len = self.read_u16()?;
        self.read_bytes(name_len as usize)?;
        self.skip_nbt_payload(tag, 0)?;
        Ok(self.buf[start..self.pos].to_vec())
    }

    fn skip_nbt_payload(&mut self, tag: u8, depth: usize) -> Result<(), ProtocolError> {
        if depth > MAX_NBT_DEPTH {
            return Err(Malformed(format!(
                "NBT nesting exceeds {MAX_NBT_DEPTH} levels"
            )));
        }
        match tag {
            0 => Ok(()), // TAG_End
            1 => {
                self.read_u8()?;
                Ok(())
            }
            2 => {
                self.read_u16()?;
                Ok(())
            }
            3 | 5 => {
                self.read_i32()?;
                Ok(())
            }
            4 | 6 => {
                self.read_i64()?;
                Ok(())
            }
            7 => {
                let len = self.read_i32()?;
                if len < 0 {
                    return Err(Malformed(format!("negative NBT byte-array length {len}")));
                }
                self.read_bytes(len as usize)?;
                Ok(())
            }
            8 => {
                let len = self.read_u16()?;
                self.read_bytes(len as usize)?;
                Ok(())
            }
            9 => {
                let element = self.read_u8()?;
                let len = self.read_i32()?;
                if len < 0 {
                    return Err(Malformed(format!("negative NBT list length {len}")));
                }
                if element == 0 && len > 0 {
                    return Err(Malformed(
                        "NBT list has TAG_End elements with a positive length".to_owned(),
                    ));
                }
                for _ in 0..len {
                    self.skip_nbt_payload(element, depth + 1)?;
                }
                Ok(())
            }
            10 => {
                loop {
                    let child = self.read_u8()?;
                    if child == 0 {
                        break;
                    }
                    let name_len = self.read_u16()?;
                    self.read_bytes(name_len as usize)?;
                    self.skip_nbt_payload(child, depth + 1)?;
                }
                Ok(())
            }
            11 => {
                let len = self.read_i32()?;
                if len < 0 {
                    return Err(Malformed(format!("negative NBT int-array length {len}")));
                }
                let bytes = (len as usize)
                    .checked_mul(4)
                    .ok_or_else(|| Malformed("NBT int-array length overflowed usize".to_owned()))?;
                self.read_bytes(bytes)?;
                Ok(())
            }
            other => Err(Malformed(format!("unknown NBT tag type {other}"))),
        }
    }

    /// Reject packets with bytes left after all fields were read.
    pub fn finish(&self) -> Result<(), ProtocolError> {
        if self.remaining() == 0 {
            Ok(())
        } else {
            Err(ProtocolError::TrailingBytes(self.remaining()))
        }
    }
}

/// A cursor that builds a packet body.
#[derive(Clone, Debug, Default)]
pub struct PacketWriter {
    buf: Vec<u8>,
}

impl PacketWriter {
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    pub fn write_i8(&mut self, value: i8) {
        self.buf.push(value as u8);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.buf.push(u8::from(value));
    }

    pub fn write_u16(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i16(&mut self, value: i16) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i64(&mut self, value: i64) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_f32(&mut self, value: f32) {
        self.buf.extend_from_slice(&value.to_bits().to_be_bytes());
    }

    pub fn write_f64(&mut self, value: f64) {
        self.buf.extend_from_slice(&value.to_bits().to_be_bytes());
    }

    pub fn write_varint(&mut self, value: i32) {
        let mut value = value as u32;
        loop {
            if value & !0x7F == 0 {
                self.buf.push(value as u8);
                return;
            }
            self.buf.push(((value & 0x7F) | 0x80) as u8);
            value >>= 7;
        }
    }

    pub fn write_string(&mut self, value: &str, max_chars: usize) -> Result<(), ProtocolError> {
        let chars = value.chars().count();
        if chars > max_chars {
            return Err(StringTooLong {
                length: chars,
                max: max_chars,
            });
        }
        let bytes = value.as_bytes();
        if bytes.len() > i32::MAX as usize {
            return Err(ProtocolError::Oversized {
                length: bytes.len(),
                max: i32::MAX as usize,
            });
        }
        self.write_varint(bytes.len() as i32);
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    pub fn write_bytes(&mut self, value: &[u8]) {
        self.buf.extend_from_slice(value);
    }

    pub fn write_position(&mut self, value: Position) {
        self.write_i64(value.to_raw());
    }

    pub fn write_uuid(&mut self, uuid: [u8; 16]) {
        self.write_bytes(&uuid);
    }
}

/// Write a VarInt to any writer, used by the framing layer.
pub fn write_varint_to<W: Write>(writer: &mut W, value: i32) -> std::io::Result<()> {
    let mut value = value as u32;
    loop {
        if value & !0x7F == 0 {
            return writer.write_all(&[value as u8]);
        }
        writer.write_all(&[((value & 0x7F) | 0x80) as u8])?;
        value >>= 7;
    }
}

/// Read one VarInt from a byte stream. Reads at most five bytes and never
/// allocates.
pub fn read_varint_from<R: Read>(reader: &mut R) -> Result<i32, ProtocolError> {
    let mut result: u32 = 0;
    for index in 0..5 {
        let mut byte = [0u8; 1];
        reader.read_exact(&mut byte)?;
        let byte = byte[0];
        let shift = index * 7;
        if index == 4 && byte & 0x70 != 0 {
            return Err(ProtocolError::VarIntOverflow);
        }
        result |= u32::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok(result as i32);
        }
    }
    Err(ProtocolError::VarIntTooLong)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(value: i32) -> Vec<u8> {
        let mut writer = PacketWriter::new();
        writer.write_varint(value);
        writer.into_bytes()
    }

    #[test]
    fn varint_known_bytes() {
        assert_eq!(varint(0), [0x00]);
        assert_eq!(varint(1), [0x01]);
        assert_eq!(varint(127), [0x7F]);
        assert_eq!(varint(128), [0x80, 0x01]);
        assert_eq!(varint(255), [0xFF, 0x01]);
        assert_eq!(varint(25565), [0xDD, 0xC7, 0x01]);
        assert_eq!(varint(-1), [0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
        assert_eq!(varint(i32::MIN), [0x80, 0x80, 0x80, 0x80, 0x08]);
    }

    #[test]
    fn varint_round_trips() {
        for value in [
            0,
            1,
            2,
            127,
            128,
            255,
            256,
            25565,
            2_097_151,
            i32::MAX,
            -1,
            -2,
            i32::MIN,
        ] {
            let bytes = varint(value);
            let mut reader = PacketReader::new(&bytes);
            assert_eq!(reader.read_varint().unwrap(), value, "{value}");
            reader.finish().unwrap();
        }
    }

    #[test]
    fn varint_rejects_overlong_and_overflow() {
        let overlong = [0x80, 0x80, 0x80, 0x80, 0x80, 0x00];
        let mut reader = PacketReader::new(&overlong);
        assert!(matches!(
            reader.read_varint(),
            Err(ProtocolError::VarIntTooLong)
        ));

        let overflow = [0xFF, 0xFF, 0xFF, 0xFF, 0x7F];
        let mut reader = PacketReader::new(&overflow);
        assert!(matches!(
            reader.read_varint(),
            Err(ProtocolError::VarIntOverflow)
        ));
    }

    #[test]
    fn varint_truncated_is_an_error_not_a_panic() {
        for bytes in [
            &[][..],
            &[0x80][..],
            &[0x80, 0x80][..],
            &[0x80, 0x80, 0x80][..],
        ] {
            let mut reader = PacketReader::new(bytes);
            assert!(reader.read_varint().is_err());
        }
    }

    #[test]
    fn string_round_trip_and_limits() {
        let mut writer = PacketWriter::new();
        writer.write_string("Hello, world", 32).unwrap();
        let bytes = writer.into_bytes();
        assert_eq!(bytes[0], 12);
        let mut reader = PacketReader::new(&bytes);
        assert_eq!(reader.read_string(32).unwrap(), "Hello, world");
        reader.finish().unwrap();

        let mut writer = PacketWriter::new();
        assert!(writer.write_string("toolong", 3).is_err());
    }

    #[test]
    fn string_rejects_bad_utf8_and_huge_lengths() {
        // length 2, invalid UTF-8 continuation bytes
        let bytes = [0x02, 0xC3, 0x28];
        let mut reader = PacketReader::new(&bytes);
        assert!(matches!(
            reader.read_string(16),
            Err(ProtocolError::InvalidUtf8(_))
        ));

        // A declared length far beyond the buffer must be rejected without
        // trying to allocate 2 GiB.
        let bytes = [0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x00];
        let mut reader = PacketReader::new(&bytes);
        assert!(reader.read_string(32767).is_err());
    }

    #[test]
    fn position_known_packing() {
        assert_eq!(Position::new(0, 0, 0).to_raw(), 0);
        assert_eq!(Position::new(0, 64, 0).to_raw(), 64 << 26);
        assert_eq!(Position::new(0, 64, 0).to_raw(), 0x0000_0001_0000_0000);
        for pos in [
            Position::new(0, 0, 0),
            Position::new(1, 2, 3),
            Position::new(-1, -1, -1),
            Position::new(33_554_431, 2047, -33_554_432),
            Position::new(-33_554_432, -2048, 33_554_431),
            Position::new(123_456, 64, -987_654),
        ] {
            assert_eq!(Position::from_raw(pos.to_raw()), pos);
        }
    }

    #[test]
    fn primitives_are_big_endian() {
        let mut writer = PacketWriter::new();
        writer.write_u16(0x1234);
        writer.write_i32(0x0102_0304);
        writer.write_i64(0x0102_0304_0506_0708);
        let bytes = writer.into_bytes();
        assert_eq!(&bytes[..2], &[0x12, 0x34]);
        assert_eq!(&bytes[2..6], &[0x01, 0x02, 0x03, 0x04]);

        let mut reader = PacketReader::new(&bytes);
        assert_eq!(reader.read_u16().unwrap(), 0x1234);
        assert_eq!(reader.read_i32().unwrap(), 0x0102_0304);
        assert_eq!(reader.read_i64().unwrap(), 0x0102_0304_0506_0708);
        reader.finish().unwrap();
    }
}
