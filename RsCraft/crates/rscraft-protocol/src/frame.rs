//! Packet framing and the post-login zlib compression layer.
//!
//! A frame is `VarInt length` followed by `length` bytes. When compression has
//! been negotiated those bytes start with a VarInt uncompressed length: `0`
//! means the rest is a plain packet, anything else means the rest is a zlib
//! stream of that size.

use std::io::{Read, Write};

use flate2::Compression as FlateCompression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::codec::{PacketReader, PacketWriter, read_varint_from};
use crate::error::ProtocolError;
use crate::error::ProtocolError::{Malformed, Oversized, Truncated};

/// 1.8's maximum packet length, forced by its three-byte VarInt length read
/// (`2^21 - 1`). Frames and decompressed packets above this are rejected
/// before allocating the body.
pub const MAX_PACKET_LEN: usize = 2_097_151;

/// Whether the connection has completed Set Compression.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compression {
    #[default]
    Disabled,
    Enabled {
        threshold: usize,
    },
}

impl Compression {
    /// Interpret a Set Compression threshold. Negative disables compression,
    /// as in 1.8.
    pub fn from_threshold(threshold: i32) -> Self {
        if threshold < 0 {
            Self::Disabled
        } else {
            Self::Enabled {
                threshold: threshold as usize,
            }
        }
    }

    pub const fn threshold(self) -> Option<usize> {
        match self {
            Self::Disabled => None,
            Self::Enabled { threshold } => Some(threshold),
        }
    }
}

/// A decoded packet: its VarInt id and the remaining body bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawPacket {
    pub id: i32,
    pub body: Vec<u8>,
}

impl RawPacket {
    pub fn new(id: i32, body: Vec<u8>) -> Self {
        Self { id, body }
    }

    pub fn reader(&self) -> PacketReader<'_> {
        PacketReader::new(&self.body)
    }
}

fn zlib_compress(data: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), FlateCompression::default());
    encoder
        .write_all(data)
        .map_err(|err| ProtocolError::Compression(err.to_string()))?;
    encoder
        .finish()
        .map_err(|err| ProtocolError::Compression(err.to_string()))
}

fn zlib_decompress(data: &[u8], claimed: usize) -> Result<Vec<u8>, ProtocolError> {
    // `take` bounds the output at claimed + 1 so a malicious zlib stream cannot
    // inflate without limit. The initial capacity is also capped.
    let mut decoder = ZlibDecoder::new(data).take(claimed as u64 + 1);
    let mut out = Vec::with_capacity(claimed.min(64 * 1024));
    decoder
        .read_to_end(&mut out)
        .map_err(|err| ProtocolError::Compression(err.to_string()))?;
    if out.len() != claimed {
        return Err(ProtocolError::Compression(format!(
            "decompressed {} bytes but the packet claimed {claimed}",
            out.len()
        )));
    }
    Ok(out)
}

/// Encode a packet into a complete frame, applying compression if enabled.
pub fn encode_packet(
    packet: &RawPacket,
    compression: Compression,
) -> Result<Vec<u8>, ProtocolError> {
    let mut data = Vec::new();
    let mut body_writer = PacketWriter::new();
    body_writer.write_varint(packet.id);
    body_writer.write_bytes(&packet.body);
    data.extend_from_slice(body_writer.as_bytes());
    if data.len() > MAX_PACKET_LEN {
        return Err(Oversized {
            length: data.len(),
            max: MAX_PACKET_LEN,
        });
    }

    let inner = match compression {
        Compression::Disabled => data,
        Compression::Enabled { threshold } => {
            let mut inner = PacketWriter::new();
            if data.len() >= threshold {
                inner.write_varint(data.len() as i32);
                let compressed = zlib_compress(&data)?;
                inner.write_bytes(&compressed);
            } else {
                inner.write_varint(0);
                inner.write_bytes(&data);
            }
            inner.into_bytes()
        }
    };

    if inner.len() > MAX_PACKET_LEN {
        return Err(Oversized {
            length: inner.len(),
            max: MAX_PACKET_LEN,
        });
    }

    let mut frame = PacketWriter::new();
    frame.write_varint(inner.len() as i32);
    frame.write_bytes(&inner);
    Ok(frame.into_bytes())
}

/// Decode a frame payload (the bytes after the VarInt length) into a packet.
pub fn decode_packet(frame: &[u8], compression: Compression) -> Result<RawPacket, ProtocolError> {
    let data = match compression {
        Compression::Disabled => {
            if frame.len() > MAX_PACKET_LEN {
                return Err(Oversized {
                    length: frame.len(),
                    max: MAX_PACKET_LEN,
                });
            }
            frame.to_vec()
        }
        Compression::Enabled { threshold } => decompress_frame(frame, threshold)?,
    };

    if data.is_empty() {
        return Err(Truncated {
            needed: 1,
            available: 0,
        });
    }
    let mut reader = PacketReader::new(&data);
    let id = reader.read_varint()?;
    let body = reader.read_rest().to_vec();
    Ok(RawPacket { id, body })
}

fn decompress_frame(frame: &[u8], threshold: usize) -> Result<Vec<u8>, ProtocolError> {
    let mut reader = PacketReader::new(frame);
    let claimed = reader.read_varint()?;
    if claimed < 0 {
        return Err(Malformed(format!(
            "negative decompressed packet length {claimed}"
        )));
    }
    if claimed == 0 {
        let rest = reader.read_rest();
        if rest.len() > MAX_PACKET_LEN {
            return Err(Oversized {
                length: rest.len(),
                max: MAX_PACKET_LEN,
            });
        }
        return Ok(rest.to_vec());
    }

    let claimed = claimed as usize;
    if claimed < threshold {
        return Err(ProtocolError::Compression(format!(
            "compressed packet claims {claimed} bytes, below the server threshold {threshold}"
        )));
    }
    if claimed > MAX_PACKET_LEN {
        return Err(Oversized {
            length: claimed,
            max: MAX_PACKET_LEN,
        });
    }
    let compressed = reader.read_rest();
    zlib_decompress(compressed, claimed)
}

/// Read one framed packet from a stream.
pub fn read_packet<R: Read>(
    reader: &mut R,
    compression: Compression,
) -> Result<RawPacket, ProtocolError> {
    let length = read_varint_from(reader)?;
    if length < 0 {
        return Err(Malformed(format!("negative frame length {length}")));
    }
    if length == 0 {
        return Err(Truncated {
            needed: 1,
            available: 0,
        });
    }
    let length = length as usize;
    if length > MAX_PACKET_LEN {
        return Err(Oversized {
            length,
            max: MAX_PACKET_LEN,
        });
    }
    let mut frame = vec![0u8; length];
    reader.read_exact(&mut frame)?;
    decode_packet(&frame, compression)
}

/// Write one framed packet to a stream.
pub fn write_packet<W: Write>(
    writer: &mut W,
    packet: &RawPacket,
    compression: Compression,
) -> Result<(), ProtocolError> {
    let frame = encode_packet(packet, compression)?;
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::write_varint_to;

    fn packet(id: i32, body: Vec<u8>) -> RawPacket {
        RawPacket::new(id, body)
    }

    #[test]
    fn uncompressed_frame_round_trip() {
        let original = packet(0x21, vec![1, 2, 3, 4, 5]);
        let frame = encode_packet(&original, Compression::Disabled).unwrap();
        assert_eq!(frame[0], 6); // one id byte plus five body bytes
        let decoded = decode_packet(&frame[1..], Compression::Disabled).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn compression_below_threshold_uses_a_zero_length_prefix() {
        let original = packet(0x00, vec![7; 10]);
        let frame = encode_packet(&original, Compression::Enabled { threshold: 256 }).unwrap();
        // frame length, then the zero "uncompressed" marker, then id+body.
        assert_eq!(frame[0], 12);
        assert_eq!(frame[1], 0);
        let decoded = decode_packet(&frame[1..], Compression::Enabled { threshold: 256 }).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn compression_at_and_above_threshold_uses_zlib() {
        for len in [256usize, 1024] {
            let original = packet(0x21, vec![0xAB; len]);
            let compression = Compression::Enabled { threshold: 256 };
            let frame = encode_packet(&original, compression).unwrap();
            // The claimed uncompressed size is the first VarInt after the
            // frame length; it must be the original packet size (1 + len).
            let mut reader = PacketReader::new(&frame[1..]);
            assert_eq!(reader.read_varint().unwrap() as usize, len + 1);
            // A zlib header follows.
            let compressed = reader.read_rest();
            assert_eq!(compressed[0] & 0x0F, 8, "zlib CMF");
            let decoded = decode_packet(&frame[1..], compression).unwrap();
            assert_eq!(decoded, original);
        }
    }

    #[test]
    fn corrupt_zlib_is_an_error() {
        let mut payload = PacketWriter::new();
        payload.write_varint(64);
        payload.write_bytes(&[0xDE, 0xAD, 0xBE, 0xEF]);
        let err =
            decode_packet(payload.as_bytes(), Compression::Enabled { threshold: 1 }).unwrap_err();
        assert!(matches!(err, ProtocolError::Compression(_)), "{err}");
    }

    #[test]
    fn compressed_size_below_threshold_is_rejected() {
        // Claimed size 5 with a threshold of 10, even if the zlib stream is
        // well formed.
        let data = zlib_compress(&[0u8; 5]).unwrap();
        let mut payload = PacketWriter::new();
        payload.write_varint(5);
        payload.write_bytes(&data);
        let err =
            decode_packet(payload.as_bytes(), Compression::Enabled { threshold: 10 }).unwrap_err();
        assert!(matches!(err, ProtocolError::Compression(_)), "{err}");
    }

    #[test]
    fn decompression_bomb_is_rejected_at_the_claim() {
        let data = zlib_compress(&[0u8; 10_000]).unwrap();
        let mut payload = PacketWriter::new();
        payload.write_varint((MAX_PACKET_LEN + 1) as i32);
        payload.write_bytes(&data);
        let err =
            decode_packet(payload.as_bytes(), Compression::Enabled { threshold: 1 }).unwrap_err();
        assert!(matches!(err, ProtocolError::Oversized { .. }), "{err}");
    }

    #[test]
    fn negative_decompressed_length_is_rejected() {
        let mut payload = PacketWriter::new();
        payload.write_varint(-1);
        let err =
            decode_packet(payload.as_bytes(), Compression::Enabled { threshold: 1 }).unwrap_err();
        assert!(matches!(err, ProtocolError::Malformed(_)), "{err}");
    }

    #[test]
    fn oversized_frame_length_is_rejected() {
        let mut stream = Vec::new();
        write_varint_to(&mut stream, (MAX_PACKET_LEN + 1) as i32).unwrap();
        let err =
            read_packet(&mut std::io::Cursor::new(stream), Compression::Disabled).unwrap_err();
        assert!(matches!(err, ProtocolError::Oversized { .. }), "{err}");
    }

    #[test]
    fn truncated_frame_is_an_error() {
        let mut stream = Vec::new();
        write_varint_to(&mut stream, 5).unwrap();
        stream.extend_from_slice(&[0x00, 0x01]);
        let err =
            read_packet(&mut std::io::Cursor::new(stream), Compression::Disabled).unwrap_err();
        assert!(matches!(err, ProtocolError::Io(_)), "{err}");
    }

    #[test]
    fn empty_frame_is_rejected() {
        let err = decode_packet(&[], Compression::Disabled).unwrap_err();
        assert!(matches!(err, ProtocolError::Truncated { .. }), "{err}");
    }
}
