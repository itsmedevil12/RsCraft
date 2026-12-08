//! Errors returned by the protocol layer.
//!
//! Every decoder returns one of these instead of panicking. `Io` keeps the
//! underlying error so callers can distinguish a clean EOF from a socket
//! timeout.

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum ProtocolError {
    /// Reading or writing the underlying stream failed.
    Io(io::Error),
    /// A VarInt used more than five bytes.
    VarIntTooLong,
    /// A five-byte VarInt had bits set above the 32-bit range.
    VarIntOverflow,
    /// The reader needed more bytes than the buffer holds.
    Truncated { needed: usize, available: usize },
    /// A frame or decompressed packet exceeded the 1.8 size limit.
    Oversized { length: usize, max: usize },
    /// A string was longer than the protocol or caller allows.
    StringTooLong { length: usize, max: usize },
    /// A string was not valid UTF-8.
    InvalidUtf8(std::str::Utf8Error),
    /// A packet type was decoded from a packet with a different id.
    BadPacketId { expected: i32, got: i32 },
    /// The packet body had bytes left over after decoding.
    TrailingBytes(usize),
    /// zlib succeeded or failed in a way that violates the framing rules.
    Compression(String),
    /// A chunk section array was malformed or the wrong size.
    Chunk(String),
    /// The server requested online-mode encryption, which is not implemented.
    OnlineMode,
    /// The login exchange ended without a success packet.
    Login(String),
    /// A field or packet shape was not valid.
    Malformed(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io error: {err}"),
            Self::VarIntTooLong => f.write_str("VarInt is longer than five bytes"),
            Self::VarIntOverflow => f.write_str("VarInt overflows 32 bits"),
            Self::Truncated { needed, available } => {
                write!(f, "need {needed} bytes but only {available} remain")
            }
            Self::Oversized { length, max } => {
                write!(f, "packet length {length} exceeds the limit of {max}")
            }
            Self::StringTooLong { length, max } => {
                write!(f, "string length {length} exceeds the limit of {max}")
            }
            Self::InvalidUtf8(err) => write!(f, "invalid UTF-8: {err}"),
            Self::BadPacketId { expected, got } => {
                write!(f, "expected packet id {expected:#04x}, got {got:#04x}")
            }
            Self::TrailingBytes(count) => write!(f, "{count} trailing byte(s) in packet body"),
            Self::Compression(msg) => write!(f, "compression error: {msg}"),
            Self::Chunk(msg) => write!(f, "chunk error: {msg}"),
            Self::OnlineMode => {
                f.write_str("server requested encryption; online mode is not supported")
            }
            Self::Login(msg) => write!(f, "login failed: {msg}"),
            Self::Malformed(msg) => write!(f, "malformed packet: {msg}"),
        }
    }
}

impl std::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::InvalidUtf8(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for ProtocolError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<std::str::Utf8Error> for ProtocolError {
    fn from(err: std::str::Utf8Error) -> Self {
        Self::InvalidUtf8(err)
    }
}
